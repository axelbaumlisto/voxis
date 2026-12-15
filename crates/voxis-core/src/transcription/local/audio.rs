//! WAV decoding + downmix to mono + resampling to 16 kHz f32 PCM
//! (PLAN §4.4).
//!
//! In the app, recorded audio already arrives as 16 kHz mono from the
//! recorder, so the resampler is mostly a guard for imported/test WAV files
//! and regressions. One responsibility: WAV bytes in, 16 kHz mono `f32`
//! samples out.

use std::io::Cursor;

use hound::{SampleFormat, WavReader};
use rubato::audioadapter_buffers::owned::InterleavedOwned;
use rubato::{Fft, FixedSync, Resampler};
use thiserror::Error;

use crate::audio_wav::TRANSCRIPTION_SAMPLE_RATE;

/// Sample rate every local ASR engine expects (16 kHz).
pub const TARGET_RATE: u32 = TRANSCRIPTION_SAMPLE_RATE;

/// Errors produced while decoding or resampling WAV audio.
#[derive(Debug, Error)]
pub enum AudioError {
    #[error("failed to decode WAV: {0}")]
    Decode(String),
    #[error("unsupported WAV format: {0}")]
    UnsupportedFormat(String),
    #[error("failed to resample audio: {0}")]
    Resample(String),
}

/// Decode WAV bytes (8/16/24/32-bit PCM or 32-bit float, any channel count)
/// into mono 16 kHz `f32` samples in `[-1.0, 1.0]`.
///
/// Multi-channel audio is downmixed by averaging channels. Audio already at
/// [`TARGET_RATE`] is passed through without resampling. An empty input or a
/// WAV with no sample frames yields an empty `Vec` without panicking.
pub fn wav_to_pcm16k(wav: &[u8]) -> Result<Vec<f32>, AudioError> {
    if wav.is_empty() {
        return Ok(Vec::new());
    }

    let mut reader =
        WavReader::new(Cursor::new(wav)).map_err(|e| AudioError::Decode(e.to_string()))?;
    let spec = reader.spec();
    if spec.sample_rate == 0 {
        return Err(AudioError::UnsupportedFormat(
            "sample rate must be greater than 0".to_string(),
        ));
    }
    let channels = spec.channels as usize;
    if channels == 0 {
        return Err(AudioError::UnsupportedFormat(
            "channel count must be greater than 0".to_string(),
        ));
    }

    // Normalize each sample to [-1.0, 1.0] while decoding.
    let interleaved: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (SampleFormat::Int, bits @ (8 | 16 | 24 | 32)) => {
            let scale = match bits {
                8 => 128.0,
                16 => 32_768.0,
                24 => 8_388_608.0,
                32 => 2_147_483_648.0,
                _ => unreachable!("bits matched 8/16/24/32 above"),
            };
            reader
                .samples::<i32>()
                .map(|s| {
                    s.map(|v| v as f32 / scale)
                        .map_err(|e| AudioError::Decode(e.to_string()))
                })
                .collect::<Result<_, _>>()?
        }
        (SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .map(|s| s.map_err(|e| AudioError::Decode(e.to_string())))
            .collect::<Result<_, _>>()?,
        (fmt, bits) => {
            return Err(AudioError::UnsupportedFormat(format!(
                "unsupported sample format {fmt:?} with {bits} bits"
            )));
        }
    };

    let mono = downmix_to_mono(&interleaved, channels);
    resample_to_target(&mono, spec.sample_rate)
}

/// Average interleaved channels into a single mono channel.
fn downmix_to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// Resample mono audio to [`TARGET_RATE`] with rubato's high-quality FFT
/// resampler (anti-aliased decimation, delay automatically trimmed).
fn resample_to_target(samples: &[f32], from_rate: u32) -> Result<Vec<f32>, AudioError> {
    if samples.is_empty() || from_rate == TARGET_RATE {
        return Ok(samples.to_vec());
    }

    let mut resampler = Fft::<f32>::new(
        from_rate as usize,
        TARGET_RATE as usize,
        1024,
        1,
        FixedSync::Both,
    )
    .map_err(|e| AudioError::Resample(e.to_string()))?;

    // Pad with trailing silence so `process_all`'s partial-chunk/pump reads
    // stay in bounds even for 1-sample inputs (see rubato's buffer checks).
    let input_len = samples.len();
    let pad = resampler.input_frames_next().saturating_mul(2);
    let total = input_len + pad;
    let mut data = samples.to_vec();
    data.resize(total, 0.0);
    let input = InterleavedOwned::new_from(data, 1, total)
        .map_err(|e| AudioError::Resample(format!("{e:?}")))?;

    let output = resampler
        .process_all(&input, input_len, None)
        .map_err(|e| AudioError::Resample(e.to_string()))?;
    Ok(output.take_data())
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;
    use std::io::Cursor;

    use hound::{SampleFormat, WavSpec, WavWriter};

    use super::*;

    fn write_wav_i16(samples: &[i16], channels: u16, sample_rate: u32) -> Vec<u8> {
        let spec = WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = WavWriter::new(&mut cursor, spec).unwrap();
            for &s in samples {
                writer.write_sample(s).unwrap();
            }
            writer.finalize().unwrap();
        }
        cursor.into_inner()
    }

    fn sine(rate: u32, freq: f32, secs: f32) -> Vec<i16> {
        let n = (rate as f32 * secs) as usize;
        (0..n)
            .map(|i| {
                let t = i as f32 / rate as f32;
                ((2.0 * PI * freq * t).sin() * 0.8 * 32767.0) as i16
            })
            .collect()
    }

    /// Estimate frequency from sign changes in the interior of `pcm`.
    fn estimate_freq_hz(pcm: &[f32], rate: u32) -> f32 {
        let skip = (pcm.len() / 20).max(1);
        let slice = &pcm[skip..pcm.len() - skip];
        let mut crossings = 0usize;
        for w in slice.windows(2) {
            if (w[0] < 0.0 && w[1] >= 0.0) || (w[0] >= 0.0 && w[1] < 0.0) {
                crossings += 1;
            }
        }
        let duration = slice.len() as f32 / rate as f32;
        crossings as f32 / (2.0 * duration)
    }

    fn patch_header(wav: &mut [u8], sample_rate: u32, block_align: u16, bits_per_sample: u16) {
        wav[24..28].copy_from_slice(&sample_rate.to_le_bytes());
        wav[28..32].copy_from_slice(&(sample_rate * block_align as u32).to_le_bytes());
        wav[32..34].copy_from_slice(&block_align.to_le_bytes());
        wav[34..36].copy_from_slice(&bits_per_sample.to_le_bytes());
    }

    #[test]
    fn passthrough_16k_mono_preserves_samples() {
        let wav = write_wav_i16(&[0, 16384, -16384, 32767, -32768], 1, 16_000);
        let pcm = wav_to_pcm16k(&wav).expect("valid 16k mono WAV");
        assert_eq!(pcm.len(), 5);
        let expected = [0.0, 0.5, -0.5, 32767.0 / 32768.0, -1.0];
        for (got, want) in pcm.iter().zip(expected) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
    }

    #[test]
    fn stereo_downmixes_to_mono_average() {
        // Frames: (L,R) = (0.5,-0.5), (1,1), (0,0.5)
        let wav = write_wav_i16(&[16384, -16384, 32767, 32767, 0, 16384], 2, 16_000);
        let pcm = wav_to_pcm16k(&wav).expect("valid stereo WAV");
        assert_eq!(pcm.len(), 3);
        assert!(pcm[0].abs() < 1e-6, "average of +0.5 and -0.5 is 0");
        assert!((pcm[1] - 32767.0 / 32768.0).abs() < 1e-4);
        assert!((pcm[2] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn decodes_pcm8() {
        let spec = WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 8,
            sample_format: SampleFormat::Int,
        };
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = WavWriter::new(&mut cursor, spec).unwrap();
            for s in [-128i8, -64, 0, 64, 127] {
                writer.write_sample(s).unwrap();
            }
            writer.finalize().unwrap();
        }
        let pcm = wav_to_pcm16k(cursor.get_ref()).expect("valid 8-bit PCM WAV");
        assert_eq!(pcm.len(), 5);
        let expected = [-1.0, -0.5, 0.0, 0.5, 127.0 / 128.0];
        for (got, want) in pcm.iter().zip(expected) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
    }

    #[test]
    fn decodes_pcm24() {
        let spec = WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 24,
            sample_format: SampleFormat::Int,
        };
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = WavWriter::new(&mut cursor, spec).unwrap();
            for s in [-8_388_608i32, -4_194_304, 0, 4_194_304, 8_388_607] {
                writer.write_sample(s).unwrap();
            }
            writer.finalize().unwrap();
        }
        let pcm = wav_to_pcm16k(cursor.get_ref()).expect("valid 24-bit PCM WAV");
        assert_eq!(pcm.len(), 5);
        let expected = [-1.0, -0.5, 0.0, 0.5, 8_388_607.0 / 8_388_608.0];
        for (got, want) in pcm.iter().zip(expected) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
    }

    #[test]
    fn decodes_pcm32() {
        let spec = WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 32,
            sample_format: SampleFormat::Int,
        };
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = WavWriter::new(&mut cursor, spec).unwrap();
            for s in [i32::MIN, -1_073_741_824, 0, 1_073_741_824, i32::MAX] {
                writer.write_sample(s).unwrap();
            }
            writer.finalize().unwrap();
        }
        let pcm = wav_to_pcm16k(cursor.get_ref()).expect("valid 32-bit PCM WAV");
        assert_eq!(pcm.len(), 5);
        let expected = [-1.0, -0.5, 0.0, 0.5, i32::MAX as f32 / 2_147_483_648.0];
        for (got, want) in pcm.iter().zip(expected) {
            assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
        }
    }

    #[test]
    fn decodes_float32() {
        let spec = WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
        };
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = WavWriter::new(&mut cursor, spec).unwrap();
            for s in [-0.75f32, 0.0, 0.5, 1.0] {
                writer.write_sample(s).unwrap();
            }
            writer.finalize().unwrap();
        }
        let pcm = wav_to_pcm16k(cursor.get_ref()).expect("valid float32 WAV");
        assert_eq!(pcm, vec![-0.75, 0.0, 0.5, 1.0]);
    }

    #[test]
    fn resamples_44k1_sine_to_16k_preserving_frequency() {
        let wav = write_wav_i16(&sine(44_100, 440.0, 0.5), 1, 44_100);
        let pcm = wav_to_pcm16k(&wav).expect("valid 44.1k WAV");
        // ~0.5 s at 16 kHz = ~8000 samples.
        assert!(
            (7_800..=8_200).contains(&pcm.len()),
            "unexpected output length {}",
            pcm.len()
        );
        let freq = estimate_freq_hz(&pcm, TARGET_RATE);
        assert!(
            (freq - 440.0).abs() <= 440.0 * 0.05,
            "44.1k→16k changed frequency: estimated {freq} Hz"
        );
    }

    #[test]
    fn resamples_8k_sine_to_16k_preserving_frequency() {
        let wav = write_wav_i16(&sine(8_000, 440.0, 0.5), 1, 8_000);
        let pcm = wav_to_pcm16k(&wav).expect("valid 8k WAV");
        assert!(
            (7_800..=8_200).contains(&pcm.len()),
            "unexpected output length {}",
            pcm.len()
        );
        let freq = estimate_freq_hz(&pcm, TARGET_RATE);
        assert!(
            (freq - 440.0).abs() <= 440.0 * 0.05,
            "8k→16k changed frequency: estimated {freq} Hz"
        );
    }

    #[test]
    fn empty_wav_returns_empty_pcm() {
        let wav = write_wav_i16(&[], 1, 16_000);
        let pcm = wav_to_pcm16k(&wav).expect("empty WAV is valid");
        assert!(pcm.is_empty());
        // Zero-length byte slice also yields empty PCM without panic.
        assert!(wav_to_pcm16k(&[]).expect("empty bytes").is_empty());
    }

    #[test]
    fn single_sample_wav_does_not_panic() {
        let wav = write_wav_i16(&[8192], 1, 16_000);
        let pcm = wav_to_pcm16k(&wav).expect("1-sample 16k WAV");
        assert_eq!(pcm.len(), 1);
        assert!((pcm[0] - 0.25).abs() < 1e-6);

        // Very short input at a non-target rate must resample without panicking.
        let wav = write_wav_i16(&[8192], 1, 44_100);
        let pcm = wav_to_pcm16k(&wav).expect("1-sample 44.1k WAV");
        assert!(!pcm.is_empty() && pcm.len() < 32, "len {}", pcm.len());
    }

    #[test]
    fn invalid_bytes_return_error() {
        let err = wav_to_pcm16k(b"not a wav file at all").expect_err("garbage must fail");
        assert!(matches!(err, AudioError::Decode(_)), "got {err:?}");
    }

    #[test]
    fn zero_sample_rate_is_rejected() {
        let mut wav = write_wav_i16(&[0, 100, -100], 1, 16_000);
        patch_header(&mut wav, 0, 2, 16);
        let err = wav_to_pcm16k(&wav).expect_err("zero sample rate must fail");
        assert!(
            matches!(err, AudioError::UnsupportedFormat(_)),
            "got {err:?}"
        );
    }

    #[test]
    fn unsupported_bit_depth_is_rejected() {
        // 4 × i16 = 8 data bytes, a multiple of the claimed 8-byte sample size.
        let mut wav = write_wav_i16(&[0, 100, -100, 50], 1, 16_000);
        // Patch header to claim 64-bit samples (block_align = 8, byte rate consistent).
        patch_header(&mut wav, 16_000, 8, 64);
        let err = wav_to_pcm16k(&wav).expect_err("64-bit WAV must fail");
        assert!(
            matches!(err, AudioError::UnsupportedFormat(_)),
            "got {err:?}"
        );
    }
}

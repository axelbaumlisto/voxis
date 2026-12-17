//! Test-only helpers shared by audio and orchestrator tests.
//!
//! Unit tests must not depend on opening a real audio device: `cpal` /
//! CoreAudio device setup can block for over a second under parallel test
//! load, which makes wall-clock assertions (e.g. the 1 s dead-device rule)
//! flaky. These helpers install a deterministic fake recording thread on an
//! `AudioRecorder` instead, mirroring `run_command_loop`'s observable state
//! transitions without touching audio hardware.

use super::*;
use crate::audio::sync::lock_or_recover;
use crate::audio::stream::RecordCommand;
use std::sync::mpsc;

/// Install a fake recording thread standing in for cpal: it honours
/// Play/Pause/Close on the command channel exactly like `run_command_loop`,
/// but either calls back (bumps `callbacks`) or stays silent — the one
/// difference between a live and a dead device as the recorder observes it.
pub(crate) fn install_fake_stream(recorder: &AudioRecorder, alive: bool) {
    let (tx, rx) = mpsc::channel::<RecordCommand>();
    let is_recording = Arc::clone(&recorder.is_recording);
    let callbacks = Arc::clone(&recorder.callbacks);
    let audio_level = Arc::clone(&recorder.audio_level);
    // The same shape as `run_command_loop`: a Play/Pause loop on macOS, a
    // single wait-for-Close elsewhere (the enum has no Play/Pause there).
    #[cfg(target_os = "macos")]
    let handle = std::thread::spawn(move || loop {
        match rx.recv() {
            Ok(RecordCommand::Play) => {
                is_recording.store(true, Ordering::SeqCst);
                if alive {
                    // a live stream calls back every buffer
                    let cb = Arc::clone(&callbacks);
                    let rec = Arc::clone(&is_recording);
                    std::thread::spawn(move || {
                        while rec.load(Ordering::SeqCst) {
                            cb.fetch_add(1, Ordering::Relaxed);
                            std::thread::sleep(std::time::Duration::from_millis(5));
                        }
                    });
                }
            }
            Ok(RecordCommand::Pause) => {
                audio_level.store(0, Ordering::SeqCst);
                is_recording.store(false, Ordering::SeqCst);
            }
            Ok(RecordCommand::Close) | Err(_) => {
                audio_level.store(0, Ordering::SeqCst);
                is_recording.store(false, Ordering::SeqCst);
                return;
            }
        }
    });
    #[cfg(not(target_os = "macos"))]
    let handle = std::thread::spawn(move || {
        let _ = (alive, callbacks);
        let _ = rx.recv();
        audio_level.store(0, Ordering::SeqCst);
        is_recording.store(false, Ordering::SeqCst);
    });
    *lock_or_recover(&recorder.stop_tx) = Some(tx);
    *lock_or_recover(&recorder.thread_handle) = Some(handle);
    recorder.is_ready.store(true, Ordering::SeqCst);
}

/// Arm a deterministic fake recording session: fake stream installed,
/// `is_recording` set, audible signal already observed and a fresh session
/// timestamp. Lets tests drive `stop()`'s teardown path without opening a
/// real device or depending on the wall-clock dead-device rule.
pub(crate) fn arm_fake_recording(recorder: &AudioRecorder) {
    install_fake_stream(recorder, false);
    recorder.is_recording.store(true, Ordering::SeqCst);
    recorder.nonzero_seen.store(true, Ordering::SeqCst);
    recorder
        .callbacks_at_start
        .store(recorder.callbacks.load(Ordering::Relaxed), Ordering::Relaxed);
    *lock_or_recover(&recorder.session_started) = Some(std::time::Instant::now());
    recorder.audio_level.store(1234, Ordering::SeqCst);
}

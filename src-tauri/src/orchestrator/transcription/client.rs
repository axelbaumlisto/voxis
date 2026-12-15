use std::sync::Arc;

use crate::config::AppConfig;
use crate::transcription::{
    resolve_provider, LocalModelHost, TranscribeOptions, TranscriptionResult,
};

/// Create the active transcription provider and run transcription.
///
/// Provider selection is delegated to `voxis_core::transcription::resolve_provider`
/// (`active_provider == "local"` → local host, otherwise cloud HTTP client).
/// Uses `config.api_url_override` for the cloud path when set (e.g. for
/// testing with mockito), otherwise falls back to the default Groq API URL.
pub async fn run_transcription(
    config: &AppConfig,
    audio_data: Vec<u8>,
    local: Option<&Arc<LocalModelHost>>,
) -> Result<TranscriptionResult, String> {
    let opts = TranscribeOptions {
        language: (config.language != "auto").then(|| config.language.clone()),
        translate: config.translate_to_english,
    };

    let provider = resolve_provider(config, local)
        .map_err(|e| format!("Failed to create transcription client: {}", e))?;

    tracing::info!("Transcribing audio ({} bytes)...", audio_data.len());
    provider
        .transcribe(&audio_data, &opts)
        .await
        .map_err(|e| format!("Transcription failed: {}", e))
}

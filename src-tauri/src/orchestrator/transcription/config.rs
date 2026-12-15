use crate::config::AppConfig;

/// Validate provider configuration (PLAN §4.8).
///
/// Local transcription (`active_provider == "local"`) does not require an API
/// key; the cloud path keeps the existing non-empty `api_key` requirement.
pub fn validate_config(config: &AppConfig) -> Result<(), &'static str> {
    if config.active_provider == "local" {
        return Ok(());
    }
    if config.api_key.is_empty() {
        return Err("API key not configured");
    }
    Ok(())
}

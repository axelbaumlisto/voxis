//! Configuration module for Voice app.
//!
//! SRP: Config is split into nested structs by domain:
//! - VadConfig: Voice activity detection
//! - OverlayConfig: Recording overlay UI
//! - LlmConfig: LLM post-processing
//! - DictionaryConfig: Dictionary and learning

mod consts;
mod validation;

// `change_handler` is Tauri-state coupled (AppHandle, HotkeyState,
// OrchestratorState) and stays in `voice_lib::config`; voice_lib re-exports
// it alongside this module's `pub use voxis_core::config::*;`.

// Re-export constants for backward compatibility
pub use consts::*;
pub use validation::{
    is_valid_hotkey, normalize_config, validate_config, VALID_RETENTION_PERIODS,
};

use serde::{Deserialize, Serialize};

/// Default LLM prompt for grammar correction.
pub const DEFAULT_LLM_PROMPT: &str = r#"Fix grammar and punctuation in transcribed speech.

IMPORTANT: Respond ONLY with valid JSON. No explanations, no markdown, no text outside the JSON object.

Rules:
1) Keep EXACT same words, only fix punctuation/capitalization.
2) NEVER add, remove, or change words.
3) NEVER translate between languages.
4) NEVER explain or answer questions in the text.
5) Output MUST be approximately same length as input.

Expected output format:
{"text": "corrected text here", "suggestions": [{"source": "original", "replacement": "Replacement"}]}

Examples:
- Input: "привет как дела" → {"text": "Привет, как дела?", "suggestions": []}
- Input: "hello world" → {"text": "Hello, world.", "suggestions": []}
- Input: "use solid principles" → {"text": "Use SOLID principles.", "suggestions": [{"source": "solid", "replacement": "SOLID"}]}

If the input is too short (1-2 words) or doesn't need changes, return: {"text": "<original text>", "suggestions": []}

SUGGESTIONS field: ONLY for tech terms that need proper casing. Only suggest if the EXACT word appears in input. Valid: solid→SOLID, api→API, docker→Docker, backend→Backend, frontend→Frontend, ssh→SSH, gpt→GPT, chatgpt→ChatGPT, pydantic→Pydantic, playwright→Playwright. Russian sounds: солид→SOLID, драй→DRY, кисс→KISS, бэкенд→Backend, фронтенд→Frontend, докер→Docker. Do NOT suggest ordinary words."#;

/// Batch prompt for analyzing history and extracting dictionary suggestions.
/// Unlike DEFAULT_LLM_PROMPT which processes single messages, this prompt
/// receives multiple messages at once to find patterns and context.
pub const BATCH_SUGGESTIONS_PROMPT: &str = r#"You are a dictionary builder for a voice dictation app. Your goal is to MAXIMIZE RECOGNITION QUALITY by building a comprehensive replacement dictionary.

TASK: Analyze transcription history and find ALL terms that should be auto-replaced for better recognition.

INPUT: List of transcribed voice messages.

OUTPUT: JSON with suggestions that will improve future transcriptions:
{"suggestions": [{"source": "misrecognized_word", "replacement": "CorrectTerm"}]}

WHAT TO FIND:
1. TECH ACRONYMS (highest priority - often misrecognized):
   - Programming: solid→SOLID, dry→DRY, kiss→KISS, yagni→YAGNI, tdd→TDD, bdd→BDD, ci/cd→CI/CD
   - Web: api→API, rest→REST, graphql→GraphQL, html→HTML, css→CSS, json→JSON, xml→XML
   - Database: sql→SQL, nosql→NoSQL, orm→ORM, crud→CRUD
   - DevOps: aws→AWS, gcp→GCP, k8s→Kubernetes, ecs→ECS, eks→EKS

2. TOOL & FRAMEWORK NAMES:
   - Containers: docker→Docker, kubernetes→Kubernetes, helm→Helm
   - Databases: postgres→PostgreSQL, mysql→MySQL, mongodb→MongoDB, redis→Redis
   - Frameworks: react→React, vue→Vue, angular→Angular, nextjs→Next.js, nuxt→Nuxt
   - Languages: python→Python, javascript→JavaScript, typescript→TypeScript, golang→Go, rust→Rust

3. RUSSIAN PHONETIC → ENGLISH (critical for bilingual users):
   - солид→SOLID, драй→DRY, кисс→KISS, ягни→YAGNI
   - докер→Docker, кубернетес/кубер→Kubernetes
   - питон/пайтон→Python, джаваскрипт→JavaScript, тайпскрипт→TypeScript
   - бэкенд/бекенд→Backend, фронтенд/фронтэнд→Frontend
   - апи/эйпиай→API, рест→REST
   - постгрес/постгре→PostgreSQL, монго/монгодб→MongoDB
   - реакт→React, вью→Vue, ангуляр→Angular
   - гитхаб/гитхаб→GitHub, гитлаб→GitLab

4. COMMON MISRECOGNITIONS:
   - Look for words that seem like phonetic approximations of tech terms
   - Pay attention to repeated patterns across messages

RULES:
- ONLY suggest terms that ACTUALLY APPEAR in the input text
- Include the exact source form as it appears (lowercase, with typos, etc.)
- Maximum 30 suggestions per batch
- Deduplicate by source word
- Do NOT suggest ordinary Russian/English words

EXAMPLE:
Input: ["настрой докер контейнер", "используем солид и драй", "деплой на кубер"]
Output: {"suggestions": [
  {"source": "докер", "replacement": "Docker"},
  {"source": "солид", "replacement": "SOLID"},
  {"source": "драй", "replacement": "DRY"},
  {"source": "кубер", "replacement": "Kubernetes"}
]}"#;

// =============================================================================
// Nested Config Structs (SRP: group related settings)
// =============================================================================

/// Voice Activity Detection settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
pub struct VadConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// VAD backend: `"none"` (no filtering, default), `"threshold"` (RMS-based),
    /// or `"silero"` (Silero ONNX model).
    #[serde(default = "default_vad_backend")]
    pub backend: String,
    #[serde(default = "default_vad_threshold")]
    pub threshold: f32,
    /// Consecutive voice frames required to trigger speech start.
    #[serde(default = "default_vad_onset_frames")]
    pub onset_frames: u32,
    /// Silence frames tolerated before ending speech.
    #[serde(default = "default_vad_hangover_frames")]
    pub hangover_frames: u32,
    /// Past frames included when speech starts (captures word beginning).
    ///
    /// Default `6` (180 ms at 30 ms/frame): Silero's first-window detection
    /// lags the true acoustic onset by ~4 frames and `SmoothedVad` adds
    /// `onset_frames - 1` = 2 more before triggering, so 2 frames of prefill
    /// clipped the first 120–150 ms of speech. 6 frames covers window lag +
    /// onset with margin (measured lost-leading-speech: 0 frames on the
    /// speech fixture, was 4).
    #[serde(default = "default_vad_prefill_frames")]
    pub prefill_frames: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            backend: default_vad_backend(),
            threshold: DEFAULT_VAD_THRESHOLD,
            onset_frames: 3,
            hangover_frames: 5,
            prefill_frames: DEFAULT_VAD_PREFILL_FRAMES,
        }
    }
}

fn default_vad_backend() -> String {
    "none".to_string()
}

/// Recording overlay settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
pub struct OverlayConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_overlay_position")]
    pub position: String,
    #[serde(default = "default_overlay_size")]
    pub size: String,
    /// Margin from screen edge in pixels. Can be negative to move overlay off-screen.
    #[serde(default = "default_overlay_margin")]
    pub margin: i32,
    /// Audio level multiplier for waveform visualization (100-1000).
    /// Higher = more sensitive for quiet microphones.
    #[serde(default = "default_audio_boost")]
    pub audio_boost: f32,
    /// Visualization theme name.
    #[serde(default = "default_overlay_theme")]
    pub theme: String,
    /// Overlay backend: `"auto"` (default, picks best), `"webview"`, or `"none"`.
    /// Legacy values (`"native"`, `"subprocess"`, `"nspanel"`) fall back to the
    /// webview overlay for back-compat.
    #[serde(default = "default_overlay_backend")]
    pub backend: String,
    /// User-dragged overlay position (logical px, top-left of the window).
    /// When BOTH are `Some`, they override `position` + `margin`: the overlay
    /// is placed at these exact coordinates (clamped to the monitor). Set by
    /// dragging the overlay grip; cleared when the user picks a preset
    /// `position` from Settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_y: Option<i32>,
    /// User-resized overlay size in LOGICAL px. Both are `Some` or neither:
    /// they override the active theme's manifest footprint (and the `size`
    /// preset) until the user resets the overlay back to the theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_w: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_h: Option<u32>,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            position: DEFAULT_OVERLAY_POSITION.into(),
            size: DEFAULT_OVERLAY_SIZE.into(),
            margin: DEFAULT_OVERLAY_MARGIN,
            audio_boost: DEFAULT_AUDIO_BOOST,
            theme: DEFAULT_OVERLAY_THEME.into(),
            backend: default_overlay_backend(),
            custom_x: None,
            custom_y: None,
            custom_w: None,
            custom_h: None,
        }
    }
}

fn default_overlay_backend() -> String {
    // Single cross-platform overlay backend. Legacy values ("auto"/"native"/
    // "subprocess"/"nspanel") still route here via graceful fallback.
    "webview".to_string()
}

/// LLM post-processing settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
pub struct LlmConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default = "default_llm_url")]
    pub api_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_llm_model")]
    pub model: String,
    #[serde(default = "default_llm_prompt")]
    pub prompt: String,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: DEFAULT_PROVIDER.into(),
            api_url: GROQ_CHAT_URL.into(),
            api_key: String::new(),
            model: DEFAULT_LLM_MODEL.into(),
            prompt: DEFAULT_LLM_PROMPT.into(),
        }
    }
}

/// Dictionary and learning settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
pub struct DictionaryConfig {
    #[serde(default)]
    pub path: String,
    #[serde(default = "default_learning_mode")]
    pub learning_mode: String,
    #[serde(default = "default_learning_threshold")]
    pub learning_threshold: u32,
}

impl Default for DictionaryConfig {
    fn default() -> Self {
        Self {
            path: String::new(),
            learning_mode: DEFAULT_AUTO.into(),
            learning_threshold: DEFAULT_LEARNING_THRESHOLD,
        }
    }
}

// =============================================================================
// Main Config
// =============================================================================

/// Main application configuration.
///
/// Groups:
/// - vad: Voice Activity Detection settings
/// - overlay: Recording overlay UI settings
/// - llm: LLM post-processing settings
/// - dictionary: Dictionary and learning settings
///
/// Every field must be persisted in ConfigSqliteStorage::save/load — see
/// test every_app_config_field_round_trips_through_sqlite.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, specta::Type)]
pub struct AppConfig {
    // API settings
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_language")]
    pub language: String,

    // Hotkey
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    /// Minimum hold time (ms) before the hotkey activates. Presses
    /// shorter than this are ignored — allows AltGr/Ctrl to keep working
    /// as a key modifier for combinations.
    #[serde(default = "default_hotkey_hold_ms")]
    pub hotkey_hold_ms: u32,
    /// Minimum captured-audio duration (ms, after VAD) below which a
    /// recording is dropped without hitting the API. See
    /// `DEFAULT_MIN_RECORDING_MS`.
    #[serde(default = "default_min_recording_ms")]
    pub min_recording_ms: u32,

    /// Recording guard (Layer 5): auto-stop after this many ms of
    /// near-continuous silence. `0` disables the silence guard. See
    /// `DEFAULT_SILENCE_TIMEOUT_MS`.
    #[serde(default = "default_silence_timeout_ms")]
    pub silence_timeout_ms: u32,

    /// Recording guard (Layer 5): auto-stop after this many ms of
    /// recording regardless of silence. `0` disables the config-level
    /// cap (an absolute hard-coded backstop still applies). See
    /// `DEFAULT_MAX_RECORDING_MS`.
    #[serde(default = "default_max_recording_ms")]
    pub max_recording_ms: u32,

    // Behavior
    #[serde(default = "default_true")]
    pub auto_type: bool,
    #[serde(default)]
    pub auto_enter: bool,
    #[serde(default = "default_typing_delay")]
    pub typing_delay: u32,
    #[serde(default = "default_true")]
    pub notifications: bool,
    #[serde(default = "default_backend")]
    pub backend: String,
    #[serde(default)]
    pub debug: bool,

    // Audio
    #[serde(default = "default_audio_device")]
    pub audio_device: String,

    // History
    #[serde(default = "default_true")]
    pub history_enabled: bool,
    #[serde(default = "default_history_days")]
    pub history_days: u32,

    // Provider
    #[serde(default = "default_provider")]
    pub active_provider: String,
    #[serde(default = "default_provider")]
    pub cloud_provider: String,
    #[serde(default = "default_local_backend")]
    pub local_backend: String,

    // Text processing
    #[serde(default = "default_true")]
    pub text_processing: bool,

    /// Append a single trailing space to the output (after dictionary +
    /// hallucination filter + optional LLM post-process). Prevents
    /// successive dictations from merging into one another. Idempotent
    /// if the text already ends in whitespace. See
    /// `output::format_output_text` for the actual transformation.
    #[serde(default)]
    pub append_trailing_space: bool,

    /// When `true`, request Whisper to translate the audio to English
    /// (`task=translate` on Groq / OpenAI Whisper). Useful for bilingual
    /// users: speak Russian, get English in the clipboard. Honoured by
    /// the transcription client at request-build time.
    #[serde(default)]
    pub translate_to_english: bool,

    /// Auto-submit key combo emitted at the end of the output pipeline.
    /// `Off` = no extra keystroke (default). `Enter` / `CmdEnter` /
    /// `ShiftEnter` press the chord so chat clients (Slack, Telegram,
    /// ChatGPT, etc.) send the typed message without the user touching
    /// the keyboard. See `output::auto_submit`.
    #[serde(default)]
    pub auto_submit_key: crate::output_types::AutoSubmitKey,

    /// Audio feedback beeps on recording start / stop / error.
    /// Off by default. See `audio_feedback`.
    #[serde(default)]
    pub audio_feedback: crate::audio_feedback_types::AudioFeedbackSettings,

    /// Multi-binding shortcut list (#2). Lives in config alongside the
    /// legacy single `hotkey` string so callers can opt in gradually.
    /// Empty by default — fresh installs go through
    /// `storage::shortcut_bindings_sqlite::seed_defaults_if_empty()`
    /// (T-B2.3) on first run.
    #[serde(default = "crate::shortcut::binding::default_bindings")]
    pub shortcut_bindings: Vec<crate::shortcut::binding::ShortcutBinding>,

    /// `true` once the user has completed the onboarding flow (#10).
    /// The frontend gates `/onboarding` redirect on this flag.
    #[serde(default)]
    pub first_run_completed: bool,

    /// Hotkey activation mode (#3):
    ///   'hold'   — record while hotkey held, stop on release (legacy).
    ///   'toggle' — tap to start, tap again to stop.
    /// Stored as a string for forward-compat; unrecognized values
    /// default to 'hold'.
    #[serde(default = "default_hotkey_mode")]
    pub hotkey_mode: String,

    /// Recording history retention policy (#5):
    /// 'never' | 'preserve_limit' | 'days_3' | 'weeks_2' | 'months_3'.
    /// 'never' (default) preserves all entries forever. The cleanup
    /// task runs on app startup once per launch.
    #[serde(default = "default_retention_period")]
    pub retention_period: String,

    /// How many recent entries `retention_period = preserve_limit`
    /// should keep. Ignored for other policies.
    #[serde(default = "default_retention_limit")]
    pub retention_limit: u32,

    /// Always-on microphone (#8). When enabled, the capture stream
    /// stays warm between recordings so the first sample reaches the
    /// buffer with zero cold-start delay.
    ///
    /// **Platform behaviour**:
    ///  - macOS: the audio thread already implements pause/resume
    ///    (see `recorder::stop_macos_pause`) so the stream is
    ///    effectively always-on regardless of this flag — we surface
    ///    the toggle for UX parity with Linux/Windows and for the
    ///    privacy notice.
    ///  - Linux/Windows: TODO — currently the cpal stream is dropped
    ///    on `stop()`. Wiring is left for a follow-up commit; the
    ///    flag is honoured in the config schema today.
    #[serde(default)]
    pub always_on_microphone: bool,

    // Paste shortcuts (Linux only) - comma-separated list
    #[serde(default = "default_paste_shortcuts")]
    pub paste_shortcuts: String,

    // API URL override (for testing or custom endpoints)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_url_override: Option<String>,

    // Nested configs (SRP)
    #[serde(default)]
    pub vad: VadConfig,
    #[serde(default)]
    pub overlay: OverlayConfig,
    #[serde(default)]
    pub llm: LlmConfig,
    #[serde(default)]
    pub dictionary: DictionaryConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            model: DEFAULT_MODEL.into(),
            language: DEFAULT_AUTO.into(),
            hotkey: DEFAULT_HOTKEY.into(),
            hotkey_hold_ms: DEFAULT_HOTKEY_HOLD_MS,
            min_recording_ms: DEFAULT_MIN_RECORDING_MS,
            silence_timeout_ms: DEFAULT_SILENCE_TIMEOUT_MS,
            max_recording_ms: DEFAULT_MAX_RECORDING_MS,
            auto_type: true,
            auto_enter: false,
            typing_delay: DEFAULT_TYPING_DELAY,
            notifications: true,
            backend: DEFAULT_AUTO.into(),
            debug: false,
            audio_device: DEFAULT_AUDIO_DEVICE.into(),
            history_enabled: true,
            history_days: DEFAULT_HISTORY_DAYS,
            active_provider: DEFAULT_PROVIDER.into(),
            cloud_provider: DEFAULT_PROVIDER.into(),
            local_backend: DEFAULT_LOCAL_BACKEND.into(),
            text_processing: true,
            append_trailing_space: false,
            translate_to_english: false,
            auto_submit_key: crate::output_types::AutoSubmitKey::Off,
            audio_feedback: crate::audio_feedback_types::AudioFeedbackSettings::default(),
            shortcut_bindings: crate::shortcut::binding::default_bindings(),
            first_run_completed: false,
            hotkey_mode: default_hotkey_mode(),
            retention_period: default_retention_period(),
            retention_limit: default_retention_limit(),
            always_on_microphone: false,
            paste_shortcuts: DEFAULT_PASTE_SHORTCUTS.into(),
            api_url_override: None,
            vad: VadConfig::default(),
            overlay: OverlayConfig::default(),
            llm: LlmConfig::default(),
            dictionary: DictionaryConfig::default(),
        }
    }
}

// =============================================================================
// Default value functions for serde (DRY: use constants from consts.rs)
// =============================================================================

fn default_true() -> bool {
    true
}

fn default_model() -> String {
    DEFAULT_MODEL.into()
}

fn default_hotkey() -> String {
    DEFAULT_HOTKEY.into()
}

fn default_hotkey_hold_ms() -> u32 {
    DEFAULT_HOTKEY_HOLD_MS
}

fn default_min_recording_ms() -> u32 {
    DEFAULT_MIN_RECORDING_MS
}

fn default_silence_timeout_ms() -> u32 {
    DEFAULT_SILENCE_TIMEOUT_MS
}

fn default_max_recording_ms() -> u32 {
    DEFAULT_MAX_RECORDING_MS
}

fn default_hotkey_mode() -> String {
    "hold".to_string()
}

fn default_retention_period() -> String {
    "never".to_string()
}

fn default_retention_limit() -> u32 {
    100
}

fn default_typing_delay() -> u32 {
    DEFAULT_TYPING_DELAY
}

fn default_audio_device() -> String {
    DEFAULT_AUDIO_DEVICE.into()
}

fn default_history_days() -> u32 {
    DEFAULT_HISTORY_DAYS
}

fn default_provider() -> String {
    DEFAULT_PROVIDER.into()
}

fn default_local_backend() -> String {
    DEFAULT_LOCAL_BACKEND.into()
}

fn default_language() -> String {
    DEFAULT_AUTO.into()
}

fn default_backend() -> String {
    DEFAULT_AUTO.into()
}

fn default_learning_mode() -> String {
    DEFAULT_AUTO.into()
}

fn default_vad_threshold() -> f32 {
    DEFAULT_VAD_THRESHOLD
}

fn default_vad_onset_frames() -> u32 {
    3
}

fn default_vad_hangover_frames() -> u32 {
    5
}

const DEFAULT_VAD_PREFILL_FRAMES: u32 = 6;

fn default_vad_prefill_frames() -> u32 {
    DEFAULT_VAD_PREFILL_FRAMES
}

fn default_overlay_position() -> String {
    DEFAULT_OVERLAY_POSITION.into()
}

fn default_overlay_size() -> String {
    DEFAULT_OVERLAY_SIZE.into()
}

fn default_overlay_margin() -> i32 {
    DEFAULT_OVERLAY_MARGIN
}

fn default_audio_boost() -> f32 {
    DEFAULT_AUDIO_BOOST
}

fn default_overlay_theme() -> String {
    DEFAULT_OVERLAY_THEME.into()
}

fn default_llm_url() -> String {
    GROQ_CHAT_URL.into()
}

fn default_llm_model() -> String {
    DEFAULT_LLM_MODEL.into()
}

fn default_llm_prompt() -> String {
    DEFAULT_LLM_PROMPT.into()
}

fn default_learning_threshold() -> u32 {
    DEFAULT_LEARNING_THRESHOLD
}

fn default_paste_shortcuts() -> String {
    DEFAULT_PASTE_SHORTCUTS.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = AppConfig::default();
        assert_eq!(config.model, DEFAULT_MODEL);
        assert_eq!(config.hotkey, "ctrl_r");
        assert_eq!(
            config.hotkey_hold_ms, 300,
            "default hold threshold must match user expectation (300 ms)"
        );
        assert!(config.auto_type);
        assert!(!config.auto_enter);
        assert_eq!(config.typing_delay, 12);
        assert!(config.vad.enabled);
        assert_eq!(config.vad.threshold, 0.5);
        assert!(config.overlay.enabled);
        assert_eq!(config.overlay.position, "bottom_center");
        assert!(!config.llm.enabled);
        assert_eq!(config.dictionary.learning_threshold, 3);

        // T-C3 · hotkey mode defaults to 'hold' for back-compat.
        assert_eq!(config.hotkey_mode, "hold");
        // T-A4 · auto-submit defaults to Off (privacy lock).
        assert_eq!(
            config.auto_submit_key,
            crate::output_types::AutoSubmitKey::Off
        );
        // T-A7 · append_trailing_space defaults to false (no surprise spaces).
        assert!(!config.append_trailing_space);
        // T-A9 · translate_to_english defaults to false.
        assert!(!config.translate_to_english);
        // T-B10 · first_run_completed defaults to false (run wizard).
        assert!(!config.first_run_completed);
        // T-B2 · shortcut_bindings seeded with 2 defaults.
        assert_eq!(config.shortcut_bindings.len(), 2);
        // Layer 5 · recording guard defaults (silence-watchdog plan).
        assert_eq!(config.silence_timeout_ms, 60_000);
        assert_eq!(config.max_recording_ms, 600_000);
    }

    /// PLAN §4.7 / §5 row 8: the local ASR default is the bundled catalog's
    /// GigaAM-v4 entry id, while cloud selection stays on Groq until the
    /// user opts into local.
    #[test]
    fn default_local_backend_is_gigaam_catalog_id() {
        let config = AppConfig::default();
        assert_eq!(config.local_backend, "gigaam-v4-rnnt-int8");
        assert_eq!(config.local_backend, DEFAULT_LOCAL_BACKEND);
        assert_eq!(config.active_provider, "groq");
        assert_eq!(config.cloud_provider, "groq");
    }

    /// Same defaults must hold through serde's `#[serde(default)]` path
    /// (old/minimal JSON with no provider keys at all).
    #[test]
    fn empty_json_defaults_local_backend_to_gigaam_and_keeps_cloud_defaults() {
        let config: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config.local_backend, "gigaam-v4-rnnt-int8");
        assert_eq!(config.active_provider, "groq");
        assert_eq!(config.cloud_provider, "groq");
    }

    /// A config written before local models existed carries old backend
    /// identifiers (`faster-whisper`, `mlx`). Deserialization must preserve
    /// whatever was stored — no silent rewrite — so provider resolution can
    /// report the exact missing model id.
    #[test]
    fn legacy_local_config_json_loads_without_losing_backend_id() {
        for legacy in ["faster-whisper", "mlx"] {
            let json = format!(r#"{{"active_provider":"local","local_backend":"{legacy}"}}"#);
            let config: AppConfig = serde_json::from_str(&json).unwrap();
            assert_eq!(config.active_provider, "local");
            assert_eq!(config.local_backend, legacy);
            assert_eq!(config.cloud_provider, "groq");
        }
    }

    /// With `local-asr` enabled and no local engine host (`None` in
    /// tests/CLI), a legacy local config must fail as `ModelNotInstalled`
    /// naming `config.local_backend` — the path the UI uses to prompt for
    /// install instead of falling back to cloud or panicking.
    #[cfg(feature = "local-asr")]
    #[test]
    fn legacy_local_backend_without_host_resolves_to_model_not_installed() {
        use crate::transcription::{resolve_provider, TranscriptionError};

        for legacy in ["faster-whisper", "mlx"] {
            let config = AppConfig {
                active_provider: "local".to_string(),
                local_backend: legacy.to_string(),
                ..AppConfig::default()
            };
            let err = resolve_provider(&config, None)
                .err()
                .expect("legacy local backend without a host must error");
            match err {
                TranscriptionError::ModelNotInstalled(id) => {
                    assert_eq!(id, legacy, "error must name config.local_backend")
                }
                other => panic!("expected ModelNotInstalled({legacy}), got {other:?}"),
            }
        }
    }

    #[test]
    fn test_recording_guard_defaults_from_empty_json() {
        // Layer 5 test 24: defaults must also hold via serde `#[serde(default)]`
        // (not just `AppConfig::default()`), matching the `hotkey_hold_ms` pattern.
        let config: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config.silence_timeout_ms, 60_000);
        assert_eq!(config.max_recording_ms, 600_000);
    }

    #[test]
    fn test_recording_guard_zero_means_disabled_via_serde() {
        // Layer 5 test 24: `0` must parse through untouched (disabled), not be
        // coerced back to the default by serde.
        let json = r#"{"silence_timeout_ms": 0, "max_recording_ms": 0}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.silence_timeout_ms, 0);
        assert_eq!(config.max_recording_ms, 0);
    }

    #[test]
    fn test_config_serde_roundtrip() {
        let config = AppConfig::default();
        let json = serde_json::to_string(&config).unwrap();
        let parsed: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config, parsed);
    }

    #[test]
    fn test_config_partial_json() {
        // Only api_key set, rest defaults
        let json = r#"{"api_key": "test-key"}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.api_key, "test-key");
        assert_eq!(config.model, DEFAULT_MODEL);
        assert!(config.auto_type);
    }

    #[test]
    fn test_nested_config_defaults() {
        let json = r#"{}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();
        assert!(config.vad.enabled);
        assert_eq!(config.vad.threshold, 0.5);
        assert!(config.overlay.enabled);
        assert_eq!(config.overlay.margin, 30);
        assert_eq!(config.overlay.audio_boost, 800.0);
        assert!(!config.llm.enabled);
        assert_eq!(config.llm.model, DEFAULT_LLM_MODEL);
    }

    #[test]
    fn test_vad_config_default() {
        let vad = VadConfig::default();
        assert!(vad.enabled);
        assert!((vad.threshold - 0.5).abs() < f32::EPSILON);
        assert_eq!(vad.onset_frames, 3);
        assert_eq!(vad.hangover_frames, 5);
        // 6 frames of prefill cover Silero's ~4-frame first-window detection
        // lag plus SmoothedVad's onset window so the first word is not cut.
        assert_eq!(vad.prefill_frames, 6);
    }

    #[test]
    fn test_overlay_config_default() {
        let overlay = OverlayConfig::default();
        assert!(overlay.enabled);
        assert_eq!(overlay.position, "bottom_center");
        assert_eq!(overlay.size, "medium");
        assert_eq!(overlay.margin, 30);
        assert!((overlay.audio_boost - 800.0).abs() < f32::EPSILON);
        assert_eq!(overlay.theme, "metaballs3d");
    }

    #[test]
    fn test_llm_config_default() {
        let llm = LlmConfig::default();
        assert!(!llm.enabled);
        assert_eq!(llm.provider, "groq");
        assert_eq!(llm.api_url, GROQ_CHAT_URL);
        assert!(llm.api_key.is_empty());
        assert_eq!(llm.model, DEFAULT_LLM_MODEL);
        assert_eq!(llm.prompt, DEFAULT_LLM_PROMPT);
    }

    #[test]
    fn test_dictionary_config_default() {
        let dict = DictionaryConfig::default();
        assert!(dict.path.is_empty());
        assert_eq!(dict.learning_mode, "auto");
        assert_eq!(dict.learning_threshold, 3);
    }

    #[test]
    fn test_app_config_all_nested_defaults() {
        let config = AppConfig::default();

        // Verify all nested configs are properly initialized
        assert_eq!(config.vad, VadConfig::default());
        assert_eq!(config.overlay, OverlayConfig::default());
        assert_eq!(config.llm, LlmConfig::default());
        assert_eq!(config.dictionary, DictionaryConfig::default());
    }

    #[test]
    fn test_partial_nested_config_merge() {
        // Test that partial nested config merges with defaults
        let json = r#"{"vad": {"threshold": 0.8}}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();

        // Partially specified
        assert!((config.vad.threshold - 0.8).abs() < f32::EPSILON);
        // Defaults preserved
        assert!(config.vad.enabled);
        // Other nested configs get defaults
        assert!(config.overlay.enabled);
        assert!(!config.llm.enabled);
    }

    #[test]
    fn test_overlay_partial_merge() {
        let json = r#"{"overlay": {"position": "top_right", "margin": 50}}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();

        assert_eq!(config.overlay.position, "top_right");
        assert_eq!(config.overlay.margin, 50);
        // Defaults preserved
        assert!(config.overlay.enabled);
        assert_eq!(config.overlay.size, "medium");
        assert!((config.overlay.audio_boost - 800.0).abs() < f32::EPSILON);
    }

    #[test]
    fn test_llm_partial_merge() {
        let json = r#"{"llm": {"enabled": true, "api_key": "test-key"}}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();

        assert!(config.llm.enabled);
        assert_eq!(config.llm.api_key, "test-key");
        // Defaults preserved
        assert_eq!(config.llm.provider, "groq");
        assert_eq!(config.llm.model, DEFAULT_LLM_MODEL);
    }

    #[test]
    fn test_dictionary_partial_merge() {
        let json = r#"{"dictionary": {"learning_mode": "manual", "learning_threshold": 5}}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();

        assert_eq!(config.dictionary.learning_mode, "manual");
        assert_eq!(config.dictionary.learning_threshold, 5);
        // Defaults preserved
        assert!(config.dictionary.path.is_empty());
    }

    #[test]
    fn test_config_clone() {
        let config = AppConfig::default();
        let cloned = config.clone();

        assert_eq!(config.model, cloned.model);
        assert_eq!(config.hotkey, cloned.hotkey);
        assert_eq!(config.vad, cloned.vad);
        assert_eq!(config.overlay, cloned.overlay);
        assert_eq!(config.llm, cloned.llm);
        assert_eq!(config.dictionary, cloned.dictionary);
    }

    #[test]
    fn test_nested_config_equality() {
        let config1 = AppConfig::default();
        let config2 = AppConfig::default();
        assert_eq!(config1, config2);

        // Modify nested config
        let mut config3 = config1.clone();
        config3.vad.threshold = 0.9;
        assert_ne!(config1, config3);
    }
}

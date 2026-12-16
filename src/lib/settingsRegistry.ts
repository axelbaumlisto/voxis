/**
 * Settings Registry - Declarative settings definitions.
 *
 * OCP: Add settings without modifying SettingsPage.
 * DRY: Single source of truth for setting definitions.
 */

import {
  AUDIO_BOOST_OPTIONS,
  VAD_BACKEND_OPTIONS,
  BACKEND_OPTIONS,
  CLOUD_PROVIDER_OPTIONS,
  getHotkeyOptions,
  LANGUAGE_OPTIONS,
  OVERLAY_POSITION_OPTIONS,
  OVERLAY_SIZE_OPTIONS,
  WHISPER_MODEL_OPTIONS,
} from "./constants";
import type { AppConfig, LocalModelInfo } from "./commands";
import type { NumericRule } from "./validation";

export type WidgetType = "select" | "switch" | "input" | "password" | "hotkey" | "custom";

export interface SettingOption {
  label: string;
  value: string;
  /** Optional i18n key resolved at the render boundary; falls back to label. */
  labelKey?: string;
}

/**
 * Runtime context handed to registry predicates/options at render time.
 * `activeLocalModel` is the installed local model matching
 * `config.local_backend` when `config.active_provider === "local"`, else null.
 */
export interface SettingsGatingContext {
  config: AppConfig;
  activeLocalModel: LocalModelInfo | null;
}

/**
 * Whether transcription can actually run with the current config:
 * cloud requires a non-blank API key; local requires the configured model to
 * be installed (passed as `activeLocalModel` by the settings/History callers).
 *
 * Single source of truth for the first-run setup card, History guidance and
 * onboarding outcome (DRY: cloud/local semantics live in one place).
 */
export function isTranscriptionConfigured(
  ctx: Pick<SettingsGatingContext, "config" | "activeLocalModel">
): boolean {
  if (ctx.config.active_provider === "local") {
    return ctx.activeLocalModel !== null;
  }
  return ctx.config.api_key.trim().length > 0;
}

export interface SettingDefinition {
  key: string;
  label: string;
  /** i18n key for the label, resolved via t() at the render boundary. */
  labelKey?: string;
  widgetType: WidgetType;
  section: string;
  /** Static options array */
  options?: SettingOption[];
  /** Dynamic options function (called at render time). */
  getOptions?: (ctx?: SettingsGatingContext) => SettingOption[];
  placeholder?: string;
  description?: string;
  /** i18n key for the description, resolved via t() at the render boundary. */
  descriptionKey?: string;
  /** For custom widgets, the component name to render */
  customComponent?: string;
  /** Integer range metadata (client-side parity with Rust validate_config). */
  numeric?: NumericRule;
  /** Hide the setting when this returns false (default: always visible). */
  visibleWhen?: (ctx: SettingsGatingContext) => boolean;
  /** Disable the setting's control when this returns true (default: enabled). */
  disabledWhen?: (ctx: SettingsGatingContext) => boolean;
  /** i18n key (or resolver) for the note shown while the control is disabled. */
  getDisabledNoteKey?: (ctx: SettingsGatingContext) => string | undefined;
}

// =============================================================================
// Gating helpers (PLAN §4.10)
// =============================================================================

/** Cloud-only fields are hidden while the local provider is selected. */
const cloudOnly = (ctx: SettingsGatingContext): boolean =>
  ctx.config.active_provider !== "local";

const isLocalActive = (ctx: SettingsGatingContext): boolean =>
  ctx.config.active_provider === "local";

/** Restrict language choices to the active local model's advertised languages. */
export function getLanguageOptions(
  ctx?: SettingsGatingContext
): SettingOption[] {
  if (!ctx || !isLocalActive(ctx) || !ctx.activeLocalModel) {
    return LANGUAGE_OPTIONS;
  }
  const supported = new Set(ctx.activeLocalModel.languages);
  const filtered = LANGUAGE_OPTIONS.filter(
    (opt) => opt.value === "auto" || supported.has(opt.value)
  );
  // Always keep auto-detect reachable even for models with non-UI language codes.
  return filtered.length > 0
    ? filtered
    : LANGUAGE_OPTIONS.filter((opt) => opt.value === "auto");
}

// =============================================================================
// Settings Registry
// =============================================================================

export const SETTINGS_REGISTRY: SettingDefinition[] = [
  // Provider section
  {
    key: "active_provider",
    label: "Transcription source",
    labelKey: "settings.transcriptionSource",
    widgetType: "custom",
    section: "Provider",
    description:
      "Choose cloud transcription (Groq/OpenAI-compatible API) or an on-device model that runs inside Voxis.",
    descriptionKey: "settings.transcriptionSourceDesc",
    customComponent: "local-models-panel",
  },
  {
    key: "cloud_provider",
    visibleWhen: cloudOnly,
    label: "Provider",
    labelKey: "settings.provider",
    widgetType: "select",
    section: "Provider",
    options: CLOUD_PROVIDER_OPTIONS,
    description:
      "An informational label only. Transcription routing follows the Custom Endpoint URL field below when it is set; otherwise the default Groq endpoint is always used, regardless of this selection.",
    descriptionKey: "settings.cloudProviderDesc",
  },
  {
    key: "api_key",
    visibleWhen: cloudOnly,
    label: "API Key",
    labelKey: "settings.apiKey",
    widgetType: "password",
    section: "Provider",
    placeholder: "Enter API key",
  },
  {
    key: "model",
    visibleWhen: cloudOnly,
    label: "Model",
    labelKey: "settings.model",
    widgetType: "select",
    section: "Provider",
    options: WHISPER_MODEL_OPTIONS,
  },
  {
    key: "language",
    label: "Language",
    labelKey: "settings.language",
    widgetType: "select",
    section: "Provider",
    options: LANGUAGE_OPTIONS,
    getOptions: getLanguageOptions,
    disabledWhen: (ctx) => isLocalActive(ctx) && !ctx.activeLocalModel,
    getDisabledNoteKey: (ctx) =>
      isLocalActive(ctx) && !ctx.activeLocalModel
        ? "settings.localGating.localModelMissing"
        : undefined,
  },
  {
    key: "api_url_override",
    visibleWhen: cloudOnly,
    label: "Custom Endpoint URL (Advanced)",
    labelKey: "settings.apiUrlOverride",
    widgetType: "input",
    section: "Provider",
    placeholder: "https://your-server/v1/audio/transcriptions",
    description:
      "Point transcription at any OpenAI-compatible endpoint, such as a self-hosted transcription server. Leave blank to use the default Groq endpoint. See the self-hosted transcription setup docs for details.",
    descriptionKey: "settings.apiUrlOverrideDesc",
  },

  // Recording section
  {
    key: "hotkey",
    label: "Hotkey",
    labelKey: "settings.hotkey",
    widgetType: "select",
    section: "Recording",
    getOptions: getHotkeyOptions,
  },
  {
    key: "hotkey_hold_ms",
    label: "Hold Threshold (ms)",
    labelKey: "settings.hotkeyHoldMs",
    widgetType: "input",
    section: "Recording",
    numeric: { min: 0, max: 1000 },
    placeholder: "300",
    description:
      "Minimum hold time before recording starts. Short presses are treated as key combinations (e.g. Ctrl (Right) + R).",
    descriptionKey: "settings.hotkeyHoldMsDesc",
  },
  {
    key: "silence_timeout_ms",
    label: "Silence auto-stop (ms)",
    labelKey: "settings.silenceTimeoutMs",
    widgetType: "input",
    section: "Recording",
    numeric: { min: 5000, max: 300000, allowZero: true },
    placeholder: "60000",
    description:
      "Stop recording automatically after this much continuous silence. 5000-300000; 0 = off.",
    descriptionKey: "settings.silenceTimeoutMsDesc",
  },
  {
    key: "max_recording_ms",
    label: "Max recording length (ms)",
    labelKey: "settings.maxRecordingMs",
    widgetType: "input",
    section: "Recording",
    numeric: { min: 10000, max: 780000, allowZero: true },
    placeholder: "600000",
    description:
      "Hard cap on a single recording. 10000-780000 (~13 min, the transcription API limit); 0 = off (an absolute 30-min safety cap still applies).",
    descriptionKey: "settings.maxRecordingMsDesc",
  },
  {
    key: "shortcut_bindings",
    label: "Shortcut bindings",
    labelKey: "settings.shortcutBindings",
    widgetType: "custom",
    section: "Recording",
    description:
      "Map keys to different actions (raw transcribe / transcribe + LLM post-process). The legacy single Hotkey above stays for back-compat.",
    descriptionKey: "settings.shortcutBindingsDesc",
    customComponent: "shortcut-binding-list",
  },
  {
    key: "hotkey_mode",
    label: "Activation mode",
    labelKey: "settings.hotkeyMode",
    widgetType: "select",
    section: "Recording",
    description:
      "Hold: record while the key is held (legacy). Toggle: tap to start, tap again to stop — friendlier for long dictation.",
    descriptionKey: "settings.hotkeyModeDesc",
    options: [
      { label: "Hold (legacy)", labelKey: "settings.options.hotkeyModeHold", value: "hold" },
      { label: "Toggle (tap to start/stop)", labelKey: "settings.options.hotkeyModeToggle", value: "toggle" },
    ],
  },
  {
    key: "always_on_microphone",
    label: "Always-on microphone",
    labelKey: "settings.alwaysOnMicrophone",
    widgetType: "custom",
    section: "Recording",
    description:
      "Keep the audio capture stream alive between recordings to remove the cold-start delay on the first sample of each take.",
    descriptionKey: "settings.alwaysOnMicrophoneDesc",
    customComponent: "always-on-microphone",
  },
  {
    key: "audio_device",
    label: "Audio Device",
    labelKey: "settings.audioDevice",
    widgetType: "select",
    section: "Recording",
    options: [{ label: "Default", labelKey: "settings.options.audioDeviceDefault", value: "default" }],
  },

  // Output section
  {
    key: "auto_type",
    label: "Auto-type",
    labelKey: "settings.autoType",
    widgetType: "switch",
    section: "Output",
    description: "Automatically type transcribed text",
    descriptionKey: "settings.autoTypeDesc",
  },
  {
    key: "auto_enter",
    label: "Auto-enter",
    labelKey: "settings.autoEnter",
    widgetType: "switch",
    section: "Output",
    description: "Press Enter after typing",
    descriptionKey: "settings.autoEnterDesc",
  },
  {
    key: "append_trailing_space",
    label: "Append trailing space",
    labelKey: "settings.appendTrailingSpace",
    widgetType: "switch",
    section: "Output",
    description:
      "Add a single space after each dictation so consecutive recordings don't merge. No-op if the text already ends in whitespace.",
    descriptionKey: "settings.appendTrailingSpaceDesc",
  },
  {
    key: "translate_to_english",
    label: "Translate to English",
    labelKey: "settings.translateToEnglish",
    widgetType: "switch",
    section: "Output",
    description:
      "Ask Whisper to translate the audio to English instead of transcribing in the source language (Groq / OpenAI task=translate).",
    descriptionKey: "settings.translateToEnglishDesc",
    disabledWhen: (ctx) =>
      isLocalActive(ctx) && !(ctx.activeLocalModel?.capabilities.translate ?? false),
    getDisabledNoteKey: (ctx) =>
      isLocalActive(ctx) && !(ctx.activeLocalModel?.capabilities.translate ?? false)
        ? ctx.activeLocalModel
          ? "settings.localGating.translateUnsupported"
          : "settings.localGating.localModelMissing"
        : undefined,
  },
  {
    key: "auto_submit_key",
    label: "Auto-submit after typing",
    labelKey: "settings.autoSubmitKey",
    widgetType: "custom",
    section: "Output",
    description:
      "Press Enter (or Cmd/Super/Shift + Enter) after the transcription is typed so chat clients send the message without you touching the keyboard.",
    descriptionKey: "settings.autoSubmitKeyDesc",
    customComponent: "auto-submit-select",
  },
  {
    key: "audio_feedback",
    label: "Audio feedback",
    labelKey: "settings.audioFeedback",
    widgetType: "custom",
    section: "Output",
    description:
      "Short beeps on recording start, stop, and failure so you know the hotkey registered without looking at the overlay.",
    descriptionKey: "settings.audioFeedbackDesc",
    customComponent: "audio-feedback",
  },
  {
    key: "typing_delay",
    // Inert/hidden (plan Task 6): Rust ignores it and the control is removed
    // from the UI so invalid text cannot leak into save_config.
    visibleWhen: () => false,
    label: "Typing Delay (ms)",
    labelKey: "settings.typingDelay",
    widgetType: "input",
    section: "Output",
    placeholder: "12",
  },
  {
    key: "notifications",
    label: "Notifications",
    labelKey: "settings.notifications",
    widgetType: "switch",
    section: "Output",
    description: "Show desktop notifications",
    descriptionKey: "settings.notificationsDesc",
  },
  {
    key: "paste_shortcuts",
    label: "Paste Shortcuts",
    labelKey: "settings.pasteShortcuts",
    widgetType: "custom",
    section: "Output",
    customComponent: "paste-shortcut-checkboxes",
    description: "Keyboard shortcuts for paste (Linux only)",
    descriptionKey: "settings.pasteShortcutsDesc",
  },

  // Overlay section
  {
    key: "overlay.enabled",
    label: "Enabled",
    labelKey: "settings.overlayEnabled",
    widgetType: "switch",
    section: "Overlay",
    description: "Show recording overlay",
    descriptionKey: "settings.overlayEnabledDesc",
  },
  {
    key: "overlay.position",
    label: "Position",
    labelKey: "settings.overlayPosition",
    widgetType: "select",
    section: "Overlay",
    options: OVERLAY_POSITION_OPTIONS,
  },
  {
    key: "overlay.size",
    label: "Size",
    labelKey: "settings.overlaySize",
    widgetType: "select",
    section: "Overlay",
    options: OVERLAY_SIZE_OPTIONS,
  },
  {
    key: "overlay.margin",
    label: "Margin (px)",
    labelKey: "settings.overlayMargin",
    widgetType: "input",
    section: "Overlay",
    numeric: { min: -1000, max: 1000, signed: true },
    placeholder: "30",
  },
  {
    key: "overlay.audio_boost",
    label: "Audio Sensitivity",
    labelKey: "settings.audioSensitivity",
    widgetType: "select",
    section: "Overlay",
    description: "Waveform sensitivity (higher = more responsive for quiet mics)",
    descriptionKey: "settings.audioSensitivityDesc",
    options: AUDIO_BOOST_OPTIONS,
  },
  {
    key: "overlay.theme",
    label: "Theme",
    labelKey: "settings.theme",
    widgetType: "custom",
    section: "Overlay",
    description: "Visualization preset (built-in and custom themes)",
    descriptionKey: "settings.themeDesc",
    customComponent: "theme-select",
  },
  {
    key: "overlay.backend",
    label: "Backend",
    labelKey: "settings.overlayBackend",
    widgetType: "custom",
    section: "Overlay",
    description: "Overlay rendering backend (advanced)",
    descriptionKey: "settings.overlayBackendDesc",
    customComponent: "overlay-backend-select",
  },

  // VAD section
  {
    key: "vad.backend",
    label: "Voice Activity Detection",
    labelKey: "settings.vadBackend",
    widgetType: "select",
    section: "VAD",
    description: "Filter silence from recordings before transcription",
    descriptionKey: "settings.vadBackendDesc",
    options: VAD_BACKEND_OPTIONS,
  },
  {
    key: "vad.onset_frames",
    label: "Onset (frames)",
    labelKey: "settings.vadOnsetFrames",
    widgetType: "input",
    section: "VAD",
    numeric: { min: 0, max: 100 },
    description: "Consecutive voice frames required to trigger speech start (default: 3)",
    descriptionKey: "settings.vadOnsetFramesDesc",
    placeholder: "3",
  },
  {
    key: "vad.hangover_frames",
    label: "Hangover (frames)",
    labelKey: "settings.vadHangoverFrames",
    widgetType: "input",
    section: "VAD",
    numeric: { min: 0, max: 100 },
    description: "Silence frames tolerated before ending speech (default: 5)",
    descriptionKey: "settings.vadHangoverFramesDesc",
    placeholder: "5",
  },
  {
    key: "vad.prefill_frames",
    label: "Prefill (frames)",
    labelKey: "settings.vadPrefillFrames",
    widgetType: "input",
    section: "VAD",
    numeric: { min: 0, max: 100 },
    description: "Past frames included when speech starts (default: 6)",
    descriptionKey: "settings.vadPrefillFramesDesc",
    placeholder: "2",
  },

  // LLM section
  {
    key: "llm.enabled",
    label: "Enable LLM",
    labelKey: "settings.enableLlm",
    widgetType: "switch",
    section: "LLM",
    description: "Use LLM for grammar correction",
    descriptionKey: "settings.enableLlmDesc",
  },
  // OCP: Provider/model selection handled via custom widget
  {
    key: "llm.provider",
    label: "LLM Provider",
    labelKey: "settings.llmProvider",
    widgetType: "custom",
    section: "LLM",
    customComponent: "provider-select",
    description: "Select LLM provider and model",
    descriptionKey: "settings.llmProviderDesc",
  },
  {
    key: "llm.api_key",
    label: "LLM API Key",
    labelKey: "settings.llmApiKey",
    widgetType: "password",
    section: "LLM",
    placeholder: "Leave empty to use main API key",
  },
  {
    key: "llm.prompts",
    label: "Prompt templates",
    labelKey: "settings.llmPrompts",
    widgetType: "custom",
    section: "LLM",
    description:
      "Multiple named prompts for the LLM post-processor. The selected template wins; if none is selected the legacy llm.prompt string is used (back-compat).",
    descriptionKey: "settings.llmPromptsDesc",
    customComponent: "llm-prompt-manager",
  },

  // History / privacy section
  {
    key: "retention_period",
    label: "History retention",
    labelKey: "settings.retentionPeriod",
    widgetType: "select",
    section: "History",
    description:
      "Auto-delete old transcription history. 'Never' keeps everything; 'preserve_limit' keeps only the N most recent (see Recent Limit below).",
    descriptionKey: "settings.retentionPeriodDesc",
    options: [
      { label: "Never (keep everything)", labelKey: "settings.options.retentionNever", value: "never" },
      { label: "Only the N most recent", labelKey: "settings.options.retentionLimitOnly", value: "preserve_limit" },
      { label: "3 days", labelKey: "settings.options.retention3Days", value: "days_3" },
      { label: "2 weeks", labelKey: "settings.options.retention2Weeks", value: "weeks_2" },
      { label: "3 months", labelKey: "settings.options.retention3Months", value: "months_3" },
    ],
  },
  {
    key: "retention_limit",
    label: "Recent limit (preserve_limit policy)",
    labelKey: "settings.retentionLimit",
    widgetType: "input",
    section: "History",
    numeric: { min: 1, max: 4294967295 },
    disabledWhen: (ctx) => ctx.config.retention_period !== "preserve_limit",
    getDisabledNoteKey: (ctx) =>
      ctx.config.retention_period !== "preserve_limit"
        ? "settings.retentionLimitDisabled"
        : undefined,
    placeholder: "100",
    description:
      "How many recent entries to keep when 'History retention' is set to 'Only the N most recent'.",
    descriptionKey: "settings.retentionLimitDesc",
  },

  // Advanced section
  {
    key: "text_processing",
    label: "Text Processing",
    labelKey: "settings.textProcessing",
    widgetType: "switch",
    section: "Advanced",
    description: "Apply dictionary replacements",
    descriptionKey: "settings.textProcessingDesc",
  },
  {
    key: "debug",
    label: "Debug Mode",
    labelKey: "settings.debug",
    widgetType: "switch",
    section: "Advanced",
    description: "Enable debug logging",
    descriptionKey: "settings.debugDesc",
  },
  {
    key: "backend",
    label: "Display Backend",
    labelKey: "settings.backend",
    widgetType: "select",
    section: "Advanced",
    options: BACKEND_OPTIONS,
  },
  {
    key: "crash_diagnostics_status",
    label: "Crash Diagnostics",
    labelKey: "settings.crashDiagnostics",
    widgetType: "custom",
    section: "Advanced",
    description:
      "Shows local crash evidence when the previous run ended uncleanly or crash capture is unavailable.",
    descriptionKey: "settings.crashDiagnosticsDesc",
    customComponent: "crash-diagnostics-status",
  },
  {
    key: "export_diagnostics",
    label: "Export Diagnostics",
    labelKey: "settings.exportDiagnostics",
    widgetType: "custom",
    section: "Advanced",
    description:
      "Copy logs and debug files plus a redacted config summary into a local folder for troubleshooting. Nothing is sent anywhere; API keys and secrets are never included.",
    descriptionKey: "settings.exportDiagnosticsDesc",
    customComponent: "export-diagnostics",
  },
  {
    key: "check_for_update",
    label: "Check for Updates",
    labelKey: "settings.checkForUpdate",
    widgetType: "custom",
    section: "Advanced",
    description:
      "Check GitHub for a newer Voxis release. Runs only when you click — no automatic background checks.",
    descriptionKey: "settings.checkForUpdateDesc",
    customComponent: "check-for-update",
  },
  {
    key: "profile_share",
    label: "Share profile to device",
    labelKey: "settings.profileShare",
    widgetType: "custom",
    section: "Advanced",
    description:
      "Send your provider/model/guard/LLM/dictionary settings to another device via QR code (LAN) or an encrypted file. API keys travel encrypted; nothing is ever sent unencrypted or to a third-party service.",
    descriptionKey: "settings.profileShareDesc",
    customComponent: "profile-share",
  },
];

/**
 * Map raw section strings (used as registry grouping keys) to i18n keys.
 * Resolved via t() at the render boundary (Section.tsx).
 */
export const SECTION_KEY_MAP: Record<string, string> = {
  Provider: "settings.sections.provider",
  Recording: "settings.sections.recording",
  Output: "settings.sections.output",
  Overlay: "settings.sections.overlay",
  VAD: "settings.sections.vad",
  LLM: "settings.sections.llm",
  History: "settings.sections.history",
  Advanced: "settings.sections.advanced",
};

/**
 * Get unique section names in order of appearance.
 */
export function getSections(): string[] {
  const seen = new Set<string>();
  const sections: string[] = [];
  for (const setting of SETTINGS_REGISTRY) {
    if (!seen.has(setting.section)) {
      seen.add(setting.section);
      sections.push(setting.section);
    }
  }
  return sections;
}

/**
 * Get settings for a specific section.
 */
export function getSettingsBySection(section: string): SettingDefinition[] {
  return SETTINGS_REGISTRY.filter((s) => s.section === section);
}

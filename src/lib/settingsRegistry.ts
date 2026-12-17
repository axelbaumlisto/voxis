/**
 * Settings Registry - Declarative settings definitions.
 *
 * OCP: Add settings without modifying SettingsPage.
 * DRY: Single source of truth for setting definitions.
 */

import {
  VAD_BACKEND_OPTIONS,
  BACKEND_OPTIONS,
  getHotkeyOptions,
  LANGUAGE_OPTIONS,
  OVERLAY_POSITION_OPTIONS,
  WHISPER_MODEL_OPTIONS,
} from "./constants";
import { isMac } from "./platform";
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

/**
 * Canonical overlay on/off state for the single merged Overlay toggle.
 *
 * `overlay.enabled` is the canonical field; `overlay.backend` is kept in sync
 * on Save (`on` -> `webview`, `off` -> `none`). When reading legacy configs,
 * any non-`"none"` backend value counts as enabled (matching the runtime gate
 * in `overlay_native`: `enabled && backend != "none"`).
 */
export function resolveOverlayEnabled(config: AppConfig): boolean {
  return config.overlay.enabled && config.overlay.backend !== "none";
}

/**
 * Keep `overlay.backend` synchronized with the canonical `overlay.enabled`
 * field: on -> `webview`, off -> `none`.
 */
export function syncOverlayEnabled(
  overlay: AppConfig["overlay"],
  enabled: boolean
): AppConfig["overlay"] {
  return {
    ...overlay,
    enabled,
    backend: enabled ? "webview" : "none",
  };
}

/**
 * Canonical VAD on/off state for the single "Voice activity filter (skip
 * silence)" toggle. OFF when either the legacy `enabled=false` or backend
 * `"none"` is stored (legacy `enabled=true, backend="none"` reads as OFF,
 * matching `build_vad`'s runtime gate).
 */
export function resolveVadEnabled(
  vad: Pick<AppConfig["vad"], "enabled" | "backend"> | undefined | null
): boolean {
  if (!vad) return false;
  return Boolean(vad.enabled) && (vad.backend ?? "none") !== "none";
}

/**
 * Apply the VAD toggle to BOTH persisted fields (`vad.enabled` + `vad.backend`):
 * ON -> `enabled=true`, backend `silero` (the Silero ONNX model is bundled with
 * the app; `build_vad` degrades gracefully to no filtering if it cannot load);
 * OFF -> `enabled=false`, backend `none`.
 */
export function applyVadToggle(
  vad: AppConfig["vad"],
  enabled: boolean
): AppConfig["vad"] {
  if (!enabled) {
    return { ...(vad as AppConfig["vad"]), enabled: false, backend: "none" };
  }
  return {
    ...(vad as AppConfig["vad"]),
    enabled: true,
    backend: "silero",
  };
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
  /**
   * @deprecated English fallback only; the UI renders `placeholderKey` when
   * present (localized input/password fields must set `placeholderKey`).
   */
  placeholder?: string;
  /** Optional i18n key for the placeholder, resolved at render time. */
  placeholderKey?: string;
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

/** LLM sub-controls are hidden while LLM post-processing is disabled. */
const llmEnabled = (ctx: SettingsGatingContext): boolean =>
  Boolean(ctx.config.llm?.enabled);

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
  // ===========================================================================
  // 1. Transcription
  // ===========================================================================
  {
    key: "active_provider",
    label: "Transcription source",
    labelKey: "settings.transcriptionSource",
    widgetType: "custom",
    section: "Transcription",
    description:
      "Choose cloud transcription (Groq/OpenAI-compatible API) or an on-device model that runs inside Voxis.",
    descriptionKey: "settings.transcriptionSourceDesc",
    customComponent: "local-models-panel",
  },
  {
    key: "api_key",
    visibleWhen: cloudOnly,
    label: "API Key",
    labelKey: "settings.apiKey",
    widgetType: "password",
    section: "Transcription",
    placeholder: "Enter API key", // @deprecated English fallback; UI uses placeholderKey
    placeholderKey: "settings.apiKeyPlaceholder",
  },
  {
    key: "model",
    visibleWhen: cloudOnly,
    label: "Model",
    labelKey: "settings.model",
    widgetType: "select",
    section: "Transcription",
    options: WHISPER_MODEL_OPTIONS,
  },
  {
    key: "language",
    label: "Language",
    labelKey: "settings.language",
    widgetType: "select",
    section: "Transcription",
    options: LANGUAGE_OPTIONS,
    getOptions: getLanguageOptions,
    disabledWhen: (ctx) => isLocalActive(ctx) && !ctx.activeLocalModel,
    getDisabledNoteKey: (ctx) =>
      isLocalActive(ctx) && !ctx.activeLocalModel
        ? "settings.localGating.localModelMissing"
        : undefined,
  },
  {
    key: "translate_to_english",
    label: "Translate to English",
    labelKey: "settings.translateToEnglish",
    widgetType: "switch",
    section: "Transcription",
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
    key: "api_url_override",
    visibleWhen: cloudOnly,
    label: "Custom Endpoint URL",
    labelKey: "settings.apiUrlOverride",
    widgetType: "input",
    section: "Transcription",
    placeholder: "https://your-server/v1/audio/transcriptions",
    placeholderKey: "settings.apiUrlOverridePlaceholder",
    description:
      "Point transcription at any OpenAI-compatible endpoint, such as a self-hosted transcription server. Leave blank to use the default Groq endpoint.",
    descriptionKey: "settings.apiUrlOverrideDesc",
  },

  // ===========================================================================
  // 2. Recording & Hotkey
  // ===========================================================================
  {
    key: "hotkey",
    label: "Hotkey",
    labelKey: "settings.hotkey",
    widgetType: "select",
    section: "Recording",
    getOptions: getHotkeyOptions,
  },
  {
    key: "hotkey_mode",
    label: "Activation mode",
    labelKey: "settings.hotkeyMode",
    widgetType: "select",
    section: "Recording",
    description:
      "Hold to talk records while the key is held. Toggle starts on tap and stops on the next tap — friendlier for long dictation.",
    descriptionKey: "settings.hotkeyModeDesc",
    options: [
      { label: "Hold to talk", labelKey: "settings.options.hotkeyModeHold", value: "hold" },
      { label: "Toggle (tap to start/stop)", labelKey: "settings.options.hotkeyModeToggle", value: "toggle" },
    ],
  },
  {
    key: "audio_device",
    label: "Audio Device",
    labelKey: "settings.audioDevice",
    widgetType: "select",
    section: "Recording",
    options: [{ label: "Default", labelKey: "settings.options.audioDeviceDefault", value: "default" }],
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
    key: "vad.enabled",
    label: "Voice activity filter (skip silence)",
    labelKey: "settings.vadToggle",
    widgetType: "switch",
    section: "Recording",
    description:
      "Remove silence from recordings before transcription. Writes both the VAD switch and its bundled Silero backend.",
    descriptionKey: "settings.vadToggleDesc",
  },

  // ===========================================================================
  // 3. Output
  // ===========================================================================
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

  // LLM post-processing card — visible under Output; derived rows collapse
  // while the master switch is off.
  {
    key: "llm.enabled",
    label: "LLM post-processing",
    labelKey: "settings.llmPostProcessing",
    widgetType: "switch",
    section: "Output",
    description: "Fix grammar and punctuation with an LLM after transcription",
    descriptionKey: "settings.llmPostProcessingDesc",
  },
  {
    key: "llm.provider",
    label: "LLM Provider",
    labelKey: "settings.llmProvider",
    widgetType: "custom",
    section: "Output",
    customComponent: "provider-select",
    description: "Select LLM provider, model, and custom providers",
    descriptionKey: "settings.llmProviderDesc",
    visibleWhen: llmEnabled,
  },
  {
    key: "llm.api_key",
    label: "LLM API Key",
    labelKey: "settings.llmApiKey",
    widgetType: "password",
    section: "Output",
    placeholder: "Required for LLM post-processing", // @deprecated English fallback; UI uses placeholderKey
    placeholderKey: "settings.llmApiKeyPlaceholder",
    description:
      "Required for LLM post-processing. If left empty, only dictionary suggestion generation falls back to your main transcription API key.",
    descriptionKey: "settings.llmApiKeyDesc",
    visibleWhen: llmEnabled,
  },
  {
    key: "llm.prompts",
    label: "Prompt templates",
    labelKey: "settings.llmPrompts",
    widgetType: "custom",
    section: "Output",
    description:
      "Multiple named prompts for the LLM post-processor. The selected template wins; if none is selected the legacy llm.prompt string is used (back-compat).",
    descriptionKey: "settings.llmPromptsDesc",
    customComponent: "llm-prompt-manager",
    visibleWhen: llmEnabled,
  },

  // ===========================================================================
  // 4. Overlay
  // ===========================================================================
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
    key: "overlay.margin",
    label: "Margin (px)",
    labelKey: "settings.overlayMargin",
    widgetType: "input",
    section: "Overlay",
    numeric: { min: -1000, max: 1000, signed: true },
    placeholder: "30",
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

  // ===========================================================================
  // 5. History & Privacy
  // ===========================================================================
  {
    key: "history_enabled",
    label: "Save transcription history",
    labelKey: "settings.historyEnabled",
    widgetType: "switch",
    section: "History",
    description:
      "Store transcriptions in History so you can review, copy, and search them later.",
    descriptionKey: "settings.historyEnabledDesc",
  },
  {
    key: "retention_period",
    label: "History retention",
    labelKey: "settings.retentionPeriod",
    widgetType: "select",
    section: "History",
    description:
      "Auto-delete old transcription history. 'Never' keeps everything; 'Only the N most recent' keeps just the newest entries.",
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
    label: "Recent limit",
    labelKey: "settings.retentionLimit",
    widgetType: "input",
    section: "History",
    numeric: { min: 1, max: 4294967295, wideBounds: true },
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

  // ===========================================================================
  // 6. Advanced & About (collapsed by default)
  // ===========================================================================
  {
    key: "vad.backend",
    label: "Voice Activity Detection",
    labelKey: "settings.vadBackend",
    widgetType: "select",
    section: "Advanced",
    description: "Filter silence from recordings before transcription",
    descriptionKey: "settings.vadBackendDesc",
    options: VAD_BACKEND_OPTIONS,
  },
  {
    key: "vad.onset_frames",
    label: "Onset (frames)",
    labelKey: "settings.vadOnsetFrames",
    widgetType: "input",
    section: "Advanced",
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
    section: "Advanced",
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
    section: "Advanced",
    numeric: { min: 0, max: 100 },
    description: "Past frames included when speech starts (default: 6)",
    descriptionKey: "settings.vadPrefillFramesDesc",
    placeholder: "6",
  },
  {
    key: "silence_timeout_ms",
    label: "Silence auto-stop (ms)",
    labelKey: "settings.silenceTimeoutMs",
    widgetType: "input",
    section: "Advanced",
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
    section: "Advanced",
    numeric: { min: 10000, max: 780000, allowZero: true },
    placeholder: "600000",
    description:
      "Hard cap on a single recording. 10000-780000 (~13 min, the transcription API limit); 0 = off (an absolute 30-min safety cap still applies).",
    descriptionKey: "settings.maxRecordingMsDesc",
  },
  {
    key: "min_recording_ms",
    label: "Minimum recording length (ms)",
    labelKey: "settings.minRecordingMs",
    widgetType: "input",
    section: "Advanced",
    numeric: { min: 0, max: 10000 },
    placeholder: "300",
    description:
      "Recordings shorter than this are discarded before transcription. Default: 300 ms.",
    descriptionKey: "settings.minRecordingMsDesc",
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
    key: "paste_shortcuts",
    label: "Paste Shortcuts",
    labelKey: "settings.pasteShortcuts",
    widgetType: "custom",
    section: "Advanced",
    customComponent: "paste-shortcut-checkboxes",
    description: "Keyboard shortcuts for paste (Linux only)",
    descriptionKey: "settings.pasteShortcutsDesc",
  },
  {
    key: "always_on_microphone",
    label: "Always-on microphone",
    labelKey: "settings.alwaysOnMicrophone",
    widgetType: "custom",
    section: "Advanced",
    description:
      "Keep the audio capture stream alive between recordings to remove the cold-start delay on the first sample of each take.",
    descriptionKey: "settings.alwaysOnMicrophoneDesc",
    customComponent: "always-on-microphone",
    disabledWhen: () => !isMac(),
    getDisabledNoteKey: () =>
      !isMac() ? "settings.alwaysOnMicrophoneUnsupported" : undefined,
  },
  {
    key: "profile_share",
    label: "Export profile",
    labelKey: "settings.profileShare",
    widgetType: "custom",
    section: "Advanced",
    description:
      "Export your settings to an encrypted file to move them to another device. API keys travel encrypted; nothing is sent anywhere.",
    descriptionKey: "settings.profileShareDesc",
    customComponent: "profile-share",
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
    key: "run_onboarding_again",
    label: "Run onboarding again",
    labelKey: "settings.runOnboardingAgain",
    widgetType: "custom",
    section: "Advanced",
    description:
      "Reopens the first-run wizard without changing your settings.",
    descriptionKey: "settings.runOnboardingAgainDesc",
    customComponent: "run-onboarding-again",
  },
  {
    key: "quit_app",
    label: "Quit Voxis",
    labelKey: "settings.quitApp",
    widgetType: "custom",
    section: "Advanced",
    description:
      "Closing the window hides Voxis to the system tray while a tray icon is available; on systems without a tray, closing quits. Quit exits Voxis completely.",
    descriptionKey: "settings.quitAppDesc",
    customComponent: "quit-app",
  },
];

/**
 * Map raw section strings (used as registry grouping keys) to i18n keys.
 * Resolved via t() at the render boundary (Section.tsx).
 */
export const SECTION_KEY_MAP: Record<string, string> = {
  Transcription: "settings.sections.transcription",
  Recording: "settings.sections.recording",
  Output: "settings.sections.output",
  Overlay: "settings.sections.overlay",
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

/**
 * Centralized constants for the application.
 *
 * DRY: Single source of truth for UI labels and values.
 * Keep in sync with src-tauri/src/config/consts.rs for validation.
 */

import { formatHotkey, hotkeyLabelKey } from "./status";
import { isMac } from "./platform";

// =============================================================================
// Types
// =============================================================================

export interface SelectOption {
  label: string;
  value: string;
  /** Optional i18n key resolved at the render boundary; falls back to label. */
  labelKey?: string;
}

export const LANGUAGE_OPTIONS: SelectOption[] = [
  { label: "Auto-detect", labelKey: "settings.options.languageAuto", value: "auto" },
  { label: "Russian", labelKey: "settings.options.languageRu", value: "ru" },
  { label: "English", labelKey: "settings.options.languageEn", value: "en" },
  { label: "German", labelKey: "settings.options.languageDe", value: "de" },
  { label: "French", labelKey: "settings.options.languageFr", value: "fr" },
  { label: "Spanish", labelKey: "settings.options.languageEs", value: "es" },
  { label: "Chinese", labelKey: "settings.options.languageZh", value: "zh" },
  { label: "Japanese", labelKey: "settings.options.languageJa", value: "ja" },
  { label: "Korean", labelKey: "settings.options.languageKo", value: "ko" },
  { label: "Portuguese", labelKey: "settings.options.languagePt", value: "pt" },
  { label: "Italian", labelKey: "settings.options.languageIt", value: "it" },
  { label: "Dutch", labelKey: "settings.options.languageNl", value: "nl" },
  { label: "Polish", labelKey: "settings.options.languagePl", value: "pl" },
  { label: "Ukrainian", labelKey: "settings.options.languageUk", value: "uk" },
];

// =============================================================================
// Backend Options
// =============================================================================

export const BACKEND_OPTIONS: SelectOption[] = [
  { label: "Auto", labelKey: "settings.options.backendAuto", value: "auto" },
  { label: "X11", labelKey: "settings.options.backendX11", value: "x11" },
  { label: "Wayland", labelKey: "settings.options.backendWayland", value: "wayland" },
  { label: "macOS", labelKey: "settings.options.backendMacos", value: "darwin" },
  { label: "Windows", labelKey: "settings.options.backendWindows", value: "windows" },
];

// =============================================================================
// Defaults
// =============================================================================

/** Default recording hotkey (matches backend `DEFAULT_HOTKEY`). */
export const DEFAULT_HOTKEY = "ctrl_r";

// =============================================================================
// Overlay Options
// =============================================================================

export const OVERLAY_POSITION_OPTIONS: SelectOption[] = [
  { label: "Bottom Left", labelKey: "settings.options.posBottomLeft", value: "bottom_left" },
  { label: "Bottom Right", labelKey: "settings.options.posBottomRight", value: "bottom_right" },
  { label: "Bottom Center", labelKey: "settings.options.posBottomCenter", value: "bottom_center" },
  { label: "Top Left", labelKey: "settings.options.posTopLeft", value: "top_left" },
  { label: "Top Right", labelKey: "settings.options.posTopRight", value: "top_right" },
  { label: "Top Center", labelKey: "settings.options.posTopCenter", value: "top_center" },
  { label: "Center", labelKey: "settings.options.posCenter", value: "center" },
  { label: "Left Center", labelKey: "settings.options.posLeftCenter", value: "left_center" },
  { label: "Right Center", labelKey: "settings.options.posRightCenter", value: "right_center" },
];

// =============================================================================
// VAD Options
// =============================================================================

export const VAD_BACKEND_OPTIONS: SelectOption[] = [
  { label: "Off (no filtering)", labelKey: "settings.options.vadOff", value: "none" },
  { label: "Threshold (simple RMS)", labelKey: "settings.options.vadThreshold", value: "threshold" },
  // "Silero" is a proper noun (ML model name); only the descriptive suffix is translated.
  { label: "Silero (ML model)", labelKey: "settings.options.vadSilero", value: "silero" },
];

// =============================================================================
// Hotkey Options
// =============================================================================

// Hotkey ids shared with the backend; labels come from the single display
// formatter/i18n table so the select, status bar and onboarding always agree.
const HOTKEY_VALUES = [
  "ctrl_r",
  "ctrl_l",
  "alt_r",
  "alt_l",
  "super_r",
  "super_l",
  "f12",
  "f11",
  "f10",
  "f9",
  "f8",
] as const;

/** Get hotkey options with localized label keys and EN fallback labels. */
export function getHotkeyOptions(): SelectOption[] {
  const mac = isMac();
  return HOTKEY_VALUES.map((value) => ({
    label: formatHotkey(value, mac),
    labelKey: hotkeyLabelKey(value, mac),
    value,
  }));
}

// =============================================================================
// Provider Options
// =============================================================================

export const WHISPER_MODEL_OPTIONS: SelectOption[] = [
  { label: "whisper-large-v3", value: "whisper-large-v3" },
  { label: "whisper-large-v3-turbo", value: "whisper-large-v3-turbo" },
];

// =============================================================================
// Learning Mode Options
// =============================================================================

export const LEARNING_MODE_OPTIONS: SelectOption[] = [
  { label: "Disabled", value: "disabled" },
  { label: "Pending (manual)", value: "pending" },
  { label: "Auto", value: "auto" },
];

// =============================================================================
// Paste Shortcut Options (Linux only)
// =============================================================================

export const PASTE_SHORTCUT_OPTIONS: SelectOption[] = [
  { label: "Ctrl+Shift+V", value: "ctrl_shift_v" },
  { label: "Ctrl+V", value: "ctrl_v" },
  { label: "Shift+Insert", value: "shift_insert" },
];

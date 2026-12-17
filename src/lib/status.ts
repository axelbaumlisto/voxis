/**
 * Status utilities for recording state display.
 *
 * DRY: Shared by Layout.tsx (status bar). Stale errors never override an
 * active Recording/Transcribing status; the single error surface strips
 * prefixes and sanitizes details so the UI never shows `! !` or raw paths.
 */

import type { TFunction } from "i18next";
import { describeError, getErrorMessage } from "./errors";
import { isMac } from "./platform";

export type RecordingState = "idle" | "recording" | "transcribing";

export interface StatusInfo {
  state: RecordingState;
  error: unknown;
  hotkey: string;
  /** Pre-resolved error text (e.g. from `describeError`) so the status bar
   *  and error surface always show the same localized message. */
  errorText?: string;
}

/**
 * Get CSS class for status bar based on state/error.
 * Priority: Recording/Transcribing > error > idle.
 */
export function getStatusClass(state: RecordingState, error: unknown): string {
  if (state === "recording" || state === "transcribing") return state;
  if (error) return "error";
  return state;
}

/**
 * Get status text to display.
 * Accepts optional t() function for i18n; falls back to English.
 * Priority: Recording/Transcribing > error > ready.
 */
export function getStatusText(info: StatusInfo, t?: TFunction): string {
  const { state, error, hotkey } = info;

  if (state === "recording") {
    return t ? t("status.recording", { hotkey }) : `REC  Recording...  Release ${hotkey} to stop`;
  }

  if (state === "transcribing") {
    return t ? t("status.transcribing") : "Transcribing...  Please wait";
  }

  if (error) {
    if (info.errorText !== undefined) return info.errorText;
    return t ? describeError(t, error).text : getErrorMessage(error);
  }

  return t ? t("status.ready", { hotkey }) : `Ready  Press ${hotkey} to record`;
}

/**
 * Get status icon character.
 * Priority: Recording/Transcribing > error > idle. Error uses a distinct
 * cross glyph (never `!`) so the text is not double-prefixed.
 */
export function getStatusIcon(state: RecordingState, error: unknown): string {
  if (state === "recording") return "\u25CF"; // filled circle
  if (state === "transcribing") return "\u25D0"; // half circle
  if (error) return "\u2715"; // multiplication x
  return "\u25CB"; // empty circle
}

/**
 * Format hotkey string for display.
 * Converts backend format (ctrl_r, f12) to display format (Ctrl (Right), F12).
 * On macOS the Super modifier is shown as Cmd (same naming as AutoSubmit).
 */
export function formatHotkey(hotkeyStr: string, mac = false): string {
  return hotkeyStr
    .replace(/_r$/i, " (Right)")
    .replace(/_l$/i, " (Left)")
    .replace(/^ctrl/i, "Ctrl")
    .replace(/^alt/i, "Alt")
    .replace(/^shift/i, "Shift")
    .replace(/^super/i, mac ? "Cmd" : "Super")
    .replace(/^f(\d+)$/i, "F$1");
}

/**
 * i18n key for a hotkey label. Only the macOS Super labels have a platform
 * override (`hotkeys.mac.*` = Cmd); every other key lives in `hotkeys.*`.
 * Shared by formatHotkeyForDisplay and getHotkeyOptions so the status bar,
 * onboarding and Settings select always resolve the same key.
 */
export function hotkeyLabelKey(hotkeyStr: string, mac: boolean): string {
  const id = hotkeyStr.toLowerCase();
  return mac && (id === "super_r" || id === "super_l")
    ? `hotkeys.mac.${id}`
    : `hotkeys.${id}`;
}

/**
 * Localized hotkey display label (single source for Settings hotkey select,
 * status bar, onboarding and the Hold threshold description). Falls back to
 * the English formatter when a key or translator is unavailable.
 */
export function formatHotkeyForDisplay(
  hotkeyStr: string,
  t?: TFunction
): string {
  const mac = isMac();
  if (t) {
    const key = hotkeyLabelKey(hotkeyStr, mac);
    const translated = t(key);
    if (translated && translated !== key) return translated;
  }
  return formatHotkey(hotkeyStr, mac);
}

/**
 * Format hotkey for the status bar (simpler version with + notation).
 */
export function formatHotkeySimple(hotkeyStr: string): string {
  return hotkeyStr
    .replace(/_/g, "+")
    .replace(/ctrl/gi, "Ctrl")
    .replace(/alt/gi, "Alt")
    .replace(/shift/gi, "Shift")
    .replace(/super/gi, "Super");
}

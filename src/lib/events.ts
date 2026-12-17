/**
 * Shared Tauri event names for the Settings unsaved-changes handshake and
 * backend-driven updates. Keeps the wire names in one place on the frontend;
 * the Rust side emits/listens to the same literals.
 */
export const APP_EVENTS = {
  /** SettingsPage -> Rust: whether the form has unsaved changes. */
  settingsDirtyChanged: "settings-dirty-changed",
  /** Rust -> SettingsPage: guarded window close request (payload: request id). */
  closeRequested: "app://close-requested",
  /** Rust -> SettingsPage: guarded explicit quit request (payload: request id). */
  quitRequested: "app://quit-requested",
  /** SettingsPage -> Rust: request token acknowledged (disarms hang timer). */
  closeRequestAck: "app://close-request-ack",
  /** SettingsPage -> Rust: user confirmed discarding edits / exiting. */
  exitConfirmed: "app://exit-confirmed",
  /** SettingsPage -> Rust: user cancelled or page unmounted before exiting. */
  exitCancelled: "app://exit-cancelled",
  /** Rust -> SettingsPage: LLM toggle changed from the tray menu. */
  llmEnabledChanged: "llm-enabled-changed",
  /** SettingsPage -> Rust: UI language changed (tray menu/tooltip rebuild). */
  uiLanguageChanged: "ui-language-changed",
} as const;

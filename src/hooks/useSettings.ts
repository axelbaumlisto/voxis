import { useState, useCallback, useEffect, useRef } from "react";
import { getConfig, saveConfig, AppConfig } from "../lib/commands";
import { AppErrorPayload, normalizeError } from "../lib/errors";
import { withRetry } from "../lib/retry";

/** How long the transient "Saved" confirmation stays visible. */
const SAVED_CONFIRMATION_MS = 3000;

/**
 * Settings error state: structured payloads keep their `code` so the page can
 * localize them via `describeError` (e.g. `config_validation`); legacy
 * unstructured errors remain sanitized detail strings.
 */
type SettingsError = string | AppErrorPayload;

/** UI state for settings (consolidated - DRY). */
interface SettingsUIState {
  loading: boolean;
  error: SettingsError | null;
  saving: boolean;
}

interface UseSettingsResult {
  config: AppConfig | null;
  loading: boolean;
  error: SettingsError | null;
  saving: boolean;
  /** True briefly after a successful save (transient "Saved" confirmation). */
  saved: boolean;
  updateConfig: (updates: Partial<AppConfig>) => void;
  updateNestedConfig: (path: string, value: unknown) => void;
  /**
   * Record that backend commands have already persisted `updates` to
   * config.db, so `originalConfig` stays in sync and `hasChanges` does not
   * get stuck true after a command-driven provider/model change.
   */
  markConfigSaved: (updates: Partial<AppConfig>) => void;
  save: () => Promise<void>;
  reload: () => Promise<void>;
  hasChanges: boolean;
}

/**
 * Helper to set nested value in AppConfig using dot notation path.
 * KISS: Uses spread operator for cleaner nested updates.
 */
function setNestedValue(
  obj: AppConfig,
  path: string,
  value: unknown
): AppConfig {
  const parts = path.split(".");
  if (parts.length === 1) {
    return { ...obj, [path]: value } as AppConfig;
  }

  const [parent, child] = parts;
  const parentObj = obj[parent as keyof AppConfig];
  if (typeof parentObj === "object" && parentObj !== null) {
    return {
      ...obj,
      [parent]: {
        ...(parentObj as Record<string, unknown>),
        [child]: value,
      },
    };
  }
  return obj;
}

/**
 * Hook for managing app settings.
 * Loads config on mount with retry, tracks changes, and saves to backend.
 * DRY: Consolidates loading/error/saving into single UI state object.
 */
export function useSettings(): UseSettingsResult {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [originalConfig, setOriginalConfig] = useState<AppConfig | null>(null);
  // DRY: Consolidated UI state
  const [ui, setUi] = useState<SettingsUIState>({
    loading: true,
    error: null,
    saving: false,
  });
  const [saved, setSaved] = useState(false);
  const savedTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const clearSavedTimer = useCallback(() => {
    if (savedTimerRef.current !== null) {
      clearTimeout(savedTimerRef.current);
      savedTimerRef.current = null;
    }
  }, []);

  useEffect(() => clearSavedTimer, [clearSavedTimer]);

  const flashSaved = useCallback(() => {
    clearSavedTimer();
    setSaved(true);
    savedTimerRef.current = setTimeout(() => {
      setSaved(false);
      savedTimerRef.current = null;
    }, SAVED_CONFIRMATION_MS);
  }, [clearSavedTimer]);

  // Load with retry logic for initial Tauri IPC readiness (DRY: uses withRetry)
  const load = useCallback(async () => {
    clearSavedTimer();
    setSaved(false);
    setUi((prev) => ({ ...prev, loading: true, error: null }));

    try {
      const cfg = await withRetry(() => getConfig(), {
        maxRetries: 3,
        delay: 100,
      });
      setConfig(cfg);
      setOriginalConfig(cfg);
    } catch (err) {
      setUi((prev) => ({ ...prev, error: normalizeError(err) }));
    } finally {
      setUi((prev) => ({ ...prev, loading: false }));
    }
  }, [clearSavedTimer]);

  useEffect(() => {
    load();
  }, [load]);

  const updateConfig = useCallback(
    (updates: Partial<AppConfig>) => {
      clearSavedTimer();
      setSaved(false);
      // Editing clears a stale save/load error from a previous attempt.
      setUi((prev) => (prev.error ? { ...prev, error: null } : prev));
      setConfig((prev) => (prev ? { ...prev, ...updates } : null));
    },
    [clearSavedTimer]
  );

  /**
   * Update nested config value using dot notation path.
   * e.g., "overlay.enabled" -> config.overlay.enabled
   * KISS: Uses simple helper function for nested updates.
   */
  const updateNestedConfig = useCallback(
    (path: string, value: unknown) => {
      clearSavedTimer();
      setSaved(false);
      // Editing clears a stale save/load error from a previous attempt.
      setUi((prev) => (prev.error ? { ...prev, error: null } : prev));
      setConfig((prev) => {
        if (!prev) return null;
        return setNestedValue(prev, path, value);
      });
    },
    [clearSavedTimer]
  );

  const markConfigSaved = useCallback((updates: Partial<AppConfig>) => {
    setOriginalConfig((prev) => (prev ? { ...prev, ...updates } : prev));
  }, []);

  const save = useCallback(async () => {
    if (!config) return;
    clearSavedTimer();
    setSaved(false);
    setUi((prev) => ({ ...prev, saving: true, error: null }));
    try {
      await saveConfig(config);
      setOriginalConfig(config);
      flashSaved();
      // Emit custom event for Layout to pick up
      window.dispatchEvent(new CustomEvent("config-saved"));
    } catch (err) {
      setUi((prev) => ({ ...prev, error: normalizeError(err) }));
      throw err;
    } finally {
      setUi((prev) => ({ ...prev, saving: false }));
    }
  }, [config, clearSavedTimer, flashSaved]);

  const hasChanges =
    config !== null &&
    originalConfig !== null &&
    JSON.stringify(config) !== JSON.stringify(originalConfig);

  return {
    config,
    loading: ui.loading,
    error: ui.error,
    saving: ui.saving,
    saved,
    updateConfig,
    updateNestedConfig,
    markConfigSaved,
    save,
    reload: load,
    hasChanges,
  };
}

/**
 * Module-level registration of the mounted Settings unsaved-changes guard so
 * non-anchor navigation (keyboard shortcuts in Layout) can route through the
 * same confirm dialog. One Settings page is mounted at a time.
 */
interface SettingsLeaveGuardRegistration {
  isDirty: () => boolean;
  isConfirmOpen: () => boolean;
  requestLeave: (proceed: () => void) => void;
}

let activeSettingsLeaveGuard: SettingsLeaveGuardRegistration | null = null;

/**
 * Run a navigation action through the mounted Settings unsaved-changes guard.
 *
 * - No Settings guard mounted / clean Settings: run `proceed` immediately.
 * - Dirty Settings: show the in-page confirm dialog instead of discarding.
 * - Confirm dialog already open: ignore further navigation shortcuts so they
 *   cannot silently replace the pending destination.
 */
export function runGuardedSettingsNavigation(proceed: () => void): void {
  const guard = activeSettingsLeaveGuard;
  if (!guard) {
    proceed();
    return;
  }
  if (guard.isConfirmOpen()) return;
  if (!guard.isDirty()) {
    proceed();
    return;
  }
  guard.requestLeave(proceed);
}

/** API for the in-page unsaved-changes confirmation (used by SettingsPage and T9). */
export interface UnsavedChangesGuard {
  /** True while the in-page confirmation dialog should be shown. */
  isConfirmOpen: boolean;
  /**
   * Run `proceed` immediately when clean, otherwise show the in-page confirm
   * dialog and run `proceed` only after the user confirms discarding changes.
   */
  requestLeave: (proceed: () => void) => void;
  /** Discard unsaved changes and run the pending leave action. */
  confirmLeave: () => void;
  /** Keep editing; drop the pending leave action. */
  cancelLeave: () => void;
}

/**
 * Unsaved-changes guard for Settings.
 *
 * Returns an in-page confirmation API (no native dialog) and installs
 * lightweight browser-level guards while `dirty` is true:
 * - `beforeunload` for window close/reload (native browser prompt only)
 * - capture-phase `click` on in-app links (React Router NavLinks)
 * - capture-phase `Escape` outside inputs/dialogs, aligned with
 *   `keyboardShortcuts.ts` (which skips only input/textarea, so select/button/
 *   contenteditable must also be guarded)
 *
 * Popstate interception is intentionally not attempted: the app runs on
 * `<BrowserRouter>` (data-router blockers need `createBrowserRouter`), and by
 * the time `popstate` fires the router has already navigated. Link clicks and
 * the hook API are the guarded paths.
 */
export function useUnsavedChangesGuard(dirty: boolean): UnsavedChangesGuard {
  const [isConfirmOpen, setIsConfirmOpen] = useState(false);
  const pendingActionRef = useRef<(() => void) | null>(null);
  const allowNextRef = useRef(false);
  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;
  const confirmOpenRef = useRef(isConfirmOpen);
  confirmOpenRef.current = isConfirmOpen;

  const cancelLeave = useCallback(() => {
    pendingActionRef.current = null;
    setIsConfirmOpen(false);
  }, []);

  const requestLeave = useCallback((proceed: () => void) => {
    if (!dirtyRef.current) {
      proceed();
      return;
    }
    pendingActionRef.current = proceed;
    setIsConfirmOpen(true);
  }, []);

  const confirmLeave = useCallback(() => {
    const action = pendingActionRef.current;
    pendingActionRef.current = null;
    setIsConfirmOpen(false);
    if (!action) return;
    allowNextRef.current = true;
    try {
      action();
    } finally {
      allowNextRef.current = false;
    }
  }, []);

  // Register this guard for programmatic (shortcut) navigation while mounted.
  useEffect(() => {
    const registration: SettingsLeaveGuardRegistration = {
      isDirty: () => dirtyRef.current,
      isConfirmOpen: () => confirmOpenRef.current,
      requestLeave,
    };
    activeSettingsLeaveGuard = registration;
    return () => {
      if (activeSettingsLeaveGuard === registration) {
        activeSettingsLeaveGuard = null;
      }
    };
  }, [requestLeave]);

  useEffect(() => {
    if (!dirty) return;

    const handleBeforeUnload = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = "";
    };

    const handleClick = (e: MouseEvent) => {
      if (allowNextRef.current) return;
      const target = e.target as Element | null;
      const anchor = target?.closest?.("a[href]") as HTMLAnchorElement | null;
      if (!anchor) return;
      const href = anchor.getAttribute("href");
      if (!href || href.startsWith("#") || anchor.target === "_blank") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      requestLeave(() => anchor.click());
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (allowNextRef.current) return;
      if (e.key !== "Escape" || e.defaultPrevented) return;
      if (isConfirmOpen) {
        e.preventDefault();
        e.stopImmediatePropagation();
        cancelLeave();
        return;
      }
      const target = e.target as Element | null;
      if (
        target?.closest?.("input, textarea, [role='dialog'], .modal-overlay")
      ) {
        return;
      }
      e.preventDefault();
      e.stopImmediatePropagation();
      requestLeave(() => {
        // Replay Escape so Layout's hide shortcut runs after confirmation.
        window.dispatchEvent(
          new KeyboardEvent("keydown", {
            key: "Escape",
            code: "Escape",
            bubbles: true,
            cancelable: true,
          })
        );
      });
    };

    document.addEventListener("click", handleClick, true);
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("beforeunload", handleBeforeUnload);
    return () => {
      document.removeEventListener("click", handleClick, true);
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("beforeunload", handleBeforeUnload);
    };
  }, [dirty, isConfirmOpen, requestLeave, cancelLeave]);

  return { isConfirmOpen, requestLeave, confirmLeave, cancelLeave };
}

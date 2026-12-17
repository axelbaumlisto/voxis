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

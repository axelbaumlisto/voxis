import { useCallback, useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { useInRouterContext, useNavigate } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { emit } from "@tauri-apps/api/event";
import { commands } from "../bindings";
import i18n from "../i18n";
import { useSettings, useUnsavedChangesGuard } from "../hooks/useSettings";
import { useTauriEvent } from "../hooks/useTauriEvent";
import { useAudioDevices } from "../hooks/useAudioDevices";
import { getConfigValue } from "../lib/config";
import { LocalModelInfo, listLocalModels, saveConfig } from "../lib/commands";
import type { AppConfig } from "../lib/commands";
import { describeError } from "../lib/errors";
import { unwrapResult } from "../lib/commandResult";
import { formatHotkey } from "../lib/status";
import { DEFAULT_HOTKEY } from "../lib/constants";
import {
  applyVadToggle,
  getSections,
  getSettingsBySection,
  isTranscriptionConfigured,
  resolveOverlayEnabled,
  resolveVadEnabled,
  syncOverlayEnabled,
  SettingDefinition,
  SettingOption,
  SettingsGatingContext,
} from "../lib/settingsRegistry";
import {
  clampNumericValue,
  NumericErrorCode,
  NumericRule,
  parseNumericInput,
  validateNumericValue,
} from "../lib/validation";
import Section from "../components/settings/Section";
import { renderBuiltinField, renderCustomWidget } from "./settingsRenderers";
import "../styles/settings.css";

/** Best-effort Tauri event emit (no-op outside Tauri/test mocks). */
function emitBackend(event: string, payload: unknown): void {
  try {
    const pending = emit(event, payload);
    if (pending && typeof (pending as Promise<unknown>).catch === "function") {
      (pending as Promise<unknown>).catch(() => {});
    }
  } catch {
    // Non-Tauri environment (harness/unit tests) — nothing to sync.
  }
}

/**
 * Validate the optional custom transcription endpoint URL.
 * An empty value is always valid (means "use the default Groq endpoint").
 * A non-empty value must be a syntactically valid absolute http(s) URL — we
 * only check URL *shape*, not any required path suffix, so self-hosted setups
 * with arbitrary paths are accepted. `new URL()` alone accepts other schemes
 * (e.g. ftp:, file:), so the explicit http(s) prefix check is required.
 */
export function isApiUrlOverrideValid(value: string): boolean {
  const trimmed = value.trim();
  if (trimmed === "") return true;
  // Parity with Rust `validate_api_url_override`: scheme http(s) + host.
  if (!/^https?:\/\/[^/?#\s]/i.test(trimmed)) {
    return false;
  }
  try {
    return new URL(trimmed).hostname.length > 0;
  } catch {
    return false;
  }
}

interface FieldError {
  key: string;
  message: string;
  focusable: boolean;
}

/**
 * "Run onboarding again" action logic (the visible entry button is added to
 * Advanced/About by T10). Persists the full config unchanged except
 * `first_run_completed = false`, then opens the onboarding route.
 */
export async function runOnboardingAgain(
  config: AppConfig,
  navigate: (path: string) => void
): Promise<void> {
  await saveConfig({ ...config, first_run_completed: false });
  window.dispatchEvent(new CustomEvent("config-saved"));
  navigate("/onboarding");
}

/** History-fallback navigation for environments without a Router (unit tests). */
function windowNavigate(path: string): void {
  window.history.pushState({}, "", path);
  window.dispatchEvent(new PopStateEvent("popstate"));
}

function RouterOnboardingAgainButton({
  config,
  navigate,
  label,
}: {
  config: AppConfig;
  navigate: (path: string) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      className="secondary"
      data-testid="settings-run-onboarding-again"
      onClick={() => void runOnboardingAgain(config, navigate)}
    >
      {label}
    </button>
  );
}

function RunOnboardingAgainButton({
  config,
  label,
}: {
  config: AppConfig;
  label: string;
}) {
  const inRouter = useInRouterContext();
  return inRouter ? (
    <RouterOnboardingAgainInner config={config} label={label} />
  ) : (
    <button
      type="button"
      className="secondary"
      data-testid="settings-run-onboarding-again"
      onClick={() => void runOnboardingAgain(config, windowNavigate)}
    >
      {label}
    </button>
  );
}

function RouterOnboardingAgainInner({
  config,
  label,
}: {
  config: AppConfig;
  label: string;
}) {
  const navigate = useNavigate();
  return (
    <RouterOnboardingAgainButton
      config={config}
      navigate={navigate}
      label={label}
    />
  );
}

function SettingsPage() {
  const { t } = useTranslation();
  const {
    config,
    loading,
    error,
    saving,
    saved,
    updateConfig,
    updateNestedConfig,
    markConfigSaved,
    save,
    hasChanges,
  } = useSettings();

  const { options: audioDeviceOptions, error: audioDeviceError } =
    useAudioDevices(config?.audio_device);
  const audioDeviceErrorText = audioDeviceError
    ? describeError(t, audioDeviceError).text
    : null;
  // Localize both load and save errors through the shared error table
  // (`config_validation` etc.); raw detail stays available as a tooltip.
  const describedSettingsError = error ? describeError(t, error) : null;

  // Raw text drafts for numeric inputs. Valid integers update config as
  // numbers; blank / lone "-" stay transient drafts only (never in AppConfig).
  const [numericDrafts, setNumericDrafts] = useState<Record<string, string>>(
    {}
  );
  const [micTesting, setMicTesting] = useState(false);
  const [micResult, setMicResult] = useState<{ ok: boolean; text: string } | null>(
    null
  );
  // Numeric drafts are transient only ("" / "-"); dirty state is value-based
  // (`hasChanges`), so editing a value back to its saved number is clean.
  const dirty = hasChanges;

  // Unsaved guard: in-page confirm UI + beforeunload/link-click/Escape guards
  // and requestLeave API for T9's window close/hide handlers.
  const { isConfirmOpen, requestLeave, confirmLeave, cancelLeave } =
    useUnsavedChangesGuard(dirty);

  // Tray locale sync: on mount report the current UI language so the Rust
  // tray menu/tooltip locale matches the persisted/localStorage selection.
  useEffect(() => {
    emitBackend("ui-language-changed", i18n.language || "en");
  }, []);

  // True while the guard just confirmed a discard and the hook's replayed
  // Escape is closing the window: if Rust asks for confirmation, answer it
  // directly instead of showing the same dialog twice. Reset on focus/blur
  // visibility and after the exit is confirmed.
  const closingRef = useRef(false);
  // Tracks the synchronous confirmLeave replay so we can tell an Escape replay
  // (terminal window close) from a link/navigation replay (may stay mounted).
  const inConfirmLeaveRef = useRef(false);
  const escReplayRef = useRef(false);
  const confirmedLeaveRef = useRef(false);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (inConfirmLeaveRef.current && e.key === "Escape") {
        escReplayRef.current = true;
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, []);

  // Report settings dirty state to the Rust close handler (Task 9 handshake):
  // X/Esc then asks this page's existing unsaved guard before hiding/quitting.
  useEffect(() => {
    emitBackend("settings-dirty-changed", dirty);
    const report = () => emitBackend("settings-dirty-changed", dirty);
    const onFocus = () => {
      closingRef.current = false;
      report();
    };
    const onVisibility = () => {
      closingRef.current = false;
      if (document.visibilityState === "visible") report();
    };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVisibility);
      emitBackend("settings-dirty-changed", false);
    };
  }, [dirty]);

  // Unmounting Settings while a guarded exit request is pending (e.g. Layout
  // shortcut H/W/S navigating away while the dialog is open — the overlay does
  // not block keyboard shortcuts) must clear Rust's pending request, otherwise
  // the next dirty close would see a stale pending token and ForceClose.
  useEffect(() => {
    return () => {
      emitBackend("app://exit-cancelled", null);
    };
  }, []);

  // If the guard dialog closes without a confirm (Cancel button or Escape
  // inside the hook), tell Rust to clear its pending exit request so the
  // hang detector does not fire after a deliberate cancel.
  const prevConfirmOpenRef = useRef(isConfirmOpen);
  useEffect(() => {
    if (prevConfirmOpenRef.current && !isConfirmOpen) {
      if (!confirmedLeaveRef.current) {
        closingRef.current = false;
        emitBackend("app://exit-cancelled", null);
      }
      confirmedLeaveRef.current = false;
    }
    prevConfirmOpenRef.current = isConfirmOpen;
  }, [isConfirmOpen]);

  // Confirm dialog handshake: Rust prevented the window close/quit because of
  // unsaved edits; reuse the in-page guard dialog already owned by Task 3.
  // Immediately ack the request token so Rust disarms its hang timer: the user
  // may deliberate in the dialog as long as needed without auto-close.
  const respondToExitRequest = useCallback(
    (requestId: number) => {
      emitBackend("app://close-request-ack", requestId);
      const finishExit = () => {
        // Terminal exit: only now is it safe to clear backend dirty state.
        closingRef.current = false;
        emitBackend("settings-dirty-changed", false);
        emitBackend("app://exit-confirmed", null);
      };
      if (closingRef.current) {
        finishExit();
        return;
      }
      requestLeave(finishExit);
    },
    [requestLeave]
  );
  useTauriEvent<number>(
    "app://close-requested",
    respondToExitRequest,
    [respondToExitRequest]
  );
  useTauriEvent<number>(
    "app://quit-requested",
    respondToExitRequest,
    [respondToExitRequest]
  );

  // Keep the LLM toggle in sync when Post-processing is toggled from the tray
  // menu (the tray persists the value and emits this event).
  useTauriEvent<boolean>(
    "llm-enabled-changed",
    (enabled) => {
      if (!config) return;
      if (dirty) {
        // Do not mark unsaved inline llm.* edits as saved; keep the form dirty
        // while mirroring the tray-owned toggle value.
        updateNestedConfig("llm.enabled", enabled);
        return;
      }
      const llm = { ...config.llm, enabled };
      updateConfig({ llm });
      markConfigSaved({ llm });
    },
    [config, dirty, updateConfig, updateNestedConfig, markConfigSaved]
  );

  // Active local model capabilities (PLAN §4.10): fetched while the local
  // provider is selected, and kept in sync by LocalModelsPanel's
  // onModelsChange callback. Used by registry predicates to gate language and
  // translate_to_english. Not fetched in cloud mode.
  const activeProvider = config?.active_provider;
  const localBackend = config?.local_backend;
  const [localModels, setLocalModels] = useState<LocalModelInfo[]>([]);
  const handleLocalModelsChange = useCallback((models: LocalModelInfo[]) => {
    setLocalModels(models);
  }, []);

  // Backend commands (active-model removal) persist provider config directly
  // to config.db; mirror that into originalConfig so hasChanges does not stay
  // stuck true.
  const handlePersistedConfigChange = useCallback(
    (updates: Partial<AppConfig>) => {
      markConfigSaved(updates);
    },
    [markConfigSaved]
  );

  // Overlay toggle merge (Task 6): `overlay.enabled` is canonical and
  // `overlay.backend` is kept in sync (on -> webview, off -> none). Legacy
  // configs may have the two fields disagreeing; normalize on load and mark
  // the normalized shape as saved so untouched configs stay clean.
  useEffect(() => {
    if (!config) return;
    const enabled = resolveOverlayEnabled(config);
    const overlay = syncOverlayEnabled(config.overlay, enabled);
    if (
      config.overlay.enabled === overlay.enabled &&
      config.overlay.backend === overlay.backend
    ) {
      return;
    }
    updateConfig({ overlay });
    markConfigSaved({ overlay });
  }, [config, updateConfig, markConfigSaved]);

  // Installed models are used for local-provider gating, so fetch them
  // regardless of provider.
  useEffect(() => {
    let cancelled = false;
    listLocalModels()
      .then((models) => {
        if (!cancelled) {
          setLocalModels(Array.isArray(models) ? models : []);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setLocalModels([]);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [activeProvider, localBackend]);

  const onTestMicrophone = useCallback(async () => {
    setMicTesting(true);
    setMicResult(null);
    try {
      unwrapResult(await commands.onboardingProbeCapture());
      setMicResult({ ok: true, text: t("onboarding.micGranted") });
    } catch (e) {
      setMicResult({
        ok: false,
        text: t("onboarding.micFailed", { error: describeError(t, e).text }),
      });
    } finally {
      setMicTesting(false);
    }
  }, [t]);

  // Handlers for ProviderSelect
  const handleProviderChange = useCallback(
    (providerId: string, apiUrl: string, defaultModel: string) => {
      updateNestedConfig("llm.provider", providerId);
      updateNestedConfig("llm.api_url", apiUrl);
      updateNestedConfig("llm.model", defaultModel);
    },
    [updateNestedConfig]
  );

  const handleModelChange = useCallback(
    (modelId: string) => {
      updateNestedConfig("llm.model", modelId);
    },
    [updateNestedConfig]
  );

  const clearNumericDraft = (key: string) => {
    setNumericDrafts((prev) => {
      if (!(key in prev)) return prev;
      const next = { ...prev };
      delete next[key];
      return next;
    });
  };

  const handleNumericChange = (key: string, value: unknown) => {
    if (!config) return;
    if (typeof value === "number") {
      clearNumericDraft(key);
      const current = getConfigValue(config, key);
      // Editing the same numeric value is not a change (no false dirty).
      if (typeof current === "number" && current === value) return;
      updateNestedConfig(key, value);
    } else if (value === "" || value === "-") {
      // Transient editing prefix — shown in the draft, never persisted.
      setNumericDrafts((prev) => ({ ...prev, [key]: value }));
    }
  };

  const handleNumericBlur = (key: string, rule: NumericRule) => {
    if (!config) return;
    const draft = numericDrafts[key];
    let parsed: number | null;
    if (draft !== undefined) {
      parsed = parseNumericInput(draft);
      clearNumericDraft(key);
    } else {
      const current = getConfigValue(config, key);
      parsed = typeof current === "number" ? current : null;
    }
    if (parsed === null) return;
    const clamped = clampNumericValue(parsed, rule);
    const current = getConfigValue(config, key);
    if (typeof current !== "number" || current !== clamped) {
      updateNestedConfig(key, clamped);
    }
  };

  if (loading) {
    return (
      <div>
        <header className="page-header">
          <h1 className="page-title">{t("settings.title")}</h1>
        </header>
        <div className="card">
          <p style={{ color: "var(--fg-muted)" }}>{t("common.loading")}</p>
        </div>
      </div>
    );
  }

  if (!config) {
    return (
      <div>
        <header className="page-header">
          <h1 className="page-title">{t("settings.title")}</h1>
        </header>
        <div className="card">
          <p style={{ color: "var(--error)" }}>
            {t("settings.failedToLoad", {
              error: describedSettingsError?.text ?? "",
            })}
          </p>
        </div>
      </div>
    );
  }

  // Resolve an i18n key when present, otherwise fall back to the raw string.
  const hotkeyDisplay = formatHotkey(config.hotkey);
  const resolveLabel = (
    raw: string,
    key?: string,
    vars?: Record<string, unknown>
  ) => (key ? t(key, vars) : raw);
  // Resolve option labels through t() when an option carries a labelKey.
  const resolveOptions = (options: SettingOption[]): SettingOption[] =>
    options.map((opt) =>
      opt.labelKey ? { ...opt, label: t(opt.labelKey) } : opt
    );

  // Block save while a non-empty custom endpoint URL is malformed.
  const apiUrlOverrideValid = isApiUrlOverrideValid(
    String(getConfigValue(config, "api_url_override") ?? "")
  );

  // Runtime context for registry gating predicates (PLAN §4.10).
  const gatingCtx: SettingsGatingContext = {
    config,
    activeLocalModel:
      config.active_provider === "local"
        ? localModels.find(
            (m) =>
              m.id === config.local_backend && m.status.status === "installed"
          ) ?? null
        : null,
  };

  const numericErrorMessage = (
    code: NumericErrorCode,
    rule: NumericRule
  ): string => {
    if (code === "invalid") return t("settings.numericErrors.invalid");
    if (code === "too_large") return t("settings.numericErrors.tooLarge");
    if (code === "too_small") {
      return rule.min !== undefined
        ? t("settings.numericErrors.min", { min: rule.min })
        : t("settings.numericErrors.invalid");
    }
    if (rule.allowZero) {
      return t("settings.numericErrors.zeroOrRange", {
        min: rule.min,
        max: rule.max,
      });
    }
    if (rule.min !== undefined && rule.max !== undefined) {
      return t("settings.numericErrors.range", {
        min: rule.min,
        max: rule.max,
      });
    }
    if (rule.min !== undefined) {
      return t("settings.numericErrors.min", { min: rule.min });
    }
    return t("settings.numericErrors.invalid");
  };

  // retention_limit only requires >= 1 under preserve_limit; otherwise 0 is a
  // valid stored value, but the u32 ceiling still applies to avoid serde errors.
  const effectiveNumericRule = (
    setting: SettingDefinition
  ): NumericRule | undefined => {
    if (!setting.numeric) return undefined;
    if (
      setting.key === "retention_limit" &&
      config.retention_period !== "preserve_limit"
    ) {
      return { min: 0, max: setting.numeric.max };
    }
    return setting.numeric;
  };

  // Collect field errors in visual order (sections, then settings) so the
  // summary and "fix" action can focus the first invalid field. Hidden and
  // disabled numeric fields are validated too so no invalid value (or string/
  // overflow) can ever reach save_config.
  const validationErrors: FieldError[] = [];
  for (const section of getSections()) {
    for (const setting of getSettingsBySection(section)) {
      const visible =
        !setting.visibleWhen || setting.visibleWhen(gatingCtx);
      const disabled = setting.disabledWhen?.(gatingCtx) ?? false;
      const numericRule = effectiveNumericRule(setting);

      if (numericRule) {
        const draft = numericDrafts[setting.key];
        const rawValue =
          draft !== undefined ? draft : getConfigValue(config, setting.key);
        if (rawValue === undefined || rawValue === null) {
          // Missing legacy/mock values are not errors (backend supplies
          // defaults on load).
          continue;
        }
        let code: NumericErrorCode | null;
        if (typeof rawValue === "number") {
          code = validateNumericValue(rawValue, numericRule);
        } else {
          const parsed = parseNumericInput(String(rawValue));
          code =
            parsed === null
              ? "invalid"
              : validateNumericValue(parsed, numericRule);
        }
        if (code) {
          validationErrors.push({
            key: setting.key,
            message: numericErrorMessage(code, numericRule),
            focusable: visible && !disabled,
          });
        }
      } else if (
        setting.key === "api_url_override" &&
        !isApiUrlOverrideValid(String(getConfigValue(config, setting.key) ?? ""))
      ) {
        validationErrors.push({
          key: setting.key,
          message: t("settings.apiUrlOverrideInvalid"),
          focusable: visible,
        });
      }
    }
  }

  const focusFirstInvalid = () => {
    const first = validationErrors.find((error) => error.focusable);
    if (!first) return;
    const selector = `[data-setting-key="${first.key}"] input, [data-setting-key="${first.key}"] select, [data-setting-key="${first.key}"] textarea`;
    const field = document.querySelector<HTMLElement>(selector);
    field?.focus();
  };

  const handleConfirmLeave = () => {
    // The pending action decides whether this is terminal: exit/quit proceeds
    // clear backend dirty state themselves; hook-owned link replays must NOT
    // (a same-route NavLink can discard-confirm while this page stays mounted
    // and still dirty — backend must remain dirty=true for the next close).
    confirmedLeaveRef.current = true;
    escReplayRef.current = false;
    inConfirmLeaveRef.current = true;
    try {
      confirmLeave();
    } finally {
      inConfirmLeaveRef.current = false;
    }
    // Only an Escape replay is heading for a terminal window close. Link/nav
    // replays leave closingRef=false and reset it so a later close guards.
    closingRef.current = escReplayRef.current;
  };

  const performQuit = () => {
    closingRef.current = false;
    emitBackend("settings-dirty-changed", false);
    try {
      void Promise.resolve(commands.quitApp()).catch(() => {});
    } catch {
      // Non-Tauri environment.
    }
  };

  const handleSave = async () => {
    if (validationErrors.length > 0) {
      focusFirstInvalid();
      return;
    }
    try {
      await save();
      setNumericDrafts({});
    } catch {
      // Error is already set in the hook
    }
  };

  const renderDisabledGate = (setting: SettingDefinition, control: ReactNode) => {
    const disabled = setting.disabledWhen?.(gatingCtx) ?? false;
    const disabledNoteKey = disabled
      ? setting.getDisabledNoteKey?.(gatingCtx)
      : undefined;
    return (
      <>
        {disabled ? (
          <fieldset
            disabled
            data-testid={`setting-disabled-${setting.key}`}
            style={{
              border: "none",
              padding: 0,
              margin: 0,
              minWidth: 0,
              opacity: 0.6,
            }}
          >
            {control}
          </fieldset>
        ) : (
          control
        )}
        {disabled && disabledNoteKey && (
          <p
            className="settings-field-description"
            data-testid={`setting-disabled-note-${setting.key}`}
            style={{ marginTop: "0.25rem" }}
          >
            {t(disabledNoteKey)}
          </p>
        )}
      </>
    );
  };

  const renderSettingField = (setting: SettingDefinition) => {
    // Registry-level visibility gating (e.g. cloud fields hidden in local mode).
    if (setting.visibleWhen && !setting.visibleWhen(gatingCtx)) {
      return null;
    }

    const label = resolveLabel(setting.label, setting.labelKey);
    const description =
      setting.description !== undefined || setting.descriptionKey !== undefined
        ? resolveLabel(setting.description ?? "", setting.descriptionKey, {
            hotkey: hotkeyDisplay,
          })
        : undefined;

    // Minimal in-app Quit + close-to-tray description (Advanced/About; T10
    // relocates this entry into the new IA without duplicating the logic).
    if (setting.customComponent === "quit-app") {
      return (
        <div key={setting.key} data-setting-key={setting.key}>
          <div className="settings-field">
            <div className="settings-field-header">
              <span className="settings-field-label">{label}</span>
              {description && (
                <span className="settings-field-description">
                  {description}
                </span>
              )}
            </div>
            <button
              type="button"
              className="secondary"
              data-testid="settings-quit-app"
              onClick={() => requestLeave(performQuit)}
            >
              {t("common.quit")}
            </button>
          </div>
        </div>
      );
    }

    if (setting.customComponent === "run-onboarding-again") {
      return (
        <div key={setting.key} data-setting-key={setting.key}>
          <div className="settings-field">
            <div className="settings-field-header">
              <span className="settings-field-label">{label}</span>
              {description && (
                <span className="settings-field-description">
                  {description}
                </span>
              )}
            </div>
            <RunOnboardingAgainButton config={config} label={label} />
          </div>
        </div>
      );
    }

    // Handle custom widgets via registry (OCP)
    if (setting.widgetType === "custom" && setting.customComponent) {
      const rendered = renderCustomWidget(setting.customComponent, {
        label,
        description,
        config,
        settingKey: setting.key,
        onChange: (key, value) => updateNestedConfig(key as string, value),
        onProviderChange: handleProviderChange,
        onModelChange: handleModelChange,
        onLocalModelsChange: handleLocalModelsChange,
        onPersistedConfigChange: handlePersistedConfigChange,
      });
      if (rendered !== null) {
        return (
          <div key={setting.key} data-setting-key={setting.key}>
            {renderDisabledGate(setting, rendered)}
          </div>
        );
      }
      return null;
    }

    const rawValue =
      setting.key === "overlay.enabled"
        ? resolveOverlayEnabled(config)
        : setting.key === "vad.enabled"
          ? resolveVadEnabled(config.vad)
          : getConfigValue(config, setting.key);
    const value =
      setting.numeric && numericDrafts[setting.key] !== undefined
        ? numericDrafts[setting.key]
        : rawValue;
    // Determine options: audio_device is dynamic, getOptions takes priority over static options
    const options =
      setting.key === "audio_device"
        ? audioDeviceOptions
        : (setting.getOptions?.(gatingCtx) ?? setting.options ?? []);

    const fieldError = validationErrors.find((e) => e.key === setting.key);
    const numericError = setting.numeric ? fieldError : undefined;

    const control = renderBuiltinField(setting.widgetType, {
      label,
      description,
      value,
      numeric: setting.numeric,
      ariaInvalid:
        Boolean(numericError) ||
        (setting.key === "api_url_override" && !apiUrlOverrideValid),
      ariaDescribedBy: numericError ? `${setting.key}-error` : undefined,
      onBlur: setting.numeric
        ? () => handleNumericBlur(setting.key, setting.numeric!)
        : undefined,
      onChange: (v) => {
        if (setting.numeric) {
          handleNumericChange(setting.key, v);
        } else if (setting.key === "overlay.enabled") {
          updateConfig({
            overlay: syncOverlayEnabled(config.overlay, Boolean(v)),
          });
        } else if (setting.key === "vad.enabled") {
          updateConfig({
            vad: applyVadToggle(config.vad, Boolean(v)),
          });
        } else {
          updateNestedConfig(setting.key, v);
        }
      },
      options: resolveOptions(options),
      placeholder: setting.placeholder,
    });

    return (
      <div key={setting.key} data-setting-key={setting.key}>
        {renderDisabledGate(setting, control)}
        {setting.key === "hotkey" && (
          <div style={{ marginTop: "0.4rem" }}>
            <button
              type="button"
              className="secondary"
              data-testid="settings-reset-hotkey"
              disabled={config.hotkey === DEFAULT_HOTKEY}
              onClick={() => updateNestedConfig("hotkey", DEFAULT_HOTKEY)}
            >
              {t("settings.resetToDefault")}
            </button>
          </div>
        )}
        {numericError && (
          <p
            id={`${setting.key}-error`}
            className="settings-field-error"
            role="alert"
            data-testid={`setting-error-${setting.key}`}
          >
            {numericError.message}
          </p>
        )}
        {setting.key === "audio_device" && audioDeviceErrorText && (
          <p
            className="settings-field-error"
            role="alert"
            data-testid="audio-device-error"
            style={{ color: "var(--error)" }}
          >
            {audioDeviceErrorText}
          </p>
        )}
        {setting.key === "audio_device" && (
          <div style={{ marginTop: "0.4rem", display: "flex", flexDirection: "column", gap: "0.35rem" }}>
            <div>
              <button
                type="button"
                className="secondary"
                data-testid="settings-test-microphone"
                disabled={micTesting}
                onClick={() => void onTestMicrophone()}
              >
                {micTesting
                  ? t("settings.testingMicrophone")
                  : t("onboarding.testMicrophone")}
              </button>
            </div>
            {micResult && (
              <p
                data-testid="settings-mic-status"
                role={micResult.ok ? "status" : "alert"}
                style={{
                  color: micResult.ok ? "var(--success)" : "var(--error)",
                  fontSize: "var(--font-sm)",
                }}
              >
                {micResult.text}
              </p>
            )}
          </div>
        )}
        {setting.key === "api_url_override" && (
          <>
            {!isApiUrlOverrideValid(String(value ?? "")) && (
              <p
                className="settings-field-error"
                role="alert"
                data-testid="api-url-override-error"
                style={{ color: "var(--error)" }}
              >
                {t("settings.apiUrlOverrideInvalid")}
              </p>
            )}
            <div style={{ marginTop: "0.5rem" }}>
              <button
                type="button"
                className="secondary"
                data-testid="use-local-server-preset"
                onClick={() =>
                  updateNestedConfig(
                    "api_url_override",
                    "http://localhost:8000/v1/audio/transcriptions"
                  )
                }
              >
                {t("settings.useLocalServerPreset")}
              </button>
              <p
                style={{
                  marginTop: "0.35rem",
                  fontSize: "0.85em",
                  color: "var(--fg-muted)",
                }}
              >
                {t("settings.useLocalServerPresetHint")}{" "}
                <a
                  href="https://github.com/axelbaumlisto/voxis/blob/main/docs/SELF_HOSTED_TRANSCRIPTION.md"
                  target="_blank"
                  rel="noreferrer noopener"
                  data-testid="self-hosted-docs-link"
                >
                  {t("settings.selfHostedDocs")}
                </a>
              </p>
            </div>
          </>
        )}
      </div>
    );
  };

  const hasErrors = validationErrors.length > 0;
  const saveDisabled = saving || hasErrors || !dirty;
  const saveDisabledReason = saving
    ? null
    : hasErrors
      ? t("settings.saveReasonInvalid")
      : !dirty
        ? t("settings.saveReasonClean")
        : null;

  const renderSectionSettings = (section: string): ReactNode[] => {
    const nodes: ReactNode[] = [];
    let llmGroup: ReactNode[] = [];
    const flushLlmGroup = () => {
      if (llmGroup.length === 0) return;
      nodes.push(
        <div
          key={`llm-card-${nodes.length}`}
          className="settings-llm-card"
          data-testid="llm-post-processing-card"
        >
          {llmGroup}
        </div>
      );
      llmGroup = [];
    };
    for (const setting of getSettingsBySection(section)) {
      const node = renderSettingField(setting);
      if (setting.key.startsWith("llm.")) {
        llmGroup.push(node);
      } else {
        flushLlmGroup();
        nodes.push(node);
      }
    }
    flushLlmGroup();
    return nodes;
  };

  return (
    <div className="settings-page">
      <header className="page-header settings-page-header">
        <div className="page-header-content">
          <div>
            <h1 className="page-title">{t("settings.title")}</h1>
            <p className="page-description">{t("settings.description")}</p>
          </div>
          <div className="page-header-actions">
            <label
              htmlFor="settings-interface-language"
              className="settings-field-description"
            >
              {t("settings.interfaceLanguage")}
            </label>
            <select
              id="settings-interface-language"
              className="language-select"
              value={i18n.language.startsWith("ru") ? "ru" : "en"}
              onChange={(e) => {
                const locale = e.target.value;
                void i18n.changeLanguage(locale);
                emitBackend("ui-language-changed", locale);
              }}
              aria-label={t("settings.interfaceLanguage")}
            >
              <option value="en">English</option>
              <option value="ru">Русский</option>
            </select>
          </div>
        </div>
      </header>

      <div className="settings-page-body">
        <div className="settings-grid">
          {getSections().map((section) => (
            <Section
              key={section}
              sectionKey={section}
              title={section}
              collapsible={section === "Advanced"}
              defaultOpen={false}
            >
              {section === "Transcription" &&
                !isTranscriptionConfigured(gatingCtx) && (
                  <div
                    className="settings-setup-card"
                    role="status"
                    data-testid="settings-setup-card"
                  >
                    <p>{t("settings.setupCardTitle")}</p>
                    <p className="settings-setup-card-body">
                      {t("settings.setupCardBody")}
                    </p>
                  </div>
                )}
              {renderSectionSettings(section)}
            </Section>
          ))}
        </div>
      </div>

      <footer className="settings-page-footer">
        <div className="settings-save-status" aria-live="polite">
          {hasErrors && (
            <div
              className="settings-validation-summary"
              role="alert"
              data-testid="settings-validation-summary"
            >
              <span>
                {t("settings.validationSummary", {
                  count: validationErrors.length,
                })}
              </span>
              {validationErrors.some((e) => e.focusable) && (
                <button
                  type="button"
                  className="secondary"
                  data-testid="settings-fix-invalid"
                  onClick={focusFirstInvalid}
                >
                  {t("settings.fixInvalid")}
                </button>
              )}
            </div>
          )}
          {!hasErrors && !saving && dirty && (
            <span
              className="settings-dirty-indicator"
              data-testid="settings-dirty"
            >
              {t("settings.unsavedChanges")}
            </span>
          )}
          {!hasErrors && !saving && !dirty && saved && (
            <span className="settings-saved" data-testid="settings-saved">
              {t("settings.saved")}
            </span>
          )}
        </div>
        <div className="settings-footer-actions">
          {describedSettingsError && (
            <span
              className="settings-error"
              role="alert"
              data-testid="settings-error"
              title={describedSettingsError.detail || undefined}
            >
              {describedSettingsError.text}
            </span>
          )}
          {saveDisabledReason && (
            <span
              className="settings-save-reason"
              data-testid="settings-save-reason"
            >
              {saveDisabledReason}
            </span>
          )}
          <button
            className="primary"
            onClick={handleSave}
            disabled={saveDisabled}
          >
            {saving ? t("common.saving") : t("common.save")}
          </button>
        </div>
      </footer>

      {isConfirmOpen && (
        <div
          className="modal-overlay"
          role="dialog"
          aria-modal="true"
          aria-labelledby="settings-unsaved-confirm-title"
          data-testid="settings-unsaved-confirm"
        >
          <div className="modal-content">
            <div className="modal-header">
              <h2 id="settings-unsaved-confirm-title">
                {t("settings.unsavedChanges")}
              </h2>
            </div>
            <div className="modal-body">
              <p>{t("settings.unsavedChangesConfirm")}</p>
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="secondary"
                data-testid="settings-unsaved-cancel"
                onClick={cancelLeave}
              >
                {t("settings.keepEditing")}
              </button>
              <button
                type="button"
                className="danger"
                data-testid="settings-unsaved-discard"
                onClick={handleConfirmLeave}
              >
                {t("settings.discardChanges")}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

export default SettingsPage;

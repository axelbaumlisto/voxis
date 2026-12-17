import React from "react";
import { useTranslation } from "react-i18next";
import SelectField from "../components/settings/SelectField";
import SwitchField from "../components/settings/SwitchField";
import InputField from "../components/settings/InputField";
import PasswordField from "../components/settings/PasswordField";
import AlwaysOnMicrophone from "../components/settings/AlwaysOnMicrophone";
import AudioFeedback from "../components/settings/AudioFeedback";
import AutoSubmitSelector from "../components/settings/AutoSubmitSelector";
import CrashDiagnosticsStatus from "../components/settings/CrashDiagnosticsStatus";
import ExportDiagnostics from "../components/settings/ExportDiagnostics";
import UpdateNotice from "../components/settings/UpdateNotice";
import ProfileShare from "../components/settings/ProfileShare";
import LlmPromptManager from "../components/settings/LlmPromptManager";
import PasteShortcutCheckboxes from "../components/settings/PasteShortcutCheckboxes";
import ProviderSelect from "../components/settings/ProviderSelect";
import LocalModelsPanel from "../components/settings/LocalModelsPanel";
import ThemeSelect from "../components/settings/ThemeSelect";
import { AppConfig, LocalModelInfo } from "../lib/commands";
import { SettingOption, WidgetType } from "../lib/settingsRegistry";
import {
  isNumericInputAllowed,
  NumericRule,
  parseNumericInput,
} from "../lib/validation";

/**
 * Common props for a built-in settings field.
 * The value is `unknown` because it comes straight off the config blob; the
 * renderer coerces it to the concrete shape each control expects.
 */
export interface FieldProps {
  label: string;
  description?: string;
  value: unknown;
  onChange: (value: unknown) => void;
  options?: SettingOption[];
  placeholder?: string;
  /** Integer validation metadata; switches the input to a numeric field. */
  numeric?: NumericRule;
  ariaInvalid?: boolean;
  ariaDescribedBy?: string;
  onBlur?: () => void;
}

/**
 * Props for a custom (config-aware) settings widget.
 */
export interface CustomWidgetProps {
  label: string;
  description?: string;
  config: AppConfig;
  settingKey: string;
  onChange: (key: string, value: unknown) => void;
  onProviderChange?: (
    providerId: string,
    apiUrl: string,
    defaultModel: string
  ) => void;
  onModelChange?: (modelId: string) => void;
  /** Called by LocalModelsPanel after it refreshes the model list. */
  onLocalModelsChange?: (models: LocalModelInfo[]) => void;
  /** Called after a backend command persisted config fields (syncs originalConfig). */
  onPersistedConfigChange?: (updates: Partial<AppConfig>) => void;
  /** Quit action routed through the unsaved-changes guard by SettingsPage. */
  onQuit?: () => void;
  /** Run-onboarding-again action (persists first_run_completed=false + navigates). */
  onRunOnboardingAgain?: () => void;
}

/**
 * Convert a string value to a typed value (number or string).
 * Single source of truth for type conversion across the editable fields.
 * Returns number only for pure integer strings (e.g. "123" / "-5"); strings
 * like "3.14" or "1e5" are preserved to keep their string semantics.
 */
function convertToTypedValue(value: string): string | number {
  const trimmed = value.trim();
  if (trimmed === "") {
    return value;
  }
  if (/^-?\d+$/.test(trimmed)) {
    return Number(value);
  }
  return value;
}

/** Coerce any config value to a display string (null/undefined -> ""). */
function toStringValue(value: unknown): string {
  return String(value ?? "");
}

/**
 * Render a built-in field by widget type with proper, cast-free types.
 * Returns null for the `custom` type (handled by {@link renderCustomWidget})
 * or any unknown type.
 */
export function renderBuiltinField(
  widgetType: WidgetType,
  props: FieldProps
): React.ReactNode {
  switch (widgetType) {
    case "select":
    case "hotkey": // hotkey uses a select control for now
      return (
        <SelectField
          label={props.label}
          description={props.description}
          value={toStringValue(props.value)}
          options={props.options ?? []}
          onChange={(v) => props.onChange(convertToTypedValue(v))}
        />
      );
    case "switch":
      return (
        <SwitchField
          label={props.label}
          description={props.description}
          checked={Boolean(props.value)}
          onChange={(v) => props.onChange(v)}
        />
      );
    case "input": {
      const numeric = props.numeric;
      if (numeric) {
        return (
          <InputField
            label={props.label}
            description={props.description}
            value={toStringValue(props.value)}
            placeholder={props.placeholder}
            type="text"
            inputMode={numeric.signed ? "text" : "numeric"}
            ariaInvalid={props.ariaInvalid}
            ariaDescribedBy={props.ariaDescribedBy}
            onBlur={props.onBlur}
            onChange={(raw) => {
              // Numeric path never runs convertToTypedValue: non-numeric
              // text is rejected here and valid integer input is propagated
              // as a number (blank / lone "-" are transient drafts only).
              if (!isNumericInputAllowed(raw, numeric.signed)) return;
              const parsed = parseNumericInput(raw);
              props.onChange(parsed === null ? raw : parsed);
            }}
          />
        );
      }
      return (
        <InputField
          label={props.label}
          description={props.description}
          value={toStringValue(props.value)}
          placeholder={props.placeholder}
          onChange={(v) => props.onChange(convertToTypedValue(v))}
        />
      );
    }
    case "password":
      return (
        <PasswordField
          label={props.label}
          description={props.description}
          value={toStringValue(props.value)}
          placeholder={props.placeholder}
          onChange={(v) => props.onChange(v)}
        />
      );
    default:
      return null;
  }
}

/** Label/description wrapper for action-style custom widgets. */
function ActionField({
  label,
  description,
  children,
}: {
  label: string;
  description?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="settings-field">
      <div className="settings-field-header">
        <span className="settings-field-label">{label}</span>
        {description && (
          <span className="settings-field-description">{description}</span>
        )}
      </div>
      {children}
    </div>
  );
}

function QuitAppAction({
  label,
  description,
  onQuit,
}: {
  label: string;
  description?: string;
  onQuit: () => void;
}) {
  const { t } = useTranslation();
  return (
    <ActionField label={label} description={description}>
      <button
        type="button"
        className="secondary"
        data-testid="settings-quit-app"
        onClick={onQuit}
      >
        {t("common.quit")}
      </button>
    </ActionField>
  );
}

function RunOnboardingAgainAction({
  label,
  description,
  onRunOnboardingAgain,
}: {
  label: string;
  description?: string;
  onRunOnboardingAgain: () => void;
}) {
  return (
    <ActionField label={label} description={description}>
      <button
        type="button"
        className="secondary"
        data-testid="settings-run-onboarding-again"
        onClick={onRunOnboardingAgain}
      >
        {label}
      </button>
    </ActionField>
  );
}

/**
 * Render a custom config-aware widget by name with proper, cast-free types.
 * Returns null for an unknown widget name.
 */
export function renderCustomWidget(
  name: string,
  props: CustomWidgetProps
): React.ReactElement | null {
  const {
    label,
    description,
    config,
    settingKey,
    onChange,
    onProviderChange,
    onModelChange,
    onLocalModelsChange,
    onPersistedConfigChange,
    onQuit,
    onRunOnboardingAgain,
  } = props;

  switch (name) {
    case "provider-select":
      return (
        <ProviderSelect
          providerId={config.llm.provider}
          modelId={config.llm.model}
          apiUrl={config.llm.api_url}
          onProviderChange={onProviderChange ?? (() => {})}
          onModelChange={onModelChange ?? (() => {})}
        />
      );
    case "local-models-panel":
      return (
        <LocalModelsPanel
          config={config}
          onChange={(key, value) => onChange(key, value)}
          onPersistedConfigChange={onPersistedConfigChange}
          onModelsChange={onLocalModelsChange}
        />
      );
    case "theme-select":
      return (
        <ThemeSelect
          label={label}
          description={description}
          value={config.overlay.theme}
          onChange={(value) => onChange(settingKey, value)}
        />
      );
    case "paste-shortcut-checkboxes":
      return (
        <PasteShortcutCheckboxes
          label={label}
          description={description}
          value={config.paste_shortcuts}
          onChange={(value) => onChange(settingKey, value)}
        />
      );
    case "llm-prompt-manager":
      // Self-contained — talks directly to commands.* for CRUD.
      return <LlmPromptManager />;
    case "auto-submit-select":
      return (
        <AutoSubmitSelector
          label={label}
          description={description}
          value={config.auto_submit_key ?? "off"}
          onChange={(value) => onChange(settingKey, value)}
        />
      );
    case "crash-diagnostics-status":
      return <CrashDiagnosticsStatus label={label} description={description} />;
    case "export-diagnostics":
      return <ExportDiagnostics label={label} description={description} />;
    case "check-for-update":
      return <UpdateNotice label={label} description={description} />;
    case "profile-share":
      return <ProfileShare label={label} description={description} />;
    case "always-on-microphone":
      return (
        <AlwaysOnMicrophone
          label={label}
          description={description}
          value={config.always_on_microphone ?? false}
          onChange={(value) => onChange(settingKey, value)}
        />
      );
    case "quit-app":
      return (
        <QuitAppAction
          label={label}
          description={description}
          onQuit={onQuit ?? (() => {})}
        />
      );
    case "run-onboarding-again":
      return (
        <RunOnboardingAgainAction
          label={label}
          description={description}
          onRunOnboardingAgain={onRunOnboardingAgain ?? (() => {})}
        />
      );
    case "audio-feedback":
      return (
        <AudioFeedback
          label={label}
          description={description}
          value={config.audio_feedback ?? { enabled: false, volume: 0.6 }}
          onChange={(value) => onChange(settingKey, value)}
        />
      );
    default:
      return null;
  }
}

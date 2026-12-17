/**
 * AutoSubmitSelector — dropdown for the auto-submit key combo.
 *
 * Configures optional submit keystrokes after auto-typing.
 *
 * Off (default), Enter, Cmd/Super+Enter, Shift+Enter. Per-OS label
 * tweak so macOS sees "Cmd+Enter" and Linux/Windows see "Super+Enter"
 * (the same key, different mainstream name).
 *
 * KISS: stateless wrapper over the standard {label, description, value,
 * onChange} contract used by the rest of the custom widgets.
 */
import { useTranslation } from "react-i18next";
import FieldWrapper, { useFieldControlId } from "./FieldWrapper";
import { isMac } from "../../lib/platform";

export interface AutoSubmitSelectorProps {
  label: string;
  description?: string;
  value: string;
  onChange: (value: string) => void;
}

const VALUES = ["off", "enter", "cmd_enter", "shift_enter"] as const;
type Value = (typeof VALUES)[number];

function isValidValue(v: string): v is Value {
  return (VALUES as readonly string[]).includes(v);
}

export default function AutoSubmitSelector({
  label,
  description,
  value,
  onChange,
}: AutoSubmitSelectorProps) {
  const safeValue = isValidValue(value) ? value : "off";

  return (
    <FieldWrapper label={label} description={description}>
      <AutoSubmitControl
        label={label}
        safeValue={safeValue}
        onChange={onChange}
      />
    </FieldWrapper>
  );
}

/** Inner control: consumes the FieldWrapper id so the label resolves to it. */
function AutoSubmitControl({
  label,
  safeValue,
  onChange,
}: {
  label: string;
  safeValue: Value;
  onChange: (value: string) => void;
}) {
  const { t } = useTranslation();
  const controlId = useFieldControlId();
  const metaLabel = t(
    isMac()
      ? "settings.options.autoSubmitMetaMac"
      : "settings.options.autoSubmitMetaSuper"
  );
  return (
    <select
      id={controlId}
      className="settings-field-input"
      value={safeValue}
      onChange={(e) => onChange(e.target.value)}
      aria-label={label}
      data-testid="auto-submit-select"
    >
      <option value="off">{t("settings.options.autoSubmitOff")}</option>
      <option value="enter">{t("settings.options.autoSubmitEnter")}</option>
      <option value="cmd_enter">{metaLabel}</option>
      <option value="shift_enter">
        {t("settings.options.autoSubmitShiftEnter")}
      </option>
    </select>
  );
}

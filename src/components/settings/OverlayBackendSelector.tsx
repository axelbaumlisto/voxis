/**
 * Settings toggle for the overlay (visualization) on/off.
 *
 * SOLID/DRY/KISS:
 * - SRP: a single switch for `overlay.backend`. Save flow lives in
 *   SettingsPage; we only emit `onChange(value)` like any other field.
 * - KISS: there is now ONE overlay backend (webview) on every platform, so the
 *   choice collapses to a boolean. On = "webview", Off = "none". Any other
 *   stored value (legacy "auto"/"nspanel"/"native"…) routes to the webview
 *   backend, so it counts as "on".
 * - DRY: reuses `FieldWrapper` for label + description layout.
 *
 * NOTE (Task 6): the visible Settings toggle is the canonical
 * `overlay.enabled` switch; this component is kept as the backend-string
 * mapping for the merged toggle (on -> "webview", off -> "none") without the
 * obsolete restart notice (the overlay re-inits from fresh config on save).
 */
import FieldWrapper, { useFieldControlId } from "./FieldWrapper";

interface OverlayBackendSelectorProps {
  label: string;
  description?: string;
  value: string;
  onChange: (value: string) => void;
}

function OverlayBackendSelector({
  label,
  description,
  value,
  onChange,
}: OverlayBackendSelectorProps) {
  const enabled = value !== "none";

  return (
    <FieldWrapper
      label={label}
      description={description}
      className="settings-field-switch"
    >
      <OverlayCheckbox label={label} enabled={enabled} onChange={onChange} />
    </FieldWrapper>
  );
}

/** Inner control: consumes the FieldWrapper id so the label resolves to it. */
function OverlayCheckbox({
  label,
  enabled,
  onChange,
}: {
  label: string;
  enabled: boolean;
  onChange: (value: string) => void;
}) {
  const controlId = useFieldControlId();
  return (
    <label className="switch">
      <input
        id={controlId}
        type="checkbox"
        checked={enabled}
        onChange={(e) => onChange(e.target.checked ? "webview" : "none")}
        aria-label={label}
      />
      <span className="switch-slider" />
    </label>
  );
}

export default OverlayBackendSelector;

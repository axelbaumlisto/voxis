import React, { createContext, useContext, useId } from "react";

interface FieldWrapperProps {
  label: string;
  description?: string;
  className?: string;
  /** Render the whole field as a single clickable <label> row (switches). */
  clickableRow?: boolean;
  children: React.ReactNode;
}

/**
 * Context exposing the FieldWrapper-generated control id so that field
 * primitives (InputField/SelectField/TextAreaField/PasswordField/SwitchField)
 * can attach it to their underlying <input>/<select>/<textarea>. This wires up
 * label `htmlFor` ↔ control `id` association for accessibility without forcing
 * callers to thread an id prop through every primitive.
 */
const FieldControlIdContext = createContext<string | undefined>(undefined);

/** Read the FieldWrapper-provided control id (undefined when used standalone). */
export function useFieldControlId(): string | undefined {
  return useContext(FieldControlIdContext);
}

/**
 * Wrapper component for settings fields that provides consistent
 * label, description, and styling structure.
 * Eliminates duplicate wrapper code across InputField, SelectField, etc.
 */
function FieldWrapper({
  label,
  description,
  className,
  clickableRow = false,
  children,
}: FieldWrapperProps) {
  const id = useId();
  const wrapperClass = `settings-field ${className ?? ""}`;
  // Inside a clickable-row <label>, keep header content phrasing-safe (span)
  // so the whole row remains valid label content.
  const HeaderTag = clickableRow ? "span" : "div";
  const content = (
    <>
      <HeaderTag className="settings-field-header">
        {clickableRow ? (
          <span className="settings-field-label">{label}</span>
        ) : (
          <label className="settings-field-label" htmlFor={id}>
            {label}
          </label>
        )}
        {description && (
          <span className="settings-field-description">{description}</span>
        )}
      </HeaderTag>
      <FieldControlIdContext.Provider value={id}>
        {children}
      </FieldControlIdContext.Provider>
    </>
  );
  // Clickable rows wrap the whole field in a <label> so the label, description
  // and switch share one large hit target. Inner switch controls must not be
  // nested <label> elements.
  return clickableRow ? (
    <label className={wrapperClass}>{content}</label>
  ) : (
    <div className={wrapperClass}>{content}</div>
  );
}

export default FieldWrapper;

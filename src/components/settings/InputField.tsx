import React from "react";
import FieldWrapper, { useFieldControlId } from "./FieldWrapper";

function InputControl(props: {
  type: "text" | "number";
  value: string;
  onChange: (value: string) => void;
  onBlur?: () => void;
  placeholder?: string;
  readonly: boolean;
  title?: string;
  ariaInvalid?: boolean;
  ariaDescribedBy?: string;
  inputMode?: React.HTMLAttributes<HTMLInputElement>["inputMode"];
}) {
  const id = useFieldControlId();
  return (
    <input
      id={id}
      type={props.type}
      className="settings-field-input"
      value={props.value}
      onChange={(e) => props.onChange(e.target.value)}
      onBlur={props.onBlur}
      placeholder={props.placeholder}
      readOnly={props.readonly}
      title={props.title ?? (props.readonly && props.value ? props.value : undefined)}
      aria-readonly={props.readonly || undefined}
      aria-invalid={props.ariaInvalid}
      aria-describedby={props.ariaDescribedBy}
      inputMode={props.inputMode}
    />
  );
}

interface InputFieldProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  onBlur?: () => void;
  placeholder?: string;
  description?: string;
  type?: "text" | "number";
  readonly?: boolean;
  /** Tooltip for the full value (e.g. a clipped read-only URL). */
  title?: string;
  ariaInvalid?: boolean;
  ariaDescribedBy?: string;
  inputMode?: React.HTMLAttributes<HTMLInputElement>["inputMode"];
}

function InputField({
  label,
  value,
  onChange,
  onBlur,
  placeholder,
  description,
  type = "text",
  readonly = false,
  title,
  ariaInvalid,
  ariaDescribedBy,
  inputMode,
}: InputFieldProps) {
  return (
    <FieldWrapper label={label} description={description}>
      <InputControl
        type={type}
        value={value}
        onChange={onChange}
        onBlur={onBlur}
        placeholder={placeholder}
        readonly={readonly}
        title={title}
        ariaInvalid={ariaInvalid}
        ariaDescribedBy={ariaDescribedBy}
        inputMode={inputMode}
      />
    </FieldWrapper>
  );
}

export default InputField;

import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import {
  renderBuiltinField,
  renderCustomWidget,
  FieldProps,
} from "../settingsRenderers";

type CustomProps = Parameters<typeof renderCustomWidget>[1];

// Mock the built-in field components so we can assert on the coerced props
// they receive (ported from the deleted registry test safety net).
vi.mock("../../components/settings/SelectField", () => ({
  default: ({ label, value }: { label: string; value: string }) => (
    <div data-testid="select-field" data-label={label} data-value={value}>
      SelectField
    </div>
  ),
}));

vi.mock("../../components/settings/SwitchField", () => ({
  default: ({ label, checked }: { label: string; checked: boolean }) => (
    <div
      data-testid="switch-field"
      data-label={label}
      data-checked={String(checked)}
    >
      SwitchField
    </div>
  ),
}));

vi.mock("../../components/settings/InputField", () => ({
  default: ({
    label,
    value,
    onChange,
    onBlur,
    ariaInvalid,
  }: {
    label: string;
    value: string;
    onChange?: (value: string) => void;
    onBlur?: () => void;
    ariaInvalid?: boolean;
  }) => (
    <div data-testid="input-field" data-label={label} data-value={value}>
      <input
        data-testid="input-control"
        value={value}
        aria-invalid={ariaInvalid}
        onChange={(e) => onChange?.(e.target.value)}
        onBlur={onBlur}
      />
    </div>
  ),
}));

vi.mock("../../components/settings/PasswordField", () => ({
  default: ({ label, value }: { label: string; value: string }) => (
    <div data-testid="password-field" data-label={label} data-value={value}>
      PasswordField
    </div>
  ),
}));

describe("renderBuiltinField", () => {
  const baseProps: FieldProps = {
    label: "Test Label",
    value: "test-value",
    onChange: vi.fn(),
  };

  beforeEach(() => {
    vi.clearAllMocks();
  });

  // --- type -> component mapping ---

  it("renders select field", () => {
    render(
      <>
        {renderBuiltinField("select", {
          ...baseProps,
          options: [{ value: "a", label: "A" }],
        })}
      </>
    );
    expect(screen.getByTestId("select-field")).toBeInTheDocument();
  });

  it("renders switch field", () => {
    render(<>{renderBuiltinField("switch", { ...baseProps, value: true })}</>);
    const field = screen.getByTestId("switch-field");
    expect(field).toBeInTheDocument();
    expect(field.dataset.checked).toBe("true");
  });

  it("renders switch field with false value", () => {
    render(<>{renderBuiltinField("switch", { ...baseProps, value: false })}</>);
    expect(screen.getByTestId("switch-field").dataset.checked).toBe("false");
  });

  it("renders input field", () => {
    render(<>{renderBuiltinField("input", baseProps)}</>);
    expect(screen.getByTestId("input-field")).toBeInTheDocument();
  });

  it("renders password field", () => {
    render(<>{renderBuiltinField("password", baseProps)}</>);
    expect(screen.getByTestId("password-field")).toBeInTheDocument();
  });

  it("renders hotkey field (uses select)", () => {
    render(
      <>
        {renderBuiltinField("hotkey", {
          ...baseProps,
          options: [{ value: "ctrl+r", label: "Ctrl+R" }],
        })}
      </>
    );
    expect(screen.getByTestId("select-field")).toBeInTheDocument();
  });

  it("returns null for the custom widget type", () => {
    expect(renderBuiltinField("custom", baseProps)).toBeNull();
  });

  // --- value coercion ---

  it("converts numeric value to string for select", () => {
    render(
      <>
        {renderBuiltinField("select", {
          ...baseProps,
          value: 123,
          options: [{ value: "123", label: "123" }],
        })}
      </>
    );
    expect(screen.getByTestId("select-field").dataset.value).toBe("123");
  });

  it("handles null value gracefully (-> \"\")", () => {
    render(<>{renderBuiltinField("input", { ...baseProps, value: null })}</>);
    expect(screen.getByTestId("input-field").dataset.value).toBe("");
  });

  it("handles undefined value gracefully (-> \"\")", () => {
    render(
      <>{renderBuiltinField("input", { ...baseProps, value: undefined })}</>
    );
    expect(screen.getByTestId("input-field").dataset.value).toBe("");
  });

  it("coerces truthy value to true for switch", () => {
    render(<>{renderBuiltinField("switch", { ...baseProps, value: 1 })}</>);
    expect(screen.getByTestId("switch-field").dataset.checked).toBe("true");
  });

  it("coerces falsy value to false for switch", () => {
    render(<>{renderBuiltinField("switch", { ...baseProps, value: 0 })}</>);
    expect(screen.getByTestId("switch-field").dataset.checked).toBe("false");
  });

  it("handles empty string value", () => {
    render(
      <>
        {renderBuiltinField("input", {
          label: "Test",
          value: "",
          onChange: vi.fn(),
        })}
      </>
    );
    expect(screen.getByTestId("input-field").dataset.value).toBe("");
  });

  it("keeps numeric string value as-is", () => {
    render(
      <>
        {renderBuiltinField("input", {
          label: "Test",
          value: "123",
          onChange: vi.fn(),
        })}
      </>
    );
    expect(screen.getByTestId("input-field").dataset.value).toBe("123");
  });
});

describe("renderCustomWidget", () => {
  it("returns null for an unknown widget name", () => {
    const result = renderCustomWidget("unknown", {} as CustomProps);
    expect(result).toBeNull();
  });

  it("renders a known widget (returns an element)", () => {
    const result = renderCustomWidget("local-models-panel", {
      label: "Test",
      config: { overlay: { theme: "default" }, paste_shortcuts: "", auto_submit_key: "off", always_on_microphone: false, audio_feedback: { enabled: false, volume: 0.6 } },
    } as CustomProps);
    expect(result).not.toBeNull();
  });

  it("routes quit-app through the generic custom widget dispatch", () => {
    const onQuit = vi.fn();
    render(
      <>
        {renderCustomWidget("quit-app", {
          label: "Quit Voxis",
          description: "Exits Voxis completely.",
          onQuit,
        } as CustomProps)}
      </>
    );
    fireEvent.click(screen.getByTestId("settings-quit-app"));
    expect(onQuit).toHaveBeenCalledTimes(1);
  });

  it("routes run-onboarding-again through the generic custom widget dispatch", () => {
    const onRunOnboardingAgain = vi.fn();
    render(
      <>
        {renderCustomWidget("run-onboarding-again", {
          label: "Run onboarding again",
          description: "Reopens the wizard.",
          onRunOnboardingAgain,
        } as CustomProps)}
      </>
    );
    fireEvent.click(screen.getByTestId("settings-run-onboarding-again"));
    expect(onRunOnboardingAgain).toHaveBeenCalledTimes(1);
  });

  it("returns null for removed dead widgets (overlay-backend-select, shortcut-binding-list)", () => {
    expect(
      renderCustomWidget("overlay-backend-select", { label: "Overlay" } as CustomProps)
    ).toBeNull();
    expect(
      renderCustomWidget("shortcut-binding-list", { label: "Bindings" } as CustomProps)
    ).toBeNull();
  });
});

describe("renderBuiltinField numeric inputs", () => {
  it("propagates integer input as a number (convertToTypedValue is bypassed)", () => {
    const onChange = vi.fn();
    render(
      <>
        {renderBuiltinField("input", {
          label: "Margin",
          value: "30",
          onChange,
          numeric: { min: -1000, max: 1000, signed: true },
        })}
      </>
    );
    const input = screen.getByTestId("input-control");
    fireEvent.change(input, { target: { value: "42" } });
    expect(onChange).toHaveBeenCalledWith(42);
    expect(typeof onChange.mock.calls[0][0]).toBe("number");
  });

  it("rejects non-numeric text and passes through only valid numeric prefixes", () => {
    const onChange = vi.fn();
    render(
      <>
        {renderBuiltinField("input", {
          label: "Margin",
          value: "30",
          onChange,
          numeric: { min: -1000, max: 1000, signed: true },
        })}
      </>
    );
    const input = screen.getByTestId("input-control");
    fireEvent.change(input, { target: { value: "abc" } });
    expect(onChange).not.toHaveBeenCalled();

    fireEvent.change(input, { target: { value: "-5" } });
    expect(onChange).toHaveBeenCalledWith(-5);

    // Blank / lone minus are transient drafts only.
    fireEvent.change(input, { target: { value: "" } });
    expect(onChange).toHaveBeenLastCalledWith("");
    fireEvent.change(input, { target: { value: "-" } });
    expect(onChange).toHaveBeenLastCalledWith("-");
  });

  it("rejects minus sign on unsigned numeric fields", () => {
    const onChange = vi.fn();
    render(
      <>
        {renderBuiltinField("input", {
          label: "Hold",
          value: "300",
          onChange,
          numeric: { min: 0, max: 1000 },
        })}
      </>
    );
    const input = screen.getByTestId("input-control");
    fireEvent.change(input, { target: { value: "-5" } });
    expect(onChange).not.toHaveBeenCalled();
  });
});

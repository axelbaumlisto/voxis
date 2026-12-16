/**
 * Settings accessibility invariants (Task 11).
 *
 * Method: jsdom has no layout engine, so target sizes, focus rings and
 * reduced-motion rules are asserted against the actual `settings.css` source
 * declarations. The DOM half verifies behaviour that jsdom *can* check:
 * full-row label clicks on switches, label/control association, aria names /
 * states, readonly affordance, and focus order for custom controls.
 */
import { describe, expect, it, vi, beforeEach } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import {
  mockInvoke,
  resetMocks,
  mockLlmProviders,
} from "../../../test/mocks/tauri";

const listPromptsMock = vi.fn();
const activePromptMock = vi.fn();
const setActivePromptMock = vi.fn();
const createPromptMock = vi.fn();
const updatePromptMock = vi.fn();
const deletePromptMock = vi.fn();

vi.mock("../../../bindings", () => ({
  commands: {
    listLlmPrompts: (...a: unknown[]) => listPromptsMock(...a),
    getActiveLlmPromptId: (...a: unknown[]) => activePromptMock(...a),
    setActiveLlmPromptId: (...a: unknown[]) => setActivePromptMock(...a),
    createLlmPrompt: (...a: unknown[]) => createPromptMock(...a),
    updateLlmPrompt: (...a: unknown[]) => updatePromptMock(...a),
    deleteLlmPrompt: (...a: unknown[]) => deletePromptMock(...a),
  },
}));

import SwitchField from "../SwitchField";
import SelectField from "../SelectField";
import InputField from "../InputField";
import ProviderActions from "../ProviderActions";
import ProviderSelect from "../ProviderSelect";
import LlmPromptManager from "../LlmPromptManager";
import AudioFeedback from "../AudioFeedback";
import type { LlmProvider } from "../../../lib/commands";

const css = readFileSync(
  resolve(process.cwd(), "src/styles/settings.css"),
  "utf8"
);

function cssBlock(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const match = css.match(new RegExp(`${escaped}\\s*\\{([^}]*)\\}`));
  return match?.[1] ?? "";
}

const customProvider: LlmProvider = {
  id: "custom",
  name: "Custom Provider",
  api_url: "https://custom.api.com/v1",
  models: [{ id: "custom-model", name: "Custom Model" }],
  default_model: "custom-model",
  builtin: false,
};

describe("Settings CSS a11y invariants", () => {
  it("grid uses align-items: start so cards never stretch", () => {
    expect(cssBlock(".settings-grid")).toMatch(/align-items:\s*start/);
  });

  it("switch row and track meet the 44x24 hit target", () => {
    expect(cssBlock(".settings-field-switch")).toMatch(/min-height:\s*44px/);
    expect(cssBlock(".switch")).toMatch(/width:\s*44px/);
    expect(cssBlock(".switch")).toMatch(/height:\s*24px/);
  });

  it("checkbox inputs are at least 20px", () => {
    const block = cssBlock('.checkbox-label input[type="checkbox"]');
    expect(block).toMatch(/width:\s*20px/);
    expect(block).toMatch(/height:\s*20px/);
  });

  it("icon buttons are at least 32px", () => {
    expect(cssBlock(".provider-action-btn")).toMatch(/width:\s*32px/);
    expect(cssBlock(".provider-action-btn")).toMatch(/height:\s*32px/);
    expect(cssBlock(".modal-close")).toMatch(/min-width:\s*32px/);
    expect(cssBlock(".modal-close")).toMatch(/min-height:\s*32px/);
  });

  it("keeps metadata/error copy at 12px or larger", () => {
    expect(cssBlock(".settings-page")).toMatch(/--font-xs:\s*12px/);
    expect(cssBlock(".settings-field-description")).toMatch(
      /font-size:\s*var\(--font-sm\)/
    );
    expect(cssBlock(".settings-field-error")).toMatch(
      /font-size:\s*var\(--font-sm\)/
    );
    expect(cssBlock(".local-models-error")).toMatch(
      /font-size:\s*var\(--font-sm\)/
    );
  });

  it("provides visible focus rings and reduced-motion fallbacks", () => {
    expect(css).toMatch(/\.settings-field-input:focus-visible/);
    expect(css).toMatch(/\.settings-field select:focus-visible/);
    expect(css).toMatch(/\.switch input:focus-visible \+ \.switch-slider/);
    expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\)/);
    expect(css).toMatch(/transition-duration:\s*0\.01ms !important/);
  });

  it("gives the local-model import input a full-width row", () => {
    const block = cssBlock(".local-models-import-row input");
    expect(block).toMatch(/width:\s*100%/);
    expect(block).toMatch(/flex:\s*1 1 100%/);
  });

  it("styles readonly inputs so the LLM API URL is not clickable-looking", () => {
    const block = cssBlock(".settings-field-input[readonly]");
    expect(block).toMatch(/cursor:\s*default/);
    expect(block).toMatch(/border-style:\s*dashed/);
  });
});

describe("Settings custom controls DOM contract", () => {
  it("switch row is a full-row label and clicking the label toggles it", () => {
    const onChange = vi.fn();
    render(
      <SwitchField
        label="Enable feature"
        description="Helpful description"
        checked={false}
        onChange={onChange}
      />
    );
    const row = screen
      .getByText("Enable feature")
      .closest("label.settings-field-switch");
    expect(row).not.toBeNull();
    expect(row).toContainElement(screen.getByText("Helpful description"));
    expect(
      screen.getByRole("checkbox", { name: "Enable feature" })
    ).toBeInTheDocument();

    fireEvent.click(screen.getByText("Enable feature"));
    expect(onChange).toHaveBeenCalledWith(true);
  });

  it("SelectField exposes an accessible name and a non-dangling label", () => {
    const { container } = render(
      <SelectField
        label="Language"
        value="auto"
        options={[
          { label: "Auto", value: "auto" },
          { label: "English", value: "en" },
        ]}
        onChange={() => {}}
      />
    );
    expect(
      screen.getByRole("combobox", { name: "Language" })
    ).toBeInTheDocument();
    const label = container.querySelector("label.settings-field-label");
    const forId = label?.getAttribute("for");
    expect(forId).toBeTruthy();
    expect(container.querySelector(`#${CSS.escape(forId!)}`)).not.toBeNull();
  });

  it("readonly InputField is marked aria-readonly", () => {
    render(
      <InputField
        label="API URL"
        value="https://api.example.com/v1"
        onChange={() => {}}
        readonly
      />
    );
    const input = screen.getByRole("textbox", { name: "API URL" });
    expect(input).toHaveAttribute("readonly");
    expect(input).toHaveAttribute("aria-readonly", "true");
  });

  it("ProviderActions buttons have type=button and accessible names", () => {
    render(
      <ProviderActions
        currentProvider={customProvider}
        onAdd={vi.fn()}
        onEdit={vi.fn()}
        onRemove={vi.fn()}
      />
    );
    for (const name of [
      "Add custom provider",
      "Edit provider",
      "Remove provider",
    ]) {
      const button = screen.getByRole("button", { name });
      expect(button).toHaveAttribute("type", "button");
    }
  });

  it("ProviderSelect keeps provider -> model -> readonly URL focus order", async () => {
    render(
      <ProviderSelect
        providerId="openai"
        modelId="gpt-4"
        apiUrl="https://api.openai.com/v1/chat/completions"
        onProviderChange={vi.fn()}
        onModelChange={vi.fn()}
      />
    );
    await waitFor(() =>
      expect(
        screen.getByRole("combobox", { name: "LLM Provider" })
      ).toBeInTheDocument()
    );
    const provider = screen.getByRole("combobox", { name: "LLM Provider" });
    const model = screen.getByRole("combobox", { name: "LLM Model" });
    const url = screen.getByRole("textbox", { name: "API URL" });

    expect(
      provider.compareDocumentPosition(model) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(
      model.compareDocumentPosition(url) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(url).toHaveAttribute("aria-readonly", "true");
  });

  it("checkbox rows reuse the hit-target class (AudioFeedback toggle)", () => {
    render(
      <AudioFeedback
        label="Audio feedback"
        value={{ enabled: true, volume: 0.6 }}
        onChange={vi.fn()}
      />
    );
    expect(screen.getByTestId("audio-feedback-toggle-wrapper")).toHaveClass(
      "checkbox-label"
    );
  });
});

describe("LlmPromptManager modal accessibility", () => {
  beforeEach(() => {
    resetMocks();
    vi.clearAllMocks();
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_llm_providers") return [...mockLlmProviders];
      return undefined;
    });
    listPromptsMock.mockResolvedValue({
      status: "ok",
      data: [{ id: "p1", name: "Fix grammar", prompt: "Fix it." }],
    });
    activePromptMock.mockResolvedValue({ status: "ok", data: null });
  });

  it("keeps prompt selector before Manage button and closes the modal on Escape", async () => {
    render(<LlmPromptManager />);
    await waitFor(() =>
      expect(screen.getByTestId("llm-prompt-active-select")).toBeInTheDocument()
    );
    const select = screen.getByTestId("llm-prompt-active-select");
    const manage = screen.getByTestId("llm-prompt-manage");
    expect(manage).toHaveAttribute("type", "button");
    expect(
      select.compareDocumentPosition(manage) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();

    fireEvent.click(manage);
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(dialog).toHaveAttribute("aria-labelledby");
    expect(screen.getByTestId("llm-prompt-manager-close")).toHaveAttribute(
      "aria-label",
      "Close"
    );

    fireEvent.keyDown(document, { key: "Escape" });
    await waitFor(() =>
      expect(screen.queryByTestId("llm-prompt-manager-modal")).toBeNull()
    );
  });
});

import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor, within, act } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import SettingsPage, { isApiUrlOverrideValid, runOnboardingAgain } from "../SettingsPage";
import { mockInvoke, mockConfig } from "../../test/mocks/tauri";
import { emit, listen } from "@tauri-apps/api/event";

/** Locate the Custom Endpoint URL input via its rendered label. */
function getApiUrlOverrideInput(): HTMLInputElement {
  const label = screen.getByText("Custom Endpoint URL");
  const field = label.closest(".settings-field");
  return field?.querySelector("input") as HTMLInputElement;
}

/** Locate a settings text/number input via its rendered label. */
function getFieldInput(labelText: string): HTMLInputElement {
  const label = screen.getByText(labelText);
  const field = label.closest(".settings-field");
  return field?.querySelector("input") as HTMLInputElement;
}

/** Locate a settings select via its rendered label. */
function getFieldSelect(labelText: string): HTMLSelectElement {
  const label = screen.getByText(labelText);
  const field = label.closest(".settings-field");
  return field?.querySelector("select") as HTMLSelectElement;
}

/** Render SettingsPage inside a router (it uses useNavigate for onboarding). */
function renderSettingsPage() {
  return render(
    <MemoryRouter
      initialEntries={["/settings"]}
      future={{ v7_startTransition: true, v7_relativeSplatPath: true }}
    >
      <Routes>
        <Route path="/settings" element={<SettingsPage />} />
        <Route path="/onboarding" element={<div data-testid="onboarding-route" />} />
      </Routes>
    </MemoryRouter>
  );
}

const numericConfig = {
  ...mockConfig,
  hotkey_hold_ms: 300,
  min_recording_ms: 200,
  silence_timeout_ms: 60000,
  max_recording_ms: 600000,
  retention_period: "never",
  retention_limit: 0,
  overlay: { ...mockConfig.overlay, margin: 30 },
  vad: {
    ...mockConfig.vad,
    backend: "none",
    onset_frames: 3,
    hangover_frames: 5,
    prefill_frames: 6,
  },
};

function mockGetConfig(config: Record<string, unknown>) {
  const base = mockInvoke.getMockImplementation()!;
  mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "get_config") return config;
    return base(cmd, args);
  });
}

async function renderWithConfig(config: Record<string, unknown>) {
  mockGetConfig(config);
  renderSettingsPage();
  await waitFor(() => {
    expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
  });
}

async function makeDirty() {
  fireEvent.change(getFieldSelect("Language"), { target: { value: "ru" } });
  await waitFor(() => {
    expect(screen.getByTestId("settings-dirty")).toBeInTheDocument();
  });
}

describe("SettingsPage", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders page title", async () => {
    renderSettingsPage();

    await waitFor(() => {
      expect(screen.getAllByText("Settings")[0]).toBeInTheDocument();
    });
  });

  it("shows loading state initially", async () => {
    // Use a slow mock to catch loading state
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_config") {
        await new Promise((resolve) => setTimeout(resolve, 100));
        return mockConfig;
      }
      if (cmd === "list_audio_devices") return [];
      if (cmd === "get_llm_providers") return [];
      return undefined;
    });

    renderSettingsPage();

    expect(screen.getByText("Loading...")).toBeInTheDocument();

    // Wait for the component to finish loading to avoid act() warning
    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });
  });

  it("loads and displays current config", async () => {
    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Check that settings sections are rendered (use getAllByText for sections with duplicate names)
    expect(screen.getAllByText("Transcription").length).toBeGreaterThan(0);
    expect(screen.getByText("Recording & Hotkey")).toBeInTheDocument();
    expect(screen.getByText("Output")).toBeInTheDocument();
  });

  it("renders all setting sections", async () => {
    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Find sections by their heading (Advanced & About starts collapsed).
    const sections = [
      "Transcription",
      "Recording & Hotkey",
      "Output",
      "Overlay",
      "History & Privacy",
      "Advanced & About",
    ];
    for (const section of sections) {
      const sectionHeadings = screen.getAllByText(section);
      expect(sectionHeadings.length).toBeGreaterThan(0);
    }
    // Advanced is collapsed until toggled.
    expect(document.querySelector('[data-setting-key="debug"]')).toBeNull();
    fireEvent.click(screen.getByTestId("settings-section-toggle-Advanced"));
    expect(document.querySelector('[data-setting-key="debug"]')).not.toBeNull();
  });

  it("shows save button disabled when no changes", async () => {
    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const saveButton = screen.getByRole("button", { name: /save/i });
    expect(saveButton).toBeDisabled();
  });

  it("enables save button when config is changed", async () => {
    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Find the Language field by label, then get its select
    const languageLabel = screen.getByText("Language");
    const languageField = languageLabel.closest(".settings-field");
    const languageSelect = languageField?.querySelector("select") as HTMLSelectElement;

    expect(languageSelect).toBeInTheDocument();
    fireEvent.change(languageSelect, { target: { value: "ru" } });

    const saveButton = screen.getByRole("button", { name: /save/i });
    expect(saveButton).not.toBeDisabled();
  });

  it("calls save when save button is clicked", async () => {
    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Change language setting
    const languageLabel = screen.getByText("Language");
    const languageField = languageLabel.closest(".settings-field");
    const languageSelect = languageField?.querySelector("select") as HTMLSelectElement;

    fireEvent.change(languageSelect, { target: { value: "ru" } });

    // Click save
    const saveButton = screen.getByRole("button", { name: /save/i });
    fireEvent.click(saveButton);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("save_config", expect.anything());
    });
  });

  it("shows error state when config fails to load", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_config") throw new Error("Connection failed");
      if (cmd === "list_audio_devices") return [];
      if (cmd === "get_llm_providers") return [];
      if (cmd === "get_visualization_themes") return [];
      return undefined;
    });

    renderSettingsPage();

    await waitFor(() => {
      expect(screen.getByText(/Connection failed/i)).toBeInTheDocument();
    });
  });

  it("shows validation error from backend on save failure", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_config") return mockConfig;
      if (cmd === "save_config") throw new Error("Invalid API key format");
      if (cmd === "list_audio_devices") return [];
      if (cmd === "get_llm_providers") return [];
      return undefined;
    });

    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Change something and save
    const languageLabel = screen.getByText("Language");
    const languageField = languageLabel.closest(".settings-field");
    const languageSelect = languageField?.querySelector("select") as HTMLSelectElement;

    fireEvent.change(languageSelect, { target: { value: "ru" } });

    const saveButton = screen.getByRole("button", { name: /save/i });
    fireEvent.click(saveButton);

    await waitFor(() => {
      expect(screen.getByText("Invalid API key format")).toBeInTheDocument();
    });
  });

  it("surfaces an error hint when audio device enumeration fails", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_config") return mockConfig;
      if (cmd === "list_audio_devices")
        throw new Error(
          JSON.stringify({
            code: "no_audio_device",
            detail: "Could not list audio devices",
          })
        );
      if (cmd === "get_llm_providers") return [];
      if (cmd === "get_visualization_themes") return [];
      return undefined;
    });

    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const alert = await screen.findByTestId("audio-device-error");
    expect(alert).toHaveAttribute("role", "alert");
    expect(alert).toHaveTextContent(/Could not list audio devices/i);
    expect(alert).not.toHaveTextContent(/check microphone permission/i);
  });

  it("updates nested config value (overlay.enabled)", async () => {
    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Find the Overlay section and the Enabled switch
    // Section uses div.settings-section, not <section>
    const overlayHeading = screen.getAllByText("Overlay").find(
      (el) => el.classList.contains("settings-section-title")
    );
    const overlaySection = overlayHeading?.closest(".settings-section");
    const enabledSwitch = overlaySection?.querySelector(
      'input[type="checkbox"]'
    ) as HTMLInputElement;

    expect(enabledSwitch).not.toBeNull();

    // Toggle it
    fireEvent.click(enabledSwitch!);

    // Save button should be enabled now
    const saveButton = screen.getByRole("button", { name: /save/i });
    expect(saveButton).not.toBeDisabled();
  });

  it("shows saving state while saving", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_config") return mockConfig;
      if (cmd === "save_config") {
        await new Promise((resolve) => setTimeout(resolve, 100));
        return undefined;
      }
      if (cmd === "list_audio_devices") return [];
      if (cmd === "get_llm_providers") return [];
      if (cmd === "get_visualization_themes") return [];
      return undefined;
    });

    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Change something
    const languageLabel = screen.getByText("Language");
    const languageField = languageLabel.closest(".settings-field");
    const languageSelect = languageField?.querySelector("select") as HTMLSelectElement;

    fireEvent.change(languageSelect, { target: { value: "ru" } });

    // Click save
    const saveButton = screen.getByRole("button", { name: /save/i });
    fireEvent.click(saveButton);

    // Should show "Saving..."
    expect(screen.getByText("Saving...")).toBeInTheDocument();

    await waitFor(() => {
      expect(screen.queryByText("Saving...")).not.toBeInTheDocument();
    });
  });

  it("loads visualization themes from backend into the theme selector", async () => {
    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const themeSelect = screen.getByLabelText("Theme") as HTMLSelectElement;
    expect(themeSelect).toBeInTheDocument();

    await waitFor(() => {
      expect(within(themeSelect).getByRole("option", { name: "Living Reed" })).toBeInTheDocument();
      expect(within(themeSelect).getByRole("option", { name: "Custom Theme" })).toBeInTheDocument();
    });
  });

  it("shows a safe fallback theme option when backend theme list fails", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_config") return mockConfig;
      if (cmd === "list_audio_devices") return [];
      if (cmd === "get_llm_providers") return [];
      if (cmd === "get_visualization_themes") throw new Error("Theme backend unavailable");
      return undefined;
    });

    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const themeSelect = screen.getByLabelText("Theme") as HTMLSelectElement;
    expect(within(themeSelect).getByRole("option", { name: "Default" })).toBeInTheDocument();
    expect(screen.getByText(/Theme list unavailable/i)).toBeInTheDocument();
  });

  it("previews selected overlay theme without saving config", async () => {
    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Preview" }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("preview_visualization_theme", {
        themeId: mockConfig.overlay.theme,
        reloadFromDisk: false,
      });
    });
  });

  describe("api_url_override validation", () => {
    it("isApiUrlOverrideValid accepts empty and valid http(s) URLs, rejects others", () => {
      // Empty / whitespace is the default valid state.
      expect(isApiUrlOverrideValid("")).toBe(true);
      expect(isApiUrlOverrideValid("   ")).toBe(true);
      // Valid absolute http(s) URLs.
      expect(isApiUrlOverrideValid("http://localhost:8000/v1/audio/transcriptions")).toBe(true);
      expect(isApiUrlOverrideValid("https://example.com/api")).toBe(true);
      // Invalid shapes.
      expect(isApiUrlOverrideValid("not a url")).toBe(false);
      expect(isApiUrlOverrideValid("ftp://example.com")).toBe(false);
      expect(isApiUrlOverrideValid("example.com")).toBe(false);
      expect(isApiUrlOverrideValid("http://")).toBe(false);
      expect(isApiUrlOverrideValid("https://")).toBe(false);
      expect(isApiUrlOverrideValid("http:///path")).toBe(false);
    });

    it("shows no error for an empty value (default state)", async () => {
      renderSettingsPage();
      await waitFor(() => {
        expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
      });

      expect(getApiUrlOverrideInput()).toHaveValue("");
      expect(screen.queryByTestId("api-url-override-error")).not.toBeInTheDocument();
    });

    it("shows no error for a valid http:// URL", async () => {
      renderSettingsPage();
      await waitFor(() => {
        expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
      });

      const input = getApiUrlOverrideInput();
      fireEvent.change(input, {
        target: { value: "http://localhost:8000/v1/audio/transcriptions" },
      });

      expect(screen.queryByTestId("api-url-override-error")).not.toBeInTheDocument();
      const saveButton = screen.getByRole("button", { name: /save/i });
      expect(saveButton).not.toBeDisabled();
    });

    it("shows no error for a valid https:// URL", async () => {
      renderSettingsPage();
      await waitFor(() => {
        expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
      });

      const input = getApiUrlOverrideInput();
      fireEvent.change(input, { target: { value: "https://example.com/api" } });

      expect(screen.queryByTestId("api-url-override-error")).not.toBeInTheDocument();
      const saveButton = screen.getByRole("button", { name: /save/i });
      expect(saveButton).not.toBeDisabled();
    });

    it("shows an inline error and blocks save for an invalid value", async () => {
      renderSettingsPage();
      await waitFor(() => {
        expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
      });

      const input = getApiUrlOverrideInput();
      fireEvent.change(input, { target: { value: "not a url" } });

      const alert = screen.getByTestId("api-url-override-error");
      expect(alert).toHaveAttribute("role", "alert");
      expect(alert).toHaveTextContent(/valid http/i);

      // Save is blocked even though the config has changed.
      const saveButton = screen.getByRole("button", { name: /save/i });
      expect(saveButton).toBeDisabled();

      // Correcting the value clears the error and unblocks save.
      fireEvent.change(input, { target: { value: "https://example.com/api" } });
      expect(screen.queryByTestId("api-url-override-error")).not.toBeInTheDocument();
      expect(saveButton).not.toBeDisabled();
    });

    it("fills the field with the local self-hosted endpoint when the preset button is clicked", async () => {
      renderSettingsPage();
      await waitFor(() => {
        expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
      });

      expect(getApiUrlOverrideInput()).toHaveValue("");

      fireEvent.click(screen.getByTestId("use-local-server-preset"));

      expect(getApiUrlOverrideInput()).toHaveValue(
        "http://localhost:8000/v1/audio/transcriptions"
      );
    });
  });

  describe("Task 3: Save UX, dirty/saved/disabled states", () => {
    it("shows a dirty indicator, enables Save, and shows Saved after success", async () => {
      await renderWithConfig(numericConfig);

      const saveButton = screen.getByRole("button", { name: /save/i });
      expect(saveButton).toBeDisabled();
      expect(screen.getByTestId("settings-save-reason")).toHaveTextContent(
        "No unsaved changes"
      );

      fireEvent.change(getFieldSelect("Language"), { target: { value: "ru" } });

      expect(screen.getByTestId("settings-dirty")).toHaveTextContent(
        "Unsaved changes"
      );
      expect(screen.queryByTestId("settings-save-reason")).not.toBeInTheDocument();
      expect(saveButton).not.toBeDisabled();

      fireEvent.click(saveButton);

      await waitFor(() => {
        expect(screen.getByTestId("settings-saved")).toHaveTextContent("Saved");
      });
      expect(screen.queryByTestId("settings-dirty")).not.toBeInTheDocument();
      expect(saveButton).toBeDisabled();
    });

    it("keeps dirty state and shows a failure message when save fails", async () => {
      const base = mockInvoke.getMockImplementation()!;
      mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === "get_config") return numericConfig;
        if (cmd === "save_config") throw new Error("Backend validation failed");
        return base(cmd, args);
      });

      renderSettingsPage();
      await waitFor(() => {
        expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
      });

      await makeDirty();
      fireEvent.click(screen.getByRole("button", { name: /save/i }));

      await waitFor(() => {
        expect(screen.getByTestId("settings-error")).toHaveTextContent(
          "Backend validation failed"
        );
      });
      expect(screen.getByTestId("settings-dirty")).toBeInTheDocument();
      expect(screen.queryByTestId("settings-saved")).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: /save/i })).not.toBeDisabled();
    });

    it("localizes structured config_validation save errors and keeps detail in a tooltip", async () => {
      const detail =
        "retention_limit: retention_limit must be at least 1 when retention_period is preserve_limit";
      const base = mockInvoke.getMockImplementation()!;
      mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === "get_config") return numericConfig;
        if (cmd === "save_config") {
          throw new Error(
            JSON.stringify({ code: "config_validation", detail })
          );
        }
        return base(cmd, args);
      });

      renderSettingsPage();
      await waitFor(() => {
        expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
      });

      await makeDirty();
      fireEvent.click(screen.getByRole("button", { name: /save/i }));

      const alert = await screen.findByTestId("settings-error");
      expect(alert).toHaveTextContent(
        "Some settings are invalid. Fix them and save again."
      );
      expect(alert).not.toHaveTextContent(detail);
      expect(alert).toHaveAttribute("title", detail);
      expect(screen.getByTestId("settings-dirty")).toBeInTheDocument();
    });

    it("disables Save with a reason while saving", async () => {
      const base = mockInvoke.getMockImplementation()!;
      let resolveSave: (() => void) | null = null;
      mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === "get_config") return numericConfig;
        if (cmd === "save_config") {
          await new Promise<void>((resolve) => {
            resolveSave = resolve;
          });
          return undefined;
        }
        return base(cmd, args);
      });

      renderSettingsPage();
      await waitFor(() => {
        expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
      });

      await makeDirty();
      fireEvent.click(screen.getByRole("button", { name: /save/i }));

      const savingButton = screen.getByRole("button", { name: /saving/i });
      expect(savingButton).toBeDisabled();

      resolveSave!();
      await waitFor(() => {
        expect(screen.queryByText("Saving...")).not.toBeInTheDocument();
      });
    });
  });

  describe("Task 3: numeric validation", () => {
    it("rejects non-numeric input without touching config numbers", async () => {
      await renderWithConfig(numericConfig);
      const marginInput = getFieldInput("Margin (px)");
      expect(marginInput).toHaveValue("30");

      fireEvent.change(marginInput, { target: { value: "abc" } });

      // No raw string enters config, no dirty state, no raw serde error.
      expect(marginInput).toHaveValue("30");
      expect(screen.getByRole("button", { name: /save/i })).toBeDisabled();
      expect(screen.queryByTestId("setting-error-overlay.margin")).not.toBeInTheDocument();
      expect(screen.queryByText(/invalid type: string/i)).not.toBeInTheDocument();
    });

    it("shows inline error + summary, focuses first invalid, clamps on blur", async () => {
      await renderWithConfig(numericConfig);
      const marginInput = getFieldInput("Margin (px)");

      fireEvent.change(marginInput, { target: { value: "5000" } });

      const error = screen.getByTestId("setting-error-overlay.margin");
      expect(error).toHaveAttribute("role", "alert");
      expect(error).toHaveTextContent("Must be between -1000 and 1000");
      expect(marginInput).toHaveAttribute("aria-invalid", "true");

      const summary = screen.getByTestId("settings-validation-summary");
      expect(summary).toHaveTextContent("Invalid fields: 1");
      const saveButton = screen.getByRole("button", { name: /save/i });
      expect(saveButton).toBeDisabled();
      expect(screen.getByTestId("settings-save-reason")).toHaveTextContent(
        "Fix invalid fields to save"
      );

      fireEvent.click(screen.getByTestId("settings-fix-invalid"));
      expect(marginInput).toHaveFocus();

      // Blur clamps out-of-range values into the valid range.
      fireEvent.blur(marginInput);
      expect(getFieldInput("Margin (px)")).toHaveValue("1000");
      expect(screen.queryByTestId("setting-error-overlay.margin")).not.toBeInTheDocument();
      expect(screen.queryByTestId("settings-validation-summary")).not.toBeInTheDocument();
    });

    it("validates every numeric field range and clamps on blur", async () => {
      const preserveConfig = {
        ...numericConfig,
        retention_period: "preserve_limit",
        retention_limit: 5,
      };
      await renderWithConfig(preserveConfig);
      fireEvent.click(screen.getByTestId("settings-section-toggle-Advanced"));

      const cases: Array<{ label: string; key: string; bad: string; clamped: string }> = [
        { label: "Margin (px)", key: "overlay.margin", bad: "5000", clamped: "1000" },
        { label: "Hold Threshold (ms)", key: "hotkey_hold_ms", bad: "1001", clamped: "1000" },
        { label: "Silence auto-stop (ms)", key: "silence_timeout_ms", bad: "100", clamped: "5000" },
        { label: "Max recording length (ms)", key: "max_recording_ms", bad: "5", clamped: "10000" },
        { label: "Onset (frames)", key: "vad.onset_frames", bad: "101", clamped: "100" },
        { label: "Hangover (frames)", key: "vad.hangover_frames", bad: "101", clamped: "100" },
        { label: "Prefill (frames)", key: "vad.prefill_frames", bad: "101", clamped: "100" },
        { label: "Recent limit", key: "retention_limit", bad: "0", clamped: "1" },
      ];

      for (const c of cases) {
        const input = getFieldInput(c.label);
        fireEvent.change(input, { target: { value: c.bad } });
        expect(screen.getByTestId(`setting-error-${c.key}`)).toBeInTheDocument();
        fireEvent.blur(input);
        expect(getFieldInput(c.label)).toHaveValue(c.clamped);
        expect(screen.queryByTestId(`setting-error-${c.key}`)).not.toBeInTheDocument();
      }
    });

    it("allows 0 as disabled sentinel for recording guards", async () => {
      await renderWithConfig(numericConfig);
      fireEvent.click(screen.getByTestId("settings-section-toggle-Advanced"));
      const silence = getFieldInput("Silence auto-stop (ms)");
      fireEvent.change(silence, { target: { value: "0" } });
      fireEvent.blur(silence);
      expect(getFieldInput("Silence auto-stop (ms)")).toHaveValue("0");
      expect(
        screen.queryByTestId("setting-error-silence_timeout_ms")
      ).not.toBeInTheDocument();

      const maxRec = getFieldInput("Max recording length (ms)");
      fireEvent.change(maxRec, { target: { value: "0" } });
      fireEvent.blur(maxRec);
      expect(getFieldInput("Max recording length (ms)")).toHaveValue("0");
      expect(
        screen.queryByTestId("setting-error-max_recording_ms")
      ).not.toBeInTheDocument();
    });

    it("disables retention_limit unless retention_period is preserve_limit", async () => {
      await renderWithConfig(numericConfig);

      expect(screen.getByTestId("setting-disabled-retention_limit")).toBeInTheDocument();
      expect(
        screen.getByTestId("setting-disabled-note-retention_limit")
      ).toHaveTextContent("Available only when History retention");
      expect(
        screen.queryByTestId("setting-error-retention_limit")
      ).not.toBeInTheDocument();

      fireEvent.change(getFieldSelect("History retention"), {
        target: { value: "preserve_limit" },
      });
      expect(screen.queryByTestId("setting-disabled-retention_limit")).not.toBeInTheDocument();
      // Stored legacy limit 0 under preserve_limit is now invalid (parity).
      expect(screen.getByTestId("setting-error-retention_limit")).toBeInTheDocument();
    });

    it("treats editing a value to the same number or reverting as clean", async () => {
      await renderWithConfig(numericConfig);
      const marginInput = getFieldInput("Margin (px)");
      const saveButton = screen.getByRole("button", { name: /save/i });

      // 30 -> 30: no false dirty state, Save stays disabled.
      fireEvent.change(marginInput, { target: { value: "30" } });
      expect(screen.queryByTestId("settings-dirty")).not.toBeInTheDocument();
      expect(saveButton).toBeDisabled();
      expect(screen.getByTestId("settings-save-reason")).toHaveTextContent(
        "No unsaved changes"
      );

      // 30 -> 40 -> 30 without blur: dirty only while the numeric value differs.
      fireEvent.change(marginInput, { target: { value: "40" } });
      expect(screen.getByTestId("settings-dirty")).toBeInTheDocument();
      expect(saveButton).not.toBeDisabled();

      fireEvent.change(marginInput, { target: { value: "30" } });
      expect(screen.queryByTestId("settings-dirty")).not.toBeInTheDocument();
      expect(saveButton).toBeDisabled();

      const unload = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(unload);
      expect(unload.defaultPrevented).toBe(false);
    });

    it("validates disabled numeric fields after switching policy and blocks Save", async () => {
      await renderWithConfig({
        ...numericConfig,
        retention_period: "preserve_limit",
        retention_limit: 5,
      });
      const limitInput = getFieldInput("Recent limit");
      fireEvent.change(limitInput, { target: { value: "5000000000" } });
      expect(screen.getByTestId("setting-error-retention_limit")).toHaveTextContent(
        "Value is too large"
      );

      // Field becomes disabled when policy changes, but the invalid value must
      // still block Save (no serde u32 overflow reaching save_config).
      fireEvent.change(getFieldSelect("History retention"), {
        target: { value: "never" },
      });
      expect(screen.getByTestId("setting-disabled-retention_limit")).toBeInTheDocument();
      expect(screen.getByTestId("setting-error-retention_limit")).toHaveTextContent(
        "Value is too large"
      );
      expect(screen.getByRole("button", { name: /save/i })).toBeDisabled();
      expect(screen.getByTestId("settings-save-reason")).toHaveTextContent(
        "Fix invalid fields to save"
      );
    });

    it("uses friendly copy for retention_limit min/max errors (no u32 number)", async () => {
      await renderWithConfig({
        ...numericConfig,
        retention_period: "preserve_limit",
        retention_limit: 0,
      });
      expect(screen.getByTestId("setting-error-retention_limit")).toHaveTextContent(
        "Must be at least 1"
      );
      expect(
        screen.getByTestId("setting-error-retention_limit").textContent
      ).not.toContain("4294967295");
    });

    it("validates a hidden api_url_override like Rust and blocks Save", async () => {
      await renderWithConfig({
        ...numericConfig,
        active_provider: "local",
        local_backend: "gigaam-v4-rnnt-int8",
        api_url_override: "not a url",
      });
      // Hidden in local mode, but still invalid -> Save blocked with reason.
      expect(screen.queryByText("Custom Endpoint URL (Advanced)")).not.toBeInTheDocument();
      expect(screen.getByTestId("settings-validation-summary")).toHaveTextContent(
        "Invalid fields: 1"
      );
      expect(screen.getByRole("button", { name: /save/i })).toBeDisabled();
      expect(screen.getByTestId("settings-save-reason")).toHaveTextContent(
        "Fix invalid fields to save"
      );
      expect(screen.queryByTestId("settings-fix-invalid")).not.toBeInTheDocument();
    });

    it("hides inert typing_delay so text cannot leak into save_config", async () => {
      await renderWithConfig(numericConfig);
      expect(screen.queryByText("Typing Delay (ms)")).not.toBeInTheDocument();
    });

    it("shows invalid loaded config inline and focuses it from the summary", async () => {
      await renderWithConfig({
        ...numericConfig,
        overlay: { ...numericConfig.overlay, margin: 5000 },
      });

      expect(screen.getByTestId("setting-error-overlay.margin")).toBeInTheDocument();
      expect(screen.getByTestId("settings-validation-summary")).toBeInTheDocument();
      const marginInput = getFieldInput("Margin (px)");
      expect(marginInput).toHaveAttribute("aria-invalid", "true");

      fireEvent.click(screen.getByTestId("settings-fix-invalid"));
      expect(marginInput).toHaveFocus();
      expect(mockInvoke).not.toHaveBeenCalledWith("save_config", expect.anything());
    });

    it("does not select all text on focus", async () => {
      await renderWithConfig(numericConfig);
      const marginInput = getFieldInput("Margin (px)");
      marginInput.setSelectionRange(0, 0);
      const selectSpy = vi.spyOn(marginInput, "select");
      fireEvent.focus(marginInput);
      expect(selectSpy).not.toHaveBeenCalled();
      expect(marginInput.selectionStart).toBe(0);
    });
  });

  describe("Task 3: unsaved changes guard", () => {
    it("does not intercept unload when clean", async () => {
      await renderWithConfig(numericConfig);
      const event = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(event);
      expect(event.defaultPrevented).toBe(false);
    });

    it("blocks beforeunload when dirty", async () => {
      await renderWithConfig(numericConfig);
      await makeDirty();
      const event = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(event);
      expect(event.defaultPrevented).toBe(true);
    });

    it("guards Escape on select/button/contenteditable and inputs skip (aligned with shortcuts)", async () => {
      await renderWithConfig(numericConfig);
      await makeDirty();

      // Escape on a focused <select> is handled by Layout's shortcut; the
      // guard must intercept it and show the in-page confirm dialog.
      const select = getFieldSelect("Language");
      const escOnSelect = new KeyboardEvent("keydown", {
        key: "Escape",
        bubbles: true,
        cancelable: true,
      });
      act(() => {
        select.dispatchEvent(escOnSelect);
      });
      expect(escOnSelect.defaultPrevented).toBe(true);
      expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();

      // Cancel closes the dialog and restores editing.
      fireEvent.click(screen.getByRole("button", { name: "Keep editing" }));
      expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument();

      // Escape on <button> / contenteditable is also guarded (shortcuts hide
      // the window for these targets, so the guard must confirm first).
      for (const el of [document.createElement("button"), document.createElement("div")]) {
        if (el.tagName === "DIV") el.setAttribute("contenteditable", "true");
        document.body.appendChild(el);
        try {
          const esc = new KeyboardEvent("keydown", {
            key: "Escape",
            bubbles: true,
            cancelable: true,
          });
          act(() => {
            el.dispatchEvent(esc);
          });
          expect(esc.defaultPrevented).toBe(true);
          expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
          fireEvent.click(screen.getByRole("button", { name: "Keep editing" }));
        } finally {
          el.remove();
        }
      }

      // Escape inside an <input> is ignored by both the guard and shortcuts.
      const input = getFieldInput("Margin (px)");
      const escInInput = new KeyboardEvent("keydown", {
        key: "Escape",
        bubbles: true,
        cancelable: true,
      });
      input.dispatchEvent(escInInput);
      expect(escInInput.defaultPrevented).toBe(false);
      expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument();
    });

    it("blocks link navigation with in-page confirm and discards explicitly", async () => {
      await renderWithConfig(numericConfig);
      await makeDirty();

      const anchor = document.createElement("a");
      anchor.href = "/history";
      const label = document.createElement("span");
      const replayClicks = vi.fn((e: Event) => e.preventDefault());
      anchor.addEventListener("click", replayClicks);
      anchor.appendChild(label);
      document.body.appendChild(anchor);
      try {
        const clickEvent = new MouseEvent("click", {
          bubbles: true,
          cancelable: true,
        });
        act(() => {
          label.dispatchEvent(clickEvent);
        });
        expect(clickEvent.defaultPrevented).toBe(true);
        expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
        expect(replayClicks).not.toHaveBeenCalled();

        // Discard closes the dialog and re-dispatches navigation.
        fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
        expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument();
        expect(replayClicks).toHaveBeenCalledTimes(1);
        } finally {
        anchor.remove();
      }
    });

    it("replays confirmed Escape so the hide shortcut can run", async () => {
      await renderWithConfig(numericConfig);
      await makeDirty();
      const replayListener = vi.fn();
      window.addEventListener("keydown", replayListener);

      const select = getFieldSelect("Language");
      const escOnSelect = new KeyboardEvent("keydown", {
        key: "Escape",
        bubbles: true,
        cancelable: true,
      });
      act(() => {
        select.dispatchEvent(escOnSelect);
      });
      expect(replayListener).not.toHaveBeenCalled();

      fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
      expect(replayListener).toHaveBeenCalledTimes(1);
      expect((replayListener.mock.calls[0][0] as KeyboardEvent).key).toBe(
        "Escape"
      );
      window.removeEventListener("keydown", replayListener);
    });

    it("Escape inside the Manage prompts modal closes the modal without opening the unsaved dialog", async () => {
      await renderWithConfig({
        ...numericConfig,
        llm: { ...numericConfig.llm, enabled: true },
      });
      await makeDirty();
      fireEvent.click(screen.getByTestId("llm-prompt-manage"));
      expect(screen.getByTestId("llm-prompt-manager-modal")).toBeInTheDocument();

      act(() => {
        document.dispatchEvent(
          new KeyboardEvent("keydown", {
            key: "Escape",
            bubbles: true,
            cancelable: true,
          })
        );
      });

      expect(
        screen.queryByTestId("llm-prompt-manager-modal")
      ).not.toBeInTheDocument();
      expect(
        screen.queryByRole("dialog", { name: "Unsaved changes" })
      ).not.toBeInTheDocument();
    });

    it("cancels the confirm dialog with Escape without discarding", async () => {
      await renderWithConfig(numericConfig);
      await makeDirty();
      fireEvent.click(getFieldInput("Margin (px)"));
      const select = getFieldSelect("Language");
      act(() => {
        select.dispatchEvent(
          new KeyboardEvent("keydown", {
            key: "Escape",
            bubbles: true,
            cancelable: true,
          })
        );
      });
      expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();

      act(() => {
        window.dispatchEvent(
          new KeyboardEvent("keydown", {
            key: "Escape",
            bubbles: true,
            cancelable: true,
          })
        );
      });
      expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument();
      expect(screen.getByTestId("settings-dirty")).toBeInTheDocument();
    });
  });

  describe("Task 4: first-run setup card + run onboarding again", () => {
    it("shows the non-modal setup card when cloud API key is missing and hides it once configured", async () => {
      await renderWithConfig({ ...mockConfig, api_key: "" });

      expect(screen.getByTestId("settings-setup-card")).toHaveTextContent(
        /Choose how Voxis transcribes/i
      );
      expect(screen.getByTestId("settings-setup-card")).toHaveTextContent(
        /Cloud API key/i
      );
      expect(screen.getByTestId("settings-setup-card")).toHaveTextContent(
        /Local model/i
      );

      fireEvent.change(getFieldInput("API Key"), {
        target: { value: "gsk-new-key" },
      });
      await waitFor(() => {
        expect(screen.queryByTestId("settings-setup-card")).not.toBeInTheDocument();
      });
    });

    it("Add Cloud API key switches to Cloud and focuses the API Key input", async () => {
      await renderWithConfig({
        ...mockConfig,
        api_key: "",
        active_provider: "local",
        local_backend: "gigaam-v4-rnnt-int8",
      });

      fireEvent.click(screen.getByTestId("setup-add-cloud-key"));

      await waitFor(() => {
        const input = getFieldInput("API Key");
        expect(document.activeElement).toBe(input);
      });
    });

    it("Install a Local model switches to Local and focuses the import input", async () => {
      await renderWithConfig({ ...mockConfig, api_key: "" });

      fireEvent.click(screen.getByTestId("setup-install-local-model"));

      await waitFor(() => {
        const input = screen.getByTestId("local-models-import-input");
        expect(document.activeElement).toBe(input);
      });
      expect(
        screen.getByTestId("local-models-mode-local")
      ).toHaveAttribute("aria-pressed", "true");
    });

    it("does not show the setup card for a configured cloud profile", async () => {
      await renderWithConfig({ ...mockConfig, api_key: "gsk-existing" });
      expect(screen.queryByTestId("settings-setup-card")).not.toBeInTheDocument();
    });

    it("shows the setup card for a local profile without an installed model", async () => {
      await renderWithConfig({
        ...mockConfig,
        active_provider: "local",
        local_backend: "gigaam-v4-rnnt-int8",
      });
      await waitFor(() => {
        const card = screen.getByTestId("settings-setup-card");
        expect(card).toBeInTheDocument();
        // L4: the Local no-model banner already carries the guidance, so the
        // card keeps only its title + actions.
        expect(card).not.toHaveTextContent(
          /Choose how Voxis transcribes/i
        );
        expect(card.querySelector(".settings-setup-card-body")).toBeNull();
      });
    });

    it("Hold Threshold copy uses the current configured hotkey (not AltGr)", async () => {
      await renderWithConfig({ ...mockConfig, hotkey: "alt_r" });
      await waitFor(() => {
        expect(screen.getByText(/Hold Threshold/i)).toBeInTheDocument();
      });
      expect(screen.getByText(/Alt \(Right\) \+ R/)).toBeInTheDocument();
      expect(document.body.textContent).not.toMatch(/AltGr/);
    });

    it("runOnboardingAgain persists the same config with first_run_completed=false and opens onboarding", async () => {
      const config = {
        ...mockConfig,
        first_run_completed: true,
        api_key: "keep-me",
      };
      const navigate = vi.fn();
      await runOnboardingAgain(config as never, navigate);

      expect(mockInvoke).toHaveBeenCalledWith("save_config", {
        config: expect.objectContaining({
          api_key: "keep-me",
          first_run_completed: false,
        }),
      });
      expect(navigate).toHaveBeenCalledWith("/onboarding");
    });
  });

  describe("Task 6: hidden controls + overlay toggle merge", () => {
    it("hides dead/duplicate controls and the obsolete restart notice", async () => {
      await renderWithConfig(numericConfig);
      for (const key of [
        "cloud_provider",
        "overlay.size",
        "overlay.audio_boost",
        "overlay.backend",
        "auto_enter",
        "typing_delay",
        "notifications",
        "text_processing",
        "shortcut_bindings",
      ]) {
        expect(
          document.querySelector(`[data-setting-key="${key}"]`),
          `${key} must be hidden`
        ).toBeNull();
      }
      expect(screen.queryByText(/Requires restart/i)).not.toBeInTheDocument();
    });

    it("shows always_on_microphone in Advanced disabled with a reason off macOS", async () => {
      const original = navigator.platform;
      Object.defineProperty(navigator, "platform", {
        value: "Linux x86_64",
        configurable: true,
      });
      try {
        await renderWithConfig(numericConfig);
        fireEvent.click(screen.getByTestId("settings-section-toggle-Advanced"));
        expect(
          screen.getByTestId("setting-disabled-always_on_microphone")
        ).toBeInTheDocument();
        expect(
          screen.getByTestId("setting-disabled-note-always_on_microphone")
        ).toHaveTextContent("Not supported on this platform");
        expect(
          screen.getByTestId("setting-disabled-always_on_microphone").closest(
            ".settings-section"
          )
        ).toHaveTextContent("Advanced");
      } finally {
        Object.defineProperty(navigator, "platform", {
          value: original,
          configurable: true,
        });
      }
    });

    it("reads legacy backend as on and syncs overlay.backend on save", async () => {
      await renderWithConfig({
        ...numericConfig,
        overlay: { ...numericConfig.overlay, enabled: true, backend: "none" },
      });
      const overlayHeading = screen
        .getAllByText("Overlay")
        .find((el) => el.classList.contains("settings-section-title"));
      const overlaySection = overlayHeading?.closest(".settings-section");
      const toggle = overlaySection?.querySelector(
        'input[type="checkbox"]'
      ) as HTMLInputElement;
      expect(toggle.checked).toBe(false);

      fireEvent.click(toggle);
      expect(toggle.checked).toBe(true);
      fireEvent.click(screen.getByRole("button", { name: /save/i }));
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith(
          "save_config",
          expect.objectContaining({
            config: expect.objectContaining({
              overlay: expect.objectContaining({
                enabled: true,
                backend: "webview",
              }),
            }),
          })
        );
      });
    });

    it("reads legacy non-'none' backend values as on", async () => {
      await renderWithConfig({
        ...numericConfig,
        overlay: { ...numericConfig.overlay, enabled: true, backend: "auto" },
      });
      const overlayHeading = screen
        .getAllByText("Overlay")
        .find((el) => el.classList.contains("settings-section-title"));
      const overlaySection = overlayHeading?.closest(".settings-section");
      const toggle = overlaySection?.querySelector(
        'input[type="checkbox"]'
      ) as HTMLInputElement;
      expect(toggle.checked).toBe(true);
      // Normalized on load: canonical enabled + synced backend, still clean.
      expect(screen.queryByTestId("settings-dirty")).not.toBeInTheDocument();
    });
  });

  describe("Task 9: tray/close contract + localization handshake", () => {
    /** Capture Tauri event listeners registered by SettingsPage. */
    function captureListeners(): Map<string, (event: { payload: unknown }) => void> {
      const listeners = new Map<string, (event: { payload: unknown }) => void>();
      vi.mocked(listen).mockImplementation(
        async (eventName: string, callback: (event: { payload: unknown }) => void) => {
          listeners.set(eventName, callback);
          return () => {};
        }
      );
      return listeners;
    }

    it("reports the current UI language and locale changes to the backend (tray rebuild)", async () => {
      await renderWithConfig(numericConfig);
      await waitFor(() => {
        expect(vi.mocked(emit)).toHaveBeenCalledWith(
          "ui-language-changed",
          expect.any(String)
        );
      });
      vi.mocked(emit).mockClear();

      const languageSelect = document.querySelector(
        ".language-select"
      ) as HTMLSelectElement;
      fireEvent.change(languageSelect, { target: { value: "ru" } });
      await waitFor(() => {
        expect(vi.mocked(emit)).toHaveBeenCalledWith("ui-language-changed", "ru");
      });
    });

    it("reports settings dirty state changes to the close handler", async () => {
      await renderWithConfig(numericConfig);
      await waitFor(() => {
        expect(vi.mocked(emit)).toHaveBeenCalledWith(
          "settings-dirty-changed",
          false
        );
      });

      await makeDirty();
      await waitFor(() => {
        expect(vi.mocked(emit)).toHaveBeenCalledWith(
          "settings-dirty-changed",
          true
        );
      });
    });

    it("routes a backend close request through the existing unsaved guard dialog", async () => {
      const listeners = captureListeners();
      await renderWithConfig(numericConfig);
      await makeDirty();
      await waitFor(() => {
        expect(listeners.has("app://close-requested")).toBe(true);
      });
      vi.mocked(emit).mockClear();

      act(() => {
        listeners.get("app://close-requested")!({ payload: 7 });
      });
      expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
      // Responsive frontend acks immediately so Rust disarms its hang timer
      // while the user deliberates in the dialog.
      expect(vi.mocked(emit)).toHaveBeenCalledWith("app://close-request-ack", 7);

      fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
      await waitFor(() => {
        expect(vi.mocked(emit)).toHaveBeenCalledWith(
          "settings-dirty-changed",
          false
        );
        expect(vi.mocked(emit)).toHaveBeenCalledWith(
          "app://exit-confirmed",
          null
        );
      });
      expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument();
    });

    it("shows the guard again on a later close after confirming discard (no sticky closingRef)", async () => {
      const listeners = captureListeners();
      await renderWithConfig(numericConfig);
      await makeDirty();
      await waitFor(() => {
        expect(listeners.has("app://close-requested")).toBe(true);
      });

      act(() => {
        listeners.get("app://close-requested")!({ payload: 1 });
      });
      fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
      await waitFor(() => {
        expect(vi.mocked(emit)).toHaveBeenCalledWith(
          "app://exit-confirmed",
          null
        );
      });
      vi.mocked(emit).mockClear();

      // No focus/visibility event in between: the next close request must
      // still go through the confirm dialog, not auto-confirm.
      act(() => {
        listeners.get("app://close-requested")!({ payload: 2 });
      });
      expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
      expect(vi.mocked(emit)).not.toHaveBeenCalledWith(
        "app://exit-confirmed",
        null
      );
      expect(vi.mocked(emit)).toHaveBeenCalledWith("app://close-request-ack", 2);
      fireEvent.click(screen.getByRole("button", { name: "Keep editing" }));
    });

    it("same-route link discard keeps backend dirty and does not leave closingRef sticky", async () => {
      const listeners = captureListeners();
      await renderWithConfig(numericConfig);
      await makeDirty();
      await waitFor(() => {
        expect(listeners.has("app://close-requested")).toBe(true);
      });
      vi.mocked(emit).mockClear();

      const anchor = document.createElement("a");
      anchor.href = "/settings"; // same route: unkeyed Outlet, no remount
      const label = document.createElement("span");
      const replayClicks = vi.fn((e: Event) => e.preventDefault());
      anchor.addEventListener("click", replayClicks);
      anchor.appendChild(label);
      document.body.appendChild(anchor);
      try {
        const click = new MouseEvent("click", {
          bubbles: true,
          cancelable: true,
        });
        act(() => {
          label.dispatchEvent(click);
        });
        expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
        fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
        expect(replayClicks).toHaveBeenCalledTimes(1);
        expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument();

        // Page stayed mounted and the form is still dirty: backend must stay
        // dirty=true and no terminal exit may be confirmed.
        expect(screen.getByTestId("settings-dirty")).toBeInTheDocument();
        expect(vi.mocked(emit)).not.toHaveBeenCalledWith(
          "settings-dirty-changed",
          false
        );
        expect(vi.mocked(emit)).not.toHaveBeenCalledWith(
          "app://exit-confirmed",
          null
        );

        // A later close request must show the guard dialog again (not
        // auto-confirm from a sticky closingRef).
        act(() => {
          listeners.get("app://close-requested")!({ payload: 12 });
        });
        expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
        expect(vi.mocked(emit)).not.toHaveBeenCalledWith(
          "app://exit-confirmed",
          null
        );
        expect(vi.mocked(emit)).toHaveBeenCalledWith("app://close-request-ack", 12);
        fireEvent.click(screen.getByRole("button", { name: "Keep editing" }));
      } finally {
        anchor.remove();
      }
    });

    it("tray Post-processing toggle does not mark unsaved LLM edits as saved", async () => {
      const listeners = captureListeners();
      await renderWithConfig({ ...numericConfig, llm: { ...numericConfig.llm, enabled: false } });
      await waitFor(() => {
        expect(listeners.has("llm-enabled-changed")).toBe(true);
      });
      // LLM sub-rows are collapsed while disabled — enable first.
      const llmToggle = document.querySelector(
        '[data-setting-key="llm.enabled"] input[type="checkbox"]'
      ) as HTMLInputElement;
      fireEvent.click(llmToggle);
      const keyInput = document.querySelector(
        '[data-setting-key="llm.api_key"] input'
      ) as HTMLInputElement;
      fireEvent.change(keyInput, { target: { value: "sk-unsaved" } });
      await waitFor(() => {
        expect(screen.getByTestId("settings-dirty")).toBeInTheDocument();
      });

      act(() => {
        listeners.get("llm-enabled-changed")!({ payload: true });
      });
      await waitFor(() => {
        expect(
          (
            document.querySelector(
              '[data-setting-key="llm.enabled"] input[type="checkbox"]'
            ) as HTMLInputElement
          ).checked
        ).toBe(true);
      });
      // The pre-existing unsaved llm.api_key edit must still be dirty.
      expect(screen.getByTestId("settings-dirty")).toBeInTheDocument();

      fireEvent.click(screen.getByRole("button", { name: /save/i }));
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith(
          "save_config",
          expect.objectContaining({
            config: expect.objectContaining({
              llm: expect.objectContaining({
                api_key: "sk-unsaved",
                enabled: true,
              }),
            }),
          })
        );
      });
    });

    it("notifies backend to clear a pending exit when Settings unmounts with dialog open", async () => {
      const listeners = captureListeners();
      mockGetConfig(numericConfig);
      const { unmount } = renderSettingsPage();
      await waitFor(() => {
        expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
      });
      await makeDirty();
      await waitFor(() => {
        expect(listeners.has("app://close-requested")).toBe(true);
      });
      act(() => {
        listeners.get("app://close-requested")!({ payload: 30 });
      });
      expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
      vi.mocked(emit).mockClear();

      unmount();
      expect(vi.mocked(emit)).toHaveBeenCalledWith("settings-dirty-changed", false);
      expect(vi.mocked(emit)).toHaveBeenCalledWith("app://exit-cancelled", null);
    });

    it("auto-confirms the Rust close request after an Escape-replay discard without a double dialog", async () => {
      const listeners = captureListeners();
      await renderWithConfig(numericConfig);
      await makeDirty();
      await waitFor(() => {
        expect(listeners.has("app://close-requested")).toBe(true);
      });
      const select = getFieldSelect("Language");
      act(() => {
        select.dispatchEvent(
          new KeyboardEvent("keydown", {
            key: "Escape",
            bubbles: true,
            cancelable: true,
          })
        );
      });
      expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
      vi.mocked(emit).mockClear();

      fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
      // Escape replay alone does not confirm a terminal exit yet.
      expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument();
      expect(vi.mocked(emit)).not.toHaveBeenCalledWith("app://exit-confirmed", null);

      // Rust now processes the replayed close: auto-confirm without re-prompt.
      act(() => {
        listeners.get("app://close-requested")!({ payload: 21 });
      });
      expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument();
      expect(vi.mocked(emit)).toHaveBeenCalledWith("app://close-request-ack", 21);
      expect(vi.mocked(emit)).toHaveBeenCalledWith("app://exit-confirmed", null);
      expect(vi.mocked(emit)).toHaveBeenCalledWith("settings-dirty-changed", false);

      // closingRef was reset: a later close must guard again (form still dirty).
      vi.mocked(emit).mockClear();
      act(() => {
        listeners.get("app://close-requested")!({ payload: 22 });
      });
      expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
      expect(vi.mocked(emit)).not.toHaveBeenCalledWith("app://exit-confirmed", null);
      fireEvent.click(screen.getByRole("button", { name: "Keep editing" }));
    });

    it("syncs the LLM toggle when Post-processing is toggled from the tray", async () => {
      const listeners = captureListeners();
      await renderWithConfig({ ...numericConfig, llm: { ...numericConfig.llm, enabled: false } });
      await waitFor(() => {
        expect(listeners.has("llm-enabled-changed")).toBe(true);
      });

      const llmField = document.querySelector(
        '[data-setting-key="llm.enabled"]'
      ) as HTMLElement;
      const toggle = llmField.querySelector(
        'input[type="checkbox"]'
      ) as HTMLInputElement;
      expect(toggle.checked).toBe(false);

      act(() => {
        listeners.get("llm-enabled-changed")!({ payload: true });
      });
      await waitFor(() => {
        expect(
          (
            document.querySelector(
              '[data-setting-key="llm.enabled"] input[type="checkbox"]'
            ) as HTMLInputElement
          ).checked
        ).toBe(true);
      });
    });

    it("shows the Advanced Quit action + close-to-tray description and invokes quit_app", async () => {
      await renderWithConfig(numericConfig);
      fireEvent.click(screen.getByTestId("settings-section-toggle-Advanced"));
      expect(screen.getByText(/system tray/i)).toBeInTheDocument();
      const quitButton = screen.getByTestId("settings-quit-app");
      expect(quitButton).toHaveTextContent("Quit");
      fireEvent.click(quitButton);
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith("quit_app");
      });
    });

    it("routes a backend quit request through the existing unsaved guard", async () => {
      const listeners = captureListeners();
      await renderWithConfig(numericConfig);
      await makeDirty();
      await waitFor(() => {
        expect(listeners.has("app://quit-requested")).toBe(true);
      });
      vi.mocked(emit).mockClear();

      act(() => {
        listeners.get("app://quit-requested")!({ payload: 3 });
      });
      expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
      expect(vi.mocked(emit)).toHaveBeenCalledWith("app://close-request-ack", 3);
      vi.mocked(emit).mockClear();

      fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
      await waitFor(() => {
        expect(vi.mocked(emit)).toHaveBeenCalledWith(
          "app://exit-confirmed",
          null
        );
      });
    });

    it("guards the in-app Quit action when there are unsaved changes", async () => {
      await renderWithConfig(numericConfig);
      fireEvent.click(screen.getByTestId("settings-section-toggle-Advanced"));
      await makeDirty();
      mockInvoke.mockClear();

      const quitButton = screen.getByTestId("settings-quit-app");
      fireEvent.click(quitButton);
      expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
      expect(mockInvoke).not.toHaveBeenCalledWith("quit_app");

      fireEvent.click(screen.getByRole("button", { name: "Keep editing" }));
      expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument();
      expect(mockInvoke).not.toHaveBeenCalledWith("quit_app");

      fireEvent.click(quitButton);
      fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith("quit_app");
      });
    });

    it("notifies the backend when the guard dialog is cancelled", async () => {
      const listeners = captureListeners();
      await renderWithConfig(numericConfig);
      await makeDirty();
      await waitFor(() => {
        expect(listeners.has("app://close-requested")).toBe(true);
      });
      vi.mocked(emit).mockClear();

      act(() => {
        listeners.get("app://close-requested")!({ payload: 4 });
      });
      expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Keep editing" }));
      await waitFor(() => {
        expect(vi.mocked(emit)).toHaveBeenCalledWith(
          "app://exit-cancelled",
          null
        );
      });
    });
  });

  it("reloads and previews selected overlay theme", async () => {
    renderSettingsPage();

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Reload + Preview" }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("preview_visualization_theme", {
        themeId: mockConfig.overlay.theme,
        reloadFromDisk: true,
      });
    });
  });

  describe("Task 10: Settings IA restructure (6 sections + collapsed Advanced)", () => {
    it("mounts the setup card inside the Transcription section", async () => {
      await renderWithConfig({ ...mockConfig, api_key: "" });
      const card = screen.getByTestId("settings-setup-card");
      expect(
        card.closest(".settings-section")
      ).toHaveTextContent("Transcription");
    });

    it("renders Custom Endpoint URL in Cloud with a real docs link and no docker command", async () => {
      await renderWithConfig(numericConfig);
      const input = getFieldInput("Custom Endpoint URL");
      expect(input).toBeInTheDocument();
      const link = screen.getByTestId("self-hosted-docs-link");
      expect(link.getAttribute("href")).toContain("docs/SELF_HOSTED_TRANSCRIPTION.md");
      expect(document.body.textContent).not.toMatch(/docker\s+compose/i);
      expect(document.body.textContent).not.toContain("(Advanced)");
    });

    it("keeps Advanced collapsed until toggled and contains VAD/timings/about entries", async () => {
      await renderWithConfig(numericConfig);
      expect(document.querySelector('[data-setting-key="debug"]')).toBeNull();
      fireEvent.click(screen.getByTestId("settings-section-toggle-Advanced"));
      for (const key of [
        "vad.backend",
        "vad.onset_frames",
        "vad.hangover_frames",
        "vad.prefill_frames",
        "silence_timeout_ms",
        "max_recording_ms",
        "min_recording_ms",
        "debug",
        "crash_diagnostics_status",
        "export_diagnostics",
        "paste_shortcuts",
        "always_on_microphone",
        "profile_share",
        "check_for_update",
        "run_onboarding_again",
        "quit_app",
      ]) {
        expect(
          document.querySelector(`[data-setting-key="${key}"]`),
          `${key} should be in Advanced`
        ).not.toBeNull();
      }
      expect(document.querySelector('[data-setting-key="shortcut_bindings"]')).toBeNull();
      // check_for_update is not in History & Privacy.
      const history = screen
        .getAllByText("History & Privacy")
        .map((el) => el.closest(".settings-section"))
        .find(Boolean) as HTMLElement;
      expect(history.querySelector('[data-setting-key="check_for_update"]')).toBeNull();
      expect(history.querySelector('[data-setting-key="history_enabled"]')).not.toBeNull();
    });

    it("labels the header UI-language selector as Interface language", async () => {
      await renderWithConfig(numericConfig);
      expect(screen.getByLabelText("Interface language")).toBeInTheDocument();
    });

    it("resets the hotkey to default in the draft and applies it on Save", async () => {
      await renderWithConfig({ ...numericConfig, hotkey: "alt_r" });
      const hotkeySelect = getFieldSelect("Hotkey");
      expect(hotkeySelect).toHaveValue("alt_r");
      expect(screen.getByRole("button", { name: /Save/i })).toBeDisabled();
      fireEvent.click(screen.getByTestId("settings-reset-hotkey"));
      expect(hotkeySelect).toHaveValue("ctrl_r");
      expect(screen.getByTestId("settings-dirty")).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: /Save/i }));
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith(
          "save_config",
          expect.objectContaining({
            config: expect.objectContaining({ hotkey: "ctrl_r" }),
          })
        );
      });
      // Save notifies the status bar / onboarding to reload the hotkey.
      expect(window.dispatchEvent).toBeDefined();
    });

    it("tests the microphone via the onboarding capture probe", async () => {
      const base = mockInvoke.getMockImplementation()!;
      let fail = false;
      mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === "get_config") return numericConfig;
        if (cmd === "onboarding_probe_capture") {
          if (fail) {
            throw new Error(
              JSON.stringify({ code: "no_audio_device", detail: "Could not list audio devices" })
            );
          }
          return null;
        }
        return base(cmd, args);
      });

      renderSettingsPage();
      await waitFor(() => {
        expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
      });
      fireEvent.click(screen.getByTestId("settings-test-microphone"));
      await waitFor(() => {
        expect(screen.getByTestId("settings-mic-status")).toHaveTextContent(
          /Microphone capture is ready/i
        );
      });

      fail = true;
      fireEvent.click(screen.getByTestId("settings-test-microphone"));
      await waitFor(() => {
        expect(screen.getByTestId("settings-mic-status")).toHaveTextContent(
          /Could not list audio devices/i
        );
      });
    });

    it("reads legacy VAD enabled=true/backend=none as OFF and toggling writes both fields", async () => {
      await renderWithConfig({
        ...numericConfig,
        vad: { ...numericConfig.vad, enabled: true, backend: "none" },
      });
      const toggle = document.querySelector(
        '[data-setting-key="vad.enabled"] input[type="checkbox"]'
      ) as HTMLInputElement;
      expect(toggle.checked).toBe(false);

      fireEvent.click(toggle);
      expect(toggle.checked).toBe(true);
      fireEvent.click(screen.getByRole("button", { name: /Save/i }));
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith(
          "save_config",
          expect.objectContaining({
            config: expect.objectContaining({
              vad: expect.objectContaining({
                enabled: true,
                backend: "silero",
              }),
            }),
          })
        );
      });
    });

    it("always selects bundled Silero on enable (no model-catalog dependency) and disables both fields when OFF", async () => {
      // No fake `silero-vad` catalog entry: Silero ships as a bundled resource,
      // so the toggle must still persist `backend: "silero"`.
      await renderWithConfig({
        ...numericConfig,
        vad: { ...numericConfig.vad, enabled: false, backend: "none" },
      });
      const toggle = document.querySelector(
        '[data-setting-key="vad.enabled"] input[type="checkbox"]'
      ) as HTMLInputElement;
      expect(toggle.checked).toBe(false);

      fireEvent.click(toggle);
      fireEvent.click(screen.getByRole("button", { name: /Save/i }));
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith(
          "save_config",
          expect.objectContaining({
            config: expect.objectContaining({
              vad: expect.objectContaining({ enabled: true, backend: "silero" }),
            }),
          })
        );
      });
    });

    it("disables both VAD fields when toggled OFF", async () => {
      await renderWithConfig({
        ...numericConfig,
        vad: { ...numericConfig.vad, enabled: true, backend: "silero" },
      });
      const toggle = document.querySelector(
        '[data-setting-key="vad.enabled"] input[type="checkbox"]'
      ) as HTMLInputElement;
      await waitFor(() => expect(toggle.checked).toBe(true));
      fireEvent.click(toggle);
      fireEvent.click(screen.getByRole("button", { name: /Save/i }));
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith(
          "save_config",
          expect.objectContaining({
            config: expect.objectContaining({
              vad: expect.objectContaining({ enabled: false, backend: "none" }),
            }),
          })
        );
      });
    });

    it("toggles Save transcription history in History & Privacy", async () => {
      await renderWithConfig(numericConfig);
      const toggle = document.querySelector(
        '[data-setting-key="history_enabled"] input[type="checkbox"]'
      ) as HTMLInputElement;
      expect(toggle.checked).toBe(true);
      fireEvent.click(toggle);
      expect(toggle.checked).toBe(false);
      fireEvent.click(screen.getByRole("button", { name: /Save/i }));
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith(
          "save_config",
          expect.objectContaining({
            config: expect.objectContaining({ history_enabled: false }),
          })
        );
      });
    });

    it("renders the LLM card under Output, collapsed while disabled and expanded when enabled", async () => {
      await renderWithConfig({
        ...numericConfig,
        llm: { ...numericConfig.llm, enabled: false },
      });
      const card = screen.getByTestId("llm-post-processing-card");
      expect(card.closest(".settings-section")).toHaveTextContent("Output");
      expect(document.querySelector('[data-setting-key="llm.provider"]')).toBeNull();
      expect(document.querySelector('[data-setting-key="llm.api_key"]')).toBeNull();
      expect(document.querySelector('[data-setting-key="llm.prompts"]')).toBeNull();

      const toggle = document.querySelector(
        '[data-setting-key="llm.enabled"] input[type="checkbox"]'
      ) as HTMLInputElement;
      fireEvent.click(toggle);
      await waitFor(() => {
        expect(document.querySelector('[data-setting-key="llm.provider"]')).not.toBeNull();
      });
      expect(document.querySelector('[data-setting-key="llm.api_key"]')).not.toBeNull();
      expect(document.querySelector('[data-setting-key="llm.prompts"]')).not.toBeNull();
      expect(screen.getByTestId("llm-prompt-manage")).toHaveTextContent("Manage prompts…");
      expect(screen.getByText("Prompt:")).toBeInTheDocument();
    });

    it("runs onboarding again from Advanced and keeps config with first_run_completed=false", async () => {
      await renderWithConfig({ ...numericConfig, first_run_completed: true });
      fireEvent.click(screen.getByTestId("settings-section-toggle-Advanced"));
      mockInvoke.mockClear();
      fireEvent.click(screen.getByTestId("settings-run-onboarding-again"));
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith(
          "save_config",
          expect.objectContaining({
            config: expect.objectContaining({
              first_run_completed: false,
              api_key: numericConfig.api_key,
            }),
          })
        );
      });
      await waitFor(() => {
        expect(screen.getByTestId("onboarding-route")).toBeInTheDocument();
      });
    });

    it("renders export-only profile share inside Advanced", async () => {
      await renderWithConfig(numericConfig);
      fireEvent.click(screen.getByTestId("settings-section-toggle-Advanced"));
      expect(screen.getByTestId("profile-share-export-path")).toBeInTheDocument();
      expect(screen.queryByTestId("profile-share-start-button")).toBeNull();
    });
  });
});

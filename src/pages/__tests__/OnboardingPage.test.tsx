import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { mockInvoke, mockConfig } from "../../test/mocks/tauri";
import { formatHotkey } from "../../lib/status";
import en from "../../i18n/locales/en.json";
import ru from "../../i18n/locales/ru.json";

const probeMock = vi.fn();
const markCompleteMock = vi.fn();
const navigateMock = vi.fn();

vi.mock("../../bindings", () => ({
  commands: {
    onboardingProbeCapture: (...a: unknown[]) => probeMock(...a),
    markFirstRunComplete: (...a: unknown[]) => markCompleteMock(...a),
  },
}));

vi.mock("react-router-dom", async () => {
  const actual = await vi.importActual("react-router-dom");
  return {
    ...(actual as object),
    useNavigate: () => navigateMock,
  };
});

import OnboardingPage from "../OnboardingPage";

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });

beforeEach(() => {
  probeMock.mockReset();
  markCompleteMock.mockReset();
  navigateMock.mockReset();
  probeMock.mockReturnValue(ok(undefined));
  markCompleteMock.mockReturnValue(ok(undefined));
});

const renderPage = () =>
  render(
    <MemoryRouter>
      <OnboardingPage />
    </MemoryRouter>,
  );

describe("OnboardingPage", () => {
  it("renders 3 real step buttons with aria-current and keyboard focusability", () => {
    renderPage();
    const step0 = screen.getByTestId("onboarding-step-indicator-0");
    const step1 = screen.getByTestId("onboarding-step-indicator-1");
    const step2 = screen.getByTestId("onboarding-step-indicator-2");
    for (const el of [step0, step1, step2]) {
      expect(el.tagName).toBe("BUTTON");
      expect(el).not.toBeDisabled();
      expect(el.tabIndex).toBe(0);
    }
    expect(step0).toHaveAttribute("aria-current", "step");
    expect(step1).not.toHaveAttribute("aria-current");
    expect(screen.getByRole("navigation", { name: /onboarding steps/i })).toBeTruthy();
  });

  it("step buttons jump between steps (real controls, not decorative labels)", () => {
    renderPage();
    fireEvent.click(screen.getByTestId("onboarding-step-indicator-2"));
    expect(screen.getByTestId("onboarding-step-try")).toBeTruthy();
    expect(
      screen.getByTestId("onboarding-step-indicator-2")
    ).toHaveAttribute("aria-current", "step");
    fireEvent.click(screen.getByTestId("onboarding-step-indicator-0"));
    expect(screen.getByTestId("onboarding-step-mic")).toBeTruthy();
  });

  it("starts on step 1 (microphone)", () => {
    renderPage();
    expect(screen.getByTestId("onboarding-step-mic")).toBeTruthy();
  });

  it("'Test microphone' calls real capture probe and shows success", async () => {
    renderPage();
    fireEvent.click(screen.getByTestId("onboarding-test-mic"));
    await waitFor(() =>
      expect(screen.getByTestId("onboarding-mic-status").textContent).toMatch(
        /microphone capture is ready/i,
      ),
    );
    expect(probeMock).toHaveBeenCalled();
  });

  it("shows an explicit error when the probe fails and offers Continue anyway", async () => {
    probeMock.mockReturnValue(
      Promise.resolve({
        status: "error",
        error: JSON.stringify({
          code: "no_audio_device",
          detail: "Could not list audio devices",
        }),
      }),
    );
    renderPage();
    fireEvent.click(screen.getByTestId("onboarding-test-mic"));

    await waitFor(() =>
      expect(screen.getByTestId("onboarding-mic-status").textContent).toMatch(
        /Could not list audio devices/i,
      ),
    );
    const status = screen.getByTestId("onboarding-mic-status");
    expect(status).toHaveAttribute("role", "alert");
    // Linux-aware: no macOS-only System Settings instruction.
    expect(status.textContent).not.toMatch(/System Settings/i);

    fireEvent.click(screen.getByTestId("onboarding-continue-anyway"));
    expect(screen.getByTestId("onboarding-step-hotkey")).toBeTruthy();
  });

  it("can navigate forward through all 3 steps to the Done button", () => {
    renderPage();
    const next0 = screen.getByTestId("onboarding-next-0");
    expect(next0.className).toContain("primary");
    fireEvent.click(next0);
    expect(screen.getByTestId("onboarding-step-hotkey")).toBeTruthy();
    fireEvent.click(screen.getByTestId("onboarding-next-1"));
    expect(screen.getByTestId("onboarding-step-try")).toBeTruthy();
    const done = screen.getByTestId("onboarding-done");
    expect(done).toBeTruthy();
    expect(done).toHaveClass("primary");
  });

  it("clicking Done calls markFirstRunComplete and navigates to /", async () => {
    renderPage();
    fireEvent.click(screen.getByTestId("onboarding-next-0"));
    fireEvent.click(screen.getByTestId("onboarding-next-1"));
    fireEvent.click(screen.getByTestId("onboarding-done"));
    await waitFor(() => expect(markCompleteMock).toHaveBeenCalled());
    expect(navigateMock).toHaveBeenCalledWith("/");
  });

  it("Skip finishes onboarding (Skip = Done, checklist stays in Settings)", async () => {
    renderPage();
    fireEvent.click(screen.getByTestId("onboarding-skip"));
    await waitFor(() => expect(markCompleteMock).toHaveBeenCalled());
    expect(navigateMock).toHaveBeenCalledWith("/");
  });

  it("Escape closes onboarding like Skip", async () => {
    renderPage();
    fireEvent.keyDown(document, { key: "Escape" });
    await waitFor(() => expect(markCompleteMock).toHaveBeenCalled());
    expect(navigateMock).toHaveBeenCalledWith("/");
  });

  it("Back button on step 2 returns to step 1", () => {
    renderPage();
    fireEvent.click(screen.getByTestId("onboarding-next-0"));
    fireEvent.click(screen.getByTestId("onboarding-back-1"));
    expect(screen.getByTestId("onboarding-step-mic")).toBeTruthy();
  });

  it("uses the configured hotkey (not hardcoded AltGr) in steps 2-3 and updates on config change", async () => {
    renderPage();
    fireEvent.click(screen.getByTestId("onboarding-next-0"));
    await waitFor(() =>
      expect(screen.getByTestId("onboarding-step-hotkey").textContent).toContain(
        "Ctrl (Right)",
      ),
    );
    expect(screen.getByTestId("onboarding-step-hotkey").textContent).not.toMatch(
      /AltGr/,
    );

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_config") return { ...mockConfig, hotkey: "alt_r" };
      if (cmd === "get_failed_transcriptions") return [];
      return undefined;
    });
    window.dispatchEvent(new Event("config-saved"));

    await waitFor(() =>
      expect(screen.getByTestId("onboarding-step-hotkey").textContent).toContain(
        "Alt (Right)",
      ),
    );
    fireEvent.click(screen.getByTestId("onboarding-next-1"));
    expect(screen.getByTestId("onboarding-step-try").textContent).toContain(
      "Alt (Right)",
    );
    // Honest Step 3 copy: setup guidance instead of an impossible try-it promise.
    expect(screen.getByTestId("onboarding-step-try").textContent).toMatch(
      /Cloud API key/i,
    );
    expect(screen.getByTestId("onboarding-step-try").textContent).toMatch(
      /Local model/i,
    );
  });

  it("EN/RU hotkey copy templates interpolate the active hotkey and have no AltGr", () => {
    const formatted = formatHotkey("alt_r");
    for (const locale of [en, ru]) {
      for (const key of ["hotkeyBody", "tryBody"] as const) {
        const template = locale.onboarding[key];
        expect(template).toContain("{{hotkey}}");
        expect(template).not.toContain("AltGr");
        expect(template.replace("{{hotkey}}", formatted)).toContain(formatted);
      }
      expect(locale.settings.hotkeyHoldMsDesc).toContain("{{hotkey}}");
      expect(locale.settings.hotkeyHoldMsDesc).not.toContain("AltGr");
    }
    // RU hotkey names are localized (no English "Right/Left" leaks).
    expect(ru.hotkeys.ctrl_r).toBe("Правый Ctrl");
    expect(ru.hotkeys.alt_l).toBe("Левый Alt");
    expect(en.hotkeys.ctrl_r).toBe("Ctrl (Right)");
  });
});

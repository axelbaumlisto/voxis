import { describe, it, expect, vi, beforeEach } from "vitest";
import { createElement } from "react";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { MemoryRouter, Routes, Route } from "react-router-dom";
import Layout from "../../components/Layout";
import { resetMocks, mockInvoke, mockConfig } from "../../test/mocks/tauri";

vi.mock("../../components/SpectrumVisualizer", () => ({
  default: ({ mode }: { mode: string }) =>
    createElement("div", { className: "spectrum" }, `mock-spectrum-${mode}`),
}));

const mockContext = {
  state: "idle" as "idle" | "recording" | "transcribing" | "error",
  audioLevel: 0,
  error: null as unknown,
  lastTranscription: null as string | null,
  start: vi.fn(),
  stop: vi.fn(),
  toggle: vi.fn(),
  clearError: vi.fn(),
};

vi.mock("../../contexts/RecordingContext", () => ({
  useRecordingContext: () => mockContext,
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ close: vi.fn(), hide: vi.fn() }),
}));

function renderLayout(initialPath = "/history") {
  return render(
    createElement(
      MemoryRouter,
      { initialEntries: [initialPath] },
      createElement(
        Routes,
        null,
        createElement(
          Route,
          { path: "/", element: createElement(Layout) },
          createElement(Route, { index: true, element: createElement("div", null, "Home") }),
          createElement(Route, { path: "history", element: createElement("div", null, "History Content") }),
          createElement(Route, { path: "settings", element: createElement("div", null, "Settings Content") })
        )
      )
    )
  );
}

describe("Layout single error surface", () => {
  beforeEach(() => {
    resetMocks();
    mockContext.state = "idle";
    mockContext.error = null;
    mockContext.lastTranscription = null;
    mockContext.clearError.mockClear();
    vi.clearAllMocks();
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_config") return { ...mockConfig };
      if (cmd === "check_permissions") return [];
      return undefined;
    });
  });

  it("renders exactly one error surface and shows Open Settings for missing_api_key", async () => {
    mockContext.error = {
      code: "missing_api_key",
      detail: "API key not configured",
    };
    renderLayout();

    const openSettings = await screen.findByTestId("error-open-settings");
    expect(openSettings).toHaveTextContent("Open Settings");
    expect(document.querySelectorAll(".header-error")).toHaveLength(1);
    expect(
      screen.getByText(/No API key configured\. Add one in Settings/)
    ).toBeInTheDocument();

    fireEvent.click(openSettings);
    await waitFor(() => {
      expect(screen.getByText("Settings Content")).toBeInTheDocument();
    });
    expect(mockContext.clearError).toHaveBeenCalled();
  });

  it("does not show Open Settings for non-actionable errors", async () => {
    mockContext.error = { code: "no_audio_device", detail: "Could not list audio devices" };
    renderLayout();
    await screen.findByText(/Could not list audio devices/);
    expect(screen.queryByTestId("error-open-settings")).not.toBeInTheDocument();
  });

  it("keeps Recording priority over a stale error in status bar and spectrum", async () => {
    mockContext.state = "recording";
    mockContext.error = { code: "missing_api_key", detail: "API key not configured" };
    renderLayout();

    await waitFor(() => {
      expect(document.querySelector(".status-bar")).toHaveClass("recording");
      expect(document.querySelector(".spectrum")).toHaveTextContent(
        "mock-spectrum-recording"
      );
    });
    expect(screen.queryByTestId("error-open-settings")).not.toBeInTheDocument();
  });

  it("clears stale errors on route change", async () => {
    renderLayout();
    await waitFor(() => expect(screen.getByText("History Content")).toBeInTheDocument());
    mockContext.clearError.mockClear();
    fireEvent.click(screen.getByRole("link", { name: /settings/i }));
    await waitFor(() => expect(mockContext.clearError).toHaveBeenCalled());
  });
});

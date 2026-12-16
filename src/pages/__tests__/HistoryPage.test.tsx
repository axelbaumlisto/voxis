import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import HistoryPage from "../HistoryPage";
import { mockInvoke, mockHistoryEntries, mockConfig } from "../../test/mocks/tauri";

describe("HistoryPage", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders page title", async () => {
    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.getByText("History")).toBeInTheDocument();
    });
  });

  it("shows loading state initially", async () => {
    // Use a slow mock to catch loading state
    mockInvoke.mockImplementation(
      () => new Promise((resolve) => setTimeout(() => resolve([]), 100))
    );

    render(<HistoryPage />);

    expect(screen.getByText("Loading...")).toBeInTheDocument();

    // Wait for the component to finish loading to avoid act() warning
    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });
  });

  it("loads and displays history entries", async () => {
    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Should show entries
    expect(
      screen.getByText("Hello, this is a test transcription.")
    ).toBeInTheDocument();
    expect(
      screen.getByText("Привет, это тестовая транскрипция.")
    ).toBeInTheDocument();
  });

  it("shows entry count", async () => {
    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    expect(screen.getByText(/2 entries/)).toBeInTheDocument();
  });

  it("filters entries by search query", async () => {
    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const searchInput = screen.getByPlaceholderText(/search/i);
    fireEvent.change(searchInput, { target: { value: "test" } });

    // English entry should be visible (contains "test")
    expect(
      screen.getByText("Hello, this is a test transcription.")
    ).toBeInTheDocument();

    // Search for something not matching
    fireEvent.change(searchInput, { target: { value: "xyz123" } });

    // No entries should match - shows empty state
    await waitFor(() => {
      expect(screen.getByText("No transcriptions yet.")).toBeInTheDocument();
    });
  });

  it("copies entry to clipboard", async () => {
    const writeText = vi.spyOn(navigator.clipboard, "writeText");

    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const copyButtons = screen.getAllByRole("button", { name: /copy/i });
    fireEvent.click(copyButtons[0]);

    // The call itself is synchronous inside the click handler; the wait only
    // covers React's commit. 5 s, not the 1 s default: this test flaked in
    // CI (voxis runs 160/162) and locally under load avg >100 purely from
    // worker starvation — the assertion never failed on a fresh machine.
    await waitFor(
      () => {
        expect(writeText).toHaveBeenCalledWith("Hello, this is a test transcription.");
      },
      { timeout: 5000 },
    );
  });

  it("shows copied toast after copying", async () => {
    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const copyButtons = screen.getAllByRole("button", { name: /copy/i });
    fireEvent.click(copyButtons[0]);

    await waitFor(() => {
      expect(screen.getByText("Copied!")).toBeInTheDocument();
    });
  });

  it("shows an in-app confirmation and clears all history only after confirming", async () => {
    const confirmSpy = vi.spyOn(window, "confirm");

    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /clear/i }));

    expect(confirmSpy).not.toHaveBeenCalled();
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveAccessibleName("Clear history?");
    expect(dialog).toHaveTextContent(
      "Are you sure you want to clear all history?"
    );
    expect(mockInvoke).not.toHaveBeenCalledWith("clear_history");

    fireEvent.click(within(dialog).getByRole("button", { name: "Clear" }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("clear_history");
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("does not clear history if confirmation is cancelled", async () => {
    const confirmSpy = vi.spyOn(window, "confirm");

    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /clear/i }));
    const dialog = screen.getByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(confirmSpy).not.toHaveBeenCalled();
    expect(mockInvoke).not.toHaveBeenCalledWith("clear_history");
  });

  it("disables clear button when history is empty", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_history") return [];
      if (cmd === "get_failed_transcriptions") return [];
      return undefined;
    });

    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const clearButton = screen.getByRole("button", { name: /clear/i });
    expect(clearButton).toBeDisabled();
  });

  it("shows empty state when no history", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_history") return [];
      if (cmd === "get_failed_transcriptions") return [];
      return undefined;
    });

    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    expect(screen.getByText("No transcriptions yet.")).toBeInTheDocument();
  });

  it("shows first-run setup guidance with a Settings link when unconfigured and empty", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_history") return [];
      if (cmd === "get_failed_transcriptions") return [];
      if (cmd === "get_config") return { ...mockConfig, api_key: "" };
      return undefined;
    });

    render(
      <MemoryRouter>
        <HistoryPage />
      </MemoryRouter>,
    );

    await waitFor(() => {
      expect(screen.getByTestId("history-setup-guidance")).toBeInTheDocument();
    });
    expect(screen.getByTestId("history-setup-guidance")).toHaveTextContent(
      /No transcriptions yet — finish setup/i,
    );
    expect(screen.getByTestId("history-open-settings")).toHaveAttribute(
      "href",
      "/settings",
    );
    expect(screen.queryByText("No transcriptions yet.")).not.toBeInTheDocument();
  });

  it("keeps the normal empty state when cloud transcription is configured", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_history") return [];
      if (cmd === "get_failed_transcriptions") return [];
      if (cmd === "get_config") return { ...mockConfig, api_key: "gsk-test" };
      return undefined;
    });

    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });
    expect(screen.queryByTestId("history-setup-guidance")).not.toBeInTheDocument();
    expect(screen.getByText("No transcriptions yet.")).toBeInTheDocument();
  });

  it("reloads history when refresh button is clicked", async () => {
    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const initialCallCount = mockInvoke.mock.calls.filter(
      (c) => c[0] === "get_history"
    ).length;

    const refreshButton = screen.getByRole("button", { name: /refresh/i });
    fireEvent.click(refreshButton);

    await waitFor(() => {
      const finalCallCount = mockInvoke.mock.calls.filter(
        (c) => c[0] === "get_history"
      ).length;
      expect(finalCallCount).toBe(initialCallCount + 1);
    });
  });

  it("shows error state when history fails to load", async () => {
    mockInvoke.mockRejectedValue(new Error("Database error"));

    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.getByText(/error/i)).toBeInTheDocument();
    });
  });
});

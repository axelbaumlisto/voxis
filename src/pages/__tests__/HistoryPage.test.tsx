import { describe, it, expect, vi, beforeEach, beforeAll } from "vitest";
import {
  render,
  screen,
  fireEvent,
  waitFor,
  within,
  act,
  renderHook,
} from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import i18next from "i18next";
import HistoryPage from "../HistoryPage";
import { useHistory } from "../../hooks/useHistory";
import { mockInvoke, mockHistoryEntries, mockConfig } from "../../test/mocks/tauri";
import en from "../../i18n/locales/en.json";
import ru from "../../i18n/locales/ru.json";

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
    // Filtered count in the header (1 shown of 2 total).
    expect(screen.getByText("Showing 1 of 2 entries")).toBeInTheDocument();

    // Search for something not matching
    fireEvent.change(searchInput, { target: { value: "xyz123" } });

    // No entries should match - shows a distinct no-results state
    await waitFor(() => {
      expect(screen.getByTestId("history-no-results")).toHaveTextContent(
        'No results for "xyz123"'
      );
    });
    expect(screen.queryByText("No transcriptions yet.")).not.toBeInTheDocument();
    expect(screen.getByText("Showing 0 of 2 entries")).toBeInTheDocument();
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

  it("deletes a single entry only after in-app confirmation", async () => {
    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "get_history") return [...mockHistoryEntries];
      if (cmd === "delete_history_entry") {
        expect(args).toEqual({ id: 1 });
        return undefined;
      }
      if (cmd === "get_failed_transcriptions") return [];
      if (cmd === "get_config") return { ...mockConfig };
      return undefined;
    });

    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const deleteButtons = screen.getAllByRole("button", { name: "Delete" });
    fireEvent.click(deleteButtons[0]);

    expect(mockInvoke).not.toHaveBeenCalledWith(
      "delete_history_entry",
      expect.anything()
    );
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveAccessibleName("Delete transcription?");
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("delete_history_entry", {
        id: 1,
      });
    });
    await waitFor(() => {
      expect(
        screen.queryByText("Hello, this is a test transcription.")
      ).not.toBeInTheDocument();
    });
    expect(
      screen.getByText("Привет, это тестовая транскрипция.")
    ).toBeInTheDocument();
  });

  it("does not issue a duplicate delete while confirmation is in flight", async () => {
    let resolveDelete!: () => void;
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_history") return Promise.resolve([...mockHistoryEntries]);
      if (cmd === "delete_history_entry") {
        return new Promise<void>((resolve) => {
          resolveDelete = resolve;
        });
      }
      if (cmd === "get_failed_transcriptions") return Promise.resolve([]);
      if (cmd === "get_config") return Promise.resolve({ ...mockConfig });
      return Promise.resolve(undefined);
    });

    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getAllByRole("button", { name: "Delete" })[0]);
    const dialog = screen.getByRole("dialog");
    const confirmButton = within(dialog).getByRole("button", { name: "Delete" });
    fireEvent.click(confirmButton);

    await waitFor(() => expect(confirmButton).toBeDisabled());
    fireEvent.click(confirmButton);
    expect(
      mockInvoke.mock.calls.filter((c) => c[0] === "delete_history_entry")
    ).toHaveLength(1);

    await act(async () => {
      resolveDelete();
      await Promise.resolve();
    });

    await waitFor(() => {
      expect(
        screen.queryByText("Hello, this is a test transcription.")
      ).not.toBeInTheDocument();
    });
  });

  it("shows delete failure on the affected card and keeps the list/search visible", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_history") return [...mockHistoryEntries];
      if (cmd === "delete_history_entry") throw new Error("Delete failed");
      if (cmd === "get_failed_transcriptions") return [];
      if (cmd === "get_config") return { ...mockConfig };
      return undefined;
    });

    render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const searchInput = screen.getByPlaceholderText(/search/i);
    fireEvent.change(searchInput, { target: { value: "test" } });
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = screen.getByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));

    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent("Delete failed");
    });
    const entry = screen
      .getByText("Hello, this is a test transcription.")
      .closest(".history-entry");
    expect(entry).toContainElement(screen.getByRole("alert"));
    expect(screen.getByPlaceholderText(/search/i)).toHaveValue("test");
    expect(screen.getByText("Showing 1 of 2 entries")).toBeInTheDocument();
    expect(screen.queryByText(/^Error:/)).not.toBeInTheDocument();
  });

  it("places failed transcription cards below the search field", async () => {
    const failedItem = {
      id: "f1",
      error: "API key not configured",
      whisper_text: null,
      timestamp: "2024-01-15 10:00:00",
      provider: "groq",
    };
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_history") return [...mockHistoryEntries];
      if (cmd === "get_failed_transcriptions") return [failedItem];
      if (cmd === "get_config") return { ...mockConfig };
      return undefined;
    });

    const { container } = render(<HistoryPage />);

    await waitFor(() => {
      expect(screen.getByText("API key not configured")).toBeInTheDocument();
    });

    const search = container.querySelector(".history-search")!;
    const failed = container.querySelector(".failed-transcription-list")!;
    expect(search.compareDocumentPosition(failed)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING
    );
  });
});

describe("useHistory delete guard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("ignores duplicate deleteEntry calls for the same id while in flight", async () => {
    let resolveDelete!: () => void;
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "get_history") return Promise.resolve([...mockHistoryEntries]);
      if (cmd === "delete_history_entry") {
        return new Promise<void>((resolve) => {
          resolveDelete = resolve;
        });
      }
      return Promise.resolve(undefined);
    });

    const { result } = renderHook(() => useHistory());
    await waitFor(() => expect(result.current.loading).toBe(false));

    let firstDelete!: Promise<void>;
    let secondDelete!: Promise<void>;
    await act(async () => {
      firstDelete = result.current.deleteEntry(1);
      secondDelete = result.current.deleteEntry(1);
      await Promise.resolve();
    });

    expect(
      mockInvoke.mock.calls.filter((c) => c[0] === "delete_history_entry")
    ).toHaveLength(1);

    await act(async () => {
      resolveDelete();
      await Promise.all([firstDelete, secondDelete]);
    });
    expect(result.current.entries.map((e) => e.id)).toEqual([2]);
  });
});

describe("History filtered-count pluralization (EN/RU)", () => {
  let enT: i18next.i18n;
  let ruT: i18next.i18n;

  beforeAll(async () => {
    enT = i18next.createInstance();
    await enT.init({
      lng: "en",
      resources: { en: { translation: en } },
      interpolation: { escapeValue: false },
    });
    ruT = i18next.createInstance();
    await ruT.init({
      lng: "ru",
      resources: { ru: { translation: ru } },
      interpolation: { escapeValue: false },
    });
  });

  it("pluralizes total entries for filtered results in EN and RU", () => {
    expect(
      enT.t("history.filteredDescription", { shown: 0, count: 1 })
    ).toBe("Showing 0 of 1 entry");
    expect(
      enT.t("history.filteredDescription", { shown: 1, count: 2 })
    ).toBe("Showing 1 of 2 entries");
    expect(
      ruT.t("history.filteredDescription", { shown: 0, count: 1 })
    ).toBe("Показано 0 из 1 записи");
    expect(
      ruT.t("history.filteredDescription", { shown: 1, count: 5 })
    ).toBe("Показано 1 из 5 записей");
  });
});

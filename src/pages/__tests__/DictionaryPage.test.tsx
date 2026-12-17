import { describe, it, expect, vi, beforeEach, beforeAll } from "vitest";
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import i18next from "i18next";
import type { TFunction } from "i18next";
import DictionaryPage, { describePendingError } from "../DictionaryPage";
import { mockInvoke, mockDictionaryEntries, mockConfig, resetMocks } from "../../test/mocks/tauri";
import en from "../../i18n/locales/en.json";
import ru from "../../i18n/locales/ru.json";

describe("DictionaryPage", () => {
  beforeEach(() => {
    resetMocks();
  });

  it("renders page title", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.getByText("Dictionary")).toBeInTheDocument();
    });
  });

  it("shows loading state initially", async () => {
    // Use a slow mock to catch loading state
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") {
        await new Promise((resolve) => setTimeout(resolve, 100));
        return [];
      }
      if (cmd === "get_config") return mockConfig;
      if (cmd === "get_pending_suggestions") return [];
      return undefined;
    });

    render(<DictionaryPage />);

    expect(screen.getByText("Loading...")).toBeInTheDocument();

    // Wait for the component to finish loading to avoid act() warning
    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });
  });

  it("loads and displays dictionary entries", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Should show entries
    expect(screen.getByText("солид")).toBeInTheDocument();
    expect(screen.getByText("SOLID")).toBeInTheDocument();
    expect(screen.getByText("кисс")).toBeInTheDocument();
    expect(screen.getByText("KISS")).toBeInTheDocument();
  });

  it("shows entry count", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    expect(screen.getByText(/3 entries/)).toBeInTheDocument();
  });

  it("shows add entry form", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    expect(screen.getByText("Add New Entry")).toBeInTheDocument();
    expect(screen.getByPlaceholderText(/source word/i)).toBeInTheDocument();
    expect(screen.getByPlaceholderText(/replacement/i)).toBeInTheDocument();
  });

  it("adds new entry", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const sourceInput = screen.getByPlaceholderText(/source word/i);
    const replacementInput = screen.getByPlaceholderText(/replacement/i);

    fireEvent.change(sourceInput, { target: { value: "тдд" } });
    fireEvent.change(replacementInput, { target: { value: "TDD" } });

    // Submit the form directly instead of clicking button
    const form = sourceInput.closest("form")!;
    fireEvent.submit(form);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("add_dictionary_entry", {
        source: "тдд",
        replacement: "TDD",
      });
    });
  });

  it("deletes entry only after confirming in the dialog", { timeout: 15000 }, async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Find and click delete button for first entry ("солид" -> id 1)
    const deleteButtons = screen.getAllByRole("button", { name: /delete/i });
    expect(deleteButtons.length).toBeGreaterThan(0);
    fireEvent.click(deleteButtons[0]);

    expect(mockInvoke).not.toHaveBeenCalledWith("delete_dictionary_entry", {
      id: 1,
    });
    fireEvent.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: "Delete" })
    );

    await waitFor(
      () => {
        expect(mockInvoke).toHaveBeenCalledWith("delete_dictionary_entry", {
          id: 1,
        });
      },
      { timeout: 10000 }
    );
  });

  it("edits entry inline", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Click edit on first entry
    const editButtons = screen.getAllByRole("button", { name: /edit/i });
    fireEvent.click(editButtons[0]);

    // Should show input fields with current values
    const sourceInput = screen.getByDisplayValue("солид");
    expect(sourceInput).toBeInTheDocument();

    // Modify and save
    fireEvent.change(sourceInput, { target: { value: "солидный" } });

    const saveButton = screen.getByRole("button", { name: /save/i });
    fireEvent.click(saveButton);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("update_dictionary_entry", {
        id: 1,
        source: "солидный",
        replacement: "SOLID",
      });
    });
  });

  it("shows empty state when no entries", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") return [];
      if (cmd === "get_config") return mockConfig;
      if (cmd === "get_pending_suggestions") return [];
      return undefined;
    });

    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    expect(screen.getByText("No dictionary entries yet.")).toBeInTheDocument();
    expect(screen.getByTestId("dictionary-empty-add")).toBeInTheDocument();
  });

  it("shows a localized error state with retry when dictionary fails to load", async () => {
    let failFirst = true;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") {
        if (failFirst) {
          failFirst = false;
          throw new Error("Database error");
        }
        return mockDictionaryEntries;
      }
      if (cmd === "get_config") return mockConfig;
      if (cmd === "get_pending_suggestions") return [];
      return undefined;
    });

    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.getByTestId("dictionary-error")).toBeInTheDocument();
    });
    expect(screen.getByTestId("dictionary-error")).toHaveTextContent(
      "Couldn't load the dictionary."
    );
    // Raw backend detail must not leak into the load error UI.
    expect(screen.queryByText(/Database error/)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Try Again" }));

    await waitFor(() => {
      expect(screen.getByText("солид")).toBeInTheDocument();
    });
    expect(screen.queryByTestId("dictionary-error")).not.toBeInTheDocument();
  });

  it("reloads dictionary after adding entry", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const initialLoadCount = mockInvoke.mock.calls.filter(
      (c) => c[0] === "get_dictionary"
    ).length;

    // Add entry
    const sourceInput = screen.getByPlaceholderText(/source word/i);
    const replacementInput = screen.getByPlaceholderText(/replacement/i);
    const addButton = screen.getByRole("button", { name: /^add$/i });

    fireEvent.change(sourceInput, { target: { value: "тдд" } });
    fireEvent.change(replacementInput, { target: { value: "TDD" } });
    fireEvent.click(addButton);

    await waitFor(() => {
      const finalLoadCount = mockInvoke.mock.calls.filter(
        (c) => c[0] === "get_dictionary"
      ).length;
      expect(finalLoadCount).toBeGreaterThan(initialLoadCount);
    });
  });

  it("validates duplicate source from backend", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") return mockDictionaryEntries;
      if (cmd === "get_config") return mockConfig;
      if (cmd === "get_pending_suggestions") return [];
      if (cmd === "add_dictionary_entry") {
        throw new Error("Duplicate source word");
      }
      return undefined;
    });

    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Try to add duplicate
    const sourceInput = screen.getByPlaceholderText(/source word/i);
    const replacementInput = screen.getByPlaceholderText(/replacement/i);
    const addButton = screen.getByRole("button", { name: /^add$/i });

    fireEvent.change(sourceInput, { target: { value: "солид" } });
    fireEvent.change(replacementInput, { target: { value: "SOLID2" } });
    fireEvent.click(addButton);

    // Wait for the error to be displayed - the hook catches it
    await waitFor(() => {
      expect(screen.getByText(/Duplicate source word/i)).toBeInTheDocument();
    });
  });

  it("shows the always-on hint that approved suggestions go to the dictionary", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    expect(
      screen.getByText("Approved suggestions are added to the dictionary above.")
    ).toBeInTheDocument();
  });

  it("shows a status message after generating from history", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") return mockDictionaryEntries;
      if (cmd === "get_config") return mockConfig;
      if (cmd === "get_pending_suggestions") return [];
      if (cmd === "reprocess_history_for_suggestions") {
        return {
          processed: 12,
          suggestions_found: 4,
          recorded: 4,
          promoted: 1,
          skipped: 7,
        };
      }
      return undefined;
    });

    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Generate from History" }));

    await waitFor(() => {
      const status = screen.getByTestId("pending-status");
      expect(status).toHaveTextContent(/Scanned 12 entries/);
      expect(status).toHaveTextContent(/4 new suggestions/);
      expect(status).toHaveTextContent(/1 added to dictionary/);
      expect(status).toHaveTextContent(/7 skipped/);
    });
  });

  it("renders the learning-mode select with all three options", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const select = screen.getByTestId("learning-mode-select");
    const options = Array.from(select.querySelectorAll("option")).map(
      (o) => o.getAttribute("value")
    );
    expect(options).toEqual(["auto", "pending", "disabled"]);
  });

  it("reflects the configured learning mode on load", async () => {
    // mockConfig.dictionary.learning_mode is "disabled"
    render(<DictionaryPage />);

    await waitFor(() => {
      const select = screen.getByTestId("learning-mode-select") as HTMLSelectElement;
      expect(select.value).toBe("disabled");
    });
  });

  it("persists the learning mode on change via saveConfig", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const select = screen.getByTestId("learning-mode-select");
    fireEvent.change(select, { target: { value: "pending" } });

    await waitFor(() => {
      const saveCall = mockInvoke.mock.calls.find((c) => c[0] === "save_config");
      expect(saveCall).toBeDefined();
      expect(saveCall![1].config.dictionary.learning_mode).toBe("pending");
    });
    expect((select as HTMLSelectElement).value).toBe("pending");
  });

  it("cancels edit mode when cancel is clicked", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    // Click edit on first entry
    const editButtons = screen.getAllByRole("button", { name: /edit/i });
    fireEvent.click(editButtons[0]);

    // Should show cancel button
    const cancelButton = screen.getByRole("button", { name: /cancel/i });
    fireEvent.click(cancelButton);

    // Should show original values (not inputs)
    expect(screen.getByText("солид")).toBeInTheDocument();
    expect(screen.queryByDisplayValue("солид")).not.toBeInTheDocument();
  });

  it("renders the entries list above the pending and learning sections", async () => {
    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    const list = screen.getByTestId("dictionary-list");
    const pending = document.querySelector(".pending-section")!;
    const learning = document.querySelector(".dictionary-learning-card")!;
    const addCard = document.querySelector(".dictionary-add-card")!;

    expect(
      addCard.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(
      list.compareDocumentPosition(pending) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(
      list.compareDocumentPosition(learning) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
  });

  it("focuses the add form from the empty-state Add affordance", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") return [];
      if (cmd === "get_config") return mockConfig;
      if (cmd === "get_pending_suggestions") return [];
      return undefined;
    });

    render(<DictionaryPage />);

    await waitFor(() => {
      expect(screen.getByTestId("dictionary-empty")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId("dictionary-empty-add"));

    expect(screen.getByPlaceholderText(/source word/i)).toHaveFocus();
  });

  it("localizes a Generate from History API-key error and links to Settings", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") return mockDictionaryEntries;
      if (cmd === "get_config") return { ...mockConfig, dictionary: { ...mockConfig.dictionary } };
      if (cmd === "get_pending_suggestions") return [];
      if (cmd === "reprocess_history_for_suggestions") {
        throw new Error("No Groq API key configured. Add your API key in Settings.");
      }
      return undefined;
    });

    render(
      <MemoryRouter initialEntries={["/dictionary"]}>
        <DictionaryPage />
      </MemoryRouter>
    );

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Generate from History" }));

    await waitFor(() => {
      expect(screen.getByTestId("pending-error")).toHaveTextContent(
        "No LLM API key configured. Add one in Settings to generate suggestions."
      );
    });
    const settingsLink = screen.getByTestId("pending-error-settings");
    expect(settingsLink).toHaveAttribute("href", "/settings");
    expect(settingsLink).toHaveTextContent("Open Settings");
  });

  it("maps the structured missing_api_key rejection to localized copy + Settings link", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") return mockDictionaryEntries;
      if (cmd === "get_config") return { ...mockConfig, dictionary: { ...mockConfig.dictionary } };
      if (cmd === "get_pending_suggestions") return [];
      if (cmd === "reprocess_history_for_suggestions") {
        throw new Error(
          JSON.stringify({
            code: "missing_api_key",
            detail: "API key not configured",
          })
        );
      }
      return undefined;
    });

    render(
      <MemoryRouter initialEntries={["/dictionary"]}>
        <DictionaryPage />
      </MemoryRouter>
    );

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Generate from History" }));

    await waitFor(() => {
      expect(screen.getByTestId("pending-error")).toHaveTextContent(
        "No LLM API key configured. Add one in Settings to generate suggestions."
      );
    });
    expect(screen.getByTestId("pending-error-settings")).toHaveAttribute(
      "href",
      "/settings"
    );
  });

  it("clears the Generate from History error when the learning mode changes", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") return mockDictionaryEntries;
      if (cmd === "get_config") {
        return { ...mockConfig, dictionary: { ...mockConfig.dictionary } };
      }
      if (cmd === "get_pending_suggestions") return [];
      if (cmd === "reprocess_history_for_suggestions") {
        throw new Error("No Groq API key configured. Add your API key in Settings.");
      }
      if (cmd === "save_config") return undefined;
      return undefined;
    });

    render(
      <MemoryRouter initialEntries={["/dictionary"]}>
        <DictionaryPage />
      </MemoryRouter>
    );

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Generate from History" }));
    await waitFor(() => {
      expect(screen.getByTestId("pending-error")).toBeInTheDocument();
    });

    fireEvent.change(screen.getByTestId("learning-mode-select"), {
      target: { value: "pending" },
    });

    await waitFor(() => {
      expect(screen.queryByTestId("pending-error")).not.toBeInTheDocument();
    });
  });

  it("clears the Generate from History error on retry and shows the status", async () => {
    let attempts = 0;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") return mockDictionaryEntries;
      if (cmd === "get_config") return { ...mockConfig, dictionary: { ...mockConfig.dictionary } };
      if (cmd === "get_pending_suggestions") return [];
      if (cmd === "reprocess_history_for_suggestions") {
        attempts += 1;
        if (attempts === 1) {
          throw new Error("No Groq API key configured. Add your API key in Settings.");
        }
        return {
          processed: 4,
          suggestions_found: 1,
          recorded: 1,
          promoted: 0,
          skipped: 3,
        };
      }
      return undefined;
    });

    render(
      <MemoryRouter initialEntries={["/dictionary"]}>
        <DictionaryPage />
      </MemoryRouter>
    );

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Generate from History" }));
    await waitFor(() => {
      expect(screen.getByTestId("pending-error")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Generate from History" }));

    await waitFor(() => {
      expect(screen.queryByTestId("pending-error")).not.toBeInTheDocument();
      expect(screen.getByTestId("pending-status")).toHaveTextContent(/Scanned 4 entries/);
    });
  });

  it("dismisses the pending error without leaving it visible", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dictionary") return mockDictionaryEntries;
      if (cmd === "get_config") return { ...mockConfig, dictionary: { ...mockConfig.dictionary } };
      if (cmd === "get_pending_suggestions") return [];
      if (cmd === "reprocess_history_for_suggestions") {
        throw new Error("No Groq API key configured. Add your API key in Settings.");
      }
      return undefined;
    });

    render(
      <MemoryRouter initialEntries={["/dictionary"]}>
        <DictionaryPage />
      </MemoryRouter>
    );

    await waitFor(() => {
      expect(screen.queryByText("Loading...")).not.toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Generate from History" }));
    await waitFor(() => {
      expect(screen.getByTestId("pending-error")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByTestId("pending-error-dismiss"));

    await waitFor(() => {
      expect(screen.queryByTestId("pending-error")).not.toBeInTheDocument();
    });
  });
});

describe("describePendingError EN/RU", () => {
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

  it("localizes structured missing_api_key and detail-only API-key errors in both locales", () => {
    const structured = JSON.stringify({
      code: "missing_api_key",
      detail: "API key not configured",
    });
    for (const error of [structured, "API key not configured"]) {
      const enTf = enT.t.bind(enT) as TFunction;
      const ruTf = ruT.t.bind(ruT) as TFunction;
      expect(describePendingError(enTf, error)).toEqual({
        text: "No LLM API key configured. Add one in Settings to generate suggestions.",
        showSettings: true,
      });
      expect(describePendingError(ruTf, error)).toEqual({
        text: "API-ключ LLM не настроен. Добавьте его в Настройках, чтобы генерировать предложения.",
        showSettings: true,
      });
    }
  });
});

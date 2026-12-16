import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import HistoryEntry from "../HistoryEntry";
import type { HistoryEntry as HistoryEntryType } from "../../../lib/commands";

const mockEntry: HistoryEntryType = {
  id: 1,
  timestamp: "2024-01-15 10:30:00",
  text: "Hello, this is a test transcription.",
  language: "en",
  duration: 2.5,
};

describe("HistoryEntry", () => {
  it("renders timestamp and text in 24-hour format", () => {
    render(<HistoryEntry entry={mockEntry} onCopy={() => {}} onDelete={() => {}} />);

    expect(
      screen.getByText("Hello, this is a test transcription.")
    ).toBeInTheDocument();
    // Timestamp is formatted with a 24-hour clock (no AM/PM marker).
    const timestamp = screen.getByText(/2024/);
    expect(timestamp).toBeInTheDocument();
    expect(timestamp.textContent).not.toMatch(/\b(AM|PM)\b/i);
    expect(timestamp.textContent).toMatch(/10:30/);
  });

  it("renders language badge", () => {
    render(<HistoryEntry entry={mockEntry} onCopy={() => {}} onDelete={() => {}} />);

    expect(screen.getByText("en")).toBeInTheDocument();
  });

  it("renders duration", () => {
    render(<HistoryEntry entry={mockEntry} onCopy={() => {}} onDelete={() => {}} />);

    expect(screen.getByText("2.5s")).toBeInTheDocument();
  });

  it("calls onCopy when copy button is clicked", () => {
    const handleCopy = vi.fn();
    render(<HistoryEntry entry={mockEntry} onCopy={handleCopy} onDelete={() => {}} />);

    const copyButton = screen.getByRole("button", { name: /copy/i });
    fireEvent.click(copyButton);

    expect(handleCopy).toHaveBeenCalledWith(
      "Hello, this is a test transcription."
    );
    expect(handleCopy).toHaveBeenCalledTimes(1);
  });

  it("handles entry without language", () => {
    const entryWithoutLanguage: HistoryEntryType = {
      ...mockEntry,
      language: null,
    };

    render(<HistoryEntry entry={entryWithoutLanguage} onCopy={() => {}} onDelete={() => {}} />);

    // Should not have language badge
    expect(screen.queryByText("en")).not.toBeInTheDocument();
    // But text should still be there
    expect(
      screen.getByText("Hello, this is a test transcription.")
    ).toBeInTheDocument();
  });

  it("handles entry without duration", () => {
    const entryWithoutDuration: HistoryEntryType = {
      ...mockEntry,
      duration: null,
    };

    render(<HistoryEntry entry={entryWithoutDuration} onCopy={() => {}} onDelete={() => {}} />);

    // Should not have duration
    expect(screen.queryByText(/2\.5s/)).not.toBeInTheDocument();
    // But text should still be there
    expect(
      screen.getByText("Hello, this is a test transcription.")
    ).toBeInTheDocument();
  });

  it("formats timestamp correctly", () => {
    render(<HistoryEntry entry={mockEntry} onCopy={() => {}} onDelete={() => {}} />);

    // The formatTimestamp function should convert the timestamp
    // to locale string format
    const timestampElement = screen.getByText(/2024/);
    expect(timestampElement).toHaveClass("history-entry-timestamp");
  });

  it("deletes only after in-app confirmation", async () => {
    const handleDelete = vi.fn();
    render(<HistoryEntry entry={mockEntry} onCopy={() => {}} onDelete={handleDelete} />);

    fireEvent.click(screen.getByRole("button", { name: "Delete" }));

    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveAccessibleName("Delete transcription?");
    expect(handleDelete).not.toHaveBeenCalled();

    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(handleDelete).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    const confirmDialog = screen.getByRole("dialog");
    fireEvent.click(within(confirmDialog).getByRole("button", { name: "Delete" }));

    expect(handleDelete).toHaveBeenCalledWith(1);
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });

  it("disables Delete confirm while deletion is in flight", async () => {
    let resolveDelete!: () => void;
    const handleDelete = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          resolveDelete = resolve;
        })
    );
    render(<HistoryEntry entry={mockEntry} onCopy={() => {}} onDelete={handleDelete} />);

    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = screen.getByRole("dialog");
    const confirmButton = within(dialog).getByRole("button", { name: "Delete" });
    fireEvent.click(confirmButton);

    await waitFor(() => expect(confirmButton).toBeDisabled());
    fireEvent.click(confirmButton);
    expect(handleDelete).toHaveBeenCalledTimes(1);

    resolveDelete();
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });

  it("renders a per-card delete error inside the entry", () => {
    render(
      <HistoryEntry
        entry={mockEntry}
        onCopy={() => {}}
        onDelete={() => {}}
        deleteError="Delete failed"
      />
    );

    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("Delete failed");
    expect(alert.closest(".history-entry")).toBeInTheDocument();
  });

  it("has correct css structure", () => {
    const { container } = render(
      <HistoryEntry entry={mockEntry} onCopy={() => {}} onDelete={() => {}} />
    );

    expect(container.querySelector(".history-entry")).toBeInTheDocument();
    expect(
      container.querySelector(".history-entry-header")
    ).toBeInTheDocument();
    expect(container.querySelector(".history-entry-text")).toBeInTheDocument();
    expect(
      container.querySelector(".history-entry-actions")
    ).toBeInTheDocument();
  });
});

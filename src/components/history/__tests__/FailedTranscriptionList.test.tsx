import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import FailedTranscriptionList from "../FailedTranscriptionList";

const mockHook = {
  items: [] as Array<{
    id: string;
    error: string;
    whisper_text: string | null;
    timestamp: string;
    provider: string;
    language?: string | null;
    duration?: number | null;
  }>,
  retry: vi.fn(),
  dismiss: vi.fn(),
  retrying: null as string | null,
  error: null as string | null,
  errorId: null as string | null,
};

vi.mock("../../../hooks/useFailedTranscriptions", () => ({
  useFailedTranscriptions: () => mockHook,
}));

const sampleItem = {
  id: "f1",
  error: "API key not configured",
  whisper_text: "raw whisper text",
  timestamp: "2024-01-15 10:00:00",
  provider: "groq",
  language: "en",
  duration: 2.5,
};

describe("FailedTranscriptionList", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockHook.items = [];
    mockHook.retrying = null;
    mockHook.error = null;
    mockHook.errorId = null;
  });

  it("renders nothing when there are no items and no error", () => {
    const { container } = render(<FailedTranscriptionList />);
    expect(container.firstChild).toBeNull();
  });

  it("renders a failed card with timestamp, provider, language and duration", () => {
    mockHook.items = [sampleItem];
    render(<FailedTranscriptionList />);

    expect(screen.getByText("API key not configured")).toBeInTheDocument();
    expect(screen.getByText("raw whisper text")).toBeInTheDocument();
    expect(screen.getByText("groq")).toBeInTheDocument();
    expect(screen.getByText("en")).toBeInTheDocument();
    expect(screen.getByText("2.5s")).toBeInTheDocument();
    const timestamp = screen.getByText(/2024/);
    expect(timestamp.textContent).not.toMatch(/\b(AM|PM)\b/i);
    expect(timestamp.textContent).toMatch(/10:00/);
  });

  it("hides language and duration when absent (legacy metadata)", () => {
    const { language: _language, duration: _duration, ...legacyItem } =
      sampleItem;
    mockHook.items = [legacyItem];
    render(<FailedTranscriptionList />);

    expect(screen.getByText("groq")).toBeInTheDocument();
    expect(screen.queryByText("en")).not.toBeInTheDocument();
    expect(screen.queryByText("2.5s")).not.toBeInTheDocument();
  });

  it("calls retry when the retry button is clicked", () => {
    mockHook.items = [sampleItem];
    render(<FailedTranscriptionList />);

    fireEvent.click(screen.getByText("Try Again"));
    expect(mockHook.retry).toHaveBeenCalledWith("f1");
  });

  it("calls dismiss when the dismiss button is clicked", () => {
    mockHook.items = [sampleItem];
    render(<FailedTranscriptionList />);

    fireEvent.click(screen.getByText("Dismiss"));
    expect(mockHook.dismiss).toHaveBeenCalledWith("f1");
  });

  it("surfaces a load error inside a card", async () => {
    mockHook.error = "Retry failed: boom";
    render(<FailedTranscriptionList />);

    await waitFor(() => {
      const alert = screen.getByRole("alert");
      expect(alert).toHaveTextContent("Retry failed: boom");
      expect(alert).toHaveClass("failed-transcription-card");
    });
  });

  it("renders a retry failure inside the affected card without a stray line", () => {
    mockHook.items = [sampleItem];
    mockHook.error = "Transcription failed: API key not configured";
    mockHook.errorId = "f1";

    render(<FailedTranscriptionList />);

    const errors = screen.getAllByText(
      "Transcription failed: API key not configured"
    );
    expect(errors).toHaveLength(1);
    expect(errors[0]).toHaveClass("error-text");
    expect(errors[0].closest(".failed-transcription-card")).toBeInTheDocument();
    expect(
      screen.queryByText("API key not configured")
    ).not.toBeInTheDocument();
  });

  it("disables the retry button while retrying", () => {
    mockHook.items = [sampleItem];
    mockHook.retrying = "f1";
    render(<FailedTranscriptionList />);

    expect(screen.getByText("Retrying...")).toBeDisabled();
  });
});

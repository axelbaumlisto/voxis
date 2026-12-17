import { describe, it, expect, beforeEach, vi } from "vitest";
import { renderHook, act } from "@testing-library/react";
import { useRecording } from "../../hooks/useRecording";
import { resetMocks } from "../../test/mocks/tauri";

const mockListeners = new Map<string, (event: { payload: unknown }) => void>();

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    (eventName: string, callback: (event: { payload: unknown }) => void) => {
      mockListeners.set(eventName, callback);
      return Promise.resolve(() => {
        mockListeners.delete(eventName);
      });
    }
  ),
  emit: vi.fn().mockResolvedValue(undefined),
}));

function emitEvent(eventName: string, payload: unknown) {
  mockListeners.get(eventName)?.({ payload });
}

async function setError(result: { current: ReturnType<typeof useRecording> }) {
  await act(async () => {
    emitEvent("error", "stale error");
  });
  expect(result.current.error).toEqual({ code: "unknown", detail: "stale error" });
}

describe("error lifecycle / stale clearing", () => {
  beforeEach(() => {
    resetMocks();
    mockListeners.clear();
  });

  it("normalizes a structured error event payload", async () => {
    const { result } = renderHook(() => useRecording());

    await act(async () => {
      emitEvent("error", {
        code: "missing_api_key",
        detail: "API key not configured",
      });
    });

    expect(result.current.error).toEqual({
      code: "missing_api_key",
      detail: "API key not configured",
    });
  });

  it("clears an error when a new recording starts", async () => {
    const { result } = renderHook(() => useRecording());
    await setError(result);

    await act(async () => {
      emitEvent("state-changed", "recording");
    });

    expect(result.current.error).toBeNull();
  });

  it("does not clear on transcribing (priority is handled by status.ts)", async () => {
    const { result } = renderHook(() => useRecording());
    await setError(result);

    await act(async () => {
      emitEvent("state-changed", "transcribing");
    });

    expect(result.current.error).toEqual({ code: "unknown", detail: "stale error" });
  });

  it("clears an error on transcription, config-changed, config-saved, focus and clearError()", async () => {
    const { result } = renderHook(() => useRecording());

    await setError(result);
    await act(async () => {
      emitEvent("transcription", "done");
    });
    expect(result.current.error).toBeNull();

    await setError(result);
    await act(async () => {
      emitEvent("config-changed", {});
    });
    expect(result.current.error).toBeNull();

    await setError(result);
    await act(async () => {
      window.dispatchEvent(new Event("config-saved"));
    });
    expect(result.current.error).toBeNull();

    await setError(result);
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(result.current.error).toBeNull();

    await setError(result);
    await act(async () => {
      result.current.clearError();
    });
    expect(result.current.error).toBeNull();
  });
});

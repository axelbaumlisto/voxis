/**
 * Tests for useOverlayState — event-driven overlay state hook.
 *
 * Aggregates four Tauri events into a single OverlaySnapshot:
 *   overlay://state         → mode
 *   overlay://audio-level   → audioLevel
 *   overlay://spectrum-bins → spectrumBins
 *   overlay://theme         → themeId
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { renderHook, act } from "@testing-library/react";

type EventHandler = (event: { payload: unknown }) => void;

// Hoisted mock state.
const listenMock = vi.fn();
const handlers = new Map<string, EventHandler>();
const unlistens = new Map<string, ReturnType<typeof vi.fn>>();

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

// Import AFTER mock is registered.
import { useOverlayState } from "../useOverlayState";
import { commands as bindings } from "../../bindings";

function emit(event: string, payload: unknown) {
  const handler = handlers.get(event);
  if (!handler) throw new Error(`no handler registered for ${event}`);
  act(() => {
    handler({ payload });
  });
}

describe("useOverlayState", () => {
  beforeEach(() => {
    handlers.clear();
    unlistens.clear();
    listenMock.mockImplementation(async (event: string, handler: EventHandler) => {
      handlers.set(event, handler);
      const unlisten = vi.fn();
      unlistens.set(event, unlisten);
      return unlisten;
    });
    // suppress real command calls inside the hook
    vi.spyOn(bindings, "debugLogOverlay").mockResolvedValue(undefined);
  });

  afterEach(() => {
    listenMock.mockReset();
    vi.restoreAllMocks();
  });

  it("returns sensible defaults before any events arrive", () => {
    const { result } = renderHook(() => useOverlayState());
    expect(result.current.mode).toBe("idle");
    expect(result.current.audioLevel).toBe(0);
    expect(result.current.spectrumBins).toHaveLength(32);
    expect(result.current.spectrumBins.every((v) => v === 0)).toBe(true);
    // DEFAULT_THEME matches the canonical Rust DEFAULT_OVERLAY_THEME.
    expect(result.current.themeId).toBe("metaballs3d");
  });

  it("subscribes to all four overlay events", async () => {
    renderHook(() => useOverlayState());
    // Yield to async listen() resolutions inside useEffect.
    await act(async () => {
      await Promise.resolve();
    });
    const subscribed = listenMock.mock.calls.map((c) => c[0]);
    expect(subscribed).toContain("overlay://state");
    expect(subscribed).toContain("overlay://audio-level");
    expect(subscribed).toContain("overlay://spectrum-bins");
    expect(subscribed).toContain("overlay://theme");
  });

  it("updates mode from overlay://state (string payload)", async () => {
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    emit("overlay://state", "recording");
    expect(result.current.mode).toBe("recording");
  });

  it("updates mode from overlay://state ({ state } payload)", async () => {
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    emit("overlay://state", { state: "transcribing" });
    expect(result.current.mode).toBe("transcribing");
  });

  it("updates audioLevel from overlay://audio-level", async () => {
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    emit("overlay://audio-level", 0.7);
    expect(result.current.audioLevel).toBeCloseTo(0.7);
  });

  it("clamps audioLevel to [0, 1]", async () => {
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    emit("overlay://audio-level", 1.5);
    expect(result.current.audioLevel).toBe(1);
    emit("overlay://audio-level", -0.2);
    expect(result.current.audioLevel).toBe(0);
  });

  it("updates spectrumBins from overlay://spectrum-bins", async () => {
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    const bins = Array.from({ length: 32 }, (_, i) => i / 32);
    emit("overlay://spectrum-bins", bins);
    expect(result.current.spectrumBins).toEqual(bins);
  });

  it("ignores spectrumBins payloads of wrong length (SRP/safety)", async () => {
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    const before = result.current.spectrumBins;
    emit("overlay://spectrum-bins", [1, 2, 3]);
    expect(result.current.spectrumBins).toBe(before);
  });

  it("updates themeId from overlay://theme", async () => {
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    emit("overlay://theme", "living_reed");
    expect(result.current.themeId).toBe("living_reed");
  });

  it("ignores invalid mode strings (KISS — keep last known)", async () => {
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    emit("overlay://state", "recording");
    emit("overlay://state", "nonsense");
    expect(result.current.mode).toBe("recording");
  });

  it("maps queued/error/hidden backend variants to surface modes", async () => {
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    emit("overlay://state", { queued: 2 });
    expect(result.current.mode).toBe("transcribing");
    emit("overlay://state", { error: "boom" });
    expect(result.current.mode).toBe("error");
    emit("overlay://state", "hidden");
    expect(result.current.mode).toBe("idle");
  });

  it("calls all unlisten functions on unmount", async () => {
    const { unmount } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    expect(unlistens.size).toBe(4);
    unmount();
    // Allow async unlisten callbacks to flush.
    await act(async () => {
      await Promise.resolve();
    });
    for (const u of unlistens.values()) {
      expect(u).toHaveBeenCalled();
    }
  });

  it("survives missing @tauri-apps/api/event (non-Tauri environment)", async () => {
    listenMock.mockRejectedValueOnce(new Error("no tauri"));
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    // Defaults preserved, no throw.
    expect(result.current.mode).toBe("idle");
  });

  it("pulls initial theme from backend after subscribe (race-condition fix)", async () => {
    const spy = vi.spyOn(bindings, "getCurrentOverlayTheme").mockResolvedValueOnce("living_reed");
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    // After subscribe + pull, themeId must be the backend value.
    expect(spy).toHaveBeenCalled();
    expect(result.current.themeId).toBe("living_reed");
    spy.mockRestore();
  });

  it("live overlay://theme event wins over stale initial pull (race-condition fix)", async () => {
    // Simulate race: subscribe → live theme event arrives → stale pull resolves later.
    // The live event must not be clobbered by the delayed stale pull.
    let resolvePull: (value: string) => void;
    const pullPromise = new Promise<string>((resolve) => {
      resolvePull = resolve;
    });
    const spy = vi
      .spyOn(bindings, "getCurrentOverlayTheme")
      .mockReturnValueOnce(pullPromise);
    const { result } = renderHook(() => useOverlayState());
    await act(async () => {
      await Promise.resolve();
    });
    expect(spy).toHaveBeenCalled();

    // Live event fires BEFORE the stale pull resolves.
    emit("overlay://theme", "living_reed");
    expect(result.current.themeId).toBe("living_reed");

    // Now the stale pull resolves with "default" — must NOT overwrite live.
    await act(async () => {
      resolvePull!("default");
      // Flush microtasks so the .then() handler runs.
      await Promise.resolve();
    });
    expect(result.current.themeId).toBe("living_reed");

    spy.mockRestore();
  });
});

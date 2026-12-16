import { describe, it, expect, vi, afterEach } from "vitest";
import { prefersReducedMotion } from "../motion";

describe("prefersReducedMotion", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("is false when the media query does not match", () => {
    vi.spyOn(window, "matchMedia").mockImplementation(
      (query: string) =>
        ({
          matches: false,
          media: query,
        }) as MediaQueryList,
    );
    expect(prefersReducedMotion()).toBe(false);
  });

  it("is true when prefers-reduced-motion: reduce matches", () => {
    vi.spyOn(window, "matchMedia").mockImplementation(
      (query: string) =>
        ({
          matches: query === "(prefers-reduced-motion: reduce)",
          media: query,
        }) as MediaQueryList,
    );
    expect(prefersReducedMotion()).toBe(true);
  });
});

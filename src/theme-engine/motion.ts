/**
 * Shared reduced-motion check for theme renderers.
 *
 * SRP: one media-query read; no DOM mutation and no renderer state.
 * DRY: used by the shared GL surface plus the 2D rAF renderers/themes so every
 * overlay animation honors `prefers-reduced-motion` the same way (render one
 * static frame instead of looping).
 */
export function prefersReducedMotion(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia("(prefers-reduced-motion: reduce)")?.matches === true;
}

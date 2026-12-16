import { test, expect, type Page } from "@playwright/test";

/**
 * Smoke test for overlay.html — webview entry for NSPanel backend.
 *
 * Phase 5 switched the overlay from HandyPill/ClassicBars to ThemeHost.
 * The overlay now renders a thin React host that loads theme modules at
 * runtime; all visual logic lives in theme code, not the shell.
 */

/** Minimal Tauri event-bus mock so overlay state events can be emitted. */
async function mockOverlayTauri(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const callbacks = new Map<number, (data: unknown) => void>();
    const listeners = new Map<string, number[]>();
    let nextId = 1;

    const transformCallback = (cb: (data: unknown) => void) => {
      const id = nextId++;
      callbacks.set(id, cb);
      return id;
    };

    const invoke = async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "plugin:event|listen") {
        const event = String(args?.event);
        const handler = Number(args?.handler);
        const list = listeners.get(event) ?? [];
        list.push(handler);
        listeners.set(event, list);
        return handler;
      }
      if (cmd === "plugin:event|emit") {
        const event = String(args?.event);
        for (const id of listeners.get(event) ?? []) {
          callbacks.get(id)?.({ event, payload: args?.payload });
        }
        return null;
      }
      if (cmd === "plugin:event|unlisten") return null;
      if (cmd === "get_current_overlay_theme") return "metaballs3d";
      if (cmd === "get_theme_manifest") return null;
      if (cmd === "read_theme_script") return null; // force fallback theme
      return null;
    };

    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
      invoke,
      transformCallback,
      runCallback: (id: number, data: unknown) => callbacks.get(id)?.(data),
      callbacks,
    };
    (window as unknown as Record<string, unknown>).__TAURI_EVENT_PLUGIN_INTERNALS__ = {
      unregisterListener: () => {},
    };
    (window as unknown as Record<string, unknown>).__emitOverlayState = (
      state: unknown,
    ) => invoke("plugin:event|emit", { event: "overlay://state", payload: state });
  });
}

test.describe("Overlay webview entry", () => {
  test("overlay.html serves and mounts React (ThemeHost)", async ({ page }) => {
    const response = await page.goto("/overlay.html");
    expect(response?.ok()).toBe(true);

    // ThemeHost renders a div with data-testid='theme-host'.
    await page.waitForSelector("[data-testid='theme-host']", { timeout: 5000 });
    const host = page.locator("[data-testid='theme-host']");
    await expect(host).toBeVisible();
  });

  test("overlay.html has transparent background", async ({ page }) => {
    await page.goto("/overlay.html");
    await page.waitForSelector("[data-testid='theme-host']");

    // Body background should be transparent (matches overlay.html inline style).
    const bgColor = await page.evaluate(() => {
      return window.getComputedStyle(document.body).backgroundColor;
    });
    expect(bgColor).toMatch(/rgba?\(0,\s*0,\s*0,\s*0\)|transparent/);
  });

  test("idle preview has no state surface; REC/Transcribing show text+icon+color", async ({
    page,
  }) => {
    await mockOverlayTauri(page);
    await page.goto("/overlay.html?theme=default");
    await page.waitForSelector("[data-testid='theme-host']");
    await page.waitForSelector(".classic-bar-col");

    // Idle (incl. theme preview) renders the theme itself, no state badge.
    await expect(page.getByTestId("overlay-state-surface")).toHaveCount(0);

    await page.evaluate(() =>
      (window as unknown as { __emitOverlayState: (s: unknown) => void }).__emitOverlayState(
        "recording",
      ),
    );
    const surface = page.getByTestId("overlay-state-surface");
    await expect(surface).toBeVisible();
    await expect(surface).toHaveAttribute("data-mode", "recording");
    await expect(surface).toContainText("Recording");
    const icon = surface.locator(".overlay-state-icon");
    await expect(icon).toBeVisible();
    await expect(icon).not.toHaveText("");
    const recColor = await icon.evaluate((el) => getComputedStyle(el).color);
    expect(recColor).not.toBe("rgba(0, 0, 0, 0)");

    await page.evaluate(() =>
      (window as unknown as { __emitOverlayState: (s: unknown) => void }).__emitOverlayState(
        "transcribing",
      ),
    );
    await expect(surface).toHaveAttribute("data-mode", "transcribing");
    await expect(surface).toContainText("Transcribing");
    const trColor = await icon.evaluate((el) => getComputedStyle(el).color);
    expect(trColor).not.toBe(recColor);

    // Back to idle → surface disappears (idle window is hidden by the OS).
    await page.evaluate(() =>
      (window as unknown as { __emitOverlayState: (s: unknown) => void }).__emitOverlayState(
        "idle",
      ),
    );
    await expect(page.getByTestId("overlay-state-surface")).toHaveCount(0);
  });

  test("prefers-reduced-motion disables overlay animation", async ({ page }) => {
    await mockOverlayTauri(page);
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.goto("/overlay.html?theme=default");
    await page.waitForSelector("[data-testid='theme-host']");
    await page.evaluate(() =>
      (window as unknown as { __emitOverlayState: (s: unknown) => void }).__emitOverlayState(
        "recording",
      ),
    );
    const icon = page.locator("[data-testid='overlay-state-surface'] .overlay-state-icon");
    await expect(icon).toBeVisible();
    const animationName = await icon.evaluate((el) => getComputedStyle(el).animationName);
    expect(animationName).toBe("none");
  });
});

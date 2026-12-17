import { test, expect } from "@playwright/test";
import { installTauriMock, makeSettingsConfig } from "./helpers/tauriMock";

/**
 * Settings Save E2E tests.
 *
 * Verifies that the status bar updates immediately after saving settings,
 * without requiring navigation to another page.
 */

test.describe("Settings Save", () => {
  test.beforeEach(async ({ page }) => {
    const base = makeSettingsConfig();
    await installTauriMock(page, {
      config: {
        ...base,
        api_key: "",
        model: "whisper-1",
        hotkey: "alt_r",
        backend: "cloud",
        active_provider: "cloud",
        cloud_provider: "openai",
        local_backend: "whisper_cpp",
        text_processing: true,
        overlay: {
          ...(base.overlay as Record<string, unknown>),
          position: "bottom_right",
          margin: 20,
        },
        llm: {
          ...(base.llm as Record<string, unknown>),
          provider: "openai",
          model: "gpt-4o-mini",
        },
      },
      invokeOverrides: {
        get_llm_providers: [],
        get_visualization_themes: [
          { id: "default", name: "Default", description: "Default" },
          {
            id: "winamp_classic",
            name: "Winamp Classic",
            description: "Fire",
          },
        ],
      },
    });
  });

  test("header updates hotkey after saving settings", async ({ page }) => {
    await page.goto("/");

    // Wait for initial load
    await page.waitForSelector(".status-bar");

    // Check initial hotkey in status bar
    await expect(page.locator(".status-bar")).toContainText("Alt (Right)");

    // Go to settings
    await page.click('a[href="/settings"]');
    await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });

    // Find the hotkey field and change it to ctrl_r
    const hotkeyField = page.locator(".settings-field", {
      has: page.locator("text=Hotkey"),
    });
    await hotkeyField.locator("select").selectOption("ctrl_r");

    // Save (pinned footer gutter)
    await page.click('.settings-page-footer button:has-text("Save")');

    // Saved confirmation appears
    await expect(page.locator('[data-testid="settings-saved"]')).toBeVisible();

    // Status bar should update immediately (without navigation)
    await expect(page.locator(".status-bar")).toContainText("Ctrl (Right)", {
      timeout: 2000,
    });
  });

  test("header updates hotkey when changing to F-key", async ({ page }) => {
    await page.goto("/");
    await page.waitForSelector(".status-bar");

    // Initial check
    await expect(page.locator(".status-bar")).toContainText("Alt (Right)");

    // Navigate to settings
    await page.click('a[href="/settings"]');
    await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });

    // Change hotkey to F12
    const hotkeyField = page.locator(".settings-field", {
      has: page.locator("text=Hotkey"),
    });
    await hotkeyField.locator("select").selectOption("f12");

    // Save
    await page.click('.settings-page-footer button:has-text("Save")');

    // Status bar should show F12
    await expect(page.locator(".status-bar")).toContainText("F12", {
      timeout: 2000,
    });
  });
});

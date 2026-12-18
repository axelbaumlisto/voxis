import { test, expect } from "@playwright/test";
import { installTauriMock, makeSettingsConfig } from "./helpers/tauriMock";

test.describe("Settings Page", () => {
  test.beforeEach(async ({ page }) => {
    const base = makeSettingsConfig();
    await installTauriMock(page, {
      config: {
        ...base,
        api_key: "test-api-key",
        typing_delay: 12,
        active_provider: "cloud",
        local_backend: "faster-whisper",
        text_processing: true,
        overlay: {
          ...(base.overlay as Record<string, unknown>),
          position: "bottom_right",
        },
      },
      invokeOverrides: {
        get_llm_providers: [],
        check_permissions: [
          {
            name: "Microphone",
            status: "granted",
            description: "Required for audio recording",
          },
          {
            name: "Input Monitoring",
            status: "granted",
            description: "Required for global hotkey detection",
          },
        ],
        get_visualization_themes: [
          { id: "default", name: "Default", description: "Default" },
          {
            id: "winamp_classic",
            name: "Winamp Classic",
            description: "Fire spectrum",
          },
          { id: "neon", name: "Neon", description: "Neon" },
        ],
      },
    });

    await page.goto("/settings");
  });

  test("loads saved settings", async ({ page }) => {
    // Wait for loading to complete
    await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });

    // Check that redesigned sections are rendered (use section titles specifically)
    await expect(page.locator(".settings-section-title", { hasText: "Transcription" })).toBeVisible();
    await expect(page.locator(".settings-section-title", { hasText: "Recording & Hotkey" })).toBeVisible();
    await expect(page.locator(".settings-section-title", { hasText: "Output" })).toBeVisible();
  });

  test("changes language selection", async ({ page }) => {
    await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });

    // Find the Language select
    const languageField = page.locator(".settings-field", {
      has: page.locator("text=Language"),
    });
    const select = languageField.locator("select");

    // Change to Russian
    await select.selectOption("ru");

    // Dirty indicator appears and the Save button (in the pinned footer
    // gutter, outside the scroll container) is enabled.
    await expect(page.locator('[data-testid="settings-dirty"]')).toBeVisible();
    const saveButton = page.locator(
      '.settings-page-footer button:has-text("Save")'
    );
    await expect(saveButton).toBeEnabled();
  });

  test("toggles boolean setting", async ({ page }) => {
    await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });

    // Find the Auto-type toggle switch and click it (SwitchField renders
    // span.switch inside the clickable field label).
    const autoTypeField = page.locator(".settings-field-switch", {
      has: page.locator("text=Auto-type"),
    });
    await autoTypeField.locator(".switch-slider").click();

    // Save button should be enabled
    const saveButton = page.locator(
      '.settings-page-footer button:has-text("Save")'
    );
    await expect(saveButton).toBeEnabled();
  });

  test("save button is disabled when no changes", async ({ page }) => {
    await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });

    const saveButton = page.locator(
      '.settings-page-footer button:has-text("Save")'
    );
    await expect(saveButton).toBeDisabled();
    await expect(page.locator('[data-testid="settings-save-reason"]')).toHaveText(
      "No unsaved changes"
    );
  });

  test("header is pinned and Save lives in the footer gutter", async ({ page }) => {
    await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });

    await expect(page.locator(".settings-page-header")).toBeVisible();
    await expect(page.locator(".settings-page-footer")).toBeVisible();
    const body = page.locator(".settings-page-body");
    await expect(body).toHaveCSS("overflow-y", "auto");
    const saveButton = page.locator(
      '.settings-page-footer button:has-text("Save")'
    );
    const box = await saveButton.boundingBox();
    const viewport = page.viewportSize();
    expect(box).not.toBeNull();
    expect(viewport).not.toBeNull();
    if (box && viewport) {
      // Save is fully inside the viewport (not clipped by the scrollbar edge).
      expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
    }
  });

  test("renders all settings sections", async ({ page }) => {
    await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });

    // Check all six section headings (Advanced & About starts collapsed).
    const sections = [
      "Transcription",
      "Recording & Hotkey",
      "Output",
      "Overlay",
      "History & Privacy",
      "Advanced & About",
    ];

    for (const section of sections) {
      await expect(
        page.locator(".settings-section-title", { hasText: section })
      ).toBeVisible();
    }
    await expect(page.locator('[data-setting-key="debug"]')).toHaveCount(0);
    await page.locator('[data-testid="settings-section-toggle-Advanced"]').click();
    await expect(page.locator('[data-setting-key="debug"]')).toBeVisible();
    await expect(page.locator('[data-setting-key="shortcut_bindings"]')).toHaveCount(0);
  });

  test("hotkey dropdown labels match the status bar wording", async ({ page }) => {
    await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });

    // Find the Hotkey select
    const hotkeyField = page.locator(".settings-field", {
      has: page.locator("text=Hotkey"),
    });
    const select = hotkeyField.locator("select");

    // Get all options
    const options = await select.locator("option").allTextContents();

    // Should include function keys (common to all platforms)
    expect(options).toContain("F12");
    expect(options).toContain("F8");

    // Shared display names (same wording as the status bar). Super is shown
    // as Cmd on macOS and Super elsewhere, following navigator.platform.
    const isMac = await page.evaluate(() =>
      navigator.platform.toLowerCase().includes("mac")
    );
    expect(options).toContain("Ctrl (Right)");
    expect(options).toContain("Alt (Right)");
    expect(options).toContain(isMac ? "Cmd (Right)" : "Super (Right)");
  });

  test("update check result renders as a muted status row, not a button", async ({
    page,
  }) => {
    await page.evaluate(() => {
      (window as any).__TAURI_MOCK__.setHandler("check_for_update", () => ({
        current_version: "0.3.0",
        latest_version: "0.3.0",
        update_available: false,
        release_url:
          "https://github.com/axelbaumlisto/voxis/releases/tag/v0.3.0",
      }));
    });
    await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });

    await page.locator('[data-testid="settings-section-toggle-Advanced"]').click();
    await page.getByTestId("check-for-update-button").click();
    const result = page.getByTestId("check-for-update-result");
    await expect(result).toBeVisible();
    await expect(result).toContainText("0.3.0");

    const style = await result.evaluate((el) => {
      const cs = getComputedStyle(el);
      const probe = document.createElement("span");
      probe.style.color = "var(--fg-muted)";
      document.body.appendChild(probe);
      const muted = getComputedStyle(probe).color;
      probe.remove();
      return {
        color: cs.color,
        muted,
        borderTopWidth: cs.borderTopWidth,
        borderTopStyle: cs.borderTopStyle,
      };
    });
    // Muted status row: --fg-muted text, no button-like border.
    expect(style.color).toBe(style.muted);
    expect(style.borderTopWidth).toBe("0px");
    expect(style.borderTopStyle).toBe("none");
  });
});

import { test, expect } from "@playwright/test";

test.describe("Settings Page", () => {
  test.beforeEach(async ({ page }) => {
    // Mock Tauri API before navigating
    await page.addInitScript(() => {
      // Mock Tauri plugin-os for platform detection (simulate macOS)
      (window as any).__TAURI_OS_PLUGIN_INTERNALS__ = {
        platform: "macos",
        eol: "\n",
        version: "15.0.0",
      };

      // Mock the Tauri invoke function
      (window as any).__TAURI_INTERNALS__ = {
        invoke: async (cmd: string, args?: any) => {
          switch (cmd) {
            case "get_config":
              return {
                api_key: "test-api-key",
                model: "whisper-large-v3",
                language: "auto",
                hotkey: "ctrl_r",
                auto_type: true,
                auto_enter: false,
                typing_delay: 12,
                notifications: true,
                backend: "auto",
                debug: false,
                audio_device: "default",
                history_enabled: true,
                history_days: 30,
                active_provider: "cloud",
                cloud_provider: "groq",
                local_backend: "faster-whisper",
                text_processing: true,
                paste_shortcuts: "ctrl_shift_v",
                vad: { enabled: false, threshold: 0.5 },
                overlay: {
                  enabled: true,
                  position: "bottom_right",
                  size: "medium",
                  margin: 30,
                },
                llm: {
                  enabled: false,
                  provider: "groq",
                  api_url: "",
                  api_key: "",
                  model: "llama-3.1-8b-instant",
                  prompt: "",
                },
                dictionary: {
                  path: "",
                  learning_mode: "disabled",
                  learning_threshold: 3,
                },
              };
            case "save_config":
              return undefined;
            case "list_audio_devices":
              return [{ id: "default", name: "Default Device", is_default: true }];
            case "get_llm_providers":
              return [];
            case "check_permissions":
              return [
                { name: "Microphone", status: "granted", description: "Required for audio recording" },
                { name: "Input Monitoring", status: "granted", description: "Required for global hotkey detection" },
              ];
            case "get_audio_level":
              return 0;
            case "get_visualization_themes":
              return [
                { id: "default", name: "Default", description: "Default" },
                { id: "winamp_classic", name: "Winamp Classic", description: "Fire spectrum" },
                { id: "neon", name: "Neon", description: "Neon" },
              ];
            case "local_models_list":
              return [];
            case "plugin:app|version":
              return "0.2.2";
            case "get_theme_colors":
              return {
                use_gradient: true,
                gradient_bottom: "#299400",
                gradient_middle: "#d6b521",
                gradient_top: "#ef3110",
                recording: "#ef3110",
                transcribing: "#69f0ae",
                idle: "#299400",
              };
            case "plugin:event|listen":
              return Math.floor(Math.random() * 1000000);
            case "plugin:event|unlisten":
              return null;
            case "is_first_run":
              return false;
            default:
              console.log("Unhandled invoke:", cmd);
              return undefined;
          }
        },
        transformCallback: (callback: (data: unknown) => void) => {
          return Math.floor(Math.random() * 1000000);
        },
      };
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

  test("hotkey dropdown shows platform-specific options", async ({ page }) => {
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

    // Should include modifier keys (Ctrl, Alt, Command/Win)
    expect(options.some(opt => opt.includes("Ctrl") || opt.includes("⌃"))).toBe(true);
    expect(options.some(opt => opt.includes("Alt") || opt.includes("⌥"))).toBe(true);
    // Should include super keys (Command on macOS, Win on Windows/Linux)
    expect(options.some(opt =>
      opt.includes("⌘") || opt.includes("Cmd") || opt.includes("Win")
    )).toBe(true);
  });
});

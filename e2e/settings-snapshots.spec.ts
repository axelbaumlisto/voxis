import { test, expect, type Locator, type Page } from "@playwright/test";
import {
  installSettingsMock,
  makeSettingsConfig,
  SNAPSHOT_LOCAL_MODELS,
} from "./fixtures/settingsMock";

/**
 * Settings layout-regression snapshots (EN/RU) with mocked Tauri IPC.
 *
 * The spec mounts the real React app against `e2e/fixtures/settingsMock.ts` —
 * no external Tauri binary or Linux container is required. It captures every
 * Settings section for both locales plus the key states called out in the
 * plan: Cloud vs Local provider, setup card (unconfigured), LLM collapsed vs
 * enabled, and Advanced collapsed vs expanded.
 *
 * Pixel gate:
 *   - every capture is an `expect(locator).toHaveScreenshot()` assertion
 *     compared against the committed golden PNGs in
 *     `research/ui-audit/snapshots/<platform>/<locale>/` (path configured in
 *     `playwright.config.ts`). A layout/copy/style change fails the test with
 *     a Playwright diff (expected / actual / diff) in `test-results/`.
 *   - tolerances: `maxDiffPixelRatio: 0.01`, `threshold: 0.2` (per-pixel YIQ
 *     color delta), animations disabled, caret hidden, reduced motion.
 *   - refresh baselines intentionally with `--update-snapshots` after an
 *     intended UI change; see `research/ui-audit/README.md`.
 *
 * Determinism:
 *   - fixed viewport (1280 wide) and simulated macOS OS plugin
 *   - locale seeded through localStorage before first paint
 *   - reduced motion + injected CSS disabling transitions/animations and
 *     scrollbar width differences
 *   - element-scoped screenshots exclude the Layout clock
 *   - native OS widgets/popups are NOT covered.
 */

const SECTION_TITLES: Record<"en" | "ru", string[]> = {
  en: [
    "Transcription",
    "Recording & Hotkey",
    "Output",
    "Overlay",
    "History & Privacy",
    "Advanced & About",
  ],
  ru: [
    "Транскрипция",
    "Запись и горячая клавиша",
    "Вывод",
    "Оверлей",
    "История и приватность",
    "Дополнительно и о программе",
  ],
};

const SECTION_SLUGS = [
  "transcription",
  "recording-hotkey",
  "output",
  "overlay",
  "history-privacy",
  "advanced-about",
] as const;

const SHOT_OPTIONS = {
  animations: "disabled",
  caret: "hide",
  maxDiffPixelRatio: 0.01,
  threshold: 0.2,
} as const;

const DETERMINISTIC_CSS = `
  *, *::before, *::after {
    animation: none !important;
    transition: none !important;
    caret-color: transparent !important;
  }
  ::-webkit-scrollbar { width: 0 !important; height: 0 !important; }
  html { scrollbar-width: none; }
`;

async function openSettingsBase(page: Page, locale: "en" | "ru") {
  await installSettingsMock(page, {
    locale,
    config: makeSettingsConfig(),
    models: SNAPSHOT_LOCAL_MODELS,
  });
  await page.goto("/settings");
  await expect(page.locator("text=Loading...")).toBeHidden({ timeout: 5000 });
  await expect(page.locator(".settings-page")).toBeVisible();
  await page.addStyleTag({ content: DETERMINISTIC_CSS });
  await page.evaluate(() => document.fonts.ready);
  await expect(page.locator(".settings-section")).toHaveCount(6);
  // Wait for async custom widgets to settle (theme list, crash diagnostics,
  // local-model provider bootstrap, LLM prompt list).
  await expect(
    page.locator('[data-setting-key="overlay.theme"] select option').first()
  ).toBeAttached();
  await expect(
    page.locator('[data-setting-key="llm.enabled"]')
  ).toBeVisible();
  await settle(page);
}

/** Let React effects/async IPC microtasks and one paint settle. */
async function settle(page: Page) {
  await page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
      )
  );
}

async function blurActive(page: Page) {
  await page.evaluate(
    () => (document.activeElement as HTMLElement | null)?.blur?.()
  );
  await page.mouse.move(0, 0);
}

async function assertScreenshot(
  locator: Locator,
  snapshotName: ReadonlyArray<string>
) {
  await locator.scrollIntoViewIfNeeded();
  await blurActive(locator.page());
  await settle(locator.page());
  await expect(locator).toHaveScreenshot(snapshotName, SHOT_OPTIONS);
}

async function sectionByIndex(page: Page, index: number): Promise<Locator> {
  const section = page.locator(".settings-section").nth(index);
  await expect(section).toBeVisible();
  return section;
}

async function assertNoHorizontalOverflow(page: Page) {
  const overflow = await page.evaluate(() => {
    const body = document.querySelector<HTMLElement>(".settings-page-body");
    if (!body) return { ok: false, scrollWidth: 0, clientWidth: 0 };
    return {
      ok: body.scrollWidth <= body.clientWidth + 1,
      scrollWidth: body.scrollWidth,
      clientWidth: body.clientWidth,
    };
  });
  expect(overflow.ok, JSON.stringify(overflow)).toBe(true);
}

test.describe("Settings layout snapshots (mocked IPC)", () => {
  test.use({
    viewport: { width: 1280, height: 900 },
    reducedMotion: "reduce",
    colorScheme: "dark",
  });

  for (const locale of ["en", "ru"] as const) {
    test(`captures all sections and key states (${locale.toUpperCase()})`, async ({
      page,
    }) => {
      // Array segments map to `<locale>/<file>.png` under the configured
      // snapshotPathTemplate; a single string would flatten the slash.
      const snapshotName = (file: string) => [locale, file] as const;
      await openSettingsBase(page, locale);

      // --- Baseline: all six section headings in the requested locale ---
      const headings = page.locator(".settings-section-title");
      for (let i = 0; i < SECTION_TITLES[locale].length; i++) {
        // Advanced renders a disclosure icon next to its label.
        await expect(headings.nth(i)).toContainText(SECTION_TITLES[locale][i]);
      }

      // Hotkey labels are platform-aware and localized: Cmd on macOS, Super
      // elsewhere (EN/RU).
      const isMac = await page.evaluate(() =>
        navigator.platform.toLowerCase().includes("mac")
      );
      const hotkeyLabels = await page
        .locator('[data-setting-key="hotkey"] select option')
        .allTextContents();
      const ru = locale === "ru";
      const expectedSuper = isMac
        ? (ru ? "Правый Cmd" : "Cmd (Right)")
        : (ru ? "Правый Super" : "Super (Right)");
      expect(hotkeyLabels).toContain(expectedSuper);

      // Save is visible and lives fully inside the viewport gutter (pinned
      // footer), including vertically.
      const viewport = page.viewportSize();
      expect(viewport).not.toBeNull();
      const saveButton = page.locator(".settings-page-footer button.primary");
      await expect(saveButton).toBeVisible();
      const saveBox = await saveButton.boundingBox();
      expect(saveBox).not.toBeNull();
      if (saveBox && viewport) {
        expect(saveBox.width).toBeGreaterThan(0);
        expect(saveBox.height).toBeGreaterThan(0);
        expect(saveBox.x).toBeGreaterThanOrEqual(0);
        expect(saveBox.y).toBeGreaterThanOrEqual(0);
        expect(saveBox.x + saveBox.width).toBeLessThanOrEqual(viewport.width);
        expect(saveBox.y + saveBox.height).toBeLessThanOrEqual(viewport.height);
      }

      // Full-page state at the desktop viewport: Advanced collapsed by default.
      await expect(page.locator('[data-setting-key="debug"]')).toHaveCount(0);
      await assertScreenshot(
        page.locator(".settings-page"),
        snapshotName("settings-page-collapsed-advanced.png")
      );

      // Tall viewport so no section is clipped by the Settings scroll container
      // and every section element can be captured in full.
      await page.setViewportSize({ width: 1280, height: 2400 });
      await settle(page);
      await assertNoHorizontalOverflow(page);

      // --- All 6 sections (configured Cloud baseline, LLM collapsed) ---
      for (let i = 0; i < SECTION_SLUGS.length; i++) {
        const section = await sectionByIndex(page, i);
        if (SECTION_SLUGS[i] === "advanced-about") {
          // Expand Advanced for its section capture; the full-page shot above
          // already records the collapsed state.
          await page.getByTestId("settings-section-toggle-Advanced").click();
          await expect(page.locator('[data-setting-key="debug"]')).toBeVisible();
          await settle(page);
        }
        await assertScreenshot(
          section,
          snapshotName(`section-${SECTION_SLUGS[i]}.png`)
        );
      }

      // --- Output with LLM post-processing enabled (expanded card) ---
      const outputSection = await sectionByIndex(page, 2);
      await outputSection
        .locator('[data-setting-key="llm.enabled"] label.settings-field-switch')
        .click();
      await expect(
        outputSection.locator('[data-testid="llm-post-processing-card"]')
      ).toBeVisible();
      await expect(
        outputSection.locator('[data-setting-key="llm.provider"]')
      ).toBeVisible();
      await expect(
        outputSection.locator('[data-setting-key="llm.api_key"]')
      ).toBeVisible();
      await expect(
        outputSection.locator('[data-setting-key="llm.prompts"]')
      ).toBeVisible();
      await settle(page);
      await assertScreenshot(
        outputSection,
        snapshotName("section-output-llm-enabled.png")
      );

      // --- Transcription with Local provider selected (local panel visible) ---
      const transcriptionSection = await sectionByIndex(page, 0);
      await page.getByTestId("local-models-mode-local").click();
      await expect(page.getByTestId("local-models-mode-local")).toHaveAttribute(
        "aria-pressed",
        "true"
      );
      await expect(page.getByTestId("local-models-list")).toBeVisible();
      await expect(
        page.getByTestId("local-model-whisper-large-v3-turbo")
      ).toBeVisible();
      await expect(
        page.locator('[data-setting-key="api_key"]')
      ).toHaveCount(0);
      await settle(page);
      await assertScreenshot(
        transcriptionSection,
        snapshotName("section-transcription-local.png")
      );

      // --- Transcription unconfigured: Cloud + empty API key -> setup card ---
      await page.getByTestId("local-models-mode-cloud").click();
      await expect(
        page.locator('[data-setting-key="api_key"] input')
      ).toBeVisible();
      await page.locator('[data-setting-key="api_key"] input').fill("");
      await expect(page.getByTestId("settings-setup-card")).toBeVisible();
      await settle(page);
      await assertScreenshot(
        transcriptionSection,
        snapshotName("section-transcription-unconfigured.png")
      );
    });
  }
});

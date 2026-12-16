/**
 * Axiomatic E2E for the overlay (ThemeHost) on macOS:
 *
 *   1. Idle overlay window is hidden (no on-screen overlay window).
 *   2. AltGr keypress is captured by the orchestrator (log probe).
 *   3. Recording reveals the overlay window (state surface with text/icon) and
 *      the window is hidden again once the pipeline returns to idle.
 *
 * macOS-only — overlay window tuning is AppKit specific.
 */
import { test, expect } from "@playwright/test";
import { mkdir } from "node:fs/promises";
import { getVoicePid } from "./helpers/voiceApp";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
const execFileAsync = promisify(execFile);
import { captureFullScreenPillCrop } from "./helpers/captureScreen";
import { ensureQuartzAvailable, pressAltGr } from "./helpers/keyboard";
import { readFileSync } from "node:fs";

/** On-screen overlay window only (hidden idle window is not returned). */
async function findOnscreenOverlayWindow(pid: string): Promise<{
  id: number;
  x: number;
  y: number;
  width: number;
  height: number;
} | null> {
  const swiftScript = [
    "import Foundation",
    "import CoreGraphics",
    `let target = Int32(${pid})`,
    "let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []",
    "for w in windows {",
    "  let owner = w[kCGWindowOwnerPID as String] as? Int ?? -1",
    "  if Int32(owner) != target { continue }",
    '  let title = w[kCGWindowName as String] as? String ?? ""',
    '  if title != "Recording Overlay" { continue }',
    '  if let b = w[kCGWindowBounds as String] as? [String: Any] {',
    "    let id = w[kCGWindowNumber as String] as? Int ?? -1",
    '    let x = b["X"] as? Double ?? 0',
    '    let y = b["Y"] as? Double ?? 0',
    '    let ww = b["Width"] as? Double ?? 0',
    '    let hh = b["Height"] as? Double ?? 0',
    '    print("\(id),\(x),\(y),\(ww),\(hh)")',
    "    exit(0)",
    "  }",
    "}",
  ].join("\n");
  const { stdout } = await execFileAsync("swift", ["-e", swiftScript]).catch(
    () => ({ stdout: "" }),
  );
  const line = stdout.trim();
  if (!line) return null;
  const [id, x, y, ww, hh] = line.split(",").map(Number);
  return { id, x, y, width: ww, height: hh };
}


// eslint-disable-next-line playwright/no-skipped-test
test.skip(process.platform !== "darwin", "Overlay tuning is macOS-only");

const SHOTS_DIR = "test-results/overlay-pill";

// Mark as serial AND request 2 retries: AltGr injection via Quartz can be
// swallowed by macOS when other tests are also using accessibility APIs.
test.describe.configure({ mode: "serial", retries: 2 });

test.describe("Overlay window (ThemeHost) -- pixel-level axioms", () => {
  let pid: string;

  test.beforeAll(async () => {
    test.setTimeout(120_000);
    await mkdir(SHOTS_DIR, { recursive: true });
    await ensureQuartzAvailable();
    // Voice app must already be running — we don't manage its lifecycle here
    // because that conflicts with Playwright's own dev server.
    const found = await getVoicePid();
    if (!found) {
      throw new Error(
        "voice app is not running; start it manually:\n  cd /path/to/soup && bun run tauri dev",
      );
    }
    pid = found;
  });

  test("overlay window is hidden at idle", async () => {
    // Idle hides the real OS window (not only the Idle state event), so no
    // overlay window may be on screen after Setup: complete.
    const win = await findOnscreenOverlayWindow(pid);
    expect(win, "overlay window must be hidden at idle").toBeNull();
  });

  test("AltGr keypress is observed by the orchestrator", async () => {
    // Find most recent voice/tauri log.
    const { stdout: logPathOut } = await execFileAsync("bash", [
      "-c",
      "ls -t /tmp/tauri-*.log 2>/dev/null | head -1",
    ]);
    const logPath = logPathOut.trim();
    expect(logPath, "tauri dev log must exist under /tmp").not.toBe("");

    // Retry up to 3 times to absorb timing flake: rdev/orchestrator can
    // be momentarily busy (e.g. finishing a previous transcription cycle).
    const pattern =
      /on_hotkey_pressed: enter|Hotkey pressed: AltGr|stage now Recording|emit overlay state -> Recording/;
    let after = "";
    for (let attempt = 0; attempt < 3; attempt += 1) {
      const beforeSize = readFileSync(logPath).length;
      await pressAltGr(1500);
      await new Promise((r) => setTimeout(r, 1000));
      after = readFileSync(logPath, "utf8").slice(beforeSize);
      if (pattern.test(after)) break;
      await new Promise((r) => setTimeout(r, 1500));
    }
    expect(
      after,
      `orchestrator did not log a press after 3 attempts; last tail:\n${after.slice(-2000)}`,
    ).toMatch(pattern);
  });

  test("recording reveals the overlay window; idle hides it again", async () => {
    // Wait for orchestrator to settle into hidden Idle after any prior tests.
    await new Promise((r) => setTimeout(r, 2500));
    expect(await findOnscreenOverlayWindow(pid)).toBeNull();

    // Hold longer than the debounce threshold so recording actually starts
    // (default 300 ms; we hold 2500 ms). Retry to absorb timing flakes.
    let win: Awaited<ReturnType<typeof findOnscreenOverlayWindow>> = null;
    let recPath = `${SHOTS_DIR}/recording.png`;
    for (let attempt = 0; attempt < 3 && !win; attempt += 1) {
      const altGr = pressAltGr(2500);
      await new Promise((r) => setTimeout(r, 1000));
      for (let poll = 0; poll < 10 && !win; poll += 1) {
        win = await findOnscreenOverlayWindow(pid);
        if (!win) await new Promise((r) => setTimeout(r, 200));
      }
      if (win) {
        const snap = await captureFullScreenPillCrop(
          win,
          `${SHOTS_DIR}/recording-attempt-${attempt}.png`,
        );
        recPath = snap.cropPath;
      }
      await altGr;
      if (win) break;
      await new Promise((r) => setTimeout(r, 1500));
    }

    expect(win, "recording must reveal the overlay window").not.toBeNull();
    expect(recPath).toContain("recording");

    // Pipeline finishes → Idle → the OS window hides again.
    await expect
      .poll(() => findOnscreenOverlayWindow(pid), {
        timeout: 20_000,
        intervals: [500, 1000],
      })
      .toBeNull();
  });
});

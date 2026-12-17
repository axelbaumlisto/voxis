import { useEffect, useMemo } from "react";
import { useNavigate } from "react-router-dom";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { handleShortcut, ShortcutContext } from "../lib/keyboardShortcuts";
import { runGuardedSettingsNavigation } from "./useUnsavedChangesGuard";

/**
 * Hook for handling keyboard shortcuts in the layout.
 * SRP: Extracts keyboard handling logic from Layout component.
 *
 * @param lastTranscription - The last transcription text for copy shortcut
 */
export function useKeyboardShortcuts(lastTranscription: string | null): void {
  const navigate = useNavigate();

  // Shortcut context for keyboard handler
  const shortcutContext: ShortcutContext = useMemo(() => {
    // Navigation shortcuts go through the mounted Settings unsaved-changes
    // guard: when Settings is dirty they open the confirm dialog instead of
    // navigating away and discarding edits.
    const guardedNavigate = ((...args: Parameters<ShortcutContext["navigate"]>) => {
      runGuardedSettingsNavigation(() => navigate(...args));
    }) as ShortcutContext["navigate"];
    return {
      navigate: guardedNavigate,
      lastTranscription,
      // Both Esc and the window X flow through CloseRequested so the Rust
      // close contract decides hide-to-tray vs quit (and runs the dirty guard).
      hideWindow: () => getCurrentWindow().close(),
    };
  }, [navigate, lastTranscription]);

  // Keyboard shortcuts using registry (OCP)
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      handleShortcut(e, shortcutContext);
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [shortcutContext]);
}

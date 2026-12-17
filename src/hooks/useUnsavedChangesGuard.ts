import { useState, useCallback, useEffect, useRef } from "react";

/**
 * Module-level registration of the mounted Settings unsaved-changes guard so
 * non-anchor navigation (keyboard shortcuts in Layout) can route through the
 * same confirm dialog. One Settings page is mounted at a time.
 */
interface SettingsLeaveGuardRegistration {
  isDirty: () => boolean;
  isConfirmOpen: () => boolean;
  requestLeave: (proceed: () => void) => void;
}

let activeSettingsLeaveGuard: SettingsLeaveGuardRegistration | null = null;

/**
 * Run a navigation action through the mounted Settings unsaved-changes guard.
 *
 * - No Settings guard mounted / clean Settings: run `proceed` immediately.
 * - Dirty Settings: show the in-page confirm dialog instead of discarding.
 * - Confirm dialog already open: ignore further navigation shortcuts so they
 *   cannot silently replace the pending destination.
 */
export function runGuardedSettingsNavigation(proceed: () => void): void {
  const guard = activeSettingsLeaveGuard;
  if (!guard) {
    proceed();
    return;
  }
  if (guard.isConfirmOpen()) return;
  if (!guard.isDirty()) {
    proceed();
    return;
  }
  guard.requestLeave(proceed);
}

/** API for the in-page unsaved-changes confirmation (used by SettingsPage and T9). */
export interface UnsavedChangesGuard {
  /** True while the in-page confirmation dialog should be shown. */
  isConfirmOpen: boolean;
  /**
   * Run `proceed` immediately when clean, otherwise show the in-page confirm
   * dialog and run `proceed` only after the user confirms discarding changes.
   */
  requestLeave: (proceed: () => void) => void;
  /** Discard unsaved changes and run the pending leave action. */
  confirmLeave: () => void;
  /** Keep editing; drop the pending leave action. */
  cancelLeave: () => void;
}

/**
 * Unsaved-changes guard for Settings.
 *
 * Returns an in-page confirmation API (no native dialog) and installs
 * lightweight browser-level guards while `dirty` is true:
 * - `beforeunload` for window close/reload (native browser prompt only)
 * - capture-phase `click` on in-app links (React Router NavLinks)
 * - capture-phase `Escape` outside inputs/dialogs, aligned with
 *   `keyboardShortcuts.ts` (which skips only input/textarea, so select/button/
 *   contenteditable must also be guarded)
 *
 * Popstate interception is intentionally not attempted: the app runs on
 * `<BrowserRouter>` (data-router blockers need `createBrowserRouter`), and by
 * the time `popstate` fires the router has already navigated. Link clicks and
 * the hook API are the guarded paths.
 */
export function useUnsavedChangesGuard(dirty: boolean): UnsavedChangesGuard {
  const [isConfirmOpen, setIsConfirmOpen] = useState(false);
  const pendingActionRef = useRef<(() => void) | null>(null);
  const allowNextRef = useRef(false);
  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;
  const confirmOpenRef = useRef(isConfirmOpen);
  confirmOpenRef.current = isConfirmOpen;

  const cancelLeave = useCallback(() => {
    pendingActionRef.current = null;
    setIsConfirmOpen(false);
  }, []);

  const requestLeave = useCallback((proceed: () => void) => {
    if (!dirtyRef.current) {
      proceed();
      return;
    }
    pendingActionRef.current = proceed;
    setIsConfirmOpen(true);
  }, []);

  const confirmLeave = useCallback(() => {
    const action = pendingActionRef.current;
    pendingActionRef.current = null;
    setIsConfirmOpen(false);
    if (!action) return;
    allowNextRef.current = true;
    try {
      action();
    } finally {
      allowNextRef.current = false;
    }
  }, []);

  // Register this guard for programmatic (shortcut) navigation while mounted.
  useEffect(() => {
    const registration: SettingsLeaveGuardRegistration = {
      isDirty: () => dirtyRef.current,
      isConfirmOpen: () => confirmOpenRef.current,
      requestLeave,
    };
    activeSettingsLeaveGuard = registration;
    return () => {
      if (activeSettingsLeaveGuard === registration) {
        activeSettingsLeaveGuard = null;
      }
    };
  }, [requestLeave]);

  useEffect(() => {
    if (!dirty) return;

    const handleBeforeUnload = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = "";
    };

    const handleClick = (e: MouseEvent) => {
      if (allowNextRef.current) return;
      const target = e.target as Element | null;
      const anchor = target?.closest?.("a[href]") as HTMLAnchorElement | null;
      if (!anchor) return;
      const href = anchor.getAttribute("href");
      if (!href || href.startsWith("#") || anchor.target === "_blank") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      requestLeave(() => anchor.click());
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (allowNextRef.current) return;
      if (e.key !== "Escape" || e.defaultPrevented) return;
      if (isConfirmOpen) {
        e.preventDefault();
        e.stopImmediatePropagation();
        cancelLeave();
        return;
      }
      // A modal opened on top of Settings (e.g. the prompt manager) owns
      // Escape: let its own handler close it first instead of stacking the
      // page-level unsaved-changes dialog over it. Check the DOM, not just
      // the event target — focus may be outside the modal subtree.
      if (document.querySelector("[role='dialog'], .modal-overlay")) {
        return;
      }
      const target = e.target as Element | null;
      if (
        target?.closest?.("input, textarea, [role='dialog'], .modal-overlay")
      ) {
        return;
      }
      e.preventDefault();
      e.stopImmediatePropagation();
      requestLeave(() => {
        // Replay Escape so Layout's hide shortcut runs after confirmation.
        window.dispatchEvent(
          new KeyboardEvent("keydown", {
            key: "Escape",
            code: "Escape",
            bubbles: true,
            cancelable: true,
          })
        );
      });
    };

    document.addEventListener("click", handleClick, true);
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("beforeunload", handleBeforeUnload);
    return () => {
      document.removeEventListener("click", handleClick, true);
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("beforeunload", handleBeforeUnload);
    };
  }, [dirty, isConfirmOpen, requestLeave, cancelLeave]);

  return { isConfirmOpen, requestLeave, confirmLeave, cancelLeave };
}

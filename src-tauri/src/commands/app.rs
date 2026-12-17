//! App lifecycle commands.

use tauri::AppHandle;

/// Quit Voxis completely (writes the clean-shutdown marker and exits).
/// Wired to the in-app Advanced/About Quit action; reuses the same helper as
/// the tray Quit item and the no-tray close path (DRY).
#[tauri::command]
#[specta::specta]
pub fn quit_app(app: AppHandle) {
    crate::setup::quit_app(&app);
}

/// Whether a system tray icon is actually available in this run.
///
/// True when setup built a hosted tray icon, false when it was skipped
/// (e.g. no StatusNotifier/AppIndicator host on Linux). The frontend uses it
/// to label the Escape shortcut truthfully — "Hide" with a tray, "Quit"
/// without one (same contract as the Rust close handler).
#[tauri::command]
#[specta::specta]
pub fn is_tray_available(app: AppHandle) -> bool {
    crate::tray::tray_available(&app)
}

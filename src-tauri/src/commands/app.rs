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

use std::sync::Arc;

use crate::orchestrator::Orchestrator;

/// Single-flight gate shared by the startup and window-focus init paths.
///
/// Both paths spawn independently (startup in `setup`, focus in
/// `handle_window_event`); a caller that sees the overlay already running must
/// skip so we never ask for a second `create_overlay` / webview build. The
/// actual check-and-create is additionally serialized inside
/// `OverlayManager::ensure_init` (`init_lock`).
fn should_init_overlay(overlay_enabled: bool, overlay_running: bool) -> bool {
    overlay_enabled && !overlay_running
}

pub(super) fn init_overlay_on_startup(orchestrator: &Arc<Orchestrator>) {
    let config = orchestrator.load_config();
    if config.overlay.enabled {
        let orch = Arc::clone(orchestrator);
        tauri::async_runtime::spawn(async move {
            if !should_init_overlay(config.overlay.enabled, orch.is_overlay_running().await) {
                return;
            }
            tracing::info!("Initializing overlay at startup");
            orch.init_overlay(&config).await;
        });
    }
}

pub(super) fn init_overlay_on_window_focus(orchestrator: Arc<Orchestrator>) {
    let config = orchestrator.load_config();
    if config.overlay.enabled {
        tauri::async_runtime::spawn(async move {
            if !should_init_overlay(config.overlay.enabled, orchestrator.is_overlay_running().await) {
                return;
            }
            tracing::info!("Initializing native overlay (window focused)");
            orchestrator.init_overlay(&config).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::should_init_overlay;

    #[test]
    fn test_overlay_single_flight_guard_skips_running_overlay() {
        // Startup and window-focus races: the second caller sees the overlay
        // already running and skips the duplicate init.
        assert!(!should_init_overlay(true, true));
    }

    #[test]
    fn test_overlay_single_flight_guard_allows_first_init_only() {
        // First caller (nothing running yet) proceeds; disabled or already
        // running never initializes.
        assert!(should_init_overlay(true, false));
        assert!(!should_init_overlay(false, false));
        assert!(!should_init_overlay(false, true));
    }
}

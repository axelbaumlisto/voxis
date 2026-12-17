//! System tray icon and menu.
//!
//! Provides quick access to recording, settings, and app control.
//!
//! Locale contract: the tray menu is localized EN/RU and rebuilt in place on
//! `ui-language-changed` events (stable tray id `main`, the handle is kept in
//! managed [`TrayState`]). The active UI language is persisted in
//! `<config>/ui-locale` so the menu is localized at the next launch before the
//! webview mounts.
//!
//! Availability contract: on Linux the tray only works when a StatusNotifier
//! host (KDE/AppIndicator watcher) owns the session-bus name. Without one the
//! tray is skipped quietly (no libappindicator stderr spam) and
//! [`tray_available`] reports `false`, which makes close/Esc quit instead of
//! hiding to nowhere.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use arboard::Clipboard;
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Emitter, Manager,
};

use crate::storage::{self, AppPaths, StorageFactory};
#[cfg(debug_assertions)]
use crate::OrchestratorState;
#[cfg(debug_assertions)]
use std::sync::Arc;

/// Stable tray id so the icon can be looked up/updated instead of leaked.
pub const TRAY_ID: &str = "main";

const LOCALE_FILE: &str = "ui-locale";
const HINT_MARKER_FILE: &str = "tray-hint-shown";

/// UI language used for tray labels/tooltips/notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiLocale {
    En,
    Ru,
}

impl UiLocale {
    /// Resolve a BCP-47-ish tag ("ru", "ru-RU", "en-US", ...) to a supported locale.
    pub fn parse(tag: &str) -> Self {
        if tag.trim().to_ascii_lowercase().starts_with("ru") {
            Self::Ru
        } else {
            Self::En
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ru => "ru",
        }
    }

    pub fn strings(self) -> TrayStrings {
        match self {
            Self::En => TrayStrings {
                tooltip: "Voxis — voice dictation",
                show: "Show Voxis",
                copy_last: "Copy Last Message",
                postprocess: "Post-processing",
                demo: "Demo Overlay",
                quit: "Quit Voxis",
                hint_title: "Voxis",
                hint_body: "Voxis is still running in the tray. Use the tray icon to reopen the window or quit.",
            },
            Self::Ru => TrayStrings {
                tooltip: "Voxis — голосовой ввод",
                show: "Показать Voxis",
                copy_last: "Копировать последнее сообщение",
                postprocess: "Постобработка",
                demo: "Демо оверлея",
                quit: "Выйти из Voxis",
                hint_title: "Voxis",
                hint_body: "Voxis всё ещё работает в трее. Через значок в трее можно снова открыть окно или выйти.",
            },
        }
    }
}

/// Localized tray strings (one place per locale; DRY).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayStrings {
    pub tooltip: &'static str,
    pub show: &'static str,
    pub copy_last: &'static str,
    pub postprocess: &'static str,
    pub demo: &'static str,
    pub quit: &'static str,
    pub hint_title: &'static str,
    pub hint_body: &'static str,
}

/// Managed tray state: the stable handle plus the current locale.
pub struct TrayState {
    available: bool,
    tray: Option<TrayIcon>,
    locale: Mutex<UiLocale>,
}

impl TrayState {
    fn unavailable(locale: UiLocale) -> Self {
        Self {
            available: false,
            tray: None,
            locale: Mutex::new(locale),
        }
    }

    fn available(tray: TrayIcon, locale: UiLocale) -> Self {
        Self {
            available: true,
            tray: Some(tray),
            locale: Mutex::new(locale),
        }
    }

    fn locale(&self) -> UiLocale {
        *self.locale.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Whether a tray icon is actually usable in this run (built and hosted).
pub fn tray_available(app: &AppHandle) -> bool {
    app.try_state::<TrayState>()
        .map(|state| state.available)
        .unwrap_or(false)
}

/// Persisted UI locale file helper.
fn locale_path(config_dir: &Path) -> PathBuf {
    config_dir.join(LOCALE_FILE)
}

/// Read the persisted UI locale, defaulting to English.
pub fn read_persisted_locale(config_dir: &Path) -> UiLocale {
    std::fs::read_to_string(locale_path(config_dir))
        .map(|raw| UiLocale::parse(&raw))
        .unwrap_or(UiLocale::En)
}

/// Persist the selected UI locale for the next launch.
pub fn persist_locale(config_dir: &Path, locale: UiLocale) -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir)?;
    std::fs::write(locale_path(config_dir), locale.code())
}

/// True when the one-time "still running in the tray" hint has not been shown.
fn tray_hint_pending(config_dir: &Path) -> bool {
    !config_dir.join(HINT_MARKER_FILE).exists()
}

fn mark_tray_hint_shown(config_dir: &Path) {
    let _ = std::fs::create_dir_all(config_dir);
    let _ = std::fs::write(config_dir.join(HINT_MARKER_FILE), "1");
}

#[cfg(any(target_os = "linux", test))]
fn watcher_names() -> [&'static str; 2] {
    [
        "org.kde.StatusNotifierWatcher",
        "org.freedesktop.StatusNotifierWatcher",
    ]
}

/// Pure StatusNotifier host probe core (unit-testable without a session bus).
#[cfg(any(target_os = "linux", test))]
fn tray_host_available_with(mut has_owner: impl FnMut(&str) -> bool) -> bool {
    watcher_names().iter().any(|name| has_owner(name))
}

/// Whether the platform can actually display a tray icon.
///
/// macOS/Windows always have a native tray. Linux needs a StatusNotifier /
/// AppIndicator watcher on the session D-Bus; libappindicator silently creates
/// an invisible item without one, so we probe the well-known bus names first.
#[cfg(target_os = "linux")]
pub fn tray_host_available() -> bool {
    use dbus::blocking::Connection;
    use std::time::Duration;

    let Ok(conn) = Connection::new_session() else {
        return false;
    };
    let proxy = conn.with_proxy(
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        Duration::from_millis(500),
    );
    tray_host_available_with(|name| {
        let reply: Result<(bool,), dbus::Error> =
            proxy.method_call("org.freedesktop.DBus", "NameHasOwner", (name,));
        reply.map(|(has_owner,)| has_owner).unwrap_or(false)
    })
}

#[cfg(not(target_os = "linux"))]
pub fn tray_host_available() -> bool {
    true
}

/// Setup the system tray icon and menu.
pub fn setup_tray(app: &App, paths: &AppPaths) -> Result<(), Box<dyn std::error::Error>> {
    let locale = read_persisted_locale(paths.config_dir());

    if !tray_host_available() {
        // No StatusNotifier/AppIndicator host: skip building the icon entirely
        // (no libappindicator stderr spam) and record unavailability so the
        // close/Esc contract quits instead of hiding the window into nowhere.
        tracing::info!(
            "system tray unavailable (no StatusNotifier/AppIndicator host); close/Esc will quit"
        );
        app.manage(TrayState::unavailable(locale));
        return Ok(());
    }

    // Load initial config/history state.
    let factory = StorageFactory::new(paths.clone());
    let config = factory.config().load().unwrap_or_default();
    let has_history = factory
        .history()
        .load(Some(1))
        .map(|entries| !entries.is_empty())
        .unwrap_or(false);

    let strings = locale.strings();
    let menu = build_menu(app, strings, config.llm.enabled, has_history)?;
    let icon = load_tray_icon()?;

    let tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .menu(&menu)
        .tooltip(strings.tooltip)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| handle_menu_event(app, event.id.as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::setup::show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    app.manage(TrayState::available(tray, locale));
    tracing::debug!("system tray ready (locale={})", locale.code());
    Ok(())
}

/// Build the localized tray menu. `copy_last` is disabled when there is no
/// last message yet; `toggle_postprocess` mirrors `llm.enabled`.
fn build_menu<M: Manager<tauri::Wry>>(
    manager: &M,
    strings: TrayStrings,
    llm_enabled: bool,
    has_history: bool,
) -> Result<Menu<tauri::Wry>, Box<dyn std::error::Error>> {
    let show_item = MenuItem::with_id(manager, "show", strings.show, true, None::<&str>)?;

    let copy_last_item = MenuItem::with_id(
        manager,
        "copy_last",
        strings.copy_last,
        has_history,
        None::<&str>,
    )?;

    let postprocess_item = CheckMenuItem::with_id(
        manager,
        "toggle_postprocess",
        strings.postprocess,
        true,
        llm_enabled,
        None::<&str>,
    )?;

    let separator = PredefinedMenuItem::separator(manager)?;

    #[cfg(debug_assertions)]
    let demo_item = MenuItem::with_id(manager, "demo", strings.demo, true, None::<&str>)?;

    let quit_item = MenuItem::with_id(manager, "quit", strings.quit, true, None::<&str>)?;

    #[cfg(debug_assertions)]
    let menu = Menu::with_items(
        manager,
        &[
            &show_item,
            &separator,
            &copy_last_item,
            &postprocess_item,
            &separator,
            &demo_item,
            &separator,
            &quit_item,
        ],
    )?;

    #[cfg(not(debug_assertions))]
    let menu = Menu::with_items(
        manager,
        &[
            &show_item,
            &separator,
            &copy_last_item,
            &postprocess_item,
            &separator,
            &quit_item,
        ],
    )?;

    Ok(menu)
}

/// Rebuild the tray menu/tooltip in place from the persisted config + history.
/// Safe to call when the tray is unavailable (no-op).
pub fn refresh_menu(app: &AppHandle) {
    let Some(state) = app.try_state::<TrayState>() else {
        return;
    };
    let Some(tray) = state.tray.clone() else {
        return;
    };
    let locale = state.locale();

    let factory = storage::get_storage_factory(app);
    let config = factory
        .as_ref()
        .and_then(|f| f.config().load().ok())
        .unwrap_or_default();
    let has_history = factory
        .as_ref()
        .and_then(|f| f.history().load(Some(1)).ok())
        .map(|entries| !entries.is_empty())
        .unwrap_or(false);

    let strings = locale.strings();
    match build_menu(app, strings, config.llm.enabled, has_history) {
        Ok(menu) => {
            if let Err(e) = tray.set_menu(Some(menu)) {
                tracing::warn!("failed to rebuild tray menu: {e}");
            }
            let _ = tray.set_tooltip(Some(strings.tooltip));
        }
        Err(e) => tracing::warn!("failed to build tray menu: {e}"),
    }
}

/// Apply a UI language change: persist it and rebuild the localized menu.
pub fn apply_locale(app: &AppHandle, tag: &str) {
    let locale = UiLocale::parse(tag);
    if let Some(paths) = storage::get_app_paths(app) {
        if let Err(e) = persist_locale(paths.config_dir(), locale) {
            tracing::warn!("failed to persist UI locale: {e}");
        }
    }
    if let Some(state) = app.try_state::<TrayState>() {
        if let Ok(mut current) = state.locale.lock() {
            *current = locale;
        }
    }
    refresh_menu(app);
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        "show" => crate::setup::show_main_window(app),
        "copy_last" => copy_last_message(app),
        "toggle_postprocess" => toggle_postprocess(app),
        // Dirty Settings runs the same unsaved-guard handshake before quitting.
        "quit" => crate::setup::request_quit(app),
        #[cfg(debug_assertions)]
        "demo" => {
            if let Some(state) = app.try_state::<OrchestratorState>() {
                let orch = Arc::clone(&state.orchestrator);
                tauri::async_runtime::spawn(async move {
                    orch.run_demo().await;
                });
            }
        }
        _ => {}
    }
}

fn copy_last_message(app: &AppHandle) {
    if let Some(factory) = storage::get_storage_factory(app) {
        match factory.history().load(Some(1)) {
            Ok(entries) if !entries.is_empty() => {
                let text = entries[0].text.clone();
                // Spawn thread to avoid blocking UI
                std::thread::spawn(move || {
                    crate::diagnostics::fatal::install_thread_altstack_best_effort();
                    if let Ok(mut clipboard) = Clipboard::new() {
                        #[cfg(target_os = "linux")]
                        {
                            use arboard::SetExtLinux;
                            use std::time::{Duration, Instant};
                            // Wait up to 2 seconds for clipboard manager to take ownership
                            let deadline = Instant::now() + Duration::from_secs(2);
                            match clipboard.set().wait_until(deadline).text(text) {
                                Ok(_) => {
                                    tracing::info!("Copied last message to clipboard")
                                }
                                Err(e) => tracing::error!("Clipboard error: {}", e),
                            }
                        }
                        #[cfg(not(target_os = "linux"))]
                        {
                            // macOS/Windows: clipboard is global, no wait needed
                            match clipboard.set_text(&text) {
                                Ok(_) => {
                                    tracing::info!("Copied last message to clipboard")
                                }
                                Err(e) => tracing::error!("Clipboard error: {}", e),
                            }
                        }
                    }
                });
            }
            _ => tracing::warn!("No history entries to copy"),
        }
    }
}

/// Flip and persist `llm.enabled`; returns the new value.
fn toggle_llm_enabled(factory: &StorageFactory) -> Result<bool, Box<dyn std::error::Error>> {
    let mut config = factory.config().load()?;
    config.llm.enabled = !config.llm.enabled;
    factory.config().save(&config)?;
    Ok(config.llm.enabled)
}

fn toggle_postprocess(app: &AppHandle) {
    let Some(factory) = storage::get_storage_factory(app) else {
        return;
    };
    match toggle_llm_enabled(&factory) {
        Ok(enabled) => {
            tracing::info!("Post-processing: {}", enabled);
            // Sync any mounted Settings UI + runtime listeners. The
            // `config-changed` listener in setup/window.rs rebuilds the tray
            // menu check state once (no duplicate refresh here).
            let _ = app.emit(crate::setup::events::LLM_ENABLED_CHANGED, enabled);
            let _ = app.emit("config-changed", ());
        }
        Err(e) => tracing::warn!("failed to toggle post-processing: {e}"),
    }
}

/// Show the one-time "still running in the tray" notification (localized).
pub fn maybe_show_tray_hint(app: &AppHandle) {
    let Some(paths) = storage::get_app_paths(app) else {
        return;
    };
    if !tray_hint_pending(paths.config_dir()) {
        return;
    }
    let locale = app
        .try_state::<TrayState>()
        .map(|state| state.locale())
        .unwrap_or_else(|| read_persisted_locale(paths.config_dir()));
    let strings = locale.strings();

    use tauri_plugin_notification::NotificationExt;
    match app
        .notification()
        .builder()
        .title(strings.hint_title)
        .body(strings.hint_body)
        .show()
    {
        Ok(()) => tracing::debug!("tray hint notification shown"),
        Err(e) => tracing::debug!("tray hint notification unavailable: {e}"),
    }
    // Mark after the attempt so the hint stays one-time even when the desktop
    // notification service is absent (best-effort, never repeated log spam).
    mark_tray_hint_shown(paths.config_dir());
}

/// Load the tray icon from PNG bytes.
fn load_tray_icon() -> Result<Image<'static>, Box<dyn std::error::Error>> {
    // Include the 32x32 icon as raw PNG
    let png_data = include_bytes!("../../icons/32x32.png");
    load_icon_from_png(png_data)
}

/// Load an icon from PNG bytes.
/// Extracted for testability (SRP).
fn load_icon_from_png(png_data: &[u8]) -> Result<Image<'static>, Box<dyn std::error::Error>> {
    // Decode PNG to RGBA
    let decoder = png::Decoder::new(std::io::Cursor::new(png_data));
    let mut reader = decoder.read_info()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf)?;

    // Create image from RGBA data
    let image = Image::new_owned(buf, info.width, info.height);
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::test_utils::create_temp_paths;

    #[test]
    fn test_load_tray_icon_valid() {
        // Load the actual embedded icon
        let result = load_tray_icon();
        assert!(
            result.is_ok(),
            "Should load embedded icon: {:?}",
            result.err()
        );
    }

    #[test]
    fn test_load_tray_icon_dimensions() {
        // Load and verify dimensions
        let icon = load_tray_icon().unwrap();
        // Image should have width and height
        assert!(icon.width() > 0, "Icon width should be > 0");
        assert!(icon.height() > 0, "Icon height should be > 0");
    }

    #[test]
    fn test_load_icon_from_png_invalid_data() {
        // Invalid PNG data should fail
        let invalid_data = b"not a valid png file";
        let result = load_icon_from_png(invalid_data);
        assert!(result.is_err(), "Should fail with invalid PNG data");
    }

    #[test]
    fn test_load_icon_from_png_empty_data() {
        // Empty data should fail
        let empty_data: &[u8] = &[];
        let result = load_icon_from_png(empty_data);
        assert!(result.is_err(), "Should fail with empty data");
    }

    #[test]
    fn test_tray_no_host_detection_is_safe() {
        assert!(!tray_host_available_with(|_| false));
        assert!(tray_host_available_with(|name| name == "org.kde.StatusNotifierWatcher"));
        assert!(
            tray_host_available_with(|name| name == "org.freedesktop.StatusNotifierWatcher")
        );
        // Must not panic when no session bus is available.
        let _ = tray_host_available();
    }

    #[test]
    fn test_tray_locale_parsing_and_localized_strings() {
        assert_eq!(UiLocale::parse("en"), UiLocale::En);
        assert_eq!(UiLocale::parse("en-US"), UiLocale::En);
        assert_eq!(UiLocale::parse("ru"), UiLocale::Ru);
        assert_eq!(UiLocale::parse("ru-RU"), UiLocale::Ru);
        assert_eq!(UiLocale::parse(""), UiLocale::En);

        let en = UiLocale::En.strings();
        let ru = UiLocale::Ru.strings();
        assert_ne!(en.show, ru.show);
        assert_ne!(en.copy_last, ru.copy_last);
        assert_ne!(en.postprocess, ru.postprocess);
        assert_ne!(en.quit, ru.quit);
        assert_ne!(en.hint_body, ru.hint_body);
        assert!(ru.show.contains("Voxis"));
        assert!(ru.hint_body.contains("трее"));
        // All visible labels are non-empty in both locales.
        for s in [en, ru] {
            for label in [
                s.tooltip,
                s.show,
                s.copy_last,
                s.postprocess,
                s.demo,
                s.quit,
                s.hint_title,
                s.hint_body,
            ] {
                assert!(!label.is_empty());
            }
        }
    }

    #[test]
    fn test_tray_locale_persists_and_reads_back() {
        let tmp = tempfile::TempDir::new().unwrap();
        // Missing file defaults to English.
        assert_eq!(read_persisted_locale(tmp.path()), UiLocale::En);

        persist_locale(tmp.path(), UiLocale::Ru).unwrap();
        assert_eq!(read_persisted_locale(tmp.path()), UiLocale::Ru);

        persist_locale(tmp.path(), UiLocale::En).unwrap();
        assert_eq!(read_persisted_locale(tmp.path()), UiLocale::En);

        // Corrupt value falls back to English rather than failing startup.
        std::fs::write(locale_path(tmp.path()), "???").unwrap();
        assert_eq!(read_persisted_locale(tmp.path()), UiLocale::En);
    }

    #[test]
    fn test_tray_postprocess_toggle_persists() {
        let (_tmp, paths) = create_temp_paths();
        let factory = StorageFactory::new(paths);
        assert!(!factory.config().load().unwrap().llm.enabled);

        let enabled = toggle_llm_enabled(&factory).unwrap();
        assert!(enabled);
        assert!(factory.config().load().unwrap().llm.enabled);

        let enabled = toggle_llm_enabled(&factory).unwrap();
        assert!(!enabled);
        assert!(!factory.config().load().unwrap().llm.enabled);
    }

    #[test]
    fn test_tray_hint_is_one_time() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert!(tray_hint_pending(tmp.path()));
        mark_tray_hint_shown(tmp.path());
        assert!(!tray_hint_pending(tmp.path()));
        // Marking again is idempotent.
        mark_tray_hint_shown(tmp.path());
        assert!(!tray_hint_pending(tmp.path()));
    }
}

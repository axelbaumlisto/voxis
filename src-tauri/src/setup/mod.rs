//! Application setup and initialization.

#[cfg(all(debug_assertions, unix))]
mod debug_socket;
mod hotkey;
mod logging;
mod overlay;
mod permission_check;
mod state;
mod window;

pub use state::ThemeEngineState;

#[cfg(test)]
mod tests;

use std::path::Path;

use tauri::{App, AppHandle, Manager};

use crate::{storage, tray};

pub use logging::init_logging;

/// Initialize X11 thread support and record the Linux GUI-stack milestone.
pub fn init_x11_threads() {
    logging::init_x11_threads();
    crate::diagnostics::breadcrumbs::sites::x11_threads_done();
}
pub use window::{handle_window_event, request_quit, show_main_window};

/// Report a fallible tray setup result without aborting application setup.
///
/// The tray is optional: a missing StatusNotifier host or a failed icon/menu
/// build must never prevent the app from starting (setup_configure_exit must
/// still run). The close contract falls back to quit when no tray is managed.
pub fn report_tray_setup_result<E: std::fmt::Display>(result: Result<(), E>) -> bool {
    match result {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!("Setup: tray setup failed; continuing without a tray: {error}");
            false
        }
    }
}

/// Quit the application completely (clean-shutdown marker + exit).
///
/// DRY: shared by the tray Quit item, the in-app `quit_app` command, and the
/// no-tray close path. (Tray Quit with unsaved Settings first goes through the
/// guarded `window::request_quit` handshake.)
pub fn quit_app(app: &AppHandle) {
    cleanup_instance_files();
    crate::diagnostics::heartbeat::write_clean_shutdown_marker();
    app.exit(0);
}

/// Paths this process actually created (instance socket) for cleanup.
#[cfg(unix)]
static OWNED_INSTANCE_FILES: std::sync::Mutex<Vec<std::path::PathBuf>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(unix)]
fn record_owned_instance_file(path: &Path) {
    let mut owned = OWNED_INSTANCE_FILES
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if !owned.iter().any(|existing| existing == path) {
        owned.push(path.to_path_buf());
    }
}

/// Remove only our own single-instance socket on graceful exit.
/// A race-handoff duplicate never records ownership, so it never deletes the
/// live instance's files.
#[cfg(unix)]
pub fn cleanup_instance_files() {
    let paths: Vec<std::path::PathBuf> = {
        let mut owned = OWNED_INSTANCE_FILES
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *owned)
    };
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(not(unix))]
pub fn cleanup_instance_files() {}

/// Offline single-instance support (no `tauri-plugin-single-instance`).
///
/// The lock/IPC key is a short hash of the config directory placed in the OS
/// temp dir (not inside the config dir): this works even when the config path
/// is unwritable or longer than the Unix socket path limit (`sun_path`,
/// ~104 bytes). A bound Unix socket is both the lock and the re-show IPC.
/// If no socket can be bound the app starts without the single-instance guard
/// (KISS: the old pid-lock + SIGUSR1 fallback needed subprocess PID
/// verification to avoid signalling a reused PID and could not re-show the
/// existing window when that verification was unavailable).
#[cfg(unix)]
const UNIX_SOCKET_PATH_MAX: usize = 100;

#[cfg(unix)]
const INSTANCE_HASH_HEX_LEN: usize = 16;

#[cfg(unix)]
fn instance_key(config_dir: &Path) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;

    let mut hasher = Sha256::new();
    hasher.update(config_dir.to_string_lossy().as_bytes());
    let digest = hasher.finalize();
    let mut key = String::with_capacity(INSTANCE_HASH_HEX_LEN);
    for byte in digest.iter().take(INSTANCE_HASH_HEX_LEN / 2) {
        let _ = write!(key, "{byte:02x}");
    }
    key
}

#[cfg(unix)]
fn instance_file_path_in(base_dir: &Path, config_dir: &Path, ext: &str) -> std::path::PathBuf {
    base_dir.join(format!("voxis-{}.{}", instance_key(config_dir), ext))
}

#[cfg(unix)]
fn unix_socket_path_fits(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().len() <= UNIX_SOCKET_PATH_MAX
}

/// Resolved single-instance paths for one config directory.
#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct InstancePaths {
    /// Primary socket path to bind, or `None` when the primary temp dir path
    /// is too long for `sun_path` (then `/tmp` is used directly).
    primary_socket: Option<std::path::PathBuf>,
    /// `/tmp` fallback socket path.
    fallback_socket: std::path::PathBuf,
    /// Socket paths to try when handing off to a live instance (primary
    /// first when usable, deduplicated).
    sockets: Vec<std::path::PathBuf>,
}

/// Single source of truth for instance path selection, parameterized by base
/// dirs so production and tests exercise the same logic.
#[cfg(unix)]
fn instance_paths_in(
    primary_dir: &Path,
    fallback_dir: &Path,
    config_dir: &Path,
) -> InstancePaths {
    let fallback_socket = instance_file_path_in(fallback_dir, config_dir, "sock");
    let primary_socket = {
        let primary = instance_file_path_in(primary_dir, config_dir, "sock");
        unix_socket_path_fits(&primary).then_some(primary)
    };
    let sockets = match &primary_socket {
        Some(primary) if *primary != fallback_socket => {
            vec![primary.clone(), fallback_socket.clone()]
        }
        Some(primary) => vec![primary.clone()],
        None => vec![fallback_socket.clone()],
    };
    InstancePaths {
        primary_socket,
        fallback_socket,
        sockets,
    }
}

#[cfg(unix)]
fn instance_paths(config_dir: &Path) -> InstancePaths {
    instance_paths_in(&std::env::temp_dir(), Path::new("/tmp"), config_dir)
}

#[cfg(unix)]
fn send_show_request(socket_path: &Path) -> bool {
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    match UnixStream::connect(socket_path) {
        Ok(mut stream) => {
            let _ = stream.write_all(b"show\n");
            let _ = stream.flush();
            true
        }
        Err(_) => false,
    }
}

/// Returns true when an existing instance accepted the `show` request and the
/// current process should exit without starting a second app.
#[cfg(unix)]
pub fn handoff_to_existing_instance(config_dir: &Path) -> bool {
    instance_paths(config_dir)
        .sockets
        .iter()
        .any(|socket| send_show_request(socket))
}

#[cfg(not(unix))]
pub fn handoff_to_existing_instance(_config_dir: &Path) -> bool {
    false
}

#[cfg(unix)]
fn bind_instance_socket(path: &Path) -> std::io::Result<std::os::unix::net::UnixListener> {
    use std::os::unix::fs::FileTypeExt;
    use std::os::unix::net::{UnixListener, UnixStream};

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_socket() => {
            // A live instance still answering means this socket is not stale.
            if UnixStream::connect(path).is_ok() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AddrInUse,
                    "existing Voxis instance is already listening",
                ));
            }
            let _ = std::fs::remove_file(path);
        }
        Ok(metadata) if metadata.file_type().is_file() => {
            // Stale placeholder/leftover file at the socket path.
            let _ = std::fs::remove_file(path);
        }
        Ok(_) => {
            // Explicit non-socket (e.g. directory): path error, not in-use;
            // callers may fall back to /tmp.
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "instance socket path exists and is not a socket",
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    UnixListener::bind(path)
}

#[cfg(unix)]
fn spawn_accept_loop(listener: std::os::unix::net::UnixListener, app: AppHandle) {
    use std::io::{BufRead, BufReader};

    std::thread::spawn(move || {
        crate::diagnostics::fatal::install_thread_altstack_best_effort();
        for stream in listener.incoming().flatten() {
            let app = app.clone();
            std::thread::spawn(move || {
                crate::diagnostics::fatal::install_thread_altstack_best_effort();
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                if reader.read_line(&mut line).is_ok() && line.trim() == "show" {
                    show_main_window(&app);
                }
            });
        }
    });
}

/// Outcome of acquiring the single-instance socket lock.
#[cfg(unix)]
enum AcquireInstance {
    Listener(std::os::unix::net::UnixListener, std::path::PathBuf),
    HandedOff,
    Failed(Option<std::io::Error>),
}

/// Acquire the canonical primary socket or, only for path/permission errors,
/// the `/tmp` fallback. If the primary is `AddrInUse` (another live instance
/// won the race), hand off and NEVER bind the fallback concurrently.
#[cfg(unix)]
fn acquire_instance_listener(
    primary: Option<&Path>,
    fallback: &Path,
    mut handoff: impl FnMut() -> bool,
) -> AcquireInstance {
    let mut last_error = None;
    if let Some(primary_path) = primary {
        match bind_instance_socket(primary_path) {
            Ok(listener) => {
                return AcquireInstance::Listener(listener, primary_path.to_path_buf())
            }
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
                return if handoff() {
                    AcquireInstance::HandedOff
                } else {
                    AcquireInstance::Failed(Some(error))
                };
            }
            Err(error) => last_error = Some(error),
        }
    }

    if primary.map(|p| p != fallback).unwrap_or(true) {
        match bind_instance_socket(fallback) {
            Ok(listener) => {
                return AcquireInstance::Listener(listener, fallback.to_path_buf())
            }
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
                return if handoff() {
                    AcquireInstance::HandedOff
                } else {
                    AcquireInstance::Failed(Some(error))
                };
            }
            Err(error) => last_error = Some(error),
        }
    }
    AcquireInstance::Failed(last_error)
}

/// Start the single-instance listener; incoming `show` requests re-show the
/// main window of this (the only) instance.
///
/// Returns `false` when a startup race handed off to an already-running
/// instance (the caller must stop configuring/skipping setup); `true` when
/// this process owns the instance socket (or when no socket is bindable and
/// the app starts without the best-effort guard).
#[cfg(unix)]
pub fn start_instance_listener(app: &App) -> bool {
    let config_dir = app.state::<storage::AppPaths>().config_dir().clone();
    let paths = instance_paths(&config_dir);

    match acquire_instance_listener(
        paths.primary_socket.as_deref(),
        &paths.fallback_socket,
        || handoff_to_existing_instance(&config_dir),
    ) {
        AcquireInstance::Listener(listener, path) => {
            record_owned_instance_file(&path);
            tracing::debug!("single-instance listener at {:?}", path);
            spawn_accept_loop(listener, app.handle().clone());
            true
        }
        AcquireInstance::HandedOff => {
            tracing::info!("Existing Voxis instance accepted handoff; exiting duplicate");
            quit_app(app.handle());
            false
        }
        AcquireInstance::Failed(error) => {
            if error
                .as_ref()
                .map(|e| e.kind() == std::io::ErrorKind::AddrInUse)
                .unwrap_or(false)
            {
                // Another instance already owns the canonical socket; never
                // start a concurrent instance on another path.
                let _ = handoff_to_existing_instance(&config_dir);
                tracing::warn!(
                    "single-instance socket already in use; exiting duplicate without fallback"
                );
                quit_app(app.handle());
                return false;
            }

            // Path/permission failure on all socket paths: start normally
            // without the best-effort single-instance guard.
            tracing::warn!(
                "single-instance socket unavailable ({error:?}); continuing without single-instance guard"
            );
            true
        }
    }
}

#[cfg(not(unix))]
pub fn start_instance_listener(_app: &App) -> bool {
    true
}

/// Configure the Tauri application during setup.
/// This is called by `tauri::Builder::setup()`.
pub fn configure_app(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    crate::diagnostics::breadcrumbs::sites::setup_configure_entry();
    tracing::debug!("Setup: initializing app paths...");
    let paths = storage::AppPaths::for_desktop()?;
    tracing::debug!("Setup: paths initialized at {:?}", paths.config_dir());

    tracing::debug!("Setup: checking system permissions...");
    let permissions_granted = permission_check::check_permissions_and_prompt();

    let sqlite_storage = storage::ConfigSqliteStorage::new(paths.config_db());
    state::migrate_config_if_needed(&paths, &sqlite_storage);
    let config = sqlite_storage.load().unwrap_or_default();

    app.manage(paths);

    // Startup race: if the single-instance handoff succeeded, skip the rest of
    // setup cleanly (already requested exit) instead of wiring tray/hotkey/
    // overlay for a duplicate process.
    if !start_instance_listener(app) {
        tracing::info!("Setup: duplicate instance handed off; skipping remaining setup");
        crate::diagnostics::breadcrumbs::sites::setup_configure_exit();
        return Ok(());
    }
    window::wire_window_events(app);

    let orchestrator = state::create_app_state(app, &config, permissions_granted);

    // The loader has just scanned, so this is the one place that knows whether
    // the configured overlay theme still exists. Persisting the fallback here
    // matters: everything started later (`init_overlay_on_startup`, the
    // settings' `get_current_overlay_theme`) reloads the config from storage.
    // The user dir is passed along so a theme the scanner merely skipped (broken
    // manifest while editing, unreadable folder) keeps the user's selection.
    let user_themes_dir = app.state::<storage::AppPaths>().themes_dir();
    if let Some(fallback) = state::fallback_overlay_theme(
        &config.overlay.theme,
        &app.state::<ThemeEngineState>().loader,
        &user_themes_dir,
    ) {
        tracing::info!(
            "overlay theme '{}' no longer exists; switching to '{}'",
            config.overlay.theme,
            fallback
        );
        // One key, not `save(&config)`: a full save would write back every
        // value `load` had silently replaced with a default (a setting from
        // another app version it cannot parse), clobbering settings this
        // fallback has no business touching. A failed write must not block
        // startup either: the overlay falls back on its own until the next
        // start retries the config update.
        if let Err(e) = sqlite_storage.set_overlay_theme(fallback) {
            tracing::warn!("failed to persist the overlay theme fallback: {}", e);
        }
    }

    tracing::debug!("Setup: setting up system tray...");
    let paths_ref = app.state::<storage::AppPaths>();
    // Tray setup is optional/non-fatal: a missing StatusNotifier host or a
    // failed icon/menu build must never abort setup (setup_configure_exit must
    // still run; the close contract falls back to quit).
    report_tray_setup_result(tray::setup_tray(app, &paths_ref));
    tracing::debug!("Setup: tray setup complete");

    hotkey::wire_hotkey_events(app, &orchestrator);
    overlay::init_overlay_on_startup(&orchestrator);

    show_main_window(app.handle());
    tracing::info!("Setup: main window shown with focus");

    #[cfg(all(debug_assertions, unix))]
    debug_socket::spawn(app.handle().clone());

    // T-C5 · apply recording-retention policy on startup. Best-effort,
    // never fatal — a corrupt history.db must not block app launch.
    // We clone the inner AppPaths (Clone) out of the State<> reference
    // so the spawned thread owns a 'static value.
    let history_path = paths_ref.history_file();
    let retention_policy = config.retention_period.clone();
    let retention_limit = config.retention_limit as usize;
    std::thread::spawn(move || {
        crate::diagnostics::fatal::install_thread_altstack_best_effort();
        let storage =
            crate::storage::history_sqlite::HistorySqliteStorage::new(history_path);
        match storage.cleanup_by_retention(&retention_policy, retention_limit) {
            Ok(0) => {}
            Ok(n) => tracing::info!(
                "retention cleanup: deleted {n} history rows under policy '{retention_policy}'"
            ),
            Err(e) => tracing::warn!("retention cleanup failed: {e}"),
        }
    });

    tracing::info!("Setup: complete!");
    crate::diagnostics::breadcrumbs::sites::setup_configure_exit();
    Ok(())
}

/// Generate the Tauri command handler with all registered commands.
pub fn command_handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    use crate::commands;

    tauri::generate_handler![
        commands::config::get_config,
        commands::config::save_config,
        commands::app::quit_app,
        commands::history::get_history,
        commands::history::add_history_entry,
        commands::history::clear_history,
        commands::history::delete_history_entry,
        commands::history::search_history,
        commands::dictionary::get_dictionary,
        commands::dictionary::add_dictionary_entry,
        commands::dictionary::delete_dictionary_entry,
        commands::dictionary::update_dictionary_entry,
        commands::suggestions::get_pending_suggestions,
        commands::suggestions::get_pending_count,
        commands::suggestions::approve_suggestion,
        commands::suggestions::approve_suggestion_by_source,
        commands::suggestions::reject_suggestion,
        commands::suggestions::reject_suggestion_by_source,
        commands::suggestions::reprocess_history_for_suggestions,
        commands::overlay::show_overlay,
        commands::overlay::hide_overlay,
        commands::overlay::update_overlay_position,
        commands::overlay::get_overlay_state,
        commands::overlay::get_current_overlay_theme,
        commands::overlay::get_visualization_themes,
        commands::overlay::validate_visualization_theme,
        commands::overlay::get_themes_dir,
        commands::overlay::export_builtin_theme,
        commands::overlay::reload_visualization_themes,
        commands::overlay::preview_visualization_theme,
        commands::overlay::read_theme_script,
        commands::overlay::get_theme_manifest,
        commands::overlay::debug_log_overlay,
        commands::overlay::move_overlay_window,
        commands::overlay::get_overlay_window_position,
        commands::overlay::set_overlay_custom_position,
        commands::overlay::clear_overlay_custom_position,
        commands::overlay::set_overlay_custom_size,
        commands::overlay::clear_overlay_custom_size,
        commands::overlay::resize_overlay_window,
        commands::recording::cancel_operation,
        commands::recording::list_audio_devices,
        commands::recording::start_recording,
        commands::recording::stop_recording,
        commands::recording::get_recording_status,
        commands::recording::get_audio_level,
        commands::recording::get_spectrum_bins,
        commands::recording::transcribe_audio,
        commands::recording::copy_to_clipboard,
        commands::recording::type_text,
        commands::recording::manual_start_recording,
        commands::recording::manual_stop_recording,
        commands::debug::get_debug_entries,
        commands::debug::clear_debug,
        commands::debug::get_debug_dir,
        commands::debug::debug_set_handy_theme,
        commands::debug::debug_set_overlay_state,
        commands::debug::debug_emit_spectrum,
        commands::debug::debug_emit_silence,
        commands::diagnostics::export_diagnostics,
        commands::diagnostics::get_crash_diagnostics,
        commands::update_check::check_for_update,
        commands::providers::get_llm_providers,
        commands::providers::add_llm_provider,
        commands::providers::remove_llm_provider,
        commands::providers::update_llm_provider,
        commands::prompts::list_llm_prompts,
        commands::prompts::create_llm_prompt,
        commands::prompts::update_llm_prompt,
        commands::prompts::delete_llm_prompt,
        commands::prompts::get_active_llm_prompt_id,
        commands::prompts::set_active_llm_prompt_id,
        commands::shortcut_bindings::list_shortcut_bindings,
        commands::shortcut_bindings::update_shortcut_binding,
        commands::shortcut_bindings::reset_shortcut_binding,
        commands::onboarding::is_first_run,
        commands::onboarding::mark_first_run_complete,
        commands::onboarding::onboarding_probe_capture,
        commands::permissions::check_permissions,
        commands::permissions::check_secure_input,
        commands::permissions::open_permission_settings,
        commands::permissions::request_microphone_permission,
        commands::permissions::request_accessibility_permission,
        commands::permissions::restart_app,
        commands::permissions::bring_to_front,
        commands::failed::get_failed_transcriptions,
        commands::failed::dismiss_failed_transcription,
        commands::failed::retry_transcription,
        commands::profile_share::start_profile_share,
        commands::profile_share::stop_profile_share,
        commands::profile_share::list_share_interfaces,
        commands::profile_share::export_profile_file,
        commands::local_models::local_models_list,
        commands::local_models::local_catalog_refresh,
        commands::local_models::local_model_install,
        commands::local_models::local_model_install_cancel,
        commands::local_models::local_model_import,
        commands::local_models::local_model_remove,
        commands::local_models::local_model_set_active,
        commands::local_models::local_model_verify,
    ]
}

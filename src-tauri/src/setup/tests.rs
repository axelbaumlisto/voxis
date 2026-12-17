use super::*;
use crate::config::DEFAULT_OVERLAY_THEME;
use crate::theme_engine::{DirSource, ThemeEngineLoader};
use std::path::{Path, PathBuf};

#[test]
fn test_current_pid_is_nonzero() {
    let current_pid = std::process::id();
    assert!(current_pid > 0, "Current PID should be a positive number");
}

#[test]
fn test_command_handler_returns_valid_handler() {
    let _handler = command_handler();
}

#[test]
#[cfg(target_os = "linux")]
fn test_init_x11_threads_does_not_panic() {
    init_x11_threads();
}

#[test]
fn test_init_logging_can_be_called() {
    let _ = std::any::type_name_of_val(&init_logging);
}

/// Architectural lock: every command registered with specta
/// (collect_commands! in lib.rs) MUST also be registered with the
/// runtime dispatcher (generate_handler! in setup/mod.rs), otherwise
/// the frontend gets 'Command X not found' at runtime even though the
/// TS bindings look fine.
///
/// This test parses both source files and asserts the two command lists
/// match (modulo ordering). Catches the kind of bug where we add a new
/// Tauri command to one list but forget the other.
#[test]
fn specta_commands_match_generate_handler_commands() {
    fn extract_commands(
        path: &str,
        start_marker: &str,
        end_marker: &str,
    ) -> std::collections::BTreeSet<String> {
        let src = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("read {path}: {e}"));
        let start = src
            .find(start_marker)
            .unwrap_or_else(|| panic!("start marker '{start_marker}' not found in {path}"));
        let after_start = &src[start + start_marker.len()..];
        let end = after_start
            .find(end_marker)
            .unwrap_or_else(|| panic!("end marker '{end_marker}' not found in {path}"));
        let block = &after_start[..end];
        block
            .lines()
            .filter_map(|line| {
                // Strip comment, trailing comma, whitespace.
                let line = line.split("//").next().unwrap_or(line).trim();
                let line = line.trim_end_matches(',').trim();
                if line.is_empty() || line.starts_with('#') {
                    return None;
                }
                // Only keep lines that look like a path::to::command.
                if !line.contains("::") {
                    return None;
                }
                // Normalize: strip 'crate::' prefix so the two files
                // can use different prefixes (lib.rs uses crate::,
                // setup/mod.rs uses 'commands' via `use crate::commands`).
                let normalized = line
                    .strip_prefix("crate::commands::")
                    .or_else(|| line.strip_prefix("commands::"))
                    .unwrap_or(line);
                Some(normalized.to_string())
            })
            .collect()
    }

    let specta = extract_commands(
        "src/lib.rs",
        "tauri_specta::collect_commands![",
        "])",
    );
    let runtime = extract_commands(
        "src/setup/mod.rs",
        "tauri::generate_handler![",
        "]\n}",
    );

    let only_in_specta: Vec<&String> = specta.difference(&runtime).collect();
    let only_in_runtime: Vec<&String> = runtime.difference(&specta).collect();

    assert!(
        only_in_specta.is_empty() && only_in_runtime.is_empty(),
        "specta / generate_handler! command lists drift detected:\n\
         only in specta (will fail at runtime with 'Command X not found'):\n  {:#?}\n\
         only in generate_handler (missing from TS bindings):\n  {:#?}",
        only_in_specta,
        only_in_runtime,
    );
}

// --- builtin theme source ---

/// A debug build must read the themes from `src-tauri/themes` on disk, so
/// `bun run build:themes` plus Reload shows edits without a rebuild.
#[cfg(debug_assertions)]
#[test]
fn test_builtin_theme_source_in_debug_reads_the_dev_themes_folder() {
    let ids: Vec<String> = state::builtin_theme_source()
        .manifests()
        .into_iter()
        .map(|manifest| manifest.id)
        .collect();
    assert!(
        ids.iter().any(|id| id == DEFAULT_OVERLAY_THEME),
        "dev themes folder must provide the canonical overlay theme '{DEFAULT_OVERLAY_THEME}', got: {ids:?}"
    );
    assert!(
        ids.iter().any(|id| id == "default"),
        "dev themes folder must keep legacy 'default' valid, got: {ids:?}"
    );
}

// --- overlay theme fallback ---

/// A scanned `[builtin, user]` loader whose builtin layer carries exactly `ids`
/// and whose (initially empty) user dir is returned next to it — the startup
/// fallback check needs both.
fn scanned_loader(tmp: &tempfile::TempDir, ids: &[&str]) -> (ThemeEngineLoader, PathBuf) {
    let builtin = tmp.path().join("builtin");
    for id in ids {
        let dir = builtin.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("theme.json"),
            format!(
                r#"{{"manifest_version":2,"id":"{id}","name":"{id}","api_version":1,"entry":"theme.js"}}"#
            ),
        )
        .unwrap();
        std::fs::write(dir.join("theme.js"), "export function mount(){}").unwrap();
    }
    let user_dir = tmp.path().join("user");
    let loader =
        ThemeEngineLoader::with_builtin(Box::new(DirSource::new(builtin)), user_dir.clone());
    loader.scan().unwrap();
    (loader, user_dir)
}

/// Write `user_dir/<id>/theme.json` (+ entry script unless `manifest` is the
/// literal to write instead).
fn write_user_theme(user_dir: &Path, id: &str, manifest: &str) {
    let dir = user_dir.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("theme.json"), manifest).unwrap();
    std::fs::write(dir.join("theme.js"), "export function mount(){}").unwrap();
}

/// An id the loader no longer finds is replaced by the canonical default.
#[test]
fn overlay_theme_fallback_unknown_id_switches_to_default() {
    let tmp = tempfile::TempDir::new().unwrap();
    let (loader, user_dir) =
        scanned_loader(&tmp, &["default", DEFAULT_OVERLAY_THEME, "orb_falls"]);
    assert_eq!(
        state::fallback_overlay_theme("ghost", &loader, &user_dir),
        Some(DEFAULT_OVERLAY_THEME)
    );
}

/// A theme that still resolves must not be touched.
#[test]
fn overlay_theme_fallback_existing_id_is_kept() {
    let tmp = tempfile::TempDir::new().unwrap();
    let (loader, user_dir) =
        scanned_loader(&tmp, &["default", DEFAULT_OVERLAY_THEME, "orb_falls"]);
    assert_eq!(
        state::fallback_overlay_theme("orb_falls", &loader, &user_dir),
        None
    );
}

/// The canonical fallback selected is already the fallback: nothing to
/// rewrite. Legacy `default` also stays valid.
#[test]
fn overlay_theme_fallback_default_selected_is_kept() {
    let tmp = tempfile::TempDir::new().unwrap();
    let (loader, user_dir) = scanned_loader(&tmp, &["default", DEFAULT_OVERLAY_THEME]);
    assert_eq!(
        state::fallback_overlay_theme(DEFAULT_OVERLAY_THEME, &loader, &user_dir),
        None
    );
    assert_eq!(
        state::fallback_overlay_theme("default", &loader, &user_dir),
        None
    );
}

/// Without the canonical default to fall back to, the configured value stays:
/// never pick another theme, never retry.
#[test]
fn overlay_theme_fallback_without_default_changes_nothing() {
    let tmp = tempfile::TempDir::new().unwrap();
    let (loader, user_dir) = scanned_loader(&tmp, &["orb_falls"]);
    assert_eq!(
        state::fallback_overlay_theme("ghost", &loader, &user_dir),
        None
    );
    assert_eq!(
        state::fallback_overlay_theme("default", &loader, &user_dir),
        None
    );
}

/// A user theme folder the loader does not know yet still counts as present:
/// the user's own theme is not "gone", so the selection is kept.
#[test]
fn overlay_theme_fallback_user_folder_keeps_the_selection() {
    let tmp = tempfile::TempDir::new().unwrap();
    let (loader, user_dir) = scanned_loader(&tmp, &["default", DEFAULT_OVERLAY_THEME]);
    write_user_theme(
        &user_dir,
        "ghost_custom",
        r#"{"manifest_version":2,"id":"ghost_custom","name":"Ghost","api_version":1,"entry":"theme.js"}"#,
    );
    assert_eq!(
        state::fallback_overlay_theme("ghost_custom", &loader, &user_dir),
        None
    );
}

/// The regression this guards: a user theme that is momentarily unparsable is
/// skipped by the scan. Falling back here would persist the canonical default
/// and throw the user's selection away — the folder says the theme is still
/// there.
#[test]
fn overlay_theme_fallback_broken_user_theme_keeps_the_selection() {
    let tmp = tempfile::TempDir::new().unwrap();
    let (loader, user_dir) = scanned_loader(&tmp, &["default", DEFAULT_OVERLAY_THEME]);
    write_user_theme(&user_dir, "ghost_custom", "{not json");
    assert!(
        loader
            .scan()
            .unwrap()
            .iter()
            .all(|m| m.id != "ghost_custom"),
        "a broken user theme must be invisible to the loader"
    );
    assert_eq!(
        state::fallback_overlay_theme("ghost_custom", &loader, &user_dir),
        None,
        "a present-but-broken user theme must keep its selection"
    );
}

/// An unusable user dir hides every user theme from the scan. That is "cannot
/// tell", not "gone": persisting a fallback there would destroy the selection
/// of a theme that is merely unreachable right now.
#[test]
fn overlay_theme_fallback_unusable_user_dir_keeps_the_selection() {
    let tmp = tempfile::TempDir::new().unwrap();
    std::fs::write(tmp.path().join("user"), "not a directory").unwrap();
    let (loader, user_dir) = scanned_loader(&tmp, &["default", DEFAULT_OVERLAY_THEME]);
    assert!(!user_dir.is_dir(), "the user dir must be unusable here");
    assert_eq!(
        state::fallback_overlay_theme("mine", &loader, &user_dir),
        None
    );
}

/// An id that is not a single path component is never used to probe the
/// filesystem: `user_dir/../x` exists here, and it must still fall back.
#[test]
fn overlay_theme_fallback_unsafe_id_never_probes_outside_the_user_dir() {
    let tmp = tempfile::TempDir::new().unwrap();
    let (loader, user_dir) = scanned_loader(&tmp, &["default", DEFAULT_OVERLAY_THEME]);
    write_user_theme(
        tmp.path(),
        "x",
        r#"{"manifest_version":2,"id":"x","name":"X","api_version":1,"entry":"theme.js"}"#,
    );
    assert!(
        user_dir.join("../x").exists(),
        "the traversal target must exist for this test to mean anything"
    );
    assert_eq!(
        state::fallback_overlay_theme("../x", &loader, &user_dir),
        Some(DEFAULT_OVERLAY_THEME)
    );
}

/// The real builtin set: a removed orb falls back, a shipped one is kept.
#[test]
fn overlay_theme_fallback_removed_builtin_against_real_theme_source() {
    let tmp = tempfile::TempDir::new().unwrap();
    let loader =
        ThemeEngineLoader::with_builtin(state::builtin_theme_source(), tmp.path().to_path_buf());
    loader.scan().unwrap();

    assert_eq!(
        state::fallback_overlay_theme("orb_shdr_25", &loader, tmp.path()),
        Some(DEFAULT_OVERLAY_THEME),
        "a removed builtin theme must fall back to the canonical default"
    );
    assert_eq!(
        state::fallback_overlay_theme("default", &loader, tmp.path()),
        None,
        "legacy 'default' remains a valid shipped builtin"
    );
    assert_eq!(
        state::fallback_overlay_theme("orb_falls", &loader, tmp.path()),
        None,
        "a shipped builtin theme must keep its selection"
    );
}

// --- Tray close/hide contract + single-instance fallback (Task 9) ---

#[test]
fn test_tray_setup_failure_is_non_fatal() {
    // The tray is optional: an error is logged and false returned, never
    // propagated to abort setup (so setup_configure_exit still runs).
    assert!(!report_tray_setup_result::<&str>(Err("no StatusNotifier host")));
    assert!(report_tray_setup_result::<&str>(Ok(())));
}

#[test]
fn test_tray_close_with_tray_hides() {
    assert_eq!(
        super::window::close_action(true, false),
        super::window::CloseAction::HideToTray
    );
}

#[test]
fn test_tray_close_without_tray_quits() {
    assert_eq!(
        super::window::close_action(false, false),
        super::window::CloseAction::Quit
    );
}

#[test]
fn test_tray_close_dirty_asks_frontend() {
    assert_eq!(
        super::window::close_action(true, true),
        super::window::CloseAction::AskFrontend
    );
    assert_eq!(
        super::window::close_action(false, true),
        super::window::CloseAction::AskFrontend
    );
}

#[test]
fn test_tray_close_dirty_double_request_forces_close() {
    use super::window::{RequestDecision, SettingsDirtyState};

    let state = SettingsDirtyState::default();
    let first = state.begin_close_request();
    assert!(matches!(first, RequestDecision::AskFrontend(_)));
    // A second close request while the first is still pending must force the
    // normal close path instead of wedging the window.
    assert_eq!(state.begin_close_request(), RequestDecision::ForceClose);
    assert_eq!(state.take_pending(), None);
}

#[test]
fn test_tray_close_dirty_ack_timeout_is_short_hang_detection_only() {
    use super::window::DIRTY_CLOSE_ACK_TIMEOUT;
    use std::time::Duration;

    assert!(DIRTY_CLOSE_ACK_TIMEOUT >= Duration::from_millis(3000));
    assert!(DIRTY_CLOSE_ACK_TIMEOUT <= Duration::from_millis(5000));
}

#[test]
fn test_tray_close_dirty_unresponsive_timer_forces_close() {
    use super::window::{
        spawn_ack_timeout_with, PendingExit, RequestDecision, SettingsDirtyState,
    };
    use std::sync::mpsc;
    use std::time::Duration;

    let state = SettingsDirtyState::default();
    let RequestDecision::AskFrontend(id) = state.begin_close_request() else {
        panic!("first dirty close request must ask the frontend");
    };
    let (tx, rx) = mpsc::channel();
    let handle = spawn_ack_timeout_with(
        state.clone(),
        id,
        Duration::from_millis(30),
        move |action| {
            let _ = tx.send(action);
        },
    );
    // No ack (unresponsive webview): the timer fires and forces normal close.
    let action = rx
        .recv_timeout(Duration::from_millis(1000))
        .expect("unresponsive webview must not wedge the close");
    assert_eq!(action, PendingExit::Close);
    handle.join().unwrap();
    assert_eq!(state.take_pending(), None);
}

#[test]
fn test_tray_close_dirty_responsive_ack_disarms_timer_and_preserves_data() {
    use super::window::{
        spawn_ack_timeout_with, PendingExit, RequestDecision, SettingsDirtyState,
    };
    use std::sync::mpsc;
    use std::time::Duration;

    let state = SettingsDirtyState::default();
    let RequestDecision::AskFrontend(id) = state.begin_close_request() else {
        panic!("first dirty close request must ask the frontend");
    };
    // Responsive frontend acks immediately when it shows the confirm dialog.
    assert!(state.acknowledge(id));
    assert!(!state.acknowledge(id + 999));

    let (tx, rx) = mpsc::channel();
    let handle = spawn_ack_timeout_with(
        state.clone(),
        id,
        Duration::from_millis(30),
        move |action| {
            let _ = tx.send(action);
        },
    );
    handle.join().unwrap();
    // Dialog may stay open while the user deliberates: no auto-close, no data
    // loss, pending request remains until the user confirms or cancels.
    assert!(
        rx.recv_timeout(Duration::from_millis(100)).is_err(),
        "acked request must never be force-closed by the hang timer"
    );
    assert_eq!(state.take_pending(), Some(PendingExit::Close));
    assert_eq!(state.take_pending(), None);
}

#[test]
fn test_tray_quit_dirty_responsive_ack_disarms_timer() {
    use super::window::{
        spawn_ack_timeout_with, PendingExit, RequestDecision, SettingsDirtyState,
    };
    use std::sync::mpsc;
    use std::time::Duration;

    let state = SettingsDirtyState::default();
    let RequestDecision::AskFrontend(id) = state.begin_quit_request() else {
        panic!("first dirty quit request must ask the frontend");
    };
    assert!(state.acknowledge(id));
    let (tx, rx) = mpsc::channel();
    let handle = spawn_ack_timeout_with(
        state.clone(),
        id,
        Duration::from_millis(30),
        move |action| {
            let _ = tx.send(action);
        },
    );
    handle.join().unwrap();
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
    assert_eq!(state.take_pending(), Some(PendingExit::Quit));
}

#[test]
fn test_tray_quit_dirty_unresponsive_timer_forces_quit() {
    use super::window::{
        spawn_ack_timeout_with, PendingExit, RequestDecision, SettingsDirtyState,
    };
    use std::sync::mpsc;
    use std::time::Duration;

    let state = SettingsDirtyState::default();
    let RequestDecision::AskFrontend(id) = state.begin_quit_request() else {
        panic!("first dirty quit request must ask the frontend");
    };
    let (tx, rx) = mpsc::channel();
    let handle = spawn_ack_timeout_with(
        state.clone(),
        id,
        Duration::from_millis(30),
        move |action| {
            let _ = tx.send(action);
        },
    );
    assert_eq!(
        rx.recv_timeout(Duration::from_millis(1000))
            .expect("unresponsive webview must not wedge quit"),
        PendingExit::Quit
    );
    handle.join().unwrap();
}

#[test]
fn test_tray_close_dirty_cancel_and_stale_timer_do_not_force() {
    use super::window::{PendingExit, RequestDecision, SettingsDirtyState};

    let state = SettingsDirtyState::default();
    let RequestDecision::AskFrontend(first_id) = state.begin_close_request() else {
        panic!("first dirty close request must ask the frontend");
    };
    // User cancelled the dialog: clear pending.
    state.clear_pending();
    let RequestDecision::AskFrontend(second_id) = state.begin_close_request() else {
        panic!("a fresh close request must ask the frontend again");
    };
    assert_ne!(first_id, second_id);
    // The old request's timer/ack must not consume the newer request.
    assert!(!state.acknowledge(first_id));
    assert_eq!(state.take_unacknowledged_if(first_id), None);
    assert_eq!(state.take_pending(), Some(PendingExit::Close));
    assert_eq!(state.take_pending(), None);
}

#[test]
fn test_tray_acked_close_pending_cleared_on_unmount_then_next_close_guards() {
    use super::window::{PendingExit, RequestDecision, SettingsDirtyState};

    let state = SettingsDirtyState::default();
    state.set(true);
    let RequestDecision::AskFrontend(id) = state.begin_close_request() else {
        panic!("first dirty close request must ask the frontend");
    };
    assert!(state.acknowledge(id));

    // Settings unmounts while the acknowledged dialog is open: the frontend
    // emits dirty=false + app://exit-cancelled, which clears the pending
    // request instead of leaving a stale acknowledged token.
    state.set(false);
    state.clear_pending();
    state.set(true);

    let RequestDecision::AskFrontend(next_id) = state.begin_close_request() else {
        panic!("next dirty close must guard again, not ForceClose on a stale pending");
    };
    assert_ne!(id, next_id);
    // The old request's timer cannot force the new one.
    assert_eq!(state.take_unacknowledged_if(id), None);
    assert_eq!(state.take_pending(), Some(PendingExit::Close));
}

#[test]
fn test_tray_quit_dirty_handshake_forces_on_second_request() {
    use super::window::{PendingExit, RequestDecision, SettingsDirtyState};

    let state = SettingsDirtyState::default();
    let RequestDecision::AskFrontend(id) = state.begin_quit_request() else {
        panic!("first dirty quit request must ask the frontend");
    };
    assert!(state.acknowledge(id));
    assert_eq!(state.take_pending(), Some(PendingExit::Quit));

    let RequestDecision::AskFrontend(_) = state.begin_quit_request() else {
        panic!("fresh quit request must ask the frontend");
    };
    assert_eq!(state.begin_quit_request(), RequestDecision::ForceQuit);
    assert_eq!(state.take_pending(), None);
}

#[cfg(unix)]
fn test_instance_socket(config_dir: &Path) -> PathBuf {
    let paths = super::instance_paths(config_dir);
    paths.primary_socket.unwrap_or(paths.fallback_socket)
}

#[test]
#[cfg(unix)]
fn test_tray_single_instance_no_existing_returns_false() {
    let tmp = tempfile::TempDir::new().unwrap();
    assert!(!handoff_to_existing_instance(tmp.path()));
}

#[test]
#[cfg(unix)]
fn test_tray_single_instance_handoff_requests_show() {
    use std::io::Read;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let tmp = tempfile::TempDir::new().unwrap();
    let path = test_instance_socket(tmp.path());
    let _ = std::fs::remove_file(&path);
    let listener = super::bind_instance_socket(&path).unwrap();
    let shown = Arc::new(AtomicBool::new(false));
    let shown_thread = Arc::clone(&shown);
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 32];
        let n = stream.read(&mut buf).unwrap();
        if &buf[..n] == b"show\n" {
            shown_thread.store(true, Ordering::SeqCst);
        }
    });

    assert!(handoff_to_existing_instance(tmp.path()));
    handle.join().unwrap();
    assert!(shown.load(Ordering::SeqCst));
    let _ = std::fs::remove_file(&path);
}

#[test]
#[cfg(unix)]
fn test_tray_single_instance_replaces_stale_socket() {
    let tmp = tempfile::TempDir::new().unwrap();
    let path = test_instance_socket(tmp.path());
    let _ = std::fs::remove_file(&path);
    // A leftover file that is not a live listener is stale, not a blocker.
    std::fs::write(&path, "stale").unwrap();
    assert!(!handoff_to_existing_instance(tmp.path()));
    let listener = super::bind_instance_socket(&path).unwrap();
    assert!(handoff_to_existing_instance(tmp.path()));
    drop(listener);
    let _ = std::fs::remove_file(&path);
}

#[test]
#[cfg(unix)]
fn test_tray_single_instance_long_config_path_uses_short_hashed_socket() {
    let tmp = tempfile::TempDir::new().unwrap();
    let long_config = tmp.path().join("x".repeat(400));
    let path = test_instance_socket(&long_config);
    assert!(
        super::unix_socket_path_fits(&path),
        "socket path must fit sun_path: {path:?}"
    );
    assert!(
        path.starts_with(std::env::temp_dir()) || path.starts_with("/tmp"),
        "socket must live in the short temp dir, not the config dir: {path:?}"
    );
    assert!(!path.to_string_lossy().contains(&"x".repeat(40)));
    let _ = std::fs::remove_file(&path);

    let listener = super::bind_instance_socket(&path).unwrap();
    assert!(handoff_to_existing_instance(&long_config));
    drop(listener);
    let _ = std::fs::remove_file(&path);
}

#[test]
#[cfg(unix)]
fn test_tray_single_instance_long_temp_dir_falls_back_to_tmp() {
    let tmp = tempfile::TempDir::new().unwrap();
    let long_primary = tmp.path().join("p".repeat(150));
    let long_config = tmp.path().join("c".repeat(300));
    let paths = super::instance_paths_in(&long_primary, Path::new("/tmp"), &long_config);
    assert_eq!(paths.primary_socket, None);
    let path = &paths.sockets[0];
    assert!(path.starts_with("/tmp"), "expected /tmp fallback, got {path:?}");
    assert!(super::unix_socket_path_fits(path));
}

#[test]
#[cfg(unix)]
fn test_tray_single_instance_socket_paths_differ_per_config_dir() {
    let tmp = tempfile::TempDir::new().unwrap();
    let a = tmp.path().join("config-a");
    let b = tmp.path().join("config-b");
    assert_ne!(
        super::instance_paths(&a).sockets,
        super::instance_paths(&b).sockets
    );
}

#[test]
#[cfg(unix)]
fn test_tray_single_instance_cleanup_removes_only_owned_files() {
    let tmp = tempfile::TempDir::new().unwrap();
    let owned_socket = tmp.path().join("owned.sock");
    let unowned = tmp.path().join("unowned.sock");
    std::fs::write(&owned_socket, "s").unwrap();
    std::fs::write(&unowned, "u").unwrap();
    super::record_owned_instance_file(&owned_socket);

    super::cleanup_instance_files();
    assert!(!owned_socket.exists(), "owned socket must be removed on exit");
    assert!(unowned.exists(), "unowned files must not be touched");
    let _ = std::fs::remove_file(unowned);
}

#[test]
#[cfg(unix)]
fn test_tray_single_instance_primary_in_use_never_binds_fallback() {
    let tmp = tempfile::TempDir::new().unwrap();
    let primary = tmp.path().join("primary.sock");
    let fallback = tmp.path().join("fallback.sock");
    let live = super::bind_instance_socket(&primary).unwrap();

    // Simulates losing the startup race: primary is live/in-use. Even if the
    // handoff callback fails, the fallback must never be bound.
    let outcome = super::acquire_instance_listener(Some(&primary), &fallback, || false);
    assert!(matches!(outcome, super::AcquireInstance::Failed(Some(ref e)) if e.kind() == std::io::ErrorKind::AddrInUse));
    assert!(!fallback.exists(), "fallback must not be bound when primary is in use");

    // Successful handoff returns HandedOff and also never binds fallback.
    let outcome = super::acquire_instance_listener(Some(&primary), &fallback, || true);
    assert!(matches!(outcome, super::AcquireInstance::HandedOff));
    assert!(!fallback.exists());
    drop(live);
    let _ = std::fs::remove_file(&primary);
}

#[test]
#[cfg(unix)]
fn test_tray_single_instance_fallback_used_for_path_errors_and_invalid_primary() {
    let tmp = tempfile::TempDir::new().unwrap();
    let fallback = tmp.path().join("fallback.sock");

    // Long/invalid primary => fallback binds.
    let outcome = super::acquire_instance_listener(None, &fallback, || false);
    let AcquireInstance::Listener(listener, path) = outcome else {
        panic!("expected fallback listener");
    };
    assert_eq!(path, fallback);
    drop(listener);
    let _ = std::fs::remove_file(&fallback);

    // Path error on primary (a directory cannot be a socket) => fallback binds.
    let primary_dir = tmp.path().join("primary-dir");
    std::fs::create_dir_all(&primary_dir).unwrap();
    let outcome =
        super::acquire_instance_listener(Some(&primary_dir), &fallback, || false);
    let AcquireInstance::Listener(listener, path) = outcome else {
        panic!("expected fallback listener after primary path error");
    };
    assert_eq!(path, fallback);
    drop(listener);
    let _ = std::fs::remove_file(&fallback);
}

/// Parse the default capability set and return its permission identifiers.
fn default_capability_permissions() -> Vec<String> {
    let raw = include_str!("../../capabilities/default.json");
    let json: serde_json::Value = serde_json::from_str(raw).unwrap();
    json["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn test_capabilities_allow_window_close_for_escape_shortcut() {
    // The Esc shortcut in useKeyboardShortcuts calls `getCurrentWindow().close()`
    // (plugin:window|close), which is gated behind `core:window:allow-close` and
    // is NOT part of `core:window:default`. Without it the Esc/no-tray quit path
    // silently fails with a permission error and the process stays alive.
    let perms = default_capability_permissions();
    assert!(
        perms.iter().any(|p| p == "core:window:allow-close"),
        "capabilities/default.json must grant core:window:allow-close for Esc close"
    );
}

#[test]
fn test_capabilities_allow_window_hide() {
    let perms = default_capability_permissions();
    assert!(
        perms.iter().any(|p| p == "core:window:allow-hide"),
        "capabilities/default.json must grant core:window:allow-hide"
    );
}

#[test]
fn event_names_match_frontend_app_events() {
    use crate::setup::events;

    const RUST_EVENTS: &[&str] = &[
        events::SETTINGS_DIRTY_CHANGED,
        events::CLOSE_REQUESTED,
        events::QUIT_REQUESTED,
        events::CLOSE_REQUEST_ACK,
        events::EXIT_CONFIRMED,
        events::EXIT_CANCELLED,
        events::LLM_ENABLED_CHANGED,
        events::UI_LANGUAGE_CHANGED,
    ];
    let ts = include_str!("../../../src/lib/events.ts");

    // Every Rust constant must be present in the frontend APP_EVENTS table.
    for name in RUST_EVENTS {
        assert!(
            ts.contains(&format!("\"{name}\"")),
            "Rust event constant '{name}' is missing from src/lib/events.ts"
        );
    }

    // Every string value in the frontend APP_EVENTS table must have a Rust
    // constant (reverse drift check — parse `key: "value"` lines of the table
    // only; no `//` stripping because the values contain `app://`).
    let table_start = ts.find("export const APP_EVENTS").expect("APP_EVENTS table");
    let table = &ts[table_start..];
    let table_end = table.find("} as const").expect("APP_EVENTS end");
    let ts_values: Vec<String> = table[..table_end]
        .lines()
        .filter_map(|line| {
            let (_, value) = line.trim().split_once(": \"")?;
            let value = value.split('\"').next()?;
            Some(value.to_string())
        })
        .collect();
    assert_eq!(
        ts_values.len(),
        RUST_EVENTS.len(),
        "src/lib/events.ts has {} event names, Rust has {}: {ts_values:?}",
        ts_values.len(),
        RUST_EVENTS.len()
    );
    for value in &ts_values {
        assert!(
            RUST_EVENTS.contains(&value.as_str()),
            "frontend event '{value}' has no Rust constant in setup::window::events"
        );
    }
}

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{App, AppHandle, Emitter, Listener, Manager, Window, WindowEvent};

use crate::OrchestratorState;

use super::overlay;

/// Short *hang* timeout: only used to detect an unresponsive webview that
/// never acknowledges `app://close-requested`/`app://quit-requested`. Once the
/// frontend acknowledges, the hang timer is disarmed and the user may take as
/// long as they want with the unsaved-changes dialog.
pub const DIRTY_CLOSE_ACK_TIMEOUT: Duration = Duration::from_millis(4000);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingExit {
    /// Window close request (tray available -> hide, otherwise quit).
    Close,
    /// Explicit Quit request (always quit after confirmation).
    Quit,
}

#[derive(Debug, Clone, Copy)]
struct PendingRequest {
    id: u64,
    action: PendingExit,
    acknowledged: bool,
}

/// Decision for a new guarded exit request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestDecision {
    /// First request: frontend guard must answer; includes the request token.
    AskFrontend(u64),
    /// A guarded request was already pending (e.g. second X/close): force the
    /// normal close path instead of waiting or wedging.
    ForceClose,
    /// A guarded Quit was already pending (second Quit): force quit.
    ForceQuit,
}

#[derive(Default)]
struct DirtyStateInner {
    dirty: AtomicBool,
    pending: Mutex<Option<PendingRequest>>,
    next_id: AtomicU64,
}

/// Tracks Settings dirty state plus the in-flight guarded exit request.
///
/// SettingsPage reports `settings-dirty-changed`; the close/quit handlers ask
/// the frontend guard via `app://close-requested` / `app://quit-requested`.
/// The frontend immediately acknowledges with `app://close-request-ack` (token
/// payload); only an *unacknowledged* request is forced through after the
/// short hang timeout. Each request carries a token so stale timers/acks can
/// never affect a newer request.
#[derive(Clone, Default)]
pub struct SettingsDirtyState {
    inner: Arc<DirtyStateInner>,
}

impl SettingsDirtyState {
    pub fn set(&self, dirty: bool) {
        self.inner.dirty.store(dirty, Ordering::SeqCst);
    }

    pub fn is_dirty(&self) -> bool {
        self.inner.dirty.load(Ordering::SeqCst)
    }

    fn begin_request(&self, action: PendingExit) -> RequestDecision {
        let mut pending = self
            .inner
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if pending.is_some() {
            *pending = None;
            return match action {
                PendingExit::Close => RequestDecision::ForceClose,
                PendingExit::Quit => RequestDecision::ForceQuit,
            };
        }
        let id = self.inner.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        *pending = Some(PendingRequest {
            id,
            action,
            acknowledged: false,
        });
        RequestDecision::AskFrontend(id)
    }

    pub fn begin_close_request(&self) -> RequestDecision {
        self.begin_request(PendingExit::Close)
    }

    pub fn begin_quit_request(&self) -> RequestDecision {
        self.begin_request(PendingExit::Quit)
    }

    /// Mark the matching pending request as acknowledged by a responsive
    /// frontend; disarms the hang timer for that request.
    pub fn acknowledge(&self, id: u64) -> bool {
        let mut pending = self
            .inner
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(request) = pending.as_mut() {
            if request.id == id {
                request.acknowledged = true;
                return true;
            }
        }
        false
    }

    /// Take and clear any pending guarded request (confirmation or cancel).
    pub fn take_pending(&self) -> Option<PendingExit> {
        self.inner
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .map(|request| request.action)
    }

    /// Hang-timeout path: only consume the request when it is still the same
    /// token AND the frontend never acknowledged it. A responsive frontend
    /// with the dialog open is left alone indefinitely.
    pub fn take_unacknowledged_if(&self, id: u64) -> Option<PendingExit> {
        let mut pending = self
            .inner
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let matches_unacked = pending
            .as_ref()
            .map(|request| request.id == id && !request.acknowledged)
            .unwrap_or(false);
        if matches_unacked {
            pending.take().map(|request| request.action)
        } else {
            None
        }
    }

    pub fn clear_pending(&self) {
        *self
            .inner
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Clone the shared state for background timeout/ack handling.
    pub fn shared(&self) -> Self {
        self.clone()
    }
}

/// What a user-initiated main-window close (X or Esc) should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    /// Unsaved Settings edits: prevent the close and ask the frontend guard.
    AskFrontend,
    /// Tray icon is actually available: hide the window and keep running.
    HideToTray,
    /// No usable tray: quit the app instead of hiding it into nowhere.
    Quit,
}

/// Single source of truth for the X/Esc close contract (unit-testable).
pub fn close_action(tray_available: bool, dirty: bool) -> CloseAction {
    if dirty {
        CloseAction::AskFrontend
    } else if tray_available {
        CloseAction::HideToTray
    } else {
        CloseAction::Quit
    }
}

/// Show, un-minimize, and focus the main window.
///
/// DRY: shared by the tray Show/click handler, single-instance handoff, the
/// macOS dock Reopen event, and the tray-Quit confirmation prompt.
pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn hide_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    crate::tray::maybe_show_tray_hint(app);
}

/// Normal close path: hide to tray when available, otherwise quit.
fn force_close(app: &AppHandle) {
    if crate::tray::tray_available(app) {
        hide_main_window(app);
    } else {
        super::quit_app(app);
    }
}

fn complete_exit(app: &AppHandle, action: PendingExit) {
    match action {
        PendingExit::Close => force_close(app),
        PendingExit::Quit => super::quit_app(app),
    }
}

/// Spawn the hang-detection timer for one request token (testable core).
/// If the frontend acknowledges before this fires, `take_unacknowledged_if`
/// returns None and the timer exits harmlessly; user deliberation after ack
/// has no timer at all.
pub(crate) fn spawn_ack_timeout_with<F>(
    state: SettingsDirtyState,
    id: u64,
    timeout: Duration,
    on_unresponsive: F,
) -> std::thread::JoinHandle<()>
where
    F: FnOnce(PendingExit) + Send + 'static,
{
    std::thread::spawn(move || {
        crate::diagnostics::fatal::install_thread_altstack_best_effort();
        std::thread::sleep(timeout);
        if let Some(action) = state.take_unacknowledged_if(id) {
            tracing::warn!(
                "exit handshake was not acknowledged within {:?}; forcing {:?}",
                timeout,
                action
            );
            on_unresponsive(action);
        }
    })
}

fn spawn_pending_timeout(app: &AppHandle, id: u64) {
    let Some(state) = app
        .try_state::<SettingsDirtyState>()
        .map(|state| state.shared())
    else {
        return;
    };
    let handle = app.clone();
    let _ = spawn_ack_timeout_with(state, id, DIRTY_CLOSE_ACK_TIMEOUT, move |action| {
        complete_exit(&handle, action);
    });
}

/// Request an explicit Quit (used by the tray Quit item). When Settings has
/// unsaved edits this runs the same confirm handshake instead of quitting
/// immediately; a second Quit or an unacknowledged webview forces the quit.
pub fn request_quit(app: &AppHandle) {
    let Some(state) = app.try_state::<SettingsDirtyState>() else {
        super::quit_app(app);
        return;
    };
    if !state.is_dirty() {
        super::quit_app(app);
        return;
    }

    match state.begin_quit_request() {
        RequestDecision::AskFrontend(id) => {
            // The window may be hidden to the tray: show it so the existing
            // in-page confirm dialog is actually visible.
            show_main_window(app);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.emit("app://quit-requested", id);
            }
            spawn_pending_timeout(app, id);
        }
        RequestDecision::ForceQuit | RequestDecision::ForceClose => super::quit_app(app),
    }
}

/// Wire frontend/backend events used by the close/hide/quit contract, tray
/// locale rebuild, and Settings dismiss handling. Registered once during setup.
pub fn wire_window_events(app: &App) {
    app.manage(SettingsDirtyState::default());

    let handle = app.handle().clone();
    app.listen("settings-dirty-changed", move |event| {
        if let Some(state) = handle.try_state::<SettingsDirtyState>() {
            let dirty = serde_json::from_str::<bool>(event.payload()).unwrap_or(false);
            state.set(dirty);
        }
    });

    let handle = app.handle().clone();
    app.listen("app://close-request-ack", move |event| {
        if let Some(state) = handle.try_state::<SettingsDirtyState>() {
            let id = serde_json::from_str::<u64>(event.payload()).unwrap_or(0);
            state.acknowledge(id);
        }
    });

    let handle = app.handle().clone();
    app.listen("app://exit-confirmed", move |_event| {
        let Some(state) = handle.try_state::<SettingsDirtyState>() else {
            return;
        };
        // `take_pending` checks None too; ignore unsolicited confirmations.
        if let Some(action) = state.take_pending() {
            complete_exit(&handle, action);
        }
    });

    let handle = app.handle().clone();
    app.listen("app://exit-cancelled", move |_event| {
        if let Some(state) = handle.try_state::<SettingsDirtyState>() {
            state.clear_pending();
        }
    });

    let handle = app.handle().clone();
    app.listen("ui-language-changed", move |event| {
        let tag = serde_json::from_str::<String>(event.payload())
            .unwrap_or_else(|_| event.payload().trim_matches('"').to_string());
        crate::tray::apply_locale(&handle, &tag);
    });

    // Keep the tray menu in sync with settings and history updates (LLM
    // post-processing check state, Copy Last Message enabled state).
    let handle = app.handle().clone();
    app.listen("config-changed", move |_event| {
        crate::tray::refresh_menu(&handle);
    });

    let handle = app.handle().clone();
    app.listen("history-updated", move |_event| {
        crate::tray::refresh_menu(&handle);
    });
}

/// Handle window events: overlay init on focus, close-to-tray/Esc contract.
pub fn handle_window_event(window: &Window, event: &WindowEvent) {
    match event {
        WindowEvent::Focused(true) => {
            let app = window.app_handle();
            if let Some(state) = app.try_state::<OrchestratorState>() {
                overlay::init_overlay_on_window_focus(Arc::clone(&state.orchestrator));
            }
        }
        WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
            let app = window.app_handle();
            let dirty = app
                .try_state::<SettingsDirtyState>()
                .map(|state| state.is_dirty())
                .unwrap_or(false);
            let tray_available = crate::tray::tray_available(app);

            match close_action(tray_available, dirty) {
                CloseAction::AskFrontend => {
                    api.prevent_close();
                    let decision = app
                        .try_state::<SettingsDirtyState>()
                        .map(|state| state.begin_close_request())
                        .unwrap_or(RequestDecision::ForceClose);
                    match decision {
                        RequestDecision::AskFrontend(id) => {
                            let _ = window.emit("app://close-requested", id);
                            spawn_pending_timeout(app, id);
                        }
                        // Second CloseRequested while guarded (or missing
                        // state): force the normal tray/quit close path.
                        RequestDecision::ForceClose | RequestDecision::ForceQuit => {
                            if let Some(state) = app.try_state::<SettingsDirtyState>() {
                                state.clear_pending();
                            }
                            force_close(app);
                        }
                    }
                }
                CloseAction::HideToTray => {
                    api.prevent_close();
                    hide_main_window(app);
                }
                CloseAction::Quit => {
                    // The hidden overlay window can keep the event loop alive;
                    // explicitly exit so "no tray" always means quit.
                    api.prevent_close();
                    super::quit_app(app);
                }
            }
        }
        _ => {}
    }
}

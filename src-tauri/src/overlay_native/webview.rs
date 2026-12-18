//! Cross-platform Tauri-webview overlay backend.
//!
//! Renders `overlay.html` (Handy pill UI) using a **plain Tauri
//! `WebviewWindow`** — no NSPanel, no Cocoa subclass, no private-API
//! tricks. This is the single overlay rendering path on every platform:
//!
//!   * Linux  (webkit2gtk via Tauri)
//!   * Windows (WebView2 via Tauri)
//!   * macOS   (WKWebView via Tauri)
//!
//! On macOS the important overlay behaviours (never steal keyboard focus,
//! survive Mission Control / Spaces, float over fullscreen) are preserved
//! via `.focusable(false)` on the builder plus a thin AppKit `NSWindow`
//! tuning helper ([`apply_macos_overlay_window_tuning`]) — no separate
//! NSPanel backend. This backend replaced the legacy egui subprocess /
//! native overlay path.
//!
//! ---- SOLID notes ----
//! * SRP: only window lifecycle + Tauri-event emission. All rendering
//!   logic is in the React/CSS bundle hosted by the webview.
//! * OCP: implements [`OverlayBackend`] so `create_overlay` swaps it in
//!   without touching the orchestrator.
//! * KISS: no IPC, no subprocess, no platform shims. Tauri does it all.

use super::backend::OverlayBackend;
use super::{OverlayPositionConfig, OverlayState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl};

use crate::orchestrator::overlay_resize::{MAX_OVERLAY_SIZE as MAX_OVERLAY_EDGE, MIN_OVERLAY_SIZE as MIN_OVERLAY_EDGE};

/// Fixed 172×36 pill canvas. The panel hosts the React ThemeHost code-theme
/// overlay, and the theme-engine contract uses this fixed size.
pub const PILL_WIDTH: u32 = 320;
pub const PILL_HEIGHT: u32 = 108;

/// Tauri webview label assigned to the overlay panel.
pub const OVERLAY_PANEL_LABEL: &str = "overlay";

/// Tauri event names emitted by the overlay backend to the panel webview.
pub mod events {
    /// Recording state changes (`OverlayState` JSON).
    pub const STATE: &str = "overlay://state";
    /// Audio level updates (`f32` JSON).
    pub const AUDIO_LEVEL: &str = "overlay://audio-level";
    /// Spectrum bin updates (`[f32; SPECTRUM_BARS]` JSON).
    pub const SPECTRUM_BINS: &str = "overlay://spectrum-bins";
    /// Theme name updates (`String` JSON).
    pub const THEME: &str = "overlay://theme";
    /// Pointer is over (`true`) / left (`false`) the overlay window — see
    /// [`hover`]. Drives the drag/resize handles' visibility.
    pub const POINTER_INSIDE: &str = "overlay://pointer-inside";
}

/// Pointer-over-overlay signal, shared by every platform.
///
/// SOLID/DRY: platform adapters ([`hover_gtk`], [`hover_mac`]) only report
/// *observations* of where the pointer is; this module owns the one policy
/// that turns them into `overlay://pointer-inside` events:
///
/// * `true` on first entry and (throttled to [`PING_INTERVAL`]) while the
///   pointer stays over the overlay — keeps the frontend idle fallback from
///   hiding the handles while the pointer rests on the orb;
/// * `false` once when the pointer leaves;
/// * nothing while the overlay is hidden.
///
/// The frontend (`src/overlay/handleVisibility.ts`) owns the source-specific
/// noise handling (XWayland spurious leave→enter, leave hysteresis, idle net).
mod hover {
    use super::events;
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Emitter};

    /// Minimum interval between repeated `true` emits while inside.
    const PING_INTERVAL: Duration = Duration::from_millis(400);

    /// The hover state machine. Pure: takes an observation + timestamp,
    /// returns the payload to emit (if any). Unit-tested on every platform.
    #[derive(Default)]
    pub struct HoverTracker {
        /// `None` = overlay hidden/unknown, `Some(true)` inside,
        /// `Some(false)` outside.
        state: Option<bool>,
        last_ping: Option<Instant>,
    }

    impl HoverTracker {
        /// Record one observation: `Some(inside)` while the overlay is
        /// visible and the pointer position is known, `None` while hidden.
        pub fn observe(&mut self, observation: Option<bool>, now: Instant) -> Option<bool> {
            match observation {
                None => {
                    self.state = None;
                    None
                }
                Some(true) => {
                    let due = self.state != Some(true)
                        || self
                            .last_ping
                            .map_or(true, |t| now.duration_since(t) >= PING_INTERVAL);
                    self.state = Some(true);
                    if due {
                        self.last_ping = Some(now);
                        Some(true)
                    } else {
                        None
                    }
                }
                Some(false) => {
                    let changed = self.state != Some(false);
                    self.state = Some(false);
                    changed.then_some(false)
                }
            }
        }
    }

    pub fn emit(app: &AppHandle, inside: bool) {
        let _ = app.emit(events::POINTER_INSIDE, inside);
    }

    /// True when the global cursor point `(px, py)` lies inside the overlay
    /// frame `(wx, wy, ww, wh)` (top-left-origin logical px, the same space
    /// as CGEvent's `location()`). Pure so it is testable anywhere.
    #[cfg(any(target_os = "macos", test))]
    pub fn point_in_rect(px: f64, py: f64, wx: f64, wy: f64, ww: f64, wh: f64) -> bool {
        px >= wx && px < wx + ww && py >= wy && py < wy + wh
    }
}

/// GTK hover adapter (Linux).
///
/// ENTER + MOTION observe `inside = true`; a non-Inferior LEAVE observes
/// `false`. One [`hover::HoverTracker`] is shared by every widget
/// of the overlay window (toplevel + webview), so duplicated signals from
/// both widgets are deduplicated by the policy instead of here.
#[cfg(target_os = "linux")]
mod hover_gtk {
    use super::hover::{emit, HoverTracker};
    use gtk::glib::object::IsA;
    use gtk::glib::Propagation;
    use gtk::prelude::WidgetExt;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Instant;
    use tauri::AppHandle;

    type SharedTracker = Rc<RefCell<HoverTracker>>;

    pub fn new_tracker() -> SharedTracker {
        Rc::new(RefCell::new(HoverTracker::default()))
    }

    fn report(tracker: &SharedTracker, app: &AppHandle, inside: bool) {
        if let Some(payload) = tracker.borrow_mut().observe(Some(inside), Instant::now()) {
            emit(app, payload);
        }
    }

    /// Observe `true` on enter and motion (the tracker throttles re-pings).
    pub fn connect_inside(
        widget: &impl IsA<gtk::Widget>,
        tracker: &SharedTracker,
        app: &AppHandle,
    ) {
        let (t_enter, app_enter) = (tracker.clone(), app.clone());
        widget.connect_enter_notify_event(move |_, _| {
            report(&t_enter, &app_enter, true);
            Propagation::Proceed
        });
        let (t_motion, app_motion) = (tracker.clone(), app.clone());
        widget.connect_motion_notify_event(move |_, _| {
            report(&t_motion, &app_motion, true);
            Propagation::Proceed
        });
    }

    /// Observe `false` when the pointer leaves `widget` (not into a child).
    pub fn connect_leave(
        widget: &impl IsA<gtk::Widget>,
        tracker: &SharedTracker,
        app: &AppHandle,
    ) {
        let (tracker, app) = (tracker.clone(), app.clone());
        widget.connect_leave_notify_event(move |_, e| {
            if e.detail() != gtk::gdk::NotifyType::Inferior {
                report(&tracker, &app, false);
            }
            Propagation::Proceed
        });
    }
}

/// macOS hover adapter.
///
/// AppKit does NOT deliver mouse-moved events to a non-key window
/// (`.focusable(false)`), even with `acceptsMouseMovedEvents = true`, so
/// WKWebView never sees DOM hover events while the pointer merely hovers
/// the preview. A 50 ms watcher polls the global cursor position (CGEvent,
/// no permissions needed) against the overlay frame and feeds observations
/// into the shared [`hover::HoverTracker`]. The frame is read on the main
/// thread (AppKit invariant).
#[cfg(target_os = "macos")]
mod hover_mac {
    use super::hover::{emit, point_in_rect, HoverTracker};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Condvar, Mutex};
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Manager};

    static STARTED: AtomicBool = AtomicBool::new(false);
    /// Poll cadence while the overlay is on screen.
    const VISIBLE_POLL: Duration = Duration::from_millis(50);

    /// Mirrors whether the overlay's OS window is currently shown. Every
    /// show/hide goes through [`super::show_os_overlay_window`] /
    /// [`super::hide_os_overlay_window`], which update this and wake the
    /// watcher; while hidden the watcher sleeps on the condvar — zero CPU
    /// wakeups in the idle/tray state.
    static VISIBLE: Mutex<bool> = Mutex::new(false);
    static WAKE: Condvar = Condvar::new();

    /// Publish a show/hide transition and wake the watcher.
    pub fn set_visible(visible: bool) {
        let mut v = VISIBLE.lock().unwrap_or_else(|e| e.into_inner());
        *v = visible;
        WAKE.notify_all();
    }

    fn is_visible() -> bool {
        *VISIBLE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Block without polling until the next `set_visible(true)`.
    fn wait_until_visible() {
        let mut v = VISIBLE.lock().unwrap_or_else(|e| e.into_inner());
        while !*v {
            v = WAKE.wait(v).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Start the watcher once per process (the overlay window is a singleton).
    pub fn ensure_started(app: &AppHandle) {
        if STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        let app = app.clone();
        let spawned = std::thread::Builder::new()
            .name("overlay-mac-hover".into())
            .spawn(move || {
                let mut tracker = HoverTracker::default();
                loop {
                    if !is_visible() {
                        // Hidden: reset hover state once, then sleep until shown.
                        if let Some(payload) = tracker.observe(None, Instant::now()) {
                            emit(&app, payload);
                        }
                        wait_until_visible();
                        continue;
                    }
                    let observation = cursor_inside(&app);
                    if observation.is_none() {
                        // Window vanished without the hide helper (e.g. it was
                        // destroyed during a rebuild): treat it as hidden.
                        set_visible(false);
                    }
                    if let Some(payload) = tracker.observe(observation, Instant::now()) {
                        emit(&app, payload);
                    }
                    std::thread::sleep(VISIBLE_POLL);
                }
            });
        if spawned.is_err() {
            STARTED.store(false, Ordering::SeqCst);
            tracing::warn!("webview: failed to spawn macOS overlay hover watcher");
        }
    }

    /// `Some(inside)` when the overlay is visible, else `None` (hidden).
    fn cursor_inside(app: &AppHandle) -> Option<bool> {
        let (wx, wy, ww, wh) = visible_overlay_frame(app)?;
        let (px, py) = global_cursor()?;
        Some(point_in_rect(px, py, wx, wy, ww, wh))
    }

    /// Overlay frame `(x, y, w, h)` in logical top-left-origin px, or `None`
    /// when the window is hidden. Read on the main thread (AppKit invariant)
    /// and handed back to the watcher thread over a rendezvous channel.
    fn visible_overlay_frame(app: &AppHandle) -> Option<(f64, f64, f64, f64)> {
        let (tx, rx) = mpsc::channel();
        let app_for_main = app.clone();
        app.run_on_main_thread(move || {
            let rect = app_for_main
                .get_webview_window(super::OVERLAY_PANEL_LABEL)
                .and_then(|w| {
                    if !w.is_visible().unwrap_or(false) {
                        return None;
                    }
                    let pos = w.outer_position().ok()?;
                    let size = w.outer_size().ok()?;
                    let scale = w.scale_factor().unwrap_or(1.0).max(1.0);
                    Some((
                        pos.x as f64 / scale,
                        pos.y as f64 / scale,
                        size.width as f64 / scale,
                        size.height as f64 / scale,
                    ))
                });
            let _ = tx.send(rect);
        })
        .ok()?;
        rx.recv().ok()?
    }

    /// Global cursor position in logical top-left-origin px (CGEvent needs
    /// no accessibility permission, unlike an event tap).
    fn global_cursor() -> Option<(f64, f64)> {
        use core_graphics::event::CGEvent;
        use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok()?;
        let event = CGEvent::new(source).ok()?;
        let p = event.location();
        Some((p.x, p.y))
    }
}

/// Cross-platform overlay backend backed by a plain Tauri `WebviewWindow`.
///
/// Construct with [`WebviewOverlay::new`] when an `AppHandle` is available.
/// All operations are non-blocking; the window itself lives inside the
/// Tauri runtime and is identified by [`OVERLAY_PANEL_LABEL`].
pub struct WebviewOverlay {
    running: Arc<AtomicBool>,
    app: AppHandle,
    label: String,
    /// User-configured position (e.g. BottomCenter). Used when resizing
    /// the window so the bottom edge stays anchored.
    position: OverlayPositionConfig,
    /// Margin from the screen edge, in logical pixels.
    margin: i32,
    /// User-dragged absolute position (logical px). When `Some`, overrides
    /// the computed `position` + `margin` placement.
    custom_pos: Option<(i32, i32)>,
}

impl WebviewOverlay {
    /// Build the overlay window from `overlay.html` and place it according
    /// to `position` + `margin`. The window is created **invisible** and
    /// stays hidden while idle: the orchestrator only reveals it through
    /// [`OverlayBackend::show`] for active states (Recording/Transcribing)
    /// and the theme-preview path reveals it explicitly. Keeping the window
    /// unmapped at idle removes the old always-on-screen idle strip and its
    /// opaque/transparent footprint over the desktop.
    pub fn new(
        app: AppHandle,
        position: OverlayPositionConfig,
        margin: i32,
        custom_pos: Option<(i32, i32)>,
        init_size: Option<(u32, u32)>,
    ) -> Result<Self, String> {
        let label = OVERLAY_PANEL_LABEL.to_string();
        let (w, h) = init_size.unwrap_or((PILL_WIDTH, PILL_HEIGHT));

        // Reuse an existing webview ONLY if it is already the right size.
        // KWin/XWayland honours build-time geometry hints but ignores runtime
        // resizes of a Dock window, so a size change can't be applied in place
        // — the window must be destroyed and rebuilt at the new (w × h). When
        // the size already matches (the common reinit, e.g. a same-size theme
        // swap or a position/margin change), we reuse it and just reposition.
        if let Some(win) = app.get_webview_window(&label) {
            if window_logical_size_matches(&win, w, h) {
                let (x, y) = resolve_initial_position(&app, position, margin, custom_pos);
                let _ = win.set_position(LogicalPosition::new(x, y));
                // Do not show here: visibility is driven by show()/hide(), and
                // a reused window must stay hidden until an active state or a
                // theme preview asks for it.
                #[cfg(target_os = "macos")]
                hover_mac::ensure_started(&app);
                return Ok(Self {
                    running: Arc::new(AtomicBool::new(true)),
                    app,
                    label,
                    position,
                    margin,
                    custom_pos,
                });
            }
            // Size differs → fall through to destroy + rebuild below.
        }

        let (init_x, init_y) = resolve_initial_position(&app, position, margin, custom_pos);

        // WebviewWindow::builder MUST run on the main thread on macOS (AppKit
        // invariant) and is safer to dispatch there everywhere. Use an
        // mpsc-rendezvous to wait for the build result. The window is BUILT at
        // (w × h): KWin/XWayland honours build-time geometry hints but ignores
        // later runtime resizes of a Dock window, so the initial size must be
        // right at build.
        let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let label_for_thread = label.clone();
        let app_for_thread = app.clone();
        let dispatched = app.run_on_main_thread(move || {
            // If a wrong-sized window exists, destroy it synchronously first so
            // the rebuild can reclaim the `overlay` label and get fresh
            // build-time geometry hints. `destroy()` (unlike `close()`) removes
            // the window immediately, so there's no label-already-exists race.
            if let Some(old) = app_for_thread.get_webview_window(&label_for_thread) {
                let _ = old.destroy();
            }
            let result = build_overlay_window(
                &app_for_thread,
                &label_for_thread,
                init_x,
                init_y,
                w,
                h,
            );
            let _ = tx.send(result);
        });
        if let Err(e) = dispatched {
            return Err(format!("run_on_main_thread dispatch failed: {e}"));
        }
        rx.recv()
            .map_err(|e| format!("main-thread webview result channel closed: {e}"))??;

        #[cfg(target_os = "macos")]
        hover_mac::ensure_started(&app);

        Ok(Self {
            running: Arc::new(AtomicBool::new(true)),
            app,
            label,
            position,
            margin,
            custom_pos,
        })
    }

    /// Emit `event` with `payload` to both the panel window (targeted) and
    /// the app-wide bus (belt-and-suspenders).
    fn emit<T: serde::Serialize + Clone>(&self, event: &str, payload: &T) {
        let window_result = self
            .app
            .get_webview_window(&self.label)
            .map(|w| w.emit(event, payload));
        let app_result = self.app.emit(event, payload);
        match (window_result, app_result) {
            (Some(Err(e)), _) => {
                tracing::warn!("webview: window.emit({event}) failed: {e}")
            }
            (_, Err(e)) => tracing::warn!("webview: app.emit({event}) failed: {e}"),
            _ => tracing::trace!("webview: emit {event} sent"),
        }
    }
}

/// Build a new transparent, borderless, always-on-top webview window for
/// the pill. Runs on the main thread.
fn build_overlay_window(
    app: &AppHandle,
    label: &str,
    x: f64,
    y: f64,
    w: u32,
    h: u32,
) -> Result<(), String> {
    // `inner_size` and `position` accept f64 in logical pixels; we use
    // explicit min_inner_size + max_inner_size to pin the window to the
    // theme footprint. This matters on Linux/GTK + KWin, which HONOURS the
    // build-time geometry hints but IGNORES later runtime resizes of a Dock
    // window — so the only reliable way to size the overlay is to build the
    // window at the right (w × h) and rebuild it when the theme size changes.
    // `mut` is only needed for the debug-only devtools toggle below.
    #[cfg_attr(not(debug_assertions), allow(unused_mut))]
    let mut builder = tauri::WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::App("overlay.html".into()),
    )
    .title("Recording Overlay")
    .inner_size(w as f64, h as f64)
    // NOT pinned to the footprint any more: the overlay is resizable from its
    // bottom-right grip (user-chosen size persisted in `overlay.custom_w/h`),
    // so equal min/max would clamp every resize to zero. The window stays
    // `resizable(false)` — that only disables OS-drawn borders/gestures; our
    // own grip drives `set_size`, exactly like `resize_for_theme` already did.
    .min_inner_size(MIN_OVERLAY_EDGE as f64, MIN_OVERLAY_EDGE as f64)
    .max_inner_size(MAX_OVERLAY_EDGE as f64, MAX_OVERLAY_EDGE as f64)
    .position(x, y)
    .decorations(false)
    .resizable(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    // HARD no-focus-steal guarantee on macOS: Tauri's window is a tao subclass
    // that overrides `canBecomeKeyWindow` to return the `focusable` ivar, so
    // `.focusable(false)` makes `[window canBecomeKeyWindow]` return NO (the
    // exact NSPanel nonactivating behaviour) via a safe, cross-platform API.
    // show()/makeKeyAndOrderFront then degrades to order-front — harmless.
    .focusable(false)
    .transparent(true)
    .visible(false);

    // Click-through / interaction policy is applied by the show()/hide()
    // helpers below (see `set_click_through` for the cross-platform caveats).
    #[cfg(debug_assertions)]
    {
        builder = builder.devtools(true);
    }

    let window = builder
        .build()
        .map_err(|e| format!("Failed to build overlay webview: {e}"))?;

    // Some compositors (notably GNOME/Mutter, Plasma/KWin) ignore inner_size
    // for borderless transparent windows during build. Re-assert both size
    // and position explicitly post-build so the window always lands at exactly
    // w × h.
    let _ = window.set_size(LogicalSize::new(w as f64, h as f64));
    let _ = window.set_position(LogicalPosition::new(x, y));

    // Tauri upstream #6125 / WebKitGTK hardcodes a 200×200 minimum natural
    // size on the WebKitWebView widget; wry packs it into a GtkBox without
    // overriding the size request, so the GTK window inherits the child's
    // minimum and WM_NORMAL_HINTS reports "minimum size: 200 by 200".
    //
    // Lift that minimum by setting size-request = (1, 1) directly on the
    // webkit2gtk widget inside `with_webview` (which dispatches on the GTK
    // main thread). Then resize the toplevel GTK window in the same callback
    // so the compositor sees the correct geometry immediately.
    #[cfg(target_os = "linux")]
    {
        let app_evt = app.clone();
        let _ = window.with_webview(move |webview| {
            use gtk::prelude::{Cast, GtkWindowExt, WidgetExt};
            let wv = webview.inner();
            wv.set_size_request(1, 1);
            // Shared by every widget of this window (webview + toplevel) so
            // duplicate crossing signals are deduplicated by the one tracker.
            let tracker = hover_gtk::new_tracker();
            hover_gtk::connect_inside(&wv, &tracker, &app_evt);
            hover_gtk::connect_leave(&wv, &tracker, &app_evt);
            // Also force-resize the toplevel GTK window in case the
            // compositor has already cached the 200×200 constraints.
            if let Some(toplevel) = wv.toplevel() {
                if let Ok(gtk_window) = toplevel.downcast::<gtk::Window>() {
                    gtk_window.resize(w as i32, h as i32);
                    // The leave often goes to the toplevel, not the webview.
                    hover_gtk::connect_leave(&gtk_window, &tracker, &app_evt);
                    // Never steal keyboard focus from the active app: a click on
                    // the pill still delivers the pointer event to WebKit (so
                    // click-to-dictate works), but the WM must not transfer input
                    // focus here, or auto-typed text would no longer reach the
                    // user's focused window.
                    gtk_window.set_accept_focus(false);
                    gtk_window.set_can_focus(false);
                    gtk_window.set_focus_on_map(false);
                    gtk_window.set_type_hint(gtk::gdk::WindowTypeHint::Dock);
                }
            }
        });
        // Re-assert via Tauri's own set_size after the GTK-level fix so
        // the inner webview layout is also notified.
        let _ = window.set_size(LogicalSize::new(w as f64, h as f64));
    }

    // The window starts hidden and click-through. Visibility is driven by
    // `show()` (active states) and `hide()` (idle); theme preview reveals it
    // via `show_idle_preview_window`. Do NOT `show()` eagerly here — an idle
    // overlay must not be mapped on screen.
    set_click_through(&window, true);

    // macOS: apply the thin AppKit tuning (status level + all-Spaces /
    // over-fullscreen) for parity with the old NSPanel backend. Already on the
    // main thread here (build runs via run_on_main_thread).
    #[cfg(target_os = "macos")]
    apply_macos_overlay_window_tuning(&window);

    Ok(())
}

/// Best-effort OS-level click-through.
///
/// Tauri forwards this to `tao::Window::set_ignore_cursor_events`: macOS sets
/// `ignoresMouseEvents`, Windows uses `WS_EX_TRANSPARENT`, and Linux clears the
/// GDK input shape (`input_shape_combine_region`). Caveats:
/// - Wayland has no per-surface input shape, so GTK's call is effectively a
///   no-op there;
/// - some X11/XWayland compositors ignore it or only honour it after the next
///   map/configure;
/// - failures are logged and treated as a no-op so overlay visibility never
///   depends on compositor support (verify on a composited desktop — T16).
///
/// Policy:
/// - hidden/idle AND the visible Recording/Transcribing/Queued status surfaces
///   are click-through (`true`): they show status only, so clicks must reach
///   the app underneath instead of being swallowed by the overlay window;
/// - the theme preview is the ONE interactive visible surface (`false`): it is
///   the draggable-grip mode, where the drag/resize handles must receive
///   pointer input (see [`show_idle_preview_window`]).
pub(crate) const CLICK_THROUGH: bool = true;
/// Theme preview stays interactive so the drag/resize grips receive input.
pub(crate) const PREVIEW_INTERACTIVE: bool = false;

/// Cursor policy for a visible active status surface: click-through.
pub(crate) fn active_surface_click_through() -> bool {
    CLICK_THROUGH
}

/// Cursor policy for the interactive theme-preview Idle surface.
pub(crate) fn preview_surface_click_through() -> bool {
    PREVIEW_INTERACTIVE
}

pub(crate) fn set_click_through(window: &tauri::WebviewWindow, ignore: bool) {
    #[cfg(target_os = "linux")]
    {
        // The overlay window is created hidden and click-through is applied
        // before its first show. On Linux, tao's `set_ignore_cursor_events`
        // handler unwraps the GTK window's GdkWindow, which does not exist
        // until the widget is realized — calling it on the hidden overlay
        // panics the main loop. Realize the GTK widget (creating its GdkWindow
        // without mapping it) on the main thread first, then forward the
        // request to tao as usual.
        let win = window.clone();
        if let Err(e) = window.with_webview(move |webview| {
            use gtk::prelude::{Cast, WidgetExt};
            let wv = webview.inner();
            if let Some(toplevel) = wv.toplevel() {
                if let Ok(gtk_window) = toplevel.downcast::<gtk::Window>() {
                    if gtk_window.window().is_none() {
                        gtk_window.realize();
                    }
                }
            }
            if let Err(e) = win.set_ignore_cursor_events(ignore) {
                tracing::warn!(
                    "webview: set_ignore_cursor_events({ignore}) failed or unsupported: {e}"
                );
            }
        }) {
            tracing::warn!(
                "webview: set_click_through({ignore}) main-thread dispatch failed: {e}"
            );
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Err(e) = window.set_ignore_cursor_events(ignore) {
            tracing::warn!(
                "webview: set_ignore_cursor_events({ignore}) failed or unsupported: {e}"
            );
        }
    }
}

/// True for states that must reveal the overlay surface.
///
/// `Idle`/`Hidden` keep the OS window hidden: normal idle goes through `hide()`
/// and the one visible-Idle case (theme preview) is shown explicitly by
/// [`show_idle_preview_window`].
fn state_shows_window(state: &OverlayState) -> bool {
    !matches!(state, OverlayState::Idle | OverlayState::Hidden)
}

/// Reveal the overlay window for an Idle theme preview.
///
/// Theme preview is the deliberate special case of both the idle-hide rule and
/// the active-surface click-through policy: the settings theme picker needs the
/// Idle surface on screen AND pointer-interactive (drag/resize grips) while the
/// user browses themes. Ordinary Idle transitions keep the OS window hidden and
/// active Recording/Transcribing surfaces are click-through.
/// `OverlayManager::preview_theme` still runs the regular backend lifecycle
/// (which emits the Idle state but hides the window), so the command calls this
/// helper afterwards to show the window without re-emitting state.
pub(crate) fn show_idle_preview_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(OVERLAY_PANEL_LABEL) {
        set_click_through(&w, preview_surface_click_through());
        let _ = show_os_overlay_window(&w);
    }
}

/// The single place that maps the overlay's OS window: shows/hides it and
/// tells the macOS hover watcher (which sleeps while hidden).
pub(crate) fn show_os_overlay_window(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    let result = window.show();
    #[cfg(target_os = "macos")]
    if result.is_ok() {
        hover_mac::set_visible(true);
    }
    result
}

/// Hide the overlay's OS window and put the macOS hover watcher to sleep.
pub(crate) fn hide_os_overlay_window(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    let result = window.hide();
    #[cfg(target_os = "macos")]
    if result.is_ok() {
        hover_mac::set_visible(false);
    }
    result
}

/// macOS-only: tune the overlay's native `NSWindow` so it floats above other
/// windows, survives Mission Control / Spaces, and shows over another app's
/// fullscreen space — matching the old NSPanel backend.
///
/// Focus-stealing is handled separately and more robustly by `.focusable(false)`
/// on the builder (hard `canBecomeKeyWindow = NO`), so this helper only touches
/// window level + collection behaviour. Tauri's own `always_on_top` maps to the
/// Floating(3) level and `set_visible_on_all_workspaces` only toggles
/// CanJoinAllSpaces, so we set the Status(25) level + FullScreenAuxiliary here.
///
/// These attributes persist on the NSWindow for its lifetime, so the reuse
/// fast-path does not need to re-apply them.
#[cfg(target_os = "macos")]
fn apply_macos_overlay_window_tuning(window: &tauri::WebviewWindow) {
    use objc2::{msg_send, sel};
    use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};

    let ptr = match window.ns_window() {
        Ok(p) if !p.is_null() => p,
        Ok(_) => {
            tracing::warn!("webview: ns_window() returned null; skipping macOS overlay tuning");
            return;
        }
        Err(e) => {
            tracing::warn!("webview: ns_window() failed ({e}); skipping macOS overlay tuning");
            return;
        }
    };

    // SAFETY: `ns_window()` returns the overlay window's live `NSWindow` id as a
    // `*mut c_void`. We only borrow it for two synchronous AppKit setter calls
    // on the main thread (the build path); we never take ownership or outlive
    // the borrow. The setters themselves are safe in objc2-app-kit 0.3.
    let ns: &NSWindow = unsafe { &*(ptr as *mut NSWindow) };
    // NSStatusWindowLevel (25): float above normal/floating windows and
    // survive Spaces / Mission Control.
    ns.setLevel(25);
    // Join every Space and render over another app's fullscreen space.
    ns.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    // Deliver mouse-moved events to the webview even though the overlay is
    // non-key (`.focusable(false)` keeps `canBecomeKeyWindow = NO`). AppKit
    // defaults `acceptsMouseMovedEvents` to NO, so without this WKWebView
    // never sees `mousemove`/DOM `pointermove` and the hover grips (drag +
    // resize) can never be revealed on macOS. Does NOT make the window key,
    // so keyboard focus is still never stolen.
    ns.setAcceptsMouseMovedEvents(true);
    tracing::info!(
        "webview: overlay NSWindow tuning done: acceptsMouseMovedEvents={} ignoresMouseEvents={}",
        ns.acceptsMouseMovedEvents(),
        ns.ignoresMouseEvents()
    );

    // Prevent the app from activating (coming to front) when the user clicks
    // the overlay pill. `canBecomeKeyWindow=false` (set via `.focusable(false)`)
    // stops key-focus theft, but a mouse-down on a plain NSWindow still ACTIVATES
    // the owning app — the nonactivating behaviour that NSPanel provides natively.
    // The private `-[NSWindow _setPreventsActivation:]` selector reproduces it on a
    // plain window. Guarded by `respondsToSelector:` so a future macOS that drops
    // the selector simply no-ops instead of crashing.
    //
    // SAFETY: same live main-thread NSWindow id; `respondsToSelector:` returns a
    // BOOL, and we only send `_setPreventsActivation:` when it is implemented.
    unsafe {
        let responds: bool = msg_send![ns, respondsToSelector: sel!(_setPreventsActivation:)];
        if responds {
            let _: () = msg_send![ns, _setPreventsActivation: true];
        } else {
            tracing::warn!(
                "webview: -[NSWindow _setPreventsActivation:] unavailable; \
                 overlay clicks may activate the app"
            );
        }
    }
}

/// Resolve initial (x, y) for the pill based on the active monitor and
/// the user's `PositionConfig` + `margin`. Returns LOGICAL GLOBAL pixels
/// (includes the monitor's position offset so external displays work).
///
/// Delegates to `compute_position_for` with `PILL_WIDTH × PILL_HEIGHT`.
fn compute_initial_position(
    app: &AppHandle,
    position: OverlayPositionConfig,
    margin: i32,
) -> (f64, f64) {
    compute_position_for(app, position, margin, PILL_WIDTH, PILL_HEIGHT)
}

/// True when `win`'s current inner size equals `(w, h)` in logical px.
/// Used to decide whether a reinit can reuse the window or must rebuild it at
/// a new size (KWin honours build-time hints, not runtime resizes).
fn window_logical_size_matches(win: &tauri::WebviewWindow, w: u32, h: u32) -> bool {
    match (win.inner_size(), win.scale_factor()) {
        (Ok(sz), Ok(scale)) => {
            let scale = scale.max(1.0);
            let lw = (sz.width as f64 / scale).round() as u32;
            let lh = (sz.height as f64 / scale).round() as u32;
            lw == w && lh == h
        }
        _ => false,
    }
}

/// Resolve the overlay's initial (x, y): the user-dragged `custom_pos`
/// (clamped to the monitor) when set, otherwise the configured placement.
fn resolve_initial_position(
    app: &AppHandle,
    position: OverlayPositionConfig,
    margin: i32,
    custom_pos: Option<(i32, i32)>,
) -> (f64, f64) {
    match custom_pos {
        Some((x, y)) => clamp_point_to_monitor(app, x as f64, y as f64, PILL_WIDTH, PILL_HEIGHT),
        None => compute_initial_position(app, position, margin),
    }
}

/// Clamp a top-left (x, y) in logical px so a `w Ã h` window stays fully on
/// the primary/main monitor. Mirrors the clamp in `compute_position_for`.
pub(crate) fn clamp_point_to_monitor(
    app: &AppHandle,
    x: f64,
    y: f64,
    w: u32,
    h: u32,
) -> (f64, f64) {
    let monitor = app
        .get_webview_window("main")
        .and_then(|win| win.current_monitor().ok().flatten())
        .or_else(|| {
            app.available_monitors()
                .ok()
                .and_then(|m| m.into_iter().next())
        });
    let Some(monitor) = monitor else {
        return (x.max(0.0), y.max(0.0));
    };
    let scale = monitor.scale_factor().max(1.0);
    let fp = monitor.position();
    let fs = monitor.size();
    let fx = fp.x as f64 / scale;
    let fy = fp.y as f64 / scale;
    let fw = (fs.width as f64 / scale) as i32;
    let fh = (fs.height as f64 / scale) as i32;
    let cx = x.clamp(fx, fx + (fw - w as i32).max(0) as f64);
    let cy = y.clamp(fy, fy + (fh - h as i32).max(0) as f64);
    (cx, cy)
}

/// Resolve (x, y) for the overlay window at size `w × h`.
/// Larger `h` moves the top upward, keeping the bottom edge fixed — the
/// window grows toward the top of the screen, not downward off-screen.
///
/// Uses the work area (desktop without panels/taskbars/docks) so bottom
/// positions sit above the panel.
pub(crate) fn compute_position_for(
    app: &AppHandle,
    position: OverlayPositionConfig,
    margin: i32,
    w: u32,
    h: u32,
) -> (f64, f64) {
    let monitor = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| {
            app.available_monitors()
                .ok()
                .and_then(|m| m.into_iter().next())
        });
    let Some(monitor) = monitor else {
        return (100.0, 100.0);
    };
    let scale = monitor.scale_factor().max(1.0);
    // Use the work area (desktop without panels / taskbars / docks)
    // so bottom positions sit above the panel, not behind it.
    // work_area().position and .size are in physical pixels,
    // same coordinate space as monitor.position()/size().
    let wa = monitor.work_area();
    let phys_size = wa.size;
    let phys_pos = wa.position;
    let mx = phys_pos.x as f64 / scale;
    let my = phys_pos.y as f64 / scale;
    let mw = (phys_size.width as f64 / scale) as i32;
    let mh = (phys_size.height as f64 / scale) as i32;
    let (local_x, local_y) =
        position.calculate(mw, mh, w as i32, h as i32, margin);

    // Clamp to the FULL monitor bounds (not the work area): a negative margin
    // deliberately pushes the overlay past the work area (over the Dock /
    // taskbar zone), which is fine — but it must never slide off the physical
    // screen. With margin=-30 and BottomCenter the pill bottom lands exactly
    // on the screen's bottom edge instead of 30px below it (clipped).
    let full_pos = monitor.position();
    let full_size = monitor.size();
    let fx = full_pos.x as f64 / scale;
    let fy = full_pos.y as f64 / scale;
    let fw = (full_size.width as f64 / scale) as i32;
    let fh = (full_size.height as f64 / scale) as i32;
    let x = (mx + local_x as f64)
        .clamp(fx, fx + (fw - w as i32).max(0) as f64);
    let y = (my + local_y as f64)
        .clamp(fy, fy + (fh - h as i32).max(0) as f64);
    (x, y)
}

/// Apply a theme-declared overlay size to the OS window, bottom-anchored.
///
/// Re-applies min/max size + set_size + recomputed bottom-anchored
/// position. On Linux, re-runs the WebKitGTK `size_request(1,1)` +
/// `toplevel.resize` lift so sizes below the 200×200 GTK default are
/// not clamped.
///
/// The focus policy (`set_accept_focus(false)`, `set_can_focus(false)`,
/// `set_focus_on_map(false)`, `Dock` type hint) is already applied at
/// `build_overlay_window` time. This function re-asserts it on Linux as
/// a belt-and-suspenders measure — calling `set_accept_focus(false)` on
/// an already-unfocusable window is a harmless no-op.
pub(crate) fn apply_overlay_size(
    window: &tauri::WebviewWindow,
    app: &AppHandle,
    position: OverlayPositionConfig,
    margin: i32,
    w: u32,
    h: u32,
) {
    let _ = window.set_min_size(Some(LogicalSize::new(w as f64, h as f64)));
    let _ = window.set_max_size(Some(LogicalSize::new(w as f64, h as f64)));
    let _ = window.set_size(LogicalSize::new(w as f64, h as f64));

    // Recompute bottom-anchored position so the window grows upward,
    // keeping the bottom edge fixed.
    let (x, y) = compute_position_for(app, position, margin, w, h);
    let _ = window.set_position(LogicalPosition::new(x, y));

    // On Linux, lift the WebKitGTK 200×200 default natural minimum so
    // the compositor respects per-theme sizes smaller than that.
    #[cfg(target_os = "linux")]
    {
        let _ = window.with_webview(move |webview| {
            use gtk::prelude::{Cast, GtkWindowExt, WidgetExt};
            let wv = webview.inner();
            wv.set_size_request(1, 1);
            if let Some(toplevel) = wv.toplevel() {
                if let Ok(gtk_window) = toplevel.downcast::<gtk::Window>() {
                    // CRITICAL: the window was built with min_inner_size ==
                    // max_inner_size == PILL (320×108), which bakes fixed
                    // WM_NORMAL_HINTS (min==max). Tauri's set_min_size/
                    // set_max_size above do NOT update those GTK geometry
                    // hints, so KWin/XWayland keeps enforcing 320×108 and the
                    // window never shrinks to the theme size (base_size moves
                    // but min/max don't). Re-pin the hints to (w, h) here so
                    // the compositor actually resizes the window.
                    let geo = gtk::gdk::Geometry::new(
                        w as i32, // min_width
                        h as i32, // min_height
                        w as i32, // max_width
                        h as i32, // max_height
                        w as i32, // base_width
                        h as i32, // base_height
                        1,        // width_inc
                        1,        // height_inc
                        0.0,      // min_aspect
                        0.0,      // max_aspect
                        gtk::gdk::Gravity::NorthWest,
                    );
                    gtk_window.set_geometry_hints(
                        None::<&gtk::Widget>,
                        Some(&geo),
                        gtk::gdk::WindowHints::MIN_SIZE | gtk::gdk::WindowHints::MAX_SIZE,
                    );
                    gtk_window.resize(w as i32, h as i32);
                    // Re-assert focus policy (already applied at build;
                    // these are harmless no-ops on an already-
                    // unfocusable window).
                    gtk_window.set_accept_focus(false);
                    gtk_window.set_can_focus(false);
                    gtk_window.set_focus_on_map(false);
                    gtk_window.set_type_hint(gtk::gdk::WindowTypeHint::Dock);
                }
            }
        });
        // Re-assert via Tauri's own set_size after the GTK-level fix.
        let _ = window.set_size(LogicalSize::new(w as f64, h as f64));
    }
}

impl OverlayBackend for WebviewOverlay {
    fn show(&self, state: OverlayState) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        if !state_shows_window(&state) {
            // Idle/Hidden never map the OS window; preview re-shows it
            // explicitly via `show_idle_preview_window` after the Idle event.
            self.hide();
            return;
        }
        crate::diagnostics::breadcrumbs::sites::overlay_state_transition();
        tracing::info!("webview: emit overlay state -> {state:?}");
        self.emit(events::STATE, &state);
        // Active states reveal the OS window as a click-through status surface:
        // clicks must reach the app underneath (theme preview is the separate
        // interactive/draggable-grip exception, see show_idle_preview_window).
        if let Some(w) = self.app.get_webview_window(&self.label) {
            set_click_through(&w, active_surface_click_through());
            let _ = show_os_overlay_window(&w);
        }
    }

    fn hide(&self) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        crate::diagnostics::breadcrumbs::sites::overlay_state_transition();
        tracing::info!("webview: emit overlay state -> Idle (hide)");
        self.emit(events::STATE, &OverlayState::Idle);
        // Idle hides the real OS window (not only the Idle event): the old
        // always-mapped idle strip sat on top of the desktop/app footer.
        if let Some(w) = self.app.get_webview_window(&self.label) {
            set_click_through(&w, CLICK_THROUGH);
            let _ = hide_os_overlay_window(&w);
        }
    }

    fn send_audio_level(&self, level: f32) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        self.emit(events::AUDIO_LEVEL, &level);
    }

    fn send_spectrum_bins(&self, bins: [f32; crate::audio::SPECTRUM_BARS]) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        self.emit(events::SPECTRUM_BINS, &bins.to_vec());
    }

    fn update_position(&self, x: i32, y: i32, width: u32, height: u32) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        let label = self.label.clone();
        let app = self.app.clone();
        let _ = app.clone().run_on_main_thread(move || {
            if let Some(w) = app.get_webview_window(&label) {
                let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
                let _ = w.set_size(tauri::PhysicalSize::new(width, height));
            }
        });
    }

    fn set_theme(&self, theme_name: &str) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        self.emit(events::THEME, &theme_name.to_string());
    }

    fn resize_for_theme(&self, size: Option<(u32, u32)>) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        let (w, h) = size.unwrap_or((PILL_WIDTH, PILL_HEIGHT));
        tracing::info!("webview: resize_for_theme -> {w}x{h}");
        if let Some(window) = self.app.get_webview_window(&self.label) {
            apply_overlay_size(
                &window,
                &self.app,
                self.position,
                self.margin,
                w,
                h,
            );
            // A user-dragged position wins over the bottom-anchored placement
            // apply_overlay_size just applied: re-pin to the dragged spot
            // (clamped to the monitor for the new size) so a theme change
            // doesn't snap the overlay back to its configured corner.
            if let Some((cx, cy)) = self.custom_pos {
                let (x, y) =
                    clamp_point_to_monitor(&self.app, cx as f64, cy as f64, w, h);
                let _ = window.set_position(LogicalPosition::new(x, y));
            }
        }
    }

    fn shutdown(&mut self) {
        // ONLY mark this backend instance inactive. Do NOT touch the OS
        // window here.
        //
        // The overlay window is a singleton keyed by `label` and is reused
        // across reinit (e.g. theme change). `reinit` does shutdown(old) +
        // create(new), and the old backend is also dropped (Drop ->
        // shutdown). If shutdown closed/hid the window, those hides —
        // dispatched async to the main thread — would run AFTER the new
        // backend has already reused and shown the same window on the
        // caller thread, leaving the overlay invisible.
        //
        // Actually hiding the window when the overlay is disabled is the
        // OverlayManager's job (`hide_overlay_window`), invoked only on the
        // enabled -> disabled transition.
        self.running.store(false, Ordering::SeqCst);
    }

    fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

impl Drop for WebviewOverlay {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ---- tests --------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_overlay_label_constant_is_stable() {
        // The label is part of the public contract with the frontend; freeze it.
        assert_eq!(OVERLAY_PANEL_LABEL, "overlay");
    }

    #[test]
    fn test_event_names_are_stable() {
        // Event names are part of the public contract with the frontend.
        assert_eq!(events::STATE, "overlay://state");
        assert_eq!(events::AUDIO_LEVEL, "overlay://audio-level");
        assert_eq!(events::SPECTRUM_BINS, "overlay://spectrum-bins");
        assert_eq!(events::THEME, "overlay://theme");
        assert_eq!(events::POINTER_INSIDE, "overlay://pointer-inside");
    }

    #[test]
    fn test_hover_point_in_rect() {
        use hover::point_in_rect;
        // 120x120 overlay at (696, 781): corners in, outside points out.
        assert!(point_in_rect(696.0, 781.0, 696.0, 781.0, 120.0, 120.0));
        assert!(point_in_rect(756.0, 841.0, 696.0, 781.0, 120.0, 120.0));
        assert!(!point_in_rect(816.0, 841.0, 696.0, 781.0, 120.0, 120.0));
        assert!(!point_in_rect(695.9, 841.0, 696.0, 781.0, 120.0, 120.0));
        assert!(!point_in_rect(756.0, 901.0, 696.0, 781.0, 120.0, 120.0));
    }

    #[test]
    fn test_hover_tracker_enter_ping_throttle_and_leave() {
        use hover::HoverTracker;
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let mut tr = HoverTracker::default();

        // First inside observation emits true immediately.
        assert_eq!(tr.observe(Some(true), t0), Some(true));
        // Still inside before PING_INTERVAL: no re-ping.
        assert_eq!(tr.observe(Some(true), t0 + Duration::from_millis(100)), None);
        // After PING_INTERVAL: re-ping true.
        assert_eq!(tr.observe(Some(true), t0 + Duration::from_millis(400)), Some(true));
        // Leaving emits false once; repeated outside observations are quiet.
        assert_eq!(tr.observe(Some(false), t0 + Duration::from_millis(450)), Some(false));
        assert_eq!(tr.observe(Some(false), t0 + Duration::from_millis(500)), None);
        // Re-entering emits true again immediately.
        assert_eq!(tr.observe(Some(true), t0 + Duration::from_millis(600)), Some(true));
    }

    #[test]
    fn test_hover_tracker_hidden_is_silent_and_resets_state() {
        use hover::HoverTracker;
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let mut tr = HoverTracker::default();

        // Hidden (None) emits nothing, even right after being inside.
        assert_eq!(tr.observe(Some(true), t0), Some(true));
        assert_eq!(tr.observe(None, t0 + Duration::from_millis(50)), None);
        assert_eq!(tr.observe(None, t0 + Duration::from_millis(100)), None);

        // Visible again, pointer outside: one false to drop stale handles…
        assert_eq!(tr.observe(Some(false), t0 + Duration::from_millis(200)), Some(false));
        // …then inside shows them again without waiting for the throttle.
        assert_eq!(tr.observe(Some(true), t0 + Duration::from_millis(250)), Some(true));
    }

    #[test]
    fn test_overlay_idle_and_hidden_states_keep_os_window_hidden() {
        assert!(!state_shows_window(&OverlayState::Idle));
        assert!(!state_shows_window(&OverlayState::Hidden));
    }

    #[test]
    fn test_overlay_active_states_show_os_window() {
        assert!(state_shows_window(&OverlayState::Recording));
        assert!(state_shows_window(&OverlayState::Transcribing));
        assert!(state_shows_window(&OverlayState::Queued(2)));
    }

    #[test]
    fn test_overlay_click_through_policy_visible_vs_preview() {
        // Visible REC/Transcribing/Queued status surfaces are click-through:
        // clicks pass to the application underneath.
        assert!(active_surface_click_through());
        const _: () = assert!(CLICK_THROUGH);
        for state in [
            OverlayState::Recording,
            OverlayState::Transcribing,
            OverlayState::Queued(1),
        ] {
            assert!(state_shows_window(&state));
        }
        // Theme preview is the one interactive visible surface so the
        // drag/resize grips can receive pointer input.
        assert!(!preview_surface_click_through());
        const _: () = assert!(!PREVIEW_INTERACTIVE);
    }

    #[test]
    fn test_overlay_defaults_are_canonical_and_legacy_profile_stays_valid() {
        // Canonical defaults live in voxis-core consts; Task 1 owns the
        // fresh-profile==AppConfig::default regression, here we freeze the
        // overlay-side constants and the legacy profile compatibility.
        assert_eq!(crate::config::DEFAULT_OVERLAY_POSITION, "bottom_center");
        assert_eq!(crate::config::DEFAULT_OVERLAY_THEME, "metaballs3d");
        assert!(matches!(
            OverlayPositionConfig::parse("bottom_center"),
            OverlayPositionConfig::BottomCenter
        ));
        // Old profiles stored `bottom_left`; it remains a valid placement.
        assert!(matches!(
            OverlayPositionConfig::parse("bottom_left"),
            OverlayPositionConfig::BottomLeft
        ));

        // Old profiles could also select the `default` (bars) theme; it must
        // remain a valid builtin alongside the canonical metaballs3d.
        let user = tempfile::tempdir().unwrap();
        let builtin_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("themes");
        let loader = crate::theme_engine::ThemeEngineLoader::with_builtin(
            Box::new(crate::theme_engine::DirSource::new(builtin_dir)),
            user.path().to_path_buf(),
        );
        let manifests = loader.scan().unwrap();
        let ids: Vec<&str> = manifests.iter().map(|m| m.id.as_str()).collect();
        assert!(
            ids.contains(&"default"),
            "legacy 'default' overlay theme must stay valid, got: {ids:?}"
        );
        assert!(
            ids.contains(&"metaballs3d"),
            "canonical 'metaballs3d' overlay theme must stay valid, got: {ids:?}"
        );
    }
}

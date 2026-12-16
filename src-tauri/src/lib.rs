//! Voice Tauri library - voice dictation app.
//!
//! Architecture:
//! - config: AppConfig struct and validation
//! - storage: File-based storage (INI, MD, TXT, JSON)
//! - overlay: Overlay window management
//! - tray: System tray icon and menu
//! - audio: Audio recording using cpal
//! - transcription: Groq Whisper API client
//! - output: Clipboard and auto-typing
//! - hotkey: Low-level keyboard input via rdev
//! - orchestrator: Workflow coordination (recording -> transcription -> output)
//! - commands: Tauri commands exposed to frontend
//! - setup: Application initialization and configuration

pub mod audio;
pub mod audio_feedback;
pub mod commands;
pub mod config;
pub mod diagnostics;
pub mod error;
pub mod hotkey;
pub mod learning;
pub mod llm;
pub mod orchestrator;
pub mod output;
pub mod overlay;
pub mod overlay_native;
pub mod permissions;
pub mod profile_share;
pub mod setup;
pub mod shortcut;
pub mod storage;
pub mod theme_engine;
pub mod transcription;
pub mod tray;

use std::sync::{Arc, OnceLock};

use audio::AudioRecorder;
use hotkey::HotkeyListener;
use orchestrator::Orchestrator;
use output::OutputHandler;
use tokio::sync::Mutex;

static TAURI_ASYNC_RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

fn build_tauri_async_runtime_with_altstack() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .thread_name("voxis-async-runtime")
        .enable_all()
        .on_thread_start(|| {
            crate::diagnostics::fatal::install_thread_altstack_best_effort();
        })
        .build()
}

fn install_tauri_async_runtime_with_altstack() {
    let runtime = build_tauri_async_runtime_with_altstack()
        .expect("failed to build Tauri async runtime with fatal-diagnostics altstack hook");
    let handle = runtime.handle().clone();
    TAURI_ASYNC_RUNTIME
        .set(runtime)
        .unwrap_or_else(|_| panic!("Tauri async runtime initialized more than once"));
    tauri::async_runtime::set(handle);
}

// =============================================================================
// Domain-specific State structs (SRP: each state handles one domain)
// =============================================================================

/// Audio recording state (SRP: audio management only).
pub struct AudioState {
    pub recorder: Arc<AudioRecorder>,
    /// Pending audio data from recording, awaiting transcription.
    pub pending_audio: Arc<std::sync::Mutex<Option<Vec<u8>>>>,
    /// Spectrum analyzer for FFT visualization.
    pub spectrum_analyzer: Arc<std::sync::Mutex<audio::SpectrumAnalyzer>>,
}

/// Text output state (SRP: output handling only).
pub struct OutputState {
    pub output: Arc<OutputHandler>,
}

/// Orchestrator state (SRP: workflow coordination only).
pub struct OrchestratorState {
    pub orchestrator: Arc<Orchestrator>,
}

/// Hotkey listener state (SRP: hotkey management only).
pub struct HotkeyState {
    pub hotkey_listener: Arc<Mutex<HotkeyListener>>,
}

/// Build the specta Builder that mirrors the subset of Tauri commands we want
/// type-checked from the frontend. KISS: starts with five commands; expand as
/// the rest of the surface is migrated. This is intentionally separate from the
/// real Tauri `invoke_handler` (see `setup::command_handler`) so we can grow
/// specta coverage incrementally without breaking runtime command dispatch.
pub fn specta_bindings_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new().commands(tauri_specta::collect_commands![
        // config
        crate::commands::config::get_config,
        crate::commands::config::save_config,
        // app lifecycle
        crate::commands::app::quit_app,
        // history
        crate::commands::history::get_history,
        crate::commands::history::add_history_entry,
        crate::commands::history::clear_history,
        crate::commands::history::delete_history_entry,
        crate::commands::history::search_history,
        // dictionary
        crate::commands::dictionary::get_dictionary,
        crate::commands::dictionary::add_dictionary_entry,
        crate::commands::dictionary::delete_dictionary_entry,
        crate::commands::dictionary::update_dictionary_entry,
        // debug
        crate::commands::debug::get_debug_entries,
        crate::commands::debug::clear_debug,
        crate::commands::debug::get_debug_dir,
        crate::commands::debug::debug_set_handy_theme,
        crate::commands::debug::debug_set_overlay_state,
        crate::commands::debug::debug_emit_spectrum,
        crate::commands::debug::debug_emit_silence,
        // diagnostics
        crate::commands::diagnostics::export_diagnostics,
        crate::commands::diagnostics::get_crash_diagnostics,
        // update check
        crate::commands::update_check::check_for_update,
        // failed transcriptions
        crate::commands::failed::get_failed_transcriptions,
        crate::commands::failed::dismiss_failed_transcription,
        crate::commands::failed::retry_transcription,
        // profile share (QR/LAN + file export)
        crate::commands::profile_share::start_profile_share,
        crate::commands::profile_share::stop_profile_share,
        crate::commands::profile_share::list_share_interfaces,
        crate::commands::profile_share::export_profile_file,
        // permissions
        crate::commands::permissions::check_permissions,
        crate::commands::permissions::check_secure_input,
        crate::commands::permissions::open_permission_settings,
        crate::commands::permissions::request_microphone_permission,
        crate::commands::permissions::request_accessibility_permission,
        crate::commands::permissions::restart_app,
        crate::commands::permissions::bring_to_front,
        // providers
        crate::commands::providers::get_llm_providers,
        crate::commands::providers::add_llm_provider,
        crate::commands::providers::remove_llm_provider,
        crate::commands::providers::update_llm_provider,
        crate::commands::prompts::list_llm_prompts,
        crate::commands::prompts::create_llm_prompt,
        crate::commands::prompts::update_llm_prompt,
        crate::commands::prompts::delete_llm_prompt,
        crate::commands::prompts::get_active_llm_prompt_id,
        crate::commands::prompts::set_active_llm_prompt_id,
        crate::commands::shortcut_bindings::list_shortcut_bindings,
        crate::commands::shortcut_bindings::update_shortcut_binding,
        crate::commands::shortcut_bindings::reset_shortcut_binding,
        // local ASR models
        crate::commands::local_models::local_models_list,
        crate::commands::local_models::local_catalog_refresh,
        crate::commands::local_models::local_model_install,
        crate::commands::local_models::local_model_install_cancel,
        crate::commands::local_models::local_model_import,
        crate::commands::local_models::local_model_remove,
        crate::commands::local_models::local_model_set_active,
        crate::commands::local_models::local_model_verify,
        crate::commands::onboarding::is_first_run,
        crate::commands::onboarding::mark_first_run_complete,
        crate::commands::onboarding::onboarding_probe_capture,
        // overlay
        crate::commands::overlay::show_overlay,
        crate::commands::overlay::hide_overlay,
        crate::commands::overlay::update_overlay_position,
        crate::commands::overlay::get_overlay_state,
        crate::commands::overlay::get_current_overlay_theme,
        crate::commands::overlay::get_visualization_themes,
        crate::commands::overlay::validate_visualization_theme,
        crate::commands::overlay::get_themes_dir,
        crate::commands::overlay::export_builtin_theme,
        crate::commands::overlay::reload_visualization_themes,
        crate::commands::overlay::preview_visualization_theme,
        crate::commands::overlay::read_theme_script,
        crate::commands::overlay::get_theme_manifest,
        crate::commands::overlay::debug_log_overlay,
        crate::commands::overlay::move_overlay_window,
        crate::commands::overlay::get_overlay_window_position,
        crate::commands::overlay::set_overlay_custom_position,
        crate::commands::overlay::clear_overlay_custom_position,
        crate::commands::overlay::set_overlay_custom_size,
        crate::commands::overlay::clear_overlay_custom_size,
        crate::commands::overlay::resize_overlay_window,
        // recording
        crate::commands::recording::list_audio_devices,
        crate::commands::recording::start_recording,
        crate::commands::recording::stop_recording,
        crate::commands::recording::get_recording_status,
        crate::commands::recording::get_audio_level,
        crate::commands::recording::get_spectrum_bins,
        crate::commands::recording::transcribe_audio,
        crate::commands::recording::copy_to_clipboard,
        crate::commands::recording::type_text,
        crate::commands::recording::manual_start_recording,
        crate::commands::recording::manual_stop_recording,
        crate::commands::recording::cancel_operation,
        // suggestions
        crate::commands::suggestions::get_pending_suggestions,
        crate::commands::suggestions::get_pending_count,
        crate::commands::suggestions::approve_suggestion,
        crate::commands::suggestions::approve_suggestion_by_source,
        crate::commands::suggestions::reject_suggestion,
        crate::commands::suggestions::reject_suggestion_by_source,
        crate::commands::suggestions::reprocess_history_for_suggestions,
    ])
}

/// Initialize and run the Tauri application.
pub fn run() {
    install_tauri_async_runtime_with_altstack();
    diagnostics::breadcrumbs::init();

    // Migrate user data before logging creates the new config directory.
    // Fail closed (per rename plan): never start with empty defaults while
    // legacy data exists. Logging is not up yet, so surface a detailed reason
    // on stderr including both paths and the OS error.
    if let Err(error) = storage::paths::migrate_legacy_config_dir() {
        let base = dirs::config_dir().unwrap_or_default();
        eprintln!(
            "failed to migrate legacy application data from {} to {}: {error}",
            base.join(storage::paths::LEGACY_CONFIG_DIR).display(),
            base.join(storage::paths::APP_CONFIG_DIR).display(),
        );
        std::process::exit(1);
    }

    // Initialize X11 thread safety before any X11/GTK operations (Linux only).
    #[cfg(target_os = "linux")]
    setup::init_x11_threads();

    // Initialize logging
    setup::init_logging();

    // Single-instance (offline fallback, no tauri-plugin-single-instance):
    // if another instance is already running, ask it to show its window and
    // exit instead of starting a second process (and never kill the old one).
    // Runs before heartbeat/diagnostics writers so a handed-off second launch
    // never touches the running instance's crash evidence.
    if let Some(config_dir) = storage::paths::app_config_dir() {
        if setup::handoff_to_existing_instance(&config_dir) {
            tracing::info!("Existing Voxis instance is running; requested it to show its window");
            return;
        }
    }

    diagnostics::fatal::install();
    diagnostics::heartbeat::log_previous_unclean_shutdown_once();
    diagnostics::heartbeat::spawn_background_writer();

    tracing::info!("Starting Voice app...");

    // Specta TypeScript bindings: parallel builder used for type generation only.
    // The real invoke_handler is still produced by setup::command_handler() so the
    // entire command surface keeps working unchanged. In debug builds we re-export
    // bindings.ts whenever the app starts (cheap incremental task, gated by
    // debug_assertions so it never runs in release).
    #[cfg(debug_assertions)]
    {
        use specta_typescript::{BigIntExportBehavior, Typescript};
        // `@ts-nocheck` skips strict-mode unused-import errors for the generated
        // helpers (TAURI_CHANNEL, __makeEvents__) that specta emits unconditionally.
        let ts = Typescript::default()
            .bigint(BigIntExportBehavior::Number)
            .header("// @ts-nocheck\n");
        if let Err(e) = specta_bindings_builder().export(ts, "../src/bindings.ts") {
            tracing::warn!("Failed to export specta TypeScript bindings: {}", e);
        }
    }

    let builder = tauri::Builder::default()
        .manage(commands::local_models::LocalModelDownloads::default())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_dialog::init());

    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_plugin_macos_permissions::init());

    diagnostics::breadcrumbs::sites::tauri_build_pre();
    let app = builder
        .setup(setup::configure_app)
        .on_window_event(setup::handle_window_event)
        .invoke_handler(setup::command_handler())
        .build(tauri::generate_context!())
        .expect("error while building tauri application");
    diagnostics::breadcrumbs::sites::tauri_build_post();

    app.run(|_app_handle, event| match event {
        tauri::RunEvent::Exit => {
            setup::cleanup_instance_files();
            diagnostics::heartbeat::write_clean_shutdown_marker();
        }
        tauri::RunEvent::ExitRequested { .. } => {
            diagnostics::heartbeat::write_clean_shutdown_marker();
        }
        // Esc hides the main window (removes it from the Dock/taskbar). Without a
        // Reopen handler, clicking the Dock icon afterwards does nothing — the
        // window only came back via the tray "Show". On macOS a Dock-icon click
        // on a hidden app sends RunEvent::Reopen; re-show + focus the main window
        // (same logic as the tray Show menu item) so the Dock icon works too.
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => {
            setup::show_main_window(_app_handle);
        }
        _ => {}
    });
}

#[cfg(all(test, unix))]
mod fatal_async_runtime_tests {
    use super::build_tauri_async_runtime_with_altstack;

    fn current_thread_has_altstack() -> bool {
        // SAFETY: A zeroed stack_t is valid output storage for the query-only
        // sigaltstack call below.
        let mut old_stack: libc::stack_t = unsafe { std::mem::zeroed() };
        // SAFETY: Passing NULL as the new stack and a valid output pointer is
        // the POSIX query form of sigaltstack(2); it does not install/modify.
        let rc = unsafe { libc::sigaltstack(std::ptr::null(), &mut old_stack) };
        rc == 0 && (old_stack.ss_flags & libc::SS_DISABLE) == 0 && old_stack.ss_size > 0
    }

    #[test]
    fn fatal_async_runtime_worker_threads_install_altstack_on_thread_start() {
        let runtime = build_tauri_async_runtime_with_altstack().expect("build test runtime");
        let (thread_name, has_altstack) = runtime.block_on(async {
            tokio::spawn(async {
                let thread_name = std::thread::current().name().unwrap_or("").to_owned();
                (thread_name, current_thread_has_altstack())
            })
            .await
            .expect("worker task should complete")
        });

        assert_eq!(thread_name, "voxis-async-runtime");
        assert!(has_altstack, "runtime worker thread should have sigaltstack");
    }
}

#[cfg(test)]
mod bindings_export_tests {
    //! Forces specta bindings to regenerate on every `cargo test` run.
    //!
    //! Keeping the export inside a test guarantees that:
    //! 1. `src/bindings.ts` stays in sync with Rust command/type signatures.
    //! 2. CI fails (via dirty git tree check) when a developer forgets to
    //!    commit a regenerated bindings file.
    //!
    //! The test only runs in debug builds; the production path stays in
    //! `run()` gated by `cfg(debug_assertions)` for dev-server workflows.

    use super::specta_bindings_builder;
    use specta_typescript::{BigIntExportBehavior, Typescript};

    #[test]
    fn exports_typescript_bindings() {
        // Resolve path relative to the src-tauri crate so the test works from
        // any working directory (cargo runs tests from the crate root).
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let output = std::path::Path::new(manifest_dir).join("../src/bindings.ts");

        // Map i64/u64 -> TS `number`. JS losslessly stores integers up to 2^53,
        // which covers all id-like fields we currently expose.
        // `@ts-nocheck` skips strict-mode unused-import errors for specta helpers.
        let ts = Typescript::default()
            .bigint(BigIntExportBehavior::Number)
            .header("// @ts-nocheck\n");
        specta_bindings_builder()
            .export(ts, &output)
            .expect("specta bindings export failed");

        assert!(
            output.exists(),
            "bindings.ts was not written to {}",
            output.display()
        );
    }
}

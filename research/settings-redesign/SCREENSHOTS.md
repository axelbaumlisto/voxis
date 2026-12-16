# Settings Screenshots

Captured with Playwright (Chromium) against the real `SettingsPage` with mocked Tauri IPC (pattern from `e2e/settings.spec.ts`, `e2e/settings-save.spec.ts`, and `e2e/local-models.spec.ts` / `e2e/helpers/tauriMock.ts`). Locale: English (`en`). Platform mock: macOS. Viewport: 1200×900, `deviceScaleFactor: 1`.

Temp spec used for capture was deleted after running; only this directory was added to the repo.

Mock `local_models_list` states used (so every local-model card state is visible):
- `gigaam-v4-rnnt-int8`: installed, verified, `update_available: true` (cloud: inactive with Select; local: `is_active: true` showing "Active")
- `whisper-large-v3-turbo-int8`: `downloading` at 50% (progress bar + Cancel)
- `whisper-large-v3-int8`: `not_installed` (Download) — synthetic third catalog entry for the not-installed state
- `imported-gigaam-finetune`: installed, `verified: false` (user/imported model, shows Select/Verify/Delete)
- `whisper-small-ru-custom`: `broken`, reason "Missing file: encoder.onnx" (user/imported model)

Full-page captures (`00`, `10`) temporarily override the inner scroll container (`.layout`/`.main-content`/`.settings-page` height auto, overflow visible) so `page.screenshot({ fullPage: true })` includes all content while keeping the 1200×900 viewport layout width. Section captures use `locator('.settings-section').screenshot()` after `align-self: start` to exclude grid-row stretch whitespace.

All files are PNG, non-blank (multiple colors, RGB), dimensions > 100px, sizes 20 KB–560 KB.

| file | dimensions | size (bytes) | caption |
|---|---|---|---|
| `00-settings-full.png` | 1200 × 3416 | 532635 | Full Settings page in Cloud mode (EN): all 8 sections in 3-column grid; Provider shows Cloud source, 5 local-model cards (installed+verified+update, downloading 50%, not installed, installed unverified, broken), import form and cloud fields; header shows active "Downloading Whisper large-v3-turbo (multilingual, int8) 50%" indicator. |
| `01-provider.png` | 379 × 1750 | 143321 | Provider section (cloud): Transcription source Cloud/Local buttons, local models list with all card states, import form, informational Provider select (Groq), masked API Key, Model, Language, Custom Endpoint URL + self-hosted preset button. |
| `02-recording.png` | 380 × 1061 | 82098 | Recording section: Hotkey (Right ⌃ on macOS mock), Hold Threshold 300, Silence auto-stop 60000, Max recording length 600000, Shortcut bindings table (Transcribe alt_r / Transcribe + LLM post-process ctrl+alt_r, Combo inputs + Reset), Activation mode Hold, Always-on microphone off, Audio Device Default. |
| `03-output.png` | 379 × 744 | 59797 | Output section: Auto-type on, Auto-enter off, Append trailing space off, Translate to English off, Auto-submit Off, Audio feedback (disabled, volume 60%), Typing Delay 12, Notifications on, Paste Shortcuts (Ctrl+Shift+V checked). |
| `04-overlay.png` | 379 × 532 | 31583 | Overlay section: Enabled on, Position Bottom Center, Size Medium, Margin 30, Audio Sensitivity Medium (800), Theme Metaballs 3D with Preview/Reload+Preview/Export to edit, Overlay (backend) switch on. |
| `05-vad.png` | 380 × 384 | 25643 | VAD section: Voice Activity Detection Off (no filtering), Onset 3, Hangover 5, Prefill 6. |
| `06-llm.png` | 379 × 621 | 36003 | LLM section: Enable LLM off, LLM Provider Groq with actions, LLM Model Llama 3.3 70B Versatile, readonly API URL, LLM API Key empty placeholder, active prompt "Grammar fix" with two prompt rows and create control. |
| `07-history.png` | 379 × 242 | 20236 | History section: History retention "Never (keep everything)", Recent limit 100. |
| `08-advanced.png` | 380 × 710 | 55343 | Advanced section: Text Processing on, Debug Mode off, Display Backend Auto, Export Diagnostics button, Check for Updates button, Share profile to device (interface en0, Start, export path/passphrase/Export button). Crash Diagnostics hidden (mock `get_crash_diagnostics` has `settings_notice: null`). |
| `09-provider-local.png` | 379 × 1235 | 100464 | Provider section in Local mode: Local (on-device) selected, GigaAM active + installed + verified + Update available, Whisper downloading 50%, Whisper not installed, imported installed unverified, broken user model; Import form; Language Auto-detect (filtered gating context); cloud-only fields hidden. |
| `10-settings-local-full.png` | 1200 × 2901 | 479798 | Full Settings page in Local mode: 8 sections; cloud-only Provider fields absent, GigaAM shown Active, Translate to English disabled with local-gating note in Output, header download indicator visible. |

Notes:
- Crash Diagnostics row is absent from `08-advanced.png` because `CrashDiagnosticsStatus` returns `null` unless `get_crash_diagnostics` includes a non-null `settings_notice` (default no-crash state).
- Local mode `09`/`10` use `active_provider: "local"`, `local_backend: "gigaam-v4-rnnt-int8"` and mark GigaAM `is_active: true`; `local_models_list` still includes a downloading model, so card action buttons render disabled in that state (matches component logic `anyInstalling`).

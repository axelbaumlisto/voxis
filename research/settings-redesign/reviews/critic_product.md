# Product/Simplicity Critique — Settings Redesign (KISS / Progressive Disclosure)

**Role:** product critic · **Status:** v2 (verified against sources + screenshot captions)
**Sources:** SETTINGS_INVENTORY.md, SCREENSHOTS.md, screenshots/ (captions — image rendering unavailable in this session, so visual judgments rest on the documented captions, dimensions, and card states), settingsRegistry.ts, config/mod.rs, en.json (spot-verified).

> Note on evidence: every "dead control" claim below was spot-verified in source. E.g. `src-tauri/src` has zero non-test reads of `auto_enter`, `typing_delay`, `notifications`, `backend`, `text_processing` — only `storage/config_sqlite.rs:195-256` persistence and a test assertion at `commands/config.rs:128`. `cloud_provider` routing confession is verbatim at `settingsRegistry.ts:111-122`. `shortcut_bindings` copy literally calls the single Hotkey "stays for back-compat" (`en.json:188`).

---

## 1. What a user of a dictation app actually needs

A dictation app's job: press key → talk → text appears. A user opens Settings for
exactly four jobs, in order of frequency:

1. **Set up once** (first 10 minutes): provider (Cloud vs Local), API key / model install, hotkey, language.
2. **Fix an occasional annoyance** (monthly): mic device (`audio_device`), overlay position/theme, output behavior (Enter via `auto_submit_key`, trailing space), hold vs toggle (`hotkey_mode`).
3. **Tune power behavior** (rarely, and only after reading docs): VAD, LLM post-processing, retention, self-hosted endpoint.
4. **Debug with the developer** (once, when something breaks): diagnostics, debug mode, backend overrides.

The full page is 3416 px tall at 1200 px wide (screenshot `00-settings-full.png`) — **47 cards in 8 sections** for an app whose core interaction is one hotkey. That is the headline number: the default view must shrink to roughly a third of that. Everything in bucket 4 has no business being a card in the main grid, and several cards in buckets 1–3 are zombies that don't work at all (see §3).

## 2. Ranking of all 47 registry entries

### Must-have top-level (visible by default — target ~15 cards)

`active_provider` correctly opens the page (first registry entry, custom `local-models-panel`; it's the product's defining new capability).

| Setting | Why |
|---|---|
| `active_provider` (Cloud/Local + local models panel) | The product's defining new capability. Top of page, first section. |
| `api_key` | Required for Cloud to work. |
| `model` (cloud) | Frequently consulted (turbo vs large trade-off). |
| `hotkey` | The single most-changed setting in any hotkey app. |
| `hotkey_mode` (hold/toggle) | Real ergonomic preference, discoverable. |
| `language` | Core to transcription quality; keep top-level. |
| `audio_device` | Standard "mic" setting; users look for it by name. |
| `translate_to_english` | High-value, understandable switch. |
| `auto_type` / `auto_submit_key` / `append_trailing_space` | Output behavior users actually tweak. |
| `overlay.enabled` / `overlay.position` / `overlay.theme` | Overlay is a visible, beloved feature; position/theme are normal personalization. |
| `retention_period` | Privacy-relevant; deserves visibility (move `retention_limit` inline/conditional). |
| `check_for_update` | Belongs top-level (it's a normal user action, not "advanced"). |

### Expert → Advanced (target ~17 cards, collapsed by default)

Validation caveat for the move: several Advanced timers are **unvalidated server-side** (`hotkey_hold_ms` is intentionally unvalidated per `guard.rs:392`; `vad.*`, `overlay.*`, `retention_*` have no `validate_config` coverage — inventory §2.3). When moving them behind an Advanced disclosure, the UI must carry the valid ranges inline (as `silence_timeout_ms`'s description already does, `en.json:184`), because hidden unvalidated inputs fail silently.

| Setting | Why advanced |
|---|---|
| `vad.*` (backend, onset, hangover, prefill) | Frames-level DSP tuning; meaningless to 99% of users. |
| `overlay.margin`, `overlay.audio_boost` | Pixel/sensitivity tuning; audio_boost currently has **no runtime effect** (inventory §4.2). |
| `hotkey_hold_ms`, `silence_timeout_ms`, `max_recording_ms`, `min_recording_ms` (not in UI) | Safety-net timers with fine-print semantics ("10 s rolling window", "N + 10 s"). |
| `shortcut_bindings` | Power feature (two bindings, free-text combos); keep but hide behind Advanced. |
| `llm.*` (enabled, provider, api_key, prompts) | Entire LLM section is opt-in post-processing — collapse to one "Post-processing (AI cleanup)" row or move wholesale to Advanced. |
| `typing_delay` | Milliseconds-level tweak; also **not consumed at runtime** (hardcoded 12). |
| `backend` (display server) | X11/Wayland platform override — developer territory. |
| `debug`, `export_diagnostics`, `crash_diagnostics_status` | Troubleshooting. Group under one "Troubleshooting" block in Advanced. |
| `api_url_override` | Self-hosted/power-user; keep in Advanced (it's already labeled "(Advanced)"). |
| `always_on_microphone` | Latency micro-optimization with platform caveats → Advanced. |
| `paste_shortcuts` | Linux-only workaround → Advanced (or auto-hide on non-Linux). |
| `profile_share` | Rare multi-device sync → Advanced. |
| `notifications` | Reasonable top-level candidate, but currently **not consumed at runtime** — fix the backend or remove first. |
| `audio_feedback` | Borderline; keep top-level as one compact row (beeps on/off + volume). |

## 3. Settings whose meaning was lost / broken — disposition table

| Setting | Problem (from inventory) | Disposition |
|---|---|---|
| `cloud_provider` | **Informational only** — routing ignores it entirely; description literally confesses "An informational label only… regardless of this selection." | **Remove from UI.** Derive the displayed provider name from `api_url_override` (custom → show URL host; else "Groq"). Keep field in config for failed-audio label only. |
| `overlay.size` | Read into `CreateOverlayParams` but `create_overlay` never consumes it; theme manifest wins. "Compatibility" zombie. | **Remove from UI.** If a size control is ever wanted, it should come from the theme manifest (per-theme), not a global select. |
| `auto_enter` | Superseded by `auto_submit_key` (which covers Enter, Cmd+Enter, Shift+Enter, Off). `auto_enter` has **zero runtime reads**. | **Remove from UI** (and ideally deprecate the field; migrate `auto_enter=true` → `auto_submit_key="enter"` on load). |
| `overlay.backend` | Legacy: anything ≠ "none" routes to webview; the switch is a disguised on/off for the overlay that duplicates `overlay.enabled`. | **Remove from UI.** Keep `overlay.enabled` as the single switch. Migration: `backend=="none"` → `overlay.enabled=false`. |
| `vad.backend` vs `vad.enabled` | Confusion: `enabled=true` by default but backend="none" means VAD is off; `enabled` has no UI. Users see "Voice Activity Detection: Off" while config says enabled. | **Re-explain / collapse:** one switch "Filter silence before transcription" that writes `vad.backend` (`none` ↔ last non-none choice). Stop exposing `enabled`. Move frames tuning to Advanced with a "(advanced)" label. |
| `local_backend` | Legacy ids `mlx`/`faster-whisper`/`whisper_cpp` resolve to ModelNotInstalled; value is now managed entirely by the local-models panel. | **Auto-derived.** Not user-facing; the model card selection writes it. Ensure it's never surfaced as its own control. |
| `text_processing` | Zero runtime consumers (inventory §4.3) — a switch that does nothing. | **Remove from UI** until the backend honors it (or wire it up). A dead switch erodes trust. |
| `notifications` | Zero runtime consumers — switch does nothing. | Same as above: **remove or fix backend.** |
| `typing_delay` | Zero runtime consumers (hardcoded 12). | **Remove from UI.** |
| `history_days` | Validated but unused (retention uses `retention_period`/`retention_limit`); already unexposed. | Keep it unexposed; delete from schema eventually. |
| `overlay.audio_boost` | Labeled "Audio Sensitivity" but has no runtime effect (`set_audio_boost` has no callers). | If it can't be wired up, **remove**; otherwise it stays Advanced-only. |
| `overlay.backend` label | Registry raw label "Backend" vs locale "Show the on-screen indicator" — identity crisis between an enum and a switch. | Moot once removed. |
| `vad.prefill_frames` | Placeholder says 2, default/description say 6 — incoherent copy (inventory §1.5). | Fix copy (6) or drop with the rest of VAD frames. |
| `localGating` notes | Good pattern worth keeping: model-capability gating with explanatory notes (`en.json:142`) is the right way to explain *why* a control is disabled. Reuse it for VAD/LLM instead of hiding state. | — |
| `llm.api_key` | Placeholder promises "Leave empty to use main API key" but `build_llm_provider` (`llm/provider/mod.rs:52-65`) only uses `llm.api_key`; the top-level fallback exists only in batch suggestions (`commands/suggestions.rs:107-119`). | **Fix copy** ("Optional: separate key for the AI provider") or implement the fallback. |
| `shortcut_bindings` description | Calls the single Hotkey "legacy" while both remain editable — two overlapping hotkey systems visible. | Rename Hotkey → "Push-to-talk key" and make it clearly the simple path; Shortcut bindings → "Custom shortcuts (advanced)". |
| `retention_period` copy | "preserve_limit" leaks internal enum name into the label ("Only the N most recent"). | Fine, but tie the `retention_limit` input to be conditionally visible. |

## 4. Proposed target structure (6 sections + Advanced)

```
1. Transcription          active_provider (Cloud/Local + models panel),
                          api_key, model, language, translate_to_english,
                          api_url_override (collapsed row: "Self-hosted endpoint…")
2. Recording & Hotkey     hotkey, hotkey_mode, audio_device
3. Output                 auto_type, auto_submit_key, append_trailing_space,
                          audio_feedback (compact)
4. Overlay                enabled, position, theme
5. Privacy & History      retention_period (+ conditional retention_limit)
6. About                  check_for_update, version, profile_share (collapsed)
Advanced (collapsed by default):
  • Shortcuts: shortcut_bindings
  • Recording limits: silence_timeout_ms, max_recording_ms, hotkey_hold_ms, always_on_microphone
  • Silence filtering (VAD): switch + onset/hangover/prefill
  • AI post-processing: llm.enabled, provider, api_key, prompts
  • Platform: backend (display server), paste_shortcuts
  • Troubleshooting: debug, export_diagnostics, crash_diagnostics_status
```

Defaults: all default values stay as-is (they're sane). The default *view* shows ~15 settings instead of 47; Advanced shows ~17; **~9 are removed entirely** (§4 prune list). Advanced should be a single collapsed section with internal group headers, not a flat grid — its current flat 7-card layout (screenshot `08-advanced.png`) already mixes "Text Processing" (a dead switch) with "Export Diagnostics" at the same visual rank.

### Minimal-prune list (remove from UI, keep in config for migration)
1. `cloud_provider` (informational; auto-derive display)
2. `auto_enter` (superseded; migrate true→enter)
3. `overlay.backend` (dup of overlay.enabled; migrate none→disabled)
4. `overlay.size` (no runtime effect)
5. `overlay.audio_boost` (no runtime effect) — or wire it up and keep in Advanced
6. `text_processing` (dead switch) — remove until functional
7. `notifications` (dead switch) — remove until functional
8. `typing_delay` (dead, hardcoded)
9. `vad.*` frames (onset/hangover/prefill) → Advanced-only, fix prefill copy

## 5. Copy suggestions

| Current | Problem | Suggested |
|---|---|---|
| "Transcription source" | Vague | "Engine" or keep, but label buttons "Cloud (fast, requires API key)" / "On-device (private)" |
| "Provider" (informational select) | Lies by existing | Remove; show a read-only line: "Serving requests via: Groq (default)" or the custom host |
| "Voice Activity Detection" | Jargon + enabled/backend mismatch | "Ignore silence" — Off / Basic (mic level) / Smart (AI model) |
| "Hold Threshold (ms)" | Numbers-first | "Tap vs hold sensitivity" or move to Advanced as-is |
| "Activation mode: Hold (legacy)" | "legacy" scares users; hold is a fine default | "Hold to talk" / "Tap to start & stop" |
| "Always-on microphone: Keep microphone capture warm" | Warm = jargon | "Faster recording start (keeps mic active in background)" + battery note |
| "Audio Sensitivity" (no effect) | Misleading | Remove, or "Waveform reactivity" in Advanced with honest caveat |
| "Auto-submit after typing" | OK | Keep; maybe "Press Enter after dictation" with sublabel naming the key |
| "Typing Delay (ms)" | Meaningless + dead | Remove |
| "Display Backend: auto/x11/wayland" | No description wired | "Display server (Linux troubleshooting only)" |
| "Custom Endpoint URL (Advanced)" | OK | Keep, but hide behind a "Use my own transcription server" disclosure link |
| `llm.api_key` placeholder | False promise | "Optional: separate key for the AI provider" |
| "Prompt templates" | Developer-speak | "AI cleanup instructions" with example chips (Grammar fix / Meeting notes / Translate) |

## 6. Priorities

**P0 — trust fixes (dead/misleading controls):** remove or repair `text_processing`, `notifications`, `typing_delay`, `overlay.audio_boost`; remove `cloud_provider` (it admits it does nothing).
**P1 — dedupe/confusion:** `auto_enter`→`auto_submit_key`, `overlay.backend`→`overlay.enabled`, VAD enabled/backend collapse, `shortcut_bindings` vs `hotkey` naming.
**P2 — progressive disclosure:** 6-section default view + collapsed Advanced; move VAD/LLM/limits/platform/troubleshooting down.
**P3 — copy polish:** the label table in §5.

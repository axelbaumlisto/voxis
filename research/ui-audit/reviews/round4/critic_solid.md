# Round-5 SOLID / architecture critic — settings-ui-fixes (6b2d568..HEAD)

Reviewer: fresh read-only SOLID/DRY/KISS critic. Scope: 17 commits (18,030 insertions / 3,514 deletions, 225 files), plan `.pi/plans/settings-ui-fixes.md` v4.
Method: full diff stat/name-status, direct reading of new/changed hot spots (TS + Rust), symbol/usage scans, i18n key diff scan, `cargo clippy -p voxis-core --features local-asr -- -D warnings`, `cargo clippy -p voice --lib`. No files modified.

**Verdict: NEEDS-REFACTOR** (bounded, mostly low/medium-risk cleanups; no architectural rewrite needed). No functional blockers found; one new clippy warning breaks the `-D warnings` gate; the main structural debt is the Settings exit/unsaved-guard handshake and the two parallel error-classification/localization stacks.

---

## Findings (prioritized)

### High

**H1. Settings exit/unsaved-guard handshake is a multi-flag, multi-event state machine encoded in `SettingsPage.tsx` (+ duplicated modal).**
`src/pages/SettingsPage.tsx:196-330, 620-647, 1119-1156`; `src/hooks/useSettings.ts:227-322`; `src-tauri/src/setup/window.rs:18-235`.
- 5 refs + 4 effects in `SettingsPage` (`closingRef`, `inConfirmLeaveRef`, `escReplayRef`, `confirmedLeaveRef`, `prevConfirmOpenRef`), including a **capture-phase keydown spy** that detects the guard's own replayed `Escape` to tell a "terminal window close" from a "link/navigation replay" (`SettingsPage.tsx:218-227, 624-647`). `useUnsavedChangesGuard` replays Escape via synthetic `KeyboardEvent` (`useSettings.ts:305-314`) and `confirmLeave()` runs the action synchronously inside a `try/finally` flag (`useSettings.ts:248-259`).
- Protocol is split across **8 raw string event names** with no shared constants: `settings-dirty-changed`, `app://close-requested`, `app://quit-requested`, `app://close-request-ack`, `app://exit-confirmed`, `app://exit-cancelled`, `llm-enabled-changed`, `ui-language-changed` (emitted/listened in `SettingsPage.tsx:204-330, 641, 1011`, `window.rs:280-373`, `tray/mod.rs:455`). `app://exit-cancelled` is emitted from 3 places in `SettingsPage` (unmount, dialog close, handshake). Rust `SettingsDirtyState` separately owns pending request + ack + hang timer + `PendingExit`/`RequestDecision` enums.
- The unsaved dialog is **hand-rolled** (`SettingsPage.tsx:1119-1156`, raw `modal-overlay`/`modal-content`, no focus trap, no focus return, no Escape handling) even though `ConfirmDialog` exists, is accessible, and is used by all four other destructive dialogs. This is a direct DRY/SRP violation.
- Why it matters: 4 independent booleans must stay consistent; the Escape-replay trick depends on capture-phase listener ordering and is the kind of code that regresses silently. It contradicts the owner's KISS requirement.
- Fix (staged):
  1. **Low risk:** replace the hand-rolled modal with `ConfirmDialog` (add a `variant`/labels passed; `confirmLabel={t("settings.discardChanges")}`, `cancelLabel={t("settings.keepEditing")}`); delete ~35 lines and gain a11y parity.
  2. **Low risk:** move guard into `src/hooks/useUnsavedChangesGuard.ts` (own concern; currently bloats `useSettings.ts` to 322 lines) and introduce `src/lib/events.ts` constants for the 8 event names (mirror constants in Rust, e.g. `setup/window.rs` or a `events.rs`).
  3. **Medium risk (optional, design simplification):** collapse Rust's 4-event handshake into one request/decision pair keyed by token (`app://exit-requested {id, action}` → `app://exit-decision {id, decision: "exit"|"cancel"}`). Then the frontend never needs to replay Escape nor emit `exit-cancelled`/`exit-confirmed`, `closingRef`/`escReplayRef` vanish, and Rust keeps one pending-token map instead of ack + hang-timer + 3 listeners. Cover with existing `setup/tests.rs` cases.

**H2. Two parallel error-classification/localization stacks + English-prose regex mapping in TS (SRP/DRY + leaky abstraction).**
`src-tauri/src/error.rs:44-157`; `src/lib/errors.ts:15-182`; `src/lib/localModelErrors.ts:14-137`.
- Rust `ErrorPayload::from_message` classifies free-form error strings with ~110 lines of `contains()` heuristics (the real source of truth for codes). TS then keeps **two hand-maintained code lists that are referenced only by their own parity tests** (`APP_ERROR_CODES` `errors.ts:15-32`, `LOCAL_MODEL_ERROR_CODES` `localModelErrors.ts:14-49`; `AppErrorCode`/`LocalModelErrorCode` types have zero consumers outside tests) plus **two tables** (`errors.*`, `settings.localModels.errors.*`).
- Two overlapping resolvers: `describeError(t, err)` (`errors.ts:149-181`) already falls back to `settings.localModels.errors.<code>` and normalizes legacy `{code, message}`, yet `localModelErrorText(t, err)` (`localModelErrors.ts:66-96`) re-implements code→`settings.localModels.errors.*`→detail resolution with a *different* unknown-code fallback. Result: two functions with drifting semantics for the same payload.
- `brokenReasonText(t, reason)` (`localModelErrors.ts:99-136`) regex-matches **English parser strings** emitted by Rust (`"invalid manifest JSON:"`, `"sha256 mismatch"`, `"manifest id ... does not match folder"` …). That is a leaky abstraction across the FFI boundary: any wording change in `store.rs`/`manifest.rs` silently degrades copy. Rust should emit a code (e.g. `Broken { code, reason }` or classify in `local_models.rs` before serializing), not force the UI to parse prose.
- `normalizeError` (`errors.ts:111-126`) is a compatibility shim preserving the legacy `string | AppErrorPayload` union (`useRecording.ts:9` `RecordingError`). Since both consumers (`describeError`, `getErrorMessage`) already accept `unknown` and both treat `code:"unknown"` as "show sanitized detail", storing an always-structured `AppErrorPayload` (`parseAppError`) would make the union and `normalizeError` unnecessary.
- Sanitizers diverge: Rust `sanitize_detail`/`looks_secret` (`error.rs:198-277`) redacts `api_key=`, `password=`, `secret=`, `token=` and redacts whole tokens, while TS `sanitizeErrorDetail` (`errors.ts:36-65`) only redacts `gsk_`/`sk-` and path regexes. Defense-in-depth duplication is fine, but the two implementations are not equivalent.
- Fix:
  1. Make `describeError` the single localization funnel; either reduce `localModelErrorText` to `describeError(t, err).text` (pick one unknown-code fallback policy and update `localModelErrors.test.ts`), or delete it and update `LocalModelsPanel.tsx` call sites (≈12).
  2. Move Broken-reason classification into Rust (code on `LocalModelStatus::Broken`), delete `brokenReasonText`.
  3. Replace `RecordingError = string | AppErrorPayload | null` with `AppErrorPayload | null` and drop `normalizeError` (keep `getErrorMessage`/`parseAppError`).
  4. Derive the code lists from the i18n tables in tests instead of exporting dead const arrays; align TS/Rust sanitizer rules or document Rust as authoritative.
  Scope: Medium (TS-heavy, tests exist for mapping), risk: Medium (unknown-code copy policy changes; adjust tests).
- Note: the `ErrorPayload` struct + JSON-in-string command encoding is defensible given the `bindings.ts` constraint, but `parseStructuredString` (`errors.ts:80-89`) sniffs `startsWith("{") && endsWith("}")` — a plain unknown error whose message happens to be brace-wrapped would be misread; `ErrorPayload::to_command_error`'s hand-rolled JSON fallback (`error.rs:173-181`) is unreachable (`serde_json::to_string` on two `String`s cannot fail) — delete the dead fallback.

**H3. New clippy failure in the diff — `cargo clippy -p voxis-core --features local-asr -- -D warnings` fails.**
`crates/voxis-core/src/config/validation.rs:71` (added by this diff): `let Some(raw) = value else { return None };` → clippy `question_mark` suggests `let raw = value?;`. `-D warnings` turns it into `error`. (`cargo clippy -p voice --lib` reports the same propagated warning + pre-existing `block 0.1.6` future-incompat notice; no other new Rust warnings found in the diff for these two invocations.)
- Fix: one-line change. Scope: trivial, risk: none.

---

### Medium

**M1. Layering inversion: `lib/` imports `components/`.**
`src/lib/settingsRegistry.ts:16` imports `isMac` from `../components/settings/platformUtils`; `platformUtils.ts` is a 13-line generic `navigator.platform` helper imported by `AlwaysOnMicrophone.tsx`, `ProfileShare.tsx`, `AutoSubmitSelector.tsx`, `settingsRegistry.ts`.
- Fix: move to `src/lib/platform.ts` and update 4 imports; alternatively replace `isMac()` in registry with an injected `platform` in `SettingsGatingContext` (also makes gating predicates unit-testable without mocking `navigator`). Scope: trivial, risk: low.

**M2. OCP leak + test-only router indirection in `SettingsPage.tsx`.**
`renderSettingField` special-cases `customComponent === "quit-app"` and `"run-onboarding-again"` (`SettingsPage.tsx:715-765`) before delegating to `renderCustomWidget` (`settingsRenderers.tsx:172-265`), so adding/relocating a custom widget requires edits in two dispatch sites. `RunOnboardingAgainButton → RouterOnboardingAgainInner → RouterOnboardingAgainButton` + `windowNavigate` (`SettingsPage.tsx:87-160`) is 3 wrapper components plus a synthetic `PopStateEvent` purely to support unit tests that render without a Router.
- Fix: add `quit-app`/`run-onboarding-again` cases to `renderCustomWidget` (pass `onQuit`/`onRunOnboardingAgain` callbacks via `CustomWidgetProps`), and use `useInRouterContext()`/`useNavigate()` once in `SettingsPage` (or wrap tests in `MemoryRouter`) — removes ~70 lines and two dispatch trees. Scope: small, risk: low (tests cover).

**M3. `LocalModelsPanel.tsx` is 914 lines / 951-line test (SRP; diff added responsibilities).**
`src/components/settings/LocalModelsPanel.tsx` now owns catalog refresh, download progress polling, folder import, verify/delete/re-download, broken-card actions, legacy banner, and a `ConfirmDialog`. Pre-existing size issue, but this diff notably grew it.
- Fix: extract `LocalModelCard` (per-model render + actions) and/or move async operations into `useLocalModels`; keep panel as composition. Scope: medium, risk: medium (heavily tested; do incrementally).

**M4. New e2e fixture adds a 7th hand-written `AppConfig` baseline instead of consolidating.**
`e2e/fixtures/settingsMock.ts:18-90` (new, 290 lines) — its own header says it "Mirrors the shape used by `e2e/local-models.spec.ts`". Six specs already hand-roll near-identical config literals (`local-models.spec.ts:41-71`, `settings.spec.ts:20-49`, `themes.spec.ts:21-54`, `tray-menu.spec.ts:27-59`, `spectrum-fft.spec.ts:27-53`, `clipboard-output.spec.ts:19-49`).
- Fix: export `makeSettingsConfig`/`mockSettingsIpc` from `e2e/helpers/` (next to `tauriMock.ts`) and have the specs reuse it; or at minimum reuse `makeSettingsConfig` in the specs touched by this diff. Test-only, low risk; directly addresses "не плодить новые сущности".

**M5. Status bar text vs. error surface use different resolution paths.**
`src/lib/status.ts:46` returns `getErrorMessage(error)` (raw sanitized detail), while `Layout.tsx:129` renders `describeError(t, error).text` (localized `errors.<code>`). For a structured known-code error the same error yields two different strings depending on which surface shows it.
- Fix: have `Layout` pass the already-described text, or make `getStatusText` accept a pre-resolved error string; keep one localization funnel. Scope: small, risk: low (update `status.test.ts`).

---

### Low

**L1. Two URL validators for the same kind of check.** `SettingsPage.tsx:62-79` `isApiUrlOverrideValid` (http(s) + host, empty allowed) vs `providerValidation.ts:14-23` `validateProviderUrl` (http(s), empty disallowed). Deliberate parity with Rust `validation.rs:70-85`, but the TS check could delegate to `validateProviderUrl` after trimming (`trimmed === "" || validateProviderUrl(trimmed)`); note `new URL("https://")`/host check difference must be preserved if merged.

**L2. `ConfirmDialog` has an unused prop.** `variant?: "danger" | "primary"` (`ConfirmDialog.tsx:14`) is never passed by any caller (all 4 call sites use default `danger`). Either drop it or use it; also `confirmLabel`/`cancelLabel` default sensibly.

**L3. `#[specta(optional)]` + TS fallback `model.in_catalog ?? model.is_builtin`.** `local_models.rs:87-89`, `LocalModelsPanel.tsx:525`. `in_catalog` itself is justified (catalog membership ≠ bundled `is_builtin`; needed for Re-download), but the `?? is_builtin` fallback is a temporary fixture-compat shim — drop once fixtures/bindings are non-optional.

**L4. `setup/mod.rs` 793 lines mixes single-instance IPC with setup orchestration.** ~lines 300-580 (socket bind, accept loop, pid-lock fallback, `AcquireInstance`) are one cohesive subsystem; extracting `setup/instance.rs` would improve SRP without behavior change. `AcquireInstance`/`PendingExit`/`RequestDecision` enums themselves are justified (clear 3-state control flow, unit-tested).

**L5. Unused/pre-existing i18n keys.** Static scan found 3 keys with no code reference: `settings.audioDevicesUnavailable`, `settings.localModels.actionFailed`, `settings.unknownPreviewError` (all pre-existing in 6b2d568, not introduced here). Removed-key scan is clean: `settings.backendDesc` has no app reference (only the parity test asserting its removal). Verified diff-introduced keys are all referenced (registry `labelKey`/`descriptionKey`, dynamic `errors.${code}`, plural suffixes).

**L6. New files citing SOLID labels in doc comments** (`motion.ts:4`, `error.rs:3`, `ConfirmDialog.tsx` etc. "SRP:/DRY:" notes) — harmless, but comments describe design rationale instead of behavior; keep light.

**L7. `src-tauri/src/commands/app.rs` (new, 12 lines)** for one 3-line command — acceptable given the `commands/<domain>.rs` convention, just noting entity growth is minimal.

---

## Explicitly judged clean / approved (do not churn)

- **`ConfirmDialog`** — justified new entity: accessibility contract (focus trap, focus restore, Escape, aria) is implemented once and reused in 4 places (`HistoryPage`, `HistoryEntry`, `DictionaryEntry`, `LocalModelsPanel`). Just add the Settings unsaved dialog to it (H1) and drop unused `variant` (L2).
- **`src/theme-engine/motion.ts`** (14 lines) — justified: single `prefersReducedMotion()` used by 8 renderers/themes; trivial, no state.
- **`PendingExit` / `RequestDecision` / `AcquireInstance`** — justified, small, unit-tested; do not replace with primitives.
- **`in_catalog` field** — justified (distinct from `is_builtin`); only drop the TS `??` shim later.
- **`ErrorPayload` wire shape** — justified and mirrored on both sides; keep, only remove dead JSON fallback.
- **`validateProvider`/`isValidApiUrl` aliases, numeric helpers in `validation.ts`** — coherent, client/server parity is intentional (Rust remains authority).
- **`settingsRegistry.ts` as a declarative data table** — good single source of truth / OCP for ordinary fields (43 settings, 89 labelKey/descriptionKey entries); no need to split by section. Only the two special-case branches in `SettingsPage` break OCP (M2), and the `lib→components` import (M1).
- **Removed entities** (`OverlayBackendSelector`, `ShortcutBindingList`, `setup/process.rs`, removed constants/keys/tests, read-only "Requires restart" doc) — clean removals; no dangling app references found ("OutputMode" does not exist in the tree; nothing to judge).
- **`settingsMock.ts` harness** — justified for snapshot spec; only reuse it from sibling specs (M4).
- **i18n parity test + registry/render/a11y tests** — solid guardrails.

---

## Recommended top actions (in order)

1. Fix `validation.rs:71` clippy (`let raw = value?;`) and verify both clippy commands are clean. *(minutes)*
2. Replace the hand-rolled unsaved modal in `SettingsPage` with `ConfirmDialog`; extract `useUnsavedChangesGuard` and event-name constants. *(~1h, low risk)*
3. Consolidate error resolution: `localModelErrorText` → `describeError` alias/deletion; Rust emits codes for `Broken` (delete `brokenReasonText`); drop `normalizeError`/string union. *(~2-3h, medium risk)*
4. Move `platformUtils` → `lib/platform.ts`; route `quit-app`/`run-onboarding-again` through `renderCustomWidget` and drop the 3-layer router shim. *(~1h, low risk)*
5. Reuse `settingsMock`'s `makeSettingsConfig` in sibling e2e specs; extract `LocalModelCard` from `LocalModelsPanel` when next touching it. *(opportunistic)*

**Verdict: NEEDS-REFACTOR** — architecture is sound and well-tested, but H1/H2 should be paid down to meet "идеал SOLID DRY KISS"; H3 is a trivial gate break. No rewrites required.

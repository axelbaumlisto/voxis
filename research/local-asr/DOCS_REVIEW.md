# Documentation Review — Local ASR Feature (fresh-eyes critique)

## Verdict: **NO — not release-ready for public docs.**

The engineering reference doc (`docs/LOCAL_MODELS.md`) is thorough and
mostly accurate against code, but it contains one **factual contradiction
with the actual implementation and with the project's own CHANGELOG**
(download resume). More importantly, **none of the user-facing public
docs** (`README.md`, `docs-site/*.md`, `docs-site/ru/*.md`) mention the
Local ASR feature at all, except one paragraph buried in
`docs-site/self-hosted-transcription.md`. The single most important public
page a user would check — `docs-site/settings.md` "Provider" section — is
entirely cloud-only and does not even hint that a Local option exists. A
user reading the website has no way to discover GigaAM/Whisper local
models, the Cloud/Local toggle, or that transcription can run fully
offline.

---

## Findings table

| # | Severity | Area | Evidence (file:line) | Issue |
|---|---|---|---|---|
| 1 | **Blocker** | Accuracy | `docs/LOCAL_MODELS.md` "Storage layout and lifecycle" → "**No resume:** there is no HTTP Range resume in v1..." and repeated in "Limitations and out of scope" → "**No download resume** (Range requests out of scope)..." | **Directly contradicts the shipped code.** `crates/voxis-core/src/transcription/local/store.rs` implements full HTTP Range resume: `RESUME_MARKER`, `.part`/`.part.meta` files, `Range: bytes=N-`, `If-Range` (etag/last-modified), 206/200 handling (lines ~1044–1230). It also contradicts the project's own `CHANGELOG.md` v0.2.0 entry: *"Robust downloads: shared `DownloadsRegistry` ... HTTP Range resume (`.part` + `.resume` staging, `If-Range`/206/200 restart)..."*. This is the single highest-risk inaccuracy: a user hitting a dropped 1 GB Whisper download will be told (incorrectly) by the docs that they must restart from zero, when the app actually resumes. |
| 2 | **Blocker** | Public docs gap | `docs-site/settings.md` "## Provider" section (whole section) | Describes only `cloud_provider` (Groq/OpenAI), `api_key`, `model` (`whisper-large-v3`/`whisper-large-v3-turbo` — the **cloud** Whisper dropdown), and `language`. **No mention of `active_provider`, the Cloud/Local toggle, `local_backend`, GigaAM-v4, or Settings → Provider → Local at all.** This is the page a real user lands on to understand Settings, and it is simply wrong/incomplete post-0.2.0. |
| 3 | **Major** | Public docs gap | `README.md` (grep for "local/gigaam/sherpa/offline" only matches line 16 and the pre-existing self-hosted/offline-via-Docker paragraph) | README's only "offline" story is still "point `api_url_override` at a self-hosted server" — it never mentions the new in-process local engine, GigaAM-v4 default, or that audio can stay on-device with zero extra setup (no Docker). A prospective user reading the README for the first time will miss the headline feature entirely. |
| 4 | **Major** | Public docs gap | `docs-site/index.md`, `docs-site/usage.md`, `docs-site/troubleshooting.md`, `docs-site/installation.md`, `docs-site/security.md` (grep for local/gigaam/sherpa/offline) | Zero mentions of local ASR across all five pages. `troubleshooting.md` has no "local model stuck downloading / broken / verify failed" entries despite the CHANGELOG-documented error codes (`not_found`, `invalid_model`, `engine_load`, `audio_too_long`, `timeout`, etc. in `src/i18n/locales/en.json:113-128`). `security.md` doesn't mention that local mode keeps audio on-device (a strong privacy selling point) or that BYO manifest URLs are treated as code-execution-equivalent input (a real security note that *is* in `docs/LOCAL_MODELS.md` "Security notes" but never surfaces publicly). |
| 4b | **Major** | Misleading (not just missing) | `README.md:16` ("Privacy: where the audio goes") and `docs-site/index.md:10` | These aren't merely silent — they actively describe a **now-outdated picture**: README says *"If you need fully local processing, you can point Voxis at any OpenAI-compatible endpoint (e.g. a self-hosted whisper.cpp or `speaches` container)..."*, implying Docker/self-hosting is the only route to local processing. It is not — there's now a zero-setup, built-in, in-process local mode requiring no server at all. `index.md:10`'s one-sentence app description ("transcribes it through a cloud Whisper-compatible client") also no longer describes the whole app. These read as stale rather than merely incomplete. |
| 5 | **Major** | Consistency (internal vs public) | `docs/SELF_HOSTED_TRANSCRIPTION.md:1-20` vs `docs-site/self-hosted-transcription.md` (full file) | The repo-root reference doc was correctly updated with a TL;DR and a "Built-in local models (in-process)" section pointing to `LOCAL_MODELS.md`. The public site mirror (`docs-site/self-hosted-transcription.md`), which is supposed to be the published version of this same page, **was never updated** — it still reads as if local ASR doesn't exist, and its "Why we don't ship this built-in" framing (present in the docs/ version, not reproduced here) is simply absent, so public readers get an incomplete/stale picture while the repo doc moved on. |
| 6 | **Major** | i18n/RU parity | `docs-site/ru/*.md` (grep for local/gigaam/sherpa) | Russian mirrors have **zero** mentions of local ASR anywhere — not even the one paragraph the English `self-hosted-transcription.md` got. Given GigaAM-v4 is explicitly the RU-optimized default model and Russian speakers are the obvious primary audience for this feature, the RU docs are the most outdated of all. |
| 7 | **Minor** | Clarity/completeness | `docs/LOCAL_MODELS.md` catalog table (around "## Bundled model catalog") | Table is accurate (247,400,177 B ≈ 247 MB confirmed via `catalog.json`; 1,036,613,791 B ≈ 1.04 GB confirmed; 99 Whisper languages confirmed by counting `catalog.json` array) and the manifest schema section is detailed and correct. No issue with the *content*, but it lives only in `docs/` (GitHub repo tree), not surfaced on `docs-site/` where a non-technical user would read it — there's no plain-English "how much disk space do I need / what hardware do I need" callout aimed at non-developers (the doc is written for engineers: CPU thread counts, RSS figures, RTF numbers, no simple "~250 MB download, works on any modern laptop" summary for a Settings-page user). |
| 8 | **Minor** | Missing info | `docs/LOCAL_MODELS.md` (whole doc) | No explicit "which model should I pick?" one-liner for end users beyond the table notes ("Default. Best Russian accuracy/speed on CPU") — reasonable, but it's scattered across the catalog table note, the G0b benchmark table, and the recommendation sentence after it. A single recommendation callout near the top (TL;DR already does a little of this) would help; currently a user must read ~150 lines to find "pick GigaAM unless you need non-RU/EN or translate." |
| 9 | **Minor** | Licensing notice gap | `docs/LOCAL_MODELS.md` "Third-party components and licenses" | Correctly notes the Apache-2.0 NOTICE obligation for `sherpa-onnx` but doesn't say whether the app's distributed bundle (DMG/installer/AppImage) actually *ships* that NOTICE text anywhere a user can find it (e.g. an in-app "Licenses" screen or a `THIRD_PARTY_NOTICES` file). If this obligation isn't operationally satisfied in the shipped artifact, that's a compliance gap, not just a docs gap — flagging for owner follow-up since it's out of scope to verify build artifacts here. |
| 10 | **Minor** | CHANGELOG claim check | `CHANGELOG.md:15-21` (v0.2.0 "Added") | Claims match code well (247 MB, 1.04 GB, two-model catalog, Cloud/Local switch, translate gating) — this is the *one* document that's both accurate and complete, but it's a changelog, not discoverable user documentation; nothing it says has propagated to `docs-site/` or `README.md`. |

---

## Prioritized fixes

### Blocker (fix before any release claiming local ASR is documented)
1. **Correct the resume-capability inaccuracy in `docs/LOCAL_MODELS.md`.**
   Remove/replace the two "No resume … starts from zero" statements
   ("Storage layout and lifecycle" bullet and "Limitations and out of
   scope" bullet) with an accurate description of the implemented HTTP
   Range resume (threshold `RESUME_THRESHOLD_BYTES = 8 MB`, `.part` +
   `.resume` marker, `If-Range` validator, 206/200 handling, resume
   discarded if server ignores Range or validator changed). This is the
   #1 correctness bug found.
2. **Rewrite `docs-site/settings.md` "Provider" section** to document
   `active_provider` (Cloud/Local), the Local sub-panel (model list,
   Download/Verify/Delete, disk usage, BYO import), and the fact that the
   `model` dropdown / cloud fields only apply when Cloud is selected.

### Major (needed for the feature to be genuinely user-discoverable)
3. Add a "Local (offline) transcription" section/paragraph to `README.md`
   up front (near the existing cloud-vs-self-hosted paragraph at line 16),
   stating: on-device, no server, default GigaAM-v4 (RU/EN, 247 MB),
   optional Whisper turbo (99 languages + translate, 1.04 GB, slower),
   click path Settings → Provider → Local.
4. Update `docs-site/self-hosted-transcription.md` to mirror the
   already-updated `docs/SELF_HOSTED_TRANSCRIPTION.md` TL;DR + "Built-in
   local models" section, so the public site isn't stale against the repo
   doc it's meant to publish.
5. Add local-ASR coverage to `docs-site/index.md` (feature list),
   `docs-site/usage.md` (how to pick/download a model, first-run flow),
   `docs-site/troubleshooting.md` (model stuck downloading / "Broken" /
   verify failures / `audio_too_long` 30-min cap / disk-space errors,
   mapped from `src/i18n/locales/en.json` local-model error strings), and
   `docs-site/security.md` (audio-stays-on-device privacy note; BYO
   manifest URL = treat as code, same caveat as `docs/LOCAL_MODELS.md`
   "Security notes").
6. Translate the above into `docs-site/ru/*.md` — currently 0% coverage,
   worst for the exact audience (Russian speakers) the default model
   targets.

### Minor (polish)
7. Add a short, non-engineer "which model / what hardware" callout near
   the top of `docs/LOCAL_MODELS.md` (disk space, "works on any modern
   laptop," recommended default) distinct from the existing
   engineering-oriented catalog table and RTF/RSS benchmark tables.
8. Confirm (separately, with build owner) that the Apache-2.0
   `sherpa-onnx` NOTICE obligation is actually satisfied in shipped
   installers/DMGs, not just documented as an obligation in prose.

---

## What's actually good (don't lose this in the rewrite)

- `docs/LOCAL_MODELS.md` catalog numbers, file sizes, sha256 lengths (64
  lowercase hex, verified against `catalog.json` programmatically), and
  language count (99 for Whisper, verified) are all **accurate**.
- `docs/SELF_HOSTED_TRANSCRIPTION.md` was correctly updated with a
  cross-link and a "why we don't ship this built-in… update: revised"
  section — good internal consistency, just not propagated to the public
  mirror.
- `CHANGELOG.md` v0.2.0/v0.2.1 entries are accurate and detailed against
  code (the Homebrew/DMG fix note in 0.2.1, the local-ASR feature list in
  0.2.0 including the Range-resume detail that `LOCAL_MODELS.md` itself
  gets wrong).

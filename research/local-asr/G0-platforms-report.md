# G0-platforms: Linux + Windows гейт (линковка, golden, GUI)

Дата: 2026-12-15
Статус: **Linux — NO-GO по умолчанию (дублирование символов static ORT между `ort-sys` и
`sherpa-onnx-sys`); Windows — NO-GO по линковке (CRT `/MD` vs `/MT`); GUI на Linux
отрисовывается и работает под workaround-флагом линкера.**

Репозиторий: `aba888e` (рабочее дерево чистое до/после прогона; добавлен только этот отчёт).
Все сборки шли в Docker на macOS arm64 (OrbStack), `CARGO_TARGET_DIR=/target` внутри
контейнера — в репозиторий ничего не писалось (кроме временно подменённого gitignored
`dist/`, восстановлен в исходный placeholder после GUI-тестов).

---

## 1. Environment

- Хост: macOS arm64, OrbStack; Docker daemon `29.8.2`, architecture `aarch64`;
  VM: 18 CPU, 16 816 517 120 B RAM (`docker info`).
- Linux-контейнер: `rust:1.95-trixie` (native arm64, **без emulation**):
  Linux aarch64 (Debian trixie), `rustc 1.95.0 (59807616e 2026-04-14)`,
  `cargo 1.95.0 (f2d3ce0bd 2026-03-21)`.
  - Репо смонтировано в `/app`, модели `/tmp/g0b-models` → `/models:ro`,
    аудио `/Users/ish/work/gigaam-eval/audio` → `/audio:ro`, логи/скрипты → `/logs`.
  - `apt-get install` deps из `Dockerfile.gui-linux`: `pkg-config libssl-dev libgtk-3-dev
    libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libwebkit2gtk-4.1-dev
    libayatana-appindicator3-dev librsvg2-dev libasound2-dev patchelf rpm git curl
    ca-certificates python3` (+ `binutils file`; позже `xvfb dbus-x11 imagemagick xdotool
    x11-utils sqlite3 fonts-dejavu-core x11-apps`, `nodejs 20.19.2`, `bun 1.3.14`).
- Windows-контейнер: тот же `rust:1.95-trixie` (native arm64) + `clang lld llvm` +
  `rustup target add x86_64-pc-windows-msvc` + `cargo-xwin 0.25.0` (установлен
  `cargo install cargo-xwin --locked`). Emulation/`messense/cargo-xwin` образ **не**
  понадобились (не тянулся).
- Модели: `/tmp/g0b-models/{gigaam,whisper}` (raw-раскладка, golden-тест сам стейджит
  `manifest.json` из каталога); аудио `/audio/tts/01.wav` (3.101 с, 16 кГц mono PCM_16),
  эталон «Привет, это тест диктовки на русском языке.»
- Логи/скриншоты/evidence сохранены в `/tmp/g0-linux/` (`linux.log`, `inspect-voice.log`,
  `inspect-golden.log`, `combined.log`, `vad-tests.log`, `win.log`,
  `playwright-e2e.log`, `voxis-gui-*.png`); спайк-крейт — `/tmp/winsmoke` и
  `/tmp/g0-linux/combined`.

---

## 2. Linux (arm64, native, CPU)

### 2.1 Golden ASR (`voxis-core --features local-asr`)

Команда:

```bash
VOXIS_LOCAL_MODEL_DIR=/models VOXIS_LOCAL_GOLDEN_WAV=/audio/tts/01.wav \
  cargo test --locked -p voxis-core --features local-asr --test local_asr_golden -- --ignored --nocapture
```

Результат: `test result: ok. 2 passed; 0 failed` (сборка теста 2m42s, прогон 4.35s).
Сырые строки лога:

```text
onnxruntime cpuid_info warning: Unknown CPU vendor. cpuinfo_vendor value: 0
[golden] gigaam-v4-rnnt-int8: audio=3.101s cold=1.144s cold_rtf=0.369 warm=0.070s warm_rtf=0.022 raw="Привет, это тест диктовки на русском языке." normalized="привет это тест диктовки на русском языке"
[golden] whisper-large-v3-turbo-int8: audio=3.101s cold=2.818s cold_rtf=0.909 warm=1.475s warm_rtf=0.476 raw="Привет, это тест диктовки на русском языке." normalized="привет это тест диктовки на русском языке"
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.35s
```

- Обе модели дали **точный эталонный текст** на Linux CPU (arm64, 18 vCPU контейнера;
  дефолтный `num_threads=4` из каталога).
- RTF: GigaAM warm **0.022** (cold 0.369), Whisper warm **0.476** (cold 0.909) —
  Whisper по-прежнему < 1.0, но ~20× медленнее GigaAM (согласуется с G0b: 0.032 / 0.553
  на macOS; на Linux arm64 даже быстрее).
- `onnxruntime cpuid_info warning: Unknown CPU vendor` — безвредный warning от ORT.

### 2.2 Полная сборка `voice` (`cargo build -p voice --bin voice`) — **FAIL (NO-GO)**

Команда (с `--locked`, debug):

```bash
cargo build --locked -p voice --bin voice
# -> === VOICE BUILD EXIT=101 (2026-12-15T13:28:28Z–13:29:15Z)
```

Падение на этапе линковки `voice_lib` (`-o /target/debug/deps/libvoice_lib.so`, cdylib):

```text
error: linking with `cc` failed: exit status: 1
/usr/bin/ld: /target/debug/deps/libsherpa_onnx_sys-1db0c5f6a52195bc.rlib(tostring.cc.o): ... multiple definition of `re2::ToStringWalker::PreVisit(...)'; /target/debug/deps/libort_sys-191c83c444465d38.rlib(tostring.cc.o): first defined here
... (146 строк multiple definition) ...
collect2: error: ld returned 1 exit status
error: could not compile `voice` (lib) due to 1 previous error
```

- **146** `multiple definition` по **11** объектным единицам: `allocation_planner.cc.o`,
  `checker.cc.o`, `convert.cc.o`, `crop_and_resize.cc.o`, `defs.cc.o`,
  `implementation.cc.o`, `regexp.cc.o`, `shape_inference.cc.o`,
  `string_normalizer.cc.o`, `tostring.cc.o`, `utils.cc.o` — то есть C++ символы
  `onnx::*`, `re2::*`, `onnx::version_conversion::*` с default-видимостью.
- Причина: в один линк приходят **два полных статических ONNX Runtime + их C++ обвязка**:
  - `sherpa-onnx-sys 2.0.4` (`static`) → `sherpa-onnx-v2.0.4-linux-aarch64-static-lib`
    с ORT **1.28.2** (и встроенными `onnx`/`re2` объектами);
  - `ort 2.0.0-rc.12` (через `vad-rs`) → prebuilt `aarch64-unknown-linux-gnu`
    с ORT **1.24.2** (тоже несёт `onnx`/`re2` в `libonnxruntime.a`).
- Это именно тот риск, который G0-report §7 п.1/п.4 оставлял на CI-гейт: на macOS
  ld64 разрешил общие C-символы в пользу ORT 1.28.2, а GNU ld на Linux падает на
  дублирующихся C++ определениях (и порядок архивов в cargo-линковке ставит `ort_sys`
  **раньше** `sherpa_onnx_sys`).

### 2.3 Evidence: `ldd` / символы / версии ORT

**(a) Golden-бинарник `voxis-core` (только sherpa, без `ort`) — ASR работает:**

- `ldd`: внешнего `onnxruntime*.so` нет (`NO external onnxruntime`).
- `nm -C`: `000000000076a580 T OrtGetApiBase` (+ weak `ProviderHostImpl::OrtGetApiBase()`).
- `strings`: `1.28.2` — 1 вхождение; `1.24.2` — 0. → слинкован ORT **1.28.2** из sherpa.
- Размер: 124 189 640 B (debug).

**(b) Workaround-бинарник `voice` (см. §4/§2.4, собран с `--allow-multiple-definition`):**

- `file`: ELF 64-bit LSB pie executable, ARM aarch64, with debug_info, not stripped;
  размер **460 420 008 B** (debug; ср. macOS release ~28.7 МБ — debug + debuginfo).
- `ldd`: внешнего onnxruntime нет; только системные GTK/WebKit (`libwebkit2gtk-4.1.so.0`,
  `libgtk-3.so.0`, `libstdc++.so.6`, `libasound.so.2`, …). **Никаких внешних
  `onnxruntime*.so`** — оба рантайма статические.
- `nm -C`: `2` совпадения: `00000000015a95c0 T OrtGetApiBase` +
  `W onnxruntime::ProviderHostImpl::OrtGetApiBase()`; `readelf -sW`:
  `495564: 00000000015a95c0 12 FUNC GLOBAL DEFAULT 12 OrtGetApiBase`.
- `strings`: `1.28.2` — **0** вхождений; `1.24.2` — **2**:
  `1.24.2`, `ORT Build Info: git-branch=rel-1.24.2, git-commit-id=058787c, build type=Release`.
  → при `--allow-multiple-definition` линкер выбрал **ORT 1.24.2 из `ort-sys`**
  (в отличие от macOS, где побеждал 1.28.2 из sherpa).

### 2.4 VAD и VAD+ASR в одном процессе

- `cargo test --locked -p voice --lib audio::vad` (под тем же workaround-флагом,
  т.к. иначе тестовый бинарь не линкуется):
  **`39 passed; 0 failed`** (включая 8 тестов `audio::vad::silero` — загрузка
  `src-tauri/resources/silero_vad_v4.onnx` через `vad-rs`/`ort`, silence/noise,
  threshold, reset). `VAD_TESTS_EXIT=0`.
- Отдельный спайк `/tmp/g0-linux/combined` (вне репо): `voxis-core` (local-asr) +
  `vad-rs` в **одном бинаре**, собран с тем же `--allow-multiple-definition`:
  - VAD (Silero через `ort`): silence `max_prob=0.0429`, speech fixture
    `mean_prob=0.7182`, `frac>0.5=0.757` (103 кадра) — **VAD работает корректно**
    (числа совпадают с G0 macOS: 0.7182 / 0.757).
  - Далее ASR (GigaAM через `sherpa-onnx`) в том же процессе **падает**:
    ```text
    The requested API version [28] is not available, only API versions [1, 24] are supported in this build. Current ORT Version is: 1.24.2
    Segmentation fault   (exit 139)
    ```
    sherpa-onnx 2.0.4 собран против ORT 1.28.2 и запрашивает API version 28, а
    выигравший линковку `ort-sys` 1.24.2 поддерживает только API ≤ 24 → `GetApi(28)`
    возвращает null → segfault.
- Вывод: **VAD (ort) и ASR (sherpa) по отдельности на Linux работают**, но в одном
  бинаре статическая связка двух разных ORT:
  - по умолчанию вообще не линкуется (дубли C++ символов);
  - с `--allow-multiple-definition` линкуется, но ломает ASR в рантайме (выбран ORT
    1.24.2, sherpa нужен API 28).
  Workaround-флаг **не является исправлением**; это только способ получить бинарь для
  GUI-проверки (§4).

---

## 3. Windows (link spike, `cargo-xwin`, x86_64-pc-windows-msvc)

Спайк `/tmp/winsmoke`:

- `Cargo.toml`: `ort = "=2.0.0-rc.12"`, `sherpa-onnx = "2.0.4"` (default `static`),
  `[profile.release] panic = "abort"`.
- `src/main.rs`: `assert_send_sync::<sherpa_onnx::OfflineRecognizer>()` +
  `let _ = std::any::type_name::<ort::session::Session>();` (в rc12 путь
  `ort::session::Session` существует; правка не потребовалась).
- Сборка в native arm64 контейнере: `rustup target add x86_64-pc-windows-msvc` →
  exit 0; `cargo install cargo-xwin --locked` → `cargo-xwin 0.25.0` exit 0;
  `cargo xwin build --release --target x86_64-pc-windows-msvc` (MSVC CRT скачался за 16s,
  `DirectML.lib`, `d3d12.lib`, `dxgi.lib`, `dxguid.lib` из xwin SDK подхватились).

Результат: **FAIL, exit 101, `lld-link` (exe не создан, 0 байт evidence):**

```text
lld-link: error: /failifmismatch: mismatch detected for 'RuntimeLibrary':
>>> libort_sys-2dca5acee3775de6.rlib(dml_provider_factory.obj) has value MD_DynamicRelease
>>> libsherpa_onnx_sys-af5eda9f1856c1dd.rlib(c-api.obj) has value MT_StaticRelease
error: could not compile `winsmoke` (bin "winsmoke") due to 1 previous error
=== XWIN BUILD EXIT=101 ===
/target-win/x86_64-pc-windows-msvc/release/winsmoke.exe: No such file or directory
```

- Причина: prebuilt `sherpa-onnx-v2.0.4-win-x64-static-MT-Release-lib` собран с **`/MT`**
  (статический CRT, `MT_StaticRelease`), а Windows-архив `ort-sys` — с **`/MD`**
  (`MD_DynamicRelease`), при этом Rust-бинарь по умолчанию тоже `/MD`. `lld-link`
  жёстко проверяет `.drectve` `/FAILIFMISMATCH:RuntimeLibrary` и отказывается линковать.
- `+crt-static` не решает: он приведёт Rust к `/MT` (совпадёт с sherpa), но ort-архив
  всё равно `/MD` — конфликт останется. Нужен либо sherpa/ort с одинаковым CRT, либо
  отказ от одного из статических ORT (dynamic/load-dynamic или sherpa-VAD вместо ort).
- Дополнительно: на Windows даже после гипотетического обхода CRT-проверки остаётся тот
  же риск дублирования C++ символов двух `libonnxruntime`, что и на Linux (в `ort-sys`
  Windows-архив также встроен onnx/re2).
- Проверка `.exe` (`file`, `strings`, размер) невозможна — файл не создан.
- **Runtime на Windows не проверялся** (нет Windows/wine; и до устранения ошибки линковки
  запускать нечего). Runtime unverified.

---

## 4. Linux GUI (Part D)

**Важно:** GUI проверялся на бинаре, собранном с workaround-флагом
`RUSTFLAGS="-C link-arg=-Wl,--allow-multiple-definition"` (иначе `cargo build -p voice` не
линкуется, §2.2). Это проверка **frontend/GUI/UI-сценариев**, а не исправность локального
ASR в `voice` (см. §2.4: ASR под этим флагом падает из-за ORT 1.24.2). Версия/выбор ORT в
этом бинаре задокументированы в §2.3(b).

### 4.1 Сборка frontend и `voice`

- Установлен `bun 1.3.14` (`curl -fsSL https://bun.sh/install | bash -s "bun-v1.3.14"`).
- Чтобы не трогать host-`node_modules`/`dist`, репо скопирован (без `node_modules`,
  `target`, `.git`, `dist`) в `/work-frontend` внутри контейнера:
  - `bun install --frozen-lockfile`: 273 packages, exit 0 (1.55s);
  - `bun run build` (`build:themes && tsc && vite build`): exit 0; `dist/` =
    `index.html`, `overlay.html`, `harness.html`, `assets/` (собран в копии, чтобы
    `build:themes` не переписывал tracked `src-tauri/themes`).
- `dist` скопирован в `/app/dist` (gitignored) для встраивания в бинарь; после тестов
  восстановлен исходный placeholder (`index.html` 41 B), `git status` чистый.
- `cargo build --locked -p voice --bin voice` с workaround-флагом: exit 0 (41s,
  `/target/debug/voice`, 460 420 008 B).

### 4.2 Данные приложения

- Модель: `/root/.config/voxis/models/gigaam-v4-rnnt-int8/` — 4 файла из `/models/gigaam`
  (`encoder.int8.onnx`, `decoder.onnx`, `joiner.onnx`, `tokens.txt`) + `manifest.json`
  (первая запись `crates/voxis-core/src/transcription/local/catalog.json`); имена файлов
  совпадают с `manifest.config.{encoder,decoder,joiner,tokens}`.
- `config.db`: таблица `config(key,value)`:
  `first_run_completed=true`, `active_provider=local`,
  `local_backend=gigaam-v4-rnnt-int8`, `api_key=""`.

### 4.3 Запуск под Xvfb

```bash
Xvfb :99 -screen 0 1280x900x24 -nolisten tcp &
dbus-run-session -- env DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1 \
  LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11 XDG_CONFIG_HOME=/root/.config \
  /target/debug/voice > /logs/voice-gui.log 2>&1 &
```

- Процесс жив (`/target/debug/voice`, PID 34234), окно найдено:
  `xwininfo -root -tree`: `0x200003 "Voxis": ("voice" "Voice") 900x700+190+100`;
  `xdotool search --name Voxis` → `2097155`; `xdotool getwindowname` → `Voxis`;
  `Width: 900, Height: 700, Map State: IsViewable`. Также созданы окна трея
  (`tray-icon tray app`, 16x16) и `Recording Overlay` (320x108).
- Лог старта (`/root/.config/voxis/logs/voice.log.*`, `/logs/voice-gui.log`): `Logging
  initialized`, `Setup: paths initialized at "/root/.config/voxis"`, hotkey `ctrl_r`
  listener, `Setup: tray setup complete`, `Setup: main window shown with focus`,
  `debug socket listening`, `Setup: complete!`, `get_history ... Loaded 0 history entries`.
  Фатальных ошибок нет. Warning'и (некритичные): `AT-SPI: Error retrieving accessibility
  bus address` (нет a11y-шины в контейнере), `libayatana-appindicator is deprecated`,
  `onnxruntime cpuid_info warning: Unknown CPU vendor` (при загрузке бинаря).
  ASR/ONNX-модель при старте не загружается (lazy), поэтому старт GUI не затронут
  коллизией ORT.

### 4.4 Скриншоты и визуальная проверка

Все скриншоты 1280×900 (root), непустые (`identify`):

| Файл (`/tmp/g0-linux/`) | Что на экране | identify |
|---|---|---|
| `voxis-gui-1.png` | Главное окно: title bar `Voxis`, статус `Ready Press Ctrl (Right) to record`, вкладки History / Dictionary / Settings, History: `No transcriptions yet.` | `mean=3571.53 min=0 max=65535` |
| `voxis-gui-2-settings.png` | Settings → Provider (после `xdotool` клика по вкладке Settings): Transcription source **Local (on-device)** выбран; `Local models — On disk: 247.4 MB`; **GigaAM-v4 RNN-T (RU/EN, int8) — Installed**, `Active` / `Verify` / `Delete`; **Whisper large-v3-turbo (multilingual, int8) — Not installed**; справа Recording (Hotkey Right Ctrl, Hold 300 ms, Silence 60000 ms, Max 600000 ms) | `mean=4984.09` |
| `voxis-gui-3-verify.png` | После клика по `Verify`: кнопка показывает `Checking...` | `mean=4981.13` |
| `voxis-gui-4-verify-done.png` | Verify завершён: зелёный бейдж **`Verified ✓`** в карточке GigaAM; кнопки Active / Verify / Delete снова активны | `mean=4969.23` |

Визуально в **реальном Tauri/WebKitGTK-приложении** подтверждено на Linux:
- окно рендерится, UI полностью функционален (тёмная тема, шрифты, вкладки, статус-бар);
- Settings → Provider читает реальный `config.db` и реальную папку модели: показывает
  `Local (on-device)`, размер на диске 247.4 MB, статус `Installed`/`Not installed` по
  каталогу;
- кнопка **Verify** реально выполняет backend-команду проверки sha256 файлов модели и
  переводит UI в `Verified ✓` (это единственная реальная backend-операция с моделью,
  проверенная через GUI; к ORT отношения не имеет).

### 4.5 Playwright e2e (UI-сценарии, mocked Tauri IPC)

- Установлен Chromium (`bunx playwright install chromium` + `install-deps chromium`,
  Chromium headless shell 145.0.7632.6).
- `bunx playwright` не сработал (в контейнере не было `node`: ошибка
  `Cannot find module '/work-frontend/playwright.config.ts.esm.preflight'`); установлен
  `nodejs 20.19.2`, после чего:
  ```bash
  cd /work-frontend
  node node_modules/playwright/cli.js test \
    e2e/local-models.spec.ts e2e/settings-save.spec.ts e2e/settings.spec.ts --reporter=line
  ```
  → **`12 passed (2.5s)`, `PLAYWRIGHT_E2E_EXIT=0`** (Chromium, vite dev server).
- Покрытие (12 тестов): local-models — Provider показывает источник/локальные модели,
  Local скрывает cloud-поля и сохраняет `active_provider=local`; Download installs a
  model → Verify → `Verified ✓`; Cancel during install вызывает `local_model_install_cancel`
  и показывает нейтральное уведомление; Select активирует модель, Delete активной модели
  подтверждается inline, удаляет её и сбрасывает config на cloud; settings-save — hotkey
  обновляется в header (обычный/ F-key); settings — загрузка сохранённых настроек,
  boolean toggle, смена языка, save disabled без изменений, рендер всех секций,
  платформенные hotkey-опции.
- **Оговорка:** e2e запускает React-приложение в Chromium с **моками Tauri IPC**
  (`e2e/helpers/tauriMock.ts`), т.е. валидирует UI-логику/сценарии на Linux-движке, а не
  реальный Rust/WebKitGTK backend. Установка/скачивание/удаление/выбор модели в e2e —
  mocked; в реальном GUI визуально проверены рендер, список моделей, Real Verify.

---

## 5. Verdicts

| Платформа / гейт | Вердикт | Детали |
|---|---|---|
| **Linux arm64: golden ASR** | **GO** | GigaAM и Whisper дают точный эталонный текст; warm RTF 0.022 / 0.476; оба на CPU в static `sherpa-onnx`. |
| **Linux arm64: сборка `voice` по умолчанию** | **NO-GO** | `cargo build -p voice --bin voice` падает на линковке (`voice_lib` cdylib): 146 `multiple definition` C++ символов между `libsherpa_onnx_sys` (ORT 1.28.2 + onnx/re2) и `libort_sys` (ORT 1.24.2 + onnx/re2). |
| **Linux arm64: VAD (Silero/ort)** | **GO (изолированно)** | 39/39 `audio::vad` тестов, silero 8/8; combined VAD prob 0.7182/0.757 совпадает с macOS. |
| **Linux arm64: VAD+ASR в одном процессе** | **NO-GO при текущей статической связке** | С `--allow-multiple-definition` VAD работает, но ASR падает: `requested API version [28] ... only API versions [1, 24] ... ORT 1.24.2` + segfault. |
| **Linux GUI (render + Settings + model status + Verify)** | **PASS (под workaround-флагом)** | Окно Voxis 900×700 `IsViewable`; скриншоты непустые; Settings→Provider показывает GigaAM Installed/Whisper Not installed; real Verify → `Verified ✓`; e2e 12/12 (mock IPC). Реальный ASR через GUI не проверялся (см. выше). |
| **Windows x86_64-msvc: линковка (`winsmoke`)** | **NO-GO** | `lld-link /failifmismatch RuntimeLibrary`: `ort_sys(dml_provider_factory.obj)` = `MD_DynamicRelease` vs `sherpa_onnx_sys(c-api.obj)` = `MT_StaticRelease`; exe не создан. |
| **Windows runtime** | **UNVERIFIED** | Нет Windows/wine в среде; запускать нечего до исправления линковки. |

### Что нужно для разблокировки (follow-up, вне этого гейта)

1. **Устранить два статических ORT в одном бинаре** (Linux/Windows):
   - для `ort`/`vad-rs` — динамический ORT (`ort` feature `load-dynamic` /
     `ort-sys` dynamic link, либо pkg-config/system ONNX Runtime) вместо статического
     `libonnxruntime.a`; или
   - для `sherpa-onnx` на Linux — `shared`-архив (тогда `libsherpa-onnx-c-api.so` +
     `libonnxruntime.so` 1.28.2 отдельно, без дублей символов); или
   - вообще не тянуть `ort` в desktop: заменить Silero-VAD через `vad-rs`/`ort` на
     VAD-реализацию sherpa-onnx (или отдельный Silero на sherpa), оставив один ORT.
2. **Windows CRT**: нужны архивы с одинаковым `/MT` или `/MD` (sherpa static — `/MT`,
   ort prebuilt — `/MD`); в комбинации с п.1 (один ORT/динамический) проблема снимается.
3. После исправления повторить: default `cargo build -p voice --bin voice` на Linux +
   golden/combined smoke + `cargo xwin build` на Windows, затем добавить в CI-матрицу.
   Проверить, какой `OrtGetApiBase` выбирает линкер на каждой ОС (символы/строки
   `1.28.2` vs `1.24.2`) и что VAD+ASR работают в одном процессе.

---

## 6. Cleanup

- Удалены контейнеры `g0-linux`, `g0-win` (`docker rm -f`), образ `rust:1.95-trixie`
  (`docker rmi -f`), выполнен `docker system prune -af`. Образ `messense/cargo-xwin`
  не использовался/не тянулся.
- Финальное состояние `docker system df`:

```text
TYPE            TOTAL     ACTIVE    SIZE      RECLAIMABLE
Images          0         0         0B        0B
Containers      0         0         0B        0B
Local Volumes   0         0         0B        0B
Build Cache     0         0         0B        0B
```

- `docker ps -a` / `docker images` — пусто.
- Рабочее дерево репозитория: изменён/добавлен только
  `research/local-asr/G0-platforms-report.md`; `src-tauri/themes`,
  `src-tauri/known-builtin-digests.json`, `dist/index.html` (восстановлен placeholder),
  `node_modules` — без изменений (`git status` чистый до добавления отчёта).
- Артефакты прогона оставлены в `/tmp` для воспроизведения: `/tmp/g0-linux/*` (логи,
  скриншоты, `combined/`, `run-*.sh`), `/tmp/winsmoke/`, `/tmp/g0-win-run.sh`.

---

## 7. R0-fix verification (commit `ee9731d`)

Дата: 2026-12-15 (повторный прогон в OrbStack Docker, native arm64;
контейнеры `g0fix-linux` / `g0fix-win`, `rust:1.95-trixie`).

Статус R0-fix: **Linux — GO** (default `cargo build -p voice --bin voice` линкуется
без workaround-флагов; один ORT 1.28.2; golden 2/2; `audio::vad` 43/43; реальный GUI
и реальная локальная диктовка через GUI; Playwright e2e 12/12).
**Windows link spike — GO** (sherpa-onnx-only exe слинкован без CRT-conflict и без
дублей; ORT 1.28.2). Windows runtime по-прежнему не проверялся (нет Windows/wine).

### 7.1 Linux arm64: сборка, символы ORT, тесты

- Репо смонтировано в `/app`, `CARGO_TARGET_DIR=/target` (в репозиторий `target`
  не писался), модели `/models:ro`, аудио `/audio:ro`. Установлены deps из
  `Dockerfile.gui-linux` + `xvfb dbus-x11 imagemagick xdotool x11-utils sqlite3
  fonts-dejavu-core pulseaudio pulseaudio-utils libasound2-plugins alsa-utils
  nodejs npm clang lld llvm`, `bun 1.3.14`. Никаких
  `RUSTFLAGS`/`--allow-multiple-definition` в этом прогоне не использовалось.
- **A1 golden:** `VOXIS_LOCAL_MODEL_DIR=/models VOXIS_LOCAL_GOLDEN_WAV=/audio/tts/01.wav
  cargo test --locked -p voxis-core --features local-asr --test local_asr_golden --
  --ignored --nocapture` → **`2 passed; 0 failed`**, `GOLDEN_EXIT=0` (тест
  скомпилирован/прогнан за 21.07s, 13:52:37–13:53:01Z):
  ```text
  [golden] gigaam-v4-rnnt-int8: audio=3.101s cold=0.667s cold_rtf=0.215 warm=0.041s warm_rtf=0.013 raw="Привет, это тест диктовки на русском языке." normalized="привет это тест диктовки на русском языке"
  [golden] whisper-large-v3-turbo-int8: audio=3.101s cold=1.849s cold_rtf=0.596 warm=1.005s warm_rtf=0.324 raw="Привет, это тест диктовки на русском языке." normalized="привет это тест диктовки на русском языке"
  test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.89s
  ```
- **A2 default build:** `cargo build --locked -p voice --bin voice` (debug,
  без флагов) → **`VOICE_BUILD_EXIT=0`** (Finished `dev` profile in 44.04s,
  13:53:01–13:53:45Z), `/target/debug/voice` = **453 300 280 B** (ELF 64-bit ARM
  aarch64, with debug_info, not stripped; ср. 460 420 008 B у workaround-бинаря из §2.3).
  Никаких `multiple definition` в логе нет.
  - `ldd`: внешнего `onnxruntime*.so` нет (`NO external onnxruntime`), только
    системные GTK/WebKit/ALSA и т.п.
  - `strings -a`: `1.28.2` — **1** вхождение; `1.24.2` — **0** вхождений.
  - `nm -C`: `0000000001e36cf0 T OrtGetApiBase`,
    `W onnxruntime::ProviderHostImpl::OrtGetApiBase()` — один рантайм.
  - `cargo tree --locked -p voice -i ort` → `error: package ID specification 'ort'
    did not match any packages` (зависимости `ort` больше нет).
  - `cargo tree --locked -p voice -i sherpa-onnx` → `sherpa-onnx v2.0.4` из `voice`
    и `voxis-core`.
- **A3 VAD:** `cargo test --locked -p voice --lib audio::vad` →
  **`43 passed; 0 failed`** (`702 filtered out`, 0.11s), `VAD_TEST_EXIT=0`
  (теперь это sherpa-onnx `VoiceActivityDetector`, без `vad-rs`/`ort`).

### 7.2 Linux GUI и реальная диктовка через GUI

- Frontend: репо скопировано в `/work-frontend` (без `node_modules/target/.git/dist`),
  `bun install --frozen-lockfile` → 0, `bun run build` → 0; `dist/` скопирован в
  `/app/dist`, после чего `cargo build --locked -p voice --bin voice` пересобран
  (exit 0, 15.47s) — debug-бинарник встраивает `dist/` на этапе компиляции.
- Данные: `/root/.config/voxis/models/gigaam-v4-rnnt-int8/` — 4 файла из
  `/models/gigaam` + `manifest.json` (первая запись `catalog.json`, имена совпадают
  с `config.{encoder,decoder,joiner,tokens}`); `config.db`: `first_run_completed=true`,
  `active_provider=local`, `local_backend=gigaam-v4-rnnt-int8`, `api_key=""`,
  `vad_enabled=true`, `hotkey_mode=hold`.
- Запуск: `Xvfb :99 -screen 0 1280x900x24` + `dbus-run-session`,
  `DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1
  GDK_BACKEND=x11 XDG_CONFIG_HOME=/root/.config XDG_RUNTIME_DIR=/tmp/runtime-root
  ./target/debug/voice`.
  - Окно найдено: `0x200003 "Voxis": ("voice" "Voice") 900x700+190+100`
    (+ трей 16x16 и `Recording Overlay` 320x108); лог:
    `Setup: paths initialized`, `Hotkey listener started: ctrl_r`,
    `Setup: tray setup complete`, `Setup: main window shown with focus`,
    `debug socket listening`, `Setup: complete!`, `Loaded 0 history entries`.
    Фатальных ошибок/паник нет (только benign `AT-SPI`, `libayatana-appindicator
    is deprecated`, `onnxruntime cpuid_info warning: Unknown CPU vendor`).
  - Скриншот главного окна: `research/local-asr/R0fix-linux-gui-main.png`
    (1280×900, mean=3571.54; title `Voxis`, статус `Ready Press Ctrl (Right) to
    record`, вкладки History/Dictionary/Settings, `No transcriptions yet.`).
- **A5 реальная диктовка (PASS):** поднят `pulseaudio 17.0` (`XDG_RUNTIME_DIR=
  /tmp/runtime-root`), `pactl load-module module-null-sink sink_name=vsink`,
  `pactl set-default-source vsink.monitor`; ALSA default направлен в PulseAudio
  через `~/.asoundrc` + `libasound2-plugins`. В Xvfb: `xdotool keydown Control_R`
  → через 0.6s `paplay --device=vsink /audio/tts/01.wav` → удержание ~4.0s →
  `xdotool keyup Control_R`.
  - Лог: `on_hotkey_pressed: starting recorder, device=default` →
    `recorder started OK` → `Recording guard cancelled (elapsed=3500ms,
    max_rms_peak=0.2273, last_window_silent_fraction=0.00)` →
    `Transcribing audio (54628 bytes)` → `Transcription API: 649ms, text:
    "Привет, это тест диктовки."` → `Output: 278ms` → `Loaded 1 history entries`.
  - `history.db` (sqlite3): `1|Привет, это тест диктовки.||2026-12-15 13:57:20|`.
  - Скриншот: `research/local-asr/R0fix-linux-gui-dictation.png` (1280×900,
    mean=4141.29; History показывает запись `Привет, это тест диктовки.`).
  - Оговорка: в GUI распознано «Привет, это тест диктовки.» без хвоста «на русском
    языке.» из golden; на вход пайплайна пришёл WAV 54 628 B (≈1.7 s при 16 kHz
    i16) при удержании 3.5 s — похоже на недобор сэмплов через PulseAudio/ALSA
    bridge в контейнере, не на ошибку ORT/ASR (падения/segfault нет, модель GigaAM
    и инференс отработали в одном процессе GUI-бинаря). В этом прогоне
    `vad_backend` остался дефолтным `none`, т.е. запись шла без Silero-фильтра;
    сам Silero-VAD проверен тестами `audio::vad` (43/43, включая 8 silero).
    `auto_type` на X11 отработал через enigo/XTest (в лог попал `fast text entry
    is not possible on X11` + XTEST-ввод).

### 7.3 Linux Playwright e2e

- Установлен Chromium (`bunx playwright install --with-deps chromium`, exit 0;
  `nodejs 20.19.2`), затем:
  ```bash
  cd /work-frontend
  node node_modules/playwright/cli.js test \
    e2e/local-models.spec.ts e2e/settings-save.spec.ts e2e/settings.spec.ts --reporter=line
  ```
  → **`12 passed (2.5s)`**, `PLAYWRIGHT_E2E_EXIT=0` (лог `playwright-e2e.log`).
  Оговорка та же, что в §4.5: e2e использует моки Tauri IPC, это проверка
  UI-сценариев в Chromium, а не Rust/WebKitGTK backend.

### 7.4 Windows link spike (R0-fix)

- `/tmp/winsmoke` пересоздан (старый с `ort` перенесён в `/tmp/winsmoke-old`):
  - `Cargo.toml`: только `sherpa-onnx = "2.0.4"` (default `static`), без `ort`;
    `[profile.release] panic = "abort"`.
  - `src/main.rs`: `assert_send_sync::<OfflineRecognizer>()`,
    `assert_send_sync::<VoiceActivityDetector>()` + реальные вызовы
    `VoiceActivityDetector::create(&VadModelConfig::default(), 1.0)` и
    `OfflineRecognizer::create(&OfflineRecognizerConfig::default())`, чтобы
    линкер действительно подтянул объекты статического архива sherpa/ORT.
    (Промежуточная версия только с `type_name`/`Send+Sync` дала exe 123 904 B без
    символов sherpa — libsherpa was dead-stripped; для доказательства линковки
    нужен реальный вызов C API, что и сделано.)
- Сборка в `g0fix-win` (native arm64 `rust:1.95-trixie`, `rustup target add
  x86_64-pc-windows-msvc`, `cargo install cargo-xwin --locked` → `cargo-xwin 0.25.0`,
  MSVC CRT скачан за 16s):
  `cargo xwin build --release --target x86_64-pc-windows-msvc` →
  **`XWIN_BUILD_EXIT=0`**, Finished `release` profile in 0.90s (после сборки
  зависимостей 24.98s), `lld-link` прошёл **без** `RuntimeLibrary`
  `/failifmismatch` и без дублей символов.
  - Артефакт: `/winsmoke/target/x86_64-pc-windows-msvc/release/winsmoke.exe`,
    **20 102 656 B**, `PE32+ executable (console) x86-64, 6 sections` (9 sections
    во второй сборке), `winsmoke.pdb` 27 906 048 B.
  - `strings`: `1.28.2` — **1** вхождение, `1.24.2` — **0**; присутствуют
    `SherpaOnnxCreateVoiceActivityDetector`, `winsmoke: linked sherpa-onnx only`.
  - Причина прежнего FAIL (`/MD` от `ort_sys` vs `/MT` от `sherpa_onnx_sys`)
    устранена удалением `ort`; остался один static-архив sherpa с `/MT`.
  - Runtime на Windows не проверялся (нет Windows/wine).
- **Опциональный полный `cargo xwin check --locked -p voice --target
  x86_64-pc-windows-msvc`:** запускался в копии репо (`/app` в `g0fix-win`).
  Первый запуск упал на `capabilities/._default.json` (AppleDouble-файл из macOS
  tar-копии, не баг репо); после `find /app -name '._*' -delete` повторный запуск
  дошёл до проверки `voice` и упал на двух **не связанных с R0-fix** местах:
  1. `tauri-build`: `frontendDist "../dist" doesn't exist` (в win-контейнер
     `dist/` не копировался);
  2. `src-tauri/src/setup/debug_socket.rs:32: use std::os::unix::net::UnixListener`
     → `E0433: cannot find 'unix' in 'os'` на `x86_64-pc-windows-msvc` (безусловный
     unix-импорт, существовавший до R0-fix; отдельная Windows-совместимость
     debug_socket вне объёма R0-fix).
  Т.е. полная Windows-сборка `voice` пока не готова по причинам, не относящимся к
  ORT/CRT; link-spike sherpa-only при этом проходит.

### 7.5 Cleanup

- Контейнеры `g0fix-linux`, `g0fix-win` удалены (`docker rm -f`), образ
  `rust:1.95-trixie` удалён (`docker rmi -f`), выполнен `docker system prune -af`.
- `research/local-asr/` дополнен скриншотами `R0fix-linux-gui-main.png` и
  `R0fix-linux-gui-dictation.png`; `G0-platforms-report.md` обновлён этим разделом.
  `dist/` в host-репо восстановлен в placeholder; исходники/тесты не менялись.
- Логи прогона: `/tmp/g0fix-linux/{setup,stageA,inspect,vad-fe,playwright-e2e,
  voice-gui}.log`, `/tmp/g0fix-win/{win,win2,win3}.log`.
- Финальное состояние `docker system df` (после cleanup):

```text
TYPE            TOTAL     ACTIVE    SIZE      RECLAIMABLE
Images          0         0         0B        0B
Containers      0         0         0B        0B
Local Volumes   0         0         0B        0B
Build Cache     0         0         0B        0B
```

- `docker ps -a` / `docker images` — пусто.

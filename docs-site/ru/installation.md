---
title: Установка
layout: default
---

# Установка

## Установка готовой сборки

Сборки лежат на [GitHub Releases](https://github.com/axelbaumlisto/voxis/releases/latest). Ссылки ниже всегда ведут на последнюю версию.

| ОС | Скачать | Примечание |
|---|---|---|
| Windows 10/11 (x64) | [voxis-windows-x64-setup.exe](https://github.com/axelbaumlisto/voxis/releases/latest/download/voxis-windows-x64-setup.exe) | Установщик, без прав администратора; ставит в `%LOCALAPPDATA%\Voxis`. |
| Windows, портативная | `voxis-windows-x64-portable.zip` на странице релиза | Распакуйте куда угодно и запустите `voxis.exe`. |
| macOS 12+ (Apple Silicon) | [voxis-macos-arm64.dmg](https://github.com/axelbaumlisto/voxis/releases/latest/download/voxis-macos-arm64.dmg) | Откройте DMG и перетащите Voxis в «Программы». |
| macOS, Homebrew | `brew install axelbaumlisto/voxis/voxis` | Бинарь командной строки `voxis`. |
| Linux x64 | `Voxis_<версия>_amd64.deb` / `Voxis-<версия>-1.x86_64.rpm` на странице релиза | Или голый [voxis-linux-x64-gui](https://github.com/axelbaumlisto/voxis/releases/latest/download/voxis-linux-x64-gui): `chmod +x voxis-linux-x64-gui && ./voxis-linux-x64-gui`. |

**Подпись.** Сборки для macOS подписаны Developer ID и нотаризованы Apple — Gatekeeper открывает их без предупреждений. Сборки для Windows пока без подписи кода: при первом запуске SmartScreen может показать «Система Windows защитила ваш компьютер» — нажмите **«Подробнее» → «Выполнить в любом случае»**.

**Рантайм Windows.** Установщик и портативный zip несут Microsoft Visual C++ runtime. Голый `voxis-windows-x64-gui.exe` на странице релиза — нет; ему нужен установленный [Visual C++ Redistributable 2015–2022](https://aka.ms/vs/17/release/vc_redist.x64.exe).

**Проверить версию:** `voxis --version` (Homebrew) или `voice --version` (пакет Linux) печатает `voxis <версия>`, не запуская приложение.

После установки добавьте ключ транскрипции — см. раздел ниже.

## Сборка из исходников

### Требования

- Bun для фронтенд-скриптов.
- Rust и Cargo для бэкенда Tauri.
- Системные зависимости, требуемые Tauri v2, WebKitGTK, appindicator, рендерингом SVG, `patchelf` и ALSA в Linux.
- API-ключ транскрипции, настроенный локально в настройках приложения.

В CI репозитория устанавливаются следующие пакеты Ubuntu для тестов бэкенда:

```bash
sudo apt-get install -y libgtk-3-dev libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libasound2-dev
```

### Настройка для разработки

```bash
bun install
bun run tauri dev
```

Конфигурация разработчика Tauri запускает `bun run dev` и обслуживает фронтенд на `http://localhost:5173`.

### Сборка

```bash
bun run tauri build
```

Конфигурация сборки Tauri сначала запускает `bun run build`. Этот скрипт выполняет `bun run build:themes`, проверку типов TypeScript (`tsc`) и рабочую сборку Vite.

Настроенные цели сборки Tauri: `app`, `dmg`, `deb` и `rpm`. В Linux готовые пакеты сохраняются в `src-tauri/target/release/bundle/`.

### Заметки по пакетам Linux

Конфигурация сборки Tauri включает форматы Debian и RPM. Результат сборки зависит от хоста и установленных инструментов; установите зависимости для Linux, указанные выше, перед сборкой или запуском тестов на системах на базе Ubuntu.

## API-ключи

По умолчанию Voxis использует облачную транскрипцию. Для стандартного endpoint Groq:

1. Создайте аккаунт и войдите на [console.groq.com](https://console.groq.com/).
2. Откройте **API Keys** в консоли Groq.
3. Создайте новый ключ и скопируйте его (показан только один раз).
4. Вставьте его в **Settings → Транскрипция → API Key**.
5. Используйте стандартную модель `whisper-large-v3` или выберите `whisper-large-v3-turbo` в Настройках.

Формат ключа:

- Вставляйте только сам ключ — без префикса `Bearer `, без кавычек и лишних пробелов.
- Ключи Groq обычно выглядят как `gsk_...`.
- Ключи OpenAI обычно выглядят как `sk-...`; это лишь пример формата ключей OpenAI. Устаревшая метка `cloud_provider` больше не является контролом Настроек; клиент транскрипции использует конечную точку, совместимую с Groq, если в Настройках → Транскрипция не задан «Пользовательский URL эндпоинта» (хранится как `api_url_override`; также может задаваться в тестах или кастомной сборке).

Проверьте текущие лимиты и цены Groq в консоли.

Для self-hosted или других protocol-совместимых конечных точек транскрипции вместо Groq см. [Self-Hosted транскрипция](self-hosted-transcription.md).

Не добавляйте API-ключи в коммиты. Настраивайте ключи для транскрипции и (опционально) для LLM через интерфейс приложения; код сохраняет их в локальном хранилище конфигурации, а не загружает автоматически из переменных окружения. См. [Безопасность](security.md).

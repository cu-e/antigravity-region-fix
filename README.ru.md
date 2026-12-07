> **Предупреждение.** ПО предоставляется исключительно в исследовательских и диагностических целях, без каких-либо гарантий. Пользователь несёт полную ответственность за соблюдение правил сервиса и применимого законодательства.

# Antigravity Regional Fix

[English](README.md) · [MIT](LICENSE) · [Credits](THIRD_PARTY_NOTICES.md) · [Тестирование](TESTING.md)

Инструмент для устранения клиентских региональных ограничений в Antigravity (CLI, Desktop App, IDE).

## Компоненты

- **`pagy`** — wrapper для CLI `agy`. Который автоматически проверяет и применяет патч перед запуском, передавая все аргументы оригинальному бинарнику.
- **`antigravity-region-fix`** — утилита управления патчами: проверка статуса, патчинг и откат CLI, десктопного приложения и IDE.

## Установка

### Готовые бинарники

Скачайте релиз для вашей платформы со страницы [Releases](https://github.com/cu-e/antigravity-region-fix/releases):

- **Windows:** скачайте и запустите `antigravity-region-fix-windows-installer.exe` (установка в один клик) либо распакуйте архив и выполните:
  ```powershell
  .\install.ps1
  ```
- **Linux / macOS:** скачайте и распакуйте архив, затем запустите скрипт установки:
  ```sh
  sh install.sh
  ```
  Также в релизах доступны отдельные автономные бинарники `pagy` и `antigravity-region-fix`.

Каталоги установки по умолчанию:

- Linux / macOS: `~/.local/bin`
- Windows: `%LOCALAPPDATA%\Programs\AntigravityRegionFix\bin`

Для установки в произвольный каталог используйте параметр `--bin-dir`:

```sh
sh install.sh --bin-dir /path/to/bin
```

### Сборка из исходников

Требуется Rust 1.88+:

```sh
cargo build --release --locked --bins
./target/release/antigravity-region-fix install
```

В Windows:

```powershell
.\target\release\antigravity-region-fix.exe install
```

## Использование

### Запуск CLI

Используйте `pagy` вместо `agy`. Все флаги и аргументы, кроме параметра wrapper `--proxy`, передаются напрямую:

```sh
pagy
pagy --help
pagy models
pagy --mode plan --print "Hello"
```

### Прокси

```sh
pagy --proxy 'socks5://user:password@host:1080'
pagy --proxy 'socks5://host:1080' --model gemini-3.8-flash-high
```

Поддерживается и `--proxy=URL`, а также схемы `socks5h://`, `http://`, `https://`.
Параметр задаёт переменные прокси только для запускаемого CLI, переопределяя
унаследованные настройки прокси и `NO_PROXY`. Без него окружение не меняется.
После `--` все аргументы передаются в CLI буквально. Пароль не сохраняется
wrapper в настройках, но команда может попасть в историю оболочки.

### Управление патчами

Перед патчингом или откатом закройте соответствующие приложения и активные сессии CLI.

```sh
# Проверка состояния
antigravity-region-fix status

# Применение патчей
antigravity-region-fix patch cli
antigravity-region-fix patch app
antigravity-region-fix patch ide

# Восстановление оригиналов
antigravity-region-fix restore all
# или по отдельности: restore cli | app | ide

# Удаление
antigravity-region-fix uninstall
```

## Ошибки региона при запросе к API

Патч меняет только локальную проверку допуска. Успешное применение патча, вход
и даже `pagy models` не подтверждают доступ к генерации для каждой модели.

Если запрос возвращает `FAILED_PRECONDITION: User location is not supported for the API use`,
проверьте реальную генерацию, а не применяйте патч повторно:

```sh
pagy --mode plan --print-timeout 45s --print "Reply with exactly OK. Do not use tools."
# Явный выбор доступной альтернативы:
pagy --model claude-sonnet-5-5-low
```

На Linux CLI 1.5.2 при проверке 10 ноября 2026 года Gemini 3.8 Flash и Gemini 4
Argon возвращали эту ошибку, а Claude Sonnet 5.5 (Low) отвечал `OK` с тем же
аккаунтом и патчем. Результат зависит от аккаунта и сети. В журнале CLI также
зафиксирован ответ `LOCATION_NOT_ELIGIBLE`, `detected_location: RU` от
`aicode.googleapis.com`.

[CLIProxyAPI](https://github.com/router-for-me/CLIProxyAPI/blob/main/internal/runtime/executor/antigravity_executor_request.go)
использует `daily-cloudcode-pa.googleapis.com` для потребительских аккаунтов;
этот CLI уже обращается к нему для запросов Code Assist. Одна замена адреса
не подтверждает исправление. `USE_AICODE=false` и два доступных локальных
прокси также не устранили ошибку генерации Gemini в этом окружении. Для Gemini
остаётся нужен сетевой маршрут, который принимает API Google; проверяйте его
реальным запросом Gemini. `pagy` наследует стандартные `HTTPS_PROXY` / `HTTP_PROXY`
и не выбирает прокси автоматически.

## Пути и переменные окружения

Стандартные пути определяются автоматически. При нестандартном расположении используйте переменные окружения или параметры CLI:

| Переменная       | Параметр CLI | Назначение                                           |
| ---------------- | ------------ | ---------------------------------------------------- |
| `PAGY_AGY`       | `--path-cli` | Путь к бинарнику `agy`                               |
| `PAGY_APP`       | `--path-app` | Путь к `resources/bin/language_server` приложения    |
| `PAGY_IDE`       | `--path-ide` | Путь к `resources/app/out/main.js` IDE               |
| `PAGY_STATE_DIR` | —            | Каталог состояния (блокировки, манифест, кэш)        |
| `PAGY_NO_CACHE`  | —            | Принудительная проверка без использования кэша (`1`) |

## Резервные копии и целостность

- Оригиналы сохраняются рядом с целевыми файлами с расширением `.agybak`.
- Контрольные суммы SHA-256 сохраняются в `.pagy.json` для надежного отката.
- В macOS автоматически выполняется ad-hoc подпись модифицированных бинарников и снятие атрибута карантина.

## Разработка

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked --bins
```

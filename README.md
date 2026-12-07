> **Warning.** This software is provided for research and diagnostic purposes only, AS IS, without warranty of any kind. You are solely responsible for compliance with applicable laws and service terms.

# Antigravity Regional Fix

[Русский](README.ru.md) · [MIT](LICENSE) · [Credits](THIRD_PARTY_NOTICES.md) · [Validation](TESTING.md)

A tool to bypass client-side regional restrictions in Antigravity (CLI, Desktop App, and IDE).

## Components

- **`pagy`** — Transparent wrapper for the `agy` CLI. Verifies and applies patches on launch, forwarding all arguments to the original binary.
- **`antigravity-region-fix`** — Management utility to inspect, patch, and restore the CLI, desktop application, and IDE.

## Installation

### Release Bundle & Binaries

Download the release for your platform from [Releases](https://github.com/cu-e/antigravity-region-fix/releases):

- **Windows:** download and run `antigravity-region-fix-windows-installer.exe` (one-click installer) or extract the zip archive and run:
  ```powershell
  .\install.ps1
  ```
- **Linux / macOS:** download and extract the archive, then run the installation script:
  ```sh
  sh install.sh
  ```
  Standalone executable binaries (`pagy` and `antigravity-region-fix`) are also provided directly in the release assets.

Default install locations:

- Linux / macOS: `~/.local/bin`
- Windows: `%LOCALAPPDATA%\Programs\AntigravityRegionFix\bin`

To install to a custom directory, use `--bin-dir`:

```sh
sh install.sh --bin-dir /path/to/bin
```

### Build from Source

Requires Rust 1.88+:

```sh
cargo build --release --locked --bins
./target/release/antigravity-region-fix install
```

On Windows:

```powershell
.\target\release\antigravity-region-fix.exe install
```

## Usage

### CLI Wrapper

Use `pagy` as a drop-in replacement for `agy`. Arguments and flags other than the wrapper’s `--proxy` option are forwarded directly:

```sh
pagy
pagy --help
pagy models
pagy --mode plan --print "Hello"
```

### Proxy

```sh
pagy --proxy 'socks5://user:password@host:1080'
pagy --proxy 'socks5://host:1080' --model gemini-3.8-flash-high
```

`--proxy=URL` and the `socks5h://`, `http://`, `https://` schemes are also accepted.
The option sets proxy environment variables for the launched CLI only, overriding
inherited proxies and `NO_PROXY`. Without it, the environment is unchanged.
Arguments after `--` are forwarded literally. The wrapper does not save the
password to settings, but your shell may record the command in its history.

### Patch Management

Close target applications and active CLI sessions before patching or restoring.

```sh
# Check status
antigravity-region-fix status

# Apply patches
antigravity-region-fix patch cli
antigravity-region-fix patch app
antigravity-region-fix patch ide

# Restore originals
antigravity-region-fix restore all
# or individually: restore cli | app | ide

# Uninstall
antigravity-region-fix uninstall
```

## API location errors

The patch changes the local eligibility check only. A successful patch, login or
`pagy models` does not prove that generation is available for every model.

If generation returns `FAILED_PRECONDITION: User location is not supported for the API use`,
check a real request rather than applying the binary patch again:

```sh
pagy --mode plan --print-timeout 45s --print "Reply with exactly OK. Do not use tools."
# Select an available alternative explicitly:
pagy --model claude-sonnet-5-5-low
```

On Linux CLI 1.5.2, tested November 10, 2026, Gemini 3.8 Flash and Gemini 4 Argon
returned this error while Claude Sonnet 5.5 (Low) returned `OK` with the same
account and local patch. This is an account/network-specific result, not a guarantee
that Claude is available elsewhere. A CLI log also reported `LOCATION_NOT_ELIGIBLE`
with `detected_location: RU` from `aicode.googleapis.com`.

[CLIProxyAPI](https://github.com/router-for-me/CLIProxyAPI/blob/main/internal/runtime/executor/antigravity_executor_request.go)
uses `daily-cloudcode-pa.googleapis.com` for consumer credentials, which this CLI
already uses for Code Assist requests. Merely replacing that hostname does not
establish a fix. `USE_AICODE=false` and the two reachable local proxy listeners
also did not resolve the Gemini generation error in this environment. For Gemini,
a network route accepted by Google's API is still required; verify it with a real
Gemini prompt before claiming success. Standard `HTTPS_PROXY` / `HTTP_PROXY`
variables are inherited by `pagy`; no proxy is selected automatically.

## Paths & Environment Variables

Standard installation paths are detected automatically. For custom locations, use flags or environment variables:

| Environment Variable | CLI Flag     | Target                                        |
| -------------------- | ------------ | --------------------------------------------- |
| `PAGY_AGY`           | `--path-cli` | Path to `agy` executable                      |
| `PAGY_APP`           | `--path-app` | Path to `resources/bin/language_server` (app) |
| `PAGY_IDE`           | `--path-ide` | Path to `resources/app/out/main.js` (IDE)     |
| `PAGY_STATE_DIR`     | —            | State directory (locks, manifest, cache)      |
| `PAGY_NO_CACHE`      | —            | Force full signature scan without cache (`1`) |

## Backups & Integrity

- Original files are preserved alongside targets with a `.agybak` extension.
- SHA-256 hashes are tracked in `.pagy.json` for reliable restoration.
- On macOS, modified binaries and bundles are automatically ad-hoc signed and cleared of quarantine attributes.

## Development

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked --bins
```

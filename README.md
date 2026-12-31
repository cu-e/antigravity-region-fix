> **Warning.** This software is provided for research and diagnostic purposes only, AS IS, without warranty of any kind. You are solely responsible for compliance with applicable laws and service terms.

# Antigravity Regional Fix

[Русский](README.ru.md) · [MIT](LICENSE) · [Credits](THIRD_PARTY_NOTICES.md) · [Validation](TESTING.md)

A tool to bypass client-side regional restrictions in Antigravity (CLI, Desktop App, and IDE).

## Components

- **`ppagy`** — Patch Panel for CLI, Desktop and IDE launch settings.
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
  Standalone executable binaries (`pagy`, `ppagy` and `antigravity-region-fix`) are also provided directly in the release assets.

Default install locations:

- Linux / macOS: `~/.local/bin`
- Windows: `%LOCALAPPDATA%\Programs\AntigravityRegionFix\bin`

To install to a custom directory, use `--bin-dir`:

```sh
sh install.sh --bin-dir /path/to/bin
```

### Build from Source

Requires Rust 1.88+. Linux builds also need `pkg-config` and OpenSSL development files (`pkgconf openssl` on Arch, `pkg-config libssl-dev` on Debian/Ubuntu).

```sh
cargo build --release --locked --bins
./target/release/antigravity-region-fix install
```

On Windows:

```powershell
.\target\release\antigravity-region-fix.exe install
```

## Usage

### Accounts and quota

```sh
pagy session add personal    # name the current account or sign in
pagy session add work        # offer to switch accounts using agy
pagy session list            # ● marks the active profile
pagy session use personal    # select the profile and verify the sign-in
pagy session status
pagy session remove work     # forget the name and stay signed in
pagy session logout          # sign out of the shared agy session
```

[Native agy sign-in](https://antigravity.google/docs/install/) is shared across local clients. One account is active at a time. `sessions.json` stores only local names and hashes of email addresses for verification. The CLI handles tokens. Switching accounts requires confirming sign-out and signing in again. If you select a different address, agy stays signed in to that account and pagy reports the mismatch without changing the saved profile. Use `--no-browser` with `add` or `use` for terminal sign-in. The `--yes` flag confirms sign-out without prompting and can affect Desktop and IDE sessions.

Press **U** in `ppagy` to see remaining quota by model group for the active account. **R** refreshes, the arrow keys scroll and **Esc** returns to the panel. Use `ppagy usage` in a terminal or `ppagy usage --json` in scripts. This requires [agy usage --json](https://antigravity.google/docs/cli/reference/) and uses the CLI proxy settings.

### Local widget API

Start `ppagy serve` in a dedicated terminal. Keep it running while using the endpoint. Use `--port 18080` for a different port. Test the default endpoint from another terminal.

```sh
curl -fsS http://127.0.0.1:17873/v1/usage
```

The response includes `version` (1), `updated_at` (Unix seconds) and `groups[]`. Each group has a `name` and `buckets[]`. Each bucket reports the `window` such as `5h` or `weekly`, `remaining_percent` from 0 to 100 and a `reset_time` timestamp with time zone. Unknown values are `null`. Errors return HTTP 503. The server caches results for up to 60 seconds and failures for 10 seconds.

The read-only service binds to `127.0.0.1`. Local processes can read the quota without a password. Responses omit email addresses, profile names, tokens and proxy settings. Widgets that run commands can use `ppagy usage --json` without a server.

### Persistent proxies and application paths

Run `ppagy` in a terminal. Select CLI, Desktop or IDE with **← →** or **1 / 2 / 3**. Use **↑ ↓** to select a row, **Enter** to edit or save, **Esc** to cancel and **Q** to quit. The panel uses Russian labels.

- Enter a **URL** such as `socks5://127.0.0.1:1080` to enable that profile. **Space** on **Прокси** toggles **● / ○** without deleting the URL. On Desktop or IDE press **C** on either row to copy and enable the CLI URL. The profiles are independent.
- Enable **Legacy login** for persistent Google OAuth. An enabled CLI proxy or legacy login adds `--no-server` unless you explicitly select a server mode.
- Set **Приложение** to the executable. Desktop and IDE have a separate **Файл патча** path for `language_server` or `main.js`. **Tab / Shift+Tab** cycle through matching paths. **Ctrl+U** clears a field. Save an empty path to restore discovery, or an empty URL to remove it. Explicit `--path-*` options and `PAGY_*` variables override saved paths.

For the older **Desktop** sign-in screen, fully quit the app, including the tray process. Run `ppagy app --legacy-login` once or enable **Desktop → Legacy login** in the panel and launch with `ppagy app`. On Linux, Desktop 2.43.1 shows **Continue with Google** and **Use Business Account** in this mode. For a personal account choose **Continue with Google**. This option sets `AGY_UNIFIED_LOGIN=false` for Desktop, keeps its proxy profile and leaves CLI and IDE unchanged. It requires no file patch. The service still determines plan eligibility.

On Linux the panel looks for each application automatically, including split installations with `~/.local/bin/antigravity` and `~/.local/opt/Antigravity/resources/bin/language_server`. Press **A** outside an editor to return the current profile to auto-discovery. The panel only clears manual paths if it finds both files. Proxy and login settings stay unchanged.

Run `ppagy scan app` for a read-only Desktop check or `ppagy scan` for all three clients. The scan ignores manually saved paths, respects environment overrides and reports the version from `package.json` when available, including manifests inside `resources/app.asar`. A `0 matches` error means the file was found but the patch signature was not recognized. Include the version and reported SHA-256 when reporting a compatibility problem.

On Linux, the panel recognizes both `antigravity-app` and `antigravity`. Close any running Desktop instance before using `ppagy app` to launch it with the saved proxy profile. This command works independently of patch detection.

```sh
ppagy show  # print profiles with credentials masked
pagy        # CLI
ppagy app   # Desktop
ppagy ide   # IDE
```

Quit running instances before relaunching. For Linux menu entries, use the absolute path to `ppagy` followed by `app` or `ide` in the shortcut's `Exec` line and preserve the original file arguments. Launching the original executable directly skips the profile. The launcher passes proxy environment variables to child processes and `--proxy-server` to Electron. Disabled profiles inherit the existing environment.

### Proxies with credentials

In `ppagy`, select **Desktop** or **IDE**, edit **URL**, paste the address and press **Enter**. Examples include `socks5://user:password@proxy.example:1080` and `https://user:password@proxy.example:8443`. Encode reserved characters in credentials, including `@` as `%40`, `/` as `%2F`, `#` as `%23` and `%` as `%25`. Press **C** on the URL row to copy the CLI setting.

When a Desktop or IDE profile contains credentials, `ppagy` starts a SOCKS5 listener on a random port on `127.0.0.1`. It authenticates to SOCKS5 / SOCKS5h upstreams with username and password, or uses Basic authentication with CONNECT for HTTP / HTTPS proxies. Electron receives only the local address. This relay supports TCP and never retries a refused connection directly.

If an authenticated SOCKS5 proxy returns a general CONNECT failure (`0x01`), the relay retries through the same proxy up to twice, waiting 200 ms and then 600 ms. All attempts share the 20-second handshake timeout. Authentication errors and other reply codes stop immediately. Application data flows only after a successful connection.

To diagnose an authenticated proxy, fully close the app and run `PPAGY_PROXY_DEBUG=1 ppagy app` or `PPAGY_PROXY_DEBUG=1 ppagy ide` in zsh or bash. The relay reports each destination host, port and CONNECT result without printing proxy credentials. By default it reports only the first error and omits the destination. With a proxy enabled, Desktop and IDE receive `localhost,127.0.0.1,::1` in `NO_PROXY` and `no_proxy` for local communication.

Keep `ppagy` running until the app exits. The relay stops when the launched process exits. For custom paths select the application executable. A script that immediately detaches will stop the relay too early. Other programs on the same machine can also use the local port without a password while the app runs.

Saved URLs are plaintext in `panel.json` in the state directory (typically `~/.local/state/antigravity-region-fix` on Linux, file mode `0600`). Uninstall keeps this file. For a one-time CLI override, use `--proxy` to avoid writing the URL to the file.

### CLI Wrapper

Use `pagy` as a drop-in replacement for `agy`. Arguments and flags other than `--proxy` and `--legacy-login` are forwarded directly:

```sh
pagy
pagy --help
pagy models
pagy --mode plan --print "Hello"
```

### Location error during sign-in

For a personal account on CLI 1.6, try `pagy --legacy-login` and select
**Google OAuth**. Run `pagy --legacy-login models` to check the model list.

This option sets `AGY_UNIFIED_LOGIN=false` for the child process and adds
`--no-server` to avoid reusing a server with different login settings.
You can also save this choice in `ppagy`. For enterprise SSO, keep
using plain `pagy`. Changing the login flow does not guarantee account
or model access.

### Proxy

```sh
pagy --proxy 'socks5://user:password@host:1080'
pagy --proxy 'socks5://host:1080' --model gemini-3.8-flash-high
```

`--proxy=URL` and the `socks5h://`, `http://`, `https://` schemes are also accepted.
The option sets proxy environment variables for the launched CLI only, overriding
inherited proxies and `NO_PROXY`. Without it, the CLI profile or inherited settings apply.
Arguments after `--` are forwarded literally. The wrapper does not save the password from this flag, but your shell may record the command in its history.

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
Gemini prompt before claiming success. Without an active profile or an explicit override, `pagy` inherits the standard proxy variables.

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

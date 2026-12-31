# Validation

Date: September 13, 2026. Version: 0.2.0.

## Named accounts and quota — December 31, 2026

- All 49 tests passed on Linux x64. Formatting, Clippy, release builds and cross-target checks for Windows x64 MSVC and macOS ARM64 passed.
- A CLI fixture exercised initial sign-in, naming an active account, confirmed switching, a mismatched account, keyring failures, logout and removal. The real CLI 1.6.6 was used for read-only status and quota checks. No real account was signed out.
- In a 17-line terminal the release panel loaded both model groups, refreshed and returned to the main view. Four concurrent HTTP reads returned the same snapshot. Tests covered missing and zero limits, invalid percentages, redaction, session cache invalidation, denied origins and rejected writes.

## Desktop Legacy login — December 31, 2026

- On Linux x64, four isolated launches of the original Desktop 2.43.1 verified the UI. A default launch and a launch after disabling the Desktop toggle showed **Use enterprise SSO**. Both `ppagy app --legacy-login` and the saved Desktop setting showed **Use Business Account**. The language server inherited the expected login flag and the local proxy address.
- Selecting **Continue with Google** in both legacy runs displayed **Copy sign-in link**. A local browser stub recorded the destination host `accounts.google.com` without opening the URL. No external network, account authorization, plan selection or generation was tested.
- A terminal test toggled the Desktop setting in a 17-line window, persisted it and verified that the CLI setting and proxy were preserved. All 43 tests, formatting, Clippy, release build and cross-target checks for Windows x64 MSVC and macOS ARM64 passed.

## SOCKS5 retries — December 31, 2026

- All 42 tests passed on Linux x64. Clippy, release builds and cross-target checks for Windows x64 MSVC and macOS ARM64 passed.
- A local SOCKS5 fixture returned two general failures and then success to the release launcher. The client received one success. Codes 2 and 4 stopped immediately. Tests also covered early application bytes, authentication rejection and a persistent failure capped at three attempts. No external traffic or account login was involved.

## Proxy diagnostics — December 31, 2026

- All 40 tests passed on Linux x64. SOCKS5 tests cover upstream reply codes, invalid headers, login rejection and working tunnels.
- A release launcher probe used a local authenticated SOCKS5 fixture. In a single run, the client received codes 2, 4 and 0. Debug mode reported the two rejected destinations and one successful tunnel. The default mode printed the first error without the destination. Neither mode printed the test credentials. The child saw the loopback exceptions in both proxy bypass variables.

## Desktop 2.43.1 diagnostics — December 31, 2026

- Verified the Linux x64 package from [Google](https://storage.googleapis.com/antigravity-public/antigravity-hub/2.43.1-4643048328658944/linux-x64/Antigravity.deb). The scan detected `antigravity-app` and read 2.43.1 from the packed manifest. The unmodified server had SHA-256 `82c8f6c368d77976f3d619f28be0eb42c2a371aa90f18a83d5ad031f3a1b400e`. Patch inspection still reports zero matches for this build.
- In an isolated network namespace with only loopback, `ppagy app` launched the original Desktop headlessly. A test HTTP proxy received startup CONNECT requests and rejected them without forwarding. No login or model requests were tested.
- All 39 tests passed on Linux x64, including a packed manifest, malformed headers, native executable selection and proxy arguments when patch inspection fails.

## Linux path discovery — December 31, 2026

- All 37 tests passed on Linux x64. Formatting, Clippy, release builds and cross-target checks for Windows x64 MSVC and macOS ARM64 passed.
- In an isolated terminal session, pressing A on Desktop cleared both stale path overrides and preserved the proxy, login option and IDE profile. The scan found the launcher under `~/.local/bin` and the Desktop 2.0.11 server under `~/.local/opt/Antigravity`.
- A scan of an unrecognized test executable reported its path and SHA-256 without changing the file or settings. The report omitted proxy credentials.

## Authenticated Desktop and IDE proxies — December 31, 2026

- All 33 tests passed on Linux x64. Formatting, Clippy and the release build passed. Cross-target checks passed for macOS ARM64 and Windows x64 MSVC.
- Isolated headless Desktop and IDE instances reached a test SOCKS5 server with the expected credentials and requested Antigravity hosts. The server refused the destinations without forwarding requests. The upstream password was absent from the child arguments and environment. Both listeners stopped after the applications exited.
- Local tests verified bidirectional traffic, percent-encoded credentials, rejected passwords, HTTP Basic CONNECT, IPv6, and preservation of early tunnel data. An HTTPS proxy fixture with a temporary trust anchor accepted the matching host and failed for a mismatched certificate. No external account or model requests were used for validation.

## Patch Panel — December 31, 2026

- All 29 tests passed on Linux x64. Formatting, Clippy, release builds and cross-target checks for Windows x64 MSVC and macOS ARM64 passed. Cargo still reports the platform-specific `plist` warning on Linux.
- A terminal session in an isolated state directory exercised paste, arrow navigation, URL copying, the legacy login toggle, Unicode and space-containing path completion, save, exit and reload. The settings file had mode 0600. The installed launcher passed distinct URLs and file arguments from the two Linux menu entries to test executables.
- A loopback HTTP proxy recorded CONNECT requests from a copy of CLI 1.6.6 during update checks and from isolated headless Desktop and IDE instances during startup. The listener deliberately returned HTTP 503 without forwarding traffic. These checks cover proxy selection, not authenticated API access, all possible network traffic or a live SOCKS proxy.

## CLI sign-in compatibility — December 31, 2026

- Linux x64 CLI 1.6.0 and 1.6.6 have separate sign-in paths. Unified plan selection calls `checkConsumerPlanEligibility`. The existing patch targets `handleAuthResult.func1` in the earlier flow. No additional binary edits were introduced.
- In isolated profiles, both versions offered Google and enterprise SSO by default. With `pagy --legacy-login`, both offered Google OAuth and Google Cloud project options. Selecting Google OAuth produced a browser sign-in URL. The test stopped there, before account authorization, eligibility validation or generation.
- The native launcher test checks that the option sets `AGY_UNIFIED_LOGIN=false` for the child, passes `--no-server`, works with `--proxy` and remains literal after `--`.

## CLI compatibility update — December 31, 2026

- The previous matcher found zero matches on Linux x64 CLI 1.6.0 and 1.6.6. In `handleAuthResult.func1`, the first stack result from `IneligibilityFromResult` now goes to `[rsp+0xa0]`. Both the original and patched signatures accept this slot and the earlier `[rsp+0xa8]` slot. All other instruction checks remain unchanged.
- All 26 tests passed, including rejection of unknown stack slots and duplicate or mixed signatures. Formatting, Clippy and the release build passed. Cargo still warns about the macOS dependency `plist` on Linux.
- On copies of the three binaries below, `pagy --version` applied the patch and `pagy --help` matched the original CLI output. Only the expected four bytes changed. Reapplying the patch left the file intact and restoring it reproduced the original byte for byte.

| Linux x64 CLI | File offset | Original SHA-256 |
| --- | --- | --- |
| 1.5.31 | `0xd2ad4b4` | `e7d3e36a732ab4feca4021f6443ed154999314ae6674a250c7fee2c8acb05aec` |
| 1.6.0 | `0xdb13ab4` | `46f8a7a8ecf450c1beab8af0efc0de1093f910f87eb057f650952a74ded674df` |
| 1.6.6 | `0xe187354` | `3684c5b1a287ba1e859959dfc8b3e5a395464a5f9e90e18ebcae9c130d75a770` |

The installed wrapper launched the 1.6.6 copy with `--no-server` and reached the sign-in menu. On the installed 1.6.0 CLI, `pagy models` also requested sign-in. Authenticated access and model generation remain unverified.

## CLI compatibility update — December 15, 2026

- Linux x64 CLI 1.5.30 reads the return values of `IneligibilityFromResult` from the stack. The new signature uses the call and those stack accesses to distinguish `handleAuthResult.func1` from `checkConsumerPlanEligibility`, which shares the same initial checks.
- All 25 tests passed, including a fixture containing both sequences. Formatting and the release build passed. Clippy completed successfully with a Cargo warning about `plist`, which the macOS code uses.
- On a copy of the installed CLI, only four bytes changed at file offset `0xcf625d4`. Help output matched the original. Repeated launch and patch operations preserved the file, and restoration reproduced the original byte for byte.
- Original SHA-256 was `54665b3dac7445b08a0c2807e6db12de03ff5872e3d3adb59f8a0a8b1ead9c78`. The installed `pagy --dangerously-skip-permissions` reached the signed-in interactive prompt. No model request was sent.
- After the CLI automatically updated to 1.5.31, the wrapper detected the change and applied the same signature at `0xd2ad4b4`. Only the four expected bytes differed from the backup. The same command again reached the signed-in prompt.

## Proxy launch option — November 13, 2026

- Added `pagy --proxy URL` and `pagy --proxy=URL` for SOCKS5, SOCKS5h, HTTP and HTTPS proxies. The option overrides proxy variables and bypass rules in the child environment only; arguments after `--` remain literal.
- Extended the compiled native wrapper probe to check both option forms, authenticated proxy URLs, all six proxy environment variables, inherited proxy/NO_PROXY overrides, argument forwarding and exit status. Missing/empty/unsupported URLs fail without printing credentials.
- All 24 tests, formatting, Clippy with warnings denied and the release build passed. This verifies launch configuration, not availability of an external proxy or model API.

## Authenticated generation check — November 10, 2026

- Reproduced the reported API error on the actual installed Linux x64 CLI 1.5.2 with the recognized eligibility patch applied.
- Gemini 3.8 Flash (High) and Gemini 4 Argon (Low) failed with `FAILED_PRECONDITION` and HTTP 400. CLI logs separately recorded an AICode configuration request rejected with `LOCATION_NOT_ELIGIBLE`, `detected_location: RU`.
- `USE_AICODE=false` did not resolve Gemini generation. HTTP proxy listeners on localhost ports 40829 and 32859 also failed to resolve it; port 10808 timed out during startup and the diagnostic process was terminated.
- Claude Sonnet 5.5 (Low) returned `OK` both with `USE_AICODE=false` and with the normal environment. These were authenticated generation checks, not merely `--help` or model-list checks.
- The installed user's default model was changed from Gemini 3.8 Flash (High) to Claude Sonnet 5.5 (Low), with the original settings backed up next to `settings.json`. This is a working model alternative, not a Gemini regional bypass.
- The patch notification now explicitly distinguishes local eligibility from API region checks. No additional binary patch or automatic model fallback was introduced.
- A final request through `pagy` without `--model` returned `OK` after changing the saved model. `cargo fmt --check`, all 24 tests and `cargo clippy --locked --all-targets -- -D warnings` passed. The release build and installation passed; the installed wrapper also returned `OK` with the saved default model.

## CLI compatibility update — October 16, 2026

- Added an x64 signature for Linux CLI 1.4.0. After retry handling, `ServerBackend.handleAuthResult.func1` keeps the result in `rcx` and checks `[rcx+8]`. Only that four-byte comparison is replaced; the error and nil-result guards, calls and return-value stores remain intact.
- `cargo test --locked`: 24 tests passed on Linux x64 (2 unit tests and 22 integration tests). The new native probe executes error, nil-result, eligible and ineligible paths before and after patching, verifying that error handling and nil checks retain their behavior. Fixtures also cover exact edits, unrelated code rejection, mixed/duplicate signatures and restoration.
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and the native release build passed.
- Copies of actual Linux x64 CLI 1.4.0 and 1.3.5 binaries passed wrapper `--version`/`--help`, cache reuse, repeated patching and byte-for-byte restoration. Each patch changed exactly four bytes; source binaries were unchanged during these checks.
- CLI 1.4.0 original SHA-256: `60e72242f07c131f75afcd9a9e425d6ee097a1a1b3190ea98ae78fa4180bbfa8`. Patch file offset: `0x8bfda32`.

Authenticated service access and the new signature on native Windows, macOS or ARM64 were not tested.

## CLI compatibility update — October 13, 2026

- Added an x64 signature verified against Linux CLI 1.2.14 and 1.3.4. The same `ServerBackend.handleAuthResult.func1` gate still compares the eligibility byte at `[rax+8]`; the surrounding return-value stores changed. The patch still replaces only that four-byte comparison and requires exactly one recognized gate.
- `cargo test --locked`: 21 tests passed (2 unit tests and 19 integration tests). Regression tests cover the new instruction sequence, exact patch bytes, rejection of nearby unrelated code, duplicate/mixed old and new gates, and backup/restore.
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and the native release build passed.
- Copies of actual Linux x64 CLI 1.2.1, 1.2.14 and 1.3.4 binaries passed wrapper `--version`/`--help`, cache reuse, repeated patching and byte-for-byte restoration. Each patch changed exactly four bytes; source binaries were unchanged during these checks.
- CLI 1.3.4 original SHA-256: `5b93565c5f04ea4f7b79d49d5c3237449bf6ce47b6779e8cf46c1fae97957c98`. Patch file offset: `0x8740189`.

These checks do not verify authenticated service access or the new CLI signature on native Windows, macOS or ARM64.

## Linux x64

- `cargo test --locked`: 19 tests passed (2 unit tests and 17 integration tests).
- `cargo fmt --check` and `cargo clippy --locked --all-targets -- -D warnings`: passed.
- Native release build and installation succeeded. Installed `pagy --version` returns `1.2.2`; status recognizes all three installed clients as patched.
- Copies of the actual CLI, desktop language server and IDE entry point were patched and restored. Restored SHA-256 hashes exactly matched the originals.
- The real CLI's `--help` was checked through the wrapper; repeated launch output and exit status matched direct invocation.

Tests cover executable-range selection for ELF, PE and Mach-O; x64 and ARM64 signatures; consistent universal slices; malformed, ambiguous and unknown inputs; backup integrity and rollback; update detection and cache invalidation; lock contention; reversible installation and rejection of unrelated commands.

A compiled native probe verifies argument forwarding (including empty, Unicode, quoted, multiline and Unix non-UTF-8 arguments), stdin/stdout/stderr, working directory, environment and exit status.

## Startup benchmark

Fifteen interleaved, warmed `--version` runs per command on the same local machine and CLI:

| Command | Median elapsed time |
| --- | ---: |
| Direct `agy` | 56.346 ms |
| Previous Python `pagy` | 232.875 ms |
| Rust `pagy` | 56.537 ms |

The warmed Rust command was about 4.1 times faster than the previous wrapper in this test. These are whole-process timings, not model inference timings. Cold scans, patch operations and other machines will differ; the small difference from direct invocation is within measurement noise.

## Other platforms

Cross-target checks of all targets passed for Windows x64 MSVC, macOS x64 and macOS ARM64. Clippy with warnings denied also passed for Windows x64 MSVC and macOS ARM64.

Windows/macOS execution, macOS signing and Linux ARM64 execution have **not been validated on native systems here**. Executable-format fixtures do not establish native runtime compatibility. GitHub Actions is configured to test and build on Linux, Windows and macOS, but has not run for this local repository.

These checks establish local patch and launcher behavior, not future model availability, compatibility with unknown client versions or provider approval.

use crate::engine::{self, Kind, State};
use crate::relay::Relay;
use crate::settings::{validate_proxy, Settings};
use anyhow::{bail, ensure, Context, Result};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

pub fn state_dir() -> Result<PathBuf> {
    if let Some(path) = env::var_os("PAGY_STATE_DIR") {
        return Ok(path.into());
    }
    Ok(dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .context("No user state directory")?
        .join("antigravity-region-fix"))
}
pub fn lock() -> Result<File> {
    let directory = state_dir()?;
    fs::create_dir_all(&directory)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(directory.join("patch.lock"))?;
    FileExt::try_lock_exclusive(&file).context("Another patch/restore operation is running")?;
    Ok(file)
}

pub fn resolve(kind: Kind, explicit: Option<PathBuf>) -> Result<PathBuf> {
    Settings::load()?.target(kind, explicit)
}

pub(crate) fn discover(
    kind: Kind,
    explicit: Option<PathBuf>,
    _launcher: Option<&Path>,
) -> Result<PathBuf> {
    if let Some(path) = explicit {
        ensure!(path.is_file(), "Not a file: {}", path.display());
        return Ok(path.canonicalize()?);
    }
    if kind == Kind::Cli {
        if let Some(paths) = env::var_os("PATH") {
            for directory in env::split_paths(&paths) {
                let path = directory.join(if cfg!(windows) { "agy.exe" } else { "agy" });
                if path.is_file() {
                    return Ok(path.canonicalize()?);
                }
            }
        }
    }
    let home = dirs::home_dir().context("No home directory")?;
    #[cfg(target_os = "linux")]
    if let Some(path) = crate::discovery::target(&home, kind, _launcher) {
        return Ok(path.canonicalize()?);
    }
    let mut roots = vec![
        home.join(".local/opt"),
        home.join(".local/share"),
        home.join("Applications"),
        PathBuf::from("/Applications"),
        PathBuf::from("/opt"),
        PathBuf::from("/usr/share"),
        PathBuf::from("/usr/local/share"),
    ];
    if cfg!(windows) {
        for variable in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = env::var_os(variable) {
                roots.push(root.into());
            }
        }
        roots.push(home.join("scoop/apps"));
    }
    let suffixes: Vec<&str> = match kind {
        Kind::Cli => {
            if cfg!(windows) {
                vec!["agy.exe"]
            } else {
                vec!["agy"]
            }
        }
        Kind::App => {
            if cfg!(windows) {
                vec!["resources/bin/language_server.exe"]
            } else if cfg!(target_os = "macos") {
                vec!["Contents/Resources/bin/language_server"]
            } else {
                vec!["resources/bin/language_server"]
            }
        }
        Kind::Ide => {
            if cfg!(target_os = "macos") {
                vec!["Contents/Resources/app/out/main.js"]
            } else {
                vec!["resources/app/out/main.js"]
            }
        }
    };
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let mut candidates = Vec::new();
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.contains("backup") || name.contains("rollback") || name.ends_with(".old") {
                continue;
            }
            if name.contains("antigravity") || name == "agy" {
                candidates.push(entry.path());
            }
            if cfg!(windows) && name == "programs" {
                for child in fs::read_dir(entry.path())?.flatten() {
                    let name = child.file_name().to_string_lossy().to_lowercase();
                    if name.contains("antigravity") || name == "agy" {
                        candidates.push(child.path());
                    }
                }
            }
        }
        candidates.sort();
        for candidate in candidates {
            for entry in walkdir::WalkDir::new(candidate)
                .max_depth(8)
                .sort_by_file_name()
                .into_iter()
                .filter_entry(|e| {
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    !name.contains("backup")
                        && !name.contains("rollback")
                        && !name.ends_with(".old")
                })
                .filter_map(Result::ok)
            {
                if entry.file_type().is_file()
                    && suffixes.iter().any(|suffix| entry.path().ends_with(suffix))
                {
                    return Ok(entry.path().canonicalize()?);
                }
            }
        }
    }
    bail!("{} not found. Configure its path in ppagy", kind.name())
}

pub fn process_root(path: &Path, kind: Kind) -> PathBuf {
    if cfg!(target_os = "macos") {
        if let Some(app) = path
            .ancestors()
            .find(|p| p.extension().is_some_and(|x| x == "app"))
        {
            return app.into();
        }
    }
    let levels = match kind {
        Kind::Cli => 0,
        Kind::App => 3,
        Kind::Ide => 4,
    };
    path.ancestors().nth(levels).unwrap_or(path).into()
}
pub fn ensure_stopped(path: &Path, kind: Kind) -> Result<()> {
    let root = process_root(path, kind);
    let matches = |exe: &Path| exe == root || (kind != Kind::Cli && exe.starts_with(&root));
    #[cfg(target_os = "linux")]
    {
        for entry in fs::read_dir("/proc")?.flatten() {
            if let Ok(exe) = fs::read_link(entry.path().join("exe")) {
                ensure!(
                    !matches(&exe),
                    "Close all running {} processes before modifying files",
                    kind.name()
                );
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let result = Command::new("ps").args(["-axo", "comm="]).output()?;
        ensure!(
            result.status.success(),
            "Could not inspect running applications"
        );
        for line in String::from_utf8_lossy(&result.stdout).lines() {
            ensure!(
                !matches(Path::new(line.trim())),
                "Close {} first",
                kind.name()
            );
        }
    }
    #[cfg(windows)]
    {
        let result = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Get-CimInstance Win32_Process | Select-Object -ExpandProperty ExecutablePath",
            ])
            .output()?;
        ensure!(
            result.status.success(),
            "Could not inspect running applications"
        );
        let root = root
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase();
        for line in String::from_utf8_lossy(&result.stdout).lines() {
            let exe = line.trim().to_lowercase();
            ensure!(
                exe != root && !(kind != Kind::Cli && exe.starts_with(&(root.clone() + "\\"))),
                "Close {} first",
                kind.name()
            );
        }
        let _ = matches;
    }
    Ok(())
}
pub fn clear_ide_cache() {
    if let Some(config) = dirs::config_dir() {
        for relative in ["CachedData", "Code Cache/js"] {
            let _ = fs::remove_dir_all(config.join("Antigravity IDE").join(relative));
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Stamp {
    version: String,
    len: u64,
    modified: u128,
    identity: Vec<u64>,
}
fn stamp(path: &Path) -> Result<Stamp> {
    let meta = fs::metadata(path)?;
    #[cfg(unix)]
    let identity = {
        use std::os::unix::fs::MetadataExt;
        vec![
            meta.dev(),
            meta.ino(),
            meta.ctime() as u64,
            meta.ctime_nsec() as u64,
        ]
    };
    #[cfg(windows)]
    let identity = {
        use std::os::windows::fs::MetadataExt;
        vec![
            meta.creation_time(),
            meta.last_write_time(),
            meta.file_attributes() as u64,
        ]
    };
    Ok(Stamp {
        version: env!("CARGO_PKG_VERSION").into(),
        len: meta.len(),
        modified: meta.modified()?.duration_since(UNIX_EPOCH)?.as_nanos(),
        identity,
    })
}
fn cache_path(path: &Path) -> Result<PathBuf> {
    Ok(state_dir()?.join(format!(
        "cli-{}.json",
        engine::hash(path.as_os_str().as_encoded_bytes())
    )))
}
pub fn prepare_cli(path: &Path) -> Result<()> {
    let _guard = lock()?;
    let initial = stamp(path)?;
    let cached = cache_path(path)?;
    if env::var_os("PAGY_NO_CACHE").is_none() {
        if let Ok(bytes) = fs::read(&cached) {
            if serde_json::from_slice::<Stamp>(&bytes).ok().as_ref() == Some(&initial) {
                return Ok(());
            }
        }
    }
    let changed = engine::change(path, Kind::Cli, false)?;
    if changed {
        eprintln!("pagy: local eligibility patch applied; original saved as .agybak; API region checks still apply");
    }
    let final_stamp = stamp(path)?;
    if !changed {
        ensure!(
            initial == final_stamp,
            "CLI changed during inspection; retry pagy"
        );
    }
    engine::atomic_write(&cached, &serde_json::to_vec(&final_stamp)?, None)?;
    Ok(())
}
struct LaunchOptions {
    forwarded: Vec<OsString>,
    proxy: Option<OsString>,
    legacy_login: bool,
}

fn launch_options(args: Vec<OsString>) -> Result<LaunchOptions> {
    let mut forwarded = Vec::new();
    let mut proxy = None;
    let mut legacy_login = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            forwarded.push(arg);
            forwarded.extend(args);
            break;
        }
        if arg == "--legacy-login" {
            legacy_login = true;
            continue;
        }
        let value = if arg == "--proxy" {
            Some(args.next().context("Missing URL after --proxy")?)
        } else {
            arg.to_str()
                .and_then(|s| s.strip_prefix("--proxy="))
                .map(OsString::from)
        };
        if let Some(value) = value {
            let url = value.to_str().context("Proxy URL must be UTF-8")?;
            validate_proxy(url, Kind::Cli)?;
            proxy = Some(value);
        } else {
            forwarded.push(arg);
        }
    }
    Ok(LaunchOptions {
        forwarded,
        proxy,
        legacy_login,
    })
}

pub fn launch(args: Vec<OsString>) -> Result<()> {
    if args
        .first()
        .is_some_and(|s| s == "session" || s == "sessions")
    {
        return crate::session::manage(&args[1..]);
    }
    let options = launch_options(args)?;
    let settings = Settings::load()?;
    let path = settings.launcher(Kind::Cli)?;
    let proxy = options
        .proxy
        .as_deref()
        .and_then(|v| v.to_str())
        .or_else(|| settings.cli.active_proxy());
    prepare_cli(&path)?;
    let mut command = Command::new(path);
    let legacy = options.legacy_login || settings.legacy_login;
    if legacy {
        command.env("AGY_UNIFIED_LOGIN", "false");
    }
    // A shared server can retain a previous login mode or proxy environment.
    let mut flags = options.forwarded.iter().take_while(|arg| *arg != "--");
    if (legacy || settings.cli.enabled)
        && !flags.any(|arg| arg == "--no-server" || arg == "--server")
    {
        command.arg("--no-server");
    }
    command.args(options.forwarded);
    if let Some(url) = proxy {
        proxy_env(&mut command, url, "");
    }
    run(command)
}

// Account and usage commands run the installed CLI without modifying it.
pub(crate) fn account_cli() -> Result<Command> {
    let settings = Settings::load()?;
    let mut command = Command::new(settings.launcher(Kind::Cli)?);
    command.arg("--no-server");
    if settings.legacy_login {
        command.env("AGY_UNIFIED_LOGIN", "false");
    }
    if let Some(url) = settings.cli.active_proxy() {
        proxy_env(&mut command, url, "");
    }
    Ok(command)
}

fn proxy_env(command: &mut Command, url: &str, no_proxy: &str) {
    for key in [
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "ALL_PROXY",
        "https_proxy",
        "http_proxy",
        "all_proxy",
    ] {
        command.env(key, url);
    }
    command.env("NO_PROXY", no_proxy).env("no_proxy", no_proxy);
}

pub fn launch_desktop(kind: Kind, mut args: Vec<OsString>) -> Result<()> {
    ensure!(kind != Kind::Cli, "Expected app or ide");
    let settings = Settings::load()?;
    let path = settings.launcher(kind)?;
    let proxy = settings.profile(kind).active_proxy();
    let relay = proxy
        .filter(|url| url.contains('@'))
        .map(Relay::start)
        .transpose()?;
    // The Linux IDE's bin script starts Electron detached and exits immediately.
    // With a relay, supervise the adjacent Electron binary for its full lifetime.
    #[cfg(target_os = "linux")]
    let path = if relay.is_some() && kind == Kind::Ide && path.ends_with("bin/antigravity-ide") {
        let root = path
            .parent()
            .and_then(Path::parent)
            .context("Invalid IDE path")?;
        let binary = root.join("antigravity-ide");
        if binary.is_file() && root.join("resources/app/out/cli.js").is_file() {
            binary
        } else {
            path
        }
    } else {
        path
    };
    ensure!(
        env::var_os("PPAGY_DESKTOP_LAUNCHER").as_deref() != Some(path.as_os_str()),
        "Recursive ppagy launch. Select the application executable instead of its wrapper"
    );
    let mut command = Command::new(&path);
    command.env("PPAGY_DESKTOP_LAUNCHER", &path);
    if kind == Kind::App {
        let mut legacy = settings.app_legacy_login;
        let mut literal = false;
        args.retain(|arg| {
            literal |= arg == "--";
            if !literal && arg == "--legacy-login" {
                legacy = true;
                return false;
            }
            true
        });
        if legacy {
            command.env("AGY_UNIFIED_LOGIN", "false");
        }
    }
    if let Some(url) = relay.as_ref().map(|r| r.url.as_str()).or(proxy) {
        // The desktop bridge and language server talk over loopback.
        proxy_env(&mut command, url, "localhost,127.0.0.1,::1");
        let server = url
            .trim_end_matches('/')
            .replacen("socks5h://", "socks5://", 1);
        command.arg(format!("--proxy-server={server}"));
    }
    command.args(args);
    if let Some(relay) = relay {
        let status = command.status();
        relay.stop();
        std::process::exit(status?.code().unwrap_or(1));
    }
    run(command)
}

fn run(mut command: Command) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec().into())
    }
    #[cfg(windows)]
    {
        let code = command.status()?.code().unwrap_or(1);
        std::process::exit(code);
    }
}

pub fn manage(args: Vec<OsString>) -> Result<()> {
    if args
        .first()
        .is_some_and(|a| a == "install" || a == "uninstall")
    {
        let uninstall = args[0] == "uninstall";
        return crate::install::run(args.into_iter().skip(1).collect(), uninstall);
    }
    let mut explicit = std::collections::HashMap::new();
    let mut words = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--help" || arg == "-h" {
            println!("antigravity-region-fix [--path-cli FILE] [--path-app FILE] [--path-ide FILE] <status|patch|restore> [all|cli|app|ide]\nUse pagy [--legacy-login] [--proxy URL] [agy arguments] to patch and launch agy.\nExperimental software; MIT; no warranty.");
            return Ok(());
        }
        if arg == "--version" {
            println!("{}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        if let Some(kind) = [
            ("--path-cli", Kind::Cli),
            ("--path-app", Kind::App),
            ("--path-ide", Kind::Ide),
        ]
        .iter()
        .find(|(name, _)| arg == *name)
        .map(|x| x.1)
        {
            explicit.insert(
                kind.name(),
                PathBuf::from(args.next().context("Missing path value")?),
            );
        } else {
            words.push(arg);
        }
    }
    ensure!(
        !words.is_empty() && words.len() <= 2,
        "Expected <status|patch|restore> [all|cli|app|ide]; use --help"
    );
    let action = words[0].to_str().context("Invalid action")?;
    ensure!(
        ["status", "patch", "restore"].contains(&action),
        "Unknown action: {action}"
    );
    let target = words
        .get(1)
        .map(|v| v.to_str().context("Invalid target"))
        .transpose()?
        .unwrap_or("all");
    let kinds = if target == "all" {
        vec![Kind::Cli, Kind::App, Kind::Ide]
    } else {
        vec![Kind::parse(target)?]
    };
    let _guard = lock()?;
    let mut errors = Vec::new();
    for kind in kinds {
        let result = (|| -> Result<()> {
            let path = resolve(kind, explicit.remove(kind.name()))?;
            if action != "status" {
                engine::change(&path, kind, action == "restore")?;
                if kind == Kind::Cli {
                    let _ = fs::remove_file(cache_path(&path)?);
                }
            }
            let state = engine::inspect(&fs::read(&path)?, kind)?.state;
            println!(
                "{}: {} — {}",
                kind.name(),
                if state == State::Patched {
                    "patched"
                } else {
                    "unpatched"
                },
                path.display()
            );
            Ok(())
        })();
        if let Err(error) = result {
            errors.push(format!("{}: {error:#}", kind.name()));
        }
    }
    ensure!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

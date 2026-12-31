//! Named references to accounts verified by the official CLI. The keyring
//! remains under agy's control; we never import or export a login session.
use crate::{engine, runtime};
use anyhow::{bail, ensure, Context, Result};
use fs2::FileExt;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, IsTerminal, Write},
    process::{Output, Stdio},
    time::Duration,
};
use tokio::{process::Command, time::timeout};

const HELP: &str = "pagy session list                Список профилей (● активный)
pagy session status              Текущий вход
pagy session add ИМЯ             Запомнить текущий аккаунт или войти
pagy session use ИМЯ             Выбрать аккаунт и проверить вход
pagy session remove ИМЯ          Удалить имя, сохранив вход
pagy session logout              Выйти из общего аккаунта agy
Для add/use доступен --no-browser. Перед выходом нужно подтверждение или --yes.
Имена локальные. Активен один аккаунт. При смене потребуется вход через agy.";

type Profiles = BTreeMap<String, String>;

// Changing agy's active login invalidates a long-running widget's cache.
const SESSION_LOCK: &str = "sessions.lock";

pub(crate) fn revision() -> Option<std::time::SystemTime> {
    fs::metadata(runtime::state_dir().ok()?.join(SESSION_LOCK))
        .ok()?
        .modified()
        .ok()
}

// Only non-interactive commands use pipes. Never include a raw response or
// stderr in errors returned to the TUI or HTTP client.
pub(crate) async fn query(args: &[&str]) -> Result<Output> {
    let mut cmd = Command::from(runtime::account_cli()?);
    cmd.args(args).stdin(Stdio::null()).kill_on_drop(true);
    timeout(Duration::from_secs(20), cmd.output())
        .await
        .context("agy не ответил за 20 секунд")?
        .context("Не удалось запустить agy")
}

fn identity(out: &Output) -> Result<Option<String>> {
    let text = String::from_utf8_lossy(&out.stdout);
    let error = String::from_utf8_lossy(&out.stderr);
    if out.status.code() == Some(1)
        && [text.as_ref(), error.as_ref()]
            .iter()
            .any(|s| s.to_ascii_lowercase().contains("not signed in"))
    {
        return Ok(None);
    }
    ensure!(
        out.status.success(),
        "Не удалось проверить вход. Выполните agy login --status"
    );
    let id = text
        .lines()
        .chain(error.lines())
        .find_map(|line| line.trim().strip_prefix("Signed in as "))
        .and_then(|line| line.split_whitespace().next())
        .filter(|value| value.contains('@') && !value.contains('*'))
        .context("agy не вернул распознаваемый адрес аккаунта")?;
    Ok(Some(engine::hash(
        id.trim_end_matches('.').to_ascii_lowercase().as_bytes(),
    )))
}

fn current() -> Result<Option<String>> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    identity(&rt.block_on(query(&["login", "--status"]))?)
}

fn name_for<'a>(profiles: &'a Profiles, id: &str) -> Option<&'a str> {
    profiles
        .iter()
        .find(|(_, value)| *value == id)
        .map(|(key, _)| key.as_str())
}

fn sign_out(yes: bool, guard: &fs::File) -> Result<()> {
    if !yes {
        ensure!(
            io::stdin().is_terminal(),
            "Для выхода из общего аккаунта agy требуется подтверждение (--yes)"
        );
        eprint!("Выйти из общего аккаунта agy? Потребуется повторный вход, в том числе в других клиентах. [y/N] ");
        io::stderr().flush()?;
        let mut reply = String::new();
        io::stdin().read_line(&mut reply)?;
        ensure!(
            matches!(
                reply.trim().to_lowercase().as_str(),
                "y" | "yes" | "д" | "да"
            ),
            "Отменено"
        );
    }
    ensure!(
        runtime::account_cli()?.arg("logout").status()?.success(),
        "Не удалось выйти из agy"
    );
    guard.set_modified(std::time::SystemTime::now())?;
    Ok(())
}

pub(crate) fn manage(args: &[OsString]) -> Result<()> {
    let mut words = Vec::new();
    let (mut yes, mut browserless) = (false, false);
    for arg in args {
        match arg.to_str().context(HELP)? {
            "--yes" => yes = true,
            "--no-browser" => browserless = true,
            value => words.push(value),
        }
    }
    let (action, name) = match words.as_slice() {
        ["--help" | "-h" | "help"] => {
            println!("{HELP}");
            return Ok(());
        }
        [] => ("list", ""),
        [verb @ ("list" | "status" | "logout")] => (*verb, ""),
        [verb @ ("add" | "use" | "remove"), name] => {
            ensure!(
                (1..=48).contains(&name.len())
                    && name.starts_with(char::is_alphanumeric)
                    && name
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-')),
                "Имя профиля: буквы, цифры, дефис или подчёркивание"
            );
            (*verb, *name)
        }
        _ => bail!(HELP),
    };
    ensure!(!browserless || matches!(action, "add" | "use"), HELP);
    ensure!(!yes || matches!(action, "add" | "use" | "logout"), HELP);
    let dir = runtime::state_dir()?;
    fs::create_dir_all(&dir)?;
    let guard = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(SESSION_LOCK))?;
    guard
        .try_lock_exclusive()
        .context("Уже выполняется операция с профилями")?;
    let path = dir.join("sessions.json");
    let mut profiles: Profiles = match fs::read(&path) {
        Ok(data) => serde_json::from_slice(&data).context("Не удалось прочитать sessions.json")?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Profiles::new(),
        Err(e) => return Err(e.into()),
    };
    match action {
        "remove" => {
            ensure!(profiles.remove(name).is_some(), "Нет профиля {name}");
            engine::atomic_write(&path, &serde_json::to_vec(&profiles)?, None)?;
            println!("Удалено имя {name}. Вход сохранён.");
            return Ok(());
        }
        "add" => ensure!(
            !profiles.contains_key(name),
            "Имя уже занято. Используйте pagy session use {name}"
        ),
        "use" => ensure!(profiles.contains_key(name), "Нет профиля {name}"),
        _ => {}
    }
    let active = current()?;
    let known = active.as_deref().and_then(|id| name_for(&profiles, id));
    match action {
        "list" | "status" => {
            if action == "list" {
                for key in profiles.keys() {
                    let mark = if known == Some(key) { "●" } else { "○" };
                    println!("{mark} {key}");
                }
            }
            match (known, active) {
                (Some(key), _) if action == "status" => println!("● {key}"),
                (None, Some(_)) => println!("● Вход выполнен · задать имя: pagy session add ИМЯ"),
                (_, None) => println!("Вход не выполнен · pagy session add ИМЯ"),
                _ => {}
            }
            return Ok(());
        }
        "logout" => {
            if active.is_some() {
                sign_out(yes, &guard)?;
            } else {
                println!("Вход не выполнен");
            }
            return Ok(());
        }
        "use" if known == Some(name) => {
            println!("● {name}");
            return Ok(());
        }
        _ => {}
    }
    let id = match active {
        Some(id) if action == "add" && known.is_none() => id,
        previous => {
            if previous.is_some() {
                sign_out(yes, &guard)?;
            }
            if action == "use" {
                eprintln!("Войдите через agy в аккаунт профиля {name}");
            }
            let mut login = runtime::account_cli()?;
            login.arg("login");
            if browserless {
                login.arg("--no-browser");
            }
            let result = login.status()?;
            guard.set_modified(std::time::SystemTime::now())?;
            ensure!(result.success(), "Вход не завершён");
            current()?.context("agy не подтвердил вход")?
        }
    };
    if action == "use" {
        ensure!(
            profiles[name] == id,
            "В agy выполнен вход в другой аккаунт. Профиль {name} не изменён."
        );
    } else {
        if let Some(other) = name_for(&profiles, &id) {
            bail!("Этот аккаунт уже сохранён как {other}");
        }
        profiles.insert(name.into(), id);
        engine::atomic_write(&path, &serde_json::to_vec(&profiles)?, None)?;
    }
    println!("● {name}");
    Ok(())
}

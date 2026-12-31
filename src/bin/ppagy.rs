#[path = "ppagy/limits.rs"]
mod limits;
#[path = "ppagy/version.rs"]
mod version;

use antigravity_region_fix::{
    engine::{self, Kind, State},
    runtime,
    settings::{expand_home, masked, Settings},
};
use anyhow::{bail, ensure, Context, Result};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode as Key, KeyEventKind,
        KeyModifiers,
    },
    execute, queue,
    style::{Color, Print, ResetColor, SetBackgroundColor as Bg, SetForegroundColor as Fg},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    path::Path,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

fn main() {
    if let Err(e) = run() {
        eprintln!("ppagy: {e:#}");
        std::process::exit(1);
    }
}

// A read-only check of automatic paths. Do not print proxy settings or run
// executables while discovering the version of an unfamiliar installation.
fn scan(kind: Kind) -> Result<()> {
    let auto = Settings::default();
    println!("[{}]", kind.name());
    let launcher = auto.launcher(kind);
    if let Ok(path) = &launcher {
        println!("Приложение  {}", clean(&path.to_string_lossy()));
    } else {
        println!("Приложение  не найдено");
    }
    let path = auto.target(kind, None)?;
    if kind != Kind::Cli {
        println!("Файл патча  {}", clean(&path.to_string_lossy()));
        let root = runtime::process_root(&path, kind);
        if let Some(version) = version::read(&root) {
            println!("Версия      {}", clean(&version));
        }
    }
    let bytes = fs::read(&path)?;
    match engine::inspect(&bytes, kind) {
        Ok(info) => println!(
            "Патч        {}",
            if info.state == State::Patched {
                "установлен"
            } else {
                "доступен"
            }
        ),
        Err(err) => {
            println!("SHA-256     {}", engine::hash(&bytes));
            return Err(err);
        }
    }
    launcher.map(|_| ())
}

fn run() -> Result<()> {
    let mut args = env::args_os().skip(1);
    match args
        .next()
        .as_deref()
        .map(|arg| arg.to_string_lossy())
        .as_deref()
    {
        Some("cli") => runtime::launch(args.collect()),
        Some("app" | "desktop") => runtime::launch_desktop(Kind::App, args.collect()),
        Some("ide") => runtime::launch_desktop(Kind::Ide, args.collect()),
        Some("usage" | "limits") => {
            let flag = args.next();
            ensure!(
                args.next().is_none() && flag.as_ref().is_none_or(|v| v == "--json"),
                "ppagy usage [--json]"
            );
            limits::print_usage(flag.is_some())
        }
        Some("serve") => {
            let port = match args.next() {
                None => 17873,
                Some(flag) if flag == "--port" => args
                    .next()
                    .and_then(|v| v.to_str()?.parse::<u16>().ok())
                    .context("ppagy serve --port PORT")?,
                _ => bail!("ppagy serve [--port PORT]"),
            };
            ensure!(args.next().is_none(), "ppagy serve [--port PORT]");
            antigravity_region_fix::usage::serve(port)
        }
        Some("scan") => {
            let arg = args.next().unwrap_or_else(|| "all".into());
            ensure!(args.next().is_none(), "ppagy scan [cli|app|ide|all]");
            if arg == "all" {
                for kind in KINDS {
                    if let Err(e) = scan(kind) {
                        println!("  {e}");
                    }
                }
                Ok(())
            } else {
                scan(Kind::parse(&arg.to_string_lossy())?)
            }
        }
        Some("show") => {
            let config = Settings::load()?;
            println!("{}", Settings::path()?.display());
            for kind in KINDS {
                let profile = config.profile(kind);
                let path = config
                    .launcher(kind)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| "—".into());
                println!(
                    "{:<5} {}  {}  {}",
                    kind.name(),
                    dot(profile.enabled),
                    profile.proxy.as_deref().map(masked).unwrap_or_default(),
                    clean(&path)
                );
                if kind != Kind::Cli {
                    if let Ok(target) = config.target(kind, None) {
                        println!("      ↳ {}", clean(&target.to_string_lossy()));
                    }
                }
            }
            println!("{} Legacy login · CLI", dot(config.legacy_login));
            println!("{} Legacy login · Desktop", dot(config.app_legacy_login));
            Ok(())
        }
        Some("--help" | "-h") => {
            println!("ppagy usage [--json]  Остаток лимитов (U в панели)\nppagy serve [--port PORT]  Виджет · 127.0.0.1:17873/v1/usage\npagy session --help   Управление входом");
            println!("ppagy                 Patch Panel\nppagy show            Профили без паролей\nppagy scan [cli|app|ide|all]   Автопоиск и проверка файлов\nppagy cli|app|ide …   Запустить с сохранённым профилем\nppagy app --legacy-login       Старый экран входа Desktop на один запуск");
            Ok(())
        }
        Some(_) => bail!("ppagy [show|scan|usage|serve|cli|app|ide]"),
        None => {
            ensure!(
                io::stdin().is_terminal() && io::stdout().is_terminal(),
                "Откройте ppagy в терминале или используйте ppagy show"
            );
            let mut panel = Panel::new(Settings::load()?);
            let launch = {
                let _screen = Screen::open()?;
                panel.interact()?
            };
            match launch {
                None => Ok(()),
                Some(Kind::Cli) => runtime::launch(vec![]),
                Some(kind) => runtime::launch_desktop(kind, vec![]),
            }
        }
    }
}

const KINDS: [Kind; 3] = [Kind::Cli, Kind::App, Kind::Ide];
const LABELS: [&str; 3] = ["CLI", "Desktop", "IDE"];
const MINT: Color = Color::Rgb {
    r: 93,
    g: 230,
    b: 191,
};
const INK: Color = Color::Rgb {
    r: 17,
    g: 24,
    b: 36,
};
const FAINT: Color = Color::Rgb {
    r: 147,
    g: 164,
    b: 186,
};
const WHITE: Color = Color::Rgb {
    r: 226,
    g: 234,
    b: 245,
};
const FOCUS: Color = Color::Rgb {
    r: 37,
    g: 60,
    b: 78,
};
fn dot(on: bool) -> &'static str {
    if on {
        "●"
    } else {
        "○"
    }
}
fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}
fn fit(text: &str, width: usize) -> String {
    let mut text = clean(text);
    if text.width() > width {
        let mut skip = text.width() + 1 - width;
        let mut start = 0;
        for c in text.chars() {
            if skip == 0 {
                break;
            }
            skip = skip.saturating_sub(c.width().unwrap_or(0));
            start += c.len_utf8();
        }
        text = format!("…{}", &text[start..]);
    }
    text
}

struct Screen;
impl Screen {
    fn open() -> Result<Self> {
        terminal::enable_raw_mode()?;
        let guard = Self;
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            Hide,
            EnableBracketedPaste
        )?;
        Ok(guard)
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            ResetColor,
            DisableBracketedPaste,
            Show,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Row {
    Proxy,
    Url,
    Exe,
    File,
    Legacy,
    Inspect,
    Launch,
}
struct Editor {
    text: Vec<char>,
    cursor: usize,
    choices: Vec<String>,
    index: usize,
    private: bool,
}
impl Editor {
    fn new(value: &str) -> Self {
        Self {
            text: value.chars().collect(),
            cursor: value.chars().count(),
            choices: vec![],
            index: 0,
            private: value.contains('@'),
        }
    }
    fn value(&self) -> String {
        self.text.iter().collect()
    }
    fn insert(&mut self, text: &str) {
        self.choices.clear();
        let s = clean(text);
        self.private |= s.contains('@');
        self.text.splice(self.cursor..self.cursor, s.chars());
        self.cursor += s.chars().count();
    }
    fn complete(&mut self, back: bool) -> Result<()> {
        if self.choices.is_empty() {
            let input = self.value();
            let expanded = expand_home(if input.is_empty() { "~/" } else { &input });
            let (dir, prefix) =
                if input.is_empty() || input == "~" || input.ends_with(std::path::is_separator) {
                    (expanded.as_path(), "")
                } else {
                    (
                        expanded
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty())
                            .unwrap_or(Path::new(".")),
                        expanded
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or_default(),
                    )
                };
            for entry in fs::read_dir(dir)?.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                if !name.starts_with(prefix)
                    || (prefix.is_empty() && name.starts_with('.'))
                    || name.chars().any(char::is_control)
                {
                    continue;
                }
                let mut next = entry.path().display().to_string();
                if entry.path().is_dir() {
                    next.push(std::path::MAIN_SEPARATOR)
                }
                self.choices.push(next);
            }
            self.choices.sort();
            ensure!(!self.choices.is_empty(), "Совпадений нет");
            self.index = if back { self.choices.len() - 1 } else { 0 };
        } else {
            let n = self.choices.len();
            self.index = (self.index + if back { n - 1 } else { 1 }) % n;
        }
        self.text = self.choices[self.index].chars().collect();
        self.cursor = self.text.len();
        if self.choices.len() == 1 {
            self.choices.clear();
        }
        Ok(())
    }
    fn handle(&mut self, key: Key, ctrl: bool, path: bool) -> Result<()> {
        if path && matches!(key, Key::Tab | Key::BackTab) {
            return self.complete(key == Key::BackTab);
        }
        self.choices.clear();
        match key {
            Key::Char('u') if ctrl => *self = Self::new(""),
            Key::Char(c) if !ctrl => self.insert(&c.to_string()),
            Key::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.text.remove(self.cursor);
            }
            Key::Delete if self.cursor < self.text.len() => {
                self.text.remove(self.cursor);
            }
            Key::Left => self.cursor = self.cursor.saturating_sub(1),
            Key::Right => self.cursor = (self.cursor + 1).min(self.text.len()),
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = self.text.len(),
            _ => {}
        }
        Ok(())
    }
}

enum Action {
    Continue,
    Quit,
    Launch,
}

struct Panel {
    config: Settings,
    tab: usize,
    selected: usize,
    editor: Option<Editor>,
    message: String,
    error: bool,
    confirm: Option<(State, std::path::PathBuf)>,
}
impl Panel {
    fn new(config: Settings) -> Self {
        Self {
            config,
            tab: 0,
            selected: 0,
            editor: None,
            message: String::new(),
            error: false,
            confirm: None,
        }
    }
    fn kind(&self) -> Kind {
        KINDS[self.tab]
    }
    fn rows(&self) -> &'static [Row] {
        use Row::*;
        match self.kind() {
            Kind::Cli => &[Proxy, Url, Exe, Legacy, Inspect, Launch],
            Kind::App => &[Proxy, Url, Exe, File, Legacy, Inspect, Launch],
            Kind::Ide => &[Proxy, Url, Exe, File, Inspect, Launch],
        }
    }
    fn switch_tab(&mut self, tab: usize) {
        let row = self.row();
        self.tab = tab;
        self.selected = self.rows().iter().position(|&r| r == row).unwrap_or(0);
    }
    fn row(&self) -> Row {
        self.rows()[self.selected]
    }
    fn change(&mut self, update: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut next = self.config.clone();
        update(&mut next);
        next.save(&self.config)?;
        self.config = next;
        self.message = "✓ Сохранено".into();
        Ok(())
    }
    fn detect_paths(&mut self) -> Result<()> {
        let kind = self.kind();
        // Keep both manual overrides if the automatic pair is incomplete.
        let auto = Settings::default();
        auto.target(kind, None)
            .context("Файл патча не найден. Пути сохранены")?;
        auto.launcher(kind)
            .context("Приложение не найдено. Пути сохранены")?;
        let p = self.config.profile(kind);
        if p.executable.is_some() || p.patch_file.is_some() {
            self.change(|s| {
                let p = s.profile_mut(kind);
                p.executable = None;
                p.patch_file = None;
            })?;
        }
        self.message = "✓ Автопоиск · пути найдены".into();
        Ok(())
    }
    fn apply_edit(&mut self) -> Result<()> {
        let value = self.editor.as_ref().unwrap().value();
        let kind = self.kind();
        let row = self.row();
        if row == Row::Url {
            let url = value.trim();
            self.change(|s| {
                let p = s.profile_mut(kind);
                p.proxy = (!url.is_empty()).then(|| url.to_owned());
                p.enabled = p.proxy.is_some();
            })?;
        } else {
            let path = if value.is_empty() {
                None
            } else {
                let file = expand_home(&value);
                ensure!(file.is_file(), "Файл не найден");
                let path = std::path::absolute(file)?;
                if row == Row::Exe {
                    ensure!(
                        path.canonicalize()? != env::current_exe()?.canonicalize()?,
                        "Выберите файл самого приложения"
                    );
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        ensure!(
                            fs::metadata(&path)?.permissions().mode() & 0o111 != 0,
                            "Файл не исполняемый"
                        );
                    }
                }
                Some(path)
            };
            self.change(|s| {
                let p = s.profile_mut(kind);
                if row == Row::Exe {
                    p.executable = path;
                } else {
                    p.patch_file = path;
                }
            })?;
        }
        self.editor = None;
        Ok(())
    }
    fn activate(&mut self) -> Result<()> {
        let kind = self.kind();
        let p = self.config.profile(kind);
        match self.row() {
            Row::Proxy if p.proxy.is_some() => self.change(|s| {
                let p = s.profile_mut(kind);
                p.enabled = !p.enabled;
            })?,
            Row::Proxy | Row::Url => {
                self.selected = 1;
                self.editor = Some(Editor::new(p.proxy.as_deref().unwrap_or("")));
            }
            Row::Legacy if kind == Kind::App => {
                self.change(|s| s.app_legacy_login = !s.app_legacy_login)?;
                self.message = "✓ Сохранено · полностью перезапустите Desktop".into();
            }
            Row::Legacy => self.change(|s| s.legacy_login = !s.legacy_login)?,
            Row::Exe | Row::File => {
                let path = if self.row() == Row::Exe {
                    &p.executable
                } else {
                    &p.patch_file
                };
                self.editor = Some(Editor::new(
                    path.as_deref().and_then(Path::to_str).unwrap_or(""),
                ));
            }
            Row::Inspect => {
                self.message = "Проверяю файл…".into();
                self.draw()?;
                let path = self.config.target(kind, None)?;
                let state = engine::inspect(&fs::read(&path)?, kind)?.state;
                self.confirm = Some((state, path));
                self.message = if state == State::Original {
                    "Патч не установлен. Применить?"
                } else {
                    "Патч установлен. Восстановить оригинал?"
                }
                .into();
            }
            Row::Launch => {}
        }
        Ok(())
    }
    fn event(&mut self, event: Event) -> Result<Action> {
        if let Event::Paste(text) = event {
            if let Some(editor) = &mut self.editor {
                editor.insert(&text);
            }
            return Ok(Action::Continue);
        }
        let Event::Key(key) = event else {
            return Ok(Action::Continue);
        };
        if key.kind == KeyEventKind::Release {
            return Ok(Action::Continue);
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let k = key.code;
        if ctrl && k == Key::Char('c') {
            return Ok(Action::Quit);
        }
        self.message.clear();
        self.error = false;
        if let Some((state, path)) = self.confirm.take() {
            if k == Key::Char('y') || k == Key::Char('Y') {
                let _lock = runtime::lock()?;
                let kind = self.kind();
                ensure!(
                    path == Settings::load()?.target(kind, None)?,
                    "Файл изменился. Проверьте путь заново"
                );
                engine::change(&path, kind, state == State::Patched)?;
                self.message = if state == State::Patched {
                    "✓ Оригинал восстановлен"
                } else {
                    "✓ Патч применён"
                }
                .into();
            }
        } else if self.editor.is_some() {
            let path = self.row() != Row::Url;
            match k {
                Key::Esc => self.editor = None,
                Key::Enter => self.apply_edit()?,
                _ => self.editor.as_mut().unwrap().handle(k, ctrl, path)?,
            }
        } else {
            match k {
                Key::Char('q' | 'Q' | 'й' | 'Й') | Key::Esc => return Ok(Action::Quit),
                Key::Char('a' | 'A' | 'ф' | 'Ф') => self.detect_paths()?,
                Key::Char('u' | 'U' | 'г' | 'Г') => {
                    if limits::view()? {
                        return Ok(Action::Quit);
                    }
                }
                Key::Left | Key::BackTab => self.switch_tab((self.tab + 2) % 3),
                Key::Right | Key::Tab => self.switch_tab((self.tab + 1) % 3),
                Key::Char(c @ '1'..='3') => self.switch_tab((c as u8 - b'1') as usize),
                Key::Up => {
                    self.selected = (self.selected + self.rows().len() - 1) % self.rows().len()
                }
                Key::Down => self.selected = (self.selected + 1) % self.rows().len(),
                Key::Char('c' | 'C' | 'с' | 'С')
                    if self.tab != 0 && matches!(self.row(), Row::Proxy | Row::Url) =>
                {
                    let url = self
                        .config
                        .cli
                        .proxy
                        .clone()
                        .context("Сначала укажите URL для CLI")?;
                    let kind = self.kind();
                    self.change(|s| {
                        let p = s.profile_mut(kind);
                        p.proxy = Some(url);
                        p.enabled = true;
                    })?;
                }
                Key::Enter if self.row() == Row::Launch => return Ok(Action::Launch),
                Key::Enter | Key::Char(' ') => self.activate()?,
                _ => {}
            }
        }
        Ok(Action::Continue)
    }
    fn interact(&mut self) -> Result<Option<Kind>> {
        loop {
            self.draw()?;
            let event = event::read()?;
            match self.event(event) {
                Ok(Action::Launch) => return Ok(Some(self.kind())),
                Ok(Action::Quit) => return Ok(None),
                Ok(Action::Continue) => {}
                Err(e) => {
                    self.error = true;
                    self.message = e.to_string();
                }
            }
        }
    }
    fn draw(&self) -> Result<()> {
        let (cols, lines) = terminal::size()?;
        let mut out = io::BufWriter::new(io::stdout().lock());
        queue!(out, ResetColor, MoveTo(0, 0), Clear(ClearType::All))?;
        if cols < 46 || lines < 17 {
            execute!(out, Print("ppagy · Увеличьте окно до 46 × 17"))?;
            return Ok(());
        }
        let width = (cols - 2).min(86);
        let x = (cols - width) / 2;
        let y = (lines - 17) / 3;
        let w = width as usize;
        let kind = self.kind();
        let p = self.config.profile(kind);
        let size = width / 3;
        for (i, label) in LABELS.iter().enumerate() {
            let (fg, bg) = if self.tab == i {
                (INK, MINT)
            } else {
                (WHITE, FOCUS)
            };
            let text = format!("{} {label}", dot(self.config.profile(KINDS[i]).enabled));
            let size = if i == 2 { width - size * 2 } else { size };
            queue!(
                out,
                MoveTo(x + width / 3 * i as u16, y + 2),
                Bg(bg),
                Fg(fg),
                Print(format!("{text:^width$}", width = size as usize))
            )?;
        }
        let mut line = |i: u16, fg: Color, bg: Color, text: &str| -> io::Result<()> {
            let s = fit(text, w - 2);
            let pad = " ".repeat(w - 1 - s.width());
            queue!(
                out,
                MoveTo(x, y + i),
                Bg(bg),
                Fg(fg),
                Print(" "),
                Print(s),
                Print(pad)
            )
        };
        line(0, MINT, INK, "◈  PPAGY    /    PATCH PANEL")?;
        line(1, FAINT, INK, &"─".repeat(w - 2))?;
        line(3, FAINT, INK, "")?;
        let path_text = |saved: &Option<std::path::PathBuf>,
                         resolved: Result<std::path::PathBuf>| {
            match (saved, resolved) {
                (Some(path), Err(_)) => format!("Не найден · {}", path.display()),
                (None, Err(_)) => "Авто · не найдено".into(),
                (Some(_), Ok(path)) => path.display().to_string(),
                (None, Ok(path)) => format!("Авто · {}", path.display()),
            }
        };
        for (i, row) in self.rows().iter().enumerate() {
            let active = i == self.selected;
            let (name, value) = match row {
                Row::Proxy => (
                    "Прокси",
                    if p.enabled {
                        "●  Включён"
                    } else {
                        "○  Выключен"
                    }
                    .into(),
                ),
                Row::Url => (
                    "URL",
                    p.proxy
                        .as_deref()
                        .map(masked)
                        .unwrap_or_else(|| "Указать адрес".into()),
                ),
                Row::Legacy if kind == Kind::App => (
                    "Legacy login",
                    if self.config.app_legacy_login {
                        "●  Старый экран входа"
                    } else {
                        "○  По умолчанию"
                    }
                    .into(),
                ),
                Row::Legacy => (
                    "Legacy login",
                    if self.config.legacy_login {
                        "●  Google OAuth"
                    } else {
                        "○  По умолчанию"
                    }
                    .into(),
                ),
                Row::Exe => (
                    "Приложение",
                    path_text(&p.executable, self.config.launcher(kind)),
                ),
                Row::File => (
                    "Файл патча",
                    path_text(&p.patch_file, self.config.target(kind, None)),
                ),
                Row::Inspect => ("Патч", "Проверить состояние  →".into()),
                Row::Launch => ("Запустить", format!("▶  {}", LABELS[self.tab])),
            };
            let marker = if active { "▸" } else { " " };
            let text = format!("{marker}  {name:<13} {}", fit(&value, w - 19));
            line(
                10 - self.rows().len() as u16 + i as u16,
                if active { MINT } else { WHITE },
                if active { FOCUS } else { INK },
                &text,
            )?;
        }
        line(10, FAINT, INK, &"─".repeat(w - 2))?;
        let path = self.row() != Row::Url;
        let (hint, keys) = if let Some(ed) = &self.editor {
            let mut display = ed.text.clone();
            if !path {
                // A password can be typed before the '@' has been entered.
                let start = display
                    .windows(3)
                    .position(|s| s == [':', '/', '/'])
                    .map_or(0, |i| i + 3);
                let end = display
                    .iter()
                    .rposition(|c| *c == '@')
                    .unwrap_or(display.len());
                if start < end && (ed.private || display[start..end].contains(&':')) {
                    display[start..end].fill('•');
                }
            }
            display.insert(ed.cursor, '▏');
            let visible: String = display
                .into_iter()
                .take(ed.cursor + 1 + (w - 8) / 2)
                .collect();
            line(11, WHITE, FOCUS, &format!("› {}", fit(&visible, w - 5)))?;
            let hint = if !ed.choices.is_empty() {
                format!(
                    "{} из {}   Tab →   Shift+Tab ←",
                    ed.index + 1,
                    ed.choices.len()
                )
            } else if path {
                "Tab дополнить · пусто для авто".into()
            } else if kind == Kind::Cli {
                "URL хранится на диске · HTTP(S) / SOCKS5".into()
            } else {
                "HTTP(S) / SOCKS5 · user:pass@host:port · URL на диске".into()
            };
            (hint, "Enter сохранить · Ctrl+U очистить · Esc")
        } else {
            let hint = match self.row() {
                Row::Proxy | Row::Url if self.tab != 0 => "C · скопировать и включить URL из CLI",
                Row::Proxy | Row::Url => "Пример  socks5://127.0.0.1:1080",
                Row::Legacy if kind == Kind::App => "Enter · переключить вход только для Desktop",
                Row::Legacy => "Отдельный процесс · Google OAuth",
                Row::Exe => "Путь к исполняемому файлу",
                Row::File if kind == Kind::App => "resources/bin/language_server",
                Row::File => "resources/app/out/main.js",
                Row::Inspect => "Изменения только после подтверждения",
                Row::Launch => "Сначала закройте запущенную копию",
            };
            line(11, FAINT, INK, hint)?;
            if self.confirm.is_some() {
                ("".into(), "Y подтвердить · Esc отменить")
            } else {
                ("".into(), "← → профиль · ↑ ↓ строка · Enter · Q выход")
            }
        };
        let detail = if self.editor.is_none() && self.row() == Row::Url && p.proxy.is_some() {
            "Пустой URL удаляет адрес"
        } else if self.editor.is_none() && self.row() == Row::Proxy {
            "Пробел · переключить"
        } else {
            &hint
        };
        line(12, FAINT, INK, detail)?;
        line(
            13,
            if self.error { Color::Red } else { MINT },
            INK,
            &self.message,
        )?;
        line(
            14,
            FAINT,
            INK,
            if self.editor.is_none() && self.confirm.is_none() {
                "A · автопоиск путей   U · лимиты"
            } else {
                ""
            },
        )?;
        line(15, WHITE, FOCUS, keys)?;
        queue!(out, ResetColor)?;
        out.flush()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_login_row_and_navigation() {
        let mut panel = Panel::new(Settings::default());
        let mut press = |key: Key| {
            panel.event(Event::Key(key.into())).unwrap();
            panel.row()
        };
        assert!(press(Key::Char('2')) == Row::Proxy);
        assert!(press(Key::Up) == Row::Launch);
        assert!(press(Key::Right) == Row::Launch);
        assert!(press(Key::Down) == Row::Proxy);
        assert!(press(Key::Left) == Row::Proxy);
        assert!(press(Key::Up) == Row::Launch);
        assert!(press(Key::Up) == Row::Inspect);
        assert!(press(Key::Up) == Row::Legacy);
        assert!(press(Key::Left) == Row::Legacy);
        assert!(press(Key::Right) == Row::Legacy);
        assert!(press(Key::Right) == Row::Proxy);
    }

    #[test]
    fn completion_cycles_and_descends() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("Длинный путь");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("app1"), "").unwrap();
        fs::write(dir.join("app2"), "").unwrap();
        let mut ed = Editor::new(root.path().join("Дли").to_str().unwrap());
        ed.complete(false).unwrap();
        assert!(ed.value().ends_with(std::path::MAIN_SEPARATOR));
        ed.insert("app");
        ed.complete(false).unwrap();
        assert!(ed.value().ends_with("app1"));
        ed.complete(false).unwrap();
        assert!(ed.value().ends_with("app2"));
        ed.complete(true).unwrap();
        assert!(ed.value().ends_with("app1"));
        ed.handle(Key::Char('u'), true, true).unwrap();
        assert!(ed.value().is_empty());
    }
    #[test]
    fn rejects_escape_sequences_and_clips_unicode() {
        assert_eq!(fit("abcЖ界", 4), "…Ж界");
        let mut ed = Editor::new("abc");
        ed.insert("\n\r\x1b[2J");
        assert_eq!(ed.value(), "abc[2J");
    }
}

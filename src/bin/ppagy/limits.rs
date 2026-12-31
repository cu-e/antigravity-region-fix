use super::*;
use antigravity_region_fix::usage::{self, Usage};
use std::time::Duration;

fn rows(view: &Usage, width: usize) -> Vec<(Color, String)> {
    let mut lines = Vec::new();
    for group in &view.groups {
        lines.push((MINT, group.name.clone()));
        for b in &group.buckets {
            let period = match b.window.as_str() {
                "weekly" => "Неделя",
                "5h" => "5 часов",
                "daily" => "Сутки",
                other => other,
            };
            let percent = b
                .remaining_percent
                .map(|n| format!("{n}%"))
                .unwrap_or_else(|| "—".into());
            let color = match b.remaining_percent {
                Some(n) if n <= 10.0 => Color::Red,
                Some(n) if n <= 30.0 => Color::Yellow,
                _ => WHITE,
            };
            let reset = b
                .reset_time
                .as_deref()
                .map(|t| t.replace('T', " ").replace('Z', " UTC"))
                .unwrap_or_else(|| "—".into());
            let bar_len = width.saturating_sub(52).min(24);
            let mut line = format!("  {period:<8} {percent:>7}");
            if let Some(value) = b.remaining_percent.filter(|_| bar_len > 5) {
                let fill = (value * bar_len as f64 / 100.0).round() as usize;
                line.push_str(&format!(
                    "  {}{}",
                    "█".repeat(fill),
                    "░".repeat(bar_len - fill)
                ));
            }
            if width >= line.width() + reset.width() + 4 {
                line.push_str(&format!("   ↻ {reset}"));
                lines.push((color, line));
            } else {
                lines.push((color, line));
                lines.push((FAINT, format!("  ↻ {reset}")));
            }
        }
        lines.push((FAINT, String::new()));
    }
    lines
}

pub(super) fn print_usage(json: bool) -> Result<()> {
    let data = usage::snapshot()?;
    if json {
        println!("{}", serde_json::to_string(&data)?);
    } else {
        println!("Осталось · ↻ сброс лимита");
        for (_, line) in rows(&data, 84) {
            println!("{line}");
        }
    }
    Ok(())
}

pub(super) fn view() -> Result<bool> {
    let mut offset = 0usize;
    let mut report = None;
    // Dropping this runtime on Esc also cancels a pending CLI request.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    let mut request = rt.spawn(usage::fetch());
    let mut dirty = true;
    loop {
        if report.is_none() && request.is_finished() {
            report = Some(rt.block_on(&mut request)?);
            dirty = true;
        }
        if dirty {
            let (cols, height) = terminal::size()?;
            let width = cols.saturating_sub(2).min(86);
            let x = (cols - width) / 2;
            let w = width.saturating_sub(2) as usize;
            let mut out = io::BufWriter::new(io::stdout().lock());
            queue!(out, ResetColor, MoveTo(0, 0), Clear(ClearType::All))?;
            if w >= 32 && height >= 7 {
                let lines = match report.as_ref() {
                    None => vec![(FAINT, "Получаю лимиты из agy…".into())],
                    Some(Err(e)) => vec![(Color::Red, e.to_string())],
                    Some(Ok(view)) => rows(view, w),
                };
                let count = usize::from(height - 5);
                offset = offset.min(lines.len().saturating_sub(count));
                let mut row = |y: u16, fg: Color, bg: Color, s: &str| -> io::Result<()> {
                    let s = fit(s, w);
                    let pad = " ".repeat(w - s.width());
                    queue!(
                        out,
                        MoveTo(x, y),
                        Fg(fg),
                        Bg(bg),
                        Print(format!(" {s}{pad} "))
                    )
                };
                row(1, MINT, INK, "◈  PPAGY    /    ОСТАТОК ЛИМИТОВ")?;
                row(2, FAINT, INK, "Период · осталось · ↻ сброс")?;
                for (i, (fg, s)) in lines.iter().skip(offset).take(count).enumerate() {
                    row(i as u16 + 3, *fg, INK, s)?;
                }
                row(height - 2, WHITE, FOCUS, "↑ ↓ · R обновить · Esc назад")?;
            } else {
                queue!(out, Print("Увеличьте окно"))?;
            }
            queue!(out, ResetColor)?;
            out.flush()?;
            dirty = false;
        }
        if report.is_none() && !event::poll(Duration::from_millis(100))? {
            continue;
        }
        match event::read()? {
            Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                Key::Esc | Key::Char('u' | 'U' | 'г' | 'Г' | 'q' | 'Q' | 'й' | 'Й') => {
                    return Ok(false)
                }
                Key::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Ok(true),
                Key::Char('r' | 'R' | 'к' | 'К') if report.is_some() => {
                    request = rt.spawn(usage::fetch());
                    report = None;
                    offset = 0;
                }
                Key::Up => offset = offset.saturating_sub(1),
                Key::Down => offset += 1,
                _ => continue,
            },
            Event::Resize(..) => {}
            _ => continue,
        }
        dirty = true;
    }
}

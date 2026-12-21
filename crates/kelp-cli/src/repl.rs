use crate::commands::{
    BuildArgs, SessionContext, cmd_build, cmd_diff, cmd_habitats, cmd_init, cmd_releases,
    cmd_rollback, cmd_status, cmd_upgrade, load_config,
};
use anyhow::Result;
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent, KeyModifiers},
    execute, queue,
    style::Stylize,
    terminal::{self, ClearType},
};
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;

struct SlashCommand {
    name: &'static str,
    usage: &'static str,
    description: &'static str,
}

const SLASH_COMMANDS: &[SlashCommand] = &[
    SlashCommand {
        name: "/status",
        usage: "/status [zone]",
        description: "Habitat bölgelerindeki Helm release durumlarını tablo olarak göster",
    },
    SlashCommand {
        name: "/diff",
        usage: "/diff [zone] [--release <name>] [--context-lines <n>]",
        description: "Canlı manifestler ile yeni chart arasındaki renkli farkı göster",
    },
    SlashCommand {
        name: "/upgrade",
        usage: "/upgrade [zone]",
        description: "Hedef habitat bölgelerindeki Helm release'leri paralel güncelle",
    },
    SlashCommand {
        name: "/rollback",
        usage: "/rollback [zone] [--release <name>] [--revision <n>]",
        description: "Hedef release'leri önceki bir revizyona geri al",
    },
    SlashCommand {
        name: "/build",
        usage: "/build [--base <path>] [--patch <file>] [-t <zone>] [-o <file>]",
        description: "Overlay (deep_merge + transformers) uygulayarak YAML üret",
    },
    SlashCommand {
        name: "/init",
        usage: "/init [--include-system] [--force]",
        description: "Cluster'ı tara ve kelp.yaml oluştur",
    },
    SlashCommand {
        name: "/habitats",
        usage: "/habitats",
        description: "kelp.yaml içindeki habitat bölgelerini listele",
    },
    SlashCommand {
        name: "/releases",
        usage: "/releases",
        description: "kelp.yaml içindeki Helm release ve override'ları listele",
    },
    SlashCommand {
        name: "/context",
        usage: "/context [name|clear]",
        description: "Aktif Kubernetes context'ini göster veya değiştir",
    },
    SlashCommand {
        name: "/dry-run",
        usage: "/dry-run [on|off]",
        description: "Oturum için dry-run modunu aç veya kapat",
    },
    SlashCommand {
        name: "/config",
        usage: "/config [path|reload]",
        description: "Aktif kelp.yaml yolunu göster, yenile veya değiştir",
    },
    SlashCommand {
        name: "/clear",
        usage: "/clear",
        description: "Ekranı temizle ve başlığı yeniden göster",
    },
    SlashCommand {
        name: "/help",
        usage: "/help",
        description: "Tüm slash komutlarını ve kısayolları listele",
    },
    SlashCommand {
        name: "/exit",
        usage: "/exit",
        description: "İnteraktif kelp oturumundan çık",
    },
];

struct RawModeGuard;

impl RawModeGuard {
    fn enter() -> Result<Self> {
        terminal::enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

enum PromptOutcome {
    Line(String),
    Exit,
}

fn filter_commands(prefix: &str) -> Vec<&'static SlashCommand> {
    let query = prefix.to_lowercase();
    SLASH_COMMANDS
        .iter()
        .filter(|cmd| cmd.name.starts_with(&query))
        .collect()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars > 1 {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    } else {
        s.chars().take(max_chars).collect()
    }
}

fn split_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escape = false;

    for ch in input.chars() {
        if escape {
            current.push(ch);
            escape = false;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escape = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            c if c.is_whitespace() => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }

    if !current.is_empty() {
        args.push(current);
    }
    args
}

fn known_zones_and_releases(session: &SessionContext) -> (Vec<String>, Vec<String>) {
    match load_config(&session.config) {
        Ok(cfg) => (
            cfg.habitat.keys().cloned().collect(),
            cfg.releases.into_iter().map(|r| r.name).collect(),
        ),
        Err(_) => (Vec::new(), Vec::new()),
    }
}

fn print_banner(session: &SessionContext) {
    let version = env!("CARGO_PKG_VERSION");
    let color = io::stdout().is_terminal();

    let cfg_summary = match load_config(&session.config) {
        Ok(cfg) => format!(
            "{}  ({} habitat · {} release · {} patch)",
            session.config.display(),
            cfg.habitat.len(),
            cfg.releases.len(),
            cfg.patches.len()
        ),
        Err(_) => format!(
            "{}  (bulunamadı — /init ile oluşturabilirsin)",
            session.config.display()
        ),
    };

    let ctx_label = session.context.as_deref().unwrap_or("default (kubeconfig)");
    let dry_label = if session.dry_run { "on" } else { "off" };

    let inner_width = 64usize;
    let top = format!("╭{}╮", "─".repeat(inner_width));
    let bottom = format!("╰{}╯", "─".repeat(inner_width));
    let pad = |text: &str| {
        let trunc = truncate_chars(text, inner_width - 2);
        let len = trunc.chars().count();
        let spaces = " ".repeat((inner_width - 2).saturating_sub(len));
        format!(" {trunc}{spaces} ")
    };

    let title_plain = format!("kelp  v{version}  —  Many namespaces. One command.");
    let cfg_plain = format!("Config   {cfg_summary}");
    let ctx_plain = format!("Context  {ctx_label}  ·  Dry-run: {dry_label}");

    println!();
    if color {
        println!("{}", top.cyan());
        println!(
            "{}{}{}",
            "│".cyan(),
            pad(&title_plain).bold().green(),
            "│".cyan()
        );
        println!("{}{}{}", "│".cyan(), " ".repeat(inner_width), "│".cyan());
        println!("{}{}{}", "│".cyan(), pad(&cfg_plain), "│".cyan());
        println!("{}{}{}", "│".cyan(), pad(&ctx_plain), "│".cyan());
        println!("{}", bottom.cyan());
        println!(
            "{}",
            "  / komut menüsü · ↑/↓ seç · Tab tamamla · Ctrl+C çıkış".dark_grey()
        );
    } else {
        println!("{top}");
        println!("│{}│", pad(&title_plain));
        println!("│{}│", " ".repeat(inner_width));
        println!("│{}│", pad(&cfg_plain));
        println!("│{}│", pad(&ctx_plain));
        println!("{bottom}");
        println!("  / komut menüsü · ↑/↓ seç · Tab tamamla · Ctrl+C çıkış");
    }
    println!();
}

fn print_help() {
    let color = io::stdout().is_terminal();
    if color {
        println!("{}", "Slash Komutları".bold().cyan());
        println!("{}", "─".repeat(76).dark_grey());
    } else {
        println!("Slash Komutları");
        println!("{}", "─".repeat(76));
    }

    for cmd in SLASH_COMMANDS {
        let padded_name = format!("{:<12}", cmd.name);
        if color {
            println!("  {}  {}", padded_name.bold().green(), cmd.description);
            println!("  {:<12}  {}", "", cmd.usage.dark_grey());
        } else {
            println!("  {}  {}", padded_name, cmd.description);
            println!("  {:<12}  {}", "", cmd.usage);
        }
    }
    println!();
}

fn prompt_prefix_plain(session: &SessionContext) -> String {
    let mut parts = String::from("kelp");
    if let Some(ref ctx) = session.context {
        parts.push_str(&format!(" ({ctx})"));
    }
    if session.dry_run {
        parts.push_str(" [dry-run]");
    }
    parts.push_str(" ❯ ");
    parts
}

fn write_prompt_prefix(out: &mut io::Stdout, session: &SessionContext) -> Result<()> {
    queue!(out, crossterm::style::Print("kelp".bold().green()))?;
    if let Some(ref ctx) = session.context {
        queue!(out, crossterm::style::Print(format!(" ({ctx})").cyan()))?;
    }
    if session.dry_run {
        queue!(out, crossterm::style::Print(" [dry-run]".yellow().bold()))?;
    }
    queue!(out, crossterm::style::Print(" ❯ ".bold().cyan()))?;
    Ok(())
}

fn arg_completions(input: &str, zones: &[String], releases: &[String]) -> Vec<String> {
    let trailing_space = input.ends_with(' ');
    let tokens = split_args(input);
    if tokens.is_empty() {
        return Vec::new();
    }

    let cmd = tokens[0].to_lowercase();
    let current = if trailing_space {
        ""
    } else {
        tokens.last().map(String::as_str).unwrap_or("")
    };
    let prev = if trailing_space {
        tokens.last().map(String::as_str)
    } else if tokens.len() >= 2 {
        Some(tokens[tokens.len() - 2].as_str())
    } else {
        None
    };

    let candidates: Vec<String> = match (cmd.as_str(), prev) {
        ("/dry-run", _) => vec!["on".to_string(), "off".to_string()],
        ("/context", _) => vec!["clear".to_string()],
        ("/config", _) => vec!["reload".to_string()],
        (_, Some("--release" | "-r")) => releases.to_vec(),
        ("/status" | "/diff" | "/upgrade" | "/rollback", _) => zones.to_vec(),
        ("/build", Some("--target" | "-t")) => zones.to_vec(),
        ("/build", _) => vec![
            "--base".to_string(),
            "--patch".to_string(),
            "--target".to_string(),
            "--name-prefix".to_string(),
            "--name-suffix".to_string(),
            "--output".to_string(),
        ],
        ("/init", _) => vec!["--include-system".to_string(), "--force".to_string()],
        _ => Vec::new(),
    };

    candidates
        .into_iter()
        .filter(|c| c.starts_with(current))
        .collect()
}

fn apply_tab_completion(
    buf: &mut String,
    cursor_idx: &mut usize,
    selected: usize,
    zones: &[String],
    releases: &[String],
) {
    if buf.starts_with('/') && !buf.contains(' ') {
        let matches = filter_commands(buf);
        if let Some(cmd) = matches.get(selected).or_else(|| matches.first()) {
            *buf = format!("{} ", cmd.name);
            *cursor_idx = buf.chars().count();
        }
        return;
    }

    let comps = arg_completions(buf, zones, releases);
    if let Some(choice) = comps.first() {
        if buf.ends_with(' ') {
            buf.push_str(choice);
        } else if let Some(pos) = buf.rfind(' ') {
            buf.truncate(pos + 1);
            buf.push_str(choice);
        }
        *cursor_idx = buf.chars().count();
    }
}

fn render_interactive_prompt(
    out: &mut io::Stdout,
    session: &SessionContext,
    buf: &str,
    cursor_idx: usize,
    selected: usize,
    zones: &[String],
    releases: &[String],
) -> Result<()> {
    let (cols, _) = terminal::size().unwrap_or((80, 24));
    let max_cols = usize::from(cols).saturating_sub(1).max(20);

    let prefix_plain = prompt_prefix_plain(session);
    let prefix_len = prefix_plain.chars().count();

    let slash_menu_active = buf.starts_with('/') && !buf.contains(' ');
    let matches = if slash_menu_active {
        filter_commands(buf)
    } else {
        Vec::new()
    };

    // Build inline ghost text when cursor is at the end of the buffer.
    let buf_chars = buf.chars().count();
    let ghost = if cursor_idx == buf_chars && slash_menu_active {
        matches
            .get(selected)
            .or_else(|| matches.first())
            .and_then(|cmd| cmd.name.strip_prefix(buf))
            .map(str::to_string)
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Render prompt row
    queue!(
        out,
        cursor::MoveToColumn(0),
        terminal::Clear(ClearType::CurrentLine)
    )?;
    write_prompt_prefix(out, session)?;
    let avail_for_input = max_cols.saturating_sub(prefix_len);
    let shown_buf = truncate_chars(buf, avail_for_input);
    queue!(out, crossterm::style::Print(&shown_buf))?;

    let remaining_for_ghost = avail_for_input.saturating_sub(shown_buf.chars().count());
    if !ghost.is_empty() && remaining_for_ghost > 0 {
        let shown_ghost = truncate_chars(&ghost, remaining_for_ghost);
        queue!(out, crossterm::style::Print(shown_ghost.dark_grey()))?;
    }

    // Build rows below prompt
    let mut below_rows: Vec<(bool, String)> = Vec::new();
    if slash_menu_active {
        const MAX_VISIBLE: usize = 8;
        if matches.is_empty() {
            below_rows.push((
                false,
                "  Eşleşen slash komutu yok (/help yazın)".to_string(),
            ));
        } else {
            let start = if selected >= MAX_VISIBLE {
                selected - MAX_VISIBLE + 1
            } else {
                0
            };
            let end = (start + MAX_VISIBLE).min(matches.len());
            for (idx, cmd) in matches[start..end].iter().enumerate() {
                let abs_idx = start + idx;
                let is_sel = abs_idx == selected;
                let marker = if is_sel { "❯" } else { " " };
                let line = format!("  {marker} {:<12}  {}", cmd.name, cmd.description);
                below_rows.push((is_sel, truncate_chars(&line, max_cols)));
            }
            if matches.len() > MAX_VISIBLE {
                let footer = format!(
                    "    … toplam {} komut (↑/↓ ile kaydır, Tab ile tamamla)",
                    matches.len()
                );
                below_rows.push((false, truncate_chars(&footer, max_cols)));
            }
        }
    } else if buf.is_empty() {
        below_rows.push((
            false,
            truncate_chars(
                "  / yazarak komut menüsünü aç · ↑/↓ geçmiş · Tab tamamla · /exit çıkış",
                max_cols,
            ),
        ));
    } else {
        let first = buf.split_whitespace().next().unwrap_or("");
        let arg_hints = arg_completions(buf, zones, releases);
        let hint_line = if !arg_hints.is_empty() {
            format!("  Tab önerileri: {}", arg_hints.join(", "))
        } else if let Some(cmd) = SLASH_COMMANDS.iter().find(|c| c.name == first) {
            format!("  Kullanım: {}", cmd.usage)
        } else {
            "  Enter ile çalıştır · Esc ile temizle".to_string()
        };
        below_rows.push((false, truncate_chars(&hint_line, max_cols)));
    }

    queue!(out, terminal::Clear(ClearType::FromCursorDown))?;
    for (is_sel, line) in &below_rows {
        queue!(out, crossterm::style::Print("\r\n"))?;
        if *is_sel {
            queue!(out, crossterm::style::Print(line.as_str().bold().cyan()))?;
        } else {
            queue!(out, crossterm::style::Print(line.as_str().dark_grey()))?;
        }
    }

    if !below_rows.is_empty() {
        queue!(out, cursor::MoveUp(below_rows.len() as u16))?;
    }
    let target_col = (prefix_len + cursor_idx).min(max_cols) as u16;
    queue!(out, cursor::MoveToColumn(target_col))?;
    out.flush()?;
    Ok(())
}

fn byte_index_for_char(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(s.len())
}

fn read_prompt_tty(session: &SessionContext, history: &[String]) -> Result<PromptOutcome> {
    let mut out = io::stdout();
    let (cols, _) = terminal::size().unwrap_or((80, 24));
    let divider = "─".repeat(usize::from(cols).min(88));
    println!("{}", divider.dark_grey());

    let _raw = RawModeGuard::enter()?;
    let (zones, releases) = known_zones_and_releases(session);

    let mut buf = String::new();
    let mut cursor_idx: usize = 0;
    let mut selected: usize = 0;
    let mut hist_pos: Option<usize> = None;
    let mut saved_draft = String::new();

    render_interactive_prompt(
        &mut out, session, &buf, cursor_idx, selected, &zones, &releases,
    )?;

    loop {
        if let Event::Key(KeyEvent {
            code, modifiers, ..
        }) = event::read()?
        {
            let slash_menu_active = buf.starts_with('/') && !buf.contains(' ');
            match (code, modifiers) {
                (KeyCode::Char('c'), m) if m.contains(KeyModifiers::CONTROL) => {
                    if buf.is_empty() {
                        queue!(
                            out,
                            cursor::MoveToColumn(0),
                            terminal::Clear(ClearType::FromCursorDown),
                            crossterm::style::Print("\r\n")
                        )?;
                        out.flush()?;
                        return Ok(PromptOutcome::Exit);
                    } else {
                        buf.clear();
                        cursor_idx = 0;
                        selected = 0;
                        hist_pos = None;
                    }
                }
                (KeyCode::Char('d'), m) if m.contains(KeyModifiers::CONTROL) => {
                    if buf.is_empty() {
                        queue!(
                            out,
                            cursor::MoveToColumn(0),
                            terminal::Clear(ClearType::FromCursorDown),
                            crossterm::style::Print("\r\n")
                        )?;
                        out.flush()?;
                        return Ok(PromptOutcome::Exit);
                    }
                }
                (KeyCode::Char('a'), m) if m.contains(KeyModifiers::CONTROL) => {
                    cursor_idx = 0;
                }
                (KeyCode::Char('e'), m) if m.contains(KeyModifiers::CONTROL) => {
                    cursor_idx = buf.chars().count();
                }
                (KeyCode::Char('u'), m) if m.contains(KeyModifiers::CONTROL) => {
                    let byte_idx = byte_index_for_char(&buf, cursor_idx);
                    buf.drain(..byte_idx);
                    cursor_idx = 0;
                    selected = 0;
                }
                (KeyCode::Char('w'), m) if m.contains(KeyModifiers::CONTROL) => {
                    if cursor_idx > 0 {
                        let byte_end = byte_index_for_char(&buf, cursor_idx);
                        let trimmed = buf[..byte_end].trim_end();
                        let new_byte_start = trimmed
                            .rfind(char::is_whitespace)
                            .map(|p| p + 1)
                            .unwrap_or(0);
                        buf.drain(new_byte_start..byte_end);
                        cursor_idx = buf[..new_byte_start].chars().count();
                        selected = 0;
                    }
                }
                (KeyCode::Enter, _) => {
                    let final_line = if slash_menu_active {
                        let matches = filter_commands(&buf);
                        if let Some(cmd) = matches.get(selected) {
                            cmd.name.to_string()
                        } else {
                            buf.clone()
                        }
                    } else {
                        buf.clone()
                    };

                    queue!(
                        out,
                        cursor::MoveToColumn(0),
                        terminal::Clear(ClearType::FromCursorDown)
                    )?;
                    write_prompt_prefix(&mut out, session)?;
                    queue!(
                        out,
                        crossterm::style::Print(&final_line),
                        crossterm::style::Print("\r\n")
                    )?;
                    out.flush()?;
                    return Ok(PromptOutcome::Line(final_line));
                }
                (KeyCode::Tab, _) => {
                    apply_tab_completion(&mut buf, &mut cursor_idx, selected, &zones, &releases);
                    selected = 0;
                }
                (KeyCode::Esc, _) => {
                    buf.clear();
                    cursor_idx = 0;
                    selected = 0;
                    hist_pos = None;
                }
                (KeyCode::Up, _) => {
                    if slash_menu_active {
                        let count = filter_commands(&buf).len();
                        if count > 0 {
                            selected = if selected == 0 {
                                count - 1
                            } else {
                                selected - 1
                            };
                        }
                    } else if !history.is_empty() {
                        match hist_pos {
                            None => {
                                saved_draft = buf.clone();
                                let idx = history.len() - 1;
                                hist_pos = Some(idx);
                                buf = history[idx].clone();
                            }
                            Some(idx) if idx > 0 => {
                                let next = idx - 1;
                                hist_pos = Some(next);
                                buf = history[next].clone();
                            }
                            _ => {}
                        }
                        cursor_idx = buf.chars().count();
                    }
                }
                (KeyCode::Down, _) => {
                    if slash_menu_active {
                        let count = filter_commands(&buf).len();
                        if count > 0 {
                            selected = (selected + 1) % count;
                        }
                    } else if let Some(idx) = hist_pos {
                        if idx + 1 < history.len() {
                            let next = idx + 1;
                            hist_pos = Some(next);
                            buf = history[next].clone();
                        } else {
                            hist_pos = None;
                            buf = saved_draft.clone();
                        }
                        cursor_idx = buf.chars().count();
                    }
                }
                (KeyCode::Left, _) => {
                    cursor_idx = cursor_idx.saturating_sub(1);
                }
                (KeyCode::Right, _) => {
                    let len = buf.chars().count();
                    if cursor_idx < len {
                        cursor_idx += 1;
                    }
                }
                (KeyCode::Home, _) => cursor_idx = 0,
                (KeyCode::End, _) => cursor_idx = buf.chars().count(),
                (KeyCode::Backspace, _) => {
                    if cursor_idx > 0 {
                        let end = byte_index_for_char(&buf, cursor_idx);
                        let start = byte_index_for_char(&buf, cursor_idx - 1);
                        buf.drain(start..end);
                        cursor_idx -= 1;
                        selected = 0;
                    }
                }
                (KeyCode::Delete, _) => {
                    let len = buf.chars().count();
                    if cursor_idx < len {
                        let start = byte_index_for_char(&buf, cursor_idx);
                        let end = byte_index_for_char(&buf, cursor_idx + 1);
                        buf.drain(start..end);
                        selected = 0;
                    }
                }
                (KeyCode::Char(c), m) if !m.contains(KeyModifiers::CONTROL) => {
                    let byte_idx = byte_index_for_char(&buf, cursor_idx);
                    buf.insert(byte_idx, c);
                    cursor_idx += 1;
                    selected = 0;
                    hist_pos = None;
                }
                _ => {}
            }

            render_interactive_prompt(
                &mut out, session, &buf, cursor_idx, selected, &zones, &releases,
            )?;
        }
    }
}

#[derive(Default)]
struct CommandFilterArgs {
    target: Option<String>,
    release: Option<String>,
    revision: Option<u32>,
    context_lines: Option<usize>,
}

fn parse_optional_target_and_flags(args: &[String]) -> Result<CommandFilterArgs> {
    let mut parsed = CommandFilterArgs::default();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-t" | "--target" => {
                i += 1;
                parsed.target = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow::anyhow!("--target için değer gerekli"))?
                        .clone(),
                );
            }
            "-r" | "--release" => {
                i += 1;
                parsed.release = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow::anyhow!("--release için değer gerekli"))?
                        .clone(),
                );
            }
            "--revision" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("--revision için sayısal değer gerekli"))?;
                parsed.revision = Some(
                    raw.parse::<u32>()
                        .map_err(|_| anyhow::anyhow!("Geçersiz revizyon: '{raw}'"))?,
                );
            }
            "--context-lines" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("--context-lines için sayı gerekli"))?;
                parsed.context_lines = Some(
                    raw.parse::<usize>()
                        .map_err(|_| anyhow::anyhow!("Geçersiz sayı: '{raw}'"))?,
                );
            }
            other if !other.starts_with('-') => {
                if parsed.target.is_none() {
                    parsed.target = Some(other.to_string());
                } else if parsed.release.is_none() {
                    parsed.release = Some(other.to_string());
                } else if parsed.revision.is_none()
                    && let Ok(rev) = other.parse::<u32>()
                {
                    parsed.revision = Some(rev);
                } else {
                    anyhow::bail!("Beklenmeyen argüman: '{other}'");
                }
            }
            flag => anyhow::bail!("Bilinmeyen bayrak: '{flag}'"),
        }
        i += 1;
    }

    Ok(parsed)
}

fn parse_build_args(args: &[String]) -> Result<BuildArgs> {
    let mut out = BuildArgs::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-b" | "--base" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("--base için dosya veya dizin yolu gerekli"))?;
                out.base = Some(PathBuf::from(val));
            }
            "-p" | "--patch" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("--patch için dosya yolu gerekli"))?;
                out.patch = Some(PathBuf::from(val));
            }
            "-t" | "--target" => {
                i += 1;
                out.target = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow::anyhow!("--target için bölge adı gerekli"))?
                        .clone(),
                );
            }
            "--name-prefix" => {
                i += 1;
                out.name_prefix = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow::anyhow!("--name-prefix için değer gerekli"))?
                        .clone(),
                );
            }
            "--name-suffix" => {
                i += 1;
                out.name_suffix = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow::anyhow!("--name-suffix için değer gerekli"))?
                        .clone(),
                );
            }
            "-o" | "--output" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("--output için dosya yolu gerekli"))?;
                out.output = Some(PathBuf::from(val));
            }
            flag => anyhow::bail!("Bilinmeyen /build argümanı: '{flag}'"),
        }
        i += 1;
    }
    Ok(out)
}

async fn execute_repl_line(session: &mut SessionContext, raw_line: &str) -> Result<bool> {
    let trimmed = raw_line.trim();
    if trimmed.is_empty() {
        return Ok(false);
    }

    let tokens = split_args(trimmed);
    if tokens.is_empty() {
        return Ok(false);
    }

    let normalized = if tokens[0].starts_with('/') {
        tokens[0].to_lowercase()
    } else {
        format!("/{}", tokens[0].to_lowercase())
    };
    let rest = &tokens[1..];

    match normalized.as_str() {
        "/exit" | "/quit" | "/q" => return Ok(true),
        "/help" | "/?" => print_help(),
        "/clear" => {
            if io::stdout().is_terminal() {
                let mut out = io::stdout();
                execute!(out, terminal::Clear(ClearType::All), cursor::MoveTo(0, 0))?;
            }
            print_banner(session);
        }
        "/habitats" | "/zones" => cmd_habitats(session)?,
        "/releases" => cmd_releases(session)?,
        "/context" => match rest.first().map(String::as_str) {
            None => {
                println!(
                    "Aktif context: {}",
                    session.context.as_deref().unwrap_or("default (kubeconfig)")
                );
            }
            Some("clear" | "default" | "reset") => {
                session.context = None;
                println!("Context sıfırlandı (kubeconfig varsayılanı kullanılacak).");
            }
            Some(ctx) => {
                session.context = Some(ctx.to_string());
                println!("Aktif context '{ctx}' olarak ayarlandı.");
            }
        },
        "/dry-run" => match rest.first().map(String::as_str) {
            None => {
                session.dry_run = !session.dry_run;
                println!(
                    "Dry-run modu: {}",
                    if session.dry_run { "AÇIK" } else { "KAPALI" }
                );
            }
            Some("on" | "true" | "1") => {
                session.dry_run = true;
                println!("Dry-run modu: AÇIK");
            }
            Some("off" | "false" | "0") => {
                session.dry_run = false;
                println!("Dry-run modu: KAPALI");
            }
            Some(other) => anyhow::bail!("Geçersiz değer '{other}'. 'on' veya 'off' kullanın."),
        },
        "/config" => match rest.first().map(String::as_str) {
            None | Some("reload") => {
                let cfg = load_config(&session.config)?;
                println!(
                    "Config yüklendi: '{}' ({} habitat, {} release, {} patch).",
                    session.config.display(),
                    cfg.habitat.len(),
                    cfg.releases.len(),
                    cfg.patches.len()
                );
            }
            Some(path) => {
                let new_path = PathBuf::from(path);
                let cfg = load_config(&new_path)?;
                session.config = new_path;
                println!(
                    "Aktif config '{}' olarak değiştirildi ({} habitat, {} release).",
                    session.config.display(),
                    cfg.habitat.len(),
                    cfg.releases.len()
                );
            }
        },
        "/init" => {
            let include_system = rest.iter().any(|a| a == "--include-system");
            let force = rest.iter().any(|a| a == "--force");
            cmd_init(session, include_system, force).await?;
        }
        "/status" => {
            let parsed = parse_optional_target_and_flags(rest)?;
            cmd_status(session, parsed.target).await?;
        }
        "/upgrade" => {
            let parsed = parse_optional_target_and_flags(rest)?;
            cmd_upgrade(session, parsed.target).await?;
        }
        "/diff" => {
            let parsed = parse_optional_target_and_flags(rest)?;
            cmd_diff(
                session,
                parsed.target,
                parsed.release,
                parsed.context_lines.unwrap_or(3),
            )
            .await?;
        }
        "/rollback" => {
            let parsed = parse_optional_target_and_flags(rest)?;
            cmd_rollback(session, parsed.target, parsed.release, parsed.revision).await?;
        }
        "/build" => {
            let build_args = parse_build_args(rest)?;
            cmd_build(session, build_args).await?;
        }
        _ => {
            anyhow::bail!(
                "Bilinmeyen komut: '{}'. Mevcut komutlar için '/help' yazın.",
                tokens[0]
            );
        }
    }

    Ok(false)
}

pub async fn run_interactive(mut session: SessionContext) -> Result<()> {
    print_banner(&session);

    let is_tty = io::stdin().is_terminal() && io::stdout().is_terminal();
    let mut history: Vec<String> = Vec::new();

    if !is_tty {
        let stdin = io::stdin();
        for line in stdin.lock().lines() {
            let line = line?;
            match execute_repl_line(&mut session, &line).await {
                Ok(true) => break,
                Ok(false) => {}
                Err(e) => eprintln!("Hata: {e:#}"),
            }
        }
        return Ok(());
    }

    loop {
        match read_prompt_tty(&session, &history)? {
            PromptOutcome::Exit => {
                println!("{}", "Görüşürüz!".dark_grey());
                break;
            }
            PromptOutcome::Line(line) => {
                let trimmed = line.trim().to_string();
                if !trimmed.is_empty() && history.last() != Some(&trimmed) {
                    history.push(trimmed.clone());
                }

                match execute_repl_line(&mut session, &trimmed).await {
                    Ok(true) => {
                        println!("{}", "Görüşürüz!".dark_grey());
                        break;
                    }
                    Ok(false) => {}
                    Err(e) => {
                        eprintln!("{} {e:#}", "✗".red().bold());
                    }
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_and_plain_args() {
        let args = split_args(r#"/build --base "my dir/base.yaml" -t prod --name-prefix 'pre-'"#);
        assert_eq!(
            args,
            vec![
                "/build",
                "--base",
                "my dir/base.yaml",
                "-t",
                "prod",
                "--name-prefix",
                "pre-"
            ]
        );
    }

    #[test]
    fn filters_slash_commands_by_prefix() {
        let matches = filter_commands("/st");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].name, "/status");

        let all = filter_commands("/");
        assert_eq!(all.len(), SLASH_COMMANDS.len());
    }
}

use crate::commands::{
    BuildArgs, Lang, OutputFormat, SessionContext, cmd_build, cmd_diff, cmd_habitats, cmd_history,
    cmd_init, cmd_releases, cmd_rollback, cmd_status, cmd_uninstall, cmd_upgrade, cmd_validate,
    describe_context, load_config,
};
use anyhow::Result;
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent, KeyModifiers},
    execute, queue,
    style::{Color, Stylize},
    terminal::{self, ClearType},
};
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;

struct SlashCommand {
    name: &'static str,
    usage: &'static str,
    desc_en: &'static str,
    desc_tr: &'static str,
}

impl SlashCommand {
    fn description(&self, lang: Lang) -> &'static str {
        lang.pick(self.desc_en, self.desc_tr)
    }
}

const SLASH_COMMANDS: &[SlashCommand] = &[
    SlashCommand {
        name: "/status",
        usage: "/status [zone] [-o table|json|yaml]",
        desc_en: "Show Helm release status across habitat zones",
        desc_tr: "Habitat bölgelerindeki Helm release durumlarını tablo olarak göster",
    },
    SlashCommand {
        name: "/diff",
        usage: "/diff [zone] [--release <name>] [--context-lines <n>]",
        desc_en: "Preview colorized unified diff between live and rendered manifests",
        desc_tr: "Canlı manifestler ile yeni chart arasındaki renkli farkı göster",
    },
    SlashCommand {
        name: "/upgrade",
        usage: "/upgrade [zone] [--release <name>]",
        desc_en: "Upgrade Helm releases in parallel across target zones",
        desc_tr: "Hedef habitat bölgelerindeki Helm release'leri paralel güncelle",
    },
    SlashCommand {
        name: "/rollback",
        usage: "/rollback [zone] [--release <name>] [--revision <n>]",
        desc_en: "Roll back Helm releases to a previous revision",
        desc_tr: "Hedef release'leri önceki bir revizyona geri al",
    },
    SlashCommand {
        name: "/history",
        usage: "/history [zone] [--release <name>] [--max <n>] [-o table|json|yaml]",
        desc_en: "Show Helm revision history across target zones",
        desc_tr: "Hedef bölgelerdeki Helm revizyon geçmişini göster",
    },
    SlashCommand {
        name: "/uninstall",
        usage: "/uninstall [zone] [--release <name>]",
        desc_en: "Uninstall Helm releases in parallel across target zones",
        desc_tr: "Hedef bölgelerdeki Helm release'leri paralel kaldır",
    },
    SlashCommand {
        name: "/build",
        usage: "/build [--base <path>] [--patch <file>] [-t <zone>] [-o <file>]",
        desc_en: "Render YAML manifests with deep_merge overlays and transformers",
        desc_tr: "Overlay (deep_merge + transformers) uygulayarak YAML üret",
    },
    SlashCommand {
        name: "/validate",
        usage: "/validate",
        desc_en: "Validate kelp.yaml references, overrides, and values files",
        desc_tr: "kelp.yaml içindeki bölge, override ve values dosyalarını doğrula",
    },
    SlashCommand {
        name: "/init",
        usage: "/init [--include-system] [--force]",
        desc_en: "Discover cluster namespaces/releases and write kelp.yaml",
        desc_tr: "Cluster'ı tara ve kelp.yaml oluştur",
    },
    SlashCommand {
        name: "/habitats",
        usage: "/habitats",
        desc_en: "List configured habitat zones, labels, and exclusions",
        desc_tr: "kelp.yaml içindeki habitat bölgelerini listele",
    },
    SlashCommand {
        name: "/releases",
        usage: "/releases",
        desc_en: "List configured Helm releases and zone overrides",
        desc_tr: "kelp.yaml içindeki Helm release ve override'ları listele",
    },
    SlashCommand {
        name: "/context",
        usage: "/context [name|clear]",
        desc_en: "View or switch the active Kubernetes context",
        desc_tr: "Aktif Kubernetes context'ini göster veya değiştir",
    },
    SlashCommand {
        name: "/dry-run",
        usage: "/dry-run [on|off]",
        desc_en: "Toggle session-wide dry-run mode",
        desc_tr: "Oturum için dry-run modunu aç veya kapat",
    },
    SlashCommand {
        name: "/config",
        usage: "/config [path|reload]",
        desc_en: "View, reload, or switch the active kelp.yaml file",
        desc_tr: "Aktif kelp.yaml yolunu göster, yenile veya değiştir",
    },
    SlashCommand {
        name: "/lang",
        usage: "/lang [en|tr]",
        desc_en: "Switch interface language (en default, tr supported)",
        desc_tr: "Arayüz dilini değiştir (en varsayılan, tr desteklenir)",
    },
    SlashCommand {
        name: "/clear",
        usage: "/clear",
        desc_en: "Clear screen and redraw header",
        desc_tr: "Ekranı temizle ve başlığı yeniden göster",
    },
    SlashCommand {
        name: "/help",
        usage: "/help",
        desc_en: "Show all slash commands and shortcuts",
        desc_tr: "Tüm slash komutlarını ve kısayolları listele",
    },
    SlashCommand {
        name: "/exit",
        usage: "/exit",
        desc_en: "Exit the interactive kelp session",
        desc_tr: "İnteraktif kelp oturumundan çık",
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

/// What the prompt needs from the config file.
#[derive(Default)]
struct PromptInfo {
    zones: Vec<String>,
    releases: Vec<String>,
    /// The context set in the session or in kelp.yaml, if any.
    context: Option<String>,
}

fn prompt_info(session: &SessionContext) -> PromptInfo {
    let mut info = PromptInfo::default();
    if let Ok(cfg) = load_config(&session.config, session.lang) {
        info.zones = cfg.habitat.into_keys().collect();
        info.releases = cfg.releases.into_iter().map(|r| r.name).collect();
        info.context = cfg.defaults.context;
    }
    if session.context.is_some() {
        info.context = session.context.clone();
    }
    info
}

const KELP_CYAN: Color = Color::AnsiValue(80);
const KELP_BORDER: Color = Color::AnsiValue(30);
const KELP_GREEN: Color = Color::AnsiValue(77);
const KELP_MUTED: Color = Color::AnsiValue(245);
const KELP_DIM: Color = Color::AnsiValue(240);
const KELP_DIVIDER: Color = Color::AnsiValue(238);
const KELP_SEL_BG: Color = Color::AnsiValue(23);

fn print_banner(session: &SessionContext) {
    let version = env!("CARGO_PKG_VERSION");
    let color = io::stdout().is_terminal();

    let cfg_path = session.config.display().to_string();
    let cfg = load_config(&session.config, session.lang);
    let ctx_label = describe_context(session, cfg.as_ref().ok());
    let cfg_meta = match cfg {
        Ok(cfg) => match session.lang {
            Lang::En => format!(
                "({} habitat(s) · {} release(s) · {} patch(es))",
                cfg.habitat.len(),
                cfg.releases.len(),
                cfg.patches.len()
            ),
            Lang::Tr => format!(
                "({} habitat · {} release · {} patch)",
                cfg.habitat.len(),
                cfg.releases.len(),
                cfg.patches.len()
            ),
        },
        Err(_) => session
            .lang
            .pick(
                "(not found — run /init to create)",
                "(bulunamadı — /init ile oluştur)",
            )
            .to_string(),
    };

    let dry_label = if session.dry_run { "on" } else { "off" };

    let inner_width = 68usize;
    let top = format!("╭{}╮", "─".repeat(inner_width));
    let bottom = format!("╰{}╯", "─".repeat(inner_width));

    let pad_right = |used: usize| " ".repeat(inner_width.saturating_sub(used));

    let title_tail = format!("  v{version}  —  Many namespaces. One command.");
    let cfg_rest = format!("  {cfg_meta}");
    let ctx_tail = format!(
        "  ·  Dry-run: {dry_label}  ·  Lang: {}",
        session.lang.code()
    );

    println!();
    if color {
        let bar = "│".with(KELP_BORDER);
        println!("{}", top.with(KELP_BORDER));

        let tail_trunc = truncate_chars(&title_tail, inner_width.saturating_sub(8));
        let used1 = 2 + 4 + tail_trunc.chars().count();
        println!(
            "{bar}  {}{}{}{bar}",
            "kelp".with(KELP_CYAN).bold(),
            tail_trunc.with(KELP_MUTED),
            pad_right(used1)
        );

        println!("{bar}{}{bar}", " ".repeat(inner_width));

        let cfg_path_trunc = truncate_chars(&cfg_path, 22);
        let cfg_meta_trunc = truncate_chars(
            &cfg_rest,
            inner_width.saturating_sub(14 + cfg_path_trunc.chars().count()),
        );
        let used2 = 2 + 10 + cfg_path_trunc.chars().count() + cfg_meta_trunc.chars().count();
        println!(
            "{bar}  {}{}{}{}{bar}",
            format!("{:<10}", "Config").with(KELP_DIM),
            cfg_path_trunc.white().bold(),
            cfg_meta_trunc.with(KELP_MUTED),
            pad_right(used2)
        );

        let ctx_trunc = truncate_chars(&ctx_label, 30);
        let ctx_tail_trunc = truncate_chars(
            &ctx_tail,
            inner_width.saturating_sub(14 + ctx_trunc.chars().count()),
        );
        let used3 = 2 + 10 + ctx_trunc.chars().count() + ctx_tail_trunc.chars().count();
        let ctx_tail_styled = if session.dry_run {
            ctx_tail_trunc.yellow().bold()
        } else {
            ctx_tail_trunc.with(KELP_MUTED)
        };
        println!(
            "{bar}  {}{}{}{}{bar}",
            format!("{:<10}", "Context").with(KELP_DIM),
            ctx_trunc.with(KELP_CYAN),
            ctx_tail_styled,
            pad_right(used3)
        );

        println!("{}", bottom.with(KELP_BORDER));
    } else {
        let pad_plain = |text: &str| {
            let trunc = truncate_chars(text, inner_width - 4);
            let len = trunc.chars().count();
            format!(
                "  {trunc}{}",
                " ".repeat(inner_width.saturating_sub(len + 2))
            )
        };
        println!("{top}");
        println!("│{}│", pad_plain(&format!("kelp{title_tail}")));
        println!("│{}│", " ".repeat(inner_width));
        println!(
            "│{}│",
            pad_plain(&format!("{:<10}{cfg_path}{cfg_rest}", "Config"))
        );
        println!(
            "│{}│",
            pad_plain(&format!("{:<10}{ctx_label}{ctx_tail}", "Context"))
        );
        println!("{bottom}");
    }
    println!();
}

fn print_help(lang: Lang) {
    let color = io::stdout().is_terminal();
    let heading = lang.pick("Slash Commands", "Slash Komutları");
    if color {
        println!("{}", heading.bold().cyan());
        println!("{}", "─".repeat(76).dark_grey());
    } else {
        println!("{heading}");
        println!("{}", "─".repeat(76));
    }

    for cmd in SLASH_COMMANDS {
        let padded_name = format!("{:<12}", cmd.name);
        let desc = cmd.description(lang);
        if color {
            println!("  {}  {}", padded_name.bold().green(), desc);
            println!("  {:<12}  {}", "", cmd.usage.dark_grey());
        } else {
            println!("  {}  {}", padded_name, desc);
            println!("  {:<12}  {}", "", cmd.usage);
        }
    }
    println!();
}

fn prompt_prefix_plain(session: &SessionContext, context: Option<&str>) -> String {
    let mut parts = String::from("kelp");
    if let Some(ctx) = context {
        parts.push_str(&format!(" ({ctx})"));
    }
    if session.dry_run {
        parts.push_str(" [dry-run]");
    }
    parts.push_str(" ❯ ");
    parts
}

fn write_prompt_prefix(
    out: &mut io::Stdout,
    session: &SessionContext,
    context: Option<&str>,
) -> Result<()> {
    queue!(out, crossterm::style::Print("kelp".with(KELP_GREEN).bold()))?;
    if let Some(ctx) = context {
        queue!(
            out,
            crossterm::style::Print(format!(" ({ctx})").with(KELP_CYAN))
        )?;
    }
    if session.dry_run {
        queue!(out, crossterm::style::Print(" [dry-run]".yellow().bold()))?;
    }
    queue!(out, crossterm::style::Print(" ❯ ".with(KELP_CYAN).bold()))?;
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
        ("/lang", _) => vec!["en".to_string(), "tr".to_string()],
        ("/context", _) => vec!["clear".to_string()],
        ("/config", _) => vec!["reload".to_string()],
        (_, Some("--release" | "-r")) => releases.to_vec(),
        ("/status" | "/history", Some("-o" | "--output")) => {
            vec!["table".to_string(), "json".to_string(), "yaml".to_string()]
        }
        ("/status" | "/diff" | "/upgrade" | "/rollback" | "/history" | "/uninstall", _) => {
            zones.to_vec()
        }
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

/// Whether the command menu is open, so that the arrow keys move in it instead of in the history.
fn is_menu_open(buf: &str, browsing_history: bool) -> bool {
    !browsing_history && buf.starts_with('/') && !buf.contains(' ')
}

/// The part of the line that fits in `width` with the cursor in view, and the cursor's column
/// in that part.
fn visible_part(buf: &str, cursor_idx: usize, width: usize) -> (String, usize) {
    // One column is kept free for the cursor at the end of the line
    let start = (cursor_idx + 1).saturating_sub(width);
    (
        buf.chars().skip(start).take(width).collect(),
        cursor_idx - start.min(cursor_idx),
    )
}

fn render_interactive_prompt(
    out: &mut io::Stdout,
    session: &SessionContext,
    buf: &str,
    cursor_idx: usize,
    selected: usize,
    slash_menu_active: bool,
    info: &PromptInfo,
) -> Result<()> {
    let (cols, _) = terminal::size().unwrap_or((80, 24));
    let max_cols = usize::from(cols).saturating_sub(1).max(20);

    let prefix_plain = prompt_prefix_plain(session, info.context.as_deref());
    let prefix_len = prefix_plain.chars().count();

    let matches = if slash_menu_active {
        filter_commands(buf)
    } else {
        Vec::new()
    };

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

    queue!(
        out,
        cursor::MoveToColumn(0),
        terminal::Clear(ClearType::CurrentLine)
    )?;
    write_prompt_prefix(out, session, info.context.as_deref())?;
    let avail_for_input = max_cols.saturating_sub(prefix_len);
    let (shown_buf, cursor_col) = visible_part(buf, cursor_idx, avail_for_input);
    queue!(out, crossterm::style::Print(&shown_buf))?;

    let remaining_for_ghost = avail_for_input.saturating_sub(shown_buf.chars().count());
    if !ghost.is_empty() && remaining_for_ghost > 0 {
        let shown_ghost = truncate_chars(&ghost, remaining_for_ghost);
        queue!(out, crossterm::style::Print(shown_ghost.with(KELP_DIM)))?;
    }

    queue!(out, terminal::Clear(ClearType::FromCursorDown))?;

    let mut rows_drawn: u16 = 0;

    if slash_menu_active {
        const MAX_VISIBLE: usize = 7;
        let box_width = max_cols.min(76);
        let inner_w = box_width.saturating_sub(2);
        let top_border = format!("╭{}╮", "─".repeat(inner_w));
        let bot_border = format!("╰{}╯", "─".repeat(inner_w));

        queue!(
            out,
            crossterm::style::Print("\r\n"),
            crossterm::style::Print(top_border.with(KELP_DIVIDER))
        )?;
        rows_drawn += 1;

        if matches.is_empty() {
            let msg = truncate_chars(
                session.lang.pick(
                    "  No matching slash command (type /help)",
                    "  Eşleşen slash komutu yok (/help yazın)",
                ),
                inner_w,
            );
            let pad = " ".repeat(inner_w.saturating_sub(msg.chars().count()));
            queue!(
                out,
                crossterm::style::Print("\r\n"),
                crossterm::style::Print("│".with(KELP_DIVIDER)),
                crossterm::style::Print(msg.with(KELP_MUTED)),
                crossterm::style::Print(pad),
                crossterm::style::Print("│".with(KELP_DIVIDER))
            )?;
            rows_drawn += 1;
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
                let name_col = format!("{:<12}", cmd.name);
                let desc_max = inner_w.saturating_sub(18);
                let desc_col = truncate_chars(cmd.description(session.lang), desc_max);
                let used = 4 + 12 + 2 + desc_col.chars().count();
                let trail = " ".repeat(inner_w.saturating_sub(used));

                queue!(
                    out,
                    crossterm::style::Print("\r\n"),
                    crossterm::style::Print("│".with(KELP_DIVIDER))
                )?;
                if is_sel {
                    queue!(
                        out,
                        crossterm::style::Print(" ❯  ".with(KELP_CYAN).bold().on(KELP_SEL_BG)),
                        crossterm::style::Print(name_col.with(KELP_CYAN).bold().on(KELP_SEL_BG)),
                        crossterm::style::Print("  ".on(KELP_SEL_BG)),
                        crossterm::style::Print(desc_col.white().on(KELP_SEL_BG)),
                        crossterm::style::Print(trail.on(KELP_SEL_BG))
                    )?;
                } else {
                    queue!(
                        out,
                        crossterm::style::Print("    "),
                        crossterm::style::Print(name_col.with(Color::AnsiValue(250))),
                        crossterm::style::Print("  "),
                        crossterm::style::Print(desc_col.with(KELP_MUTED)),
                        crossterm::style::Print(trail)
                    )?;
                }
                queue!(out, crossterm::style::Print("│".with(KELP_DIVIDER)))?;
                rows_drawn += 1;
            }

            let footer_text = if matches.len() > MAX_VISIBLE {
                match session.lang {
                    Lang::En => format!(
                        "  ↑/↓ scroll ({}/{})  ·  Tab complete  ·  Enter run  ·  /lang en|tr",
                        selected + 1,
                        matches.len()
                    ),
                    Lang::Tr => format!(
                        "  ↑/↓ kaydır ({}/{})  ·  Tab tamamla  ·  Enter çalıştır  ·  /lang en|tr",
                        selected + 1,
                        matches.len()
                    ),
                }
            } else {
                session
                    .lang
                    .pick(
                        "  ↑/↓ navigate  ·  Tab complete  ·  Enter run  ·  /lang en|tr",
                        "  ↑/↓ seç  ·  Tab tamamla  ·  Enter çalıştır  ·  /lang en|tr",
                    )
                    .to_string()
            };
            let footer_trunc = truncate_chars(&footer_text, inner_w);
            let footer_pad = " ".repeat(inner_w.saturating_sub(footer_trunc.chars().count()));
            queue!(
                out,
                crossterm::style::Print("\r\n"),
                crossterm::style::Print("│".with(KELP_DIVIDER)),
                crossterm::style::Print(footer_trunc.with(KELP_DIM)),
                crossterm::style::Print(footer_pad),
                crossterm::style::Print("│".with(KELP_DIVIDER))
            )?;
            rows_drawn += 1;
        }

        queue!(
            out,
            crossterm::style::Print("\r\n"),
            crossterm::style::Print(bot_border.with(KELP_DIVIDER))
        )?;
        rows_drawn += 1;
    } else if buf.is_empty() {
        let empty_hint = truncate_chars(
            session.lang.pick(
                "  / commands  ·  ↑/↓ history  ·  Tab complete  ·  /lang en|tr  ·  /exit",
                "  / komutlar  ·  ↑/↓ geçmiş  ·  Tab tamamla  ·  /lang en|tr  ·  /exit",
            ),
            max_cols,
        );
        queue!(
            out,
            crossterm::style::Print("\r\n"),
            crossterm::style::Print(empty_hint.with(KELP_DIM))
        )?;
        rows_drawn += 1;
    } else {
        let first = buf.split_whitespace().next().unwrap_or("");
        let arg_hints = arg_completions(buf, &info.zones, &info.releases);
        let hint_line = if !arg_hints.is_empty() {
            let label = session.lang.pick("Tab suggestions", "Tab önerileri");
            format!("  {label}: {}", arg_hints.join(", "))
        } else if let Some(cmd) = SLASH_COMMANDS.iter().find(|c| c.name == first) {
            let label = session.lang.pick("Usage", "Kullanım");
            format!("  {label}: {}", cmd.usage)
        } else {
            session
                .lang
                .pick(
                    "  Press Enter to run  ·  Esc to clear",
                    "  Enter ile çalıştır  ·  Esc ile temizle",
                )
                .to_string()
        };
        queue!(
            out,
            crossterm::style::Print("\r\n"),
            crossterm::style::Print(truncate_chars(&hint_line, max_cols).with(KELP_DIM))
        )?;
        rows_drawn += 1;
    }

    if rows_drawn > 0 {
        queue!(out, cursor::MoveUp(rows_drawn))?;
    }
    let target_col = (prefix_len + cursor_col).min(max_cols) as u16;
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
    let divider = "─".repeat(usize::from(cols).min(76));
    println!("{}", divider.with(KELP_DIVIDER));

    let _raw = RawModeGuard::enter()?;
    let info = prompt_info(session);

    let mut buf = String::new();
    let mut cursor_idx: usize = 0;
    let mut selected: usize = 0;
    let mut hist_pos: Option<usize> = None;
    let mut saved_draft = String::new();

    render_interactive_prompt(&mut out, session, &buf, cursor_idx, selected, false, &info)?;

    loop {
        if let Event::Key(KeyEvent {
            code, modifiers, ..
        }) = event::read()?
        {
            let slash_menu_active = is_menu_open(&buf, hist_pos.is_some());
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
                    write_prompt_prefix(&mut out, session, info.context.as_deref())?;
                    queue!(
                        out,
                        crossterm::style::Print(&final_line),
                        crossterm::style::Print("\r\n")
                    )?;
                    out.flush()?;
                    return Ok(PromptOutcome::Line(final_line));
                }
                (KeyCode::Tab, _) => {
                    apply_tab_completion(
                        &mut buf,
                        &mut cursor_idx,
                        selected,
                        &info.zones,
                        &info.releases,
                    );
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

            // Any edit turns a recalled line into a new one
            if hist_pos.is_some_and(|idx| history[idx] != buf) {
                hist_pos = None;
            }
            let menu_open = is_menu_open(&buf, hist_pos.is_some());
            render_interactive_prompt(
                &mut out, session, &buf, cursor_idx, selected, menu_open, &info,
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
    max_revisions: Option<usize>,
    output: Option<OutputFormat>,
}

fn parse_output_format(raw: &str) -> Result<OutputFormat> {
    match raw.to_lowercase().as_str() {
        "table" => Ok(OutputFormat::Table),
        "json" => Ok(OutputFormat::Json),
        "yaml" | "yml" => Ok(OutputFormat::Yaml),
        _ => anyhow::bail!("Invalid output format '{raw}'. Use 'table', 'json', or 'yaml'."),
    }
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
                        .ok_or_else(|| anyhow::anyhow!("Missing value for --target"))?
                        .clone(),
                );
            }
            "-r" | "--release" => {
                i += 1;
                parsed.release = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow::anyhow!("Missing value for --release"))?
                        .clone(),
                );
            }
            "--revision" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("Missing numeric value for --revision"))?;
                parsed.revision = Some(
                    raw.parse::<u32>()
                        .map_err(|_| anyhow::anyhow!("Invalid revision: '{raw}'"))?,
                );
            }
            "--context-lines" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("Missing numeric value for --context-lines"))?;
                parsed.context_lines = Some(
                    raw.parse::<usize>()
                        .map_err(|_| anyhow::anyhow!("Invalid number: '{raw}'"))?,
                );
            }
            "--max" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("Missing numeric value for --max"))?;
                parsed.max_revisions = Some(
                    raw.parse::<usize>()
                        .map_err(|_| anyhow::anyhow!("Invalid number: '{raw}'"))?,
                );
            }
            "-o" | "--output" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("Missing format for --output"))?;
                parsed.output = Some(parse_output_format(raw)?);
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
                    anyhow::bail!("Unexpected argument: '{other}'");
                }
            }
            flag => anyhow::bail!("Unknown flag: '{flag}'"),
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
                    .ok_or_else(|| anyhow::anyhow!("Missing file or directory path for --base"))?;
                out.base = Some(PathBuf::from(val));
            }
            "-p" | "--patch" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("Missing file path for --patch"))?;
                out.patch = Some(PathBuf::from(val));
            }
            "-t" | "--target" => {
                i += 1;
                out.target = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow::anyhow!("Missing zone name for --target"))?
                        .clone(),
                );
            }
            "--name-prefix" => {
                i += 1;
                out.name_prefix = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow::anyhow!("Missing value for --name-prefix"))?
                        .clone(),
                );
            }
            "--name-suffix" => {
                i += 1;
                out.name_suffix = Some(
                    args.get(i)
                        .ok_or_else(|| anyhow::anyhow!("Missing value for --name-suffix"))?
                        .clone(),
                );
            }
            "-o" | "--output" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("Missing file path for --output"))?;
                out.output = Some(PathBuf::from(val));
            }
            flag => anyhow::bail!("Unknown /build argument: '{flag}'"),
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
        "/help" | "/?" => print_help(session.lang),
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
                let cfg = load_config(&session.config, session.lang).ok();
                let ctx = describe_context(session, cfg.as_ref());
                match session.lang {
                    Lang::En => println!("Active context: {ctx}"),
                    Lang::Tr => println!("Aktif context: {ctx}"),
                }
            }
            Some("clear" | "default" | "reset") => {
                session.context = None;
                let cfg = load_config(&session.config, session.lang).ok();
                let ctx = describe_context(session, cfg.as_ref());
                match session.lang {
                    Lang::En => println!("Context cleared. Commands now use '{ctx}'."),
                    Lang::Tr => println!("Context sıfırlandı. Komutlar artık '{ctx}' kullanır."),
                }
            }
            Some(ctx) => {
                session.context = Some(ctx.to_string());
                match session.lang {
                    Lang::En => println!("Active context set to '{ctx}'."),
                    Lang::Tr => println!("Aktif context '{ctx}' olarak ayarlandı."),
                }
            }
        },
        "/dry-run" => match rest.first().map(String::as_str) {
            None => {
                session.dry_run = !session.dry_run;
                match session.lang {
                    Lang::En => println!(
                        "Dry-run mode: {}",
                        if session.dry_run { "ON" } else { "OFF" }
                    ),
                    Lang::Tr => println!(
                        "Dry-run modu: {}",
                        if session.dry_run { "AÇIK" } else { "KAPALI" }
                    ),
                }
            }
            Some("on" | "true" | "1") => {
                session.dry_run = true;
                println!(
                    "{}",
                    session.lang.pick("Dry-run mode: ON", "Dry-run modu: AÇIK")
                );
            }
            Some("off" | "false" | "0") => {
                session.dry_run = false;
                println!(
                    "{}",
                    session
                        .lang
                        .pick("Dry-run mode: OFF", "Dry-run modu: KAPALI")
                );
            }
            Some(other) => match session.lang {
                Lang::En => anyhow::bail!("Invalid value '{other}'. Use 'on' or 'off'."),
                Lang::Tr => anyhow::bail!("Geçersiz değer '{other}'. 'on' veya 'off' kullanın."),
            },
        },
        "/lang" => match rest.first().map(String::as_str) {
            None => println!("Language: {}", session.lang.code()),
            Some("en" | "english") => {
                session.lang = Lang::En;
                println!("Language set to English (en).");
            }
            Some("tr" | "turkish" | "türkçe") => {
                session.lang = Lang::Tr;
                println!("Dil Türkçe (tr) olarak ayarlandı.");
            }
            Some(other) => anyhow::bail!("Unsupported language '{other}'. Use 'en' or 'tr'."),
        },
        "/config" => match rest.first().map(String::as_str) {
            None | Some("reload") => {
                let cfg = load_config(&session.config, session.lang)?;
                match session.lang {
                    Lang::En => println!(
                        "Loaded config '{}' ({} habitat(s), {} release(s), {} patch(es)).",
                        session.config.display(),
                        cfg.habitat.len(),
                        cfg.releases.len(),
                        cfg.patches.len()
                    ),
                    Lang::Tr => println!(
                        "Config yüklendi: '{}' ({} habitat, {} release, {} patch).",
                        session.config.display(),
                        cfg.habitat.len(),
                        cfg.releases.len(),
                        cfg.patches.len()
                    ),
                }
            }
            Some(path) => {
                let new_path = PathBuf::from(path);
                let cfg = load_config(&new_path, session.lang)?;
                session.config = new_path;
                match session.lang {
                    Lang::En => println!(
                        "Switched active config to '{}' ({} habitat(s), {} release(s)).",
                        session.config.display(),
                        cfg.habitat.len(),
                        cfg.releases.len()
                    ),
                    Lang::Tr => println!(
                        "Aktif config '{}' olarak değiştirildi ({} habitat, {} release).",
                        session.config.display(),
                        cfg.habitat.len(),
                        cfg.releases.len()
                    ),
                }
            }
        },
        "/init" => {
            let include_system = rest.iter().any(|a| a == "--include-system");
            let force = rest.iter().any(|a| a == "--force");
            cmd_init(session, include_system, force).await?;
        }
        "/validate" => cmd_validate(session)?,
        "/status" => {
            let parsed = parse_optional_target_and_flags(rest)?;
            cmd_status(session, parsed.target, parsed.output.unwrap_or_default()).await?;
        }
        "/history" => {
            let parsed = parse_optional_target_and_flags(rest)?;
            cmd_history(
                session,
                parsed.target,
                parsed.release,
                parsed.max_revisions.unwrap_or(10),
                parsed.output.unwrap_or_default(),
            )
            .await?;
        }
        "/upgrade" => {
            let parsed = parse_optional_target_and_flags(rest)?;
            cmd_upgrade(session, parsed.target, parsed.release).await?;
        }
        "/diff" => {
            let parsed = parse_optional_target_and_flags(rest)?;
            let _ = cmd_diff(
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
        "/uninstall" => {
            let parsed = parse_optional_target_and_flags(rest)?;
            cmd_uninstall(session, parsed.target, parsed.release).await?;
        }
        "/build" => {
            let build_args = parse_build_args(rest)?;
            cmd_build(session, build_args).await?;
        }
        _ => match session.lang {
            Lang::En => anyhow::bail!(
                "Unknown command: '{}'. Type '/help' to see available commands.",
                tokens[0]
            ),
            Lang::Tr => anyhow::bail!(
                "Bilinmeyen komut: '{}'. Mevcut komutlar için '/help' yazın.",
                tokens[0]
            ),
        },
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
                Err(e) => eprintln!("Error: {e:#}"),
            }
        }
        return Ok(());
    }

    loop {
        match read_prompt_tty(&session, &history)? {
            PromptOutcome::Exit => {
                println!("{}", session.lang.pick("Bye!", "Görüşürüz!").dark_grey());
                break;
            }
            PromptOutcome::Line(line) => {
                let trimmed = line.trim().to_string();
                if !trimmed.is_empty() && history.last() != Some(&trimmed) {
                    history.push(trimmed.clone());
                }

                match execute_repl_line(&mut session, &trimmed).await {
                    Ok(true) => {
                        println!("{}", session.lang.pick("Bye!", "Görüşürüz!").dark_grey());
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

    #[test]
    fn long_lines_scroll_with_the_cursor() {
        assert_eq!(visible_part("abcdef", 6, 10), ("abcdef".to_string(), 6));
        assert_eq!(visible_part("abcdef", 6, 4), ("def".to_string(), 3));
        assert_eq!(visible_part("abcdef", 0, 4), ("abcd".to_string(), 0));
        assert_eq!(visible_part("abcdef", 4, 4), ("bcde".to_string(), 3));
        assert_eq!(visible_part("abc", 3, 0), (String::new(), 0));
    }

    #[test]
    fn a_recalled_command_does_not_open_the_menu() {
        assert!(is_menu_open("/releases", false));
        assert!(!is_menu_open("/releases", true));
        assert!(!is_menu_open("/status prod", false));
    }
}

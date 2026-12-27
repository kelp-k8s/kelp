use anyhow::{Context, Result};
use clap::ValueEnum;
use crossterm::style::{Color, Stylize};
use kelp_core::config::{Defaults, KelpConfig, ReleaseEntry, ReleaseOverride};
use kelp_core::habitat::{resolve_zone_namespace_pairs, resolve_zones};
use kelp_core::history::ReleaseHistoryEntry;
use kelp_core::overlay::{Transformers, apply_transformers, deep_merge, renamable_object};
use kelp_core::status::ReleaseStatus;
use kelp_core::yaml;
use serde_yaml::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum Lang {
    #[default]
    En,
    Tr,
}

impl Lang {
    pub fn pick<'a>(self, en: &'a str, tr: &'a str) -> &'a str {
        match self {
            Lang::En => en,
            Lang::Tr => tr,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Tr => "tr",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum OutputFormat {
    #[default]
    Table,
    Json,
    Yaml,
}

#[derive(Debug, Clone)]
pub struct SessionContext {
    pub config: PathBuf,
    pub context: Option<String>,
    pub dry_run: bool,
    pub yes: bool,
    pub lang: Lang,
}

#[derive(Debug, Clone, Default)]
pub struct BuildArgs {
    pub base: Option<PathBuf>,
    pub patch: Option<PathBuf>,
    pub target: Option<String>,
    pub name_prefix: Option<String>,
    pub name_suffix: Option<String>,
    pub output: Option<PathBuf>,
}

fn use_color() -> bool {
    io::stdout().is_terminal()
}

struct Spinner {
    /// Whether the spinner still owns its line. `None` when there is no terminal.
    active: Option<Arc<Mutex<bool>>>,
}

impl Spinner {
    fn start(message: String) -> Self {
        if !io::stderr().is_terminal() {
            return Self { active: None };
        }
        let active = Arc::new(Mutex::new(true));
        let shared = active.clone();
        tokio::spawn(async move {
            const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
            for frame in FRAMES.iter().cycle() {
                {
                    let active = shared.lock().unwrap_or_else(PoisonError::into_inner);
                    if !*active {
                        return;
                    }
                    eprint!(
                        "\r\x1b[2K{} {}",
                        frame.with(Color::AnsiValue(80)).bold(),
                        message.as_str().with(Color::AnsiValue(245))
                    );
                    let _ = io::stderr().flush();
                }
                tokio::time::sleep(Duration::from_millis(80)).await;
            }
        });
        Self {
            active: Some(active),
        }
    }

    fn finish(self) {}
}

/// Clears the line right away, also when a command fails, so that nothing printed afterwards
/// (such as the shell prompt) is wiped by a late frame.
impl Drop for Spinner {
    fn drop(&mut self) {
        if let Some(active) = &self.active {
            let mut active = active.lock().unwrap_or_else(PoisonError::into_inner);
            *active = false;
            eprint!("\r\x1b[2K");
            let _ = io::stderr().flush();
        }
    }
}

/// The context Helm uses when neither `--context` nor `kelp.yaml` names one.
fn kubeconfig_context() -> Option<String> {
    std::env::var("HELM_KUBECONTEXT")
        .ok()
        .or_else(kelp_core::habitat::current_context)
        .filter(|ctx| !ctx.is_empty())
}

/// The context commands run against, for display.
pub fn describe_context(session: &SessionContext, cfg: Option<&KelpConfig>) -> String {
    if let Some(ctx) = &session.context {
        ctx.clone()
    } else if let Some(ctx) = cfg.and_then(|c| c.defaults.context.as_deref()) {
        format!("{ctx} (kelp.yaml)")
    } else if let Some(ctx) = kubeconfig_context() {
        format!("{ctx} (kubeconfig)")
    } else {
        "default (kubeconfig)".to_string()
    }
}

fn confirm_mutation(
    session: &SessionContext,
    action_en: &str,
    action_tr: &str,
    release_name: &str,
    zone_name: &str,
    namespaces: &[String],
    context: Option<&str>,
) -> Result<bool> {
    if session.dry_run || session.yes || !io::stdin().is_terminal() {
        return Ok(true);
    }

    let preview = if namespaces.len() <= 5 {
        namespaces.join(", ")
    } else {
        format!(
            "{}, ... (+{} more)",
            namespaces[..5].join(", "),
            namespaces.len() - 5
        )
    };

    let cluster = context
        .map(str::to_string)
        .or_else(kubeconfig_context)
        .unwrap_or_else(|| "default (kubeconfig)".to_string());
    let color = use_color();
    let prompt = match session.lang {
        Lang::En => format!(
            "About to {action_en} '{release_name}' in zone '{zone_name}' across {} namespace(s) [{preview}] on context '{cluster}'. Proceed? [y/N]: ",
            namespaces.len()
        ),
        Lang::Tr => format!(
            "'{cluster}' context'inde, '{zone_name}' bölgesindeki {} namespace üzerinde '{release_name}' için {action_tr} uygulanacak [{preview}]. Devam edilsin mi? [y/N]: ",
            namespaces.len()
        ),
    };

    if color {
        print!("{} {}", "!".yellow().bold(), prompt);
    } else {
        print!("! {prompt}");
    }
    io::stdout().flush()?;

    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    let normalized = answer.trim().to_lowercase();
    let ok = matches!(normalized.as_str(), "y" | "yes" | "e" | "evet");
    if !ok {
        println!("{}", session.lang.pick("Skipped.", "Atlandı."));
    }
    Ok(ok)
}

pub fn load_config(path: &Path, lang: Lang) -> Result<KelpConfig> {
    let content = fs::read_to_string(path).with_context(|| match lang {
        Lang::En => format!(
            "Failed to read '{}'. Run 'kelp init' or '/init' first.",
            path.display()
        ),
        Lang::Tr => format!(
            "'{}' okunamadı. Önce 'kelp init' veya '/init' çalıştırın.",
            path.display()
        ),
    })?;
    let mut cfg: KelpConfig = serde_yaml::from_str(&content).with_context(|| match lang {
        Lang::En => format!("'{}' is not a valid KelpConfig YAML file", path.display()),
        Lang::Tr => format!("'{}' geçerli bir KelpConfig YAML değil", path.display()),
    })?;
    // `set` values end up in manifests, so read them like the manifests
    if let Ok(doc) = serde_yaml::from_str::<Value>(&yaml::normalize(&content)) {
        for (idx, patch) in cfg.patches.iter_mut().enumerate() {
            if let Ok(set) = serde_yaml::from_value(doc["patches"][idx]["set"].clone()) {
                patch.set = set;
            }
        }
    }
    if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        cfg.resolve_paths(dir);
    }
    Ok(cfg)
}

fn effective_defaults(cfg: &KelpConfig, cli_context: Option<&str>) -> Defaults {
    let mut defaults = cfg.defaults.clone();
    if let Some(ctx) = cli_context {
        defaults.context = Some(ctx.to_string());
    }
    defaults
}

fn format_status_cell(status: &str, width: usize, color: bool) -> String {
    let text = format!("● {status}");
    let pad_len = width.saturating_sub(text.chars().count());
    let padded = format!("{text}{}", " ".repeat(pad_len));
    if !color {
        return padded;
    }
    match status {
        "deployed" => padded.with(Color::AnsiValue(77)).bold().to_string(),
        "failed" => padded.red().bold().to_string(),
        s if s.starts_with("pending") || s == "uninstalling" => padded.yellow().bold().to_string(),
        _ => padded.with(Color::AnsiValue(245)).to_string(),
    }
}

pub fn print_status_table(statuses: &[ReleaseStatus], elapsed_ms: Option<u128>, lang: Lang) {
    if statuses.is_empty() {
        println!(
            "{}",
            lang.pick(
                "No matching Helm releases found.",
                "Eşleşen Helm release bulunamadı."
            )
        );
        return;
    }

    let color = use_color();
    let headers = [
        "ZONE",
        "NAMESPACE",
        "RELEASE",
        "CHART",
        "REV",
        "STATUS",
        "APP VERSION",
    ];
    let mut widths = headers.map(str::len);

    for s in statuses {
        widths[0] = widths[0].max(s.zone.len());
        widths[1] = widths[1].max(s.namespace.len());
        widths[2] = widths[2].max(s.release.len());
        widths[3] = widths[3].max(s.chart.len());
        widths[4] = widths[4].max(s.revision.len());
        widths[5] = widths[5].max(s.status.chars().count() + 2);
        widths[6] = widths[6].max(s.app_version.len());
    }

    let header_line = format!(
        "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {:<w4$}  {:<w5$}  {:<w6$}",
        headers[0],
        headers[1],
        headers[2],
        headers[3],
        headers[4],
        headers[5],
        headers[6],
        w0 = widths[0],
        w1 = widths[1],
        w2 = widths[2],
        w3 = widths[3],
        w4 = widths[4],
        w5 = widths[5],
        w6 = widths[6],
    );
    let total_width = widths.iter().sum::<usize>() + (widths.len() - 1) * 2;
    let sep_line = "─".repeat(total_width);

    if color {
        println!("{}", header_line.with(Color::AnsiValue(80)).bold());
        println!("{}", sep_line.with(Color::AnsiValue(238)));
    } else {
        println!("{header_line}");
        println!("{sep_line}");
    }

    let mut unique_ns = BTreeSet::new();
    for s in statuses {
        unique_ns.insert(s.namespace.as_str());
        let status_cell = format_status_cell(&s.status, widths[5], color);
        if color {
            let zone = format!("{:<w$}", s.zone, w = widths[0]).with(Color::AnsiValue(245));
            let ns = format!("{:<w$}", s.namespace, w = widths[1]).white();
            let rel = format!("{:<w$}", s.release, w = widths[2]).white();
            let chart = format!("{:<w$}", s.chart, w = widths[3]).with(Color::AnsiValue(245));
            let rev = format!("{:<w$}", s.revision, w = widths[4]).with(Color::AnsiValue(245));
            let app = format!("{:<w$}", s.app_version, w = widths[6]).with(Color::AnsiValue(245));
            println!("{zone}  {ns}  {rel}  {chart}  {rev}  {status_cell}  {app}");
        } else {
            println!(
                "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {:<w4$}  {}  {:<w6$}",
                s.zone,
                s.namespace,
                s.release,
                s.chart,
                s.revision,
                status_cell,
                s.app_version,
                w0 = widths[0],
                w1 = widths[1],
                w2 = widths[2],
                w3 = widths[3],
                w4 = widths[4],
                w6 = widths[6],
            );
        }
    }

    let timing = elapsed_ms
        .map(|ms| format!(" in {:.2}s", ms as f64 / 1000.0))
        .unwrap_or_default();
    let footer = match lang {
        Lang::En => format!(
            "✓ {} release(s) across {} namespace(s){timing}",
            statuses.len(),
            unique_ns.len()
        ),
        Lang::Tr => format!(
            "✓ {} namespace içinde {} release{timing}",
            unique_ns.len(),
            statuses.len()
        ),
    };
    if color {
        println!("\n{}", footer.with(Color::AnsiValue(243)));
    } else {
        println!("\n{footer}");
    }
}

fn print_history_table(entries: &[ReleaseHistoryEntry], lang: Lang) {
    if entries.is_empty() {
        println!(
            "{}",
            lang.pick(
                "No Helm release history found.",
                "Helm release geçmişi bulunamadı."
            )
        );
        return;
    }

    let color = use_color();
    let headers = [
        "ZONE",
        "NAMESPACE",
        "RELEASE",
        "REV",
        "STATUS",
        "CHART",
        "DESCRIPTION",
    ];
    let mut widths = headers.map(str::len);

    for e in entries {
        widths[0] = widths[0].max(e.zone.len());
        widths[1] = widths[1].max(e.namespace.len());
        widths[2] = widths[2].max(e.release.len());
        widths[3] = widths[3].max(e.revision.to_string().len());
        widths[4] = widths[4].max(e.status.chars().count() + 2);
        widths[5] = widths[5].max(e.chart.len());
        widths[6] = widths[6].max(e.description.len().min(36));
    }

    let header_line = format!(
        "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {:<w4$}  {:<w5$}  {}",
        headers[0],
        headers[1],
        headers[2],
        headers[3],
        headers[4],
        headers[5],
        headers[6],
        w0 = widths[0],
        w1 = widths[1],
        w2 = widths[2],
        w3 = widths[3],
        w4 = widths[4],
        w5 = widths[5],
    );
    let total_width = widths.iter().sum::<usize>() + (widths.len() - 1) * 2;
    let sep_line = "─".repeat(total_width);

    if color {
        println!("{}", header_line.with(Color::AnsiValue(80)).bold());
        println!("{}", sep_line.with(Color::AnsiValue(238)));
    } else {
        println!("{header_line}");
        println!("{sep_line}");
    }

    for e in entries {
        let status_cell = format_status_cell(&e.status, widths[4], color);
        let rev_str = e.revision.to_string();
        if color {
            let zone = format!("{:<w$}", e.zone, w = widths[0]).with(Color::AnsiValue(245));
            let ns = format!("{:<w$}", e.namespace, w = widths[1]).white();
            let rel = format!("{:<w$}", e.release, w = widths[2]).white();
            let rev = format!("{:<w$}", rev_str, w = widths[3]).with(Color::AnsiValue(80));
            let chart = format!("{:<w$}", e.chart, w = widths[5]).with(Color::AnsiValue(245));
            let desc = e.description.as_str().with(Color::AnsiValue(243));
            println!("{zone}  {ns}  {rel}  {rev}  {status_cell}  {chart}  {desc}");
        } else {
            println!(
                "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {}  {:<w5$}  {}",
                e.zone,
                e.namespace,
                e.release,
                rev_str,
                status_cell,
                e.chart,
                e.description,
                w0 = widths[0],
                w1 = widths[1],
                w2 = widths[2],
                w3 = widths[3],
                w5 = widths[5],
            );
        }
    }
}

fn print_colored_diff(diff_text: &str) {
    let color = use_color();
    if !color {
        print!("{diff_text}");
        return;
    }

    for line in diff_text.lines() {
        if line.starts_with("+++") || line.starts_with("---") {
            println!("{}", line.bold());
        } else if line.starts_with("@@") {
            println!("{}", line.cyan());
        } else if line.starts_with('+') {
            println!("{}", line.green());
        } else if line.starts_with('-') {
            println!("{}", line.red());
        } else {
            println!("{}", line.dark_grey());
        }
    }
}

/// Fields that Kelp does not read, such as a misspelled `overides`.
fn unknown_fields(path: &Path) -> Result<Vec<String>> {
    let content = fs::read_to_string(path)?;
    let mut unknown = Vec::new();
    let _: KelpConfig =
        serde_ignored::deserialize(serde_yaml::Deserializer::from_str(&content), |field| {
            unknown.push(field.to_string());
        })?;
    Ok(unknown)
}

pub fn cmd_validate(session: &SessionContext) -> Result<()> {
    let cfg = load_config(&session.config, session.lang)?;
    let base_dir = session
        .config
        .parent()
        .filter(|p| !p.as_os_str().is_empty());
    let mut report = kelp_core::validate::validate_config(&cfg, base_dir);
    report.errors.extend(
        unknown_fields(&session.config)?
            .iter()
            .map(|field| format!("Unknown field '{field}'")),
    );
    let color = use_color();

    for warning in &report.warnings {
        if color {
            println!("{} {}", "!".yellow().bold(), warning);
        } else {
            println!("! {warning}");
        }
    }

    for err in &report.errors {
        if color {
            println!("{} {}", "✗".red().bold(), err);
        } else {
            println!("✗ {err}");
        }
    }

    if report.is_valid() {
        let msg = match session.lang {
            Lang::En => format!(
                "'{}' is valid ({} habitat(s), {} release(s), {} patch(es), {} warning(s)).",
                session.config.display(),
                cfg.habitat.len(),
                cfg.releases.len(),
                cfg.patches.len(),
                report.warnings.len()
            ),
            Lang::Tr => format!(
                "'{}' geçerli ({} habitat, {} release, {} patch, {} uyarı).",
                session.config.display(),
                cfg.habitat.len(),
                cfg.releases.len(),
                cfg.patches.len(),
                report.warnings.len()
            ),
        };
        if color {
            println!("{} {}", "✓".with(Color::AnsiValue(77)).bold(), msg);
        } else {
            println!("✓ {msg}");
        }
        Ok(())
    } else {
        match session.lang {
            Lang::En => anyhow::bail!(
                "Validation failed with {} error(s) and {} warning(s).",
                report.errors.len(),
                report.warnings.len()
            ),
            Lang::Tr => anyhow::bail!(
                "Doğrulama {} hata ve {} uyarı ile başarısız oldu.",
                report.errors.len(),
                report.warnings.len()
            ),
        }
    }
}

pub fn cmd_habitats(session: &SessionContext) -> Result<()> {
    let cfg = load_config(&session.config, session.lang)?;
    if cfg.habitat.is_empty() {
        println!(
            "{}",
            session.lang.pick(
                "No habitat zones configured.",
                "Tanımlı habitat bölgesi yok."
            )
        );
        return Ok(());
    }

    let color = use_color();
    let header = format!(
        "{:<18}  {:<30}  {:<24}  {}",
        "ZONE", "NAMES", "LABELS", "EXCLUDE"
    );
    let sep = "─".repeat(86);
    if color {
        println!("{}", header.with(Color::AnsiValue(80)).bold());
        println!("{}", sep.with(Color::AnsiValue(238)));
    } else {
        println!("{header}");
        println!("{sep}");
    }

    for (zone_name, zone) in &cfg.habitat {
        let names = zone
            .names
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(|v| v.join(", "))
            .unwrap_or_else(|| "—".to_string());
        let labels = zone
            .labels
            .as_ref()
            .filter(|m| !m.is_empty())
            .map(|m| {
                m.iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| "—".to_string());
        let exclude = zone
            .exclude
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(|v| v.join(", "))
            .unwrap_or_else(|| "—".to_string());

        println!("{zone_name:<18}  {names:<30}  {labels:<24}  {exclude}");
    }

    Ok(())
}

pub fn cmd_releases(session: &SessionContext) -> Result<()> {
    let cfg = load_config(&session.config, session.lang)?;
    if cfg.releases.is_empty() {
        println!(
            "{}",
            session
                .lang
                .pick("No Helm releases configured.", "Tanımlı Helm release yok.")
        );
        return Ok(());
    }

    let color = use_color();
    let header = format!(
        "{:<18}  {:<30}  {:<10}  {:<18}  {}",
        "RELEASE", "CHART", "VERSION", "TARGETS", "OVERRIDES"
    );
    let sep = "─".repeat(92);
    if color {
        println!("{}", header.with(Color::AnsiValue(80)).bold());
        println!("{}", sep.with(Color::AnsiValue(238)));
    } else {
        println!("{header}");
        println!("{sep}");
    }

    for rel in &cfg.releases {
        let version = rel.version.as_deref().unwrap_or("latest");
        let targets = rel.target.join(", ");
        let overrides = if rel.overrides.is_empty() {
            "—".to_string()
        } else {
            rel.overrides.keys().cloned().collect::<Vec<_>>().join(", ")
        };

        println!(
            "{:<18}  {:<30}  {:<10}  {:<18}  {}",
            rel.name, rel.chart, version, targets, overrides
        );
    }

    Ok(())
}

pub async fn cmd_init(session: &SessionContext, include_system: bool, force: bool) -> Result<()> {
    if session.config.exists() && !force {
        match session.lang {
            Lang::En => anyhow::bail!(
                "'{}' already exists. Use '--force' to overwrite it.",
                session.config.display()
            ),
            Lang::Tr => anyhow::bail!(
                "'{}' zaten mevcut. Üzerine yazmak için '--force' bayrağını kullanın.",
                session.config.display()
            ),
        }
    }

    let spinner = Spinner::start(
        session
            .lang
            .pick(
                "Scanning cluster (namespaces and Helm releases)...",
                "Cluster taranıyor (namespace ve Helm release'ler)...",
            )
            .to_string(),
    );
    let cfg =
        kelp_core::discovery::discover_cluster(session.context.clone(), include_system).await?;
    spinner.finish();

    let missing_repo: Vec<&str> = cfg
        .releases
        .iter()
        .filter(|r| !r.chart.contains('/'))
        .map(|r| r.chart.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut yaml = serde_yaml::to_string(&cfg)?;
    if !missing_repo.is_empty() {
        let todo = session.lang.pick(
            "# TODO: Helm does not record where a chart came from. Add the repository to these\n\
             # charts, as 'repo/chart', an oci:// URL or a local path:",
            "# TODO: Helm, chart'ın nereden geldiğini kaydetmez. Şu chart'lara depoyu 'repo/chart',\n\
             # oci:// adresi veya yerel yol olarak ekleyin:",
        );
        yaml = format!("{todo} {}\n{yaml}", missing_repo.join(", "));
    }
    fs::write(&session.config, yaml)?;
    match session.lang {
        Lang::En => println!(
            "Done: wrote {} habitat zone(s) and {} release(s) to '{}'.",
            cfg.habitat.len(),
            cfg.releases.len(),
            session.config.display()
        ),
        Lang::Tr => println!(
            "Başarılı: {} habitat bölgesi ve {} release '{}' dosyasına yazıldı.",
            cfg.habitat.len(),
            cfg.releases.len(),
            session.config.display()
        ),
    }
    if !missing_repo.is_empty() {
        let charts = missing_repo.join(", ");
        match session.lang {
            Lang::En => println!(
                "! Edit '{}' before you upgrade: no repository was found for {charts}.",
                session.config.display()
            ),
            Lang::Tr => println!(
                "! Güncellemeden önce '{}' dosyasını düzenleyin: şu chart'ların deposu bulunamadı: {charts}.",
                session.config.display()
            ),
        }
    }
    Ok(())
}

/// Turns per-namespace failures into an error, so the process exits with code 1.
/// Call it after every zone was attempted, so one failure never hides the remaining results.
fn ensure_no_failures(
    lang: Lang,
    action_en: &str,
    action_tr: &str,
    failed: usize,
    total: usize,
) -> Result<()> {
    if failed == 0 {
        return Ok(());
    }
    match lang {
        Lang::En => {
            anyhow::bail!("{action_en} failed for {failed} of {total} namespace target(s).")
        }
        Lang::Tr => anyhow::bail!(
            "{action_tr} {total} namespace hedefinden {failed} tanesinde başarısız oldu."
        ),
    }
}

/// The releases a command works on. Names that match nothing are errors: skipping them would
/// look like success.
fn select_releases<'a>(
    session: &SessionContext,
    cfg: &'a KelpConfig,
    filter: Option<&str>,
) -> Result<Vec<&'a ReleaseEntry>> {
    let selected: Vec<&ReleaseEntry> = cfg
        .releases
        .iter()
        .filter(|r| filter.is_none_or(|name| name == r.name))
        .collect();
    if let Some(name) = filter
        && selected.is_empty()
    {
        match session.lang {
            Lang::En => anyhow::bail!(
                "Release '{name}' is not defined in '{}'.",
                session.config.display()
            ),
            Lang::Tr => anyhow::bail!(
                "'{name}' release'i '{}' içinde tanımlı değil.",
                session.config.display()
            ),
        }
    }
    for release in &selected {
        for zone in &release.target {
            if !cfg.habitat.contains_key(zone) {
                match session.lang {
                    Lang::En => anyhow::bail!(
                        "Release '{}' targets zone '{zone}', which does not exist in habitat.",
                        release.name
                    ),
                    Lang::Tr => anyhow::bail!(
                        "'{}' release'inin hedefi olan '{zone}' bölgesi habitat içinde yok.",
                        release.name
                    ),
                }
            }
        }
    }
    Ok(selected)
}

pub async fn cmd_upgrade(
    session: &SessionContext,
    target: Option<String>,
    release_filter: Option<String>,
) -> Result<()> {
    let cfg = load_config(&session.config, session.lang)?;
    let releases = select_releases(session, &cfg, release_filter.as_deref())?;
    let defaults = effective_defaults(&cfg, session.context.as_deref());
    let color = use_color();
    let mut failed = 0;
    let mut total = 0;

    for release in releases {
        let resolved = resolve_zones(
            &cfg,
            Some(&release.target),
            target.as_deref(),
            session.context.as_deref(),
        )
        .await?;

        for (zone_name, namespaces) in resolved {
            if namespaces.is_empty() {
                continue;
            }

            if !confirm_mutation(
                session,
                "upgrade",
                "güncelleme",
                &release.name,
                &zone_name,
                &namespaces,
                defaults.context.as_deref(),
            )? {
                continue;
            }

            let spinner = Spinner::start(match session.lang {
                Lang::En => format!(
                    "Upgrading '{}' across {} namespace(s) in '{}'...",
                    release.name,
                    namespaces.len(),
                    zone_name
                ),
                Lang::Tr => format!(
                    "'{}' bölgesinde {} namespace için '{}' güncelleniyor...",
                    zone_name,
                    namespaces.len(),
                    release.name
                ),
            });

            let ovr = release.overrides.get(&zone_name);
            let report = kelp_core::runner::upgrade_bulk(
                release,
                &namespaces,
                &defaults,
                ovr,
                session.dry_run,
            )
            .await?;
            spinner.finish();
            failed += report.failed;
            total += report.total;

            for r in &report.results {
                if r.success {
                    let mark = if color {
                        "✓".with(Color::AnsiValue(77)).bold().to_string()
                    } else {
                        "✓".to_string()
                    };
                    println!("{mark} {:<20} ({} ms)", r.namespace, r.duration_ms);
                } else {
                    let mark = if color {
                        "✗".red().bold().to_string()
                    } else {
                        "✗".to_string()
                    };
                    println!(
                        "{mark} {:<20} ({} ms) - {}",
                        r.namespace,
                        r.duration_ms,
                        r.error.as_deref().unwrap_or_else(|| session
                            .lang
                            .pick("unknown error", "bilinmeyen hata"))
                    );
                }
            }
            match session.lang {
                Lang::En => println!(
                    "Summary ({} / {}): {} succeeded, {} failed (total {}).",
                    release.name, zone_name, report.succeeded, report.failed, report.total
                ),
                Lang::Tr => println!(
                    "Özet ({} / {}): {} başarılı, {} başarısız (toplam {}).",
                    release.name, zone_name, report.succeeded, report.failed, report.total
                ),
            }
        }
    }

    ensure_no_failures(session.lang, "Upgrade", "Güncelleme", failed, total)
}

pub async fn cmd_status(
    session: &SessionContext,
    target: Option<String>,
    output: OutputFormat,
) -> Result<()> {
    let start = Instant::now();
    let cfg = load_config(&session.config, session.lang)?;
    let spinner = if output == OutputFormat::Table {
        Some(Spinner::start(
            session
                .lang
                .pick(
                    "Fetching Helm release status...",
                    "Helm release durumları alınıyor...",
                )
                .to_string(),
        ))
    } else {
        None
    };

    let statuses =
        kelp_core::status::get_status(&cfg, target.as_deref(), session.context.as_deref()).await?;
    if let Some(sp) = spinner {
        sp.finish();
    }

    match output {
        OutputFormat::Table => {
            print_status_table(&statuses, Some(start.elapsed().as_millis()), session.lang);
        }
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&statuses)?);
        }
        OutputFormat::Yaml => {
            print!("{}", serde_yaml::to_string(&statuses)?);
        }
    }
    Ok(())
}

pub async fn cmd_history(
    session: &SessionContext,
    target: Option<String>,
    release_filter: Option<String>,
    max_revisions: usize,
    output: OutputFormat,
) -> Result<()> {
    let cfg = load_config(&session.config, session.lang)?;
    let releases = select_releases(session, &cfg, release_filter.as_deref())?;
    let defaults = effective_defaults(&cfg, session.context.as_deref());
    let spinner = if output == OutputFormat::Table {
        Some(Spinner::start(
            session
                .lang
                .pick(
                    "Fetching Helm release history...",
                    "Helm release geçmişi alınıyor...",
                )
                .to_string(),
        ))
    } else {
        None
    };

    let mut all_entries = Vec::new();
    for release in releases {
        let resolved = resolve_zones(
            &cfg,
            Some(&release.target),
            target.as_deref(),
            session.context.as_deref(),
        )
        .await?;

        for (zone_name, namespaces) in resolved {
            if namespaces.is_empty() {
                continue;
            }
            let entries = kelp_core::history::get_history_bulk(
                release,
                &zone_name,
                &namespaces,
                &defaults,
                max_revisions,
            )
            .await?;
            all_entries.extend(entries);
        }
    }

    if let Some(sp) = spinner {
        sp.finish();
    }

    match output {
        OutputFormat::Table => print_history_table(&all_entries, session.lang),
        OutputFormat::Json => println!("{}", serde_json::to_string_pretty(&all_entries)?),
        OutputFormat::Yaml => print!("{}", serde_yaml::to_string(&all_entries)?),
    }

    Ok(())
}

pub async fn cmd_diff(
    session: &SessionContext,
    target: Option<String>,
    release_filter: Option<String>,
    context_lines: usize,
) -> Result<bool> {
    let cfg = load_config(&session.config, session.lang)?;
    let releases = select_releases(session, &cfg, release_filter.as_deref())?;
    let defaults = effective_defaults(&cfg, session.context.as_deref());
    let color = use_color();
    let mut any_diff = false;
    let mut failed = 0;
    let mut total = 0;

    for release in releases {
        let resolved = resolve_zones(
            &cfg,
            Some(&release.target),
            target.as_deref(),
            session.context.as_deref(),
        )
        .await?;

        for (zone_name, namespaces) in resolved {
            if namespaces.is_empty() {
                continue;
            }

            let spinner = Spinner::start(match session.lang {
                Lang::En => format!(
                    "Computing diff for '{}' across {} namespace(s) in '{}'...",
                    release.name,
                    namespaces.len(),
                    zone_name
                ),
                Lang::Tr => format!(
                    "'{}' bölgesinde {} namespace için '{}' farkı hesaplanıyor...",
                    zone_name,
                    namespaces.len(),
                    release.name
                ),
            });

            let ovr = release.overrides.get(&zone_name);
            let results = kelp_core::diff::diff_bulk(
                release,
                &zone_name,
                &namespaces,
                &defaults,
                ovr,
                context_lines,
            )
            .await?;
            spinner.finish();
            total += results.len();

            for item in results {
                if let Some(err) = item.error {
                    failed += 1;
                    let mark = if color {
                        "✗".red().bold().to_string()
                    } else {
                        "✗".to_string()
                    };
                    println!(
                        "{mark} {} / {} ({}) - {}",
                        item.zone, item.namespace, item.release, err
                    );
                } else if let Some(diff_text) = item.diff {
                    any_diff = true;
                    let tag = if item.is_new {
                        session.lang.pick("NEW", "YENİ")
                    } else {
                        session.lang.pick("CHANGED", "DEĞİŞTİ")
                    };
                    let heading = format!(
                        "==> [{}] {} / {} ({})",
                        tag, item.zone, item.namespace, item.release
                    );
                    if color {
                        println!("{}", heading.bold().yellow());
                    } else {
                        println!("{heading}");
                    }
                    print_colored_diff(&diff_text);
                } else {
                    let no_changes = session.lang.pick("no changes", "değişiklik yok");
                    let line = format!(
                        "= {} / {} ({}): {no_changes}",
                        item.zone, item.namespace, item.release
                    );
                    if color {
                        println!("{}", line.dark_grey());
                    } else {
                        println!("{line}");
                    }
                }
            }
        }
    }

    // A failed comparison is an error, even if other namespaces have changes.
    ensure_no_failures(session.lang, "Diff", "Fark hesaplama", failed, total)?;

    if !any_diff {
        println!(
            "{}",
            session.lang.pick(
                "All targeted releases are up to date.",
                "Tüm hedef release'ler güncel."
            )
        );
    }

    Ok(any_diff)
}

pub async fn cmd_rollback(
    session: &SessionContext,
    target: Option<String>,
    release_filter: Option<String>,
    revision: Option<u32>,
) -> Result<()> {
    let cfg = load_config(&session.config, session.lang)?;
    let releases = select_releases(session, &cfg, release_filter.as_deref())?;
    let defaults = effective_defaults(&cfg, session.context.as_deref());
    let color = use_color();
    let mut failed = 0;
    let mut total = 0;

    for release in releases {
        let resolved = resolve_zones(
            &cfg,
            Some(&release.target),
            target.as_deref(),
            session.context.as_deref(),
        )
        .await?;

        for (zone_name, namespaces) in resolved {
            if namespaces.is_empty() {
                continue;
            }

            if !confirm_mutation(
                session,
                "roll back",
                "geri alma (rollback)",
                &release.name,
                &zone_name,
                &namespaces,
                defaults.context.as_deref(),
            )? {
                continue;
            }

            let spinner = Spinner::start(match session.lang {
                Lang::En => format!(
                    "Rolling back '{}' across {} namespace(s) in '{}'...",
                    release.name,
                    namespaces.len(),
                    zone_name
                ),
                Lang::Tr => format!(
                    "'{}' bölgesinde {} namespace için '{}' geri alınıyor...",
                    zone_name,
                    namespaces.len(),
                    release.name
                ),
            });

            let report = kelp_core::runner::rollback_bulk(
                release,
                &namespaces,
                &defaults,
                revision,
                session.dry_run,
            )
            .await?;
            spinner.finish();
            failed += report.failed;
            total += report.total;

            for r in &report.results {
                if r.success {
                    let mark = if color {
                        "↩".with(Color::AnsiValue(80)).bold().to_string()
                    } else {
                        "↩".to_string()
                    };
                    println!("{mark} {:<20} ({} ms)", r.namespace, r.duration_ms);
                } else {
                    let mark = if color {
                        "✗".red().bold().to_string()
                    } else {
                        "✗".to_string()
                    };
                    println!(
                        "{mark} {:<20} ({} ms) - {}",
                        r.namespace,
                        r.duration_ms,
                        r.error.as_deref().unwrap_or_else(|| session
                            .lang
                            .pick("unknown error", "bilinmeyen hata"))
                    );
                }
            }
            match session.lang {
                Lang::En => println!(
                    "Rollback summary ({} / {}): {} succeeded, {} failed (total {}).",
                    release.name, zone_name, report.succeeded, report.failed, report.total
                ),
                Lang::Tr => println!(
                    "Rollback Özeti ({} / {}): {} başarılı, {} başarısız (toplam {}).",
                    release.name, zone_name, report.succeeded, report.failed, report.total
                ),
            }
        }
    }

    ensure_no_failures(session.lang, "Rollback", "Geri alma", failed, total)
}

pub async fn cmd_uninstall(
    session: &SessionContext,
    target: Option<String>,
    release_filter: Option<String>,
) -> Result<()> {
    if !session.dry_run && !session.yes && !io::stdin().is_terminal() {
        anyhow::bail!(
            "{}",
            session.lang.pick(
                "Uninstall needs confirmation, and there is no terminal to ask in. Pass '--yes' to uninstall without asking.",
                "Kaldırma işlemi onay istiyor, ama sorulacak bir terminal yok. Sormadan kaldırmak için '--yes' ekleyin.",
            )
        );
    }

    let cfg = load_config(&session.config, session.lang)?;
    let releases = select_releases(session, &cfg, release_filter.as_deref())?;
    let defaults = effective_defaults(&cfg, session.context.as_deref());
    let color = use_color();
    let mut failed = 0;
    let mut total = 0;

    for release in releases {
        let resolved = resolve_zones(
            &cfg,
            Some(&release.target),
            target.as_deref(),
            session.context.as_deref(),
        )
        .await?;

        for (zone_name, namespaces) in resolved {
            if namespaces.is_empty() {
                continue;
            }

            if !confirm_mutation(
                session,
                "uninstall",
                "kaldırma (uninstall)",
                &release.name,
                &zone_name,
                &namespaces,
                defaults.context.as_deref(),
            )? {
                continue;
            }

            let spinner = Spinner::start(match session.lang {
                Lang::En => format!(
                    "Uninstalling '{}' across {} namespace(s) in '{}'...",
                    release.name,
                    namespaces.len(),
                    zone_name
                ),
                Lang::Tr => format!(
                    "'{}' bölgesinde {} namespace için '{}' kaldırılıyor...",
                    zone_name,
                    namespaces.len(),
                    release.name
                ),
            });

            let report =
                kelp_core::runner::uninstall_bulk(release, &namespaces, &defaults, session.dry_run)
                    .await?;
            spinner.finish();
            failed += report.failed;
            total += report.total;

            for r in &report.results {
                if r.success {
                    let mark = if color {
                        "✓".with(Color::AnsiValue(77)).bold().to_string()
                    } else {
                        "✓".to_string()
                    };
                    println!("{mark} {:<20} ({} ms)", r.namespace, r.duration_ms);
                } else {
                    let mark = if color {
                        "✗".red().bold().to_string()
                    } else {
                        "✗".to_string()
                    };
                    println!(
                        "{mark} {:<20} ({} ms) - {}",
                        r.namespace,
                        r.duration_ms,
                        r.error.as_deref().unwrap_or_else(|| session
                            .lang
                            .pick("unknown error", "bilinmeyen hata"))
                    );
                }
            }
            match session.lang {
                Lang::En => println!(
                    "Uninstall summary ({} / {}): {} succeeded, {} failed (total {}).",
                    release.name, zone_name, report.succeeded, report.failed, report.total
                ),
                Lang::Tr => println!(
                    "Kaldırma Özeti ({} / {}): {} başarılı, {} başarısız (toplam {}).",
                    release.name, zone_name, report.succeeded, report.failed, report.total
                ),
            }
        }
    }

    ensure_no_failures(session.lang, "Uninstall", "Kaldırma", failed, total)
}

fn load_manifest_documents(path: &Path) -> Result<Vec<Value>> {
    if path.is_dir() {
        let mut files: Vec<PathBuf> = fs::read_dir(path)
            .with_context(|| format!("Failed to read directory '{}'", path.display()))?
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| {
                p.is_file()
                    && matches!(
                        p.extension().and_then(|ext| ext.to_str()),
                        Some("yaml" | "yml")
                    )
            })
            .collect();
        files.sort();

        let mut docs = Vec::new();
        for file in files {
            let content = fs::read_to_string(&file)
                .with_context(|| format!("Failed to read file '{}'", file.display()))?;
            docs.extend(
                yaml::parse_documents(&content)
                    .with_context(|| format!("Failed to parse YAML in '{}'", file.display()))?,
            );
        }
        Ok(docs)
    } else {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read file '{}'", path.display()))?;
        yaml::parse_documents(&content)
            .with_context(|| format!("Failed to parse YAML in '{}'", path.display()))
    }
}

fn lookup_str<'a>(doc: &'a Value, path: &str) -> Option<&'a str> {
    let mut current = doc;
    for segment in path.split('.') {
        current = current.get(segment)?;
    }
    current.as_str()
}

fn matches_doc(doc: &Value, matcher: &BTreeMap<String, String>) -> bool {
    for (key, expected) in matcher {
        let matched = if key.contains('.') {
            lookup_str(doc, key) == Some(expected.as_str())
        } else if let Some(val) = lookup_str(doc, key) {
            val == expected.as_str()
        } else if key == "name" {
            lookup_str(doc, "metadata.name") == Some(expected.as_str())
        } else {
            false
        };

        if !matched {
            return false;
        }
    }
    true
}

fn build_patch_from_set(set_map: &BTreeMap<String, Value>) -> Value {
    let mut root = Value::Mapping(serde_yaml::Mapping::new());
    for (key, val) in set_map {
        let mut current = val.clone();
        for segment in key.split('.').rev() {
            let mut map = serde_yaml::Mapping::new();
            map.insert(Value::String(segment.to_string()), current);
            current = Value::Mapping(map);
        }
        deep_merge(&mut root, current);
    }
    root
}

/// A patched manifest, and the labels that the matching patches add to it.
struct PatchedDoc {
    namespace: String,
    doc: Value,
    labels: BTreeMap<String, String>,
}

fn apply_patches(
    base_doc: &Value,
    zone_name: &str,
    namespace: &str,
    cfg: &KelpConfig,
    extra_patch: Option<&Value>,
) -> PatchedDoc {
    let mut doc = base_doc.clone();
    if let Some(patch_val) = extra_patch {
        deep_merge(&mut doc, patch_val.clone());
    }

    let mut labels = BTreeMap::new();
    for patch_entry in &cfg.patches {
        if !patch_entry.target.iter().any(|t| t == zone_name) {
            continue;
        }
        if let Some(matcher) = &patch_entry.matcher
            && !matches_doc(&doc, matcher)
        {
            continue;
        }
        if let Some(set_map) = &patch_entry.set {
            deep_merge(&mut doc, build_patch_from_set(set_map));
        }
        labels.extend(patch_entry.common_labels.clone().unwrap_or_default());
    }

    PatchedDoc {
        namespace: namespace.to_string(),
        doc,
        labels,
    }
}

async fn render_helm_template(
    release: &ReleaseEntry,
    namespace: &str,
    context: Option<&str>,
    override_cfg: Option<&ReleaseOverride>,
) -> Result<Vec<Value>> {
    let mut cmd = Command::new("helm");
    cmd.args([
        "template",
        &release.name,
        &release.chart,
        "--namespace",
        namespace,
    ]);

    if let Some(ctx) = context {
        cmd.args(["--kube-context", ctx]);
    }

    let version = override_cfg
        .and_then(|o| o.version.as_deref())
        .or(release.version.as_deref());
    if let Some(v) = version {
        cmd.args(["--version", v]);
    }

    if let Some(val_file) = &release.values {
        cmd.args(["-f", val_file]);
    }
    if let Some(ovr_val_file) = override_cfg.and_then(|o| o.values.as_deref()) {
        cmd.args(["-f", ovr_val_file]);
    }
    if let Some(ovr) = override_cfg {
        for (k, v) in &ovr.set {
            cmd.args(["--set", &format!("{k}={v}")]);
        }
    }

    let output = cmd
        .output()
        .await
        .context("Failed to execute 'helm'. Make sure Helm is installed and on your PATH.")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(
            "helm template failed ({} / {}): {}",
            release.name,
            namespace,
            stderr.trim()
        );
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    yaml::parse_documents(&stdout).context("Failed to parse helm template YAML output")
}

pub async fn cmd_build(session: &SessionContext, args: BuildArgs) -> Result<()> {
    let cfg = load_config(&session.config, session.lang)?;

    let extra_patch: Option<Value> = match args.patch {
        Some(ref patch_path) => {
            let content = fs::read_to_string(patch_path)
                .with_context(|| format!("Failed to read patch file '{}'", patch_path.display()))?;
            let val: Value =
                serde_yaml::from_str(&yaml::normalize(&content)).with_context(|| {
                    format!("Failed to parse patch YAML '{}'", patch_path.display())
                })?;
            Some(val)
        }
        None => None,
    };

    let mut patched: Vec<PatchedDoc> = Vec::new();

    if let Some(ref base_path) = args.base {
        let base_docs = load_manifest_documents(base_path)?;
        let targets = resolve_zone_namespace_pairs(
            &cfg,
            None,
            args.target.as_deref(),
            session.context.as_deref(),
        )
        .await?;

        for (zone_name, ns) in targets {
            patched.extend(
                base_docs
                    .iter()
                    .map(|doc| apply_patches(doc, &zone_name, &ns, &cfg, extra_patch.as_ref())),
            );
        }
    } else {
        if cfg.releases.is_empty() {
            match session.lang {
                Lang::En => anyhow::bail!(
                    "No manifest source found. Specify '--base <file|dir>' or define releases in '{}'.",
                    session.config.display()
                ),
                Lang::Tr => anyhow::bail!(
                    "Manifest kaynağı bulunamadı. '--base <dosya|dizin>' belirtin veya '{}' içinde release tanımlayın.",
                    session.config.display()
                ),
            }
        }

        let effective_ctx = session
            .context
            .as_deref()
            .or(cfg.defaults.context.as_deref());

        for release in select_releases(session, &cfg, None)? {
            let targets = resolve_zone_namespace_pairs(
                &cfg,
                Some(&release.target),
                args.target.as_deref(),
                session.context.as_deref(),
            )
            .await?;
            for (zone_name, ns) in targets {
                let ovr = release.overrides.get(&zone_name);
                let docs = render_helm_template(release, &ns, effective_ctx, ovr).await?;
                patched
                    .extend(docs.iter().map(|doc| {
                        apply_patches(doc, &zone_name, &ns, &cfg, extra_patch.as_ref())
                    }));
            }
        }
    }

    // References are followed across releases, so collect every name before changing any
    let mut renamed: BTreeMap<String, BTreeSet<(String, String)>> = BTreeMap::new();
    for item in &patched {
        renamed
            .entry(item.namespace.clone())
            .or_default()
            .extend(renamable_object(&item.doc));
    }
    let mut rendered_docs = Vec::with_capacity(patched.len());
    for mut item in patched {
        let tx = Transformers {
            name_prefix: args.name_prefix.clone(),
            name_suffix: args.name_suffix.clone(),
            common_labels: (!item.labels.is_empty()).then_some(item.labels),
            common_annotations: None,
        };
        apply_transformers(
            &mut item.doc,
            &item.namespace,
            &renamed[&item.namespace],
            &tx,
        )?;
        rendered_docs.push(yaml::to_string(&item.doc)?.trim_end().to_string());
    }

    if rendered_docs.is_empty() {
        println!(
            "{}",
            session.lang.pick(
                "No YAML manifests to render.",
                "Üretilecek YAML manifesti bulunamadı."
            )
        );
        return Ok(());
    }

    let final_yaml = format!("{}\n", rendered_docs.join("\n---\n"));
    if let Some(out_path) = args.output {
        fs::write(&out_path, &final_yaml)
            .with_context(|| format!("Failed to write output file '{}'", out_path.display()))?;
        match session.lang {
            Lang::En => println!(
                "Done: wrote {} manifest(s) to '{}'.",
                rendered_docs.len(),
                out_path.display()
            ),
            Lang::Tr => println!(
                "Başarılı: {} manifest '{}' dosyasına yazıldı.",
                rendered_docs.len(),
                out_path.display()
            ),
        }
    } else {
        print!("{final_yaml}");
    }

    Ok(())
}

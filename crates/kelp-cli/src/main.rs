use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use kelp_core::config::{Defaults, KelpConfig, ReleaseEntry, ReleaseOverride};
use kelp_core::habitat::{resolve_zone_namespace_pairs, resolve_zones};
use kelp_core::overlay::{Transformers, apply_transformers, deep_merge};
use kelp_core::status::ReleaseStatus;
use serde::Deserialize;
use serde_yaml::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[derive(Parser)]
#[command(
    name = "kelp",
    version,
    about = "Many namespaces. One command. Bulk Kubernetes namespace management built on Helm"
)]
struct Cli {
    #[arg(short = 'f', long, global = true, default_value = "kelp.yaml")]
    config: PathBuf,

    #[arg(short = 'c', long, global = true)]
    context: Option<String>,

    #[arg(long, global = true)]
    dry_run: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Cluster içindeki namespace ve Helm release'leri tarayıp kelp.yaml oluştur
    Init {
        #[arg(long)]
        include_system: bool,
        #[arg(long)]
        force: bool,
    },
    /// Hedef habitat bölgelerindeki Helm release'leri toplu güncelle
    Upgrade {
        /// Belirli bir habitat bölgesini filtrele
        #[arg(short, long)]
        target: Option<String>,
    },
    /// Habitat bölgelerindeki Helm release durumlarını tablo olarak listele
    Status {
        /// Belirli bir habitat bölgesini filtrele
        #[arg(short, long)]
        target: Option<String>,
    },
    /// Mevcut canlı Helm manifestleri ile yeni sürüm arasındaki farkı göster
    Diff {
        /// Belirli bir habitat bölgesini filtrele
        #[arg(short, long)]
        target: Option<String>,
        /// Belirli bir release adını filtrele
        #[arg(short, long)]
        release: Option<String>,
        /// Değişen satırların etrafında gösterilecek bağlam satırı sayısı
        #[arg(long, default_value_t = 3)]
        context_lines: usize,
    },
    /// Hedef habitat bölgelerindeki Helm release'leri önceki bir revizyona geri al
    Rollback {
        /// Belirli bir habitat bölgesini filtrele
        #[arg(short, long)]
        target: Option<String>,
        /// Belirli bir release adını filtrele
        #[arg(short, long)]
        release: Option<String>,
        /// Hedef Helm revizyon numarası (belirtilmezse bir önceki revizyon)
        #[arg(long)]
        revision: Option<u32>,
    },
    /// Overlay (deep_merge + transformers) uygulayarak hedef namespace'ler için YAML üret
    Build {
        /// Temel manifest dosyası veya dizini (belirtilmezse release'ler helm template ile üretilir)
        #[arg(short, long)]
        base: Option<PathBuf>,
        /// deep_merge ile birleştirilecek ek overlay YAML dosyası
        #[arg(short, long)]
        patch: Option<PathBuf>,
        /// Belirli bir habitat bölgesini filtrele
        #[arg(short, long)]
        target: Option<String>,
        /// Kaynak adlarına eklenecek önek
        #[arg(long)]
        name_prefix: Option<String>,
        /// Kaynak adlarına eklenecek sonek
        #[arg(long)]
        name_suffix: Option<String>,
        /// Çıktı dosyası (belirtilmezse stdout'a yazılır)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

fn load_config(path: &Path) -> Result<KelpConfig> {
    let content = fs::read_to_string(path).with_context(|| {
        format!(
            "'{}' okunamadı. Önce 'kelp init' çalıştırın.",
            path.display()
        )
    })?;
    let cfg: KelpConfig = serde_yaml::from_str(&content)
        .with_context(|| format!("'{}' geçerli bir KelpConfig YAML değil", path.display()))?;
    Ok(cfg)
}

fn effective_defaults(cfg: &KelpConfig, cli_context: Option<&str>) -> Defaults {
    let mut defaults = cfg.defaults.clone();
    if let Some(ctx) = cli_context {
        defaults.context = Some(ctx.to_string());
    }
    defaults
}

fn print_status_table(statuses: &[ReleaseStatus]) {
    if statuses.is_empty() {
        println!("Eşleşen Helm release bulunamadı.");
        return;
    }

    let headers = [
        "ZONE",
        "NAMESPACE",
        "RELEASE",
        "CHART",
        "REVISION",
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
        widths[5] = widths[5].max(s.status.len());
        widths[6] = widths[6].max(s.app_version.len());
    }

    println!(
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

    let sep: Vec<String> = widths.iter().map(|w| "-".repeat(*w)).collect();
    println!(
        "{}  {}  {}  {}  {}  {}  {}",
        sep[0], sep[1], sep[2], sep[3], sep[4], sep[5], sep[6]
    );

    for s in statuses {
        println!(
            "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {:<w4$}  {:<w5$}  {:<w6$}",
            s.zone,
            s.namespace,
            s.release,
            s.chart,
            s.revision,
            s.status,
            s.app_version,
            w0 = widths[0],
            w1 = widths[1],
            w2 = widths[2],
            w3 = widths[3],
            w4 = widths[4],
            w5 = widths[5],
            w6 = widths[6],
        );
    }
}

fn parse_yaml_documents(content: &str) -> Result<Vec<Value>> {
    let mut docs = Vec::new();
    for document in serde_yaml::Deserializer::from_str(content) {
        let value = Value::deserialize(document)?;
        if !value.is_null() {
            docs.push(value);
        }
    }
    Ok(docs)
}

fn load_manifest_documents(path: &Path) -> Result<Vec<Value>> {
    if path.is_dir() {
        let mut files: Vec<PathBuf> = fs::read_dir(path)
            .with_context(|| format!("'{}' dizini okunamadı", path.display()))?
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
                .with_context(|| format!("'{}' dosyası okunamadı", file.display()))?;
            docs.extend(
                parse_yaml_documents(&content)
                    .with_context(|| format!("'{}' YAML ayrıştırılamadı", file.display()))?,
            );
        }
        Ok(docs)
    } else {
        let content = fs::read_to_string(path)
            .with_context(|| format!("'{}' dosyası okunamadı", path.display()))?;
        parse_yaml_documents(&content)
            .with_context(|| format!("'{}' YAML ayrıştırılamadı", path.display()))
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

struct OverlayOptions<'a> {
    extra_patch: Option<&'a Value>,
    name_prefix: Option<&'a str>,
    name_suffix: Option<&'a str>,
}

fn apply_overlays_for_namespace(
    docs: &[Value],
    zone_name: &str,
    namespace: &str,
    cfg: &KelpConfig,
    opts: &OverlayOptions<'_>,
    rendered: &mut Vec<String>,
) -> Result<()> {
    for base_doc in docs {
        let mut doc = base_doc.clone();

        if let Some(patch_val) = opts.extra_patch {
            deep_merge(&mut doc, patch_val.clone());
        }

        let mut merged_labels: BTreeMap<String, String> = BTreeMap::new();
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
                let patch_val = build_patch_from_set(set_map);
                deep_merge(&mut doc, patch_val);
            }
            if let Some(labels) = &patch_entry.common_labels {
                for (k, v) in labels {
                    merged_labels.insert(k.clone(), v.clone());
                }
            }
        }

        let tx = Transformers {
            name_prefix: opts.name_prefix.map(str::to_string),
            name_suffix: opts.name_suffix.map(str::to_string),
            common_labels: if merged_labels.is_empty() {
                None
            } else {
                Some(merged_labels)
            },
            common_annotations: None,
        };

        apply_transformers(&mut doc, namespace, &tx)?;

        let yaml = serde_yaml::to_string(&doc)?;
        rendered.push(yaml.trim_end().to_string());
    }

    Ok(())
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
        .context("'helm' komutu çalıştırılamadı. PATH üzerinde kurulu olduğundan emin olun.")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(
            "Helm template hatası ({} / {}): {}",
            release.name,
            namespace,
            stderr.trim()
        );
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_yaml_documents(&stdout).context("Helm template YAML çıktısı ayrıştırılamadı")
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Init {
            include_system,
            force,
        } => {
            if cli.config.exists() && !force {
                anyhow::bail!(
                    "'{}' zaten mevcut. Üzerine yazmak için '--force' bayrağını kullanın.",
                    cli.config.display()
                );
            }

            println!("Cluster taranıyor (namespace ve Helm release'ler)...");
            let cfg = kelp_core::discovery::discover_cluster(cli.context, include_system).await?;
            let yaml = serde_yaml::to_string(&cfg)?;
            fs::write(&cli.config, yaml)?;
            println!(
                "Başarılı: {} habitat bölgesi ve {} release '{}' dosyasına yazıldı.",
                cfg.habitat.len(),
                cfg.releases.len(),
                cli.config.display()
            );
        }
        Commands::Upgrade { target } => {
            let cfg = load_config(&cli.config)?;
            let defaults = effective_defaults(&cfg, cli.context.as_deref());

            for release in &cfg.releases {
                let resolved = resolve_zones(
                    &cfg,
                    Some(&release.target),
                    target.as_deref(),
                    cli.context.as_deref(),
                )
                .await?;

                for (zone_name, namespaces) in resolved {
                    if namespaces.is_empty() {
                        continue;
                    }

                    let ovr = release.overrides.get(&zone_name);
                    let report = kelp_core::runner::upgrade_bulk(
                        release,
                        &namespaces,
                        &defaults,
                        ovr,
                        cli.dry_run,
                    )
                    .await?;

                    for r in &report.results {
                        if r.success {
                            println!("✓ {:<20} ({} ms)", r.namespace, r.duration_ms);
                        } else {
                            println!(
                                "✗ {:<20} ({} ms) - {}",
                                r.namespace,
                                r.duration_ms,
                                r.error.as_deref().unwrap_or("bilinmeyen hata")
                            );
                        }
                    }
                    println!(
                        "Özet ({} / {}): {} başarılı, {} başarısız (toplam {}).",
                        release.name, zone_name, report.succeeded, report.failed, report.total
                    );
                }
            }
        }
        Commands::Status { target } => {
            let cfg = load_config(&cli.config)?;
            let statuses =
                kelp_core::status::get_status(&cfg, target.as_deref(), cli.context.as_deref())
                    .await?;
            print_status_table(&statuses);
        }
        Commands::Diff {
            target,
            release: release_filter,
            context_lines,
        } => {
            let cfg = load_config(&cli.config)?;
            let defaults = effective_defaults(&cfg, cli.context.as_deref());
            let mut any_diff = false;

            for release in &cfg.releases {
                if let Some(ref filter) = release_filter
                    && filter != &release.name
                {
                    continue;
                }

                let resolved = resolve_zones(
                    &cfg,
                    Some(&release.target),
                    target.as_deref(),
                    cli.context.as_deref(),
                )
                .await?;

                for (zone_name, namespaces) in resolved {
                    if namespaces.is_empty() {
                        continue;
                    }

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

                    for item in results {
                        if let Some(err) = item.error {
                            println!(
                                "✗ {} / {} ({}) - {}",
                                item.zone, item.namespace, item.release, err
                            );
                        } else if let Some(diff_text) = item.diff {
                            any_diff = true;
                            let tag = if item.is_new { "YENİ" } else { "DEĞİŞTİ" };
                            println!(
                                "==> [{}] {} / {} ({})",
                                tag, item.zone, item.namespace, item.release
                            );
                            print!("{diff_text}");
                        } else {
                            println!(
                                "= {} / {} ({}): değişiklik yok",
                                item.zone, item.namespace, item.release
                            );
                        }
                    }
                }
            }

            if !any_diff {
                println!("Tüm hedef release'ler güncel.");
            }
        }
        Commands::Rollback {
            target,
            release: release_filter,
            revision,
        } => {
            let cfg = load_config(&cli.config)?;
            let defaults = effective_defaults(&cfg, cli.context.as_deref());

            for release in &cfg.releases {
                if let Some(ref filter) = release_filter
                    && filter != &release.name
                {
                    continue;
                }

                let resolved = resolve_zones(
                    &cfg,
                    Some(&release.target),
                    target.as_deref(),
                    cli.context.as_deref(),
                )
                .await?;

                for (zone_name, namespaces) in resolved {
                    if namespaces.is_empty() {
                        continue;
                    }

                    let report = kelp_core::runner::rollback_bulk(
                        release,
                        &namespaces,
                        &defaults,
                        revision,
                        cli.dry_run,
                    )
                    .await?;

                    for r in &report.results {
                        if r.success {
                            println!("↩ {:<20} ({} ms)", r.namespace, r.duration_ms);
                        } else {
                            println!(
                                "✗ {:<20} ({} ms) - {}",
                                r.namespace,
                                r.duration_ms,
                                r.error.as_deref().unwrap_or("bilinmeyen hata")
                            );
                        }
                    }
                    println!(
                        "Rollback Özeti ({} / {}): {} başarılı, {} başarısız (toplam {}).",
                        release.name, zone_name, report.succeeded, report.failed, report.total
                    );
                }
            }
        }
        Commands::Build {
            base,
            patch,
            target,
            name_prefix,
            name_suffix,
            output,
        } => {
            let cfg = load_config(&cli.config)?;

            let extra_patch: Option<Value> = match patch {
                Some(ref patch_path) => {
                    let content = fs::read_to_string(patch_path).with_context(|| {
                        format!("Patch dosyası okunamadı: '{}'", patch_path.display())
                    })?;
                    let val: Value = serde_yaml::from_str(&content).with_context(|| {
                        format!("Patch YAML ayrıştırılamadı: '{}'", patch_path.display())
                    })?;
                    Some(val)
                }
                None => None,
            };

            let overlay_opts = OverlayOptions {
                extra_patch: extra_patch.as_ref(),
                name_prefix: name_prefix.as_deref(),
                name_suffix: name_suffix.as_deref(),
            };

            let mut rendered_docs = Vec::new();

            if let Some(ref base_path) = base {
                let base_docs = load_manifest_documents(base_path)?;
                let targets = resolve_zone_namespace_pairs(
                    &cfg,
                    None,
                    target.as_deref(),
                    cli.context.as_deref(),
                )
                .await?;

                for (zone_name, ns) in targets {
                    apply_overlays_for_namespace(
                        &base_docs,
                        &zone_name,
                        &ns,
                        &cfg,
                        &overlay_opts,
                        &mut rendered_docs,
                    )?;
                }
            } else {
                if cfg.releases.is_empty() {
                    anyhow::bail!(
                        "Manifest kaynağı bulunamadı. '--base <dosya|dizin>' belirtin veya '{}' içinde release tanımlayın.",
                        cli.config.display()
                    );
                }

                let effective_ctx = cli.context.as_deref().or(cfg.defaults.context.as_deref());

                for release in &cfg.releases {
                    let targets = resolve_zone_namespace_pairs(
                        &cfg,
                        Some(&release.target),
                        target.as_deref(),
                        cli.context.as_deref(),
                    )
                    .await?;
                    for (zone_name, ns) in targets {
                        let ovr = release.overrides.get(&zone_name);
                        let docs = render_helm_template(release, &ns, effective_ctx, ovr).await?;
                        apply_overlays_for_namespace(
                            &docs,
                            &zone_name,
                            &ns,
                            &cfg,
                            &overlay_opts,
                            &mut rendered_docs,
                        )?;
                    }
                }
            }

            if rendered_docs.is_empty() {
                println!("Üretilecek YAML manifesti bulunamadı.");
                return Ok(());
            }

            let final_yaml = format!("{}\n", rendered_docs.join("\n---\n"));
            if let Some(out_path) = output {
                fs::write(&out_path, &final_yaml).with_context(|| {
                    format!("Çıktı dosyası yazılamadı: '{}'", out_path.display())
                })?;
                println!(
                    "Başarılı: {} manifest '{}' dosyasına yazıldı.",
                    rendered_docs.len(),
                    out_path.display()
                );
            } else {
                print!("{final_yaml}");
            }
        }
    }

    Ok(())
}

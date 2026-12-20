use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use kelp_core::config::KelpConfig;
use std::fs;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "kelp",
    version,
    about = "Many namespaces. One command. Bulk Kubernetes namespace management built on Helm"
)]
struct Cli {
    #[arg(short = 'f', long, default_value = "kelp.yaml")]
    config: PathBuf,

    #[arg(short = 'c', long)]
    context: Option<String>,

    #[arg(long)]
    dry_run: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Init {
        #[arg(long)]
        include_system: bool,
        #[arg(long)]
        force: bool,
    },
    Upgrade {
        #[arg(short, long)]
        target: Option<String>,
    },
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
            let content = fs::read_to_string(&cli.config)
                .with_context(|| format!("'{}' okunamadı. Önce 'kelp init' çalıştırın.", cli.config.display()))?;
            let cfg: KelpConfig = serde_yaml::from_str(&content)?;

            for release in &cfg.releases {
                let mut namespaces = Vec::new();
                for zone_name in &release.target {
                    if let Some(ref filter) = target {
                        if filter != zone_name {
                            continue;
                        }
                    }
                    if let Some(zone) = cfg.habitat.get(zone_name) {
                        if let Some(names) = &zone.names {
                            namespaces.extend(names.iter().cloned());
                        }
                    }
                }

                if namespaces.is_empty() {
                    continue;
                }

                let ovr = target.as_deref().and_then(|t| release.overrides.get(t));
                let report = kelp_core::runner::upgrade_bulk(
                    release,
                    &namespaces,
                    &cfg.defaults,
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
                    "Özet ({}): {} başarılı, {} başarısız (toplam {}).",
                    release.name, report.succeeded, report.failed, report.total
                );
            }
        }
    }

    Ok(())
}

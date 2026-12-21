mod commands;
mod repl;

use anyhow::Result;
use clap::{Parser, Subcommand};
use commands::{
    BuildArgs, SessionContext, cmd_build, cmd_diff, cmd_init, cmd_rollback, cmd_status, cmd_upgrade,
};
use std::path::PathBuf;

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
    command: Option<Commands>,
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

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let session = SessionContext {
        config: cli.config,
        context: cli.context,
        dry_run: cli.dry_run,
    };

    match cli.command {
        None => repl::run_interactive(session).await?,
        Some(Commands::Init {
            include_system,
            force,
        }) => cmd_init(&session, include_system, force).await?,
        Some(Commands::Upgrade { target }) => cmd_upgrade(&session, target).await?,
        Some(Commands::Status { target }) => cmd_status(&session, target).await?,
        Some(Commands::Diff {
            target,
            release,
            context_lines,
        }) => cmd_diff(&session, target, release, context_lines).await?,
        Some(Commands::Rollback {
            target,
            release,
            revision,
        }) => cmd_rollback(&session, target, release, revision).await?,
        Some(Commands::Build {
            base,
            patch,
            target,
            name_prefix,
            name_suffix,
            output,
        }) => {
            cmd_build(
                &session,
                BuildArgs {
                    base,
                    patch,
                    target,
                    name_prefix,
                    name_suffix,
                    output,
                },
            )
            .await?
        }
    }

    Ok(())
}

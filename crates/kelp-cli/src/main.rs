mod commands;
mod repl;

use anyhow::Result;
use clap::{Parser, Subcommand};
use commands::{
    BuildArgs, Lang, SessionContext, cmd_build, cmd_diff, cmd_init, cmd_rollback, cmd_status,
    cmd_upgrade,
};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "kelp",
    version,
    about = "Many namespaces. One command. Bulk Kubernetes namespace management built on Helm"
)]
struct Cli {
    /// Path to kelp.yaml configuration file
    #[arg(short = 'f', long, global = true, default_value = "kelp.yaml")]
    config: PathBuf,

    /// Kubernetes kubeconfig context override
    #[arg(short = 'c', long, global = true)]
    context: Option<String>,

    /// Simulate changes without applying them to the cluster
    #[arg(long, global = true)]
    dry_run: bool,

    /// Interface language (en default, tr supported)
    #[arg(long, global = true, value_enum, default_value_t = Lang::En)]
    lang: Lang,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Discover cluster namespaces and Helm releases and write kelp.yaml
    Init {
        /// Include system namespaces (kube-system, kube-public, kube-node-lease)
        #[arg(long)]
        include_system: bool,
        /// Overwrite existing kelp.yaml
        #[arg(long)]
        force: bool,
    },
    /// Upgrade Helm releases in parallel across targeted habitat zones
    Upgrade {
        /// Filter to a specific habitat zone
        #[arg(short, long)]
        target: Option<String>,
    },
    /// Show Helm release status across habitat zones as a table
    Status {
        /// Filter to a specific habitat zone
        #[arg(short, long)]
        target: Option<String>,
    },
    /// Preview unified diff between live Helm manifests and rendered charts
    Diff {
        /// Filter to a specific habitat zone
        #[arg(short, long)]
        target: Option<String>,
        /// Filter to a specific release name
        #[arg(short, long)]
        release: Option<String>,
        /// Number of unchanged context lines around each diff hunk
        #[arg(long, default_value_t = 3)]
        context_lines: usize,
    },
    /// Roll back Helm releases across targeted habitat zones
    Rollback {
        /// Filter to a specific habitat zone
        #[arg(short, long)]
        target: Option<String>,
        /// Filter to a specific release name
        #[arg(short, long)]
        release: Option<String>,
        /// Target Helm revision number (omit to roll back to previous revision)
        #[arg(long)]
        revision: Option<u32>,
    },
    /// Render YAML manifests using deep_merge overlays and transformers
    Build {
        /// Base manifest file or directory (if omitted, renders releases via helm template)
        #[arg(short, long)]
        base: Option<PathBuf>,
        /// Additional overlay YAML file merged via deep_merge
        #[arg(short, long)]
        patch: Option<PathBuf>,
        /// Filter to a specific habitat zone
        #[arg(short, long)]
        target: Option<String>,
        /// Prefix to prepend to resource names
        #[arg(long)]
        name_prefix: Option<String>,
        /// Suffix to append to resource names
        #[arg(long)]
        name_suffix: Option<String>,
        /// Output file path (writes to stdout if omitted)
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
        lang: cli.lang,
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

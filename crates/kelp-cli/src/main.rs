mod commands;
mod repl;

use anyhow::Result;
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use commands::{
    BuildArgs, Lang, OutputFormat, SessionContext, cmd_build, cmd_diff, cmd_history, cmd_init,
    cmd_rollback, cmd_status, cmd_uninstall, cmd_upgrade, cmd_validate,
};
use std::io;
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

    /// Skip interactive confirmation prompts for cluster mutations
    #[arg(short = 'y', long, global = true)]
    yes: bool,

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
    /// Validate kelp.yaml schema, habitat references, overrides, and values files
    Validate,
    /// Upgrade Helm releases in parallel across targeted habitat zones
    Upgrade {
        /// Filter to a specific habitat zone
        #[arg(short, long)]
        target: Option<String>,
        /// Filter to a specific release name
        #[arg(short, long)]
        release: Option<String>,
    },
    /// Show Helm release status across habitat zones
    Status {
        /// Filter to a specific habitat zone
        #[arg(short, long)]
        target: Option<String>,
        /// Output format (table, json, yaml)
        #[arg(short, long, value_enum, default_value_t = OutputFormat::Table)]
        output: OutputFormat,
    },
    /// Show Helm revision history across targeted habitat zones
    History {
        /// Filter to a specific habitat zone
        #[arg(short, long)]
        target: Option<String>,
        /// Filter to a specific release name
        #[arg(short, long)]
        release: Option<String>,
        /// Maximum revisions to show per namespace
        #[arg(long, default_value_t = 10)]
        max: usize,
        /// Output format (table, json, yaml)
        #[arg(short, long, value_enum, default_value_t = OutputFormat::Table)]
        output: OutputFormat,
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
        /// Exit with code 2 when manifest changes are detected, 1 on errors (CI/GitOps friendly)
        #[arg(long)]
        exit_code: bool,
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
    /// Uninstall Helm releases in parallel across targeted habitat zones
    Uninstall {
        /// Filter to a specific habitat zone
        #[arg(short, long)]
        target: Option<String>,
        /// Filter to a specific release name
        #[arg(short, long)]
        release: Option<String>,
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
    /// Generate shell completion scripts (bash, zsh, fish, powershell, elvish)
    Completions {
        /// Target shell
        shell: Shell,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let session = SessionContext {
        config: cli.config,
        context: cli.context,
        dry_run: cli.dry_run,
        yes: cli.yes,
        lang: cli.lang,
    };

    match cli.command {
        None => repl::run_interactive(session).await?,
        Some(Commands::Init {
            include_system,
            force,
        }) => cmd_init(&session, include_system, force).await?,
        Some(Commands::Validate) => cmd_validate(&session)?,
        Some(Commands::Upgrade { target, release }) => {
            cmd_upgrade(&session, target, release).await?
        }
        Some(Commands::Status { target, output }) => cmd_status(&session, target, output).await?,
        Some(Commands::History {
            target,
            release,
            max,
            output,
        }) => cmd_history(&session, target, release, max, output).await?,
        Some(Commands::Diff {
            target,
            release,
            context_lines,
            exit_code,
        }) => {
            let has_diff = cmd_diff(&session, target, release, context_lines).await?;
            if exit_code && has_diff {
                std::process::exit(2);
            }
        }
        Some(Commands::Rollback {
            target,
            release,
            revision,
        }) => cmd_rollback(&session, target, release, revision).await?,
        Some(Commands::Uninstall { target, release }) => {
            cmd_uninstall(&session, target, release).await?
        }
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
        Some(Commands::Completions { shell }) => {
            let mut cmd = Cli::command();
            clap_complete::generate(shell, &mut cmd, "kelp", &mut io::stdout());
        }
    }

    Ok(())
}

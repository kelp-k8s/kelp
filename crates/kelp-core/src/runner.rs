use crate::config::{Defaults, ReleaseEntry, ReleaseOverride};
use anyhow::{Context, Result};
use serde::Serialize;
use std::sync::Arc;
use std::time::Instant;
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[derive(Debug, Clone, Serialize)]
pub struct TaskResult {
    pub namespace: String,
    pub release: String,
    pub success: bool,
    pub duration_ms: u128,
    pub output: String,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ExecutionReport {
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub results: Vec<TaskResult>,
}

/// The version of the installed Helm, such as "v4.3.3". Empty if it cannot be read.
async fn helm_version() -> String {
    match Command::new("helm")
        .args(["version", "--template", "{{.Version}}"])
        .output()
        .await
    {
        Ok(out) => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        Err(_) => String::new(),
    }
}

/// Helm 4 renamed `--atomic` and deprecated the old name.
fn atomic_flag(helm_version: &str) -> &'static str {
    let major = helm_version
        .trim_start_matches('v')
        .split('.')
        .next()
        .and_then(|part| part.parse::<u32>().ok());
    if major.is_some_and(|m| m >= 4) {
        "--rollback-on-failure"
    } else {
        "--atomic"
    }
}

pub async fn upgrade_bulk(
    release: &ReleaseEntry,
    namespaces: &[String],
    defaults: &Defaults,
    override_cfg: Option<&ReleaseOverride>,
    dry_run: bool,
) -> Result<ExecutionReport> {
    let concurrency = defaults.concurrency.max(1);
    let semaphore = Arc::new(Semaphore::new(concurrency));
    let mut set = JoinSet::new();
    let atomic_flag = if defaults.atomic {
        Some(atomic_flag(&helm_version().await))
    } else {
        None
    };

    for ns in namespaces {
        let permit = semaphore
            .clone()
            .acquire_owned()
            .await
            .context("Failed to acquire semaphore permit")?;

        let ns = ns.clone();
        let release = release.clone();
        let defaults = defaults.clone();
        let override_cfg = override_cfg.cloned();

        set.spawn(async move {
            let _permit = permit;
            run_single_helm_upgrade(
                &release,
                &ns,
                &defaults,
                override_cfg.as_ref(),
                atomic_flag,
                dry_run,
            )
            .await
        });
    }

    let mut results = Vec::with_capacity(namespaces.len());
    while let Some(res) = set.join_next().await {
        match res {
            Ok(task_result) => results.push(task_result),
            Err(join_err) => results.push(TaskResult {
                namespace: "unknown".to_string(),
                release: release.name.clone(),
                success: false,
                duration_ms: 0,
                output: String::new(),
                error: Some(format!("Task panicked or was cancelled: {}", join_err)),
            }),
        }
    }

    results.sort_by(|a, b| a.namespace.cmp(&b.namespace));

    let succeeded = results.iter().filter(|r| r.success).count();
    let failed = results.len() - succeeded;

    Ok(ExecutionReport {
        total: results.len(),
        succeeded,
        failed,
        results,
    })
}

async fn run_single_helm_upgrade(
    release: &ReleaseEntry,
    namespace: &str,
    defaults: &Defaults,
    override_cfg: Option<&ReleaseOverride>,
    atomic_flag: Option<&str>,
    dry_run: bool,
) -> TaskResult {
    let start = Instant::now();
    let mut cmd = Command::new("helm");

    cmd.args([
        "upgrade",
        "--install",
        &release.name,
        &release.chart,
        "--namespace",
        namespace,
        "--create-namespace",
        "--timeout",
        &defaults.timeout,
    ]);

    if let Some(ctx) = &defaults.context {
        cmd.args(["--kube-context", ctx]);
    }
    if let Some(flag) = atomic_flag {
        cmd.arg(flag);
    }
    if dry_run {
        cmd.arg("--dry-run");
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
            cmd.args(["--set", &format!("{}={}", k, v)]);
        }
    }

    match cmd.output().await {
        Ok(out) => {
            let duration_ms = start.elapsed().as_millis();
            if out.status.success() {
                TaskResult {
                    namespace: namespace.to_string(),
                    release: release.name.clone(),
                    success: true,
                    duration_ms,
                    output: String::from_utf8_lossy(&out.stdout).trim().to_string(),
                    error: None,
                }
            } else {
                TaskResult {
                    namespace: namespace.to_string(),
                    release: release.name.clone(),
                    success: false,
                    duration_ms,
                    output: String::from_utf8_lossy(&out.stdout).trim().to_string(),
                    error: Some(String::from_utf8_lossy(&out.stderr).trim().to_string()),
                }
            }
        }
        Err(e) => TaskResult {
            namespace: namespace.to_string(),
            release: release.name.clone(),
            success: false,
            duration_ms: start.elapsed().as_millis(),
            output: String::new(),
            error: Some(format!("Failed to execute helm: {}", e)),
        },
    }
}

pub async fn rollback_bulk(
    release: &ReleaseEntry,
    namespaces: &[String],
    defaults: &Defaults,
    revision: Option<u32>,
    dry_run: bool,
) -> Result<ExecutionReport> {
    let concurrency = defaults.concurrency.max(1);
    let semaphore = Arc::new(Semaphore::new(concurrency));
    let mut set = JoinSet::new();

    for ns in namespaces {
        let permit = semaphore
            .clone()
            .acquire_owned()
            .await
            .context("Failed to acquire semaphore permit")?;

        let ns = ns.clone();
        let release = release.clone();
        let defaults = defaults.clone();

        set.spawn(async move {
            let _permit = permit;
            run_single_helm_rollback(&release, &ns, &defaults, revision, dry_run).await
        });
    }

    let mut results = Vec::with_capacity(namespaces.len());
    while let Some(res) = set.join_next().await {
        match res {
            Ok(task_result) => results.push(task_result),
            Err(join_err) => results.push(TaskResult {
                namespace: "unknown".to_string(),
                release: release.name.clone(),
                success: false,
                duration_ms: 0,
                output: String::new(),
                error: Some(format!("Task panicked or was cancelled: {}", join_err)),
            }),
        }
    }

    results.sort_by(|a, b| a.namespace.cmp(&b.namespace));

    let succeeded = results.iter().filter(|r| r.success).count();
    let failed = results.len() - succeeded;

    Ok(ExecutionReport {
        total: results.len(),
        succeeded,
        failed,
        results,
    })
}

async fn run_single_helm_rollback(
    release: &ReleaseEntry,
    namespace: &str,
    defaults: &Defaults,
    revision: Option<u32>,
    dry_run: bool,
) -> TaskResult {
    let start = Instant::now();
    let mut cmd = Command::new("helm");

    cmd.args(["rollback", &release.name]);
    if let Some(rev) = revision {
        cmd.arg(rev.to_string());
    }
    cmd.args(["--namespace", namespace, "--timeout", &defaults.timeout]);

    if let Some(ctx) = &defaults.context {
        cmd.args(["--kube-context", ctx]);
    }
    if defaults.atomic {
        cmd.arg("--wait");
    }
    if dry_run {
        cmd.arg("--dry-run");
    }

    match cmd.output().await {
        Ok(out) => {
            let duration_ms = start.elapsed().as_millis();
            if out.status.success() {
                TaskResult {
                    namespace: namespace.to_string(),
                    release: release.name.clone(),
                    success: true,
                    duration_ms,
                    output: String::from_utf8_lossy(&out.stdout).trim().to_string(),
                    error: None,
                }
            } else {
                TaskResult {
                    namespace: namespace.to_string(),
                    release: release.name.clone(),
                    success: false,
                    duration_ms,
                    output: String::from_utf8_lossy(&out.stdout).trim().to_string(),
                    error: Some(String::from_utf8_lossy(&out.stderr).trim().to_string()),
                }
            }
        }
        Err(e) => TaskResult {
            namespace: namespace.to_string(),
            release: release.name.clone(),
            success: false,
            duration_ms: start.elapsed().as_millis(),
            output: String::new(),
            error: Some(format!("Failed to execute helm: {}", e)),
        },
    }
}

pub async fn uninstall_bulk(
    release: &ReleaseEntry,
    namespaces: &[String],
    defaults: &Defaults,
    dry_run: bool,
) -> Result<ExecutionReport> {
    let concurrency = defaults.concurrency.max(1);
    let semaphore = Arc::new(Semaphore::new(concurrency));
    let mut set = JoinSet::new();

    for ns in namespaces {
        let permit = semaphore
            .clone()
            .acquire_owned()
            .await
            .context("Failed to acquire semaphore permit")?;

        let ns = ns.clone();
        let release = release.clone();
        let defaults = defaults.clone();

        set.spawn(async move {
            let _permit = permit;
            run_single_helm_uninstall(&release, &ns, &defaults, dry_run).await
        });
    }

    let mut results = Vec::with_capacity(namespaces.len());
    while let Some(res) = set.join_next().await {
        match res {
            Ok(task_result) => results.push(task_result),
            Err(join_err) => results.push(TaskResult {
                namespace: "unknown".to_string(),
                release: release.name.clone(),
                success: false,
                duration_ms: 0,
                output: String::new(),
                error: Some(format!("Task panicked or was cancelled: {}", join_err)),
            }),
        }
    }

    results.sort_by(|a, b| a.namespace.cmp(&b.namespace));

    let succeeded = results.iter().filter(|r| r.success).count();
    let failed = results.len() - succeeded;

    Ok(ExecutionReport {
        total: results.len(),
        succeeded,
        failed,
        results,
    })
}

async fn run_single_helm_uninstall(
    release: &ReleaseEntry,
    namespace: &str,
    defaults: &Defaults,
    dry_run: bool,
) -> TaskResult {
    let start = Instant::now();
    let mut cmd = Command::new("helm");

    cmd.args([
        "uninstall",
        &release.name,
        "--namespace",
        namespace,
        "--timeout",
        &defaults.timeout,
    ]);

    if let Some(ctx) = &defaults.context {
        cmd.args(["--kube-context", ctx]);
    }
    if defaults.atomic {
        cmd.arg("--wait");
    }
    if dry_run {
        cmd.arg("--dry-run");
    }

    match cmd.output().await {
        Ok(out) => {
            let duration_ms = start.elapsed().as_millis();
            if out.status.success() {
                TaskResult {
                    namespace: namespace.to_string(),
                    release: release.name.clone(),
                    success: true,
                    duration_ms,
                    output: String::from_utf8_lossy(&out.stdout).trim().to_string(),
                    error: None,
                }
            } else {
                TaskResult {
                    namespace: namespace.to_string(),
                    release: release.name.clone(),
                    success: false,
                    duration_ms,
                    output: String::from_utf8_lossy(&out.stdout).trim().to_string(),
                    error: Some(String::from_utf8_lossy(&out.stderr).trim().to_string()),
                }
            }
        }
        Err(e) => TaskResult {
            namespace: namespace.to_string(),
            release: release.name.clone(),
            success: false,
            duration_ms: start.elapsed().as_millis(),
            output: String::new(),
            error: Some(format!("Failed to execute helm: {}", e)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_atomic_flag_for_the_installed_helm() {
        assert_eq!(atomic_flag("v4.3.3"), "--rollback-on-failure");
        assert_eq!(atomic_flag("v3.19.0"), "--atomic");
        assert_eq!(atomic_flag(""), "--atomic");
    }
}

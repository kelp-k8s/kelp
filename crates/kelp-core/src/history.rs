use crate::config::{Defaults, ReleaseEntry};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[derive(Debug, Deserialize)]
struct HelmHistoryRecord {
    revision: u64,
    #[serde(default)]
    updated: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    chart: String,
    #[serde(default)]
    app_version: String,
    #[serde(default)]
    description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseHistoryEntry {
    pub zone: String,
    pub namespace: String,
    pub release: String,
    pub revision: u64,
    pub updated: String,
    pub status: String,
    pub chart: String,
    pub app_version: String,
    pub description: String,
}

fn parse_history_json(
    raw: &str,
    zone: &str,
    namespace: &str,
    release: &str,
) -> Result<Vec<ReleaseHistoryEntry>> {
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let records: Vec<HelmHistoryRecord> =
        serde_json::from_str(raw).context("Failed to parse Helm history JSON output")?;
    Ok(records
        .into_iter()
        .map(|r| ReleaseHistoryEntry {
            zone: zone.to_string(),
            namespace: namespace.to_string(),
            release: release.to_string(),
            revision: r.revision,
            updated: r.updated,
            status: r.status,
            chart: r.chart,
            app_version: r.app_version,
            description: r.description,
        })
        .collect())
}

async fn fetch_single_history(
    release_name: &str,
    zone: &str,
    namespace: &str,
    context: Option<&str>,
    max_revisions: usize,
) -> Result<Vec<ReleaseHistoryEntry>> {
    let mut cmd = Command::new("helm");
    let max_str = max_revisions.max(1).to_string();
    cmd.args([
        "history",
        release_name,
        "--namespace",
        namespace,
        "--max",
        &max_str,
        "--output",
        "json",
    ]);

    if let Some(ctx) = context {
        cmd.args(["--kube-context", ctx]);
    }

    let output = cmd
        .output()
        .await
        .context("Failed to execute 'helm'. Make sure Helm is installed and on your PATH.")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.to_lowercase().contains("not found") {
            return Ok(Vec::new());
        }
        anyhow::bail!(
            "helm history failed ({release_name} / {namespace}): {}",
            stderr.trim()
        );
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_history_json(&stdout, zone, namespace, release_name)
}

pub async fn get_history_bulk(
    release: &ReleaseEntry,
    zone: &str,
    namespaces: &[String],
    defaults: &Defaults,
    max_revisions: usize,
) -> Result<Vec<ReleaseHistoryEntry>> {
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
        let zone = zone.to_string();
        let release_name = release.name.clone();
        let ctx = defaults.context.clone();

        set.spawn(async move {
            let _permit = permit;
            fetch_single_history(&release_name, &zone, &ns, ctx.as_deref(), max_revisions).await
        });
    }

    let mut entries = Vec::new();
    while let Some(res) = set.join_next().await {
        match res {
            Ok(Ok(mut list)) => entries.append(&mut list),
            Ok(Err(e)) => return Err(e),
            Err(join_err) => anyhow::bail!("Task panicked or was cancelled: {join_err}"),
        }
    }

    entries.sort_by(|a, b| {
        a.zone
            .cmp(&b.zone)
            .then_with(|| a.namespace.cmp(&b.namespace))
            .then_with(|| b.revision.cmp(&a.revision))
    });

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_helm_history_json() {
        let sample = r#"[
            {"revision": 1, "updated": "2026-12-20T10:00:00Z", "status": "superseded", "chart": "web-1.0.0", "app_version": "1.0", "description": "Install complete"},
            {"revision": 2, "updated": "2026-12-21T10:00:00Z", "status": "deployed", "chart": "web-1.1.0", "app_version": "1.1", "description": "Upgrade complete"}
        ]"#;
        let parsed = parse_history_json(sample, "prod", "payments", "web").unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].revision, 1);
        assert_eq!(parsed[1].status, "deployed");
        assert_eq!(parsed[1].namespace, "payments");
    }
}

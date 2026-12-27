use crate::config::{Defaults, ReleaseEntry, ReleaseOverride};
use anyhow::{Context, Result};
use serde::Serialize;
use std::process::{Output, Stdio};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[derive(Debug, Clone, Serialize)]
pub struct DiffResult {
    pub zone: String,
    pub namespace: String,
    pub release: String,
    pub is_new: bool,
    pub has_changes: bool,
    pub diff: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiffOp<'a> {
    Equal(&'a str),
    Delete(&'a str),
    Insert(&'a str),
}

pub fn compute_unified_diff(
    old_text: &str,
    new_text: &str,
    old_label: &str,
    new_label: &str,
    context_lines: usize,
) -> Option<String> {
    let old_lines: Vec<&str> = old_text.lines().collect();
    let new_lines: Vec<&str> = new_text.lines().collect();

    if old_lines == new_lines {
        return None;
    }

    let mut prefix = 0;
    let min_len = old_lines.len().min(new_lines.len());
    while prefix < min_len && old_lines[prefix] == new_lines[prefix] {
        prefix += 1;
    }

    let mut suffix = 0;
    while suffix < (old_lines.len() - prefix)
        && suffix < (new_lines.len() - prefix)
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let mid_old = &old_lines[prefix..old_lines.len() - suffix];
    let mid_new = &new_lines[prefix..new_lines.len() - suffix];

    let mut ops: Vec<DiffOp<'_>> = Vec::with_capacity(old_lines.len() + new_lines.len());
    for line in &old_lines[..prefix] {
        ops.push(DiffOp::Equal(line));
    }

    // Fall back to direct delete+insert if the differing middle block is huge.
    const MAX_LCS_CELLS: usize = 2_000_000;
    if mid_old.len().saturating_mul(mid_new.len()) <= MAX_LCS_CELLS {
        let m = mid_old.len();
        let n = mid_new.len();
        let mut dp = vec![vec![0u32; n + 1]; m + 1];
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                if mid_old[i] == mid_new[j] {
                    dp[i][j] = dp[i + 1][j + 1] + 1;
                } else {
                    dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
                }
            }
        }

        let (mut i, mut j) = (0, 0);
        while i < m && j < n {
            if mid_old[i] == mid_new[j] {
                ops.push(DiffOp::Equal(mid_old[i]));
                i += 1;
                j += 1;
            } else if dp[i + 1][j] >= dp[i][j + 1] {
                ops.push(DiffOp::Delete(mid_old[i]));
                i += 1;
            } else {
                ops.push(DiffOp::Insert(mid_new[j]));
                j += 1;
            }
        }
        while i < m {
            ops.push(DiffOp::Delete(mid_old[i]));
            i += 1;
        }
        while j < n {
            ops.push(DiffOp::Insert(mid_new[j]));
            j += 1;
        }
    } else {
        for line in mid_old {
            ops.push(DiffOp::Delete(line));
        }
        for line in mid_new {
            ops.push(DiffOp::Insert(line));
        }
    }

    for line in &old_lines[old_lines.len() - suffix..] {
        ops.push(DiffOp::Equal(line));
    }

    let change_indices: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter_map(|(idx, op)| (!matches!(op, DiffOp::Equal(_))).then_some(idx))
        .collect();

    if change_indices.is_empty() {
        return None;
    }

    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for idx in change_indices {
        let start = idx.saturating_sub(context_lines);
        let end = (idx + context_lines + 1).min(ops.len());
        if let Some(last) = ranges.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
            continue;
        }
        ranges.push((start, end));
    }

    let mut out = String::new();
    out.push_str(&format!("--- {old_label}\n"));
    out.push_str(&format!("+++ {new_label}\n"));

    for (start, end) in ranges {
        let old_start = ops[..start]
            .iter()
            .filter(|op| !matches!(op, DiffOp::Insert(_)))
            .count()
            + 1;
        let new_start = ops[..start]
            .iter()
            .filter(|op| !matches!(op, DiffOp::Delete(_)))
            .count()
            + 1;

        let hunk_ops = &ops[start..end];
        let old_count = hunk_ops
            .iter()
            .filter(|op| !matches!(op, DiffOp::Insert(_)))
            .count();
        let new_count = hunk_ops
            .iter()
            .filter(|op| !matches!(op, DiffOp::Delete(_)))
            .count();

        out.push_str(&format!(
            "@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"
        ));
        for op in hunk_ops {
            match op {
                DiffOp::Equal(line) => {
                    out.push(' ');
                    out.push_str(line);
                    out.push('\n');
                }
                DiffOp::Delete(line) => {
                    out.push('-');
                    out.push_str(line);
                    out.push('\n');
                }
                DiffOp::Insert(line) => {
                    out.push('+');
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }

    Some(out)
}

async fn fetch_live_manifest(
    release_name: &str,
    namespace: &str,
    context: Option<&str>,
) -> Result<(String, bool)> {
    let mut cmd = Command::new("helm");
    cmd.args(["get", "manifest", release_name, "--namespace", namespace]);
    if let Some(ctx) = context {
        cmd.args(["--kube-context", ctx]);
    }

    let output = cmd
        .output()
        .await
        .context("Failed to execute 'helm'. Make sure Helm is installed and on your PATH.")?;

    if output.status.success() {
        Ok((String::from_utf8_lossy(&output.stdout).into_owned(), false))
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.to_lowercase().contains("not found") {
            Ok((String::new(), true))
        } else {
            anyhow::bail!("helm get manifest failed: {}", stderr.trim());
        }
    }
}

/// Values stored with the live release, as YAML.
async fn fetch_live_values(
    release_name: &str,
    namespace: &str,
    context: Option<&str>,
) -> Result<String> {
    let mut cmd = Command::new("helm");
    cmd.args(["get", "values", release_name, "--namespace", namespace]);
    cmd.args(["--output", "yaml"]);
    if let Some(ctx) = context {
        cmd.args(["--kube-context", ctx]);
    }
    let output = cmd
        .output()
        .await
        .context("Failed to execute 'helm'. Make sure Helm is installed and on your PATH.")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("helm get values failed: {}", stderr.trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `live_values` are the values of the live release, for when kelp.yaml sets none.
async fn render_desired_manifest(
    release: &ReleaseEntry,
    namespace: &str,
    context: Option<&str>,
    override_cfg: Option<&ReleaseOverride>,
    live_values: Option<&str>,
) -> Result<String> {
    let mut cmd = Command::new("helm");
    cmd.args([
        "template",
        &release.name,
        &release.chart,
        "--namespace",
        namespace,
        // Helm keeps hooks out of the stored manifest
        "--no-hooks",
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
    if live_values.is_some() {
        cmd.args(["-f", "-"]);
        cmd.stdin(Stdio::piped());
    }

    let output = run_with_input(cmd, live_values)
        .await
        .context("Failed to execute 'helm'. Make sure Helm is installed and on your PATH.")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("helm template failed: {}", stderr.trim());
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

async fn run_with_input(mut cmd: Command, input: Option<&str>) -> std::io::Result<Output> {
    let Some(input) = input else {
        return cmd.output().await;
    };
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        // Helm may exit before reading everything; its own error is the useful one
        let _ = stdin.write_all(input.as_bytes()).await;
    }
    child.wait_with_output().await
}

async fn live_and_desired(
    release: &ReleaseEntry,
    namespace: &str,
    context: Option<&str>,
    override_cfg: Option<&ReleaseOverride>,
) -> Result<(String, bool, String)> {
    let (live, is_new) = fetch_live_manifest(&release.name, namespace, context).await?;
    // Without values of its own, `helm upgrade` keeps those of the live release
    let sets_values = release.values.is_some()
        || override_cfg.is_some_and(|o| o.values.is_some() || !o.set.is_empty());
    let live_values = if is_new || sets_values {
        None
    } else {
        Some(fetch_live_values(&release.name, namespace, context).await?)
    };
    let desired = render_desired_manifest(
        release,
        namespace,
        context,
        override_cfg,
        live_values.as_deref(),
    )
    .await?;
    Ok((live, is_new, desired))
}

pub async fn diff_bulk(
    release: &ReleaseEntry,
    zone: &str,
    namespaces: &[String],
    defaults: &Defaults,
    override_cfg: Option<&ReleaseOverride>,
    context_lines: usize,
) -> Result<Vec<DiffResult>> {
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
        let release = release.clone();
        let defaults = defaults.clone();
        let override_cfg = override_cfg.cloned();

        set.spawn(async move {
            let _permit = permit;
            let ctx = defaults.context.as_deref();
            match live_and_desired(&release, &ns, ctx, override_cfg.as_ref()).await {
                Ok((live, is_new, desired)) => {
                    let old_label = format!("live/{ns}/{}", release.name);
                    let new_label = format!("desired/{ns}/{}", release.name);
                    let diff = compute_unified_diff(
                        // `helm get manifest` ends with extra blank lines
                        live.trim_end(),
                        desired.trim_end(),
                        &old_label,
                        &new_label,
                        context_lines,
                    );
                    let has_changes = diff.is_some();
                    DiffResult {
                        zone,
                        namespace: ns,
                        release: release.name,
                        is_new,
                        has_changes,
                        diff,
                        error: None,
                    }
                }
                Err(e) => DiffResult {
                    zone,
                    namespace: ns,
                    release: release.name,
                    is_new: false,
                    has_changes: false,
                    diff: None,
                    error: Some(e.to_string()),
                },
            }
        });
    }

    let mut results = Vec::with_capacity(namespaces.len());
    while let Some(res) = set.join_next().await {
        match res {
            Ok(item) => results.push(item),
            Err(join_err) => results.push(DiffResult {
                zone: zone.to_string(),
                namespace: "unknown".to_string(),
                release: release.name.clone(),
                is_new: false,
                has_changes: false,
                diff: None,
                error: Some(format!("Task panicked or was cancelled: {join_err}")),
            }),
        }
    }

    results.sort_by(|a, b| a.namespace.cmp(&b.namespace));
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_manifests_return_none() {
        let yaml = "apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: app\n";
        assert!(compute_unified_diff(yaml, yaml, "live", "desired", 3).is_none());
    }

    #[test]
    fn modified_manifest_produces_unified_diff() {
        let old = "apiVersion: apps/v1\nkind: Deployment\nspec:\n  replicas: 1\n";
        let new = "apiVersion: apps/v1\nkind: Deployment\nspec:\n  replicas: 3\n";
        let diff = compute_unified_diff(old, new, "live", "desired", 2).unwrap();
        assert!(diff.contains("--- live\n+++ desired\n"));
        assert!(diff.contains("-  replicas: 1\n"));
        assert!(diff.contains("+  replicas: 3\n"));
    }

    #[test]
    fn new_manifest_marks_all_lines_as_added() {
        let new = "apiVersion: v1\nkind: Service\n";
        let diff = compute_unified_diff("", new, "live", "desired", 3).unwrap();
        assert!(diff.contains("+apiVersion: v1\n"));
        assert!(diff.contains("+kind: Service\n"));
    }
}

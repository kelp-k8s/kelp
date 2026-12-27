use crate::config::{Defaults, HabitatZone, KelpConfig, ReleaseEntry, ReleaseOverride};
use crate::habitat::build_kube_client;
use anyhow::{Context, Result};
use k8s_openapi::api::core::v1::Namespace;
use kube::api::{Api, ListParams};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use tokio::process::Command;

const SYSTEM_NAMESPACES: &[&str] = &["kube-system", "kube-public", "kube-node-lease"];

#[derive(Debug, Deserialize)]
pub struct HelmListItem {
    pub name: String,
    pub namespace: String,
    pub chart: String,
    pub status: String,
}

/// Splits "web-app-1.0.0-rc.1" into ("web-app", "1.0.0-rc.1").
fn split_chart_and_version(raw: &str) -> (String, String) {
    let starts_version = |rest: &str| {
        let core = rest.strip_prefix('v').unwrap_or(rest);
        let core = core.split(['-', '+']).next().unwrap_or_default();
        core.contains('.')
            && core
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    };
    let split = raw
        .match_indices('-')
        .map(|(idx, _)| (&raw[..idx], &raw[idx + 1..]))
        .find(|(_, rest)| starts_version(rest))
        .or_else(|| raw.rsplit_once('-'));
    match split {
        Some((name, version)) => (name.to_string(), version.to_string()),
        None => (raw.to_string(), "latest".to_string()),
    }
}

#[derive(Debug, Deserialize)]
struct RepoChart {
    name: String,
    version: String,
}

/// Charts in the Helm repositories configured on this machine. Empty if there are none.
async fn fetch_repo_charts() -> Vec<RepoChart> {
    let output = Command::new("helm")
        .args([
            "search",
            "repo",
            "--versions",
            "--devel",
            "--output",
            "json",
        ])
        .output()
        .await;
    match output {
        Ok(out) if out.status.success() => serde_json::from_slice(&out.stdout).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// "repo/chart" when exactly one configured repository has this chart in this version.
/// `helm list` does not say where a chart came from, so anything else would be a guess.
fn find_chart_in_repos(
    chart: &str,
    versions: &BTreeSet<&str>,
    repo: &[RepoChart],
) -> Option<String> {
    let mut found: Option<BTreeSet<&str>> = None;
    for version in versions {
        let matches: BTreeSet<&str> = repo
            .iter()
            .filter(|c| c.version == *version)
            .filter(|c| {
                c.name
                    .rsplit_once('/')
                    .is_some_and(|(_, name)| name == chart)
            })
            .map(|c| c.name.as_str())
            .collect();
        found = Some(match found {
            Some(previous) => previous.intersection(&matches).copied().collect(),
            None => matches,
        });
    }
    let found = found?;
    (found.len() == 1).then(|| found.first().map(|name| name.to_string()))?
}

/// Writes one release for each chart and release name, so no release is left out or installed
/// under another one's name. Namespaces on different chart versions get zones of their own.
fn build_layout(
    items: Vec<HelmListItem>,
    repo: &[RepoChart],
) -> (BTreeMap<String, HabitatZone>, Vec<ReleaseEntry>) {
    type Versions = BTreeMap<String, BTreeSet<String>>;
    let mut charts: BTreeMap<String, BTreeMap<String, Versions>> = BTreeMap::new();
    for item in items {
        let (chart, version) = split_chart_and_version(&item.chart);
        charts
            .entry(chart)
            .or_default()
            .entry(item.name)
            .or_default()
            .entry(version)
            .or_default()
            .insert(item.namespace);
    }

    let mut habitat = BTreeMap::new();
    let mut releases = Vec::new();
    for (chart, by_release) in charts {
        let single_release = by_release.len() == 1;
        for (name, by_version) in by_release {
            let versions: BTreeSet<&str> = by_version.keys().map(String::as_str).collect();
            let chart_ref =
                find_chart_in_repos(&chart, &versions, repo).unwrap_or_else(|| chart.clone());
            // The version most namespaces run is the default, the others become overrides
            let main_version = by_version
                .iter()
                .max_by_key(|(_, namespaces)| namespaces.len())
                .map(|(version, _)| version.clone());

            let base = if single_release {
                chart.clone()
            } else {
                format!("{chart}-{name}")
            };
            let mut target = Vec::new();
            let mut overrides = BTreeMap::new();
            for (version, namespaces) in by_version {
                let is_main = main_version.as_ref() == Some(&version);
                let wanted = if is_main {
                    format!("{base}-ns")
                } else {
                    format!("{base}-{version}-ns")
                };
                let mut zone = wanted.clone();
                let mut n = 2;
                while habitat.contains_key(&zone) {
                    zone = format!("{wanted}-{n}");
                    n += 1;
                }
                habitat.insert(
                    zone.clone(),
                    HabitatZone {
                        names: Some(namespaces.into_iter().collect()),
                        ..Default::default()
                    },
                );
                if !is_main {
                    overrides.insert(
                        zone.clone(),
                        ReleaseOverride {
                            version: Some(version),
                            ..Default::default()
                        },
                    );
                }
                target.push(zone);
            }
            releases.push(ReleaseEntry {
                name,
                chart: chart_ref,
                version: main_version,
                target,
                values: None,
                overrides,
            });
        }
    }
    (habitat, releases)
}

async fn fetch_helm_releases(context: Option<&str>) -> Result<Vec<HelmListItem>> {
    let mut cmd = Command::new("helm");
    // Without `--max 0` Helm returns only the first 256 releases
    cmd.args(["list", "--all-namespaces", "--max", "0", "--output", "json"]);

    if let Some(ctx) = context {
        cmd.args(["--kube-context", ctx]);
    }

    let output = cmd
        .output()
        .await
        .context("Failed to execute 'helm'. Make sure Helm is installed and on your PATH.")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("Helm list failed: {}", stderr.trim());
    }

    let releases: Vec<HelmListItem> =
        serde_json::from_slice(&output.stdout).context("Failed to parse Helm JSON output")?;

    Ok(releases)
}

pub async fn discover_cluster(context: Option<String>, include_system: bool) -> Result<KelpConfig> {
    let client = build_kube_client(context.as_deref()).await?;

    let ns_api: Api<Namespace> = Api::all(client);
    let ns_list = ns_api.list(&ListParams::default()).await?;

    let mut valid_namespaces: BTreeSet<String> = BTreeSet::new();
    for ns in ns_list.items {
        if let Some(name) = ns.metadata.name
            && (include_system || !SYSTEM_NAMESPACES.contains(&name.as_str()))
        {
            valid_namespaces.insert(name);
        }
    }

    let mut helm_items = fetch_helm_releases(context.as_deref()).await?;
    helm_items.retain(|item| valid_namespaces.contains(&item.namespace));

    let (mut habitat, releases) = if helm_items.is_empty() {
        Default::default()
    } else {
        build_layout(helm_items, &fetch_repo_charts().await)
    };

    if releases.is_empty() && !valid_namespaces.is_empty() {
        habitat.insert(
            "default".to_string(),
            HabitatZone {
                names: Some(valid_namespaces.into_iter().collect()),
                ..Default::default()
            },
        );
    }

    Ok(KelpConfig {
        api_version: "kelp.gilaburu.co/v1alpha1".to_string(),
        kind: "KelpConfig".to_string(),
        defaults: Defaults {
            context,
            ..Defaults::default()
        },
        habitat,
        releases,
        patches: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(namespace: &str, name: &str, chart: &str) -> HelmListItem {
        HelmListItem {
            name: name.to_string(),
            namespace: namespace.to_string(),
            chart: chart.to_string(),
            status: "deployed".to_string(),
        }
    }

    fn repo_chart(name: &str, version: &str) -> RepoChart {
        RepoChart {
            name: name.to_string(),
            version: version.to_string(),
        }
    }

    #[test]
    fn splits_chart_names_and_versions() {
        for (raw, chart, version) in [
            ("web-1.0.0", "web", "1.0.0"),
            ("web-app-2.0.0-rc.1", "web-app", "2.0.0-rc.1"),
            ("cert-manager-v1.16.2", "cert-manager", "v1.16.2"),
            (
                "api-2-1.0.0-beta-3+build.5",
                "api-2",
                "1.0.0-beta-3+build.5",
            ),
        ] {
            assert_eq!(
                split_chart_and_version(raw),
                (chart.to_string(), version.to_string())
            );
        }
    }

    #[test]
    fn keeps_every_release_name_in_its_own_namespaces() {
        let (habitat, releases) = build_layout(
            vec![
                item("shop-a", "web-a", "web-1.0.0"),
                item("shop-b", "web-b", "web-1.0.0"),
            ],
            &[],
        );
        let found: Vec<_> = releases
            .iter()
            .map(|r| {
                (
                    r.name.as_str(),
                    habitat[&r.target[0]].names.clone().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("web-a", vec!["shop-a".to_string()]),
                ("web-b", vec!["shop-b".to_string()])
            ]
        );
    }

    #[test]
    fn keeps_the_version_each_namespace_runs() {
        let (habitat, releases) = build_layout(
            vec![
                item("a", "web", "web-1.0.0"),
                item("b", "web", "web-1.1.0"),
                item("c", "web", "web-1.1.0"),
            ],
            &[],
        );
        assert_eq!(releases.len(), 1);
        assert_eq!(releases[0].version.as_deref(), Some("1.1.0"));
        assert_eq!(habitat["web-ns"].names.as_ref().unwrap(), &["b", "c"]);
        assert_eq!(habitat["web-1.0.0-ns"].names.as_ref().unwrap(), &["a"]);
        assert_eq!(
            releases[0].overrides["web-1.0.0-ns"].version.as_deref(),
            Some("1.0.0")
        );
    }

    #[test]
    fn uses_a_repository_only_when_it_is_the_only_match() {
        let versions = BTreeSet::from(["1.0.0"]);
        let one = [
            repo_chart("acme/web", "1.0.0"),
            repo_chart("other/web", "0.9.0"),
        ];
        assert_eq!(
            find_chart_in_repos("web", &versions, &one).as_deref(),
            Some("acme/web")
        );
        let two = [
            repo_chart("acme/web", "1.0.0"),
            repo_chart("other/web", "1.0.0"),
        ];
        assert_eq!(find_chart_in_repos("web", &versions, &two), None);
        assert_eq!(find_chart_in_repos("web", &versions, &[]), None);
    }
}

use crate::config::KelpConfig;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tokio::process::Command;

#[derive(Debug, Deserialize)]
struct HelmListEntry {
    name: String,
    namespace: String,
    #[serde(default)]
    revision: String,
    #[serde(default)]
    updated: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    chart: String,
    #[serde(default)]
    app_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseStatus {
    pub zone: String,
    pub namespace: String,
    pub release: String,
    pub chart: String,
    pub revision: String,
    pub status: String,
    pub app_version: String,
    pub updated: String,
}

fn collect_namespace_zones(
    config: &KelpConfig,
    target_zone: Option<&str>,
) -> Result<BTreeMap<String, Vec<String>>> {
    if let Some(filter) = target_zone {
        if !config.habitat.contains_key(filter) {
            anyhow::bail!("Habitat bölgesi bulunamadı: '{}'", filter);
        }
    }

    let mut ns_to_zones: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (zone_name, zone) in &config.habitat {
        if let Some(filter) = target_zone {
            if filter != zone_name {
                continue;
            }
        }

        let excluded: BTreeSet<&str> = zone
            .exclude
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .map(String::as_str)
            .collect();

        if let Some(names) = &zone.names {
            for ns in names {
                if !excluded.contains(ns.as_str()) {
                    ns_to_zones
                        .entry(ns.clone())
                        .or_default()
                        .push(zone_name.clone());
                }
            }
        }
    }

    Ok(ns_to_zones)
}

fn filter_entries(
    entries: Vec<HelmListEntry>,
    ns_to_zones: &BTreeMap<String, Vec<String>>,
) -> Vec<ReleaseStatus> {
    let mut statuses = Vec::new();
    for item in entries {
        if let Some(zones) = ns_to_zones.get(&item.namespace) {
            for zone in zones {
                statuses.push(ReleaseStatus {
                    zone: zone.clone(),
                    namespace: item.namespace.clone(),
                    release: item.name.clone(),
                    chart: item.chart.clone(),
                    revision: item.revision.clone(),
                    status: item.status.clone(),
                    app_version: item.app_version.clone(),
                    updated: item.updated.clone(),
                });
            }
        }
    }

    statuses.sort_by(|a, b| {
        a.zone
            .cmp(&b.zone)
            .then_with(|| a.namespace.cmp(&b.namespace))
            .then_with(|| a.release.cmp(&b.release))
    });

    statuses
}

pub async fn get_status(
    config: &KelpConfig,
    target_zone: Option<&str>,
    context: Option<&str>,
) -> Result<Vec<ReleaseStatus>> {
    let ns_to_zones = collect_namespace_zones(config, target_zone)?;
    if ns_to_zones.is_empty() {
        return Ok(Vec::new());
    }

    let mut cmd = Command::new("helm");
    cmd.args(["list", "--all-namespaces", "--output", "json"]);

    let effective_context = context.or(config.defaults.context.as_deref());
    if let Some(ctx) = effective_context {
        cmd.args(["--kube-context", ctx]);
    }

    let output = cmd
        .output()
        .await
        .context("'helm' komutu çalıştırılamadı. PATH üzerinde kurulu olduğundan emin olun.")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("Helm listeleme hatası: {}", stderr.trim());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    if stdout.trim().is_empty() {
        return Ok(Vec::new());
    }

    let entries: Vec<HelmListEntry> =
        serde_json::from_str(&stdout).context("Helm JSON çıktısı ayrıştırılamadı")?;

    Ok(filter_entries(entries, &ns_to_zones))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Defaults, HabitatZone};

    #[test]
    fn filters_helm_releases_by_habitat_and_exclude() {
        let mut habitat = BTreeMap::new();
        habitat.insert(
            "prod".to_string(),
            HabitatZone {
                names: Some(vec!["app-a".to_string(), "app-b".to_string()]),
                exclude: Some(vec!["app-b".to_string()]),
                ..Default::default()
            },
        );
        habitat.insert(
            "staging".to_string(),
            HabitatZone {
                names: Some(vec!["stg-a".to_string()]),
                ..Default::default()
            },
        );

        let cfg = KelpConfig {
            api_version: "kelp.gilaburu.co/v1alpha1".to_string(),
            kind: "KelpConfig".to_string(),
            defaults: Defaults::default(),
            habitat,
            releases: vec![],
            patches: vec![],
        };

        let entries = vec![
            HelmListEntry {
                name: "web".to_string(),
                namespace: "app-a".to_string(),
                revision: "2".to_string(),
                updated: "2026-01-01".to_string(),
                status: "deployed".to_string(),
                chart: "web-1.0.0".to_string(),
                app_version: "1.0".to_string(),
            },
            HelmListEntry {
                name: "web".to_string(),
                namespace: "app-b".to_string(),
                revision: "1".to_string(),
                updated: "2026-01-01".to_string(),
                status: "deployed".to_string(),
                chart: "web-1.0.0".to_string(),
                app_version: "1.0".to_string(),
            },
            HelmListEntry {
                name: "api".to_string(),
                namespace: "other".to_string(),
                revision: "1".to_string(),
                updated: "2026-01-01".to_string(),
                status: "deployed".to_string(),
                chart: "api-1.0.0".to_string(),
                app_version: "1.0".to_string(),
            },
        ];

        let ns_to_zones = collect_namespace_zones(&cfg, None).unwrap();
        let res = filter_entries(entries, &ns_to_zones);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].zone, "prod");
        assert_eq!(res[0].namespace, "app-a");
        assert_eq!(res[0].release, "web");
    }
}

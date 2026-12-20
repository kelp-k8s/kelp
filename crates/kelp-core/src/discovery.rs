use crate::config::{Defaults, HabitatZone, KelpConfig, ReleaseEntry};
use anyhow::{Context, Result};
use k8s_openapi::api::core::v1::Namespace;
use kube::{
    api::{Api, ListParams},
    Client,
};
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

fn split_chart_and_version(raw: &str) -> (String, String) {
    match raw.rsplit_once('-') {
        Some((name, version)) => (name.to_string(), version.to_string()),
        None => (raw.to_string(), "latest".to_string()),
    }
}

async fn fetch_helm_releases(context: Option<&str>) -> Result<Vec<HelmListItem>> {
    let mut cmd = Command::new("helm");
    cmd.args(["list", "--all-namespaces", "--output", "json"]);

    if let Some(ctx) = context {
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

    let releases: Vec<HelmListItem> = serde_json::from_slice(&output.stdout)
        .context("Helm JSON çıktısı ayrıştırılamadı")?;

    Ok(releases)
}

pub async fn discover_cluster(
    context: Option<String>,
    include_system: bool,
) -> Result<KelpConfig> {
    let client = Client::try_default()
        .await
        .context("Kubernetes cluster bağlantısı kurulamadı (~/.kube/config kontrol edin)")?;

    let ns_api: Api<Namespace> = Api::all(client);
    let ns_list = ns_api.list(&ListParams::default()).await?;

    let mut valid_namespaces: BTreeSet<String> = BTreeSet::new();
    for ns in ns_list.items {
        if let Some(name) = ns.metadata.name {
            if include_system || !SYSTEM_NAMESPACES.contains(&name.as_str()) {
                valid_namespaces.insert(name);
            }
        }
    }

    let helm_items = fetch_helm_releases(context.as_deref()).await?;

    let mut chart_map: BTreeMap<String, (String, BTreeSet<String>, BTreeSet<String>)> =
        BTreeMap::new();

    for item in helm_items {
        if !valid_namespaces.contains(&item.namespace) {
            continue;
        }
        let (chart_name, chart_version) = split_chart_and_version(&item.chart);
        let entry = chart_map
            .entry(chart_name)
            .or_insert_with(|| (chart_version, BTreeSet::new(), BTreeSet::new()));
        entry.1.insert(item.namespace);
        entry.2.insert(item.name);
    }

    let mut habitat = BTreeMap::new();
    let mut releases = Vec::new();

    if chart_map.is_empty() && !valid_namespaces.is_empty() {
        habitat.insert(
            "default".to_string(),
            HabitatZone {
                names: Some(valid_namespaces.into_iter().collect()),
                ..Default::default()
            },
        );
    } else {
        for (chart_name, (version, namespaces, release_names)) in chart_map {
            let zone_name = format!("{}-ns", chart_name);

            habitat.insert(
                zone_name.clone(),
                HabitatZone {
                    names: Some(namespaces.into_iter().collect()),
                    ..Default::default()
                },
            );

            let primary_release = release_names
                .into_iter()
                .next()
                .unwrap_or_else(|| chart_name.clone());

            releases.push(ReleaseEntry {
                name: primary_release,
                chart: chart_name,
                version: Some(version),
                target: vec![zone_name],
                values: None,
                overrides: BTreeMap::new(),
            });
        }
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

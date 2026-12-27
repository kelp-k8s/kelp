use crate::config::{HabitatZone, KelpConfig};
use anyhow::{Context, Result};
use k8s_openapi::api::core::v1::Namespace;
use kube::{
    Client, Config,
    api::{Api, ListParams},
    config::{KubeConfigOptions, Kubeconfig},
};
use std::collections::{BTreeMap, BTreeSet};

pub fn format_label_selector(labels: &BTreeMap<String, String>) -> String {
    labels
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",")
}

pub async fn build_kube_client(context: Option<&str>) -> Result<Client> {
    match context {
        Some(ctx) => {
            let opts = KubeConfigOptions {
                context: Some(ctx.to_string()),
                ..Default::default()
            };
            let config = Config::from_kubeconfig(&opts)
                .await
                .with_context(|| format!("Failed to load kubeconfig context '{ctx}'"))?;
            Client::try_from(config).context("Failed to create Kubernetes client")
        }
        None => Client::try_default()
            .await
            .context("Failed to connect to Kubernetes cluster (check ~/.kube/config)"),
    }
}

/// The current context of the kubeconfig file.
pub fn current_context() -> Option<String> {
    Kubeconfig::read().ok()?.current_context
}

pub fn merge_zone_namespaces(zone: &HabitatZone, label_matches: &[String]) -> Vec<String> {
    let excluded: BTreeSet<&str> = zone
        .exclude
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(String::as_str)
        .collect();

    let mut combined: BTreeSet<String> = BTreeSet::new();
    if let Some(names) = &zone.names {
        for ns in names {
            if !excluded.contains(ns.as_str()) {
                combined.insert(ns.clone());
            }
        }
    }
    for ns in label_matches {
        if !excluded.contains(ns.as_str()) {
            combined.insert(ns.clone());
        }
    }

    combined.into_iter().collect()
}

pub async fn resolve_zones(
    config: &KelpConfig,
    allowed_zones: Option<&[String]>,
    target_filter: Option<&str>,
    context: Option<&str>,
) -> Result<BTreeMap<String, Vec<String>>> {
    if let Some(filter) = target_filter
        && !config.habitat.contains_key(filter)
    {
        anyhow::bail!("Habitat zone not found: '{filter}'");
    }

    let selected_zones: Vec<(&String, &HabitatZone)> = match allowed_zones {
        Some(list) => list
            .iter()
            .filter(|z| target_filter.is_none_or(|f| f == z.as_str()))
            .filter_map(|z| config.habitat.get_key_value(z))
            .collect(),
        None => config
            .habitat
            .iter()
            .filter(|(z, _)| target_filter.is_none_or(|f| f == z.as_str()))
            .collect(),
    };

    let needs_kube = selected_zones
        .iter()
        .any(|(_, zone)| zone.labels.as_ref().is_some_and(|m| !m.is_empty()));

    let ns_api: Option<Api<Namespace>> = if needs_kube {
        let effective_context = context.or(config.defaults.context.as_deref());
        let client = build_kube_client(effective_context).await?;
        Some(Api::all(client))
    } else {
        None
    };

    let mut resolved = BTreeMap::new();
    for (zone_name, zone) in selected_zones {
        let label_matches = match (&zone.labels, &ns_api) {
            (Some(labels), Some(api)) if !labels.is_empty() => {
                let selector = format_label_selector(labels);
                let list = api
                    .list(&ListParams::default().labels(&selector))
                    .await
                    .with_context(|| {
                        format!("Namespace label query failed for zone '{zone_name}' ({selector})")
                    })?;
                list.items
                    .into_iter()
                    .filter_map(|ns| ns.metadata.name)
                    .collect::<Vec<_>>()
            }
            _ => Vec::new(),
        };

        let namespaces = merge_zone_namespaces(zone, &label_matches);
        resolved.insert(zone_name.clone(), namespaces);
    }

    Ok(resolved)
}

pub async fn resolve_zone_namespace_pairs(
    config: &KelpConfig,
    allowed_zones: Option<&[String]>,
    target_filter: Option<&str>,
    context: Option<&str>,
) -> Result<Vec<(String, String)>> {
    let resolved = resolve_zones(config, allowed_zones, target_filter, context).await?;
    let mut pairs = Vec::new();
    for (zone_name, namespaces) in resolved {
        for ns in namespaces {
            pairs.push((zone_name.clone(), ns));
        }
    }
    Ok(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_label_selector_deterministically() {
        let mut labels = BTreeMap::new();
        labels.insert("tier".to_string(), "prod".to_string());
        labels.insert("app".to_string(), "web".to_string());

        assert_eq!(format_label_selector(&labels), "app=web,tier=prod");
    }

    #[test]
    fn merges_explicit_names_label_matches_and_exclusions() {
        let zone = HabitatZone {
            names: Some(vec!["ns-a".to_string(), "ns-skip".to_string()]),
            labels: None,
            exclude: Some(vec!["ns-skip".to_string(), "ns-canary".to_string()]),
        };

        let matched = vec![
            "ns-b".to_string(),
            "ns-a".to_string(),
            "ns-canary".to_string(),
        ];
        let result = merge_zone_namespaces(&zone, &matched);
        assert_eq!(result, vec!["ns-a".to_string(), "ns-b".to_string()]);
    }
}

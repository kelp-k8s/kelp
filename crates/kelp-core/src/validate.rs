use crate::config::KelpConfig;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize)]
pub struct ValidationReport {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl ValidationReport {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

fn file_exists(file: &str, base_dir: Option<&Path>) -> bool {
    let p = Path::new(file);
    if p.is_absolute() {
        return p.exists();
    }
    if let Some(dir) = base_dir
        && dir.join(p).exists()
    {
        return true;
    }
    p.exists()
}

/// The durations Helm accepts for `--timeout`, such as "1h30m" or "0".
fn is_duration(raw: &str) -> bool {
    if raw == "0" {
        return true;
    }
    let mut rest = raw;
    while !rest.is_empty() {
        let digits = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        let (number, tail) = rest.split_at(digits);
        if number.parse::<f64>().is_err() {
            return false;
        }
        let units = ["ns", "us", "µs", "μs", "ms", "s", "m", "h"];
        match units.iter().find_map(|unit| tail.strip_prefix(unit)) {
            Some(after) => rest = after,
            None => return false,
        }
    }
    !raw.is_empty()
}

pub fn validate_config(config: &KelpConfig, base_dir: Option<&Path>) -> ValidationReport {
    let mut report = ValidationReport::default();

    if config.api_version.trim().is_empty() {
        report
            .errors
            .push("apiVersion must not be empty".to_string());
    } else if config.api_version != "kelp.gilaburu.co/v1alpha1" {
        report.warnings.push(format!(
            "Unexpected apiVersion '{}' (expected 'kelp.gilaburu.co/v1alpha1')",
            config.api_version
        ));
    }

    if config.kind != "KelpConfig" {
        report.errors.push(format!(
            "Invalid kind '{}' (expected 'KelpConfig')",
            config.kind
        ));
    }

    if config.defaults.concurrency == 0 {
        report
            .errors
            .push("defaults.concurrency must be at least 1".to_string());
    }

    if config.defaults.timeout.trim().is_empty() {
        report
            .errors
            .push("defaults.timeout must not be empty".to_string());
    } else if !is_duration(&config.defaults.timeout) {
        report.errors.push(format!(
            "defaults.timeout '{}' is not a duration (use a number with a unit, such as '90s', '5m' or '1h30m')",
            config.defaults.timeout
        ));
    }

    if config.habitat.is_empty() {
        report
            .warnings
            .push("habitat has no zones defined".to_string());
    }

    for (zone_name, zone) in &config.habitat {
        let has_names = zone.names.as_ref().is_some_and(|v| !v.is_empty());
        let has_labels = zone.labels.as_ref().is_some_and(|m| !m.is_empty());
        if !has_names && !has_labels {
            report.warnings.push(format!(
                "habitat.{zone_name} defines neither 'names' nor 'labels'"
            ));
        }
        if !has_labels && let (Some(names), Some(exclude)) = (&zone.names, &zone.exclude) {
            let name_set: BTreeSet<&str> = names.iter().map(String::as_str).collect();
            for ex in exclude {
                if !name_set.contains(ex.as_str()) {
                    report.warnings.push(format!(
                        "habitat.{zone_name}.exclude contains '{ex}', which is not listed in 'names'"
                    ));
                }
            }
        }
    }

    let mut seen_releases: BTreeSet<&str> = BTreeSet::new();
    for (idx, rel) in config.releases.iter().enumerate() {
        let label = if rel.name.trim().is_empty() {
            format!("releases[{idx}]")
        } else {
            format!("releases.{}", rel.name)
        };

        if rel.name.trim().is_empty() {
            report
                .errors
                .push(format!("{label}: name must not be empty"));
        } else if !seen_releases.insert(rel.name.as_str()) {
            report.warnings.push(format!(
                "Duplicate release name '{}' found in releases",
                rel.name
            ));
        }

        if rel.chart.trim().is_empty() {
            report
                .errors
                .push(format!("{label}: chart must not be empty"));
        } else if !rel.chart.contains('/') && !file_exists(&rel.chart, base_dir) {
            // Helm only accepts a name without a slash when it is a local path
            report.errors.push(format!(
                "{label}: chart '{}' has no repository (use 'repo/{}', an oci:// URL or a local path)",
                rel.chart, rel.chart
            ));
        }

        if rel.target.is_empty() {
            report.errors.push(format!(
                "{label}: target must reference at least one habitat zone"
            ));
        }

        for target_zone in &rel.target {
            if !config.habitat.contains_key(target_zone) {
                report.errors.push(format!(
                    "{label}: target zone '{target_zone}' does not exist in habitat"
                ));
            }
        }

        if let Some(val_file) = &rel.values
            && !file_exists(val_file, base_dir)
        {
            report
                .errors
                .push(format!("{label}: values file '{val_file}' does not exist"));
        }

        let target_set: BTreeSet<&str> = rel.target.iter().map(String::as_str).collect();
        for (ovr_zone, ovr) in &rel.overrides {
            if !config.habitat.contains_key(ovr_zone) {
                report.errors.push(format!(
                    "{label}.overrides.{ovr_zone}: zone '{ovr_zone}' does not exist in habitat"
                ));
            } else if !target_set.contains(ovr_zone.as_str()) {
                report.warnings.push(format!(
                    "{label}.overrides.{ovr_zone}: zone '{ovr_zone}' is not listed in {label}.target"
                ));
            }

            if let Some(val_file) = &ovr.values
                && !file_exists(val_file, base_dir)
            {
                report.errors.push(format!(
                    "{label}.overrides.{ovr_zone}: values file '{val_file}' does not exist"
                ));
            }
        }
    }

    for (idx, patch) in config.patches.iter().enumerate() {
        if patch.target.is_empty() {
            report.errors.push(format!(
                "patches[{idx}]: target must reference at least one habitat zone"
            ));
        }
        for target_zone in &patch.target {
            if !config.habitat.contains_key(target_zone) {
                report.errors.push(format!(
                    "patches[{idx}]: target zone '{target_zone}' does not exist in habitat"
                ));
            }
        }
        let has_labels = patch.common_labels.as_ref().is_some_and(|m| !m.is_empty());
        let has_set = patch.set.as_ref().is_some_and(|m| !m.is_empty());
        if !has_labels && !has_set {
            report.warnings.push(format!(
                "patches[{idx}]: neither 'commonLabels' nor 'set' is configured"
            ));
        }
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Defaults, HabitatZone, PatchEntry, ReleaseEntry, ReleaseOverride};
    use std::collections::BTreeMap;

    fn sample_valid_config() -> KelpConfig {
        let mut habitat = BTreeMap::new();
        habitat.insert(
            "prod".to_string(),
            HabitatZone {
                names: Some(vec!["ns-a".to_string()]),
                ..Default::default()
            },
        );
        KelpConfig {
            api_version: "kelp.gilaburu.co/v1alpha1".to_string(),
            kind: "KelpConfig".to_string(),
            defaults: Defaults::default(),
            habitat,
            releases: vec![ReleaseEntry {
                name: "web".to_string(),
                chart: "oci://example/web".to_string(),
                version: Some("1.0.0".to_string()),
                target: vec!["prod".to_string()],
                values: None,
                overrides: BTreeMap::new(),
            }],
            patches: vec![],
        }
    }

    #[test]
    fn valid_config_passes_cleanly() {
        let cfg = sample_valid_config();
        let report = validate_config(&cfg, None);
        assert!(report.is_valid());
        assert!(report.warnings.is_empty());
    }

    #[test]
    fn accepts_only_durations_as_timeout() {
        for good in ["5m", "90s", "1h30m", "1.5h", "500ms", "0"] {
            assert!(is_duration(good), "{good}");
        }
        for bad in ["banana", "5", "5 m", "m", "5m banana", "1..5s", "-5m", ""] {
            assert!(!is_duration(bad), "{bad}");
        }
    }

    #[test]
    fn rejects_chart_without_repository() {
        let mut cfg = sample_valid_config();
        cfg.releases[0].chart = "web".to_string();
        let report = validate_config(&cfg, None);
        assert!(report.errors[0].contains("chart 'web' has no repository"));
    }

    #[test]
    fn detects_unknown_targets_and_missing_values_files() {
        let mut cfg = sample_valid_config();
        cfg.releases[0].target.push("ghost-zone".to_string());
        cfg.releases[0].values = Some("nonexistent-values-file.yaml".to_string());
        cfg.releases[0]
            .overrides
            .insert("missing-ovr".to_string(), ReleaseOverride::default());
        cfg.patches.push(PatchEntry {
            target: vec!["bad-patch-zone".to_string()],
            common_labels: None,
            matcher: None,
            set: None,
        });

        let report = validate_config(&cfg, None);
        assert!(!report.is_valid());
        assert!(report.errors.iter().any(|e| e.contains("ghost-zone")));
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.contains("nonexistent-values-file.yaml"))
        );
        assert!(report.errors.iter().any(|e| e.contains("missing-ovr")));
        assert!(report.errors.iter().any(|e| e.contains("bad-patch-zone")));
        assert_eq!(report.warnings.len(), 1);
    }
}

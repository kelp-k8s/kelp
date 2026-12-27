use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KelpConfig {
    pub api_version: String,
    pub kind: String,
    #[serde(default)]
    pub defaults: Defaults,
    pub habitat: BTreeMap<String, HabitatZone>,
    #[serde(default)]
    pub releases: Vec<ReleaseEntry>,
    #[serde(default)]
    pub patches: Vec<PatchEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Defaults {
    #[serde(default = "default_concurrency")]
    pub concurrency: usize,
    #[serde(default = "default_timeout")]
    pub timeout: String,
    #[serde(default = "default_atomic")]
    pub atomic: bool,
    pub context: Option<String>,
}

fn default_concurrency() -> usize {
    5
}
fn default_timeout() -> String {
    "5m".to_string()
}
fn default_atomic() -> bool {
    true
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            concurrency: default_concurrency(),
            timeout: default_timeout(),
            atomic: default_atomic(),
            context: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HabitatZone {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseEntry {
    pub name: String,
    pub chart: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub target: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, ReleaseOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ReleaseOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub set: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchEntry {
    pub target: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub common_labels: Option<BTreeMap<String, String>>,
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub matcher: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set: Option<BTreeMap<String, serde_yaml::Value>>,
}

impl KelpConfig {
    /// Makes relative `values` and local `chart` paths work from any directory, by looking next
    /// to `kelp.yaml` first. Paths not found there are left alone, so Helm still resolves them
    /// against the current directory.
    pub fn resolve_paths(&mut self, base_dir: &Path) {
        let resolve = |path: &mut String| {
            let candidate = base_dir.join(path.as_str());
            if !path.is_empty() && candidate.exists() {
                *path = candidate.to_string_lossy().into_owned();
            }
        };
        for release in &mut self.releases {
            resolve(&mut release.chart);
            release.values.iter_mut().for_each(resolve);
            for ovr in release.overrides.values_mut() {
                ovr.values.iter_mut().for_each(resolve);
            }
        }
    }
}

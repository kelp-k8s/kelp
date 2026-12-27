use anyhow::{Result, bail};
use serde::Deserialize;
use serde_yaml::{Mapping, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Deserialize, Default)]
pub struct Transformers {
    pub name_prefix: Option<String>,
    pub name_suffix: Option<String>,
    pub common_labels: Option<BTreeMap<String, String>>,
    pub common_annotations: Option<BTreeMap<String, String>>,
}

pub fn deep_merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Mapping(base_map), Value::Mapping(patch_map)) => {
            for (k, v) in patch_map {
                match base_map.get_mut(&k) {
                    Some(existing) => deep_merge(existing, v),
                    None => {
                        base_map.insert(k, v);
                    }
                }
            }
        }
        (base_val, patch_val) => {
            *base_val = patch_val;
        }
    }
}

/// Kinds that belong to the cluster, so `metadata.namespace` does not apply to them.
const CLUSTER_SCOPED: &[&str] = &[
    "APIService",
    "CSIDriver",
    "CSINode",
    "CertificateSigningRequest",
    "ClusterRole",
    "ClusterRoleBinding",
    "ClusterTrustBundle",
    "CustomResourceDefinition",
    "DeviceClass",
    "FlowSchema",
    "GatewayClass",
    "IPAddress",
    "IngressClass",
    "MutatingAdmissionPolicy",
    "MutatingAdmissionPolicyBinding",
    "MutatingWebhookConfiguration",
    "Namespace",
    "Node",
    "PersistentVolume",
    "PodSecurityPolicy",
    "PriorityClass",
    "PriorityLevelConfiguration",
    "ResourceSlice",
    "RuntimeClass",
    "ServiceCIDR",
    "StorageClass",
    "ValidatingAdmissionPolicy",
    "ValidatingAdmissionPolicyBinding",
    "ValidatingWebhookConfiguration",
    "VolumeAttachment",
    "VolumeAttributesClass",
];

/// Kinds whose name has a fixed meaning, so a prefix or suffix would break them.
const FIXED_NAMES: &[&str] = &["APIService", "CustomResourceDefinition", "Namespace"];

fn str_field<'a>(map: &'a Mapping, key: &str) -> Option<&'a str> {
    map.get(key).and_then(Value::as_str)
}

/// Custom resources can reuse these names, so only the groups of Kubernetes itself count.
fn is_cluster_scoped(doc: &Mapping) -> bool {
    let group = str_field(doc, "apiVersion")
        .and_then(|v| v.split_once('/'))
        .map_or("", |(group, _)| group);
    (!group.contains('.') || group.ends_with(".k8s.io"))
        && str_field(doc, "kind").is_some_and(|kind| CLUSTER_SCOPED.contains(&kind))
}

/// The kind and name of a manifest, unless its name must not change.
pub fn renamable_object(doc: &Value) -> Option<(String, String)> {
    let kind = doc.get("kind")?.as_str()?;
    let name = doc.get("metadata")?.get("name")?.as_str()?;
    (!FIXED_NAMES.contains(&kind)).then(|| (kind.to_string(), name.to_string()))
}

impl Transformers {
    fn rename(&self, name: &mut String) {
        if let Some(prefix) = &self.name_prefix
            && !name.starts_with(prefix)
        {
            name.insert_str(0, prefix);
        }
        if let Some(suffix) = &self.name_suffix
            && !name.ends_with(suffix)
        {
            name.push_str(suffix);
        }
    }
}

/// Points references at the new names of the objects that were renamed. References to anything
/// else, such as a Secret created outside these manifests, stay as they are.
struct References<'a> {
    renamed: &'a BTreeSet<(String, String)>,
    namespace: &'a str,
    tx: &'a Transformers,
}

impl References<'_> {
    fn rename(&self, kind: &str, value: &mut Value) {
        if let Value::String(name) = value
            && self.renamed.contains(&(kind.to_string(), name.clone()))
        {
            self.tx.rename(name);
        }
    }

    /// `field` is the key that holds `value`, also for the items of a list.
    fn update(&self, field: &str, value: &mut Value) {
        match value {
            Value::Sequence(items) => items.iter_mut().for_each(|item| self.update(field, item)),
            Value::Mapping(map) => {
                self.update_named(field, map);
                self.update_rbac_rule(map);
                for (key, child) in map.iter_mut() {
                    let Some(key) = key.as_str() else { continue };
                    let kind = match key {
                        "secretName" => "Secret",
                        "serviceAccountName" | "serviceAccount" => "ServiceAccount",
                        "serviceName" => "Service",
                        "claimName" => "PersistentVolumeClaim",
                        "volumeName" => "PersistentVolume",
                        "storageClassName" => "StorageClass",
                        "priorityClassName" => "PriorityClass",
                        "ingressClassName" => "IngressClass",
                        "labels" | "annotations" | "matchLabels" => continue,
                        _ => "",
                    };
                    if child.is_string() {
                        self.rename(kind, child);
                    } else {
                        self.update(key, child);
                    }
                }
            }
            _ => {}
        }
    }

    /// References such as `configMapRef: {name: x}` and `roleRef: {kind: Role, name: x}`.
    fn update_named(&self, field: &str, map: &mut Mapping) {
        if str_field(map, "namespace").is_some_and(|ns| ns != self.namespace) {
            return;
        }
        let kind = match (str_field(map, "kind"), field) {
            (Some(kind), _) => kind.to_string(),
            (None, "configMap" | "configMapRef" | "configMapKeyRef") => "ConfigMap".to_string(),
            (None, "secret" | "secretRef" | "secretKeyRef" | "imagePullSecrets" | "secrets") => {
                "Secret".to_string()
            }
            (None, "service") => "Service".to_string(),
            _ => return,
        };
        if let Some(name) = map.get_mut("name") {
            self.rename(&kind, name);
        }
    }

    /// `resourceNames` in the rules of a Role, for example `resources: [secrets]`.
    fn update_rbac_rule(&self, map: &mut Mapping) {
        let Some(resources) = map.get("resources").and_then(Value::as_sequence) else {
            return;
        };
        let resources: BTreeSet<String> = resources
            .iter()
            .filter_map(Value::as_str)
            .map(|r| r.split('/').next().unwrap_or(r).to_string())
            .collect();
        let Some(names) = map
            .get_mut("resourceNames")
            .and_then(Value::as_sequence_mut)
        else {
            return;
        };
        for value in names {
            if let Value::String(name) = value
                && self.renamed.iter().any(|(kind, renamed)| {
                    renamed == name && resources.contains(&format!("{}s", kind.to_lowercase()))
                })
            {
                self.tx.rename(name);
            }
        }
    }
}

/// The mapping under `key`, created if it is missing or empty (`labels:`).
fn child_mapping<'a>(map: &'a mut Mapping, key: &str) -> Result<&'a mut Mapping> {
    let child = map.entry(key.into()).or_insert(Value::Null);
    if child.is_null() {
        *child = Value::Mapping(Mapping::new());
    }
    match child {
        Value::Mapping(map) => Ok(map),
        _ => bail!("'{key}' must be a mapping"),
    }
}

/// `renamed` holds the kind and name of every object in the same output, see
/// [`renamable_object`].
pub fn apply_transformers(
    doc: &mut Value,
    target_namespace: &str,
    renamed: &BTreeSet<(String, String)>,
    tx: &Transformers,
) -> Result<()> {
    let own_name_changes = renamable_object(doc).is_some();
    let Some(mapping) = doc.as_mapping_mut() else {
        return Ok(());
    };

    // The contents of these belong to the application, not to Kubernetes
    if !matches!(str_field(mapping, "kind"), Some("ConfigMap" | "Secret")) {
        let references = References {
            renamed,
            namespace: target_namespace,
            tx,
        };
        for (key, value) in mapping.iter_mut() {
            match key.as_str() {
                Some("metadata") | None => {}
                Some(key) => references.update(key, value),
            }
        }
    }

    let cluster_scoped = is_cluster_scoped(mapping);
    let metadata = child_mapping(mapping, "metadata")?;
    if !cluster_scoped {
        metadata.insert("namespace".into(), target_namespace.into());
    }
    if own_name_changes && let Some(Value::String(name)) = metadata.get_mut("name") {
        tx.rename(name);
    }
    for (key, entries) in [
        ("labels", &tx.common_labels),
        ("annotations", &tx.common_annotations),
    ] {
        if let Some(entries) = entries {
            let map = child_mapping(metadata, key)?;
            for (k, v) in entries {
                map.insert(k.as_str().into(), v.as_str().into());
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(docs: &str, tx: &Transformers) -> Vec<Value> {
        let mut docs = crate::yaml::parse_documents(docs).unwrap();
        let renamed = docs.iter().filter_map(renamable_object).collect();
        for doc in &mut docs {
            apply_transformers(doc, "shop", &renamed, tx).unwrap();
        }
        docs
    }

    #[test]
    fn adds_labels_to_an_empty_labels_field() {
        let tx = Transformers {
            common_labels: Some(BTreeMap::from([("team".into(), "web".into())])),
            ..Default::default()
        };
        let docs = apply("kind: ConfigMap\nmetadata:\n  name: x\n  labels:\n", &tx);
        assert_eq!(docs[0]["metadata"]["labels"]["team"], "web");
    }

    #[test]
    fn cluster_scoped_kinds_get_no_namespace() {
        let docs = apply(
            "{apiVersion: rbac.authorization.k8s.io/v1, kind: ClusterRole, metadata: {name: a}}\n\
             ---\n{apiVersion: v1, kind: Service, metadata: {name: b}}\n\
             ---\n{apiVersion: example.com/v1, kind: Node, metadata: {name: c}}\n",
            &Transformers::default(),
        );
        assert!(docs[0]["metadata"].get("namespace").is_none());
        assert_eq!(docs[1]["metadata"]["namespace"], "shop");
        assert_eq!(docs[2]["metadata"]["namespace"], "shop");
    }

    #[test]
    fn renaming_updates_references_to_the_renamed_objects_only() {
        let source = r#"
{kind: ConfigMap, metadata: {name: conf}, data: {secretName: token}}
---
{kind: Secret, metadata: {name: token}}
---
{kind: ServiceAccount, metadata: {name: app}}
---
{kind: Role, metadata: {name: reader}, rules: [{resources: [secrets], resourceNames: [token, other]}]}
---
kind: RoleBinding
metadata: {name: reader}
roleRef: {kind: Role, name: reader}
subjects:
- {kind: ServiceAccount, name: app, namespace: shop}
- {kind: ServiceAccount, name: app, namespace: elsewhere}
---
kind: Deployment
metadata: {name: app}
spec:
  template:
    spec:
      serviceAccountName: app
      imagePullSecrets: [{name: registry}]
      volumes:
      - {name: conf, configMap: {name: conf}}
      - {name: token, secret: {secretName: token}}
      containers:
      - name: app
        envFrom: [{configMapRef: {name: conf}}, {secretRef: {name: external}}]
---
{kind: Namespace, metadata: {name: shop}}
"#;
        let tx = Transformers {
            name_prefix: Some("x-".into()),
            ..Default::default()
        };
        let docs = apply(source, &tx);
        assert_eq!(docs[0]["metadata"]["name"], "x-conf");
        assert_eq!(docs[0]["data"]["secretName"], "token");
        assert_eq!(docs[3]["rules"][0]["resourceNames"][0], "x-token");
        assert_eq!(docs[3]["rules"][0]["resourceNames"][1], "other");
        assert_eq!(docs[4]["roleRef"]["name"], "x-reader");
        assert_eq!(docs[4]["subjects"][0]["name"], "x-app");
        assert_eq!(docs[4]["subjects"][1]["name"], "app");
        let pod = &docs[5]["spec"]["template"]["spec"];
        assert_eq!(pod["serviceAccountName"], "x-app");
        assert_eq!(pod["imagePullSecrets"][0]["name"], "registry");
        assert_eq!(pod["volumes"][0]["name"], "conf");
        assert_eq!(pod["volumes"][0]["configMap"]["name"], "x-conf");
        assert_eq!(pod["volumes"][1]["secret"]["secretName"], "x-token");
        assert_eq!(pod["containers"][0]["name"], "app");
        assert_eq!(
            pod["containers"][0]["envFrom"][0]["configMapRef"]["name"],
            "x-conf"
        );
        assert_eq!(
            pod["containers"][0]["envFrom"][1]["secretRef"]["name"],
            "external"
        );
        assert_eq!(docs[6]["metadata"]["name"], "shop");
    }
}

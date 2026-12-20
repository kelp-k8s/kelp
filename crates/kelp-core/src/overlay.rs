use anyhow::Result;
use serde::Deserialize;
use serde_yaml::Value;
use std::collections::BTreeMap;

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

pub fn apply_transformers(
    doc: &mut Value,
    target_namespace: &str,
    tx: &Transformers,
) -> Result<()> {
    let mapping = match doc.as_mapping_mut() {
        Some(m) => m,
        None => return Ok(()),
    };

    let metadata_key = Value::String("metadata".to_string());
    let metadata = mapping
        .entry(metadata_key)
        .or_insert_with(|| Value::Mapping(Default::default()))
        .as_mapping_mut()
        .unwrap();

    metadata.insert(
        Value::String("namespace".to_string()),
        Value::String(target_namespace.to_string()),
    );

    if let Some(Value::String(name)) = metadata.get_mut(&Value::String("name".to_string())) {
        if let Some(prefix) = &tx.name_prefix {
            if !name.starts_with(prefix) {
                *name = format!("{}{}", prefix, name);
            }
        }
        if let Some(suffix) = &tx.name_suffix {
            if !name.ends_with(suffix) {
                *name = format!("{}{}", name, suffix);
            }
        }
    }

    if let Some(labels) = &tx.common_labels {
        let labels_key = Value::String("labels".to_string());
        let label_map = metadata
            .entry(labels_key)
            .or_insert_with(|| Value::Mapping(Default::default()))
            .as_mapping_mut()
            .unwrap();

        for (k, v) in labels {
            label_map.insert(Value::String(k.clone()), Value::String(v.clone()));
        }
    }

    if let Some(annotations) = &tx.common_annotations {
        let ann_key = Value::String("annotations".to_string());
        let ann_map = metadata
            .entry(ann_key)
            .or_insert_with(|| Value::Mapping(Default::default()))
            .as_mapping_mut()
            .unwrap();

        for (k, v) in annotations {
            ann_map.insert(Value::String(k.clone()), Value::String(v.clone()));
        }
    }

    Ok(())
}

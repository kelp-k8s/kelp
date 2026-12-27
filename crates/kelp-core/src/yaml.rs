//! Bridges two readings of YAML. `serde_yaml` follows YAML 1.2, where `yes` and `0755` are
//! strings. Kubernetes tools follow YAML 1.1, where they are `true` and 493. Manifests are read
//! and written so that `kubectl` sees the same values with and without Kelp in between.

use anyhow::Result;
use serde::Deserialize;
use serde_yaml::{Mapping, Value};
use std::mem::MaybeUninit;
use unsafe_libyaml::{
    YAML_PLAIN_SCALAR_STYLE, YAML_SCALAR_EVENT, YAML_STREAM_END_EVENT, YAML_UTF8_ENCODING,
    yaml_event_delete, yaml_event_t, yaml_parser_delete, yaml_parser_initialize, yaml_parser_parse,
    yaml_parser_set_encoding, yaml_parser_set_input_string, yaml_parser_t,
};

/// Reads every non-empty document the way Kubernetes tools do.
pub fn parse_documents(content: &str) -> Result<Vec<Value>> {
    let content = normalize(content);
    let mut docs = Vec::new();
    for document in serde_yaml::Deserializer::from_str(&content) {
        let value = Value::deserialize(document)?;
        if !value.is_null() {
            docs.push(value);
        }
    }
    Ok(docs)
}

/// Writes a document, quoting the strings that Kubernetes tools would read as something else.
pub fn to_string(doc: &Value) -> Result<String> {
    // serde_yaml cannot be told to quote a string, so mark them and add the quotes afterwards
    const OPEN: &str = "KelpQuoted7f3a9c_";
    const CLOSE: &str = "_7f3a9cKelpQuoted";

    fn mark(value: &mut Value) {
        match value {
            Value::String(s) if legacy_value(s).is_some() => *s = format!("{OPEN}{s}{CLOSE}"),
            Value::Sequence(items) => items.iter_mut().for_each(mark),
            Value::Mapping(map) => {
                *map = std::mem::take(map)
                    .into_iter()
                    .map(|(mut k, mut v)| {
                        mark(&mut k);
                        mark(&mut v);
                        (k, v)
                    })
                    .collect::<Mapping>();
            }
            Value::Tagged(tagged) => mark(&mut tagged.value),
            _ => {}
        }
    }

    let mut doc = doc.clone();
    mark(&mut doc);
    Ok(serde_yaml::to_string(&doc)?
        .replace(OPEN, "\"")
        .replace(CLOSE, "\""))
}

/// Rewrites unquoted YAML 1.1 values, such as `yes`, so that `serde_yaml` reads the same thing.
/// Quoted ones are left alone and stay strings.
pub fn normalize(content: &str) -> String {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut out = String::with_capacity(content.len());
    let mut copied = 0;
    for (end, raw) in plain_scalars(content) {
        let Some(value) = legacy_value(&raw) else {
            continue;
        };
        let Some(start) = end.checked_sub(raw.len()) else {
            continue;
        };
        if start < copied || content.get(start..end) != Some(raw.as_str()) {
            continue;
        }
        out.push_str(&content[copied..start]);
        out.push_str(&value);
        copied = end;
    }
    out.push_str(&content[copied..]);
    out
}

/// What YAML 1.1 reads an unquoted scalar as, when `serde_yaml` would read a string.
fn legacy_value(raw: &str) -> Option<String> {
    match raw {
        "y" | "Y" | "yes" | "Yes" | "YES" | "on" | "On" | "ON" => return Some("true".into()),
        "n" | "N" | "no" | "No" | "NO" | "off" | "Off" | "OFF" => return Some("false".into()),
        _ => {}
    }
    if !raw.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.'))
        || !raw.is_ascii()
        || !is_string(raw)
    {
        return None;
    }
    let number = raw.replace('_', "");
    let (sign, digits) = match number.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", number.strip_prefix('+').unwrap_or(&number)),
    };
    if digits.len() > 1 && digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit()) {
        return match u64::from_str_radix(digits, 8) {
            Ok(octal) => Some(format!("{sign}{octal}")),
            Err(_) => Some(format!("{sign}{}", digits.trim_start_matches('0'))),
        };
    }
    (number != raw && !is_string(&number)).then_some(number)
}

fn is_string(raw: &str) -> bool {
    matches!(serde_yaml::from_str(raw), Ok(Value::String(_)))
}

/// The unquoted, untagged scalars and the byte each one ends at, up to the first syntax
/// error. `serde_yaml` drops this information, so ask the parser it is built on.
fn plain_scalars(content: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut parser = MaybeUninit::<yaml_parser_t>::uninit();
    let parser = parser.as_mut_ptr();
    // SAFETY: the parser is initialized before use, stays in place, and is deleted once.
    // `content` outlives it. Events are read only after a successful parse, then deleted.
    unsafe {
        if yaml_parser_initialize(parser).fail {
            return found;
        }
        yaml_parser_set_encoding(parser, YAML_UTF8_ENCODING);
        yaml_parser_set_input_string(parser, content.as_ptr(), content.len() as u64);
        loop {
            let mut event = MaybeUninit::<yaml_event_t>::uninit();
            let event = event.as_mut_ptr();
            if yaml_parser_parse(parser, event).fail {
                break;
            }
            let kind = (*event).type_;
            if kind == YAML_SCALAR_EVENT {
                let scalar = &(*event).data.scalar;
                if scalar.style == YAML_PLAIN_SCALAR_STYLE && scalar.tag.is_null() {
                    let bytes = std::slice::from_raw_parts(scalar.value, scalar.length as usize);
                    let text = String::from_utf8_lossy(bytes).into_owned();
                    found.push(((*event).end_mark.index as usize, text));
                }
            }
            yaml_event_delete(event);
            if kind == YAML_STREAM_END_EVENT {
                break;
            }
        }
        yaml_parser_delete(parser);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(source: &str) -> String {
        to_string(&parse_documents(source).unwrap()[0]).unwrap()
    }

    #[test]
    fn keeps_quoted_yaml_1_1_values_as_strings() {
        let source = "a: \"yes\"\nb: \"on\"\nc: \"n\"\nd: \"1_000\"\n\"y\": plain\n";
        assert_eq!(round_trip(source), source);
        assert_eq!(round_trip("mode: '0755'\n"), "mode: \"0755\"\n");
    }

    #[test]
    fn reads_unquoted_yaml_1_1_values_like_kubernetes() {
        assert_eq!(
            round_trip("ş: &x yes # yes\nb: [on, No]\nmode: 0755\nbig: 1_000\ntext: yes sir\n"),
            "ş: true\nb:\n- true\n- false\nmode: 493\nbig: 1000\ntext: yes sir\n"
        );
    }

    #[test]
    fn leaves_block_text_and_ordinary_values_alone() {
        let source = "script: |\n  a: yes\n  b: 0755\nversion: 1.2.3\ndate: 2026-01-01\nport: 80\n";
        assert_eq!(round_trip(source), source);
    }
}

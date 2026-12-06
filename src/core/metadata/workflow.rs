use super::Metadata;
use serde_json::Value;
use std::sync::Arc;

pub(crate) struct Workflow {
    pub json: String,
    pub nodes: usize,
    pub model: Option<String>,
}

pub(crate) type Extraction = Result<Arc<Workflow>, ()>;

fn payload<'a>(key: &str, value: &'a str) -> Option<&'a str> {
    if key == "workflow"
        || key.strip_prefix("PNG ").is_some_and(|key| {
            matches!(
                key,
                "tEXt · workflow" | "zTXt · workflow" | "iTXt · workflow"
            )
        })
    {
        Some(value)
    } else if key.starts_with("EXIF ") {
        let (kind, json) = value.trim_start().split_once(':')?;
        kind.trim().eq_ignore_ascii_case("workflow").then_some(json)
    } else {
        None
    }
}

pub(super) fn is_field(key: &str, value: &str) -> bool {
    payload(key, value).is_some()
}

pub(crate) fn extract(metadata: &Metadata) -> Option<Extraction> {
    if metadata.damaged_workflow {
        return Some(Err(()));
    }
    let mut graphs = metadata.fields.iter().filter_map(|(k, v)| payload(k, v));
    let json = graphs.next()?.trim().trim_start_matches('\u{feff}').trim();
    if graphs.next().is_some()
        || json
            .bytes()
            .filter(|b| matches!(b, b',' | b'{' | b'['))
            .take(100_001)
            .count()
            > 100_000
    {
        return Some(Err(()));
    }
    Some(parse(json).map(Arc::new).ok_or(()))
}

fn valid_link(link: &Value) -> bool {
    let id = |v: &Value| v.is_i64() || v.is_u64() || v.is_string();
    if let Some(parts) = link.as_array() {
        return parts.len() == 6 && parts[0].is_number() && parts[1..5].iter().all(id);
    }
    link.get("id").is_some_and(Value::is_number)
        && link.get("type").is_some()
        && ["origin_id", "origin_slot", "target_id", "target_slot"]
            .iter()
            .all(|key| link.get(key).is_some_and(id))
}

fn parse(json: &str) -> Option<Workflow> {
    let graph: Value = serde_json::from_str(json).ok()?;
    let version = graph.get("version")?.as_f64()?;
    if !version.is_finite() || version <= 0. {
        return None;
    }
    let nodes = graph.get("nodes")?.as_array()?;
    if nodes.is_empty()
        || !nodes.iter().all(|n| {
            n.get("id").is_some_and(|id| id.is_i64() || id.is_string())
                && n.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty())
        })
        || graph.get("links").is_some_and(|v| {
            v.as_array()
                .is_none_or(|links| !links.iter().all(valid_link))
        })
    {
        return None;
    }
    let model = nodes.iter().find_map(|node| {
        if !matches!(
            node["type"].as_str()?,
            "CheckpointLoaderSimple" | "UNETLoader"
        ) {
            return None;
        }
        let name = node["widgets_values"].get(0)?.as_str()?;
        Some(name.chars().filter(|c| !c.is_control()).take(180).collect())
    });
    Some(Workflow {
        json: json.to_owned(),
        nodes: nodes.len(),
        model,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extract_only_complete_named_graphs_preserving_original_bytes() {
        let json = r#"{"version":0.4,"nodes":[{"id":1,"type":"CheckpointLoaderSimple","widgets_values":["별.safetensors",18446744073709551617]}],"links":[]}"#;
        for (key, value) in [
            ("PNG iTXt · workflow", json.to_owned()),
            ("EXIF IFD0 · Make", format!("workflow:{json}")),
        ] {
            let mut m = Metadata::default();
            m.add(key, value);
            let workflow = extract(&m).unwrap().ok().unwrap();
            assert_eq!(workflow.json, json);
            assert_eq!(workflow.model.as_deref(), Some("별.safetensors"));
        }
        for bad in [
            "{",
            "null",
            "{}",
            r#"{"version":1,"nodes":[false]}"#,
            r#"{"version":1,"nodes":[{"id":"a","type":"Loader"}],"links":["bad"]}"#,
            &"[".repeat(300),
        ] {
            let mut m = Metadata::default();
            m.add("workflow", bad);
            assert!(matches!(extract(&m), Some(Err(()))));
        }
        let mut m = Metadata::default();
        m.add("PNG tEXt · prompt", json);
        m.add("File name", format!("workflow:{json}"));
        assert!(extract(&m).is_none());
        m.add(
            "workflow",
            format!("{json}{}!", " ".repeat(super::super::FIELD_LIMIT)),
        );
        assert!(matches!(extract(&m), Some(Err(()))));
    }
}

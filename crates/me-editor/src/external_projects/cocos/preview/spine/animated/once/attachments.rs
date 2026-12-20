//! Resolve the current skin after the slot tracks and constraints have run.
use serde_json::Value;

pub(super) fn prepare(data: &mut Value, skin: &str) -> Result<(), String> {
    let skins = data["skins"].as_array().ok_or("Missing Spine skins")?;
    let slots = data["slots"].as_array().ok_or("Missing Spine slots")?;
    if skins.len() > 256 || slots.len() > 256 {
        return Err("Too many Spine skins or slots".into());
    }
    let find = |s: &str| {
        skins
            .iter()
            .find(|v| v["name"] == s)
            .map(|v| &v["attachments"])
    };
    let selected = find(skin).ok_or("Missing Spine skin")?;
    let fallback = find("default").unwrap_or(&Value::Null);
    let mut hide = Vec::new();
    for (i, slot) in slots.iter().enumerate() {
        let (Some(name), Some(key)) = (slot["name"].as_str(), slot["attachment"].as_str()) else {
            continue;
        };
        match selected[name].get(key).or_else(|| fallback[name].get(key)) {
            // Reference geometry is consumed by constraints, never drawn.
            Some(a) if matches!(a["type"].as_str(), Some("path" | "point" | "boundingbox")) => {
                hide.push(i);
            }
            // A slot can exist only for a different outfit. A key absent
            // from every skin still reaches setup and reports an error.
            None if skins
                .iter()
                .any(|s| s["attachments"][name][key].is_object()) =>
            {
                hide.push(i);
            }
            _ => {}
        }
    }
    for i in hide {
        data["slots"][i]["attachment"] = Value::Null;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn select_current_skin_preserve_default_and_report_unknown_keys() {
        let mut data = json!({
            "skins": [
                {"name":"default","attachments":{"body":{"shirt":{}}}},
                {"name":"blue","attachments":{"ears":{"floppy":{}}}},
                {"name":"red","attachments":{"arm":{"ref":{"type":"path"}}}}
            ],
            "slots":[
                {"name":"ears","attachment":"floppy"},
                {"name":"body","attachment":"shirt"},
                {"name":"arm","attachment":"ref"},
                {"name":"missing","attachment":"unknown"}
            ]
        });
        let mut blue = data.clone();
        prepare(&mut blue, "blue").unwrap();
        assert_eq!(blue["slots"][0]["attachment"], "floppy");
        prepare(&mut data, "red").unwrap();
        assert!(data["slots"][0]["attachment"].is_null());
        assert_eq!(data["slots"][1]["attachment"], "shirt");
        assert!(data["slots"][2]["attachment"].is_null());
        assert_eq!(data["slots"][3]["attachment"], "unknown");
        assert!(prepare(&mut data, "yellow").is_err());
    }
}

//! Ordered constraints for a single render at the beginning of a Spine 3.8 clip.
//! The regular multi-frame sampler continues to reject unsupported timelines.
use super::{ik, portrait_path, portrait_transform};
use serde_json::Value;
use std::collections::HashSet;

pub(super) struct Constraints(Vec<(u64, &'static str, Value)>);

fn initial_ik(item: &mut Value, keys: Value) -> Result<(), String> {
    let mut previous = 0.;
    let mut initial = None;
    for key in keys
        .as_array()
        .filter(|k| !k.is_empty() && k.len() <= 4096)
        .ok_or("Invalid portrait IK track")?
    {
        let time = key
            .get("time")
            .map_or(Some(0.), Value::as_f64)
            .ok_or("Invalid portrait IK time")?;
        if !key.is_object() || !time.is_finite() || time < previous {
            return Err("Unordered portrait IK timeline".into());
        }
        if time == 0. {
            initial = Some(key);
        }
        previous = time;
    }
    if let Some(key) = initial {
        // Spine key defaults differ from the setup constraint. E.g. a key
        // with no mix value explicitly restores full strength at time zero.
        for (name, default) in [
            ("mix", Value::from(1.)),
            ("softness", Value::from(0.)),
            ("bendPositive", Value::from(true)),
            ("compress", Value::from(false)),
            ("stretch", Value::from(false)),
        ] {
            item[name] = key.get(name).cloned().unwrap_or(default);
        }
    }
    Ok(())
}

impl Constraints {
    pub(super) fn extract(data: &mut Value, animation: &str) -> Result<Self, String> {
        let groups = data["animations"][animation]
            .as_object_mut()
            .ok_or("Missing Spine animation")?;
        let mut timeline = match groups.remove("ik") {
            None | Some(Value::Null) => Default::default(),
            Some(Value::Object(tracks)) if tracks.len() <= 32 => tracks,
            _ => return Err("Invalid or too many portrait IK tracks".into()),
        };
        let mut entries = Vec::new();
        for group in ["ik", "transform", "path"] {
            let mut names = HashSet::new();
            let items = data.get_mut(group).map(Value::take);
            let constraints = match items {
                None | Some(Value::Null) => continue,
                Some(Value::Array(items)) if items.len() + entries.len() <= 32 => items,
                _ => return Err("Invalid or too many portrait constraints".into()),
            };
            for mut item in constraints {
                let name = item["name"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("Missing portrait constraint name")?;
                if !names.insert(name.to_string()) {
                    return Err("Duplicate portrait constraint name".into());
                }
                let order = item
                    .get("order")
                    .map_or(Some(0), Value::as_u64)
                    .ok_or("Invalid portrait constraint order")?;
                if group == "ik"
                    && let Some(keys) = timeline.remove(name)
                {
                    initial_ik(&mut item, keys)?;
                }
                entries.push((order, group, item));
            }
        }
        if !timeline.is_empty() {
            return Err("Unknown portrait IK timeline".into());
        }
        entries.sort_by_key(|e| e.0);
        if entries.iter().enumerate().any(|(i, e)| i as u64 != e.0) {
            return Err("Ambiguous or missing portrait constraint order".into());
        }
        if !entries.is_empty()
            && data["bones"]
                .as_array()
                .is_none_or(|bones| bones.len() > 256)
        {
            return Err("Invalid or too many portrait bones".into());
        }
        Ok(Self(entries))
    }

    pub(super) fn solve(&self, data: &mut Value, skin: &str) -> Result<(), String> {
        for (_, group, item) in &self.0 {
            match *group {
                "ik" => {
                    // Each pass sees the already solved local transforms.
                    // Reindex this single chain for the existing IK solver.
                    let mut one = item.clone();
                    one["order"] = 0.into();
                    data["ik"] = Value::Array(vec![one]);
                    let rig = ik::Rig::extract(data)?.ok_or("Missing portrait IK")?;
                    rig.solve(
                        data["bones"]
                            .as_array_mut()
                            .ok_or("Missing portrait bones")?,
                    )?;
                }
                "transform" => portrait_transform::apply(data, item)?,
                "path" => portrait_path::apply(data, skin, item)?,
                _ => unreachable!(),
            }
        }
        // A path attachment supplies geometry to constraints. It has no
        // texture of its own, so hide it only once every solver has run.
        if self.0.iter().any(|(_, group, _)| *group == "path") {
            let skins = data["skins"].as_array().ok_or("Missing path skins")?;
            let find = |name: &str| {
                skins
                    .iter()
                    .find(|s| s["name"] == name)
                    .map(|s| &s["attachments"])
            };
            let selected = find(skin).ok_or("Missing path skin")?;
            let default = find("default").unwrap_or(&Value::Null);
            let mut hide = Vec::new();
            for (i, slot) in data["slots"]
                .as_array()
                .ok_or("Missing path slots")?
                .iter()
                .enumerate()
            {
                if let (Some(name), Some(key)) =
                    (slot["name"].as_str(), slot["attachment"].as_str())
                {
                    let attachment = selected[name].get(key).unwrap_or(&default[name][key]);
                    if attachment["type"] == "path" {
                        hide.push(i);
                    }
                }
            }
            for index in hide {
                data["slots"][index]["attachment"] = Value::Null;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn portrait_takes_the_initial_ik_key_and_checks_global_order() {
        let mut data = json!({
            "bones":[{"name":"root"},{"name":"arm","parent":"root"},{"name":"target","parent":"root","y":10}],
            "ik":[{"name":"point","bones":["arm"],"target":"target","order":1}],
            "transform":[{"name":"follow","bones":["target"],"target":"root","order":0,"y":10}],
            "animations":{"go":{"ik":{"point":[{"mix":0},{"time":1}]}}}
        });
        let mut bad = data.clone();
        bad["ik"][0]["order"] = 0.into();
        assert!(Constraints::extract(&mut bad, "go").is_err());
        let constraints = Constraints::extract(&mut data, "go").unwrap();
        assert_eq!(constraints.0[0].1, "transform");
        constraints.solve(&mut data, "default").unwrap();
        assert!(data["bones"][1]["rotation"].is_null());
        assert!(data["animations"]["go"].get("ik").is_none());
    }
}

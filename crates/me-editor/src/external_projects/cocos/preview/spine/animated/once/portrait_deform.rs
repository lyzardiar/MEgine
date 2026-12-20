//! Resolve deform attachments for one-frame portraits and sampled composites.
#[path = "deform_track.rs"]
mod deform_track;
pub(super) use deform_track::Track;
use serde_json::{Map, Value};

const MAX_WORK: usize = 131_072;

fn charge(remaining: &mut usize, count: usize) -> Result<(), String> {
    *remaining = remaining
        .checked_sub(count)
        .ok_or("Spine portrait deform exceeds sampling limits")?;
    Ok(())
}

fn object(value: &Value) -> Result<&Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| "Invalid Spine deform timeline group".into())
}

fn index(value: &Value) -> Result<usize, String> {
    value
        .as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| "Invalid Spine deform index".into())
}

fn scalar(value: &Value) -> Result<f64, String> {
    value
        .as_f64()
        .filter(|&v| (v as f32).is_finite())
        .ok_or_else(|| "Invalid Spine deform coordinate".into())
}

fn initial_key<'a>(raw: &'a Value, remaining: &mut usize) -> Result<Option<&'a Value>, String> {
    let frames = raw
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or("Invalid Spine deform keys")?;
    charge(remaining, frames.len())?;
    let mut initial = None;
    let mut previous = 0.0;
    for key in frames {
        let time = key
            .get("time")
            .map(|v| v.as_f64().ok_or("Invalid Spine deform time"))
            .transpose()?
            .unwrap_or(0.);
        if !key.is_object() || !time.is_finite() || time < previous {
            return Err("Unordered or invalid Spine deform key".into());
        }
        if time == 0. {
            initial = Some(key);
        }
        previous = time;
    }
    Ok(initial)
}

// Deform offsets address a flat stream of x,y pairs. Weighted geometry stores
// one such pair per influence, interleaved with counts, bone indices and weights.
fn positions(attachment: &Value, vertices: &[Value], bones: usize) -> Result<Vec<usize>, String> {
    let pairs = match attachment["type"].as_str() {
        Some("mesh") => {
            let uvs = attachment["uvs"]
                .as_array()
                .filter(|v| v.len() % 2 == 0)
                .ok_or("Invalid deform mesh UVs")?;
            uvs.len() / 2
        }
        Some("path" | "boundingbox" | "clipping") => index(&attachment["vertexCount"])?,
        _ => return Err("Unsupported Spine deform attachment".into()),
    };
    if !(1..=1024).contains(&pairs) {
        return Err("Spine deform vertex count exceeds limits".into());
    }
    if vertices.len() == pairs * 2 {
        return Ok((0..vertices.len()).collect());
    }
    let mut coordinates = Vec::new();
    let mut cursor = 0;
    for _ in 0..pairs {
        let count = index(
            vertices
                .get(cursor)
                .ok_or("Truncated deform influence count")?,
        )?;
        if !(1..=32).contains(&count) {
            return Err("Invalid Spine deform influence count".into());
        }
        cursor += 1;
        let end = cursor + 4 * count;
        for (i, group) in vertices
            .get(cursor..end)
            .ok_or("Truncated Spine deform influences")?
            .chunks_exact(4)
            .enumerate()
        {
            if index(&group[0])? >= bones || !(0.0..=1.0).contains(&scalar(&group[3])?) {
                return Err("Invalid Spine deform influence".into());
            }
            let x = cursor + i * 4 + 1;
            coordinates.extend([x, x + 1]);
        }
        cursor = end;
    }
    if cursor != vertices.len() {
        return Err("Trailing Spine deform influence data".into());
    }
    Ok(coordinates)
}

fn changes(
    attachment: &Value,
    key: &Value,
    bones: usize,
    remaining: &mut usize,
) -> Result<Vec<(usize, f64)>, String> {
    let Some(deltas) = key.get("vertices") else {
        // Missing vertices reset both weighted and unweighted geometry to setup.
        return Ok(Vec::new());
    };
    let deltas = deltas.as_array().ok_or("Invalid Spine deform deltas")?;
    let vertices = attachment["vertices"]
        .as_array()
        .ok_or("Missing Spine deform geometry")?;
    charge(remaining, vertices.len())?;
    charge(remaining, deltas.len())?;
    let positions = positions(attachment, vertices, bones)?;
    let offset = key.get("offset").map(index).transpose()?.unwrap_or(0);
    let indices = positions
        .get(offset..)
        .and_then(|tail| tail.get(..deltas.len()))
        .ok_or("Spine deform outside vertex coordinates")?;
    indices
        .iter()
        .zip(deltas)
        .map(|(&idx, delta)| {
            let value = scalar(&vertices[idx])? + scalar(delta)?;
            if !(value as f32).is_finite() {
                return Err("Spine deformed coordinate exceeds numeric limits".into());
            }
            Ok((idx, value))
        })
        .collect()
}

struct Target<'a> {
    owner: usize,
    slot: &'a str,
    name: &'a str,
    geometry: &'a Value,
}

fn visit(
    data: &Value,
    skin: &str,
    animation: &str,
    mut read: impl FnMut(Target<'_>, &Value, usize, &mut usize) -> Result<(), String>,
) -> Result<(), String> {
    let groups = data["animations"][animation]
        .as_object()
        .ok_or("Missing Spine animation")?;
    let Some(deform) = groups.get("deform") else {
        return Ok(());
    };
    let skins = data["skins"]
        .as_array()
        .filter(|s| s.len() <= 256)
        .ok_or("Invalid Spine skins")?;
    let find = |name: &str| skins.iter().position(|s| s["name"] == name);
    let selected = find(skin).ok_or("Missing selected Spine skin")?;
    let selected_attachments = &skins[selected]["attachments"];
    let bones = data["bones"].as_array().map_or(0, Vec::len);
    let mut remaining = MAX_WORK;
    // A selected skin can fall back to default on a per-attachment basis.
    for (name, slots) in object(deform)? {
        charge(&mut remaining, 1)?;
        if name != skin && name != "default" {
            continue;
        }
        let owner = find(name).ok_or("Missing Spine deform skin")?;
        for (slot, attachments) in object(slots)? {
            charge(&mut remaining, 1)?;
            for (name, frames) in object(attachments)? {
                charge(&mut remaining, 1)?;
                if owner != selected && selected_attachments[slot].get(name).is_some() {
                    continue;
                }
                let target = skins[owner]["attachments"][slot]
                    .get(name)
                    .ok_or("Missing Spine deform attachment")?;
                read(
                    Target {
                        owner,
                        slot,
                        name,
                        geometry: target,
                    },
                    frames,
                    bones,
                    &mut remaining,
                )
                .map_err(|e| format!("{slot}/{name}: {e}"))?;
            }
        }
    }
    Ok(())
}

pub(super) fn apply(data: &mut Value, skin: &str, animation: &str) -> Result<(), String> {
    let mut edits = Vec::new();
    visit(data, skin, animation, |target, frames, bones, remaining| {
        if let Some(key) = initial_key(frames, remaining)? {
            let patch = changes(target.geometry, key, bones, remaining)?;
            if !patch.is_empty() {
                edits.push((
                    target.owner,
                    target.slot.to_owned(),
                    target.name.to_owned(),
                    patch,
                ));
            }
        }
        Ok(())
    })?;
    for (owner, slot, attachment, patch) in edits {
        let vertices = &mut data["skins"][owner]["attachments"][slot][attachment]["vertices"];
        for (idx, value) in patch {
            vertices[idx] = value.into();
        }
    }
    data["animations"][animation]
        .as_object_mut()
        .unwrap()
        .remove("deform");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn skeleton(attachment: Value, frames: Value) -> Value {
        json!({"bones":[{"name":"a"},{"name":"b"}], "skins":[{"name":"default","attachments":{"s":{"a":attachment}}}],
            "animations":{"portrait":{"deform":{"default":{"s":{"a":frames}}}}, "walk":{"deform":{}}}})
    }

    fn mesh() -> Value {
        json!({"type":"mesh","uvs":[0,0,1,0,0,1],"vertices":[10,20,30,40,50,60]})
    }

    #[test]
    fn sparse_unweighted_offsets_use_setup_and_last_exact_zero_key() {
        let mut data = skeleton(
            mesh(),
            json!([{"vertices":[99]}, {"time":0,"offset":1,"vertices":[-2,4]},
            {"time":1e-50,"vertices":[200]}]),
        );
        apply(&mut data, "default", "portrait").unwrap();
        let v = &data["skins"][0]["attachments"]["s"]["a"]["vertices"];
        assert_eq!(v, &json!([10, 18.0, 34.0, 40, 50, 60]));
        assert!(data["animations"]["portrait"].get("deform").is_none());
        assert_eq!(data["animations"]["walk"]["deform"], json!({}));
    }

    #[test]
    fn weighted_path_changes_xy_per_influence_even_across_vertex_boundary() {
        let path = json!({"type":"path","vertexCount":2,"vertices":[2,0,10,20,0.6,1,30,40,0.4,1,1,50,60,1]});
        let mut data = skeleton(path, json!([{"offset":1,"vertices":[1,2,3,4]}]));
        apply(&mut data, "default", "portrait").unwrap();
        assert_eq!(
            data["skins"][0]["attachments"]["s"]["a"]["vertices"],
            json!([2, 0, 10, 21.0, 0.6, 1, 32.0, 43.0, 0.4, 1, 1, 54.0, 60, 1])
        );
    }

    #[test]
    fn no_shape_and_pre_first_key_keep_setup_vertices() {
        for frames in [
            json!([{"vertices":[1]},{}]),
            json!([{"time":0.1,"vertices":[1]}]),
        ] {
            let mut data = skeleton(mesh(), frames);
            apply(&mut data, "default", "portrait").unwrap();
            assert_eq!(data["skins"][0]["attachments"]["s"]["a"], mesh());
        }
    }

    #[test]
    fn only_the_resolved_attachment_owner_receives_the_deform() {
        let mut data = skeleton(mesh(), json!([{"vertices":[100]}]));
        data["skins"][0]["attachments"]["s"]["fallback"] = mesh();
        data["skins"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":"winter","attachments":{"s":{"a":mesh()}}}));
        let deform = &mut data["animations"]["portrait"]["deform"];
        deform["winter"] = json!({"s":{"a":[{"vertices":[1]}]}});
        deform["summer"] = json!({"s":{"a":[{"vertices":[9]}]}});
        deform["default"]["s"]["fallback"] = json!([{"vertices":[2]}]);
        apply(&mut data, "winter", "portrait").unwrap();
        assert_eq!(data["skins"][0]["attachments"]["s"]["a"], mesh());
        assert_eq!(
            data["skins"][0]["attachments"]["s"]["fallback"]["vertices"][0],
            json!(12.0)
        );
        assert_eq!(
            data["skins"][1]["attachments"]["s"]["a"]["vertices"][0],
            json!(11.0)
        );
    }

    #[test]
    fn malformed_geometry_offsets_and_keys_fail_before_mutation() {
        for (attachment, frames) in [
            (
                mesh(),
                json!([{"offset":18446744073709551615u64,"vertices":[1]}]),
            ),
            (mesh(), json!([{"offset":5,"vertices":[1,2]}])),
            (mesh(), json!([{"time":1},{"time":0}])),
            (
                json!({"type":"path","vertexCount":1,"vertices":[2,0,1,2,1]}),
                json!([{"vertices":[1]}]),
            ),
            (
                json!({"type":"path","vertexCount":1025,"vertices":[]}),
                json!([{"vertices":[1]}]),
            ),
            (
                json!({"type":"path","vertexCount":1,"vertices":[1,2,1,2,1]}),
                json!([{"vertices":[1]}]),
            ),
        ] {
            let mut data = skeleton(attachment, frames);
            let original = data.clone();
            assert!(apply(&mut data, "default", "portrait").is_err());
            assert_eq!(data, original);
        }
    }
}

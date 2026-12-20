//! Bake an open, constant-speed Spine 3.8 path into the initial local pose.
//! The caller has already sampled the slot, deformed vertices and earlier constraints.
use super::super::super::{affine, inherited};
use glam::{Mat4, Vec2, Vec4};
use serde_json::Value;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

fn xy(v: Vec4) -> Vec2 {
    v.truncate().truncate()
}

fn scalar(v: &Value) -> Result<f32, String> {
    v.as_f64()
        .map(|x| x as f32)
        .filter(|x| x.is_finite())
        .ok_or_else(|| "Invalid Spine path number".into())
}

fn field(v: &Value, key: &str, default: f32) -> Result<f32, String> {
    v.get(key).map_or(Ok(default), scalar)
}

fn index(v: &Value) -> Result<usize, String> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| "Invalid Spine path index".into())
}

fn vertices(
    path: &Value,
    target: usize,
    world: &[Mat4],
    driven: &[bool],
) -> Result<Vec<Vec2>, String> {
    let count = index(&path["vertexCount"])?;
    if !(6..=384).contains(&count) || count % 3 != 0 {
        return Err("Invalid or excessive Spine path vertex count".into());
    }
    let raw = path["vertices"]
        .as_array()
        .ok_or("Missing Spine path vertices")?;
    let weighted = raw.len() != count * 2;
    let mut values = raw.iter();
    let mut next = || values.next().ok_or("Truncated Spine path");
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        let n = if weighted { index(next()?)? } else { 1 };
        if !(1..=32).contains(&n) {
            return Err("Invalid Spine path influence count".into());
        }
        let mut point = Vec2::ZERO;
        let mut total = 0.;
        for _ in 0..n {
            let i = if weighted { index(next()?)? } else { target };
            let matrix = world.get(i).ok_or("Unknown Spine path influence")?;
            if driven[i] {
                return Err("Cyclic Spine path influence".into());
            }
            let p = Vec2::new(scalar(next()?)?, scalar(next()?)?);
            let w = if weighted { scalar(next()?)? } else { 1. };
            if !(0.0..=1.0).contains(&w) {
                return Err("Invalid Spine path weight".into());
            }
            point += matrix.transform_point3(p.extend(0.)).truncate() * w;
            total += w;
        }
        if !point.is_finite() || (total - 1.).abs() > 0.01 {
            return Err("Invalid weighted Spine path point".into());
        }
        points.push(point);
    }
    if values.next().is_some() {
        return Err("Trailing Spine path vertices".into());
    }
    Ok(points)
}

// Evaluate the position and tangent together with de Casteljau subdivision.
fn cubic(p: &[Vec2], t: f32) -> (Vec2, Vec2) {
    let middle = p[1].lerp(p[2], t);
    let a = p[0].lerp(p[1], t).lerp(middle, t);
    let b = middle.lerp(p[2].lerp(p[3], t), t);
    (a.lerp(b, t), b - a)
}

fn lengths<const N: usize>(p: &[Vec2]) -> [f32; N] {
    let mut previous = p[0];
    let mut distance = 0.;
    std::array::from_fn(|i| {
        let current = cubic(p, (i + 1) as f32 / N as f32).0;
        distance += previous.distance(current);
        previous = current;
        distance
    })
}

fn locate(ends: &[f32], distance: f32) -> Result<(usize, f32), String> {
    let i = ends
        .partition_point(|&end| end < distance)
        .min(ends.len() - 1);
    let start = if i == 0 { 0. } else { ends[i - 1] };
    if ends[i] <= start || !ends[i].is_finite() {
        return Err("Degenerate Spine path segment".into());
    }
    Ok((i, (distance - start) / (ends[i] - start)))
}

fn sample(
    points: &[Vec2],
    position: f32,
    spacing: f32,
    count: usize,
) -> Result<Vec<(Vec2, Vec2)>, String> {
    // The first and last handles are unused on an open path. Spine 3.8
    // estimates curve proportions with four chords, then inverts distance
    // within the selected cubic using a finer ten-chord table.
    let mut total = 0.;
    let mut ends = Vec::new();
    let mut tables = Vec::new();
    for curve in points[1..points.len() - 1].windows(4).step_by(3) {
        let length = lengths::<4>(curve)[3];
        if length <= 0. || !length.is_finite() {
            return Err("Degenerate Spine path curve".into());
        }
        total += length;
        ends.push(total);
        tables.push(lengths::<10>(curve));
    }
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        let distance = (position + i as f32 * spacing) * total;
        if !distance.is_finite() {
            return Err("Invalid Spine path distance".into());
        }
        let d = distance.clamp(0., total);
        let (curve, fraction) = locate(&ends, d)?;
        let p = &points[1 + curve * 3..];
        let table = &tables[curve];
        let (segment, part) = locate(table, fraction * table[9])?;
        let (point, tangent) = cubic(p, (segment as f32 + part) * 0.1);
        let dir = tangent
            .try_normalize()
            .ok_or("Undefined Spine path tangent")?;
        samples.push((point + dir * (distance - d), dir));
    }
    Ok(samples)
}

// The setup renderer reconstructs each child from its *solved* parent.
// Preserve both transformed axes (including reflection and induced shear).
fn local_pose(parent: Mat4, solved: Mat4, bone: &Value) -> Result<[f32; 6], String> {
    let det = parent.determinant().abs();
    let scale = parent
        .x_axis
        .length_squared()
        .max(parent.y_axis.length_squared());
    if !det.is_finite() || det <= f32::EPSILON * scale || det < f32::MIN_POSITIVE {
        return Err("Singular Spine path parent".into());
    }
    let local = parent.inverse() * solved;
    let old_x = field(bone, "scaleX", 1.)?;
    let old_y = field(bone, "scaleY", 1.)?;
    let x = xy(local.x_axis) * old_x.signum();
    let y = xy(local.y_axis) * old_y.signum();
    let sx = x.length().copysign(old_x);
    let sy = y.length().copysign(old_y);
    let shear = field(bone, "shearX", 0.)?;
    let angle = x.y.atan2(x.x).to_degrees() - shear;
    let shear_y = shear + (-x.dot(y)).atan2(x.perp_dot(y)).to_degrees();
    let pose = [local.w_axis.x, local.w_axis.y, angle, sx, sy, shear_y];
    if sx == 0. || sy == 0. || !pose.iter().all(|v| v.is_finite()) {
        return Err("Invalid Spine path local transform".into());
    }
    Ok(pose)
}

pub(super) fn apply(data: &mut Value, skin: &str, constraint: &Value) -> Result<(), String> {
    let name = constraint["target"]
        .as_str()
        .ok_or("Missing Spine path target")?;
    let slot = data["slots"]
        .as_array()
        .filter(|s| s.len() <= 256)
        .and_then(|slots| slots.iter().find(|s| s["name"] == name))
        .ok_or("Unknown Spine path target")?;
    let key = match slot.get("attachment") {
        Some(Value::String(s)) => s.as_str(),
        None | Some(Value::Null) => return Ok(()),
        _ => return Err("Invalid Spine path attachment name".into()),
    };
    let skins = data["skins"]
        .as_array()
        .filter(|s| s.len() <= 256)
        .ok_or("Invalid Spine path skins")?;
    let find = |s: &str| skins.iter().find(|item| item["name"] == s);
    let selected = find(skin).ok_or("Unknown Spine path skin")?;
    let path = selected["attachments"][name]
        .get(key)
        .or_else(|| find("default")?["attachments"][name].get(key))
        .ok_or("Missing Spine path attachment")?;
    // A slot may be switched to a drawable attachment at frame zero.
    if path["type"] != "path" {
        return Ok(());
    }
    if path
        .get("closed")
        .is_some_and(|v| v.as_bool() != Some(false))
        || path
            .get("constantSpeed")
            .is_some_and(|v| v.as_bool() != Some(true))
        || constraint
            .get("skin")
            .is_some_and(|v| v.as_bool() != Some(false))
        || constraint
            .get("positionMode")
            .is_some_and(|v| v != "percent")
        || constraint["spacingMode"] != "percent"
    {
        return Err(
            "Expected an open constant-speed Spine path with percent spacing and position".into(),
        );
    }
    let stretch = match constraint.get("rotateMode") {
        None => false,
        Some(v) if v == "tangent" => false,
        Some(v) if v == "chainScale" => true,
        _ => return Err("Unsupported Spine path rotation mode".into()),
    };
    let spacing = field(constraint, "spacing", 0.)?;
    let position = field(constraint, "position", 0.)?;
    let rotate = field(constraint, "rotateMix", 1.)?;
    let translate = field(constraint, "translateMix", 1.)?;
    if spacing < 0.
        || (stretch && spacing == 0.)
        || !(0.0..=1.0).contains(&rotate)
        || !(0.0..=1.0).contains(&translate)
    {
        return Err("Invalid Spine path spacing or mix".into());
    }

    let bones = data["bones"]
        .as_array()
        .filter(|a| a.len() <= 256)
        .ok_or("Invalid Spine path bones")?;
    let mut world = Vec::with_capacity(bones.len());
    let mut parents = Vec::with_capacity(bones.len());
    let mut names = HashMap::new();
    for (i, bone) in bones.iter().enumerate() {
        let name = bone["name"]
            .as_str()
            .ok_or("Missing Spine path bone name")?;
        let parent = match bone.get("parent") {
            None if i == 0 => None,
            Some(Value::String(s)) => Some(
                *names
                    .get(s.as_str())
                    .ok_or("Invalid Spine path hierarchy")?,
            ),
            _ => return Err("Invalid Spine path root".into()),
        };
        if names.insert(name, i).is_some()
            || bone.get("skin").is_some_and(|v| v.as_bool() != Some(false))
        {
            return Err("Duplicate or skin-dependent Spine path bone".into());
        }
        let base = parent.map_or(Mat4::IDENTITY, |j| world[j]);
        let matrix = inherited(base, bone)
            .filter(|m| m.is_finite())
            .ok_or("Invalid Spine path transform")?;
        world.push(matrix);
        parents.push(parent);
    }
    let resolve = |key: &Value| {
        key.as_str()
            .and_then(|s| names.get(s))
            .copied()
            .ok_or("Unknown Spine path bone")
    };
    let target = resolve(&slot["bone"])?;
    let chain = constraint["bones"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= bones.len())
        .ok_or("Invalid Spine path chain")?;
    let mut indices = Vec::with_capacity(chain.len());
    for key in chain {
        let i = resolve(key)?;
        if parents[i].is_none()
            || (!indices.is_empty() && parents[i].as_ref() != indices.last())
            || bones[i].get("transform").is_some_and(|v| v != "normal")
        {
            return Err("Expected a contiguous Spine path chain with normal inheritance".into());
        }
        indices.push(i);
    }
    let mut driven = vec![false; bones.len()];
    for (i, &parent) in parents.iter().enumerate() {
        driven[i] = i == indices[0] || parent.is_some_and(|p| driven[p]);
    }
    if driven[target] {
        return Err("Cyclic Spine path target".into());
    }
    let points = vertices(path, target, &world, &driven)?;
    let samples = sample(
        &points,
        position,
        spacing,
        indices.len() + usize::from(stretch),
    )?;
    let offset =
        field(constraint, "rotation", 0.)?.to_radians() * world[target].determinant().signum();
    let mut parent = world[parents[indices[0]].unwrap()];
    let mut edits = Vec::with_capacity(indices.len());
    for (k, &i) in indices.iter().enumerate() {
        let (point, tangent) = samples[k];
        let mut x = xy(world[i].x_axis);
        let y = xy(world[i].y_axis);
        let origin = xy(world[i].w_axis).lerp(point, translate);
        let direction = if stretch {
            let chord = samples[k + 1].0 - point;
            let length = field(&bones[i], "length", 0.)? * x.length();
            if length <= 1e-5 || !length.is_finite() {
                return Err("Invalid Spine chainScale bone length".into());
            }
            x *= 1. + rotate * (chord.length() / length - 1.);
            chord
        } else {
            tangent
        };
        // Keep the sign of exact half-turns when only partially mixed.
        let mut angle = (direction.y.atan2(direction.x) - x.y.atan2(x.x) + offset) % TAU;
        if angle > PI {
            angle -= TAU;
        } else if angle < -PI {
            angle += TAU;
        }
        let turn = Vec2::from_angle(rotate * angle);
        let solved = affine(turn.rotate(x), turn.rotate(y), origin);
        edits.push((i, local_pose(parent, solved, &bones[i])?));
        parent = solved;
    }
    for (i, pose) in edits {
        for (key, value) in ["x", "y", "rotation", "scaleX", "scaleY", "shearY"]
            .into_iter()
            .zip(pose)
        {
            data["bones"][i][key] = value.into();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> (Value, Value) {
        let data = json!({
            "bones":[
                {"name":"root", "x":7, "y":-3},
                {"name":"base","parent":"root","scaleX":-2,"scaleY":0.5},
                {"name":"a","parent":"base","length":1,"shearX":10},
                {"name":"b","parent":"a","length":1,"x":1},
                {"name":"handle","parent":"root","x":2}
            ],
            "slots":[{"name":"rail","bone":"root","attachment":"arc"}],
            "skins":[
                {"name":"default","attachments":{"rail":{"arc":{
                    "type":"path","vertexCount":6,
                    "vertices":[-1,0, 0,0, 0,4, 4,4, 4,0, 5,0]
                }}}},
                {"name":"alt","attachments":{}}
            ]
        });
        let constraint = json!({
            "target":"rail", "bones":["a","b"], "spacingMode":"percent", "spacing":0.5
        });
        (data, constraint)
    }

    fn chain(data: &Value) -> [Mat4; 2] {
        let mut world = Mat4::IDENTITY;
        let mut result = [world; 2];
        for i in 0..4 {
            world = inherited(world, &data["bones"][i]).unwrap();
            if i >= 2 {
                result[i - 2] = world;
            }
        }
        result
    }

    fn near(actual: Vec2, expected: Vec2) {
        assert!(
            actual.distance(expected) < 0.0001,
            "{actual:?} != {expected:?}"
        );
    }

    #[test]
    fn tangent_uses_active_attachment_with_default_skin_fallback() {
        let (mut data, constraint) = fixture();
        apply(&mut data, "alt", &constraint).unwrap();
        let [a, b] = chain(&data);
        near(xy(a.w_axis), Vec2::new(7., -3.));
        near(xy(a.x_axis).normalize(), Vec2::Y);
        near(xy(b.w_axis), Vec2::new(9., 0.));
        near(xy(b.x_axis).normalize(), Vec2::X);
        assert!(a.determinant() < 0. && b.determinant() < 0.);
        assert_eq!(data["slots"][0]["attachment"], "arc");
    }

    #[test]
    fn weighted_chain_scale_lands_tips_on_curve_through_mirrored_parent() {
        let (mut data, mut constraint) = fixture();
        // Blending root with a translated handle shifts the whole arc by one.
        let mut weights = Vec::new();
        for (x, y) in [(-1, 0), (0, 0), (0, 4), (4, 4), (4, 0), (5, 0)] {
            weights.extend([
                json!(2),
                json!(0),
                json!(x),
                json!(y),
                json!(0.5),
                json!(4),
                json!(x),
                json!(y),
                json!(0.5),
            ]);
        }
        data["skins"][1]["attachments"]["rail"]["arc"] =
            json!({"type":"path","vertexCount":6,"vertices":weights});
        constraint["rotateMode"] = "chainScale".into();
        apply(&mut data, "alt", &constraint).unwrap();
        let [a, b] = chain(&data);
        near(xy(a.w_axis), Vec2::new(8., -3.));
        near(xy(a.w_axis + a.x_axis), xy(b.w_axis));
        near(xy(b.w_axis), Vec2::new(10., 0.));
        near(xy(b.w_axis + b.x_axis), Vec2::new(12., -3.));
    }

    #[test]
    fn constant_speed_uses_distance_across_cubics_and_extends_open_ends() {
        let points = [99., 0., 1., 2., 3., 5., 7., 9., 99.].map(|x| Vec2::X * x);
        let samples = sample(&points, -0.25, 0.5, 4).unwrap();
        for ((p, dir), x) in samples.into_iter().zip([-2.25, 2.25, 6.75, 11.25]) {
            near(p, Vec2::X * x);
            near(dir, Vec2::X);
        }
    }

    #[test]
    fn unsupported_or_invalid_paths_fail_before_editing_bones() {
        let (data, mut constraint) = fixture();
        for (key, value) in [
            ("closed", json!(true)),
            ("constantSpeed", json!(false)),
            ("vertexCount", json!(100000)),
            ("vertices", json!([1, 2, 0, 0, 1])),
            ("vertices", json!([33])),
            ("vertices", json!(vec![0; 12])),
        ] {
            let mut invalid = data.clone();
            invalid["skins"][0]["attachments"]["rail"]["arc"][key] = value;
            assert!(apply(&mut invalid, "default", &constraint).is_err());
            assert_eq!(invalid["bones"], data["bones"]);
        }
        let mut invalid = data.clone();
        constraint["rotateMode"] = "chain".into();
        assert!(apply(&mut invalid, "default", &constraint).is_err());
        constraint["rotateMode"] = "chainScale".into();
        invalid["bones"][3]["length"] = 0.into();
        let original = invalid.clone();
        assert!(apply(&mut invalid, "default", &constraint).is_err());
        assert_eq!(original, invalid);
    }
}

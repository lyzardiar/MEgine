//! Bake Spine 3.8 absolute-world constraints into the setup pose.
use super::super::super::inherited;
use glam::{Mat4, Vec2, Vec4};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};

fn scalar(v: &Value, key: &str, default: f32) -> Result<f32, String> {
    match v.get(key) {
        None => Ok(default),
        Some(n) => n
            .as_f64()
            .map(|n| n as f32)
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("Invalid transform constraint number {key}.")),
    }
}

fn xy(v: Vec4) -> Vec2 {
    v.truncate().truncate()
}
fn angle(v: Vec2) -> f32 {
    v.y.atan2(v.x)
}
// Spine 3.8 corrects the difference by one turn, preserving both ±π ties.
fn wrap(a: f32) -> f32 {
    if a > PI {
        a - TAU
    } else if a < -PI {
        a + TAU
    } else {
        a
    }
}

pub(super) fn apply(data: &mut Value, c: &Value) -> Result<(), String> {
    for flag in ["local", "relative", "skin"] {
        if c.get(flag).is_some_and(|v| v.as_bool() != Some(false)) {
            return Err(format!("Unsupported transform constraint flag {flag}."));
        }
    }
    let bones = data["bones"].as_array_mut().ok_or("Missing bones.")?;
    let mut worlds = HashMap::new();
    let mut parents = Vec::new();
    let mut names = HashMap::new();
    for (i, bone) in bones.iter().enumerate() {
        let name = bone["name"].as_str().ok_or("Missing bone name.")?;
        let parent = match bone.get("parent") {
            None => Mat4::IDENTITY,
            Some(p) => *worlds
                .get(p.as_str().ok_or("Invalid parent.")?)
                .ok_or("Unknown parent.")?,
        };
        let world = inherited(parent, bone)
            .filter(|m| m.is_finite())
            .ok_or("Unsupported bone transform.")?;
        if worlds.insert(name.to_owned(), world).is_some() {
            return Err("Duplicate bone.".into());
        }
        names.insert(name.to_owned(), i);
        parents.push(parent);
    }
    let target = worlds
        .get(c["target"].as_str().ok_or("Missing transform target.")?)
        .ok_or("Unknown transform target.")?;
    let tx = xy(target.x_axis);
    let ty = xy(target.y_axis);
    let mirror = if tx.perp_dot(ty) > 0. { 1. } else { -1. };
    let rotation = scalar(c, "rotation", 0.)?.to_radians() * mirror;
    let shear = scalar(c, "shearY", 0.)?.to_radians() * mirror;
    let position = xy(target.w_axis) + tx * scalar(c, "x", 0.)? + ty * scalar(c, "y", 0.)?;
    let scales = [
        tx.length() + scalar(c, "scaleX", 0.)?,
        ty.length() + scalar(c, "scaleY", 0.)?,
    ];
    let rotate = scalar(c, "rotateMix", 1.)?;
    let translate = scalar(c, "translateMix", 1.)?;
    let scale = scalar(c, "scaleMix", 1.)?;
    let skew = scalar(c, "shearMix", 1.)?;
    let mut affected = HashSet::new();
    let mut edits = Vec::new();
    for key in c["bones"]
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or("Missing constrained bones.")?
    {
        let key = key.as_str().ok_or("Invalid constrained bone.")?;
        let i = *names.get(key).ok_or("Unknown constrained bone.")?;
        if !affected.insert(i) {
            return Err("Repeated constrained bone.".into());
        }
        let parent = parents[i];
        if parent.determinant() == 0. {
            return Err("Singular parent of constrained bone.".into());
        }
        let inverse = parent.inverse();
        let bone = &bones[i];
        let basis_inverse = match bone["transform"].as_str().unwrap_or("normal") {
            "normal" => inverse,
            "onlyTranslation" => Mat4::IDENTITY,
            _ => return Err("Unsupported constrained bone inheritance.".into()),
        };
        let w = worlds[key];
        let mut axes = [xy(w.x_axis), xy(w.y_axis)];
        if rotate != 0. {
            let turn = Vec2::from_angle(wrap(angle(tx) - angle(axes[0]) + rotation) * rotate);
            axes = axes.map(|v| turn.rotate(v));
        }
        if scale > 0. {
            for (axis, goal) in axes.iter_mut().zip(scales) {
                let len = axis.length();
                *axis *= if len > 0.00001 {
                    (len + (goal - len) * scale) / len
                } else {
                    len
                };
            }
        }
        if skew > 0. {
            let delta = wrap((angle(ty) - angle(tx)) - (angle(axes[1]) - angle(axes[0])));
            axes[1] = Vec2::from_angle(angle(axes[1]) + (delta + shear) * skew) * axes[1].length();
        }
        let origin = xy(w.w_axis);
        let local = inverse
            .transform_point3((origin + (position - origin) * translate).extend(0.))
            .truncate();
        let [x, y] = axes.map(|v| basis_inverse.transform_vector3(v.extend(0.)).truncate());
        let sx = scalar(bone, "scaleX", 1.)?.signum();
        let sy = scalar(bone, "scaleY", 1.)?.signum();
        let shx = scalar(bone, "shearX", 0.)?;
        let rot = if x.length_squared() > 0. {
            angle(x * sx).to_degrees() - shx
        } else {
            scalar(bone, "rotation", 0.)?
        };
        let values = [
            ("x", local.x),
            ("y", local.y),
            ("rotation", rot),
            ("scaleX", sx * x.length()),
            ("scaleY", sy * y.length()),
            ("shearY", angle(y * sy).to_degrees() - 90. - rot),
        ];
        if values.iter().any(|(_, v)| !v.is_finite()) {
            return Err("Unrepresentable transform constraint.".into());
        }
        edits.push((i, values));
    }
    // One constraint evaluates its entire list against pre-update world matrices.
    // Nested list members would need a second parent-space conversion.
    for &i in &affected {
        let mut b = &bones[i];
        while let Some(p) = b["parent"].as_str() {
            let j = names[p];
            if affected.contains(&j) {
                return Err("Nested constrained bones in one transform constraint.".into());
            }
            b = &bones[j];
        }
    }
    for (i, values) in edits {
        for (key, v) in values {
            bones[i][key] = Value::from(v);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn negative_mixes_use_world_axes_and_preserve_reflected_scale() {
        let mut data = json!({"bones":[{"name":"root","rotation":90},{"name":"source","parent":"root","scaleX":-2},{"name":"goal","parent":"root","x":6,"rotation":90,"scaleY":3}]});
        let c = json!({"bones":["source"],"target":"goal","rotateMix":-1,"translateMix":-0.5,"scaleMix":-1,"shearMix":-1});
        apply(&mut data, &c).unwrap();
        let b = &data["bones"][1];
        let m = inherited(Mat4::IDENTITY, b).unwrap();
        assert!((xy(m.w_axis) - Vec2::new(-3., 0.)).length() < 0.0001);
        assert!((xy(m.x_axis) - Vec2::new(0., -2.)).length() < 0.0001);
        assert!((m.y_axis.length() - 1.).abs() < 0.0001);
        assert!(b["scaleX"].as_f64().unwrap() < 0.);
    }

    #[test]
    fn positive_scale_and_shear_match_target_axes() {
        let mut d = json!({"bones":[{"name":"root"},{"name":"goal","parent":"root","rotation":33,"shearY":21,"scaleX":2,"scaleY":3},{"name":"a","parent":"root"}]});
        apply(&mut d, &json!({"target":"goal","bones":["a"]})).unwrap();
        let w = |i: usize| inherited(Mat4::IDENTITY, &d["bones"][i]).unwrap();
        assert!((w(1).x_axis - w(2).x_axis).length() < 0.0001);
        assert!((w(1).y_axis - w(2).y_axis).length() < 0.0001);
    }
}

use super::*;
use glam::Mat2;

impl Rig {
    pub(in super::super) fn solve(&self, bones: &mut [Value]) -> Result<(), String> {
        let mut world = vec![Mat4::IDENTITY; bones.len()];
        for chain in &self.chains {
            if chain.mix == 0. {
                continue;
            }
            // Recompute in hierarchy order. A target may be a descendant
            // of a previous chain, even if listed after its own driven bone.
            for (i, bone) in bones.iter().enumerate() {
                let parent = self.parents[i].map_or(Mat4::IDENTITY, |p| world[p]);
                world[i] = inherited(parent, bone)
                    .filter(|matrix| matrix.is_finite())
                    .ok_or("Invalid Spine IK world transform")?;
            }
            let base = world[self.parents[chain.first].unwrap()];
            let axes = Mat2::from_cols(
                base.x_axis.truncate().truncate(),
                base.y_axis.truncate().truncate(),
            );
            let det = axes.determinant().abs();
            let magnitude = axes
                .x_axis
                .length_squared()
                .max(axes.y_axis.length_squared());
            if !det.is_finite() || det <= f32::EPSILON * magnitude || det < f32::MIN_POSITIVE {
                return Err("Singular Spine IK parent transform".into());
            }
            let delta = world[chain.target].w_axis - world[chain.first].w_axis;
            let goal = axes.inverse() * delta.truncate().truncate();
            if !goal.length_squared().is_finite() {
                return Err("Non-finite Spine IK target".into());
            }
            if let Some(second) = chain.second {
                let (before, after) = bones.split_at_mut(second);
                chain.two(&mut before[chain.first], &mut after[0], goal)?;
            } else {
                chain.one(&mut bones[chain.first], goal)?;
            }
        }
        Ok(())
    }
}

fn put(bone: &mut Value, field: &str, value: f32) -> Result<(), String> {
    if !value.is_finite() {
        return Err(format!("Non-finite Spine IK {field}"));
    }
    bone[field] = value.into();
    Ok(())
}

fn flip(scale: f32) -> f32 {
    if scale < 0. { 180. } else { 0. }
}

fn rotate(bone: &mut Value, desired: f32, mix: f32) -> Result<(), String> {
    let initial = number(bone, "rotation", 0.);
    let delta = (desired - initial) % 360.;
    let shortest = if delta > 180. {
        delta - 360.
    } else if delta < -180. {
        delta + 360.
    } else {
        delta
    };
    put(bone, "rotation", initial + mix * shortest)
}

impl Chain {
    fn one(&self, bone: &mut Value, goal: Vec2) -> Result<(), String> {
        let sx = number(bone, "scaleX", 1.);
        let angle = goal.y.atan2(goal.x).to_degrees() - number(bone, "shearX", 0.) + flip(sx);
        rotate(bone, angle, self.mix)?;
        let reach = number(bone, "length", 0.) * sx;
        let distance = goal.length();
        if reach > 1e-4
            && ((self.compress && distance < reach) || (self.stretch && distance > reach))
        {
            let factor = 1. + self.mix * (distance / reach - 1.);
            put(bone, "scaleX", sx * factor)?;
            if self.uniform {
                let sy = number(bone, "scaleY", 1.);
                put(bone, "scaleY", sy * factor)?;
            }
        }
        Ok(())
    }

    fn two(&self, upper: &mut Value, lower: &mut Value, goal: Vec2) -> Result<(), String> {
        let sx = number(upper, "scaleX", 1.);
        let sy = number(upper, "scaleY", 1.);
        let child_sx = number(lower, "scaleX", 1.);
        // Arbitrary ancestor scale/shear was removed in parent space above.
        // A non-uniform upper segment itself requires an elliptical solve.
        if (sx.abs() - sy.abs()).abs() > 1e-4 {
            return Err("Unsupported non-uniform Spine IK upper segment".into());
        }
        let elbow = Vec2::new(number(lower, "x", 0.), number(lower, "y", 0.));
        let first = local(upper)
            .transform_vector3(elbow.extend(0.))
            .truncate()
            .length();
        let second = number(lower, "length", 0.) * child_sx.abs() * sx.abs();
        if first < 1e-4 || second < 1e-4 || !(first + second).is_finite() {
            return Err("Degenerate Spine IK segment".into());
        }
        let reach = first + second;
        let mut distance = goal.length();
        let soft = self.softness * sx.abs() * (1. + child_sx.abs()) * 0.5;
        if soft > 0. && distance > reach - soft {
            // Quadratic ease from full speed at reach-soft to rest at reach+soft.
            let remaining = ((reach + soft - distance) / (2. * soft)).max(0.);
            distance = reach - soft * remaining * remaining;
        }
        if self.stretch && distance > reach {
            put(
                upper,
                "scaleX",
                sx * (1. + self.mix * (distance / reach - 1.)),
            )?;
        }
        let cosine = ((distance * distance - first * first - second * second)
            / (2. * first * second))
            .clamp(-1., 1.);
        let joint = self.bend * cosine.acos();
        let relative = Vec2::new(first + second * cosine, second * joint.sin());
        let shoulder = relative.perp_dot(goal).atan2(relative.dot(goal));
        let handedness = sx.signum() * sy.signum();
        let offset = elbow.y.atan2(elbow.x) * handedness;
        let upper_angle = (shoulder - offset).to_degrees() + flip(sx);
        let lower_angle = ((joint + offset).to_degrees() - number(lower, "shearX", 0.))
            * handedness
            + flip(child_sx);
        rotate(upper, upper_angle, self.mix)?;
        // Spine 3.8's two-link update replaces the upper shear channels.
        upper["shearX"] = 0.into();
        upper["shearY"] = 0.into();
        rotate(lower, lower_angle, self.mix)
    }
}

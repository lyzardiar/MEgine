//! Spine 3.8 bone timelines evaluated against the original local setup pose.
//! Atlas UVs, slot order and parent-space matrices remain the pose renderer's job.
use serde_json::Value;
use std::collections::HashMap;

pub(in crate::external_projects::cocos) struct BoneClip {
    tracks: Vec<BoneTracks>,
    bone_count: usize,
    duration: f32,
}

struct BoneTracks {
    index: usize,
    name: String,
    timelines: Vec<Timeline>,
}

struct Timeline {
    channel: Channel,
    setup: [f32; 2],
    keys: Vec<Key>,
}

#[derive(Clone, Copy, PartialEq)]
enum Channel {
    Rotate,
    Translate,
    Scale,
    Shear,
}

impl Channel {
    fn fields(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Rotate => &[("rotation", "angle")],
            Self::Translate => &[("x", "x"), ("y", "y")],
            Self::Scale => &[("scaleX", "x"), ("scaleY", "y")],
            Self::Shear => &[("shearX", "x"), ("shearY", "y")],
        }
    }

    fn neutral(self) -> f32 {
        if self == Self::Scale { 1.0 } else { 0.0 }
    }
}

struct Key {
    time: f32,
    value: [f32; 2],
    curve: Curve,
}

pub(in crate::external_projects::cocos::preview) enum Curve {
    Linear,
    Stepped,
    Bezier([f32; 4]),
}

fn number(v: &Value, field: &str, fallback: f32) -> Result<f32, String> {
    match v.get(field) {
        None => Ok(fallback),
        Some(n) => n
            .as_f64()
            .map(|n| n as f32)
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("Invalid Spine number in {field}")),
    }
}

impl Curve {
    pub(in crate::external_projects::cocos::preview) fn parse(v: &Value) -> Result<Self, String> {
        match v.get("curve") {
            None => Ok(Self::Linear),
            Some(Value::String(kind)) if kind == "linear" => Ok(Self::Linear),
            Some(Value::String(kind)) if kind == "stepped" => Ok(Self::Stepped),
            Some(Value::Number(_)) => {
                let c = [
                    number(v, "curve", 0.)?,
                    number(v, "c2", 0.)?,
                    number(v, "c3", 1.)?,
                    number(v, "c4", 1.)?,
                ];
                if !(0.0..=1.0).contains(&c[0]) || !(0.0..=1.0).contains(&c[2]) {
                    return Err("Spine Bezier time controls must lie in [0,1]".into());
                }
                Ok(Self::Bezier(c))
            }
            _ => Err("Unsupported Spine 3.8 curve encoding".into()),
        }
    }

    pub(in crate::external_projects::cocos::preview) fn percent(&self, t: f32) -> f32 {
        match *self {
            Self::Linear => t,
            Self::Stepped => 0.0,
            Self::Bezier([x1, y1, x2, y2]) => {
                // Spine 3.8 interpolates along ten line segments of the cubic.
                // Locate the segment by its TIME coordinate before evaluating Y.
                let (mut x0, mut y0) = (0.0, 0.0);
                for i in 1..=10 {
                    let s = i as f32 * 0.1;
                    let u = 1.0 - s;
                    let a = 3.0 * u * u * s;
                    let b = 3.0 * u * s * s;
                    let end = s * s * s;
                    let x = a * x1 + b * x2 + end;
                    let y = a * y1 + b * y2 + end;
                    if t <= x && x > x0 {
                        return y0 + (y - y0) * ((t - x0) / (x - x0));
                    }
                    (x0, y0) = (x, y);
                }
                1.0
            }
        }
    }
}

impl Timeline {
    fn parse(channel: Channel, bone: &Value, frames: &Value) -> Result<Self, String> {
        let frames = frames
            .as_array()
            .filter(|items| !items.is_empty())
            .ok_or("Missing Spine timeline keys")?;
        let mut setup = [channel.neutral(); 2];
        for (axis, &(field, _)) in channel.fields().iter().enumerate() {
            setup[axis] = number(bone, field, channel.neutral())?;
        }
        let mut keys = Vec::with_capacity(frames.len());
        let mut previous = 0.0;
        for frame in frames {
            if !frame.is_object() {
                return Err("Invalid Spine key".into());
            }
            let time = number(frame, "time", 0.)?;
            if time < previous {
                return Err("Unordered or negative Spine key time".into());
            }
            let mut value = [channel.neutral(); 2];
            for (axis, &(_, field)) in channel.fields().iter().enumerate() {
                value[axis] = number(frame, field, channel.neutral())?;
            }
            keys.push(Key {
                time,
                value,
                curve: Curve::parse(frame)?,
            });
            previous = time;
        }
        Ok(Self {
            channel,
            setup,
            keys,
        })
    }

    fn pose(&self, time: f32) -> [f32; 2] {
        let after = self.keys.partition_point(|key| key.time <= time);
        if after == 0 {
            return self.setup;
        }
        let left = &self.keys[after - 1];
        let mut v = left.value;
        if let Some(right) = self.keys.get(after) {
            let s = left
                .curve
                .percent((time - left.time) / (right.time - left.time));
            for (axis, value) in v.iter_mut().enumerate() {
                let mut delta = right.value[axis] - left.value[axis];
                if self.channel == Channel::Rotate {
                    delta = (delta + 180.0).rem_euclid(360.0) - 180.0;
                }
                *value += s * delta;
            }
        }
        std::array::from_fn(|i| {
            if self.channel == Channel::Scale {
                self.setup[i] * v[i]
            } else {
                self.setup[i] + v[i]
            }
        })
    }
}

fn empty(value: &Value) -> bool {
    value.is_null()
        || value.as_array().is_some_and(Vec::is_empty)
        || value.as_object().is_some_and(|map| map.is_empty())
}

impl BoneClip {
    pub(in crate::external_projects::cocos) fn parse(
        setup: &Value,
        animation: &str,
    ) -> Result<Self, String> {
        Self::parse_layers(setup, animation, false)
    }

    // A frame-by-frame attachment sequence can have a stationary skeleton.
    // The calling sampler still validates the independent slot timelines.
    pub(in crate::external_projects::cocos::preview) fn parse_layers(
        setup: &Value,
        animation: &str,
        allow_stationary: bool,
    ) -> Result<Self, String> {
        if !setup["skeleton"]["spine"]
            .as_str()
            .is_some_and(|v| v.starts_with("3.8."))
        {
            return Err("Bone timelines require Spine 3.8.x".into());
        }
        for group in ["ik", "transform", "path", "physics"] {
            if !empty(&setup[group]) {
                return Err(format!("Unsupported Spine setup constraint: {group}"));
            }
        }
        let clip = setup["animations"]
            .get(animation)
            .and_then(Value::as_object)
            .ok_or_else(|| format!("Missing Spine animation: {animation}"))?;
        for (group, data) in clip {
            if group != "bones" && !empty(data) {
                return Err(format!("Unsupported Spine animation timeline: {group}"));
            }
        }
        let bones = setup["bones"]
            .as_array()
            .ok_or("Invalid Spine setup bones")?;
        let mut by_name = HashMap::with_capacity(bones.len());
        for (index, bone) in bones.iter().enumerate() {
            let name = bone["name"].as_str().ok_or("Invalid Spine bone name")?;
            if by_name.insert(name, index).is_some() {
                return Err(format!("Duplicate Spine bone: {name}"));
            }
        }
        if allow_stationary && !bones.is_empty()
            && clip.get("bones").is_none_or(|v| v.as_object().is_some_and(|m| m.is_empty()))
        {
            return Ok(Self { tracks: Vec::new(), bone_count: bones.len(), duration: 0.0 });
        }
        let animated = clip
            .get("bones")
            .and_then(Value::as_object)
            .filter(|bones| !bones.is_empty())
            .ok_or("Animation has no bone timelines")?;
        let mut duration = 0f32;
        let mut tracks = Vec::with_capacity(animated.len());
        for (name, channels) in animated {
            let index = *by_name
                .get(name.as_str())
                .ok_or_else(|| format!("Unknown animated Spine bone: {name}"))?;
            let channels = channels
                .as_object()
                .filter(|v| !v.is_empty())
                .ok_or("Missing Spine bone timelines")?;
            let mut timelines = Vec::with_capacity(channels.len());
            for (kind, frames) in channels {
                let channel = match kind.as_str() {
                    "rotate" => Channel::Rotate,
                    "translate" => Channel::Translate,
                    "scale" => Channel::Scale,
                    "shear" => Channel::Shear,
                    _ => return Err(format!("Unsupported Spine bone timeline: {name}.{kind}")),
                };
                let timeline = Timeline::parse(channel, &bones[index], frames)
                    .map_err(|e| format!("{name}.{kind}: {e}"))?;
                duration = duration.max(timeline.keys.last().unwrap().time);
                timelines.push(timeline);
            }
            tracks.push(BoneTracks {
                index,
                name: name.clone(),
                timelines,
            });
        }
        Ok(Self {
            tracks,
            bone_count: bones.len(),
            duration,
        })
    }

    pub(in crate::external_projects::cocos) fn duration(&self) -> f32 {
        self.duration
    }

    /// Start with one clone of the setup bone array and reuse it across samples
    /// of this clip. Static channels are untouched. Non-looping seeks clamp;
    /// looping seeks use a half-open interval, including for negative time.
    pub(in crate::external_projects::cocos) fn sample(
        &self,
        bones: &mut [Value],
        time_seconds: f32,
        looping: bool,
    ) -> Result<(), String> {
        if !time_seconds.is_finite() {
            return Err("Invalid Spine animation sample time".into());
        }
        if bones.len() != self.bone_count {
            return Err("Spine sample target differs from setup skeleton".into());
        }
        let time = if looping && self.duration > 0. {
            time_seconds.rem_euclid(self.duration)
        } else {
            time_seconds.clamp(0., self.duration)
        };
        // Stage a pair of floats per timeline, so an invalid target or numeric
        // overflow cannot leave a partly updated pose. Never clone the skeleton.
        let mut values =
            Vec::with_capacity(self.tracks.iter().map(|bone| bone.timelines.len()).sum());
        for track in &self.tracks {
            if bones[track.index]["name"].as_str() != Some(track.name.as_str()) {
                return Err(format!(
                    "Spine sample target mismatch for bone {}",
                    track.name
                ));
            }
            for timeline in &track.timelines {
                let v = timeline.pose(time);
                if !v.iter().all(|n| n.is_finite()) {
                    return Err(format!("Non-finite Spine pose for {}", track.name));
                }
                values.push(v);
            }
        }
        let mut values = values.into_iter();
        for track in &self.tracks {
            let bone = &mut bones[track.index];
            for timeline in &track.timelines {
                let value = values.next().unwrap();
                for (axis, &(field, _)) in timeline.channel.fields().iter().enumerate() {
                    bone[field] = Value::from(value[axis]);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        json!({
            "skeleton":{"spine":"3.8.99"},
            "bones":[{"name":"root","x":11,"y":-3,"rotation":7,"scaleX":2,"scaleY":-3,"shearY":17}],
            "animations":{"demo":{"bones":{"root":{
                "rotate":[{"time":0.5,"angle":170},{"time":1,"angle":-170}],
                "translate":[{"x":-1,"curve":"stepped"},{"time":0.5,"y":6},{"time":1,"x":10}],
                "scale":[{"y":2},{"time":1}],
                "shear":[{"x":3},{"time":1,"y":10}]
            }}}}
        })
    }

    fn near(v: &Value, k: &str, want: f32) {
        let actual = v[k].as_f64().unwrap() as f32;
        assert!((actual - want).abs() < 0.0001, "{k}: {actual} != {want}");
    }

    #[test]
    fn spine_bones_reseek_from_setup_clamp_and_loop() {
        let s = fixture();
        let c = BoneClip::parse(&s, "demo").unwrap();
        let mut bones = s["bones"].as_array().unwrap().clone();
        assert_eq!(c.duration(), 1.);
        c.sample(&mut bones, 0.75, false).unwrap();
        near(&bones[0], "rotation", 187.);
        near(&bones[0], "scaleX", 2.);
        near(&bones[0], "scaleY", -3.75);
        near(&bones[0], "shearX", 0.75);
        near(&bones[0], "shearY", 24.5);
        near(&bones[0], "x", 16.);
        c.sample(&mut bones, 0.1, false).unwrap();
        near(&bones[0], "rotation", 7.);
        near(&bones[0], "x", 10.);
        near(&bones[0], "y", -3.);
        c.sample(&mut bones, 4., false).unwrap();
        near(&bones[0], "x", 21.);
        c.sample(&mut bones, 1., true).unwrap();
        near(&bones[0], "x", 10.);
        c.sample(&mut bones, -0.25, true).unwrap();
        near(&bones[0], "x", 16.);
    }

    #[test]
    fn spine_bezier_uses_time_axis_and_38_control_defaults() {
        let c = Curve::parse(&json!({"curve":0.1,"c2":0.6,"c3":0.3})).unwrap();
        // Independent cubic at parameter 1/2: X=.275, Y=.725.
        assert!((c.percent(0.275) - 0.725).abs() < 0.00001);
        assert_eq!(c.percent(0.0), 0.);
        assert_eq!(c.percent(1.0), 1.);
    }

    #[test]
    fn spine_bone_only_sampler_reports_unhandled_animation_and_constraints() {
        for group in [
            "slots",
            "deform",
            "drawOrder",
            "events",
            "ik",
            "transform",
            "paths",
        ] {
            let mut s = fixture();
            s["animations"]["demo"][group] = json!([{}]);
            assert!(BoneClip::parse(&s, "demo").err().unwrap().contains(group));
        }
        let mut s = fixture();
        s["ik"] = json!([{"name":"leg"}]);
        assert!(
            BoneClip::parse(&s, "demo")
                .err()
                .unwrap()
                .contains("constraint: ik")
        );
    }

    #[test]
    #[ignore = "requires MENGINE_TOWERGAMEDEV pointing at a local TowerGameDev checkout"]
    fn tower_spine_go_and_idle_source_bone_keys() {
        use std::path::PathBuf;
        let root = PathBuf::from(std::env::var_os("MENGINE_TOWERGAMEDEV").unwrap());
        let load = |p: &str| -> Value {
            serde_json::from_slice(&std::fs::read(root.join(p)).unwrap()).unwrap()
        };
        let find = |bones: &[Value], name: &str| {
            bones.iter().position(|bone| bone["name"] == name).unwrap()
        };
        let s = load("assets/resources/animation/charactor/card/C_07_7.json");
        let go = BoneClip::parse(&s, "Go").unwrap();
        assert!((go.duration() - 0.6667).abs() < 0.00001);
        let mut bones = s["bones"].as_array().unwrap().clone();
        let body = find(&bones, "body_2");
        let wheel = find(&bones, "L_wheel");
        go.sample(&mut bones, 0., false).unwrap();
        near(&bones[body], "rotation", 67.46 - 4.45);
        near(&bones[body], "y", 77.53 - 7.29);
        go.sample(&mut bones, 0.2333, false).unwrap();
        near(&bones[body], "y", 77.53 - 19.81);
        near(&bones[wheel], "y", -40. - 6.25);
        go.sample(&mut bones, 0.2667, false).unwrap();
        near(&bones[body], "rotation", 67.46 - 7.05);
        go.sample(&mut bones, go.duration(), true).unwrap();
        near(&bones[body], "rotation", 67.46 - 4.45);

        let s = load("assets/resources/animation/scene/D_02.json");
        let idle = BoneClip::parse(&s, "Idle").unwrap();
        assert!((idle.duration() - 5.6667).abs() < 0.00001);
        let mut bones = s["bones"].as_array().unwrap().clone();
        let torso = find(&bones, "躯干");
        let foot = find(&bones, "前脚1-1");
        idle.sample(&mut bones, 0.3333, false).unwrap();
        near(&bones[torso], "x", -11.8 - 1.33);
        near(&bones[torso], "rotation", 0.);
        near(&bones[foot], "scaleX", 1.084);
        idle.sample(&mut bones, 4.4, false).unwrap();
        near(&bones[torso], "rotation", 13.3);
        idle.sample(&mut bones, idle.duration(), true).unwrap();
        near(&bones[torso], "x", -11.8 + 13.29);
    }
}

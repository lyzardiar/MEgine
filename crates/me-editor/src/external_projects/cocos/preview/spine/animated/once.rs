use super::*;
mod draw_order;
mod attachments;
mod masks;
mod portrait;
mod portrait_deform;
mod portrait_path;
mod portrait_transform;
use crate::external_projects::cocos::preview::native_spine::curves::Curve;

struct ColorKey {
    time: f32,
    rgba: [u8; 4],
    curve: Curve,
}

struct SlotTrack {
    setup_attachment: Option<String>,
    setup_color: [u8; 4],
    attachments: Vec<(f32, Option<String>)>,
    colors: Vec<ColorKey>,
}

fn keys<'a>(track: &'a Value, field: &str) -> Result<&'a [Value], String> {
    match track.get(field) {
        None => Ok(&[]),
        Some(keys) => keys
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| format!("Invalid slot {field} timeline")),
    }
}

fn time(key: &Value, previous: f32) -> Result<f32, String> {
    let t = match key.get("time") {
        Some(value) => value.as_f64().ok_or("Invalid slot key time")? as f32,
        None => 0.,
    };
    if !key.is_object() || !t.is_finite() || t < previous {
        return Err("Unordered or invalid slot key".into());
    }
    Ok(t)
}

impl SlotTrack {
    fn parse(slot: &Value, track: &Value) -> Result<Self, String> {
        if !track.is_null()
            && !track
                .as_object()
                .is_some_and(|map| map.keys().all(|k| k == "attachment" || k == "color"))
        {
            return Err("Unsupported Spine slot timeline".into());
        }
        let mut prev = 0.;
        let mut attachments = Vec::new();
        for key in keys(track, "attachment")? {
            prev = time(key, prev)?;
            let name = match key.get("name") {
                Some(Value::String(s)) => Some(s.clone()),
                Some(Value::Null) | None => None,
                _ => return Err("Invalid Spine attachment key".into()),
            };
            attachments.push((prev, name));
        }
        prev = 0.;
        let mut colors = Vec::new();
        for key in keys(track, "color")? {
            prev = time(key, prev)?;
            let rgba = key
                .get("color")
                .and_then(|_| tint(key))
                .ok_or("Invalid Spine slot color key")?;
            colors.push(ColorKey {
                time: prev,
                rgba,
                curve: Curve::parse(key)?,
            });
        }
        Ok(Self {
            setup_color: tint(slot).ok_or("Invalid Spine setup color")?,
            setup_attachment: slot["attachment"].as_str().map(String::from),
            colors,
            attachments,
        })
    }

    fn end(&self) -> f32 {
        self.colors
            .last()
            .map_or(0., |k| k.time)
            .max(self.attachments.last().map_or(0., |k| k.0))
    }

    fn apply(&self, slot: &mut Value, t: f32) {
        let index = self.attachments.partition_point(|(time, _)| *time <= t);
        let name = match index.checked_sub(1) {
            None => &self.setup_attachment,
            Some(i) => &self.attachments[i].1,
        };
        slot["attachment"] = name.as_deref().into();
        let index = self.colors.partition_point(|key| key.time <= t);
        let rgba = match index.checked_sub(1) {
            None => self.setup_color,
            Some(i) => {
                let a = &self.colors[i];
                if let Some(b) = self.colors.get(index) {
                    let p = a.curve.percent((t - a.time) / (b.time - a.time));
                    std::array::from_fn(|c| {
                        (a.rgba[c] as f32 + (b.rgba[c] as f32 - a.rgba[c] as f32) * p).round() as u8
                    })
                } else {
                    a.rgba
                }
            }
        };
        slot["color"] = format!("{:08x}", u32::from_be_bytes(rgba)).into();
    }
}

pub(super) fn sample(
    source: &Source,
    mut data: Value,
    skin: &str,
    atlas: &atlas::Atlas<'_>,
    image: &Arc<RgbaImage>,
    textures: &mut TextureCache,
    animation: &str,
    fps: u32,
    mode: Mode,
) -> Result<Samples, Report> {
    let fail = |s: String| Report::unsupported(&s);
    let portrait = matches!(mode, Mode::ScriptComposite { first_only: true, .. });
    let constraints = if portrait {
        portrait_deform::apply(&mut data, skin, animation).map_err(fail)?;
        Some(portrait::Constraints::extract(&mut data, animation).map_err(fail)?)
    } else {
        None
    };
    let deform = if matches!(mode, Mode::ScriptComposite { first_only: false, .. }) {
        Some(portrait_deform::Track::extract(&mut data, skin, animation).map_err(fail)?)
    } else {
        None
    };
    let groups = data["animations"][animation]
        .as_object_mut()
        .ok_or_else(|| Report::unsupported("Missing Spine animation"))?;
    let order_keys = if matches!(mode, Mode::ScriptComposite { .. }) {
        match (groups.remove("drawOrder"), groups.remove("draworder")) {
            (Some(_), Some(_)) => {
                return Err(Report::unsupported("Duplicate Spine draw order timeline"));
            }
            (a, b) => a.or(b),
        }
    } else {
        None
    };
    let timelines = groups.remove("slots").unwrap_or(Value::Null);
    let clip = if matches!(mode, Mode::ScriptComposite { .. })
        && (!timelines.is_null() || order_keys.is_some() || portrait
            || deform.as_ref().is_some_and(|track| track.end() > 0.0))
    {
        let ik = ik::Rig::extract(&mut data).map_err(fail)?;
        let local = BoneClip::parse_layers(&data, animation, true).map_err(fail)?;
        Clip { local, ik }
    } else {
        Clip::parse(&mut data, animation).map_err(fail)?
    };
    let slots = data["slots"]
        .as_array_mut()
        .ok_or_else(|| Report::unsupported("Invalid Spine slots"))?;
    if slots.len() > 256 || !(1..=60).contains(&fps) {
        return Err(Report::limit());
    }
    let mut tracks = Vec::new();
    let mut names = Vec::new();
    for slot in slots {
        let name = slot["name"]
            .as_str()
            .ok_or_else(|| Report::unsupported("Missing Spine slot name"))?
            .to_owned();
        tracks.push(SlotTrack::parse(slot, &timelines[&name]).map_err(fail)?);
        names.push(name);
        // Canvas UiImage currently uses normal alpha blending for additive slots.
        if slot["blend"] == "additive" {
            slot["blend"] = "normal".into();
        }
    }
    if !timelines.is_null()
        && !timelines
            .as_object()
            .is_some_and(|m| m.keys().all(|n| names.contains(n)))
    {
        return Err(Report::unsupported("Unknown animated Spine slot"));
    }
    let order = draw_order::Track::parse(order_keys.as_ref(), &names).map_err(fail)?;
    let duration = tracks
        .iter()
        .map(SlotTrack::end)
        .fold(clip.local.duration().max(order.end()), f32::max)
        .max(deform.as_ref().map_or(0.0, portrait_deform::Track::end));
    // A portrait needs exactly the pose at t=0. Avoid rasterizing the
    // rest of a loop or charging those unused poses against the frame cap.
    let ticks = if portrait {
        0
    } else {
        let ticks = (duration * fps as f32).round() as usize;
        if !(1..=360).contains(&ticks) || names.len() * (ticks + 1) > 8192 {
            return Err(Report::limit());
        }
        ticks
    };
    let mut poses = Vec::new();
    let mut templates = vec![None; names.len()];
    let mut budget = 48 * 1024 * 1024_u64;
    for tick in 0..=ticks {
        source
            .check_cancelled()
            .map_err(|e| Report::unsupported(&format!("{e:?}")))?;
        let t = if tick == 0 { 0.0 } else { duration * (tick as f32 / ticks as f32) };
        clip.sample(data["bones"].as_array_mut().unwrap(), t, false)
            .map_err(fail)?;
        let slots = data["slots"].as_array_mut().unwrap();
        for (track, slot) in tracks.iter().zip(slots.iter_mut()) {
            track.apply(slot, t);
        }
        if let Some(track) = &deform {
            track.apply(&mut data, t).map_err(fail)?;
        }
        if let Some(constraints) = constraints.as_ref() {
            constraints.solve(&mut data, skin).map_err(fail)?;
        }
        let masks = if matches!(mode, Mode::ScriptComposite { .. }) {
            attachments::prepare(&mut data, skin).map_err(fail)?;
            Some(masks::Masks::extract(&mut data, skin, order.at(t)).map_err(fail)?)
        } else {
            None
        };
        let slots = data["slots"].as_array().unwrap();
        let visible: Vec<_> = slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s["attachment"].is_string())
            .map(|(i, _)| i)
            .collect();
        let mut work = mesh::Budget::default();
        let mut baker = mesh::Baker::new(textures, &mut work);
        if let Mode::ScriptComposite { pixels_per_unit, .. } = mode {
            baker = baker.for_output(pixels_per_unit);
        }
        let pose = setup(&data, skin, atlas, image, &mut baker)?;
        if pose.layers.len() != visible.len() || pose.report.code != "SPINE_STATIC_PREVIEW" {
            return Err(Report::unsupported(&format!(
                "Unresolved animated Spine slot in {animation}, frame {tick}: {}",
                pose.report.message
            )));
        }
        let mut row = vec![None; names.len()];
        for (i, mut sprite) in visible.into_iter().zip(pose.layers) {
            let [_, _, w, h] = sprite.frame.crop;
            budget = budget
                .checked_sub(u64::from(w) * u64::from(h))
                .ok_or_else(Report::limit)?;
            let x = sprite.world.x_axis.truncate().truncate();
            let y = sprite.world.y_axis.truncate().truncate();
            if x.perp_dot(y).abs() < 1e-7 || sprite.color[3] == 0 {
                continue;
            }
            if let Some(masks) = &masks {
                masks.apply(i, &mut sprite).map_err(fail)?;
            }
            templates[i].get_or_insert_with(|| sprite.clone());
            row[i] = Some(sprite);
        }
        poses.push((t, row));
    }
    // Fill hidden samples from a real pose's geometry so they add no spurious
    // origin to the bounds. The sheet writer leaves those cells transparent.
    let active: Vec<_> = templates
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            s.map(|mut sprite| {
                sprite.color[3] = 0;
                (i, sprite)
            })
        })
        .collect();
    if active.iter().all(Option::is_none) {
        return Err(Report::unsupported(
            "Spine clip has no visible sampled slots",
        ));
    }
    Ok(Samples {
        names: active
            .iter()
            .flatten()
            .map(|(i, _)| names[*i].clone())
            .collect(),
        frames: poses
            .into_iter()
            .map(|(t, mut row)| {
                order
                    .at(t)
                    .iter()
                    .filter_map(|&i| {
                        active[i]
                            .as_ref()
                            .map(|(_, blank)| row[i].take().unwrap_or_else(|| blank.clone()))
                    })
                    .collect()
            })
            .collect(),
        duration,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    #[test]
    fn dynamic_slot_seeks_restore_setup_and_hide_at_the_terminal_tick() {
        let mut slot = json!({"name":"title", "color":"ffffffff"});
        let track = SlotTrack::parse(&slot, &json!({
            "attachment":[{"time":0.2,"name":"first"},{"time":0.4,"name":"next"},{"time":1,"name":null}],
            "color":[{"color":"ffffff00"},{"time":1,"color":"ffffffff"}]
        })).unwrap();
        for (tick, name, color) in [
            (15, Some("next"), "ffffff80"),
            (30, None, "ffffffff"),
            (6, Some("first"), "ffffff33"),
            (0, None, "ffffff00"),
        ] {
            track.apply(&mut slot, tick as f32 / 30.);
            assert_eq!(slot["attachment"].as_str(), name);
            assert_eq!(slot["color"], color);
        }
        assert_eq!(track.end(), 1.);
    }
}

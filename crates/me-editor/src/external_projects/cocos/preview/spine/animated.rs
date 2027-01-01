//! Sample local bone channels, then reuse the native importer’s attachment
//! geometry, inheritance, skin, atlas packing and weighted mesh implementation.
use super::super::native_spine::curves::BoneClip;
use super::*;
mod ik;
mod once;

pub(in crate::external_projects::cocos::preview::spine::animated) fn json_f64(v: &Value, err: &str) -> Result<f64, String> {
    v.as_f64().filter(|&n| (n as f32).is_finite()).ok_or_else(|| err.to_owned())
}

pub(in crate::external_projects::cocos::preview::spine::animated) fn json_scalar(v: &Value, err: &str) -> Result<f32, String> {
    v.as_f64().map(|n| n as f32).filter(|n| n.is_finite()).ok_or_else(|| err.to_owned())
}

pub(in crate::external_projects::cocos::preview::spine::animated) fn json_f32(v: &Value, key: &str, default: f32, err: &str) -> Result<f32, String> {
    match v.get(key) {
        None => Ok(default),
        Some(n) => json_scalar(n, err),
    }
}

pub(in crate::external_projects::cocos::preview::spine::animated) fn json_index(v: &Value, err: &str) -> Result<usize, String> {
    v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| err.to_owned())
}

pub(in crate::external_projects::cocos::preview::spine::animated) fn json_flag(v: &Value, key: &str, default: bool, err: &str) -> Result<bool, String> {
    match v.get(key) {
        None => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        _ => Err(err.to_owned()),
    }
}

// Each sampling mode consumes its own supported channels. The lower-level
// bone sampler still rejects every unconsumed constraint and timeline.
struct Clip {
    local: BoneClip,
    ik: Option<ik::Rig>,
}

impl Clip {
    fn parse(data: &mut Value, animation: &str) -> Result<Self, String> {
        let ik = ik::Rig::extract(data)?;
        let local = BoneClip::parse(data, animation)?;
        Ok(Self { local, ik })
    }

    fn sample(&self, bones: &mut [Value], time: f32, looping: bool) -> Result<(), String> {
        if let Some(rig) = &self.ik {
            rig.reset(bones);
        }
        self.local.sample(bones, time, looping)?;
        if let Some(rig) = &self.ik {
            rig.solve(bones)?;
        }
        Ok(())
    }
}

pub(in crate::external_projects::cocos::preview) struct Samples {
    pub names: Vec<String>,
    pub frames: Vec<Vec<Sprite>>,
    pub duration: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::external_projects::cocos::preview) enum Mode {
    LoopSlots,
    OnceSlots,
    ScriptComposite { pixels_per_unit: f32, first_only: bool },
}

pub(in crate::external_projects::cocos::preview) fn sample(
    source: &Source,
    assets: &AssetIndex,
    raw: &Value,
    animation: &str,
    fps: u32,
) -> Result<Samples, String> {
    sample_mode(source, assets, raw, animation, fps, Mode::LoopSlots)
}
pub(in crate::external_projects::cocos::preview) fn sample_mode(
    source: &Source,
    assets: &AssetIndex,
    raw: &Value,
    animation: &str,
    fps: u32,
    mode: Mode,
) -> Result<Samples, String> {
    let token = raw["_skeletonData"]["__uuid__"]
        .as_str()
        .ok_or("Missing Spine UUID")?;
    let input = assets
        .resolve(token)
        .filter(|a| a.importer == "spine-data")
        .and_then(|a| a.path.strip_suffix(".json"))
        .filter(|s| s.starts_with("assets/"))
        .ok_or("Unresolved native Spine data")?;
    let skin = raw["defaultSkin"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("default");
    let mut total = 0;
    with_input(
        input,
        source,
        &mut TextureCache::default(),
        &mut total,
        |mut data, atlas, image, textures| {
            if mode != Mode::LoopSlots {
                return once::sample(
                    source, data, skin, atlas, image, textures, animation, fps, mode,
                );
            }
            let clip = Clip::parse(&mut data, animation).map_err(|e| Report::unsupported(&e))?;
            let duration = clip.local.duration();
            let count = (duration * fps as f32).round() as usize;
            if !(2..=360).contains(&count)
                || !(1..=60).contains(&fps)
                || data["bones"].as_array().is_none_or(|v| v.len() > 256)
            {
                return Err(Report::limit());
            }
            let slots = data["slots"]
                .as_array()
                .ok_or_else(|| Report::unsupported("Missing slots"))?;
            let expected = slots
                .iter()
                .filter(|s| s["attachment"].as_str().is_some())
                .count();
            if expected == 0 || slots.len() > 256 || expected * count > 8192 {
                return Err(Report::limit());
            }
            let mut names = Vec::new();
            let mut frames = Vec::with_capacity(count);
            let mut budget = 48 * 1024 * 1024_u64;
            for i in 0..count {
                source
                    .check_cancelled()
                    .map_err(|_| Report::unsupported("Spine import cancelled"))?;
                let bones = data["bones"]
                    .as_array_mut()
                    .ok_or_else(|| Report::unsupported("Missing bones"))?;
                clip.sample(bones, duration * (i as f32 / count as f32), true)
                    .map_err(|e| Report::unsupported(&e))?;
                let mut work = mesh::Budget::default();
                let pose = setup(
                    &data,
                    skin,
                    atlas,
                    image,
                    &mut mesh::Baker::new(textures, &mut work),
                )?;
                if pose.layers.len() != expected
                    || (i != 0 && pose.names != names)
                    || pose.report.code != "SPINE_STATIC_PREVIEW"
                {
                    return Err(Report::unsupported(
                        "Unresolved or changing Spine attachment slots",
                    ));
                }
                if i == 0 {
                    names = pose.names;
                }
                for layer in &pose.layers {
                    let [_, _, w, h] = layer.frame.crop;
                    budget = budget
                        .checked_sub(u64::from(w) * u64::from(h))
                        .ok_or_else(Report::limit)?;
                }
                frames.push(pose.layers);
            }
            Ok(Samples {
                names,
                frames,
                duration,
            })
        },
    )
    .map_err(|e| format!("Cannot bake {input} / {animation}: {}", e.message))
}

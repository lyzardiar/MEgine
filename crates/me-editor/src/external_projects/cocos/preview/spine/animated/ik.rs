//! Spine 3.8 setup IK for animated imports. Bone timelines run first, then
//! constraints in declared order, then the normal slot/weighted mesh pass.
use super::*;

mod solve;
#[cfg(test)]
mod tests;

pub(super) struct Rig {
    parents: Vec<Option<usize>>,
    setup: Vec<(usize, Value)>,
    chains: Vec<Chain>,
}

struct Chain {
    order: u64,
    first: usize,
    second: Option<usize>,
    target: usize,
    mix: f32,
    stretch: bool,
    compress: bool,
    uniform: bool,
    bend: f32,
    softness: f32,
}

fn flag(value: &Value, key: &str, default: bool) -> Result<bool, String> {
    match value.get(key) {
        None => Ok(default),
        Some(Value::Bool(v)) => Ok(*v),
        _ => Err(format!("Invalid Spine IK flag {key}")),
    }
}

fn checked(value: &Value, key: &str, default: f32) -> Result<f32, String> {
    match value.get(key) {
        None => Ok(default),
        Some(v) => v
            .as_f64()
            .map(|v| v as f32)
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("Invalid Spine IK number {key}")),
    }
}

impl Rig {
    pub(super) fn extract(data: &mut Value) -> Result<Option<Self>, String> {
        let Some(items) = data["ik"].as_array().filter(|items| !items.is_empty()) else {
            // BoneClip handles missing, empty and malformed groups.
            return Ok(None);
        };
        let bones = data["bones"]
            .as_array()
            .ok_or("Missing Spine IK skeleton")?;
        if bones.len() > 256 || items.len() > 32 {
            return Err("Spine IK sampling budget exceeded".into());
        }
        let mut parents = Vec::with_capacity(bones.len());
        let mut index = HashMap::new();
        for (i, bone) in bones.iter().enumerate() {
            let name = bone["name"].as_str().ok_or("Invalid Spine IK bone name")?;
            let parent = match bone.get("parent") {
                None if i == 0 => None,
                Some(Value::String(p)) => {
                    Some(*index.get(p.as_str()).ok_or("Invalid Spine IK hierarchy")?)
                }
                _ => return Err("Invalid Spine IK root".into()),
            };
            if name.is_empty() || index.insert(name, i).is_some() || flag(bone, "skin", false)? {
                return Err("Invalid or skin-dependent Spine IK bone".into());
            }
            for key in [
                "x", "y", "rotation", "scaleX", "scaleY", "shearX", "shearY", "length",
            ] {
                checked(bone, key, 0.)?;
            }
            parents.push(parent);
        }
        let resolve = |value: &Value| {
            value
                .as_str()
                .and_then(|s| index.get(s))
                .copied()
                .ok_or("Unknown Spine IK bone")
        };
        let mut chains = Vec::with_capacity(items.len());
        let mut names = HashSet::new();
        for item in items {
            let name = item["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("Invalid Spine IK name")?;
            if !names.insert(name) || flag(item, "skin", false)? {
                return Err("Duplicate or skin-dependent Spine IK constraint".into());
            }
            let order = item
                .get("order")
                .map_or(Some(0), Value::as_u64)
                .ok_or("Invalid Spine IK order")?;
            let chain = item["bones"].as_array().ok_or("Missing Spine IK bones")?;
            let (first, second) = match chain.as_slice() {
                [one] => (resolve(one)?, None),
                [one, two] => (resolve(one)?, Some(resolve(two)?)),
                _ => return Err("Spine IK requires one or two bones".into()),
            };
            if parents[first].is_none() || second.is_some_and(|i| parents[i] != Some(first)) {
                return Err("Spine IK requires a contiguous non-root chain".into());
            }
            let target = resolve(&item["target"])?;
            let mix = checked(item, "mix", 1.)?;
            let softness = checked(item, "softness", 0.)?;
            if !(0.0..=1.0).contains(&mix) || softness < 0. {
                return Err("Invalid Spine IK mix or softness".into());
            }
            chains.push(Chain {
                order,
                first,
                second,
                target,
                mix,
                softness,
                stretch: flag(item, "stretch", false)?,
                compress: flag(item, "compress", false)?,
                uniform: flag(item, "uniform", false)?,
                bend: if flag(item, "bendPositive", true)? {
                    1.
                } else {
                    -1.
                },
            });
        }
        chains.sort_by_key(|chain| chain.order);
        let mut setup = Vec::new();
        for (order, chain) in chains.iter().enumerate() {
            if chain.order != order as u64 {
                return Err("Ambiguous or missing Spine IK order".into());
            }
            // A later constraint on an ancestor can invalidate an earlier
            // solved local pose. Reject such rigs and self-dependent targets.
            for i in std::iter::once(chain.target).chain(setup.iter().map(|&(i, _)| i)) {
                let mut current = Some(i);
                while let Some(bone) = current {
                    if bone == chain.first {
                        return Err("Cyclic or overlapping Spine IK chain".into());
                    }
                    current = parents[bone];
                }
            }
            for i in std::iter::once(chain.first).chain(chain.second) {
                if bones[i].get("transform").is_some_and(|v| v != "normal") {
                    return Err("Unsupported Spine IK bone inheritance".into());
                }
                setup.push((i, bones[i].clone()));
            }
        }
        data["ik"].take();
        Ok(Some(Self {
            parents,
            setup,
            chains,
        }))
    }

    // IK also changes channels with no timeline keys. Restore them for each
    // seek so stretching, zero mix and partial rotation are history independent.
    pub(super) fn reset(&self, bones: &mut [Value]) {
        for (i, setup) in &self.setup {
            bones[*i].clone_from(setup);
        }
    }
}

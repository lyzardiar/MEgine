//! Read-only ECS evidence for the fixed-step input replay.

use me_anim::{AnimatorController, AnimatorParamValue, AnimatorStateMachine};
use super::replay_counters::ExitSample;
use me_ecs::{Entity, ParentEntity, SceneActive, SceneHierarchy, SceneRecordId, World, WorldTransform, bevy_ecs::{query::{Or, With}, system::SystemState}};
use me_scene::{SceneName, UiText};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::{BTreeMap, HashSet}, fs::{self, File}, io::{BufWriter, Write}, path::{Path, PathBuf}};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    output: PathBuf,
    #[serde(default)]
    ranges: Vec<FrameRange>,
    targets: Vec<Target>,
    #[serde(default)]
    counter_frames: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrameRange {
    first: usize,
    last: usize,
    #[serde(default = "one")]
    every: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    key: String,
    name: Option<String>,
    name_prefix: Option<String>,
    scene_record_id: Option<u64>,
    #[serde(default = "one")]
    min_matches: usize,
    #[serde(default = "one")]
    max_matches: usize,
    #[serde(default)]
    transform: bool,
    #[serde(default)]
    animation: bool,
    #[serde(default)]
    parameters: Vec<String>,
    #[serde(default)]
    text_bytes: usize,
}

fn one() -> usize { 1 }

impl Target {
    fn matches(&self, name: Option<&SceneName>, id: Option<&SceneRecordId>) -> bool {
        name.is_some_and(|name| self.name.as_ref() == Some(&name.0) || self.name_prefix.as_ref().is_some_and(|prefix| name.0.starts_with(prefix.as_str())))
            || id.is_some_and(|id| self.scene_record_id == Some(id.0))
    }
}

impl Plan {
    fn samples(&self, frame: usize) -> bool {
        self.ranges.is_empty() || self.ranges.iter().any(|range| frame >= range.first && frame <= range.last && (frame - range.first) % range.every == 0)
    }

    fn validate(&self) -> Result<(), String> {
        if self.output.as_os_str().is_empty() || self.targets.is_empty() || self.targets.len() > 128 || self.ranges.len() > 256 {
            return Err("replay sampling requires an output, 1–128 targets and at most 256 ranges".into());
        }
        if self.ranges.iter().any(|range| range.first > range.last || range.every == 0) {
            return Err("replay sample ranges require first <= last and every >= 1".into());
        }
        if self.counter_frames.len() > 256 || self.counter_frames.windows(2).any(|pair| pair[0] >= pair[1])
            || self.counter_frames.iter().any(|&frame| !self.samples(frame)) {
            return Err("replay counter_frames must contain at most 256 ordered, unique sampled frames".into());
        }
        let mut keys = HashSet::new();
        for target in &self.targets {
            if target.key.trim().is_empty() || !keys.insert(&target.key) {
                return Err(format!("empty or duplicate replay sample target key {:?}", target.key));
            }
            let names = [target.name.as_deref(), target.name_prefix.as_deref()];
            if names.iter().flatten().count() + usize::from(target.scene_record_id.is_some()) != 1 || names.iter().flatten().any(|name| name.is_empty()) {
                return Err(format!("replay sample target {:?} requires one nonempty name, name_prefix or scene_record_id", target.key));
            }
            if target.min_matches > target.max_matches || !(1..=256).contains(&target.max_matches) {
                return Err(format!("invalid match limits for replay sample target {:?}", target.key));
            }
            if target.text_bytes > 4096 || target.parameters.len() > 64 || !target.animation && !target.parameters.is_empty() {
                return Err(format!("invalid text_bytes or animation parameters for replay sample target {:?}", target.key));
            }
        }
        let max_entities: usize = self.targets.iter().map(|target| target.max_matches).sum();
        let max_text: usize = self.targets.iter().map(|target| target.max_matches * target.text_bytes).sum();
        if max_entities > 1024 || max_text > 64 * 1024 {
            return Err("a replay sample may contain at most 1024 entities and 64 KiB of UI text".into());
        }
        Ok(())
    }
}

pub(super) struct ReplaySample {
    plan: Plan,
    output: PathBuf,
    writer: Option<BufWriter<File>>,
}

impl ReplaySample {
    pub(super) fn load(path: &Path) -> Result<Self, String> {
        let content = fs::read(path).map_err(|err| format!("read replay sample plan {}: {err}", path.display()))?;
        let plan: Plan = serde_json::from_slice(&content).map_err(|err| format!("parse replay sample plan {}: {err}", path.display()))?;
        plan.validate().map_err(|err| format!("replay sample plan {}: {err}", path.display()))?;
        let output = path.parent().unwrap_or_else(|| Path::new("")).join(&plan.output);
        Ok(Self { plan, output, writer: None })
    }

    pub(super) fn validate_frames(&self, max_frame: usize) -> Result<(), String> {
        if let Some(range) = self.plan.ranges.iter().find(|range| range.last > max_frame) {
            return Err(format!("replay sample range {}–{} exceeds final frame {max_frame}", range.first, range.last));
        }
        if self.plan.counter_frames.last().is_some_and(|&frame| frame > max_frame) {
            return Err("replay counter_frames exceed the final frame".into());
        }
        Ok(())
    }

    pub(super) fn counter_frame(&self, frame: usize) -> bool { self.plan.counter_frames.binary_search(&frame).is_ok() }

    pub(super) fn sample(&mut self, world: &mut World, frame: usize, fixed_step: u64, counters: Option<Value>) -> Result<(), String> {
        if !self.plan.samples(frame) { return Ok(()); }
        if self.counter_frame(frame) != counters.is_some() { return Err(format!("unexpected replay counter data at frame {frame}")); }
        let targets = collect_targets(world, &self.plan.targets).map_err(|err| format!("sample replay frame {frame}, fixed step {fixed_step}: {err}"))?;
        let mut row = json!({ "frame": frame, "fixed_step": fixed_step, "targets": targets });
        if let Some(counters) = counters { row["counters"] = counters; }
        let mut line = serde_json::to_vec(&row)
            .map_err(|err| format!("encode replay sample frame {frame}: {err}"))?;
        line.push(b'\n');
        if self.writer.is_none() {
            if let Some(dir) = self.output.parent().filter(|dir| !dir.as_os_str().is_empty()) {
                fs::create_dir_all(dir).map_err(|err| format!("create replay sample directory {}: {err}", dir.display()))?;
            }
            let file = File::options().write(true).create_new(true).open(&self.output)
                .map_err(|err| format!("create replay sample output {}: {err}", self.output.display()))?;
            self.writer = Some(BufWriter::new(file));
        }
        self.writer.as_mut().unwrap().write_all(&line).map_err(|err| format!("write replay sample frame {frame} to {}: {err}", self.output.display()))?;
        self.finish()
    }

    pub(super) fn queue_exit(mut self, world: &mut World) -> Result<(), String> {
        if self.plan.counter_frames.is_empty() { return Ok(()); }
        let writer = self.writer.take().ok_or("missing replay counter samples")?;
        world.insert_non_send(ExitSample { output: self.output, writer });
        Ok(())
    }

    pub(super) fn finish(&mut self) -> Result<(), String> {
        if let Some(writer) = &mut self.writer {
            writer.flush().map_err(|err| format!("flush replay sample output {}: {err}", self.output.display()))?;
        }
        Ok(())
    }
}

fn collect_targets<'a>(world: &mut World, targets: &'a [Target]) -> Result<BTreeMap<&'a str, Vec<Value>>, String> {
    let mut matches = vec![Vec::new(); targets.len()];
    let mut named = world.query_filtered::<(Entity, Option<&SceneName>, Option<&SceneRecordId>), Or<(With<SceneName>, With<SceneRecordId>)>>();
    for (entity, name, id) in named.iter(world) {
        for (target, matching) in targets.iter().zip(&mut matches) {
            if target.matches(name, id) {
                if matching.len() == target.max_matches {
                    return Err(format!("target {:?} matched more than {} entities", target.key, target.max_matches));
                }
                matching.push(entity);
            }
        }
    }
    let mut hierarchy = SystemState::<SceneHierarchy>::new(world);
    let hierarchy = hierarchy.get(world).map_err(|err| format!("read scene hierarchy: {err}"))?;
    let world = &*world;
    targets.iter().zip(matches).map(|(target, mut matching)| {
        if matching.len() < target.min_matches {
            return Err(format!("target {:?} matched {} entities, requires at least {}", target.key, matching.len(), target.min_matches));
        }
        matching.sort_unstable_by_key(|entity| entity.to_bits());
        let nodes = matching.into_iter().map(|entity| read_node(world, &hierarchy, entity, target)
            .map_err(|err| format!("target {:?}, entity {}: {err}", target.key, entity.to_bits()))).collect::<Result<_, _>>()?;
        Ok((target.key.as_str(), nodes))
    }).collect()
}

fn id(world: &World, entity: Entity) -> Value {
    json!({
        "entity_bits": entity.to_bits(),
        "scene_record_id": world.get::<SceneRecordId>(entity).map(|id| id.0),
        "name": world.get::<SceneName>(entity).map(|name| &name.0),
    })
}

fn read_node(world: &World, hierarchy: &SceneHierarchy<'_, '_>, entity: Entity, target: &Target) -> Result<Value, String> {
    let mut node = id(world, entity);
    node["parent"] = world.get::<ParentEntity>(entity).map_or(Value::Null, |parent| id(world, parent.0));
    node["active"] = json!(world.get::<SceneActive>(entity).is_none_or(|active| active.0));
    node["effective_active"] = json!(hierarchy.is_active(entity));
    if target.transform {
        let transform = world.get::<WorldTransform>(entity).ok_or("WorldTransform missing")?;
        let matrix = transform.to_mat4();
        if !matrix.is_finite() { return Err("WorldTransform is not finite".into()); }
        let determinant = matrix.determinant();
        let rotation = (determinant.is_finite() && determinant != 0.0
            && [matrix.x_axis, matrix.y_axis, matrix.z_axis].into_iter().map(|axis| axis.truncate().length_squared()).all(|axis| axis.is_finite() && axis > 0.0))
            .then(|| matrix.to_scale_rotation_translation().1).filter(|rotation| rotation.is_finite()).map(|rotation| rotation.to_array());
        node["transform"] = json!({ "position": transform.translation().to_array(), "rotation": rotation });
    }
    if target.animation { node["animation"] = read_animation(world, entity, &target.parameters)?; }
    if target.text_bytes > 0 {
        let text = &world.get::<UiText>(entity).ok_or("UiText missing")?.text;
        let mut end = text.len().min(target.text_bytes);
        while !text.is_char_boundary(end) { end -= 1; }
        node["text"] = json!(&text[..end]);
        node["text_truncated"] = json!(end != text.len());
    }
    Ok(node)
}

fn read_animation(world: &World, entity: Entity, requested: &[String]) -> Result<Value, String> {
    let player = world.get::<AnimatorStateMachine>(entity).ok_or("3D AnimatorStateMachine missing")?;
    let controller = world.get::<AnimatorController>(entity);
    let mut parameters = BTreeMap::new();
    for name in requested {
        let parameter = controller.and_then(|controller| controller.parameters.iter().find(|parameter| &parameter.name == name))
            .ok_or_else(|| format!("AnimatorController parameter {name:?} missing"))?;
        parameters.insert(name, match &parameter.value {
            AnimatorParamValue::Float(value) => json!(value),
            AnimatorParamValue::Int(value) => json!(value),
            AnimatorParamValue::Bool(value) | AnimatorParamValue::Trigger(value) => json!(value),
        });
    }
    let graph = controller.map(|controller| {
        let transition = controller.active_transition.map(|(index, progress)| {
            let edge = controller.transitions.get(index);
            json!({ "index": index, "progress": progress, "from": edge.map(|edge| &edge.from_state), "to": edge.map(|edge| &edge.to_state) })
        });
        json!({ "state": controller.current_state, "state_time": controller.state_time, "normalized_time": controller.normalized_time, "transition": transition })
    });
    let clip = player.clips.get(&player.current_state);
    Ok(json!({
        "clip": clip.map(|clip| &clip.name), "clip_key": player.current_state, "clip_time": player.current_time,
        "blending": player.is_blending(), "sampled_joints": player.sampled_poses.len(), "controller": graph, "parameters": parameters,
    }))
}

#[cfg(test)]
mod tests;

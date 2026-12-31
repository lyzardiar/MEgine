//! Fixed-step BT1-06 replay plans and runtime evidence shared by Editor Game and native Player.

use super::{AnimationChannel2D, AnimationDriver2D, AnimationPlayer2D, AnimationRuntime2D, AnimationValue2D, BlendTreeRole2D};
use bevy_ecs::prelude::*;
use me_anim::{anim2d::{AnimationEventParam2D, AnimatorBlendFrame2D, TrackProperty2D}, controller::AnimatorParamValue};
use me_app::App;
use me_render::sprite_skin::{SpriteSkinPose2D, resolved_sprite_rig_2d};
use serde_json::{Value, json};
use std::path::Path;

pub const SCENES: &[&str] = &[
    "assets/animator-blend-tree-1d/scenes/BlendTree.mscene.ron",
    "assets/animator-blend-tree-1d/scenes/MissingTracks.mscene.ron",
    "assets/animator-blend-tree-1d/scenes/Interrupt.mscene.ron",
    "assets/animator-blend-tree-1d/scenes/InvalidTree.mscene.ron",
    "assets/sprite-canvas-animation/scenes/Animator.mscene.ron",
];

pub const DIRECTIONAL_SCENES: &[&str] = &[
    "assets/animator-blend-tree-2d-directional/scenes/BlendTree.mscene.ron",
    "assets/animator-blend-tree-2d-directional/scenes/NoCenter.mscene.ron",
    "assets/animator-blend-tree-2d-directional/scenes/TwoDirections.mscene.ron",
    "assets/animator-blend-tree-2d-directional/scenes/MissingTracks.mscene.ron",
    "assets/animator-blend-tree-2d-directional/scenes/Transition.mscene.ron",
    "assets/animator-blend-tree-2d-directional/scenes/ExitCutoff.mscene.ron",
    "assets/animator-blend-tree-2d-directional/scenes/Interrupt.mscene.ron",
    "assets/animator-blend-tree-2d-directional/scenes/Cook.mscene.ron",
];

pub const SUB_STATE_MACHINE_SCENES: &[&str] = &[
    "assets/animator-sub-state-machine-2d/scenes/SubStateMachine.mscene.ron",
    "assets/animator-sub-state-machine-2d/scenes/Locked.mscene.ron",
    "assets/animator-sub-state-machine-2d/scenes/HardCut.mscene.ron",
    "assets/animator-sub-state-machine-2d/scenes/InvalidLinks.mscene.ron",
    "assets/animator-sub-state-machine-2d/scenes/InvalidEntry.mscene.ron",
];

const SSM_CASES: &[&str] = &["sub-state-machine", "locked", "hard-cut", "invalid-links", "invalid-entry"];

pub const OVERRIDE_LAYER_SCENES: &[&str] = &[
    "assets/animator-override-layer/scenes/Weight0.mscene.ron",
    "assets/animator-override-layer/scenes/Weight25.mscene.ron",
    "assets/animator-override-layer/scenes/Weight50.mscene.ron",
    "assets/animator-override-layer/scenes/Weight100.mscene.ron",
    "assets/animator-override-layer/scenes/Transition.mscene.ron",
    "assets/animator-override-layer/scenes/MissingTracks.mscene.ron",
    "assets/animator-override-layer/scenes/LegacyWithOverride.mscene.ron",
    "assets/animator-override-layer/scenes/Interrupt.mscene.ron",
    "assets/animator-override-layer/scenes/Locked.mscene.ron",
    "assets/animator-override-layer/scenes/Budget.mscene.ron",
    "assets/sprite-canvas-animation/scenes/Animator.mscene.ron",
];

const OVERRIDE_LAYER_CASES: &[&str] = &["weight-0", "weight-25", "weight-50", "weight-100", "override-transition", "override-missing-tracks", "legacy-with-override", "override-interrupt", "override-locked", "override-budget"];

const OVERRIDE_BONE_CASES: &[(&str, &str)] = &[
    ("assets/animator-override-layer/scenes/BoneWeight0.mscene.ron", "bone-weight-0"),
    ("assets/animator-override-layer/scenes/BoneWeight25.mscene.ron", "bone-weight-25"),
    ("assets/animator-override-layer/scenes/BoneWeight50.mscene.ron", "bone-weight-50"),
    ("assets/animator-override-layer/scenes/BoneWeight100.mscene.ron", "bone-weight-100"),
];

#[derive(Clone, Copy)]
pub enum Replay { Weights, Fractional, Exit, MissingTracks, Interrupt, InvalidTree, Legacy, Directional(DirectionalReplay), SubStateMachine(usize), OverrideLayer(usize), OverrideBone(usize) }

#[derive(Clone, Copy)]
pub enum DirectionalReplay { Weights, PartialRadius, Fractional, NearBoundary, InvalidAxes, NoCenter, TwoDirections, MissingTracks, Transition, ExitCutoff, Interrupt, Cook }

pub struct InitialFrame {
    owner: Entity,
    parameter_input: Value,
}

impl Replay {
    pub fn for_scene(scene: &Path) -> Result<&'static [Self], String> {
        use DirectionalReplay as D;
        if let Some(index) = OVERRIDE_BONE_CASES.iter().position(|(path, _)| scene.ends_with(Path::new(path))) {
            const REPLAYS: &[Replay] = &[Replay::OverrideBone(0), Replay::OverrideBone(1), Replay::OverrideBone(2), Replay::OverrideBone(3)];
            return Ok(&REPLAYS[index..=index]);
        }
        if let Some(index) = OVERRIDE_LAYER_SCENES[..OVERRIDE_LAYER_CASES.len()].iter().position(|path| scene.ends_with(Path::new(path))) {
            const REPLAYS: &[Replay] = &[Replay::OverrideLayer(0), Replay::OverrideLayer(1), Replay::OverrideLayer(2),
                Replay::OverrideLayer(3), Replay::OverrideLayer(4), Replay::OverrideLayer(5), Replay::OverrideLayer(6),
                Replay::OverrideLayer(7), Replay::OverrideLayer(8), Replay::OverrideLayer(9)];
            return Ok(&REPLAYS[index..=index]);
        }
        if let Some(index) = SUB_STATE_MACHINE_SCENES.iter().position(|path| scene.ends_with(Path::new(path))) {
            return Ok(match index {
                0 => &[Self::SubStateMachine(0)], 1 => &[Self::SubStateMachine(1)], 2 => &[Self::SubStateMachine(2)],
                3 => &[Self::SubStateMachine(3)], _ => &[Self::SubStateMachine(4)],
            });
        }
        if let Some(index) = DIRECTIONAL_SCENES.iter().position(|path| scene.ends_with(Path::new(path))) {
            return Ok(match index {
                0 => &[Self::Directional(D::Weights), Self::Directional(D::PartialRadius), Self::Directional(D::Fractional), Self::Directional(D::NearBoundary), Self::Directional(D::InvalidAxes)],
                1 => &[Self::Directional(D::NoCenter)],
                2 => &[Self::Directional(D::TwoDirections)],
                3 => &[Self::Directional(D::MissingTracks)],
                4 => &[Self::Directional(D::Transition)],
                5 => &[Self::Directional(D::ExitCutoff)],
                6 => &[Self::Directional(D::Interrupt)],
                _ => &[Self::Directional(D::Cook)],
            });
        }
        match SCENES.iter().position(|path| scene.ends_with(Path::new(path))) {
            Some(0) => Ok(&[Self::Weights, Self::Fractional, Self::Exit]),
            Some(1) => Ok(&[Self::MissingTracks]),
            Some(2) => Ok(&[Self::Interrupt]),
            Some(3) => Ok(&[Self::InvalidTree]),
            Some(4) => Ok(&[Self::Legacy]),
            _ => Err(format!("unsupported Animator blend tree fixture: {}", scene.display())),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Weights => "weights",
            Self::Fractional => "fractional",
            Self::Exit => "exit",
            Self::MissingTracks => "missing-tracks",
            Self::Interrupt => "interrupt",
            Self::InvalidTree => "invalid-tree",
            Self::Legacy => "legacy",
            Self::SubStateMachine(index) => SSM_CASES[index],
            Self::OverrideLayer(index) => OVERRIDE_LAYER_CASES[index],
            Self::OverrideBone(index) => OVERRIDE_BONE_CASES[index].1,
            Self::Directional(case) => match case {
                DirectionalReplay::Weights => "weights",
                DirectionalReplay::PartialRadius => "partial-radius",
                DirectionalReplay::Fractional => "fractional",
                DirectionalReplay::NearBoundary => "near-boundary",
                DirectionalReplay::InvalidAxes => "invalid-axes",
                DirectionalReplay::NoCenter => "no-center",
                DirectionalReplay::TwoDirections => "two-directions",
                DirectionalReplay::MissingTracks => "missing-tracks",
                DirectionalReplay::Transition => "transition",
                DirectionalReplay::ExitCutoff => "exit-cutoff",
                DirectionalReplay::Interrupt => "interrupt",
                DirectionalReplay::Cook => "cook",
            },
        }
    }

    fn last_step(self) -> u64 {
        match self {
            Self::Weights => 9,
            Self::Fractional => 0,
            Self::Exit => 12,
            Self::MissingTracks => 4,
            Self::Interrupt => 10,
            Self::InvalidTree => 2,
            Self::Legacy => 30,
            Self::SubStateMachine(_) => 9,
            Self::OverrideLayer(4) => 6,
            Self::OverrideLayer(5) => 4,
            Self::OverrideLayer(6) => 30,
            Self::OverrideLayer(7 | 8) => 5,
            Self::OverrideLayer(9) => 1,
            Self::OverrideLayer(_) | Self::OverrideBone(_) => 0,
            Self::Directional(case) => match case {
                DirectionalReplay::Weights => 9,
                DirectionalReplay::NearBoundary | DirectionalReplay::InvalidAxes => 3,
                DirectionalReplay::MissingTracks => 4,
                DirectionalReplay::Transition => 12,
                DirectionalReplay::ExitCutoff => 6,
                DirectionalReplay::Interrupt => 10,
                _ => 0,
            },
        }
    }

    fn move_x(self, step: u64) -> Option<f32> {
        match self {
            Self::Weights | Self::MissingTracks => [-4.0, -2.0, -1.0, 0.0, 3.0, 6.0, 9.0, 0.0, 0.0, f32::NAN].get(step as usize).copied(),
            Self::Fractional => Some(1.0),
            Self::Exit | Self::Interrupt => match step {
                0 => Some(0.0),
                9 => Some(3.0),
                10 => Some(-2.0),
                _ => None,
            },
            Self::InvalidTree | Self::Legacy | Self::Directional(_) | Self::SubStateMachine(_) | Self::OverrideLayer(_) | Self::OverrideBone(_) => None,
        }
    }

    /// Called after the runtime and script session exist, before the host dispatches F0.
    pub fn initialize(self, app: &mut App) -> Result<InitialFrame, String> {
        let mut players = app.world.query::<(Entity, &AnimationPlayer2D)>();
        let mut owners = players.iter(&app.world).filter_map(|(entity, player)| {
            matches!(player.driver, AnimationDriver2D::Animator(_)).then_some(entity)
        });
        let owner = owners.next().filter(|_| owners.next().is_none()).ok_or("expected exactly one Animator player in the fixture")?;
        let parameter_input = self.apply_input(app, owner, 0)?;
        AnimationRuntime2D::refresh(&mut app.world);
        Ok(InitialFrame { owner, parameter_input })
    }

    fn apply_input(self, app: &mut App, owner: Entity, step: u64) -> Result<Value, String> {
        let mut runtime = app.world.get_resource_mut::<AnimationRuntime2D>().ok_or("Animator runtime did not start")?;
        let controller = runtime.animator_mut(owner).ok_or("Animator controller is unavailable")?;
        if let Self::Directional(case) = self { return case.apply(controller, step); }
        if matches!(self, Self::OverrideLayer(4 | 5 | 7 | 8)) {
            if step == 1 { controller.fire_trigger("Go"); }
            if step == 2 && matches!(self, Self::OverrideLayer(7 | 8)) {
                controller.fire_trigger("Cut");
                if !runtime.set_override_weight(owner, 0.5) { return Err("could not apply override weight at F2".into()); }
                return Ok(triggers(runtime.animator_mut(owner).ok_or("Animator controller is unavailable")?));
            }
            return Ok(triggers(controller));
        }
        if matches!(self, Self::SubStateMachine(_)) {
            let trigger = match step { 1 => Some("EnterA"), 2 => Some("NextA"), 3 => Some("EnterB"), 4 => Some("Finish"), 8 => Some("ReturnB"), 9 => Some("Reset"), _ => None };
            if let Some(trigger) = trigger { controller.fire_trigger(trigger); }
            return Ok(triggers(controller));
        }
        if let Some(value) = self.move_x(step) {
            if !controller.parameters.iter().any(|param| param.name == "MoveX" && matches!(param.value, AnimatorParamValue::Float(_))) {
                return Err("fixture is missing Float MoveX".into());
            }
            controller.set_float("MoveX", value);
        }
        if matches!(self, Self::Exit | Self::Interrupt) && step == 1 {
            if !controller.parameters.iter().any(|param| param.name == "Go" && matches!(param.value, AnimatorParamValue::Bool(_))) {
                return Err("fixture is missing Bool Go".into());
            }
            controller.set_bool("Go", true);
        }
        if matches!((self, step), (Self::Exit, 12) | (Self::Interrupt, 9)) {
            if !controller.parameters.iter().any(|param| param.name == "Return" && matches!(param.value, AnimatorParamValue::Trigger(_))) {
                return Err("fixture is missing Trigger Return".into());
            }
            controller.fire_trigger("Return");
        }
        Ok(parameter(controller.parameters.iter().find(|param| param.name == "MoveX").map(|param| &param.value)))
    }

    pub fn record(self, app: &mut App, initial: InitialFrame, output: &Path, mut tick: impl FnMut(&mut App) -> Result<(), String>) -> Result<(), String> {
        if app.world.get_non_send::<me_script::ScriptHost>().is_none_or(|host| !host.enabled) {
            return Err("Play did not start the script session".into());
        }
        let InitialFrame { owner, parameter_input } = initial;
        let mut first = read_step(&app.world, owner, 0, parameter_input).map_err(|error| format!("{} F0: {error}", self.name()))?;
        if matches!(self, Self::OverrideBone(_)) {
            let (bones, overrides) = bone_channels(&app.world, owner)?;
            first["channels"].as_array_mut().ok_or("missing F0 channels")?.extend(bones);
            first["bone_overrides"] = json!(overrides);
        }
        let mut steps = vec![first];
        for step in 1..=self.last_step() {
            let input = self.apply_input(app, owner, step)?;
            tick(app)?;
            steps.push(read_step(&app.world, owner, step, input).map_err(|error| format!("{} F{step}: {error}", self.name()))?);
        }
        let summary = app.world.resource::<AnimationRuntime2D>().event_summary();
        let mut report = json!({
            "schema_version": 1, "case": self.name(), "steps": steps,
            "event_summary": {"dispatched": summary.dispatched, "slot_commits": summary.slot_commits,
                "slot_rollbacks": summary.slot_rollbacks, "skipped": summary.skipped, "warnings": summary.warnings},
        });
        if matches!(self, Self::OverrideBone(_)) {
            AnimationRuntime2D::stop_player(&mut app.world, owner);
            let (channels, overrides) = bone_channels(&app.world, owner)?;
            let runtime = app.world.resource::<AnimationRuntime2D>();
            report["stop"] = json!({"step": runtime.steps(), "channels": channels, "bone_overrides": overrides,
                "base_state_present": runtime.animator_fixed_frame(owner).is_some(), "override_state_present": runtime.override_fixed_frame(owner).is_some()});
        }
        let path = output.join(format!("{}.json", self.name()));
        std::fs::create_dir_all(output).map_err(|error| format!("create {}: {error}", output.display()))?;
        let bytes = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
        std::fs::write(&path, bytes).map_err(|error| format!("write {}: {error}", path.display()))?;
        println!("Animator blend tree {} F0–F{}: {}", self.name(), self.last_step(), path.display());
        if summary.slot_rollbacks != 0 { return Err(format!("{} had {} script slot rollbacks", self.name(), summary.slot_rollbacks)); }
        Ok(())
    }
}

impl DirectionalReplay {
    fn apply(self, controller: &mut me_anim::AnimatorController, step: u64) -> Result<Value, String> {
        use AnimatorParamValue::{Bool, Float};
        let base = [[0.0, 0.0], [0.5, 0.0], [1.0, 1.0], [0.0, 1.0], [-1.0, 1.0],
            [0.0, -1.0], [1.0, -1.0], [1.0, 0.0], [f32::NAN, 0.0], [f32::INFINITY, 1.0]];
        let xy = match self {
            Self::Weights | Self::MissingTracks => base[step as usize],
            Self::PartialRadius => [0.3, 0.4],
            Self::Fractional => [1.0, (std::f32::consts::PI / 8.0).tan()],
            Self::NearBoundary => [[1.0, 1e-6], [1.0, -1e-6], [1.0, 1.0 - 1e-6], [1.0, 1.0 + 1e-6]][step as usize],
            Self::InvalidAxes => [0.5, 1.0],
            Self::NoCenter => [0.0, -0.0],
            Self::TwoDirections => [-1.0, -1.0],
            Self::Transition | Self::Interrupt if step >= 9 => [1.0, 0.0],
            _ => [0.0; 2],
        };
        let values = match (self, step) {
            (Self::InvalidAxes, 1) => [None, Some(Float(xy[1]))],
            (Self::InvalidAxes, 2) => [Some(Float(xy[0])), Some(Bool(true))],
            (Self::InvalidAxes, 3) => [Some(Float(xy[0])), Some(Float(f32::NEG_INFINITY))],
            _ => xy.map(|value| Some(Float(value))),
        };
        for (name, value) in ["MoveX", "MoveY"].into_iter().zip(values.iter()) {
            controller.parameters.retain(|param| param.name != name);
            if let Some(value) = value { controller.parameters.push(me_anim::AnimatorParam { name: name.into(), value: value.clone() }); }
        }
        if matches!(self, Self::Transition | Self::ExitCutoff | Self::Interrupt) && step == 1 { controller.set_bool("Go", true); }
        if matches!((self, step), (Self::Transition, 12) | (Self::Interrupt, 9)) { controller.fire_trigger("Return"); }
        Ok(json!(values.each_ref().map(|value| parameter(value.as_ref()))))
    }
}

fn tree_input(tree: &super::BlendTreeFrame2D) -> Value {
    tree.directional.as_ref().map_or_else(|| parameter(tree.parameter_input.as_ref()), |xy| json!(xy.input.each_ref().map(|value| parameter(value.as_ref()))))
}

fn tree_effective(tree: &super::BlendTreeFrame2D) -> Value {
    tree.directional.as_ref().map_or_else(|| json!(tree.parameter_effective), |xy| json!(xy.effective))
}

fn parameter(input: Option<&AnimatorParamValue>) -> Value {
    match input {
        Some(AnimatorParamValue::Float(value)) if value.is_nan() => json!("NaN"),
        Some(AnimatorParamValue::Float(value)) if *value == f32::INFINITY => json!("Infinity"),
        Some(AnimatorParamValue::Float(value)) if *value == f32::NEG_INFINITY => json!("-Infinity"),
        Some(AnimatorParamValue::Float(value)) => json!(value),
        Some(AnimatorParamValue::Bool(value)) => json!({"bool": value}),
        Some(AnimatorParamValue::Trigger(value)) => json!({"trigger": value}),
        Some(other) => json!(other),
        None => Value::Null,
    }
}

fn blend(frame: AnimatorBlendFrame2D) -> Value {
    json!({"edge": frame.transition_index, "steps": frame.steps, "progress": frame.progress, "weight": frame.weight,
        "source_state_index": frame.source_state_index, "source_tick": frame.source_tick, "target_tick": frame.target_tick,
        "source_is_frozen": frame.source_is_frozen})
}

fn triggers(controller: &me_anim::AnimatorController) -> Value {
    Value::Object(controller.parameters.iter().filter_map(|param| match param.value {
        AnimatorParamValue::Trigger(value) => Some((param.name.clone(), json!(value))),
        _ => None,
    }).collect())
}

fn read_step(world: &World, owner: Entity, step: u64, input: Value) -> Result<Value, String> {
    let runtime = world.get_resource::<AnimationRuntime2D>().ok_or("Animator runtime did not start")?;
    if runtime.steps() != step { return Err(format!("expected fixed step {step}, got {}", runtime.steps())); }
    let frame = runtime.animator_fixed_frame(owner).ok_or("missing fixed-step Animator readout")?;
    let motion = runtime.frame(owner).ok_or("missing Animator motion readout")?;
    let primary = frame.trees.iter().find(|tree| tree.role == BlendTreeRole2D::Target).or_else(|| frame.trees.first());
    let mut children = Vec::new();
    let mut trees = Vec::new();
    for tree in &frame.trees {
        let role = match tree.role { BlendTreeRole2D::Source => "source", BlendTreeRole2D::Target => "target" };
        if let Some(xy) = &tree.directional {
            trees.push(json!({"role": role, "state": tree.state, "state_time": tree.state_time, "parameters": xy.names,
                "parameter_input": tree_input(tree), "parameter_effective": xy.effective, "parameter_fallback": xy.fallback}));
            let offset = usize::from(tree.children.first().is_some_and(|child| child.direction.is_none()));
            children.extend(tree.children.iter().map(|child| json!({
                "role": role, "state": tree.state, "center": child.direction.is_none(), "direction_index": child.index.checked_sub(offset),
                "coordinates": child.direction, "clip_guid": child.clip.to_string(), "raw_tick": child.raw_tick, "local_tick": child.local_tick,
                "weight": child.weight, "dominant": child.dominant,
            })));
            continue;
        }
        trees.push(json!({"role": role, "state": tree.state, "state_time": tree.state_time, "parameter": tree.parameter,
            "parameter_input": parameter(tree.parameter_input.as_ref()), "parameter_effective": tree.parameter_effective}));
        children.extend(tree.children.iter().map(|child| json!({
            "role": role, "state": tree.state, "threshold_index": child.index, "threshold": child.threshold,
            "clip_guid": child.clip.to_string(), "raw_tick": child.raw_tick, "local_tick": child.local_tick,
            "weight": child.weight, "dominant": child.dominant,
        })));
    }
    let transition = &frame.transition;
    let (controller, frozen) = runtime.animator_evidence(owner).ok_or("missing Animator evidence source")?;
    let edge_index = transition.active.map(|blend| blend.transition_index).or(transition.completed).or(transition.started);
    let edge = if controller.sub_state_machine_2d.is_some() { None }
        else { edge_index.map(|index| controller.transitions.get(index).ok_or("missing transition edge")).transpose()? };
    let frozen_channels = transition.active.filter(|blend| blend.source_is_frozen).map(|_| {
        frozen.iter().map(|write| channel(write.slot, write.channel.property, &write.value)).collect::<Vec<_>>()
    });
    let events = runtime.delivered_events();
    if events.iter().any(|event| event.step != step || event.player != owner) { return Err("unexpected fixed-step event delivery".into()); }
    let events = events.iter().map(|event| json!({
        "sequence": event.sequence, "state": event.state, "clip_guid": event.clip.to_string(), "tick": event.marker.tick,
        "marker_index": event.marker_index, "function": event.marker.function, "slot": event.marker.slot,
        "script_slots": event.committed_script_slots,
        "parameter": match &event.marker.param { AnimationEventParam2D::None => None, param => Some(param) },
    })).collect::<Vec<_>>();
    let diagnostics = runtime.blend_tree_diagnostics().iter().filter(|entry| entry.player == owner).map(|entry| json!({
        "controller_guid": entry.controller.to_string(), "state": entry.state, "kind": format!("{:?}", entry.kind), "detail": entry.detail,
    })).collect::<Vec<_>>();
    let mut report = json!({
        "step": step, "state": frame.state, "state_time": frame.state_time, "normalized_time": frame.normalized_time,
        "clip_guid": motion.clip.map(|clip| clip.to_string()), "local_tick": motion.tick,
        "parameter_input": primary.map_or_else(|| input.clone(), tree_input),
        "parameter_effective": primary.map(tree_effective), "trees": trees, "children": children,
        "transition": {"started": transition.started, "completed": transition.completed, "weight": transition.weight(),
            "edge": edge.map(|edge| format!("{}->{}", edge.from_state, edge.to_state)),
            "active": transition.active.map(blend), "interrupted": transition.interrupted.map(blend), "frozen_channels": frozen_channels},
        "channels": channels(world, owner)?, "events": events, "diagnostics": diagnostics,
    });
    if let Some(layer) = runtime.override_fixed_frame(owner) {
        report["raw_tick"] = json!(frame.raw_tick);
        let local_tick = controller.override_layer_2d.as_ref().and_then(|graph| graph.states.iter().find(|state| state.name == layer.frame.state))
            .and_then(|state| state.motion_2d.as_ref()).and_then(|clip| runtime.assets().clip(clip).ok())
            .map(|clip| clip.timing().playback_tick(layer.frame.state_time));
        report["override"] = json!({"step": layer.step, "weight": layer.weight, "state": layer.frame.state,
            "raw_tick": layer.frame.raw_tick, "local_tick": local_tick, "transition_weight": layer.frame.transition.weight()});
        if controller.parameters.iter().any(|parameter| parameter.name == "Cut") {
            report["override"]["transition"] = json!({"active": layer.frame.transition.active.map(blend), "started": layer.frame.transition.started,
                "completed": layer.frame.transition.completed, "interrupted": layer.frame.transition.interrupted.map(blend)});
        }
        report["triggers_after"] = triggers(controller);
        for (trace, event) in report["events"].as_array_mut().into_iter().flatten().zip(runtime.delivered_events()) {
            trace["layer"] = json!(format!("{:?}", event.layer));
        }
    }
    if let Some(graph) = &controller.sub_state_machine_2d {
        let player = world.get::<AnimationPlayer2D>(owner).ok_or("missing Animator player")?;
        let AnimationDriver2D::Animator(reference) = &player.driver else { return Err("missing Controller reference".into()) };
        let edge_id = |index: usize| graph.edges.get(index).map(|edge| edge.id);
        let group = frame.group_id.and_then(|id| graph.groups.iter().find(|group| group.id == id));
        report["controller_guid"] = json!(reference.guid.to_string());
        report["path"] = if frame.state.is_empty() { Value::Null } else if let Some(group) = group {
            json!(format!("Root/{}/{}", group.name, frame.state))
        } else { json!(format!("Root/{}", frame.state)) };
        report["leaf_id"] = json!(frame.leaf_id);
        report["group_id"] = json!(frame.group_id);
        report["raw_tick"] = json!(frame.raw_tick);
        report["triggers_before"] = input;
        report["triggers_after"] = triggers(controller);
        report["transition"]["edge_id"] = json!(edge_index.and_then(edge_id));
        report["transition"]["started_id"] = json!(transition.started.and_then(edge_id));
        report["transition"]["completed_id"] = json!(transition.completed.and_then(edge_id));
        report["transition"]["interrupted_id"] = json!(transition.interrupted.and_then(|blend| edge_id(blend.transition_index)));
    }
    Ok(report)
}

fn channels(world: &World, owner: Entity) -> Result<Vec<Value>, String> {
    let player = world.get::<AnimationPlayer2D>(owner).ok_or("Animator player was removed")?;
    let bindings = player.bindings().iter().map(|(&slot, binding)| {
        binding.target(world).map(|target| (slot, target)).ok_or_else(|| format!("unresolved animation binding {slot}"))
    });
    let mut channels = Vec::new();
    for binding in std::iter::once(Ok((0, owner))).chain(bindings) {
        let (slot, target) = binding?;
        for property in TrackProperty2D::ALL {
            let Some(value) = (AnimationChannel2D { target, property }).read(world) else { continue };
            channels.push(channel(slot, property, &value));
        }
    }
    Ok(channels)
}

fn bone_channels(world: &World, owner: Entity) -> Result<(Vec<Value>, Vec<u32>), String> {
    let slot = 1;
    let target = world.get::<AnimationPlayer2D>(owner).and_then(|player| player.bindings().get(&slot))
        .and_then(|binding| binding.target(world)).ok_or("missing bone fixture binding in slot 1")?;
    let rig = resolved_sprite_rig_2d(world, target).ok_or("missing resolved rig for bone fixture")?;
    let overrides = world.get::<SpriteSkinPose2D>(target).map(|pose| &pose.overrides);
    let channels = rig.asset().skeleton.joints.iter().map(|joint| {
        let pose = overrides.and_then(|poses| poses.get(&joint.id)).copied().unwrap_or(joint.bind_pose);
        channel(slot, TrackProperty2D::BonePose2D(joint.id), &AnimationValue2D::BonePose2D(pose))
    }).collect();
    Ok((channels, overrides.into_iter().flat_map(|poses| poses.keys().copied()).collect()))
}

fn channel(slot: u32, property: TrackProperty2D, value: &AnimationValue2D) -> Value {
    let sample = match value {
        AnimationValue2D::Sprite(frame) => json!({"guid": frame.guid.map(|guid| guid.to_string()), "slice": frame.slice_id}),
        AnimationValue2D::Rgb(value) => json!(value),
        AnimationValue2D::Position(value) => json!(value),
        AnimationValue2D::Translation(value) => json!(value),
        AnimationValue2D::Opacity(value) | AnimationValue2D::FillAmount(value) | AnimationValue2D::Scalar(value) => json!(value),
        AnimationValue2D::Vec2(value) => json!(value),
        AnimationValue2D::Vec3(value) => json!(value),
        AnimationValue2D::BonePose2D(value) => json!(value),
    };
    json!({"slot": slot, "property": format!("{property:?}"), "value": sample})
}

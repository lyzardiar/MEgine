//! Optional parameter events applied immediately before numbered offscreen fixed steps.

use me_anim::AnimatorParamValue;
use me_app::App;
use me_scene::{SceneName, animation_2d::{AnimationPlayer2D, AnimationRuntime2D}};
use serde::Deserialize;
use std::{collections::VecDeque, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    frame: u32,
    owner: String,
    parameter: String,
    // Omitted value fires a Trigger; a bool sets a Bool parameter.
    value: Option<bool>,
}

pub struct AnimatorStepEvents(VecDeque<Event>);

impl AnimatorStepEvents {
    pub fn load(path: &Path, max_frame: u32) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|err| format!("read animator events {}: {err}", path.display()))?;
        let events: Vec<Event> = serde_json::from_slice(&bytes).map_err(|err| format!("parse animator events {}: {err}", path.display()))?;
        if events.iter().any(|event| event.frame == 0 || event.frame > max_frame)
            || events.windows(2).any(|pair| pair[0].frame > pair[1].frame) {
            return Err(format!("animator events must be ordered and within F1..F{max_frame}"));
        }
        Ok(Self(events.into()))
    }

    pub fn before_step(&mut self, app: &mut App, frame: u32) -> Result<(), String> {
        while self.0.front().is_some_and(|event| event.frame == frame) {
            let event = self.0.pop_front().unwrap();
            let world = &mut app.world;
            let mut query = world.query::<(me_ecs::Entity, &SceneName, &AnimationPlayer2D)>();
            let mut owners = query.iter(world).filter(|(_, name, _)| name.0 == event.owner);
            let Some((owner, _, _)) = owners.next() else { return Err(format!("F{frame}: missing animator owner {:?}", event.owner)); };
            if owners.next().is_some() { return Err(format!("F{frame}: duplicate animator owner {:?}", event.owner)); }
            let mut runtime = world.resource_mut::<AnimationRuntime2D>();
            let animator = runtime.animator_mut(owner).ok_or_else(|| format!("F{frame}: no live Animator for {:?}", event.owner))?;
            let parameter = animator.parameters.iter().find(|param| param.name == event.parameter).map(|param| &param.value);
            match (parameter, event.value) {
                (Some(AnimatorParamValue::Bool(_)), Some(value)) => animator.set_bool(&event.parameter, value),
                (Some(AnimatorParamValue::Trigger(_)), None) => animator.fire_trigger(&event.parameter),
                _ => return Err(format!("F{frame}: invalid animator parameter/type {:?} on {:?}", event.parameter, event.owner)),
            }
        }
        Ok(())
    }

    pub fn report(app: &mut App) {
        let world = &mut app.world;
        let owners: Vec<_> = world.query::<(me_ecs::Entity, &SceneName, &AnimationPlayer2D)>()
            .iter(world).map(|(id, name, _)| (id, name.0.clone())).collect();
        let mut runtime = world.resource_mut::<AnimationRuntime2D>();
        let frame = runtime.steps();
        for (id, owner) in owners {
            let Some(ctrl) = runtime.animator_mut(id) else { continue };
            println!("AnimatorStep {}", serde_json::json!({ "frame": frame, "owner": owner, "transition": ctrl.active_transition, "parameters": ctrl.parameters }));
        }
    }
}

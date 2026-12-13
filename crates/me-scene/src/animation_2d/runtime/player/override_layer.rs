use super::{AnimationAssets2D, AnimationChannel2D, AnimationPlayer2D, AnimationPose2D, AnimationValue2D,
    AnimatorController, AnimatorOverrideFrame2D, AnimatorPlayback, AssetGuid, BlendPose, BlendTreeDiagnostic2D,
    ClipEventCursor2D, Entity, HashMap, PlayerSweep, Sample, World};
use super::blend_pose::{baseline_value, blend_value, is_discrete};
use crate::animation_2d::{AnimationEventLayer2D, AnimationWrite2D, BlendTreeFault2D};
use me_anim::controller::{AnimatorParamValue, OverrideLayer2D};

pub(super) struct OverridePlayback {
    authored: AnimatorController,
    animator: AnimatorPlayback,
    cursor: ClipEventCursor2D,
    blend: BlendPose,
    pending_weight: f32,
    pub readout: AnimatorOverrideFrame2D,
}

impl OverridePlayback {
    pub fn load(assets: &AnimationAssets2D, controller: &AnimatorController, guid: AssetGuid, fixed_dt: f64, owner: Entity,
        faults: &mut Vec<BlendTreeDiagnostic2D>) -> Option<Self> {
        let mut report = |kind, detail| faults.push(BlendTreeDiagnostic2D { player: owner, controller: guid, state: String::new(), kind, detail });
        let weight = controller.override_layer_2d.as_ref().map_or(0.0, |layer| {
            OverrideLayer2D::validate_weight(layer.weight).unwrap_or_else(|error| {
                report(BlendTreeFault2D::InvalidOverrideWeight, format!("Animator {guid} override_layer_2d.weight: {error}"));
                0.0
            })
        });
        if let Err(error) = assets.validate_override_layer_graph(guid, controller) {
            report(BlendTreeFault2D::InvalidOverrideLayer, error);
            return None;
        }
        let layer = controller.override_layer_2d.as_ref()?;
        let authored = layer.as_controller(controller);
        let animator = AnimatorPlayback::new(&authored, guid, assets, fixed_dt);
        Some(Self { authored, animator, cursor: ClipEventCursor2D::default(), blend: BlendPose::default(), pending_weight: weight,
            readout: AnimatorOverrideFrame2D { step: 0, weight, frame: Default::default() } })
    }

    pub fn set_fixed_dt(&mut self, fixed_dt: f64) { self.animator.set_fixed_dt(fixed_dt); }

    pub fn set_weight(&mut self, weight: f32) -> bool {
        if !weight.is_finite() { return false; }
        self.pending_weight = if weight <= 0.0 { 0.0 } else { weight.min(1.0) };
        true
    }

    pub fn latch(&mut self, base: &AnimatorPlayback, advance: bool) {
        if advance {
            self.readout.weight = self.pending_weight;
            self.animator.controller.parameters.clone_from(&base.controller.parameters);
        }
    }

    pub fn restore_latched_parameters(&self, base: &mut AnimatorPlayback) {
        base.controller.parameters.clone_from(&self.animator.controller.parameters);
    }

    pub fn sample<'a>(&mut self, assets: &'a AnimationAssets2D, base: &mut AnimatorPlayback, owner: Entity, speed: f32,
        advance: bool, observe: bool, mut sweep: Option<&mut PlayerSweep<'_>>, faults: &mut Vec<BlendTreeDiagnostic2D>) -> Sample<'a> {
        if self.authored.states.is_empty() { return Sample::default(); }
        if let Some(sweep) = &mut sweep { sweep.set_layer(AnimationEventLayer2D::Override, self.readout.weight == 0.0); }
        let sample = match self.animator.sample(assets, &self.authored, owner, speed, advance, observe, sweep, &mut self.cursor) {
            Ok((sample, _)) => sample,
            Err((_, detail)) => {
                faults.push(BlendTreeDiagnostic2D { player: owner, controller: self.animator.guid, state: String::new(),
                    kind: BlendTreeFault2D::InvalidOverrideLayer, detail: format!("override_layer_2d: {detail}") });
                return Sample::default();
            }
        };
        if observe && let Some(frame) = &self.animator.fixed_frame { self.readout.frame.clone_from(frame); }
        if advance {
            for (param, overlay) in base.controller.parameters.iter_mut().zip(&self.animator.controller.parameters) {
                if let (AnimatorParamValue::Trigger(base), AnimatorParamValue::Trigger(overlay)) = (&mut param.value, &overlay.value) {
                    *base &= *overlay;
                }
            }
        }
        sample
    }

    pub fn compose(&mut self, mut base: AnimationPose2D, world: &World, owner: Entity, player: &AnimationPlayer2D,
        sample: Sample<'_>, assets: &AnimationAssets2D, baselines: &HashMap<AnimationChannel2D, AnimationValue2D>) -> AnimationPose2D {
        let lower = base.writes().iter().map(|write| (write.channel, &write.value)).collect();
        let mut overlay = AnimationPose2D::default();
        self.blend.publish_with_lower(&mut overlay, world, owner, player, sample, assets, baselines, Some((self.animator.guid, &lower)));
        let weight = self.readout.weight;
        if weight == 0.0 {
            base.blend_layer_faults(&overlay, self.animator.guid, false);
            return base;
        }

        let upper: HashMap<_, _> = overlay.writes().iter().map(|write| (write.channel, &write.value)).collect();
        let mut composed = AnimationPose2D::default();
        composed.blend_faults(&base);
        for write in base.writes() {
            let value = upper.get(&write.channel).map_or_else(|| write.value.clone(), |upper| {
                blend_value(write.channel, &write.value, upper, weight, 0.5)
            });
            composed.publish_write(AnimationWrite2D { value, ..write.clone() }, AssetGuid::ZERO, None);
        }
        let mut missing_baselines = Vec::new();
        for write in overlay.writes().iter().filter(|write| !lower.contains_key(&write.channel)) {
            let value = if is_discrete(write.channel) {
                if weight < 0.5 { continue; }
                write.value.clone()
            } else if weight == 1.0 {
                write.value.clone()
            } else {
                let Some(authored) = baseline_value(world, baselines, write.channel) else {
                    missing_baselines.push((write.slot, write.channel));
                    continue;
                };
                blend_value(write.channel, &authored, &write.value, weight, 0.5)
            };
            composed.publish_write(AnimationWrite2D { value, ..write.clone() }, AssetGuid::ZERO, None);
        }
        for (slot, channel) in missing_baselines {
            overlay.missing_layer_baseline(owner, slot, channel, self.animator.guid, crate::record_keys::record_id(world, channel.target));
        }
        composed.blend_layer_faults(&overlay, self.animator.guid, weight >= 0.5);
        composed
    }
}

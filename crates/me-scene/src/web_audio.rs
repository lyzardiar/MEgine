//! The browser player consumes committed, detached 2D one-shots.
use bevy_ecs::prelude::Resource;
use me_audio::{AudioClipRef, AudioSource, VOICE_LIMIT, sanitize_pitch};
use me_ecs::{Entity, World};

pub use me_audio::BuiltInAudioClip;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WebOneShot {
    pub clip: BuiltInAudioClip,
    pub gain: f32,
    pub pitch: f32,
}

#[derive(Default, Resource)]
pub struct WebOneShotAudio {
    enabled: bool,
    pending: Vec<WebOneShot>,
}

impl WebOneShotAudio {
    pub fn install_if_present(world: &mut World) -> bool {
        let Some(component) = world.component_id::<AudioSource>() else { return false; };
        let present = world.archetypes().iter().filter(|archetype| archetype.contains(component))
            .flat_map(|archetype| archetype.entities())
            .any(|row| world.get::<AudioSource>(row.id()).and_then(supported_clip).is_some());
        if present { world.get_resource_or_init::<Self>(); }
        present
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled { self.pending.clear(); }
    }

    pub fn drain(&mut self) -> impl Iterator<Item = WebOneShot> + '_ { self.pending.drain(..) }

    fn has_room(&self, staged: usize) -> bool { self.enabled && staged < VOICE_LIMIT - self.pending.len() }
}

fn supported_clip(source: &AudioSource) -> Option<BuiltInAudioClip> {
    if source.spatial || source.output_group.is_some() { return None; }
    let AudioClipRef::BuiltIn(name) = &source.clip else { return None; };
    BuiltInAudioClip::from_name(name)
}

fn source(world: &World, entity: Entity) -> Option<(&AudioSource, BuiltInAudioClip)> {
    let source = world.get::<AudioSource>(entity)?;
    let clip = supported_clip(source)?;
    crate::audio_listener::listener_hierarchy_active(world, entity).then_some((source, clip))
}

pub(super) fn can_stage(world: &World, entity: Entity, staged: usize) -> bool {
    world.get_resource::<WebOneShotAudio>().is_some_and(|queue| queue.has_room(staged)) && source(world, entity).is_some()
}

pub(super) fn enqueue(world: &mut World, entity: Entity, volume_scale: f32) {
    if !world.get_resource::<WebOneShotAudio>().is_some_and(|queue| queue.has_room(0)) { return; }
    let Some((source, clip)) = source(world, entity) else { return; };
    let gain = source.one_shot_2d_gain(volume_scale);
    if gain <= 0.0 { return; }
    let pitch = sanitize_pitch(source.pitch) as f32;
    world.resource_mut::<WebOneShotAudio>().pending.push(WebOneShot { clip, gain, pitch });
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::{ParentEntity, SceneActive};

    #[test]
    fn disabled_queue_drops_old_requests_and_bounds_staged_work() {
        let mut world = World::new();
        assert!(!WebOneShotAudio::install_if_present(&mut world));
        world.spawn(AudioSource::default());
        assert!(!WebOneShotAudio::install_if_present(&mut world));
        let entity = world.spawn(AudioSource { clip: AudioClipRef::BuiltIn("beep".into()), spatial: false, volume: 0.5, pitch: 8.0, ..Default::default() }).id();
        assert!(WebOneShotAudio::install_if_present(&mut world));
        assert!(!can_stage(&world, entity, 0));
        enqueue(&mut world, entity, 1.0);
        world.resource_mut::<WebOneShotAudio>().set_enabled(true);
        assert!(can_stage(&world, entity, VOICE_LIMIT - 1));
        assert!(!can_stage(&world, entity, VOICE_LIMIT));
        assert_eq!(world.resource_mut::<WebOneShotAudio>().drain().count(), 0);
        for _ in 0..=VOICE_LIMIT { enqueue(&mut world, entity, 0.5); }
        assert!(!can_stage(&world, entity, 0));
        let events: Vec<_> = world.resource_mut::<WebOneShotAudio>().drain().collect();
        assert_eq!(events, vec![WebOneShot { clip: BuiltInAudioClip::Beep, gain: 0.25, pitch: 4.0 }; VOICE_LIMIT]);
        enqueue(&mut world, entity, 1.0);
        let mut queue = world.resource_mut::<WebOneShotAudio>();
        queue.set_enabled(false);
        queue.set_enabled(true);
        assert_eq!(queue.drain().count(), 0);
    }

    #[test]
    fn commit_checks_source_and_ancestor_again() {
        let mut world = World::new();
        let mut queue = WebOneShotAudio::default();
        queue.set_enabled(true);
        world.insert_resource(queue);
        let parent = world.spawn(SceneActive(true)).id();
        let entity = world.spawn((ParentEntity(parent), AudioSource { clip: AudioClipRef::BuiltIn("chime".into()), spatial: false, ..Default::default() })).id();
        assert!(can_stage(&world, entity, 0));
        world.entity_mut(parent).insert(SceneActive(false));
        enqueue(&mut world, entity, 1.0);
        world.entity_mut(parent).insert(SceneActive(true));
        world.get_mut::<AudioSource>(entity).unwrap().spatial = true;
        assert!(!can_stage(&world, entity, 0));
        enqueue(&mut world, entity, 1.0);
        assert_eq!(world.resource_mut::<WebOneShotAudio>().drain().count(), 0);
    }
}

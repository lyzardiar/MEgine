//! Browser audio resources used by the scene script host and player.
use bevy_ecs::prelude::Resource;
use me_audio::{AudioBus, AudioClipRef, AudioSource, MixerGroupId, VOICE_LIMIT, sanitize_pitch};
use me_base::AssetGuid;
use me_ecs::{Entity, World};
use std::collections::BTreeSet;

pub use me_audio::BuiltInAudioClip;
#[cfg(feature = "audio")]
mod mixer;
#[cfg(all(feature = "audio", target_arch = "wasm32"))]
pub use mixer::{WebGainRamp, WebMixer};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WebOneShot {
    pub clip: WebClipId,
    pub gain: f32,
    pub pitch: f32,
    pub bus: AudioBus,
    pub group: Option<MixerGroupId>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum WebClipId { BuiltIn(BuiltInAudioClip), Asset(AssetGuid) }

impl WebClipId {
    pub fn from_source(source: &AudioSource) -> Option<Self> {
        match &source.clip {
            AudioClipRef::None => BuiltInAudioClip::from_name(&source.clip_id).map(Self::BuiltIn),
            AudioClipRef::BuiltIn(name) => BuiltInAudioClip::from_name(name).map(Self::BuiltIn),
            AudioClipRef::Asset { guid, .. } => Some(Self::Asset(*guid)),
        }
    }
}

#[derive(Default, Resource)]
pub struct WebOneShotAudio {
    enabled: bool,
    assets: BTreeSet<AssetGuid>,
    pending: Vec<WebOneShot>,
}

impl WebOneShotAudio {
    pub fn install_if_present(world: &mut World) -> bool {
        Self::install_with_assets(world, [])
    }

    pub fn install_with_assets(world: &mut World, assets: impl IntoIterator<Item = AssetGuid>) -> bool {
        let Some(component) = world.component_id::<AudioSource>() else { return false; };
        let assets: BTreeSet<_> = assets.into_iter().collect();
        let present = world.archetypes().iter().filter(|archetype| archetype.contains(component))
            .flat_map(|archetype| archetype.entities())
            .any(|row| world.get::<AudioSource>(row.id()).and_then(WebClipId::from_source).is_some_and(|clip| available(clip, &assets)));
        if present { world.insert_resource(Self { assets, ..Default::default() }); }
        present
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled { self.pending.clear(); }
    }

    pub fn drain(&mut self) -> impl Iterator<Item = WebOneShot> + '_ { self.pending.drain(..) }

    fn has_room(&self, staged: usize) -> bool { self.enabled && staged < VOICE_LIMIT - self.pending.len() }
}

fn available(clip: WebClipId, assets: &BTreeSet<AssetGuid>) -> bool {
    match clip { WebClipId::BuiltIn(_) => true, WebClipId::Asset(guid) => assets.contains(&guid) }
}

fn source(world: &World, entity: Entity) -> Option<(&AudioSource, WebClipId)> {
    let source = world.get::<AudioSource>(entity)?;
    let clip = WebClipId::from_source(source)?;
    let queue = world.get_resource::<WebOneShotAudio>()?;
    (!source.spatial && available(clip, &queue.assets) && crate::audio_listener::listener_hierarchy_active(world, entity)).then_some((source, clip))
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
    let shot = WebOneShot { clip, gain, pitch, bus: source.bus, group: source.output_group.as_ref().map(|group| group.id) };
    world.resource_mut::<WebOneShotAudio>().pending.push(shot);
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
        assert_eq!(events, vec![WebOneShot { clip: WebClipId::BuiltIn(BuiltInAudioClip::Beep), gain: 0.25, pitch: 4.0, bus: AudioBus::Sfx, group: None }; VOICE_LIMIT]);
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

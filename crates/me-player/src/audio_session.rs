//! Player attachment to the shared scene voice engine and cooked audio backing index.

use me_app::App;
use me_asset::{AssetError, AssetLease, AssetMeta, AssetServer, AudioAssetIndex, CookCache, CookedAudioClip, ImporterKind, LoadedAsset, ReadyAssetServer, SharedAudioClip, cook_audio, resolve_audio_backing};
use me_audio::{AudioClipRef, AudioEngine, AudioFileClip, AudioListener, AudioSource};
use me_base::AssetGuid;
use me_ecs::{Entity, Resource, World, bevy_ecs};
use me_project::audio_mixer::MixerSnapshotId;
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}, sync::Arc};

#[cfg(test)]
mod tests;

pub(crate) type PreparedAudio = BTreeMap<AssetGuid, (String, Option<Arc<SharedAudioClip>>)>;

pub(crate) struct AudioReplacement {
    attempted: BTreeSet<AssetGuid>,
    retired: Vec<AssetLease>,
}

#[derive(Default)]
struct MountedAudio {
    clips: BTreeMap<AssetGuid, AssetLease>,
    server: Option<ReadyAssetServer>,
    hosts: Vec<Entity>,
}

#[derive(Resource)]
struct ProjectMixerLoaded;

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn shared_slot_stats(world: &World) -> (bool, Option<me_asset::AssetServerStats>) {
    let mounted = world.get_non_send::<MountedAudio>();
    (mounted.is_some(), mounted.and_then(|mounted| mounted.server.as_ref()).map(ReadyAssetServer::stats))
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn engine(world: &World) -> &AudioEngine { world.non_send::<AudioEngine>() }

pub(crate) fn engine_mut(world: &mut World) -> &mut AudioEngine { world.non_send_mut::<AudioEngine>().into_inner() }

fn load_project_mixer(world: &mut World, project: &Path) -> Result<(), String> {
    if !world.contains_resource::<ProjectMixerLoaded>() {
        engine_mut(world).load_project_mixer(project).map_err(|error| error.to_string())?;
        world.insert_resource(ProjectMixerLoaded);
    }
    Ok(())
}

pub(crate) fn begin(app: &mut App, project: &Path, copy_to: Option<&Path>) -> Result<(), String> {
    let world = &mut app.world;
    load_project_mixer(world, project)?;
    me_audio::begin_play_session(world);
    if let Some(startup) = world.get_resource::<me_scene::SceneStartupSnapshot>().map(|snapshot| snapshot.0) {
        engine_mut(world).reset_mixer_for_scene(Some(startup)).map_err(|error| error.to_string())?;
    }
    sync_world(world, project, copy_to);
    Ok(())
}

fn clip_refs(world: &mut World) -> BTreeMap<AssetGuid, String> {
    world.query::<&AudioSource>().iter(world).filter_map(|source| match &source.clip {
        AudioClipRef::Asset { guid, path } => Some((*guid, path.clone())),
        _ => None,
    }).collect()
}

fn prepare_clips<'a>(project: &Path, refs: impl IntoIterator<Item = (&'a AssetGuid, &'a String)>, copy_to: Option<&Path>) -> PreparedAudio {
    let mut index = None;
    refs.into_iter().map(|(&guid, hint)| {
        let result = backing(project, &mut index, guid, hint).and_then(|cooked| {
            let path = match copy_to {
                Some(root) => copy_file(project, &cooked.path, root)?,
                None => cooked.path,
            };
            Ok(Arc::new(SharedAudioClip { header: Arc::new(cooked.header), path, payload_offset: cooked.payload_offset }))
        });
        let clip = match result {
            Ok(clip) => Some(clip),
            Err(error) => {
                tracing::warn!(%guid, path = %hint, %error, "Player could not mount audio clip");
                None
            }
        };
        (guid, (hint.clone(), clip))
    }).collect()
}

/// Resolve the target scene's audio backing without changing the live mounts.
pub(crate) fn prepare_scene(world: &mut World, project: &Path) -> PreparedAudio { prepare_clips(project, &clip_refs(world), None) }

/// Publish the accepted replacement before its scripts start. Keep retired leases until ready.
pub(crate) fn replace_clips(world: &mut World, project: &Path, prepared: PreparedAudio) -> AudioReplacement {
    let attempted = prepared.keys().copied().collect();
    let retired = publish_clips(world, project, prepared, |_| false);
    AudioReplacement { attempted, retired }
}

pub(crate) fn scene_ready(world: &mut World, project: &Path, replacement: AudioReplacement) {
    let AudioReplacement { attempted, retired } = replacement;
    drop(retired);
    sync_world_except(world, project, None, |guid| attempted.contains(guid));
}

/// Reconcile clip mounts and removed voices without restarting the play session.
pub(crate) fn sync_world(world: &mut World, project: &Path, copy_to: Option<&Path>) {
    sync_world_except(world, project, copy_to, |_| false);
}

fn sync_world_except(world: &mut World, project: &Path, copy_to: Option<&Path>, skip: impl Fn(&AssetGuid) -> bool) {
    let refs = clip_refs(world);
    let mounted = world.get_non_send::<MountedAudio>();
    let missing = refs.iter().filter(|(guid, _)| !skip(guid) && !mounted.is_some_and(|mounted| mounted.clips.contains_key(*guid)));
    let prepared = prepare_clips(project, missing, copy_to);
    sync_hosts(world);
    drop(publish_clips(world, project, prepared, |guid| refs.contains_key(guid)));
    collect_clips(world);
}

fn publish_clips(world: &mut World, project: &Path, mut prepared: PreparedAudio, retain_existing: impl Fn(&AssetGuid) -> bool) -> Vec<AssetLease> {
    let mut mounted = world.remove_non_send::<MountedAudio>().unwrap_or_default();
    let audio = engine_mut(world);
    prepared.retain(|guid, (hint, clip)| {
        let Some(clip) = clip else { return false; };
        let current = mounted.clips.get(guid).and_then(|lease| mounted.server.as_ref()?.get(lease.handle())?.payload.as_ref());
        if let Some(LoadedAsset::SharedAudio(current)) = current
            && current.path == clip.path && current.header == clip.header && current.payload_offset == clip.payload_offset {
            return true;
        }
        if let Err(error) = audio.register_file_clip(AudioFileClip::new(Arc::clone(&clip.header), clip.path.clone(), clip.payload_offset)) {
            tracing::warn!(%guid, path = %hint, %error, "Player could not mount audio clip");
            return false;
        }
        let server = mounted.server.get_or_insert_with(AssetServer::ready_only);
        mounted.clips.insert(*guid, server.lease_audio_ready(project, Arc::clone(clip)));
        true
    });
    let retired = mounted.clips.extract_if(.., |guid, _| !prepared.contains_key(guid) && !retain_existing(guid)).map(|(guid, lease)| {
        audio.unregister_file_clip(guid);
        lease
    }).collect();
    world.insert_non_send(mounted);
    retired
}

fn collect_clips(world: &mut World) {
    if let Some(server) = &mut world.non_send_mut::<MountedAudio>().server {
        server.collect_unused();
        drop(server.take_events());
    }
}

fn sync_hosts(world: &mut World) {
    let hosts: Vec<_> = world.query_filtered::<Entity, me_ecs::bevy_ecs::query::Or<(me_ecs::With<AudioSource>, me_ecs::With<AudioListener>)>>()
        .iter(world).filter_map(|entity| me_scene::scene_record_id(world, entity).map(|id| (entity, id))).collect();
    let mut mounted = world.remove_non_send::<MountedAudio>().unwrap_or_default();
    let audio = engine_mut(world);
    for entity in mounted.hosts.drain(..).filter(|entity| !hosts.iter().any(|(host, _)| host == entity)) {
        audio.stop_entity_voice(entity);
    }
    for (entity, id) in hosts {
        audio.set_listener_record_id(entity, id);
        mounted.hosts.push(entity);
    }
    world.insert_non_send(mounted);
}

fn backing(project: &Path, index: &mut Option<AudioAssetIndex>, guid: AssetGuid, hint: &str) -> Result<CookedAudioClip, String> {
    match resolve_audio_backing(project, guid) {
        Ok(cooked) => return Ok(cooked),
        Err(AssetError::NotFound(_)) => {}
        Err(error) => return Err(error.to_string()),
    }
    if index.is_none() { *index = Some(AudioAssetIndex::scan(project).map_err(|error| error.to_string())?); }
    let source = index.as_ref().unwrap().resolve(guid, hint).map_err(|error| error.to_string())?;
    let meta = AssetMeta::read(&source.path, &source.relative, ImporterKind::Audio).map_err(|error| error.to_string())?;
    if meta.guid != guid { return Err(format!("audio source GUID changed while resolving {}", source.relative)); }
    let cache = CookCache::new(project.join("Library/Cache"), u64::MAX).map_err(|error| error.to_string())?;
    cook_audio(&cache, &source.path, &meta).map_err(|error| error.to_string())
}

pub(crate) fn copy_file(project: &Path, source: &Path, staged: &Path) -> Result<PathBuf, String> {
    let project = project.canonicalize().map_err(|error| error.to_string())?;
    let source = source.canonicalize().map_err(|error| error.to_string())?;
    let relative = source.strip_prefix(&project).map_err(|_| format!("audio file {} is outside project", source.display()))?;
    let path = staged.join(relative);
    fs::create_dir_all(path.parent().unwrap()).and_then(|_| fs::copy(&source, &path)).map_err(|error| format!("copy {}: {error}", source.display()))?;
    Ok(path)
}

pub(crate) fn reset_for_scene(world: &mut World, project: &Path, startup: Option<MixerSnapshotId>) -> Result<(), String> {
    me_audio::stop_all_scene_voices(world);
    unmount(world);
    reset_mixer(world, project, startup)
}

pub(crate) fn stop_for_scene_replacement(world: &mut World, project: &Path, startup: Option<MixerSnapshotId>) -> Result<(), String> {
    me_audio::stop_all_scene_voices(world);
    reset_mixer(world, project, startup)
}

fn reset_mixer(world: &mut World, project: &Path, startup: Option<MixerSnapshotId>) -> Result<(), String> {
    load_project_mixer(world, project)?;
    engine_mut(world).reset_mixer_for_scene(startup).map_err(|error| error.to_string())
}

fn unmount(world: &mut World) {
    if let Some(mounted) = world.remove_non_send::<MountedAudio>() {
        let audio = engine_mut(world);
        for guid in mounted.clips.into_keys() { audio.unregister_file_clip(guid); }
    }
}

pub(crate) fn end(world: &mut World) {
    me_audio::end_play_session(world);
    unmount(world);
}

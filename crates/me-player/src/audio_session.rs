//! Player attachment to the shared scene voice engine and cooked audio backing index.

use me_app::App;
use me_asset::{AssetError, AssetMeta, AudioAssetIndex, CookCache, CookedAudioClip, ImporterKind, cook_audio, resolve_audio_backing};
use me_audio::{AudioClipRef, AudioEngine, AudioFileClip, AudioListener, AudioSource};
use me_base::AssetGuid;
use me_ecs::{Entity, Resource, World, bevy_ecs};
use me_project::audio_mixer::MixerSnapshotId;
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};

#[derive(Default, Resource)]
struct MountedAudio {
    clips: BTreeSet<AssetGuid>,
    hosts: Vec<Entity>,
}

#[derive(Resource)]
struct ProjectMixerLoaded;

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

/// Reconcile clip mounts and removed voices without restarting the play session.
pub(crate) fn sync_world(world: &mut World, project: &Path, copy_to: Option<&Path>) {
    let refs = world.query::<&AudioSource>().iter(world).filter_map(|source| match &source.clip {
        AudioClipRef::Asset { guid, path } => Some((*guid, path.clone())),
        _ => None,
    }).collect::<BTreeMap<_, _>>();
    let hosts: Vec<_> = world.query_filtered::<Entity, me_ecs::bevy_ecs::query::Or<(me_ecs::With<AudioSource>, me_ecs::With<AudioListener>)>>()
        .iter(world).filter_map(|entity| me_scene::scene_record_id(world, entity).map(|id| (entity, id))).collect();
    let mut index = None;
    let mut mounted = world.remove_resource::<MountedAudio>().unwrap_or_default();
    let audio = engine_mut(world);
    for entity in mounted.hosts.drain(..).filter(|entity| !hosts.iter().any(|(host, _)| host == entity)) {
        audio.stop_entity_voice(entity);
    }
    mounted.clips.retain(|guid| {
        let keep = refs.contains_key(guid);
        if !keep { audio.unregister_file_clip(*guid); }
        keep
    });
    for (guid, hint) in refs {
        if mounted.clips.contains(&guid) { continue; }
        let result = backing(project, &mut index, guid, &hint).and_then(|cooked| {
            let path = match copy_to {
                Some(root) => copy_file(project, &cooked.path, root)?,
                None => cooked.path,
            };
            engine_mut(world).register_file_clip(AudioFileClip::new(cooked.header, path, cooked.payload_offset)).map_err(|err| err.to_string())
        });
        match result {
            Ok(()) => { mounted.clips.insert(guid); }
            Err(error) => tracing::warn!(%guid, path = %hint, %error, "Player could not mount audio clip"),
        }
    }
    let audio = engine_mut(world);
    for (entity, id) in hosts {
        audio.set_listener_record_id(entity, id);
        mounted.hosts.push(entity);
    }
    world.insert_resource(mounted);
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
    load_project_mixer(world, project)?;
    engine_mut(world).reset_mixer_for_scene(startup).map_err(|error| error.to_string())
}

fn unmount(world: &mut World) {
    if let Some(mounted) = world.remove_resource::<MountedAudio>() {
        let audio = engine_mut(world);
        for guid in mounted.clips { audio.unregister_file_clip(guid); }
    }
}

pub(crate) fn end(world: &mut World) {
    me_audio::end_play_session(world);
    unmount(world);
}

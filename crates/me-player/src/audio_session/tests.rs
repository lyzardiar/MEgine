use super::*;
use me_ecs::LocalTransform;
use me_project::{BuiltSceneEntry, Project, RuntimeSceneCatalog, StagingDir};
use me_scene::{SceneName, scene_switch::SceneChangeKind};
use me_script::{SceneSwitchQueue, SceneSwitchTarget, ScriptComponents, ScriptHost, ScriptSessionOptions, ScriptSlot};

const SHARED: &str = "clips/shared.wav";
const OLD: &str = "clips/old.wav";
const NEW: &str = "clips/new.wav";
const PROBE: &str = "scripts/Probe.js";
const ENTRY: &str = "scripts/main.js";

fn source(path: &str) -> AudioSource {
    AudioSource {
        clip: AudioClipRef::Asset { guid: AssetGuid::from_hash(path.as_bytes()), path: path.to_owned() },
        looping: true, play_on_awake: true, spatial: false, ..AudioSource::default()
    }
}

fn cook_clip(root: &Path, cache: &CookCache, path: &str, frames: u32, sample: i16) -> PathBuf {
    let bytes = frames * 2;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(96_000u32.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    for _ in 0..frames { wav.extend(sample.to_le_bytes()); }
    fs::write(root.join(path), wav).unwrap();
    cook_audio(cache, &root.join(path), &AssetMeta::for_path(path, ImporterKind::Audio)).unwrap().path
}

fn write_scene(root: &Path, index: u32, name: &str, paths: &[&str], probe: AssetGuid) -> BuiltSceneEntry {
    let mut world = World::new();
    for &path in paths {
        let mut entity = world.spawn((LocalTransform::IDENTITY, SceneName(path.to_owned()), source(path)));
        if path == SHARED {
            entity.insert(ScriptComponents::from_slots(vec![ScriptSlot {
                slot_id: 1, script_path: PROBE.into(), script_guid: Some(probe), ..Default::default()
            }], 2));
        }
    }
    let bundle_path = format!("scenes/{name}.mscene.bin");
    me_scene::save_scene_bin(&root.join(&bundle_path), &me_scene::capture_scene_document(&mut world, name)).unwrap();
    BuiltSceneEntry {
        build_index: index, guid: AssetGuid::from_hash(bundle_path.as_bytes()), short_name: name.into(), bundle_path, source_path: String::new()
    }
}

fn awake_logged_duration(world: &mut World, duration: &str) {
    let logs = world.non_send_mut::<ScriptHost>().drain_logs();
    let expected = format!("duration:{duration}");
    assert!(logs.iter().any(|entry| entry.origin.hook == "onAwake" && entry.message == expected));
}

#[test]
fn single_scene_switch_preserves_shared_audio_leases_and_updates_playback() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    let root = stage.path();
    for dir in ["scenes", "clips", "scripts"] { fs::create_dir(root.join(dir)).unwrap(); }
    let cache = CookCache::new(root.join("Library/Cache"), u64::MAX).unwrap();
    let initial_path = cook_clip(root, &cache, SHARED, 4800, 8_192);
    cook_clip(root, &cache, OLD, 4800, 4_096);
    cook_clip(root, &cache, NEW, 4800, 4_096);
    fs::write(root.join(PROBE), r#"export default { onAwake(ctx) { ctx.log.info("duration:" + ctx.audio.getClipDuration2D()); } };"#).unwrap();
    let probe = AssetMeta::for_path(PROBE, ImporterKind::Script);
    probe.write(&root.join(PROBE)).unwrap();
    fs::write(root.join(ENTRY), "").unwrap();
    let entries = [
        write_scene(root, 0, "First", &[SHARED, OLD], probe.guid),
        write_scene(root, 1, "Second", &[SHARED, NEW], probe.guid),
        write_scene(root, 2, "Third", &[SHARED], probe.guid),
    ];
    let first = &entries[0].bundle_path;
    fs::write(root.join("meproject.ron"), format!(r#"(name: "Audio lease", engine_version: "2.0.0-alpha.0", startup_scene: {first:?}, script_entry: {ENTRY:?})"#)).unwrap();
    fs::write(root.join("build-manifest.ron"), format!("(startup_scene: {first:?}, scenes: {})", ron::to_string(entries.as_slice()).unwrap())).unwrap();

    let project = Project::open(root).unwrap();
    let catalog = RuntimeSceneCatalog::from_build(&project).unwrap().unwrap();
    let mut app = crate::load_app(&project.root, Some(&project.root.join(first)), true).unwrap();
    let entry = Some(project.manifest.script_entry.clone());
    let scripts = ScriptSessionOptions::player(&project.root, entry.clone()).with_adapter(me_scene::SceneScriptHost);
    me_scene::scene_switch::begin(&mut app.world, catalog, first, scripts, 0);
    crate::begin_player_session(&mut app, &project.root, entry).unwrap();
    awake_logged_duration(&mut app.world, "0.1");
    app.tick_fixed_once();

    let [shared, old, new] = [SHARED, OLD, NEW].map(|path| AssetGuid::from_hash(path.as_bytes()));
    let mounted = app.world.non_send::<MountedAudio>();
    let shared_handle = mounted.clips[&shared].handle();
    let old_handle = mounted.clips[&old].handle();
    let server = mounted.server.as_ref().unwrap();
    let Some(LoadedAsset::SharedAudio(initial)) = &server.get(shared_handle).unwrap().payload else { panic!("missing shared payload"); };
    let initial = Arc::clone(initial);
    let old_entity = app.world.query::<(Entity, &AudioSource)>().iter(&app.world).find(|(_, audio)| audio.clip == source(OLD).clip).unwrap().0;
    let old_voice = engine(&app.world).entity_voice(old_entity).unwrap();
    let revision = app.world.resource::<SceneSwitchQueue>().revision;
    assert!(app.world.resource_mut::<SceneSwitchQueue>().request(SceneSwitchTarget::Index(1)));
    assert_eq!(crate::scene_switch::advance_with(&mut app.world, |_, _| Err("reject fixture preflight".into())), None);
    assert_eq!(app.world.resource::<SceneSwitchQueue>().revision, revision);
    assert!(app.world.resource::<SceneSwitchQueue>().last_error.is_some());
    assert_eq!(engine(&app.world).entity_voice(old_entity), Some(old_voice));
    let mounted = app.world.non_send::<MountedAudio>();
    assert_eq!(mounted.clips[&old].handle(), old_handle);
    assert_eq!(mounted.clips[&shared].handle(), shared_handle);

    assert!(app.world.resource_mut::<SceneSwitchQueue>().request(SceneSwitchTarget::Index(1)));
    assert_eq!(crate::scene_switch::advance_with(&mut app.world, |_, _| Ok(())), Some(SceneChangeKind::Single));
    assert_eq!(app.world.resource::<SceneSwitchQueue>().revision, revision + 1);
    awake_logged_duration(&mut app.world, "0.1");
    let mounted = app.world.non_send::<MountedAudio>();
    let server = mounted.server.as_ref().unwrap();
    assert_eq!(mounted.clips[&shared].handle(), shared_handle);
    let Some(LoadedAsset::SharedAudio(current)) = &server.get(shared_handle).unwrap().payload else { panic!("missing shared payload"); };
    assert!(Arc::ptr_eq(&initial, current));
    assert!(server.get(old_handle).is_none());
    let new_handle = mounted.clips[&new].handle();
    assert!(engine(&app.world).source_clip_duration(&source(OLD)).is_none());
    assert!(engine(&app.world).source_clip_duration(&source(NEW)).is_some());
    app.tick_fixed_once();
    assert_eq!(engine(&app.world).active_voice_count(), 2);

    let changed_path = cook_clip(root, &cache, SHARED, 9600, -8_192);
    assert_ne!(changed_path, initial_path);
    assert!(app.world.resource_mut::<SceneSwitchQueue>().request(SceneSwitchTarget::Index(2)));
    assert_eq!(crate::scene_switch::advance_with(&mut app.world, |_, _| Ok(())), Some(SceneChangeKind::Single));
    awake_logged_duration(&mut app.world, "0.2");
    let mounted = app.world.non_send::<MountedAudio>();
    let server = mounted.server.as_ref().unwrap();
    assert_eq!(mounted.clips[&shared].handle(), shared_handle);
    assert!(server.get(new_handle).is_none());
    let Some(LoadedAsset::SharedAudio(current)) = &server.get(shared_handle).unwrap().payload else { panic!("missing replacement payload"); };
    assert_eq!(current.path, changed_path.canonicalize().unwrap());
    assert_eq!(engine(&app.world).source_clip_duration(&source(SHARED)), Some(0.2));
    app.tick_fixed_once();
    assert_eq!(engine(&app.world).active_voice_count(), 1);
    let mut samples = [0.0; 512];
    assert_eq!(engine_mut(&mut app.world).render_mock_into(&mut samples), 256);
    assert!(samples.iter().any(|&sample| sample < -0.1));

    crate::end_player_session(&mut app);
    assert!(app.world.get_non_send::<MountedAudio>().is_none());
    assert!(engine(&app.world).source_clip_duration(&source(SHARED)).is_none());
}

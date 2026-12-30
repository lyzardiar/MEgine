use super::*;
use crate::state::SceneMetaIdentity;

fn tracked_scene(state: &mut EditorState, name: &str, bytes: &[u8]) -> PathBuf {
    let path = state.project_root.join(name);
    std::fs::write(&path, bytes).unwrap();
    state.scene_document.scene_disk_revision = Some((path.clone(), blake3::hash(bytes)));
    state.scene_document.scene_meta_identity = Some((path.clone(), SceneMetaIdentity::Missing));
    state.active_scene_path = Some(path.clone());
    open_document(state);
    path
}

fn finished_job(state: &mut EditorState, result: Result<(), String>, settings: (ReflectionProbe, u32)) {
    let panel = &mut state.tools.reflection_probe;
    let worker = thread::spawn(move || result);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while !worker.is_finished() {
        assert!(std::time::Instant::now() < deadline);
        thread::yield_now();
    }
    panel.job = Some(Job { document: panel.document.clone().unwrap(), settings, cancel: Arc::new(AtomicBool::new(false)), worker });
}

#[test]
fn commands_reject_stale_layout_dirty_play_conflict_and_stale_disk() {
    let (_project, mut state, mut app) = crate::lighting_panel::tests::render_preview_project();
    let path = tracked_scene(&mut state, "First.mscene.ron", b"first");
    let bake = state.tools.reflection_probe.id(BAKE);
    state.scene_dirty = true;
    assert!(command(&mut state, &mut app, &bake));
    assert_eq!(state.tools.reflection_probe.phase(), Phase::Idle);
    state.scene_dirty = false;
    state.is_playing = true;
    assert!(command(&mut state, &mut app, &bake));
    assert!(!state.tools.reflection_probe.running());
    state.is_playing = false;
    state.scene_document.scene_save_conflict = Some("Tracked conflict");
    assert!(command(&mut state, &mut app, &bake));
    assert_eq!(state.tools.reflection_probe.phase(), Phase::Idle);
    state.scene_document.scene_save_conflict = None;

    std::fs::write(&path, b"external change").unwrap();
    assert!(command(&mut state, &mut app, &bake));
    assert_eq!(state.tools.reflection_probe.phase(), Phase::Failed);
    assert!(!state.tools.reflection_probe.running());

    let old = state.tools.reflection_probe.id("LightProbeRes128");
    let path = tracked_scene(&mut state, "Second.mscene.bin", b"binary bytes");
    assert!(command(&mut state, &mut app, &old));
    assert_eq!(state.tools.reflection_probe.draft().1, 64);
    assert!(command(&mut state, &mut app, &bake));
    assert!(!state.tools.reflection_probe.running());
    let current = state.tools.reflection_probe.id(BAKE);
    std::fs::write(me_asset::AssetMeta::sidecar_path(&path), b"invalid meta").unwrap();
    assert!(command(&mut state, &mut app, &current));
    assert_eq!(state.tools.reflection_probe.phase(), Phase::Failed);
    assert!(!state.tools.reflection_probe.running());
}

#[test]
fn follows_the_active_path_and_reads_each_saved_pair_once() {
    let (_project, mut state, _) = crate::lighting_panel::tests::render_preview_project();
    let path = tracked_scene(&mut state, "First.mscene.ron", b"first");
    let authored = ReflectionProbe { position: [2.0, 3.0, 4.0], radius: 8.0 };
    let [descriptor, radiance] = reflection_probe_paths(&path);
    let [config, hdr] = me_render::reflection_probe::encode_reflection_probe(authored, 32, &vec![[0.5; 3]; 128 * 64]).unwrap();
    std::fs::write(&descriptor, config).unwrap();
    std::fs::write(&radiance, hdr).unwrap();
    open_document(&mut state);
    assert_eq!(state.tools.reflection_probe.draft().0.position, authored.position);
    assert_eq!(state.tools.reflection_probe.draft().0.radius, authored.radius);
    assert_eq!(state.tools.reflection_probe.draft().1, 32);
    std::fs::remove_file(&descriptor).unwrap();
    assert!(!state.poll_reflection_probe_bake());
    assert_eq!(state.tools.reflection_probe.draft().1, 32);
    state.active_scene_path = Some(state.project_root.join("Relocated.mscene.ron"));
    assert!(!state.poll_reflection_probe_bake());
    assert_eq!(state.tools.reflection_probe.draft().1, 64);
    assert_eq!(state.tools.reflection_probe.draft().0.position, [0.0; 3]);
}

#[test]
fn finished_job_refreshes_only_its_current_edit_scene_once() {
    let (_project, mut state, _) = crate::lighting_panel::tests::render_preview_project();
    let path = tracked_scene(&mut state, "First.mscene.ron", b"first");
    let settings = (ReflectionProbe { position: [1.0, 2.0, 3.0], radius: 4.0 }, 128);
    finished_job(&mut state, Ok(()), settings);
    state.is_playing = true;
    assert!(state.poll_reflection_probe_bake());
    assert_eq!(state.tools.reflection_probe.phase(), Phase::Succeeded);
    assert_eq!(state.tools.reflection_probe.draft().0.position, settings.0.position);
    assert_eq!(state.tools.reflection_probe.draft().1, settings.1);
    assert!(!state.take_reflection_probe_refresh());
    state.is_playing = false;
    assert!(state.take_reflection_probe_refresh());
    assert!(!state.take_reflection_probe_refresh());
    assert!(!state.poll_reflection_probe_bake());

    finished_job(&mut state, Ok(()), settings);
    tracked_scene(&mut state, "Second.mscene.ron", b"second");
    assert!(state.poll_reflection_probe_bake());
    assert_eq!(state.tools.reflection_probe.phase(), Phase::Idle);
    assert_eq!(state.tools.reflection_probe.draft().1, 64);
    assert!(!state.take_reflection_probe_refresh());
    assert_ne!(state.active_scene_path.as_ref(), Some(&path));

    finished_job(&mut state, Err(me_scene::probe_bake::CANCELLED.into()), settings);
    assert!(state.poll_reflection_probe_bake());
    assert_eq!(state.tools.reflection_probe.phase(), Phase::Cancelled);
    assert!(!state.take_reflection_probe_refresh());
}

#[test]
fn cancel_is_single_use_and_worker_is_joined_on_shutdown() {
    let (_project, mut state, mut app) = crate::lighting_panel::tests::render_preview_project();
    tracked_scene(&mut state, "First.mscene.ron", b"first");
    let panel = &mut state.tools.reflection_probe;
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let (sent, received) = std::sync::mpsc::channel::<()>();
    let worker = thread::spawn(move || {
        let _ = received.recv();
        if flag.load(Ordering::Relaxed) { Err(me_scene::probe_bake::CANCELLED.into()) } else { Ok(()) }
    });
    panel.job = Some(Job { document: panel.document.clone().unwrap(), settings: default_draft(), cancel, worker });
    let bake = panel.id(BAKE);
    let button = panel.id(CANCEL);
    assert!(command(&mut state, &mut app, &bake));
    assert_eq!(state.tools.reflection_probe.phase(), Phase::Baking);
    assert!(command(&mut state, &mut app, &button));
    assert_eq!(state.tools.reflection_probe.phase(), Phase::Cancelling);
    let epoch = state.tools.reflection_probe.epoch;
    assert!(command(&mut state, &mut app, &button));
    assert_eq!(state.tools.reflection_probe.epoch, epoch);
    drop(sent);
    state.tools.reflection_probe.shutdown();
    assert!(!state.tools.reflection_probe.running());
}

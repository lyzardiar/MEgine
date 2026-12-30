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
    panel.job = Some(Job { document: panel.document.clone().unwrap(), slot: panel.slot, settings, cancel: Arc::new(AtomicBool::new(false)), worker });
}

#[test]
fn slot_changes_commit_only_the_old_draft_and_invalidate_stale_actions() {
    let (_project, mut state, mut app) = crate::lighting_panel::tests::render_preview_project();
    tracked_scene(&mut state, "Slots.mscene.ron", b"slots");
    let click = |state: &mut EditorState, app: &mut App, action: &str| {
        let id = state.tools.reflection_probe.id(action);
        assert!(command(state, app, &id));
    };
    let old_resolution = state.tools.reflection_probe.id("LightProbeRes128");
    click(&mut state, &mut app, "LightProbeX");
    state.numeric_draft = "-3.5".into();
    click(&mut state, &mut app, "LightProbeSlot2");
    assert_eq!(state.tools.reflection_probe.slot, 2);
    assert_eq!(state.tools.reflection_probe.draft().0.position, [0.0; 3]);
    assert!(command(&mut state, &mut app, &old_resolution));
    assert_eq!(state.tools.reflection_probe.draft().1, 64);
    click(&mut state, &mut app, "LightProbeRes32");
    click(&mut state, &mut app, "LightProbeRadius");
    state.numeric_draft = "0".into();
    click(&mut state, &mut app, "LightProbeSlot0");
    assert_eq!(state.tools.reflection_probe.slot, 2);
    state.numeric_draft = "7.25".into();
    click(&mut state, &mut app, "LightProbeSlot0");
    assert_eq!(state.tools.reflection_probe.draft().0.position[0], -3.5);
    assert_eq!(state.tools.reflection_probe.draft().1, 64);
    click(&mut state, &mut app, "LightProbeSlot2");
    assert_eq!(state.tools.reflection_probe.draft().0.radius, 7.25);
    assert_eq!(state.tools.reflection_probe.draft().1, 32);
    assert!(!is_action(&state.tools.reflection_probe.id("LightProbeSlot4")));
    assert!(!state.scene_dirty);
}

#[test]
fn sparse_slots_reopen_once_and_a_completed_job_keeps_its_original_slot() {
    let (_project, mut state, mut app) = crate::lighting_panel::tests::render_preview_project();
    let path = tracked_scene(&mut state, "Slots.mscene.ron", b"slots");
    let [config, hdr] = reflection_probe_paths(&path);
    let authored = ReflectionProbe { position: [4.0, 5.0, 6.0], radius: 3.0 };
    let [descriptor, pixels] = BakedReflectionProbes::default().encode_slot(3, authored, 32, &vec![[1.0; 3]; 128 * 64]).unwrap();
    std::fs::write(&config, descriptor).unwrap();
    std::fs::write(&hdr, pixels).unwrap();
    open_document(&mut state);
    assert_eq!(state.tools.reflection_probe.slot, 3);
    assert_eq!(state.tools.reflection_probe.draft().0.position, authored.position);
    let id = state.tools.reflection_probe.id("LightProbeSlot1");
    assert!(command(&mut state, &mut app, &id));
    let updated = ReflectionProbe { radius: 8.0, ..authored };
    finished_job(&mut state, Ok(()), (updated, 128));
    let id = state.tools.reflection_probe.id("LightProbeSlot2");
    assert!(command(&mut state, &mut app, &id));
    assert_eq!(state.tools.reflection_probe.slot, 1);
    open_document(&mut state);
    assert!(state.poll_reflection_probe_bake());
    let panel = &state.tools.reflection_probe;
    assert_eq!(panel.slot, 3);
    assert_eq!(panel.draft().0.radius, authored.radius);
    assert_eq!(panel.drafts[1].probe.radius, updated.radius);
    assert_eq!(panel.drafts[1].resolution, 128);
    assert!(panel.drafts[1].saved && panel.drafts[3].saved && !panel.drafts[0].saved);
    assert!(state.take_reflection_probe_refresh());
    assert!(!state.take_reflection_probe_refresh());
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
    panel.job = Some(Job { document: panel.document.clone().unwrap(), slot: panel.slot, settings: panel.draft(), cancel, worker });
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

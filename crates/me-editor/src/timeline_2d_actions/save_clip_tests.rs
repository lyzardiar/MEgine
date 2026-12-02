use super::*;
use me_anim::anim2d::{AnimationEventMarker2D, AnimationEventParam2D};

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

#[test]
fn legacy_same_value_save_keeps_clip_and_sidecar_bytes() {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_46110b23");
    std::fs::create_dir_all(&parent).unwrap();
    let root = parent.join(format!("same-value-save-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let project = Project(root);
    let assets = project.0.join("assets");
    std::fs::create_dir(&assets).unwrap();
    let path = assets.join("Legacy.anim2d.ron");
    let sidecar = AssetMeta::sidecar_path(&path);
    let before = [
        b"// Preserve this original author comment and line endings.\r\n".as_slice(),
        include_bytes!("../../../../assets/sprite-canvas-animation/Animations/Once.anim2d.ron"),
        b"\r\n",
    ].concat();
    let meta = include_bytes!("../../../../assets/sprite-canvas-animation/Animations/Once.anim2d.ron.meta").as_slice();
    std::fs::write(&path, &before).unwrap();
    std::fs::write(&sidecar, meta).unwrap();
    let mut state = EditorState::for_project(project.0.clone(), assets);
    let reference = clip_reference(&state, &path).unwrap();
    let console_count = state.console_logs.len();
    load_clip(&mut state, &reference).unwrap();
    assert_eq!(state.console_logs.len(), console_count);
    state.anim2d.active = Some(reference.clone());
    let doc = &state.anim2d.documents[&reference.guid];
    assert!(doc.value.events.is_empty());
    assert_ne!(doc.saved.as_bytes(), before.as_slice());
    save_clip(&mut state).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(std::fs::read(&sidecar).unwrap(), meta);

    let event = AnimationEventMarker2D { tick: 0, slot: 0, function: "onPulse".into(), param: AnimationEventParam2D::Int(1) };
    state.anim2d.documents.get_mut(&reference.guid).unwrap().value.events.push(event.clone());
    save_clip(&mut state).unwrap();
    let authored = std::fs::read_to_string(&path).unwrap();
    let (decoded, diagnostics) = AnimationClip2D::from_ron(&authored).unwrap();
    assert!(diagnostics.is_empty());
    assert_eq!(decoded.events, [event]);
    assert_eq!(std::fs::read(&sidecar).unwrap(), meta);

    state.anim2d.documents.get_mut(&reference.guid).unwrap().value.events[0].function = "onStart".into();
    assert!(save_clip(&mut state).unwrap_err().contains("ReservedFunction"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), authored);
    assert_eq!(std::fs::read(&sidecar).unwrap(), meta);
}

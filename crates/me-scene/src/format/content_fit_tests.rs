use super::*;
use crate::{ButtonClickBinding, CanvasEdit, CanvasEntityBinding, ContentFitMode, NavigationMode, SceneOp, TransactionBatch, TransactionLog};

#[test]
fn mscene13_preserves_canvas_focus_and_defaults_missing_fitter() {
    // Written by the original ac3d1cd MSCENE13 writer.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/legacy-v13.bin");
    assert!(std::fs::read(&fixture).unwrap().starts_with(b"MSCENE13"));
    let scene = load_scene_bin(&fixture).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().all(|entity| entity.content_size_fitter.is_none()));
    let canvas = scene.entities[0].ui_canvas.unwrap();
    assert_eq!(canvas.first_selected, CanvasEntityBinding::Entity(2));
    assert!(!canvas.send_navigation_events);
    let button = scene.entities[1].ui_button.as_ref().unwrap();
    assert_eq!(button.focused_color, [0.2, 0.3, 0.4, 1.0]);
    assert_eq!(button.on_click, ButtonClickBinding::SetButtonInteractable { target_name: "Button".into(), interactable: false });
    let navigation = scene.entities[1].ui_navigation.unwrap();
    assert_eq!(navigation.mode, NavigationMode::Explicit);
    assert_eq!(navigation.select_on_right, CanvasEntityBinding::Missing(77));
    assert!(navigation.wrap_around);
}

#[test]
fn fitter_round_trips_in_ron_binary_and_edit_snapshot() {
    let mut world = World::new();
    let authored = RectTransform { size_delta: [94.0, 300.0], anchored_position: [12.0, -9.0], ..Default::default() };
    let fitter = ContentSizeFitter { horizontal_fit: ContentFitMode::MinSize, vertical_fit: ContentFitMode::PreferredSize, ..Default::default() };
    let entity = world.spawn((authored, fitter)).id();
    let snapshot = capture_scene_snapshot(&mut world, "Content fit");
    assert_eq!(snapshot.entities[0].content_size_fitter, Some(fitter));

    let stem = format!("mengine-content-fit-{}", std::process::id());
    let text = std::env::temp_dir().join(format!("{stem}.mscene.ron"));
    let binary = std::env::temp_dir().join(format!("{stem}.mscene.bin"));
    save_scene_ron(&text, &snapshot).unwrap();
    save_scene_bin(&binary, &snapshot).unwrap();
    assert!(std::fs::read(&binary).unwrap().starts_with(b"MSCENE14"));
    assert_eq!(load_scene_ron(&text).unwrap(), snapshot);
    assert_eq!(load_scene_bin(&binary).unwrap(), snapshot);
    std::fs::remove_file(text).unwrap();
    std::fs::remove_file(binary).unwrap();
    assert_eq!(ron::from_str::<ContentSizeFitter>("()").unwrap(), ContentSizeFitter::default());

    world.entity_mut(entity).insert((RectTransform::default(), ContentSizeFitter { enabled: false, ..fitter }));
    let restored = restore_scene_snapshot(&mut world, &snapshot)[&entity.to_bits()];
    assert_eq!(world.get::<RectTransform>(restored), Some(&authored));
    assert_eq!(world.get::<ContentSizeFitter>(restored), Some(&fitter));
}

#[test]
fn fitter_transaction_undo_redo_and_remove_preserve_authored_rect() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let mut log = TransactionLog::default();
    let fitter = ContentSizeFitter { vertical_fit: ContentFitMode::PreferredSize, ..Default::default() };
    let edit = |value| TransactionBatch { label: "Set Fitter".into(), ops: vec![
        SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(CanvasEdit::ContentSizeFitter(value)) },
    ] };
    log.apply(&mut world, edit(Some(fitter))).unwrap();
    assert!(world.get::<RectTransform>(entity).is_some());
    log.undo(&mut world).unwrap();
    assert!(world.get::<RectTransform>(entity).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<ContentSizeFitter>(entity), Some(&fitter));

    let authored = RectTransform { size_delta: [75.0, 300.0], ..Default::default() };
    world.entity_mut(entity).insert(authored);
    let disabled = ContentSizeFitter { enabled: false, ..fitter };
    log.apply(&mut world, edit(Some(disabled))).unwrap();
    log.apply(&mut world, edit(None)).unwrap();
    assert!(world.get::<ContentSizeFitter>(entity).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<ContentSizeFitter>(entity), Some(&disabled));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<ContentSizeFitter>(entity), Some(&fitter));
    assert_eq!(world.get::<RectTransform>(entity), Some(&authored));
}

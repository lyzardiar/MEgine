use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, ParentEntity};
use me_scene::{
    CanvasComponentEdit, CanvasRendererSettings, NOOP_TRANSACTION_ID, RectTransform, SceneOp,
    TransactionBatch, TransactionLog, UiImage, capture_scene_subtree,
};

fn edit(owner: Entity, settings: Option<CanvasRendererSettings>) -> SceneOp {
    SceneOp::SetCanvasComponent {
        entity_bits: owner.to_bits(),
        component: Box::new(CanvasComponentEdit::CanvasRenderer(settings)),
    }
}

fn batch(op: SceneOp) -> TransactionBatch {
    TransactionBatch { label: "Canvas Renderer".into(), ops: vec![op] }
}

#[test]
fn canvas_renderer_history_preserves_presence_fields_and_redo_on_noop() {
    let mut world = World::new();
    let image = UiImage::default();
    let owner = world.spawn((LocalTransform::default(), RectTransform::default(), image.clone())).id();
    let mut history = TransactionLog::default();
    let explicit = CanvasRendererSettings::default();
    let modified = CanvasRendererSettings { maskable: false, ..explicit };
    let states = [None, Some(explicit), Some(modified), None];

    for &state in &states[1..] {
        history.apply(&mut world, batch(edit(owner, state))).unwrap();
        assert_eq!(world.get::<CanvasRendererSettings>(owner).copied(), state);
    }
    for &previous in states[..3].iter().rev() {
        history.undo(&mut world).unwrap();
        assert_eq!(world.get::<CanvasRendererSettings>(owner).copied(), previous);
        let redo_len = history.redo_len();
        let (id, _) = history.apply(&mut world, batch(edit(owner, previous))).unwrap();
        assert_eq!(id, NOOP_TRANSACTION_ID);
        assert_eq!(history.redo_len(), redo_len);
    }
    for &state in &states[1..] {
        history.redo(&mut world).unwrap();
        assert_eq!(world.get::<CanvasRendererSettings>(owner).copied(), state);
    }
    assert_eq!(world.get::<UiImage>(owner), Some(&image));
}

#[test]
fn canvas_renderer_subtree_paste_and_delete_restore_keep_authored_state() {
    let mut world = World::new();
    let root = world.spawn(LocalTransform::default()).id();
    let settings = CanvasRendererSettings { cull_transparent_mesh: false, maskable: false };
    let source = world.spawn((LocalTransform::default(), ParentEntity(root), settings)).id();
    let copy = capture_scene_subtree(&mut world, root).unwrap();
    let mut history = TransactionLog::default();
    let paste = SceneOp::PasteSubtree { subtree: Box::new(copy), parent: None, root_offset: [0.0; 3] };
    let (_, pasted) = history.apply(&mut world, batch(paste)).unwrap();
    assert_eq!(pasted.len(), 2);
    assert!(world.get::<CanvasRendererSettings>(pasted[0]).is_none());
    assert_eq!(world.get::<CanvasRendererSettings>(pasted[1]), Some(&settings));
    assert_eq!(world.get::<ParentEntity>(pasted[1]).unwrap().0, pasted[0]);

    history.apply(&mut world, batch(SceneOp::Despawn { entity_bits: pasted[1].to_bits() })).unwrap();
    assert!(world.get_entity(pasted[1]).is_err());
    let (_, restored) = history.undo_with_restored(&mut world).unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(world.get::<ParentEntity>(restored[0]).unwrap().0, pasted[0]);
    assert_eq!(world.get::<CanvasRendererSettings>(restored[0]), Some(&settings));
    history.redo(&mut world).unwrap();
    assert!(world.get_entity(restored[0]).is_err());
    assert_eq!(world.get::<CanvasRendererSettings>(source), Some(&settings));
}

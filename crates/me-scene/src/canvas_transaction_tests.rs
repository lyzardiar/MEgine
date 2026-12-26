use super::*;
use crate::{AspectRatioFitMode, transaction::{NOOP_TRANSACTION_ID, TransactionBatch}};

fn fitter_edit(entity: Entity, value: Option<AspectRatioFitter>) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::AspectRatioFitter(value)) }
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch {
    TransactionBatch { label: "Edit Aspect Ratio Fitter".into(), ops }
}

#[test]
fn directional_light_paste_and_reset_track_shadow_only_edits() {
    use me_render::DirectionalLight;

    let mut world = World::new();
    let initial = DirectionalLight::default();
    let pasted = DirectionalLight { shadow_strength: Some(0.0), shadow_distance: Some(200.0), shadow_bias: Some(0.025), shadow_normal_bias: Some(0.5), ..initial };
    let expected = DirectionalLight { shadow_distance: Some(160.0), ..pasted };
    let entity = world.spawn((LocalTransform::IDENTITY, initial)).id();
    let edit = |label: &str, value| TransactionBatch { label: label.into(), ops: vec![SceneOp::SetCanvasComponent {
        entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::DirectionalLight(Some(value))),
    }] };
    let mut log = TransactionLog::default();

    assert_ne!(log.apply(&mut world, edit("Paste Directional Light", pasted)).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(world.get::<DirectionalLight>(entity), Some(&expected));
    assert_eq!(log.apply(&mut world, edit("Paste Directional Light", pasted)).unwrap().0, NOOP_TRANSACTION_ID);
    assert_ne!(log.apply(&mut world, edit("Reset Directional Light", initial)).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!(world.get::<DirectionalLight>(entity), Some(&initial));
    assert_eq!(log.undo_len(), 2);

    for state in [expected, initial] {
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<DirectionalLight>(entity), Some(&state));
    }
    for state in [expected, initial] {
        log.redo(&mut world).unwrap();
        assert_eq!(world.get::<DirectionalLight>(entity), Some(&state));
    }
}

#[test]
fn aspect_ratio_fitter_history_preserves_authored_rect_and_elides_noops() {
    let mut world = World::new();
    let rect = RectTransform { anchor_min: [0.1, 0.2], anchor_max: [0.7, 0.8], pivot: [0.25, 0.75], anchored_position: [-7.0, 13.0], size_delta: [60.0, 80.0], rotation_degrees: 210.0 };
    let entity = world.spawn(rect).id();
    let mut log = TransactionLog::default();
    let added = AspectRatioFitter::default();
    let switched = AspectRatioFitter { mode: AspectRatioFitMode::WidthControlsHeight, ..added };
    let changed = AspectRatioFitter { aspect_ratio: 1.75, ..switched };
    let states = [None, Some(added), Some(switched), Some(changed), None];
    for (index, &state) in states.iter().enumerate().skip(1) {
        assert_ne!(log.apply(&mut world, batch(vec![fitter_edit(entity, state)])).unwrap().0, NOOP_TRANSACTION_ID);
        assert_eq!(log.apply(&mut world, batch(vec![fitter_edit(entity, state)])).unwrap().0, NOOP_TRANSACTION_ID);
        assert_eq!(log.undo_len(), index);
        assert_eq!(world.get::<AspectRatioFitter>(entity).copied(), state);
        assert_eq!(world.get::<RectTransform>(entity), Some(&rect));
    }
    for &state in states[..4].iter().rev() {
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<AspectRatioFitter>(entity).copied(), state);
        assert_eq!(world.get::<RectTransform>(entity), Some(&rect));
    }
    for &state in &states[1..] {
        log.redo(&mut world).unwrap();
        assert_eq!(world.get::<AspectRatioFitter>(entity).copied(), state);
        assert_eq!(world.get::<RectTransform>(entity), Some(&rect));
    }
}

#[test]
fn aspect_ratio_fitter_undo_removes_only_rect_added_by_attach() {
    let mut world = World::new();
    let name = SceneName("Aspect ratio fixture".into());
    let entity = world.spawn((name.clone(), LocalTransform::default(), WorldTransform::IDENTITY)).id();
    let mut log = TransactionLog::default();
    let fitter = AspectRatioFitter { mode: AspectRatioFitMode::HeightControlsWidth, ..Default::default() };
    log.apply(&mut world, batch(vec![fitter_edit(entity, Some(fitter))])).unwrap();
    assert_eq!(world.get::<RectTransform>(entity), Some(&RectTransform::default()));
    log.undo(&mut world).unwrap();
    assert!(world.get::<AspectRatioFitter>(entity).is_none());
    assert!(world.get::<RectTransform>(entity).is_none());
    assert_eq!(world.get::<SceneName>(entity).unwrap().0, name.0);
    assert!(world.get::<LocalTransform>(entity).is_some() && world.get::<WorldTransform>(entity).is_some());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<AspectRatioFitter>(entity), Some(&fitter));
    assert_eq!(world.get::<RectTransform>(entity), Some(&RectTransform::default()));
}

#[test]
fn aspect_ratio_fitter_rejects_invalid_edits_and_undo_restores_raw_ratio() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let mut log = TransactionLog::default();
    let valid = AspectRatioFitter { mode: AspectRatioFitMode::FitInParent, aspect_ratio: 2.0 };
    for aspect_ratio in [0.0, -0.0, -1.0, f32::from_bits(0x7fc0_1234), f32::INFINITY, f32::NEG_INFINITY] {
        let invalid = AspectRatioFitter { aspect_ratio, ..valid };
        let ops = vec![fitter_edit(entity, Some(valid)), fitter_edit(entity, Some(invalid))];
        assert!(matches!(log.apply(&mut world, batch(ops)), Err(TxError::InvalidAspectRatio)));
        assert!(world.get::<AspectRatioFitter>(entity).is_none() && world.get::<RectTransform>(entity).is_none());
        assert_eq!(log.undo_len(), 0);

        let archived = world.spawn(invalid).id();
        log.apply(&mut world, batch(vec![fitter_edit(archived, Some(valid))])).unwrap();
        log.undo(&mut world).unwrap();
        let restored = world.get::<AspectRatioFitter>(archived).unwrap();
        assert_eq!(restored.mode, invalid.mode);
        assert_eq!(restored.aspect_ratio.to_bits(), invalid.aspect_ratio.to_bits());
        assert_eq!(world.get::<RectTransform>(archived), Some(&RectTransform::default()));
        log.redo(&mut world).unwrap();
        assert_eq!(world.get::<AspectRatioFitter>(archived), Some(&valid));
        log.undo(&mut world).unwrap();
    }
}

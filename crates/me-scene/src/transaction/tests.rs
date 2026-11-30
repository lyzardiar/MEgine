use super::*;

#[test]
fn transaction_atomic_rollback_and_single_ctrl_z_undo() {
    let mut world = World::new();
    let mut log = TransactionLog::new(32);

    // Batch with a valid spawn followed by an invalid entity mutation MUST roll back completely!
    let bad = TransactionBatch {
        label: "should_fail".into(),
        ops: vec![
            SceneOp::Spawn {
                name: "Temp".into(),
                tag: String::new(),
                translation: [1.0, 2.0, 3.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
                mesh: None,
                point_light: None,
            },
            SceneOp::SetName {
                entity_bits: 999_999,
                name: "Ghost".into(),
            },
        ],
    };
    assert!(log.apply(&mut world, bad).is_err());
    assert_eq!(world.query::<&SceneName>().iter(&world).count(), 0);

    // Valid multi-op transaction rolls back in 1 undo step
    let good = TransactionBatch {
        label: "ai_place_props".into(),
        ops: vec![
            SceneOp::Spawn {
                name: "CrateA".into(),
                tag: "Prop".into(),
                translation: [0.0, 1.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
                mesh: Some((0, [0.8, 0.5, 0.2, 1.0], 0.1, 0.5, 0)),
                point_light: None,
            },
            SceneOp::Spawn {
                name: "CrateB".into(),
                tag: "Prop".into(),
                translation: [2.0, 1.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
                mesh: Some((0, [0.2, 0.5, 0.8, 1.0], 0.1, 0.5, 0)),
                point_light: None,
            },
        ],
    };
    let (_, spawned) = log.apply(&mut world, good).unwrap();
    assert_eq!(spawned.len(), 2);
    assert_eq!(world.query::<&SceneName>().iter(&world).count(), 2);

    log.undo(&mut world).unwrap();
    assert_eq!(world.query::<&SceneName>().iter(&world).count(), 0);
    log.redo(&mut world).unwrap();
    assert_eq!(world.query::<&SceneName>().iter(&world).count(), 2);
}

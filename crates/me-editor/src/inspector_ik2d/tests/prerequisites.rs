use super::*;
use me_base::SpriteDrawMode;
use me_ecs::{ParentEntity, SceneActive};
use me_render::sprite_skin::SpritePartMember2D;

fn shows(app: &App, state: &EditorState, host: Entity, id: &str) -> bool {
    crate::workspace::find_rect(&layout(app, state, host, 200.0), id).is_some()
}

#[test]
fn ik_prerequisites_repair_only_the_current_renderer_blocker_and_allow_undo() {
    let (mut app, mut state, host) = rig_fixture("ThreeJointLimb");
    invoke(&mut app, &mut state, "Btn_IkAddChain");
    let original = app.world.get::<SpriteIk2D>(host).unwrap().clone();
    let depth = app.world.resource::<TransactionLog>().undo_len();
    app.world.entity_mut(host).remove::<SpriteRenderer>();
    assert!(shows(&app, &state, host, "Banner_IkMissingRenderer"));
    invoke(&mut app, &mut state, "Btn_IkAddRenderer");
    assert!(app.world.get::<SpriteRenderer>(host).is_some());
    invoke(&mut app, &mut state, "Btn_IkAddRenderer");
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<SpriteRenderer>(host).is_none());
    let bad = SpriteRenderer { enabled: false, draw_mode: SpriteDrawMode::Sliced, flip_x: true, ..Default::default() };
    app.world.entity_mut(host).insert(bad.clone());
    assert!(shows(&app, &state, host, "Banner_IkDisabledRenderer"));
    for id in ["Btn_IkEnableRenderer", "Btn_IkUseSimpleMode"] {
        state.is_playing = true;
        invoke(&mut app, &mut state, id);
        state.is_playing = false;
        state.locked_entities.insert(host.to_bits());
        invoke(&mut app, &mut state, id);
        state.locked_entities.clear();
        assert_eq!(app.world.get::<SpriteRenderer>(host).unwrap().draw_mode, SpriteDrawMode::Sliced);
        invoke(&mut app, &mut state, id);
        invoke(&mut app, &mut state, id);
        if id == "Btn_IkEnableRenderer" {
            assert!(shows(&app, &state, host, "Banner_IkDrawMode"));
            assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 1);
        }
    }
    let fixed = app.world.get::<SpriteRenderer>(host).unwrap();
    assert!(fixed.enabled && fixed.flip_x && fixed.draw_mode == SpriteDrawMode::Simple);
    assert!(diagnostics::pause(&app, host).is_none());
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth + 2);
    state.undo(&mut app).unwrap();
    assert!(shows(&app, &state, host, "Banner_IkDrawMode"));
    state.undo(&mut app).unwrap();
    assert!(shows(&app, &state, host, "Banner_IkDisabledRenderer"));
    assert_eq!(app.world.get::<SpriteIk2D>(host), Some(&original));
}

#[test]
fn ik_prerequisites_locate_inactive_ancestor_and_respect_shared_binding() {
    let (mut app, mut state, host) = rig_fixture("ThreeJointLimb");
    let parent = app.world.spawn((SceneName("Paused Rig".into()), LocalTransform::IDENTITY, SceneActive(false))).id();
    app.world.entity_mut(host).insert(ParentEntity(parent));
    let depth = app.world.resource::<TransactionLog>().undo_len();
    assert!(shows(&app, &state, host, "Btn_IkSelectInactive"));
    invoke(&mut app, &mut state, "Btn_IkSelectInactive");
    assert_eq!(state.selected, Some(parent));
    assert_eq!(app.world.get::<SceneActive>(parent), Some(&SceneActive(false)));
    state.select_entity(Some(host), &app);
    invoke(&mut app, &mut state, "Btn_IkAddChain");
    assert_eq!(app.world.get::<SpriteIk2D>(host).unwrap().solvers.len(), 1);
    state.undo(&mut app).unwrap();
    let binding = SpritePartMember2D { group_root_id: 50, category_id: 1, part_id: 3 };
    app.world.get_mut::<SpriteSkin2D>(host).unwrap().shared_member = Some(binding);
    assert!(shows(&app, &state, host, "Banner_IkSharedSkin"));
    assert!(!shows(&app, &state, host, "Btn_IkFocusSkin2dRig"));
    assert!(author::rig(&app.world, host).is_none());
    invoke(&mut app, &mut state, "Btn_IkFocusSkin2dRig");
    invoke(&mut app, &mut state, "Btn_IkAddChain");
    assert!(state.canvas_picker.is_none());
    state.canvas_fields_folded.insert("Fold_SpriteSkin2D");
    invoke(&mut app, &mut state, "Btn_IkBindingMode");
    assert!(!state.canvas_fields_folded.contains("Fold_SpriteSkin2D"));
    assert_eq!(state.canvas_picker.as_deref(), Some("SkinSwapMode"));
    assert_eq!(app.world.get::<SpriteSkin2D>(host).unwrap().shared_member, Some(binding));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), depth);
}

//! Changing a hover must not change the next hit target, even in a 200 px Inspector.

use crate::{controls_ctx::hover_name, inspector_components::physics_3d, inspector_panel::script,
    inspector_particle_3d, state::EditorState, workspace::find_rect};
use me_app::App;
use me_ecs::Entity;
use me_script::{ScriptComponents, ScriptSlot};
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};

type Draw = fn(&mut UiTree, &App, &EditorState, UiNodeId, Entity, f32);

fn assert_stable(app: &App, state: &mut EditorState, entity: Entity, draw: Draw, trigger: &str, target: &str) {
    state.select_entity(Some(entity), app);
    for width in [200.0, 340.0] {
        let form = |state: &EditorState| {
            let mut tree = UiTree::new();
            let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle {
                width: Some(width), height: Some(1800.0), ..Default::default()
            });
            tree.set_root(root);
            draw(&mut tree, app, state, root, entity, width);
            tree.compute_layout(width, 1800.0);
            if !state.hovered.is_empty() {
                assert!(super::attach_tooltip(&mut tree, root, app, state, [width, 1800.0]), "{trigger}");
                tree.compute_layout(width, 1800.0);
                let tip = tree.iter().find(|(_, node)| node.name == "CanvasControls::Tooltip").unwrap().1;
                assert!(tip.style.hit_test_transparent);
            }
            tree
        };
        state.hovered.clear();
        let before = form(state);
        let anchor = find_rect(&before, trigger).unwrap_or_else(|| panic!("missing {trigger}"));
        state.hovered = hover_name(&before, anchor.x + anchor.width * 0.5, anchor.y + anchor.height * 0.5);
        assert_eq!(state.hovered, trigger);
        let after = form(state);
        let point = find_rect(&before, target).unwrap_or_else(|| panic!("missing {target}"));
        assert_eq!(find_rect(&after, target), Some(point), "{trigger} moved {target} at {width}");
        assert_eq!(hover_name(&after, point.x + point.width * 0.5, point.y + point.height * 0.5), target);
    }
}

#[test]
fn collider_half_extents_help_keeps_trigger_in_place() {
    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn(me_physics::Collider3D::default()).id();
    assert_stable(&app, &mut EditorState::default(), entity, physics_3d::build_inspector,
        "Input_Col3dHalfX", "ColTriggerToggle");
}

#[test]
fn script_lock_help_keeps_the_next_slot_in_place() {
    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn(ScriptComponents::from_slots(vec![
        ScriptSlot { slot_id: 1, ..Default::default() }, ScriptSlot { slot_id: 2, ..Default::default() },
    ], 3)).id();
    let mut state = EditorState::default();
    state.is_playing = true;
    assert_stable(&app, &mut state, entity, script::build, "ScriptAssetPick_1", "ScriptMenu_2");
}

#[test]
fn particle_texture_help_keeps_blend_in_place() {
    let mut app = crate::build_editor_app(true);
    let entity = app.world.spawn(me_vfx::ParticleSystem3D {
        sprite_path: "assets/long folder name/texture for particle system.png".into(),
        sprite_slice_id: 77, ..Default::default()
    }).id();
    let mut state = EditorState::default();
    assert_stable(&app, &mut state, entity, inspector_particle_3d::build, "Particle3DTexture", "Particle3DBlend");
    assert!(inspector_particle_3d::texture_tip(&state, &app, "Particle3DTexture").unwrap().ends_with(".png #77"));
}

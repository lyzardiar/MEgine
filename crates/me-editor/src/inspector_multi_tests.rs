use super::*;
use crate::selection::Selection;
use me_physics::{Collider2D, Collider3D, ColliderShape2D, ColliderShape3D, RigidBody3D};

fn select(p: &mut Probe, targets: &[Entity]) { p.state.select_entities(Selection::group(targets.to_vec()), &p.app); }

fn visible(tree: &UiTree, id: &str) -> bool { tree.iter().any(|(_, n)| n.name == id) }

#[test]
fn add_to_missing_toggle_fold_and_remove_share_history_at_three_widths() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b) = (p.entity, p.object("Last"));
        let old = RigidBody3D { gravity_scale: 3.5, enabled: false, ..Default::default() };
        p.app.world.entity_mut(b).insert(old);
        select(&mut p, &[a, b]);
        assert!(!visible(&p.tree(), "Fold_RigidBody"));
        assert_eq!(p.search("rigidbody 3D").as_deref(), Some("AddComp_RigidBody"));
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        assert_eq!(p.app.world.get::<RigidBody3D>(a), Some(&RigidBody3D::default()));
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&old));
        assert!(visible(&p.tree(), "MultiBodyEnabled::mixed"));
        p.click("Fold_RigidBody");
        assert!(!visible(&p.tree(), "MultiBodyEnabled"));
        p.click("Fold_RigidBody");
        p.click("MultiBodyEnabled");
        assert_eq!(p.history(), (2, 0));
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&RigidBody3D { enabled: true, ..old }));
        p.menu("CompMenu_RigidBody", "CompCtx_Remove");
        assert!([a, b].iter().all(|&e| p.app.world.get::<RigidBody3D>(e).is_none()));
        assert_eq!(p.history(), (3, 0));
        p.undo();
        p.undo();
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&old));
        p.undo();
        assert!(p.app.world.get::<RigidBody3D>(a).is_none());
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&old));
        p.redo();
        assert!(visible(&p.tree(), "MultiBodyEnabled::mixed"));
    }
}

#[test]
fn pinned_selection_separates_inspector_and_component_menu_and_restores_shapes() {
    let mut p = Probe::empty(320.0);
    let (a, b, c, d) = (p.entity, p.object("B"), p.object("C"), p.object("D"));
    select(&mut p, &[a, b]);
    p.click("InspLockBtn");
    select(&mut p, &[c, d]);
    assert_eq!(p.search("circle collider 2d").as_deref(), Some("P2AddCircle"));
    p.tap(KeyCode::Enter);
    assert_eq!(p.state.inspected_entities(), [a, b]);
    p.state.open_menu = OpenMenu::Component;
    p.command("AddComp_SphereCollider3D");
    for e in [a, b] {
        assert!(matches!(p.app.world.get::<Collider2D>(e).unwrap().shape, ColliderShape2D::Ball { .. }));
        assert!(p.app.world.get::<Collider3D>(e).is_none());
    }
    for e in [c, d] {
        assert!(matches!(p.app.world.get::<Collider3D>(e).unwrap().shape, ColliderShape3D::Ball { .. }));
        assert!(p.app.world.get::<Collider2D>(e).is_none());
    }
    p.menu("P2ColliderMenu", "P2RemoveCollider");
    assert_eq!(p.history(), (3, 0));
    assert!([a, b].iter().all(|&e| p.app.world.get::<Collider2D>(e).is_none()));
    p.undo();
    assert!([a, b].iter().all(|&e| p.app.world.get::<Collider2D>(e).is_some()));
}

#[test]
fn paste_new_and_paste_renderer_keep_local_mesh_and_material() {
    let mut p = Probe::empty(320.0);
    let (a, b, source) = (p.entity, p.object("Existing"), p.object("Source"));
    let renderer = MeshRenderer { enabled: false, mesh_id: 2, roughness: 0.32, ..Default::default() };
    let before = MeshRenderer { enabled: true, mesh_id: 1, metallic: 0.77, ..Default::default() };
    p.app.world.entity_mut(source).insert(renderer);
    p.app.world.entity_mut(b).insert(before);
    p.state.select_entity(Some(source), &p.app);
    p.menu("CompMenu_MeshRenderer", "CompCtx_Copy");
    select(&mut p, &[a, b]);
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    let first = MeshRenderer { enabled: false, ..Default::default() };
    assert_eq!(p.app.world.get::<MeshRenderer>(a), Some(&first));
    assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&before));
    p.menu("CompMenu_MeshRenderer", "CompCtx_Paste");
    assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&MeshRenderer { enabled: false, ..before }));
    p.menu("CompMenu_MeshRenderer", "CompCtx_Paste");
    assert_eq!(p.history(), (2, 0));
    p.undo();
    assert_eq!(p.app.world.get::<MeshRenderer>(a), Some(&first));
    assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&before));
    p.undo();
    assert!(p.app.world.get::<MeshRenderer>(a).is_none());
}

#[test]
fn locked_playing_and_conflicting_members_prevent_partial_writes() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Last"));
    p.app.world.entity_mut(b).insert(PointLight::default());
    select(&mut p, &[a, b]);
    p.command("AddComp_SpotLight");
    assert!([a, b].iter().all(|&e| p.app.world.get::<SpotLight>(e).is_none()));
    for (locked, playing, paused) in [(true, false, false), (false, true, false), (false, false, true)] {
        if locked { p.state.locked_entities.insert(b.to_bits()); } else { p.state.locked_entities.clear(); }
        (p.state.is_playing, p.state.is_paused) = (playing, paused);
        p.command("AddComp_RigidBody");
        for e in [a, b] {
            assert!(p.app.world.get::<RigidBody3D>(e).is_none());
            p.app.world.entity_mut(e).insert(RigidBody3D::default());
        }
        p.command("MultiBodyEnabled");
        p.state.context_comp = Some(CompKind::RigidBody);
        p.command("CompCtx_Remove");
        for e in [a, b] {
            assert_eq!(p.app.world.get::<RigidBody3D>(e), Some(&RigidBody3D::default()));
            p.app.world.entity_mut(e).remove::<RigidBody3D>();
        }
        assert_eq!(p.history(), (0, 0));
    }
}

#[test]
fn camera_reset_and_removal_check_every_dependency() {
    use me_render::{CameraFollow2D, CameraProjection};
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Last"));
    let first = Camera3D { active: true, projection: CameraProjection::Orthographic, near: 0.73, ..Default::default() };
    let last = Camera3D { active: false, projection: CameraProjection::Perspective, near: 0.6, ..Default::default() };
    p.app.world.entity_mut(a).insert((first, CameraFollow2D::default()));
    p.app.world.entity_mut(b).insert(last);
    select(&mut p, &[a, b]);
    p.menu("CompMenu_Camera", "CompCtx_Reset");
    for (e, old) in [(a, first), (b, last)] {
        assert_eq!(p.app.world.get::<Camera3D>(e), Some(&Camera3D { active: old.active, projection: old.projection, ..Default::default() }));
    }
    p.state.context_comp = Some(CompKind::Camera);
    p.command("CompCtx_Remove");
    assert_eq!(p.history(), (1, 0));
    assert!(p.state.status_message.contains("Camera Follow"));
    p.undo();
    assert_eq!(p.app.world.get::<Camera3D>(a), Some(&first));
    assert_eq!(p.app.world.get::<Camera3D>(b), Some(&last));
}

fn enter(p: &mut Probe, id: &str, value: &str) {
    p.click(id);
    p.replace_number(value);
    p.tap(KeyCode::Enter);
}

#[test]
fn shared_material_edit_and_picker_preserve_unrelated_values() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b) = (p.entity, p.object("Other"));
        let first = MeshRenderer { mesh_id: 1, metallic: 0.1, shading_model: 1, ..Default::default() };
        let last = MeshRenderer { mesh_id: 2, metallic: 0.82, roughness: 0.41, ..Default::default() };
        p.app.world.entity_mut(a).insert(first);
        p.app.world.entity_mut(b).insert(last);
        select(&mut p, &[a, b]);
        let tree = p.tree();
        for id in ["InspMeshField::lbl", "CycleShaderBtn::lbl", "Slider_Metallic_Val::v"] { assert_eq!(text(&tree, id), "—"); }
        p.click("Slider_Metallic_Val");
        assert_eq!(p.state.numeric_draft, "—");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (0, 0));
        enter(&mut p, "Slider_Metallic_Val", "0.62");
        assert_eq!(p.history(), (1, 0));
        p.menu("CycleShaderBtn", "Shader_2");
        p.menu("InspMeshField", "MatMesh_0");
        for (e, original) in [(a, first), (b, last)] {
            assert_eq!(p.app.world.get::<MeshRenderer>(e), Some(&MeshRenderer { mesh_id: 0, shading_model: 2, metallic: 0.62, ..original }));
        }
        assert_eq!(p.history(), (3, 0));
        p.undo();
        p.undo();
        p.undo();
        assert_eq!(p.app.world.get::<MeshRenderer>(a), Some(&first));
        assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&last));
    }
}

#[test]
fn selection_preview_recovers_all_baselines_even_when_last_entity_is_unchanged() {
    let mut p = Probe::empty(320.0);
    let (a, b, c) = (p.entity, p.object("B"), p.object("C"));
    for (e, range) in [(a, 6.0), (b, 8.0), (c, 4.0)] { p.app.world.entity_mut(e).insert(PointLight { range, ..Default::default() }); }
    let ranges = |p: &Probe| [a, b, c].map(|e| p.app.world.get::<PointLight>(e).unwrap().range);
    for cancel in 0..7 {
        p.state.locked_entities.clear();
        select(&mut p, &[a, b]);
        let start = p.press("Slider_LightRange");
        p.drag(start, -22.0);
        p.drag(start, 15.0);
        let [first, last, other] = ranges(&p);
        assert_eq!(first, last);
        assert_eq!(other, 4.0);
        assert_eq!(p.history(), (0, 0));
        assert!(!p.state.scene_dirty);
        match cancel {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None),
            3 => p.key(KeyCode::KeyY, ModifiersState::CONTROL, None),
            4 => { p.state.locked_entities.insert(a.to_bits()); }
            5 => { select(&mut p, &[c, b]); p.drag(start, -12.0); }
            _ => {}
        }
        p.release();
        if cancel == 6 {
            assert_eq!(ranges(&p), [first, last, 4.0]);
            assert_eq!(p.history(), (1, 0));
            p.undo();
        } else { assert_eq!(p.history(), (0, 0)); }
        assert_eq!(ranges(&p), [6.0, 8.0, 4.0], "{cancel}");
    }
}

#[test]
fn mixed_color_drag_changes_only_one_channel_and_swatches_replace_all() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Last"));
    let first = [0.12, 0.27, 0.88, 0.75];
    let last = [0.78, 0.27, 0.49, 1.0];
    for (e, base_color) in [(a, first), (b, last)] { p.app.world.entity_mut(e).insert(MeshRenderer { base_color, ..Default::default() }); }
    select(&mut p, &[a, b]);
    p.click("OpenColor_Base");
    let tree = p.tree();
    assert_eq!(text(&tree, "Slider_ColorR::v"), "—");
    assert_ne!(text(&tree, "Slider_ColorG::v"), "—");
    assert_eq!(text(&tree, "ColorPicker::hex"), "Mixed");
    let start = p.press("Slider_ColorR");
    p.drag(start, 20.0);
    p.release();
    let colors = |p: &Probe| [a, b].map(|e| p.app.world.get::<MeshRenderer>(e).unwrap().base_color);
    let [x, y] = colors(&p);
    assert_eq!(x[0], y[0]);
    assert_eq!(x[1..], first[1..]);
    assert_eq!(y[1..], last[1..]);
    p.click("ColorSwatch_2");
    assert_eq!(colors(&p), [crate::color_picker::SWATCHES[2]; 2]);
    assert_eq!(p.history(), (2, 0));
    p.undo();
    assert_eq!(colors(&p), [x, y]);
    p.undo();
    assert_eq!(colors(&p), [first, last]);
}

#[test]
fn camera_clamps_per_entity_and_stack_blocks_group_projection_changes() {
    use me_render::{CameraProjection, CameraStack2D};
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Other"));
    let first = Camera3D { projection: CameraProjection::Orthographic, active: true, near: 0.5, far: 6.0, ..Default::default() };
    let last = Camera3D { projection: CameraProjection::Perspective, near: 0.75, far: 30.0, ..Default::default() };
    p.app.world.entity_mut(a).insert((first, CameraStack2D::default()));
    p.app.world.entity_mut(b).insert(last);
    select(&mut p, &[a, b]);
    assert_eq!(text(&p.tree(), "CamProjPickBtn::lbl"), "—");
    p.menu("CamProjPickBtn", "CanvasPick_CamProjPickBtn_0");
    assert_eq!(p.history(), (0, 0));
    assert_eq!(p.app.world.get::<Camera3D>(a), Some(&first));
    p.menu("CamProjPickBtn", "CanvasPick_CamProjPickBtn_1");
    enter(&mut p, "Slider_CamOrtho_Val", "8.5");
    enter(&mut p, "Slider_CamNear_Val", "7");
    assert_eq!(p.history(), (3, 0));
    for (e, old) in [(a, first), (b, last)] {
        assert_eq!(p.app.world.get::<Camera3D>(e), Some(&Camera3D { projection: CameraProjection::Orthographic,
            orthographic_size: 8.5, near: (old.far - 0.01).min(7.0), ..old }));
    }
    p.undo();
    p.undo();
    p.undo();
    assert_eq!(p.app.world.get::<Camera3D>(a), Some(&first));
    assert_eq!(p.app.world.get::<Camera3D>(b), Some(&last));
}

#[test]
fn grouped_light_conversion_and_right_click_reset_are_reversible() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Other"));
    let originals = [(a, PointLight { intensity: 2.5, range: 7.0, color: [0.4, 0.2, 0.1] }), (b, PointLight { intensity: 6.5, ..Default::default() })];
    for (e, light) in originals { p.app.world.entity_mut(e).insert(light); }
    select(&mut p, &[a, b]);
    p.menu("PointLightType", "LightType_Spot");
    for (e, old) in originals {
        let light = p.app.world.get::<SpotLight>(e).unwrap();
        assert_eq!((light.color, light.intensity, light.range), (old.color, old.intensity, old.range));
        assert!(p.app.world.get::<PointLight>(e).is_none());
    }
    let tree = p.tree();
    p.input.cursor_px = center(rect(&tree, "Fold_SpotLight"));
    for edge in [ElementState::Pressed, ElementState::Released] {
        p.input.handle_mouse_button(MouseButton::Right, edge, &tree, &mut p.state, &mut p.app, None);
    }
    assert_eq!(p.state.context_comp, Some(CompKind::SpotLight));
    p.click("CompCtx_Reset");
    assert_eq!(p.history(), (2, 0));
    for e in [a, b] { assert_eq!(p.app.world.get::<SpotLight>(e), Some(&SpotLight::default())); }
    p.undo();
    p.undo();
    for (e, old) in originals { assert_eq!(p.app.world.get::<PointLight>(e), Some(&old)); }
}

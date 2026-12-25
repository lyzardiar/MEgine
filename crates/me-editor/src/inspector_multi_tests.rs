use super::*;
use crate::selection::Selection;

#[path = "inspector_multi_canvas_tests.rs"]
mod canvas;
#[path = "inspector_multi_canvas_root_tests.rs"]
mod canvas_root;
#[path = "inspector_multi_image_tests.rs"]
mod canvas_image;
#[path = "inspector_multi_font_tests.rs"]
mod canvas_font;
#[path = "inspector_multi_group_tests.rs"]
mod group;
#[path = "inspector_multi_mask_tests.rs"]
mod stencil;
#[path = "inspector_multi_effect_tests.rs"]
mod effects;
#[path = "inspector_multi_raw_tests.rs"]
mod raw;
#[path = "inspector_multi_standard_tests.rs"]
mod standard;
#[path = "inspector_multi_control_tests.rs"]
mod controls;
#[path = "inspector_multi_layout_tests.rs"]
mod layout;
#[path = "inspector_relative_number_tests.rs"]
mod relative_numeric;
use me_physics::{Collider2D, Collider3D, ColliderShape2D, ColliderShape3D, RigidBody3D};

fn select(p: &mut Probe, targets: &[Entity]) { p.state.select_entities(Selection::group(targets.to_vec()), &p.app); }

fn visible(tree: &UiTree, id: &str) -> bool { tree.iter().any(|(_, n)| n.name == id) }

#[test]
fn add_to_missing_toggle_fold_and_remove_share_history_at_three_widths() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b, other) = (p.entity, p.object("Last"), p.object("Other"));
        let old = RigidBody3D { gravity_scale: 3.5, enabled: false, ..Default::default() };
        p.app.world.entity_mut(b).insert(old);
        select(&mut p, &[a, b]);
        assert!(!visible(&p.tree(), "Fold_RigidBody"));
        assert_eq!(p.search("rigidbody 3D").as_deref(), Some("AddComp_RigidBody"));
        select(&mut p, &[other, b]);
        assert_eq!(p.state.open_menu, OpenMenu::None);
        p.tap(KeyCode::Enter);
        assert!([a, other].iter().all(|&e| p.app.world.get::<RigidBody3D>(e).is_none()));
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&old));
        assert_eq!(p.history(), (0, 0));
        select(&mut p, &[a, b]);
        assert_eq!(p.search("rigidbody 3D").as_deref(), Some("AddComp_RigidBody"));
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (1, 0));
        assert_eq!(p.app.world.get::<RigidBody3D>(a), Some(&RigidBody3D::default()));
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&old));
        assert!(visible(&p.tree(), "MultiBodyEnabled::mixed"));
        p.click("Fold_RigidBody");
        let folded = p.tree();
        assert!(visible(&folded, "MultiBodyEnabled::mixed"));
        assert!(!visible(&folded, "MultiBodyCCD"));
        let [x, y] = center(rect(&folded, "MultiBodyEnabled"));
        assert_eq!(hover_name(&folded, x, y), "MultiBodyEnabled");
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
fn clipboard_batch_adds_complete_renderers_but_values_keep_local_mesh_and_material() {
    use me_scene::{MeshTextureRef, MeshTextureRefs};
    let mut p = Probe::empty(320.0);
    let (a, b, c, source) = (p.entity, p.object("Existing"), p.object("Empty"), p.object("Source"));
    let maps = MeshTextureRefs { base: Some(MeshTextureRef { guid: None, path: "assets/brick.png".into() }), ..Default::default() };
    let renderer = MeshRenderer { enabled: false, mesh_id: 2, roughness: 0.32, ..Default::default() };
    let before = MeshRenderer { enabled: true, mesh_id: 1, metallic: 0.77, ..Default::default() };
    p.app.world.entity_mut(source).insert((renderer, maps.clone()));
    p.app.world.entity_mut(b).insert(before);
    p.state.select_entity(Some(source), &p.app);
    p.menu("CompMenu_MeshRenderer", "CompCtx_Copy");
    p.state.select_entity(Some(a), &p.app);
    p.click("CompMenu_Transform");
    let old_paste = crate::context_menus::build_component_context_menu(&p.state, &p.app).into_iter().find_map(|entry| match entry {
        crate::menu_engine::MenuEntry::Item { id, enabled: true, .. } if id.starts_with("CompCtx_PasteAsNew_") => Some(id),
        _ => None,
    }).unwrap();
    select(&mut p, &[a, b, c]);
    p.click("CompMenu_Transform");
    p.command(&old_paste);
    assert!(p.app.world.get::<MeshRenderer>(a).is_none());
    assert_eq!(p.history(), (0, 0));
    p.click("CompCtx_PasteNew");
    for e in [a, c] {
        assert_eq!(p.app.world.get::<MeshRenderer>(e), Some(&renderer));
        assert_eq!(p.app.world.get::<MeshTextureRefs>(e), Some(&maps));
    }
    assert!(p.app.world.get::<MeshTextureRefs>(b).is_none());
    assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&before));
    p.menu("CompMenu_MeshRenderer", "CompCtx_Paste");
    assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&MeshRenderer { enabled: false, ..before }));
    p.menu("CompMenu_MeshRenderer", "CompCtx_Paste");
    assert_eq!(p.history(), (2, 0));
    p.undo();
    assert_eq!(p.app.world.get::<MeshRenderer>(a), Some(&renderer));
    assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&before));
    p.undo();
    for e in [a, c] {
        assert!(p.app.world.get::<MeshRenderer>(e).is_none());
        assert!(p.app.world.get::<MeshTextureRefs>(e).is_none());
    }
    p.state.redo(&mut p.app).unwrap();
    for e in [a, c] {
        assert_eq!(p.app.world.get::<MeshRenderer>(e), Some(&renderer));
        assert_eq!(p.app.world.get::<MeshTextureRefs>(e), Some(&maps));
    }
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
fn pinned_component_context_checks_the_bound_group() {
    let mut p = Probe::empty(320.0);
    let (a, b, other) = (p.entity, p.object("Primary"), p.object("Other"));
    let authored = LocalTransform { scale: [2.0; 3], ..LocalTransform::IDENTITY };
    for e in [a, b, other] { p.app.world.entity_mut(e).insert(authored); }
    p.app.world.entity_mut(a).insert((me_scene::UiImage::default(), me_scene::UiButton::default()));
    p.app.world.entity_mut(b).insert(me_scene::UiImage::default());
    select(&mut p, &[a, b]);
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    p.state.context_comp = Some(CompKind::Transform);
    p.command("CompCtx_ResetScale");
    assert_eq!([a, b, other].map(|e| p.transform(e)), [authored; 3]);
    p.command("CompMenu_Transform");
    p.command("CompCtx_ResetScale");
    assert_eq!([a, b, other].map(|e| p.transform(e)), [LocalTransform::IDENTITY, LocalTransform::IDENTITY, authored]);
    p.command("CompMenu_UiImage");
    let entries = crate::context_menus::build_component_context_menu(&p.state, &p.app);
    assert!(entries.iter().any(|entry| matches!(entry, crate::menu_engine::MenuEntry::Item { id, enabled: false, shortcut, .. }
        if id == "CompCtx_Remove" && shortcut == "Required by Button")));
    p.command("CompCtx_Remove");
    assert_eq!(p.history(), (1, 0));
    assert!([a, b].iter().all(|&e| p.app.world.get::<me_scene::UiImage>(e).is_some()));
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
    assert!(p.state.status_message.contains("Reopen"));
    p.click("CompMenu_Camera");
    let entries = crate::context_menus::build_component_context_menu(&p.state, &p.app);
    assert!(entries.iter().any(|entry| matches!(entry, crate::menu_engine::MenuEntry::Item { id, enabled: false, shortcut, .. }
        if id == "CompCtx_Remove" && shortcut.contains("Camera Follow"))));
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
fn reopened_mesh_picker_rejects_previous_rows_even_when_targets_match() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("B"));
    for e in [a, b] { p.app.world.entity_mut(e).insert(MeshRenderer::default()); }
    for (before, after) in [(&[a][..], &[b][..]), (&[a, b][..], &[a, b][..])] {
        select(&mut p, before);
        p.click("InspMeshField");
        let old = p.tree();
        p.tap(KeyCode::Escape);
        select(&mut p, after);
        p.click("InspMeshField");
        let menu = p.state.open_menu;
        p.click_point(&old, center(rect(&old, "MatMesh_3")), "MatMesh_3");
        assert_eq!(p.state.open_menu, menu);
        assert_eq!(p.history(), (0, 0));
        assert_eq!([a, b].map(|e| p.app.world.get::<MeshRenderer>(e).unwrap().mesh_id), [0, 0]);
        p.tap(KeyCode::Escape);
    }
}

#[test]
fn shared_mesh_and_camera_pickers_reject_old_groups_with_the_same_primary() {
    use me_scene::skinning_3d::{StaticMesh3D, UNRESOLVED_MESH};
    let mut p = Probe::empty(320.0);
    let (a, b, c) = (p.entity, p.object("B"), p.object("C"));
    for e in [a, b, c] { p.app.world.entity_mut(e).insert((MeshRenderer::default(), Camera3D::default())); }
    for (button, row) in [("InspMeshField", "MatMesh_3"), ("CamClearFlagsPickBtn", "CanvasPick_CamClearFlagsPickBtn_1")] {
        select(&mut p, &[a, b]);
        p.click(button);
        let old = p.tree();
        let at = center(rect(&old, row));
        select(&mut p, &[c, b]);
        assert_eq!(p.state.open_menu, OpenMenu::None);
        p.click(button);
        let menu = p.state.open_menu;
        p.click_point(&old, at, row);
        assert_eq!(p.state.open_menu, menu);
        assert_eq!(p.history(), (0, 0));
        p.tap(KeyCode::Escape);
    }
    let binding = StaticMesh3D { model_guid: None, model_path: "assets/Missing.glb".into() };
    p.app.world.entity_mut(c).insert((binding.clone(), MeshRenderer { mesh_id: UNRESOLVED_MESH, ..Default::default() }));
    p.click("InspMeshField");
    p.state.locked_entities.insert(c.to_bits());
    p.command("MatMesh_2");
    p.state.locked_entities.clear();
    p.command("MatMesh_99");
    assert_eq!(p.history(), (0, 0));
    p.tap(KeyCode::Escape);
    p.menu("InspMeshField", "MatMesh_2");
    assert_eq!(p.history(), (1, 0));
    assert!(p.app.world.get::<StaticMesh3D>(c).is_none());
    assert_eq!([a, b, c].map(|e| p.app.world.get::<MeshRenderer>(e).unwrap().mesh_id), [0, 2, 2]);
    p.undo();
    assert_eq!(p.app.world.get::<StaticMesh3D>(c), Some(&binding));
    assert_eq!(p.app.world.get::<MeshRenderer>(b).unwrap().mesh_id, 0);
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
    assert_eq!(text(&tree, "Slider_ColorG::v"), "69");
    assert_eq!(text(&tree, "Slider_ColorA::v"), "—");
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
fn disabled_header_switch_does_not_toggle_or_fold_in_play_mode() {
    let mut p = Probe::empty(200.0);
    p.app.world.entity_mut(p.entity).insert(Collider3D::default());
    p.state.is_playing = true;
    let enabled = p.app.world.get::<Collider3D>(p.entity).unwrap().enabled;
    for paused in [false, true] {
        p.state.is_paused = paused;
        p.click("Chk_Col3dEnabled");
        assert!(!p.state.fold_collider);
        assert_eq!(p.app.world.get::<Collider3D>(p.entity).unwrap().enabled, enabled);
        p.click("Fold_Collider");
        assert!(p.state.fold_collider);
        p.click("Fold_Collider");
    }
    assert_eq!(p.history(), (0, 0));
    assert!(!p.state.scene_dirty);
}

#[test]
fn grouped_light_headers_fold_independently_and_only_apply_to_the_published_group() {
    let mut p = Probe::empty(320.0);
    let (a, b, c) = (p.entity, p.object("B"), p.object("C"));
    for e in [a, b, c] {
        p.app.world.entity_mut(e).insert((me_render::DirectionalLight::default(), PointLight::default(), SpotLight::default()));
    }
    select(&mut p, &[a, b]);
    let bodies = |p: &mut Probe| {
        let tree = p.tree();
        ["Fold_DirLightBody", "Fold_PointLightBody", "Fold_SpotLightBody"].map(|id| visible(&tree, id))
    };
    assert_eq!(bodies(&mut p), [true; 3]);
    for (id, expected) in [("Fold_DirLight", [false, true, true]), ("Fold_PointLight", [false, false, true]), ("Fold_SpotLight", [false; 3])] {
        p.click(id);
        assert_eq!(bodies(&mut p), expected);
    }
    p.menu("CompMenu_Transform", "CompCtx_ExpandAll");
    assert_eq!(bodies(&mut p), [true; 3]);
    p.click("CompMenu_Transform");
    select(&mut p, &[c, b]);
    p.command("CompCtx_CollapseAll");
    assert_eq!(bodies(&mut p), [true; 3]);
    p.menu("CompMenu_Transform", "CompCtx_CollapseAll");
    assert_eq!(bodies(&mut p), [false; 3]);
    assert!(!visible(&p.tree(), "InspTransformBody"));
    assert_eq!(p.history(), (0, 0));
    assert!(!p.state.scene_dirty);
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

#[test]
fn physics_3d_per_axis_validation_shape_preservation_and_readonly_members() {
    use me_physics::BodyKind;
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b) = (p.entity, p.object("Box"));
        let first = RigidBody3D { kind: BodyKind::Fixed, linear_velocity: [1.0, 2.0, 3.0], ..Default::default() };
        let last = RigidBody3D { kind: BodyKind::Dynamic, linear_velocity: [4.0, 5.0, 6.0], ..Default::default() };
        let sphere = Collider3D { shape: ColliderShape3D::Ball { radius: 2.5 }, ..Default::default() };
        p.app.world.entity_mut(a).insert((first, sphere));
        p.app.world.entity_mut(b).insert((last, Collider3D::default()));
        select(&mut p, &[a, b]);
        let y = "Scrub_Multi_Input_Rb3dLinVelY_Val";
        assert!(matches!(node(&p.tree(), y).kind, WidgetKind::Panel));
        assert_eq!(text(&p.tree(), "RbKindPickBtn::lbl"), "—");
        p.command("MultiBodyCCD");
        p.command("MultiBodyLockX");
        assert_eq!(p.history(), (0, 0));
        if width == 200.0 {
            let other = p.object("Other");
            p.app.world.entity_mut(other).insert(first);
            p.click("RbKindPickBtn");
            let old_popup = p.tree();
            let target = center(rect(&old_popup, "RbKind_Dynamic"));
            select(&mut p, &[other, b]);
            assert_eq!(p.state.open_menu, OpenMenu::None);
            p.click("RbKindPickBtn");
            p.click_point(&old_popup, target, "RbKind_Dynamic");
            assert_eq!(p.state.open_menu, OpenMenu::BodyKindPick);
            assert_eq!(p.app.world.get::<RigidBody3D>(other), Some(&first));
            assert_eq!(p.app.world.get::<RigidBody3D>(a), Some(&first));
            assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&last));
            assert_eq!(p.history(), (0, 0));
            select(&mut p, &[a, b]);
        }
        p.menu("RbKindPickBtn", "RbKind_Dynamic");
        assert_eq!(text(&p.tree(), &format!("{y}::v")), "—");
        enter(&mut p, y, "-1.25");
        p.click("MultiBodyLockZ");
        for (e, old) in [(a, first), (b, last)] {
            let rb = p.app.world.get::<RigidBody3D>(e).unwrap();
            assert_eq!(rb.linear_velocity, [old.linear_velocity[0], -1.25, old.linear_velocity[2]]);
            assert_eq!(rb.lock_rotation, [false, false, true]);
        }
        assert!(!visible(&p.tree(), "Scrub_Multi_Input_Col3dRadius_Val"));
        p.menu("ColShapePickBtn", "ColShape_Sphere");
        assert_eq!(p.app.world.get::<Collider3D>(a), Some(&sphere));
        assert!(matches!(p.app.world.get::<Collider3D>(b).unwrap().shape, ColliderShape3D::Ball { .. }));
        let radius = "Scrub_Multi_Input_Col3dRadius_Val";
        enter(&mut p, radius, "0");
        assert!(visible(&p.tree(), "Multi_Input_Col3dRadiusError"));
        assert_eq!(p.history(), (4, 0));
        p.replace_number("3.125");
        p.tap(KeyCode::Enter);
        for e in [a, b] { assert_eq!(p.app.world.get::<Collider3D>(e).unwrap().shape, ColliderShape3D::Ball { radius: 3.125 }); }
        p.menu("ColShapePickBtn", "ColShape_Capsule");
        p.click("Seg_Col3dCapsuleAxis_Z");
        for e in [a, b] { assert!(matches!(p.app.world.get::<Collider3D>(e).unwrap().shape, ColliderShape3D::CapsuleZ { .. })); }
        assert_eq!(p.history(), (7, 0));
        for _ in 0..7 { p.undo(); }
        assert_eq!(p.app.world.get::<RigidBody3D>(a), Some(&first));
        assert_eq!(p.app.world.get::<RigidBody3D>(b), Some(&last));
        assert_eq!(p.app.world.get::<Collider3D>(a), Some(&sphere));
        assert_eq!(p.app.world.get::<Collider3D>(b), Some(&Collider3D::default()));
    }
}

#[test]
fn physics_2d_shared_capsules_keep_axes_and_reject_partial_writes() {
    use me_physics::{BodyKind, RigidBody2D};
    let mut p = Probe::empty(200.0);
    let (a, b) = (p.entity, p.object("Capsule"));
    let first = Collider2D { shape: ColliderShape2D::CapsuleX { half_height: 3.0, radius: 0.75 }, is_sensor: true, ..Default::default() };
    let last = Collider2D { shape: ColliderShape2D::CapsuleY { half_height: 5.0, radius: 0.5 }, ..Default::default() };
    for (e, collider, y) in [(a, first.clone(), 3.0), (b, last.clone(), 6.0)] {
        p.app.world.entity_mut(e).insert((RigidBody2D { kind: BodyKind::Dynamic, linear_velocity: [1.0, y], ..Default::default() }, collider));
    }
    select(&mut p, &[a, b]);
    let friction = "Scrub_Multi_P2_Friction_0_Val";
    assert!(matches!(node(&p.tree(), friction).kind, WidgetKind::Panel));
    assert_eq!(text(&p.tree(), "P2Direction::lbl"), "—");
    enter(&mut p, "Scrub_Multi_P2_Velocity_0_Val", "-2");
    p.menu("P2BodyKind", "P2KindKinematic");
    p.menu("P2Shape", "P2ShapeCapsule");
    assert_eq!(p.history(), (2, 0));
    p.menu("P2Direction", "P2DirectionY");
    enter(&mut p, "Scrub_Multi_P2_Radius_0_Val", "1.125");
    for (e, y, height) in [(a, 3.0, 3.0), (b, 6.0, 5.0)] {
        let rb = p.app.world.get::<RigidBody2D>(e).unwrap();
        assert_eq!(rb.kind, BodyKind::KinematicPosition);
        assert_eq!(rb.linear_velocity, [-2.0, y]);
        assert_eq!(p.app.world.get::<Collider2D>(e).unwrap().shape, ColliderShape2D::CapsuleY { half_height: height, radius: 1.125 });
    }
    p.click("MultiCollider2DSensor");
    p.click("MultiCollider2DSensor");
    p.click(friction);
    p.replace_number("1.5");
    p.state.locked_entities.insert(a.to_bits());
    p.tap(KeyCode::Enter);
    p.command("MultiCollider2DSensor");
    p.state.locked_entities.clear();
    p.click("P2Shape");
    let popup = p.tree();
    p.state.locked_entities.insert(a.to_bits());
    let entries = crate::physics_2d::component_picker::entries(&p.state, &p.app, "P2Shape").unwrap();
    assert!(entries.iter().any(|entry| matches!(entry, crate::menu_engine::MenuEntry::Item { id, enabled: false, shortcut, .. }
        if id == "P2ShapeBox" && shortcut == "GameObject is locked")));
    p.click_point(&popup, center(rect(&popup, "P2ShapeBox")), "P2ShapeBox");
    assert_eq!(p.history(), (6, 0));
    for (e, height) in [(a, 3.0), (b, 5.0)] {
        assert_eq!(p.app.world.get::<Collider2D>(e).unwrap().shape, ColliderShape2D::CapsuleY { half_height: height, radius: 1.125 });
    }
    p.state.locked_entities.clear();
    for _ in 0..6 { p.undo(); }
    assert_eq!(p.app.world.get::<Collider2D>(a), Some(&first));
    assert_eq!(p.app.world.get::<Collider2D>(b), Some(&last));
}

#[test]
fn shared_audio_priority_accepts_whole_numbers_and_restores_each_source() {
    use me_audio::AudioSource;
    let mut p = Probe::empty(200.0);
    let pair = [p.entity, p.object("Speaker")];
    for (e, priority) in pair.into_iter().zip([12, 255]) {
        p.app.world.entity_mut(e).insert(AudioSource { priority, play_requested: true, ..Default::default() });
    }
    select(&mut p, &pair);
    let values = |p: &Probe| pair.map(|e| p.app.world.get::<AudioSource>(e).unwrap().priority);
    let field = "Slider_MultiPriority_Val";
    enter(&mut p, field, "17.5");
    assert!(visible(&p.tree(), "Slider_MultiPriority_Error"));
    assert_eq!(values(&p), [12, 255]);
    p.tap(KeyCode::Escape);
    let start = p.press("Slider_MultiPriority");
    assert_eq!(values(&p), [128; 2]);
    p.drag(start, 1000.0);
    assert_eq!(values(&p), [255; 2]);
    p.tap(KeyCode::Escape);
    p.release();
    assert_eq!(values(&p), [12, 255]);
    assert!(pair.iter().all(|&e| p.app.world.get::<AudioSource>(e).unwrap().play_requested));
    assert_eq!(p.history(), (0, 0));
    let start = p.press("Slider_MultiPriority");
    p.drag(start, -1000.0);
    p.release();
    assert_eq!(values(&p), [0; 2]);
    p.undo();
    assert_eq!(values(&p), [12, 255]);
    enter(&mut p, field, "300");
    assert_eq!(values(&p), [255; 2]);
    enter(&mut p, field, "32");
    enter(&mut p, field, "32");
    assert_eq!(p.history(), (2, 0));
    p.undo();
    assert_eq!(values(&p), [255; 2]);
    p.redo();
    p.save_reload("Speaker");
    for name in ["Edit Target", "Speaker"] {
        p.state.select_by_name(&mut p.app, name);
        assert_eq!(p.app.world.get::<AudioSource>(p.state.selected.unwrap()).unwrap().priority, 32);
    }
}

#[test]
fn shared_audio_ranges_preview_cancellation_and_roundtrip() {
    use me_audio::AudioSource;
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Speaker"));
    for (e, volume, max_distance, priority) in [(a, 0.25, 2.0, 33), (b, 1.0, 100.0, 62)] {
        p.app.world.entity_mut(e).insert(AudioSource { volume, max_distance, priority, clip_id: "beep".into(), play_requested: true, ..Default::default() });
    }
    select(&mut p, &[a, b]);
    let source = |p: &Probe, e| p.app.world.get::<AudioSource>(e).unwrap().clone();
    let start = p.press("Slider_MultiVolume");
    p.drag(start, 10.0);
    assert_eq!(source(&p, a).volume, source(&p, b).volume);
    p.tap(KeyCode::Escape);
    p.release();
    assert_eq!([a, b].map(|e| source(&p, e).volume), [0.25, 1.0]);
    for e in [a, b] {
        assert_eq!(source(&p, e).clip_id, "beep");
        assert!(source(&p, e).play_requested);
    }
    enter(&mut p, "Slider_MultiVolume_Val", "0.65");
    enter(&mut p, "Slider_MultiPitch_Val", "3.5");
    enter(&mut p, "Slider_MultiMinDistance_Val", "8");
    assert_eq!(source(&p, a).max_distance, 8.01);
    assert_eq!(source(&p, b).max_distance, 100.0);
    p.click("MultiSourceSpatial");
    assert!(!visible(&p.tree(), "Slider_MultiMinDistance"));
    assert_eq!(p.history(), (4, 0));
    p.undo();
    p.undo();
    assert_eq!([a, b].map(|e| source(&p, e).max_distance), [2.0, 100.0]);
    p.redo();
    p.save_reload("Speaker");
    for (name, max, priority) in [("Edit Target", 8.01, 33), ("Speaker", 100.0, 62)] {
        p.state.select_by_name(&mut p.app, name);
        let s = source(&p, p.state.selected.unwrap());
        assert_eq!((s.volume, s.pitch, s.priority, s.spatial, s.min_distance, s.max_distance), (0.65, 3.5, priority, true, 8.0, max));
    }
}

#[test]
fn timeline_shared_scrub_uses_overlap_and_precise_input_samples_each_clip() {
    use me_anim::{CurveInterpMode, TimelinePlayer};
    use me_base::Vec3;
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Camera Rig"));
    for (e, duration, endpoint) in [(a, 2.0, 6.0), (b, 6.0, 24.0)] {
        p.app.world.entity_mut(e).insert(TimelinePlayer { duration, curve_mode: CurveInterpMode::Linear,
            translation_keys: vec![(0.0, Vec3::ZERO), (duration, Vec3::X * endpoint)], ..Default::default() });
    }
    select(&mut p, &[a, b]);
    let times = |p: &Probe| [a, b].map(|e| p.app.world.get::<TimelinePlayer>(e).unwrap().time);
    let poses = |p: &Probe| [a, b].map(|e| p.transform(e).translation[0]);
    let start = p.press("Slider_TlTime");
    p.drag(start, 1000.0);
    assert_eq!(times(&p), [2.0, 2.0]);
    assert_eq!(poses(&p), [6.0, 8.0]);
    p.tap(KeyCode::Escape);
    p.release();
    assert_eq!(poses(&p), [0.0, 0.0]);
    enter(&mut p, "Slider_TlTime_Val", "4.5");
    assert_eq!(times(&p), [2.0, 4.5]);
    assert_eq!(poses(&p), [6.0, 18.0]);
    enter(&mut p, "Slider_TlDur_Val", "1");
    assert_eq!(times(&p), [1.0, 1.0]);
    assert_eq!(poses(&p), [3.0, 4.0]);
    assert_eq!(p.history(), (2, 0));
    p.undo();
    assert_eq!(poses(&p), [6.0, 18.0]);
    p.undo();
    assert_eq!(poses(&p), [0.0, 0.0]);
    assert_eq!(times(&p), [0.0, 0.0]);
}

#[test]
fn animator_shared_parameters_match_by_name_type_and_unique_identity() {
    use me_anim::{AnimatorController, AnimatorParam, AnimatorParamValue as Param};
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b) = (p.entity, p.object("Actor"));
        let param = |name: &str, value| AnimatorParam { name: name.into(), value };
        let mut first = AnimatorController::default();
        first.transitions.clear();
        first.parameters = vec![param("Action", Param::Trigger(true)), param("Alive", Param::Bool(false)), param("Count", Param::Int(9)), param("Blend", Param::Float(0.75)),
            param("Conflict", Param::Int(1)), param("Duplicate", Param::Float(0.0)), param("Duplicate", Param::Float(1.0))];
        let mut last = first.clone();
        last.parameters = vec![param("Blend", Param::Float(0.25)), param("Count", Param::Int(-1)), param("Alive", Param::Bool(true)), param("Action", Param::Trigger(false)),
            param("Conflict", Param::Float(0.0)), param("Duplicate", Param::Float(0.0)), param("Missing", Param::Int(0))];
        p.app.world.entity_mut(a).insert(first.clone());
        p.app.world.entity_mut(b).insert(last.clone());
        select(&mut p, &[a, b]);
        let tree = p.tree();
        assert_eq!(text(&tree, "Slider_CtrlFloat_0_Val::v"), "—");
        assert_eq!(text(&tree, "Scrub_CtrlInt_1_Val::v"), "—");
        assert!(visible(&tree, "CtrlBool_2::mixed"));
        for id in ["Slider_CtrlFloat_4", "Slider_CtrlFloat_5", "Scrub_CtrlInt_6_Val"] { assert!(!visible(&tree, id)); }
        p.command("CtrlBool_5");
        enter(&mut p, "Slider_CtrlFloat_0_Val", "1.35");
        enter(&mut p, "Scrub_CtrlInt_1_Val", "-2147483648");
        p.click("CtrlBool_2");
        p.click("CtrlTrig_3");
        assert_eq!(p.history(), (4, 0));
        for e in [a, b] {
            let ctrl = p.app.world.get::<AnimatorController>(e).unwrap();
            for (name, value) in [("Blend", Param::Float(1.35)), ("Count", Param::Int(i32::MIN)), ("Alive", Param::Bool(true)), ("Action", Param::Trigger(true))] {
                assert_eq!(ctrl.parameters.iter().find(|v| v.name == name).unwrap().value, value);
            }
        }
        for _ in 0..4 { p.undo(); }
        assert_eq!(p.app.world.get::<AnimatorController>(a), Some(&first));
        assert_eq!(p.app.world.get::<AnimatorController>(b), Some(&last));
    }
}

#[test]
fn shared_audio_clip_and_output_apply_when_active_member_already_matches() {
    use me_audio::{AudioBus, AudioClipRef, AudioSource};
    use me_project::audio_mixer::MixerGroupId;
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b) = (p.entity, p.object("Music"));
        let clip = AudioClipRef::BuiltIn("chime".into());
        p.app.world.entity_mut(a).insert(AudioSource { volume: 0.25, ..Default::default() });
        p.app.world.entity_mut(b).insert(AudioSource { clip: clip.clone(), bus: AudioBus::Music, ..Default::default() });
        select(&mut p, &[a, b]);
        assert_eq!(text(&p.tree(), "AudioClipPickBtn::lbl"), "—");
        assert_eq!(text(&p.tree(), "AudioOutputGroupPickBtn::lbl"), "—");
        p.menu("AudioClipPickBtn", "AudioClip_BuiltIn_chime");
        p.menu("AudioOutputGroupPickBtn", &format!("AudioGroupPick_{}", MixerGroupId::MUSIC.0));
        assert_eq!(p.history(), (2, 0));
        for (e, volume) in [(a, 0.25), (b, 1.0)] {
            let source = p.app.world.get::<AudioSource>(e).unwrap();
            assert_eq!(source.clip, clip);
            assert_eq!((source.bus, source.volume), (AudioBus::Music, volume));
        }
        p.undo();
        p.undo();
        let source = p.app.world.get::<AudioSource>(a).unwrap();
        assert_eq!(source.clip, AudioClipRef::None);
        assert_eq!(source.bus, AudioBus::Sfx);
    }
}

#[test]
fn linked_scale_scrub_keeps_each_depth_with_shift_and_undoes_as_one_edit() {
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Other"));
    p.app.world.get_mut::<LocalTransform>(b).unwrap().scale = [2.0, -4.0, 7.0];
    select(&mut p, &[a, b]);
    let scales = |p: &Probe| [a, b].map(|e| p.transform(e).scale);
    let initial = scales(&p);
    let planar = [[1.5, 1.5, 1.0], [2.5, -5.0, 7.0]];
    p.click("InspUniformScaleBtn");
    p.input.modifiers = ModifiersState::SHIFT;
    let at = p.press("Scrub_Scale_X");
    p.drag(at, 25.0);
    assert_eq!(scales(&p), planar);
    p.input.modifiers = ModifiersState::empty();
    p.release();
    assert_eq!(scales(&p), planar);
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert_eq!(scales(&p), initial);
    let at = p.press("Scrub_Scale_X");
    p.drag(at, 25.0);
    assert_eq!(scales(&p), [[1.5; 3], [2.5, -5.0, 8.75]]);
    p.tap(KeyCode::Escape);
    p.release();
    assert_eq!(scales(&p), initial);
    assert_eq!(p.history(), (0, 1));
    p.redo();
    assert_eq!(scales(&p), planar);
}

#[test]
fn mixed_uv_axes_accept_exact_input_and_relative_scrubs_without_cross_writes() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let (a, b) = (p.entity, p.object("Other"));
        let first = MeshRenderer { uv_tiling: [-2.0, 4.0], uv_offset: [0.0, -0.5], ..Default::default() };
        let last = MeshRenderer { uv_tiling: [1.0, 4.0], uv_offset: [1.0, 0.5], ..Default::default() };
        for (e, mesh) in [(a, first), (b, last)] { p.app.world.entity_mut(e).insert(mesh); }
        select(&mut p, &[a, b]);
        let meshes = |p: &Probe| [a, b].map(|e| *p.app.world.get::<MeshRenderer>(e).unwrap());
        assert_eq!(text(&p.tree(), "Scrub_UvTile_X::v"), "—");
        assert_ne!(text(&p.tree(), "Scrub_UvTile_Y::v"), "—");
        p.click("Scrub_UvTile_X");
        assert_eq!(p.state.numeric_draft, "—");
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), (0, 0));
        enter(&mut p, "Scrub_UvTile_X", "-3.125");
        let typed = [first, last].map(|m| MeshRenderer { uv_tiling: [-3.125, 4.0], ..m });
        assert_eq!(meshes(&p), typed);
        let start = p.press("Scrub_UvOff_Y");
        p.drag(start, 15.0);
        p.drag(start, 50.0);
        let mut dragged = typed;
        for m in &mut dragged { m.uv_offset[1] += 0.5; }
        assert_eq!(meshes(&p), dragged);
        assert_eq!(p.history(), (1, 0));
        p.release();
        assert_eq!(p.history(), (2, 0));
        p.undo();
        assert_eq!(meshes(&p), typed);
        p.undo();
        assert_eq!(meshes(&p), [first, last]);
        p.redo();
        p.redo();
        assert_eq!(meshes(&p), dragged);
    }
}

#[test]
fn uv_preview_cancels_on_group_change_lock_focus_or_escape_without_stale_commits() {
    let mut p = Probe::empty(320.0);
    let (a, b, c) = (p.entity, p.object("Other"), p.object("Third"));
    for (e, x) in [(a, -1.0), (b, 0.0), (c, 7.0)] {
        p.app.world.entity_mut(e).insert(MeshRenderer { uv_offset: [x, 3.0], ..Default::default() });
    }
    let offsets = |p: &Probe| [a, b, c].map(|e| p.app.world.get::<MeshRenderer>(e).unwrap().uv_offset[0]);
    for cancel in 0..7 {
        p.state.locked_entities.clear();
        select(&mut p, &[a, b]);
        p.state.is_playing = cancel >= 5;
        let start = p.press("Scrub_UvOff_X");
        p.drag(start, 25.0);
        p.drag(start, -50.0);
        assert_eq!(offsets(&p), [-1.5, -0.5, 7.0]);
        match cancel {
            0 | 5 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => { p.state.locked_entities.insert(a.to_bits()); }
            3 => { select(&mut p, &[c, b]); p.drag(start, -30.0); }
            4 => { p.drag(start, 0.0); }
            _ => {}
        }
        p.release();
        if cancel == 4 { p.tap(KeyCode::Escape); }
        assert_eq!(offsets(&p), if cancel == 6 { [-1.5, -0.5, 7.0] } else { [-1.0, 0.0, 7.0] }, "{cancel}");
        assert_eq!(p.history(), (0, 0));
        assert!(!p.state.scene_dirty);
    }
}

#[test]
fn audio_clip_drag_validates_the_whole_original_selection_and_preserves_explicit_hierarchy_drops() {
    use crate::state::audio;
    use me_audio::{AudioClipRef, AudioSource};
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let file = project.0.join("assets/Signal.wav");
    audio::production_tests::wav(&file, 4800);
    let asset = audio::host(&p.app).unwrap().import(&mut p.app, &project.0, &file, None).unwrap();
    let clip = AudioClipRef::Asset { guid: asset.guid, path: "assets/Signal.wav".into() };
    p.state.refresh_assets();
    p.state.apply_layout(crate::state::EditorLayout::Default);
    let pair = [p.entity, p.object("Music")];
    let other = p.object("Third");
    for (i, e) in [pair[0], pair[1], other].into_iter().enumerate() {
        p.app.world.entity_mut(e).insert(AudioSource { priority: 30 + i as u8, ..Default::default() });
    }
    let read = |p: &Probe, e| p.app.world.get::<AudioSource>(e).unwrap().clip.clone();
    let field = "AudioClipPickBtn";
    select(&mut p, &pair);
    for reason in 0..8 {
        project_maps::drag_to_field(&mut p, &file, field);
        assert_eq!(node(&p.tree(), field).style.border_color, pk::OK);
        match reason {
            0 => select(&mut p, &[other, pair[1]]),
            1 => p.state.refresh_assets(),
            2 => p.tap(KeyCode::Escape),
            3 => { p.state.locked_entities.insert(pair[0].to_bits()); }
            4 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            5 => p.input.handle_window_cursor_left(&mut p.state, &mut p.app),
            6 => {
                let index = p.state.project_items().iter().position(|item| item.path == file).unwrap();
                let start = center(rect(&p.tree(), &format!("ProjItem_{index}")));
                p.drag(start, 0.0);
            }
            _ => select(&mut p, &[other]),
        }
        if reason < 2 {
            let cursor = p.input.cursor_px;
            p.drag(cursor, 0.0);
            assert_eq!(node(&p.tree(), field).style.border_color, pk::ERR);
        }
        p.release();
        assert!(p.state.audio.drop_feedback.is_none());
        assert_ne!(p.state.selected_asset.as_deref(), Some(file.as_path()));
        p.state.locked_entities.clear();
        select(&mut p, &pair);
        assert_eq!(p.history(), (0, 0));
        for e in [pair[0], pair[1], other] { assert_eq!(read(&p, e), AudioClipRef::None); }
    }
    p.click("InspLockBtn");
    select(&mut p, &[other]);
    for _ in 0..2 {
        project_maps::drag_to_field(&mut p, &file, field);
        p.release();
        assert_eq!(p.history(), (1, 0));
        for (i, e) in pair.into_iter().enumerate() {
            assert_eq!(read(&p, e), clip);
            assert_eq!(p.app.world.get::<AudioSource>(e).unwrap().priority, 30 + i as u8);
        }
        assert_eq!(read(&p, other), AudioClipRef::None);
    }
    project_maps::drag_to_field(&mut p, &file, &format!("EntityRow_{}", other.to_bits()));
    p.release();
    assert_eq!(read(&p, other), clip);
    assert_eq!(p.history(), (2, 0));
    p.undo();
    assert_eq!(read(&p, other), AudioClipRef::None);
    p.undo();
    for e in pair { assert_eq!(read(&p, e), AudioClipRef::None); }
    p.redo();
    for e in pair { assert_eq!(read(&p, e), clip); }
    let index = p.state.project_items().iter().position(|item| item.path == file).unwrap();
    let id = format!("ProjItem_{index}");
    let tree = p.tree();
    p.click_point(&tree, center(rect(&tree, &id)), &id);
    assert_eq!(p.state.selected_asset.as_deref(), Some(file.as_path()));
    assert_eq!(p.history(), (1, 1));
}

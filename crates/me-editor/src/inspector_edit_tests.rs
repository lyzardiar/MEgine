//! Exercise the actual dock, pointer, keyboard and history paths.
use super::*;
use crate::{asset_db::{MaterialMap, MaterialMapUi}, state::{CompKind, OpenMenu}};
#[path = "inspector_selection_tests.rs"]
mod selection;
#[path = "inspector_map_tests.rs"]
mod project_maps;
#[path = "inspector_component_tests.rs"]
mod component_clipboard;
#[path = "inspector_animator_tests.rs"]
mod animator;
#[path = "inspector_timeline_tests.rs"]
mod timeline;
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SpotLight};

impl Probe {
    fn press(&mut self, name: &str) -> [f32; 2] {
        let mut tree = self.tree();
        let target = rect(&tree, name);
        let body = rect(&tree, "InspectorBody");
        if target.y < body.y || bottom(target) > bottom(body) {
            self.state.insp_scroll = (self.state.insp_scroll + target.y - body.y - 20.0).max(0.0);
            tree = self.tree();
        }
        let [x, y] = center(rect(&tree, name));
        assert_eq!(hover_name(&tree, x, y), name);
        self.input.cursor_px = [x, y];
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut self.state, &mut self.app, None);
        [x, y]
    }

    fn drag(&mut self, [x, y]: [f32; 2], dx: f32) {
        let tree = self.tree();
        self.input.handle_cursor_moved(x + dx, y, Some(&tree), &mut self.state, &mut self.app);
    }

    fn release(&mut self) {
        let tree = self.tree();
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut self.state, &mut self.app, None);
    }

    fn transform(&self, e: Entity) -> LocalTransform { *self.app.world.get::<LocalTransform>(e).unwrap() }

    fn empty(width: f32) -> Self {
        let mut p = Self::new(width, "HeroSphere", None);
        p.entity = p.object("Edit Target");
        p.state.select_entity(Some(p.entity), &p.app);
        p
    }

    fn object(&mut self, name: &str) -> Entity {
        self.app.world.spawn((LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY, me_scene::SceneName(name.into()))).id()
    }

    fn command(&mut self, id: &str) {
        assert!(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn search(&mut self, query: &str) -> Option<String> {
        self.click("OpenAddCompBtn");
        assert_eq!(self.state.open_menu, OpenMenu::AddComponent);
        self.input.handle_ime_commit(query, &mut self.state);
        crate::component_search::focused(&self.state, &self.app)
    }

    fn menu(&mut self, header: &str, action: &str) {
        self.click(header);
        self.click(action);
    }

    fn save_reload(&mut self, name: &str) {
        let nonce = fixture_id();
        let filename = format!("inspector-{}-{nonce}.mscene.ron", std::process::id());
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(&filename);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let scene = me_scene::capture_scene_document(&mut self.app.world, "Inspector Test");
        crate::scene_document::save_scene_document(&path, &filename, &scene).unwrap();
        let opened = self.state.open_scene_document(&path, &mut self.app);
        std::fs::remove_file(me_asset::AssetMeta::sidecar_path(&path)).unwrap();
        std::fs::remove_file(path).unwrap();
        opened.unwrap();
        self.state.select_by_name(&mut self.app, name);
        self.entity = self.state.selected.unwrap();
    }

    fn undo(&mut self) { self.state.undo(&mut self.app).expect("undo"); }
    fn redo(&mut self) { self.state.redo(&mut self.app).expect("redo"); }
    fn mesh(&self) -> MeshRenderer { *self.app.world.get(self.state.inspected_entity().unwrap()).unwrap() }
}

#[test]
fn add_component_one_catalog_for_ime_keyboard_and_pointer() {
    let mut p = Probe::empty(200.0);
    let history = p.history();
    assert_eq!(p.search("trail renderer 2D").as_deref(), Some("InspAddTrail2D"));
    let tree = p.tree();
    assert_eq!(rect(&tree, crate::component_search::INPUT).height, 24.0);
    assert_eq!(rect(&tree, "InspAddTrail2D").y, bottom(rect(&tree, crate::component_search::INPUT)));
    p.tap(KeyCode::Enter);
    assert!(p.app.world.get::<me_render::TrailRenderer2D>(p.entity).is_some());
    assert_eq!(p.history(), (history.0 + 1, 0));
    assert_eq!(p.search("Trail Renderer 2D"), None);
    p.tap(KeyCode::Enter);
    assert_eq!(p.state.open_menu, OpenMenu::AddComponent);
    p.key(KeyCode::KeyA, ModifiersState::CONTROL, None);
    p.key(KeyCode::KeyL, ModifiersState::empty(), Some("renderer line 2d"));
    assert_eq!(crate::component_search::focused(&p.state, &p.app).as_deref(), Some("InspAddLineRenderer2D"));
    p.click("InspAddLineRenderer2D");
    assert!(p.app.world.get::<me_render::LineRenderer2D>(p.entity).is_some());
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.undo();
    p.undo();
    assert!(p.app.world.get::<me_render::TrailRenderer2D>(p.entity).is_none());
    assert!(p.app.world.get::<me_render::LineRenderer2D>(p.entity).is_none());
    assert_eq!(p.search("找不到的组件"), None);
    p.tap(KeyCode::Enter);
    p.tap(KeyCode::Escape);
    assert_eq!(p.history(), (history.0, 2));
}

#[test]
fn component_search_scroll_and_escape_do_not_scroll_inspector() {
    let mut p = Probe::empty(320.0);
    let first = p.search("2d").unwrap();
    let tree = p.tree();
    let scroll = p.state.insp_scroll;
    p.input.cursor_px = center(rect(&tree, "ActivePopoverMenu"));
    p.input.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, -4.0), Some(&tree), &mut p.state, &mut p.app);
    assert_eq!(p.state.insp_scroll, scroll);
    let selected = crate::component_search::focused(&p.state, &p.app).unwrap();
    assert_ne!(first, selected);
    assert!(crate::workspace::find_rect(&p.tree(), &selected).is_some());
    p.tap(KeyCode::End);
    let last = crate::component_search::focused(&p.state, &p.app).unwrap();
    assert!(crate::workspace::find_rect(&p.tree(), &last).is_some());
    p.tap(KeyCode::Home);
    assert_eq!(crate::component_search::focused(&p.state, &p.app), Some(first));
    p.tap(KeyCode::Escape);
    assert!(!p.state.scene_dirty);
}

#[test]
fn locked_add_duplicate_guard_and_light_type_undo() {
    let mut p = Probe::empty(320.0);
    let other = p.object("Other");
    let history = p.history();
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    assert_eq!(p.search("spot light").as_deref(), Some("AddComp_SpotLight"));
    p.tap(KeyCode::Enter);
    let spot = SpotLight { intensity: 8.25, range: 22.0, color: [0.2, 0.4, 0.6], ..Default::default() };
    *p.app.world.get_mut::<SpotLight>(p.entity).unwrap() = spot;
    assert!(p.app.world.get::<SpotLight>(other).is_none());
    p.command("AddComp_SpotLight");
    p.command("AddComp_Light");
    assert_eq!(p.app.world.get::<SpotLight>(p.entity), Some(&spot));
    assert!(p.app.world.get::<PointLight>(p.entity).is_none());
    assert_eq!(p.history(), (history.0 + 1, 0));
    p.menu("SpotLightType", "LightType_Point");
    assert!(p.app.world.get::<SpotLight>(p.entity).is_none());
    let point = PointLight { color: spot.color, intensity: spot.intensity, range: spot.range };
    assert_eq!(p.app.world.get::<PointLight>(p.entity), Some(&point));
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.undo();
    assert_eq!(p.app.world.get::<SpotLight>(p.entity), Some(&spot));
    p.redo();
    p.menu("PointLightType", "LightType_Directional");
    assert_eq!(p.app.world.get::<DirectionalLight>(p.entity).unwrap().color, spot.color);
    p.menu("CompMenu_DirLight", "CompCtx_Remove");
    assert!(p.app.world.get::<DirectionalLight>(p.entity).is_none());
    p.undo();
    assert_eq!(p.app.world.get::<DirectionalLight>(p.entity).unwrap().intensity, spot.intensity);
    p.state.open_menu = OpenMenu::Component;
    p.command("AddComp_Camera");
    assert!(p.app.world.get::<Camera3D>(other).is_some());
    assert!(p.app.world.get::<Camera3D>(p.entity).is_none());
}

#[test]
fn mesh_sections_copy_reset_paste_and_remove_in_isolation() {
    let mut p = Probe::new(320.0, "HeroSphere", None);
    let other = p.object("Other");
    let source = MeshRenderer { mesh_id: 2, metallic: 0.72, receive_shadows: false, enabled: false, ..p.mesh() };
    let target = MeshRenderer { mesh_id: 1, metallic: 0.12, base_color: [0.2; 4], ..Default::default() };
    p.app.world.entity_mut(p.entity).insert(source);
    p.app.world.entity_mut(other).insert(target);
    let history = p.history();
    p.menu("CompMenu_Material", "CompCtx_Copy");
    assert!(!p.state.scene_dirty);
    p.state.select_entity(Some(other), &p.app);
    p.state.context_comp = Some(CompKind::MeshRenderer);
    p.command("CompCtx_Paste");
    assert_eq!(p.mesh(), target);
    assert_eq!(p.history(), history);
    p.menu("CompMenu_Material", "CompCtx_Paste");
    let material = MeshRenderer { mesh_id: 1, enabled: true, receive_shadows: true, ..source };
    assert_eq!(p.mesh(), material);
    p.menu("CompMenu_Material", "CompCtx_Paste");
    assert_eq!(p.history(), (history.0 + 1, 0));
    p.state.select_entity(Some(p.entity), &p.app);
    p.menu("CompMenu_MeshRenderer", "CompCtx_Copy");
    p.state.select_entity(Some(other), &p.app);
    p.menu("CompMenu_MeshRenderer", "CompCtx_Paste");
    assert_eq!(p.mesh(), MeshRenderer { mesh_id: 1, ..source });
    p.menu("CompMenu_MeshRenderer", "CompCtx_Reset");
    assert_eq!(p.mesh(), material);
    p.menu("CompMenu_MeshFilter", "CompCtx_Reset");
    assert_eq!(p.mesh(), MeshRenderer { mesh_id: 0, ..material });
    p.undo();
    p.menu("CompMenu_MeshRenderer", "CompCtx_Remove");
    assert!(p.app.world.get::<MeshRenderer>(other).is_none());
    p.undo();
    assert_eq!(p.mesh(), material);
}

#[test]
fn timeline_auto_key_and_paste_as_new_are_atomic() {
    use me_anim::TimelinePlayer;
    let mut p = Probe::empty(320.0);
    let other = p.object("Other");
    let history = p.history();
    p.state.tools.tl_auto_key = true;
    p.click("Scrub_Pos_X");
    p.replace_number("6.25");
    p.tap(KeyCode::Enter);
    let tl = p.app.world.get::<TimelinePlayer>(p.entity).unwrap().clone();
    assert_eq!(tl.translation_keys[0].1.x, 6.25);
    assert_eq!(p.history(), (history.0 + 1, 0));
    p.undo();
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    assert!(p.app.world.get::<TimelinePlayer>(p.entity).is_none());
    p.redo();
    assert_eq!(p.app.world.get::<TimelinePlayer>(p.entity), Some(&tl));
    p.menu("CompMenu_Timeline", "CompCtx_Copy");
    p.state.select_entity(Some(other), &p.app);
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    assert_eq!(p.app.world.get::<TimelinePlayer>(other), Some(&tl));
    p.command("CompCtx_PasteNew");
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.undo();
    assert!(p.app.world.get::<TimelinePlayer>(other).is_none());
}

#[test]
fn camera_dependencies_and_empty_stack_removal_are_reversible() {
    use me_render::{CameraProjection, CameraStack2D, CameraTargetTexture};
    let mut p = Probe::empty(320.0);
    let camera = Camera3D { active: true, projection: CameraProjection::Orthographic, ..Default::default() };
    let stack = CameraStack2D::default();
    p.app.world.entity_mut(p.entity).insert((camera, stack.clone(), CameraTargetTexture::default()));
    let history = p.history();
    p.state.context_comp = Some(CompKind::Camera);
    p.command("CompCtx_Remove");
    assert_eq!(p.history(), history);
    p.app.world.entity_mut(p.entity).remove::<CameraTargetTexture>();
    p.state.locked_entities.insert(p.entity.to_bits());
    p.command("CompCtx_Remove");
    p.command("AddComp_Animator");
    assert_eq!(p.history(), history);
    assert!(p.app.world.get::<me_anim::AnimatorController>(p.entity).is_none());
    p.state.locked_entities.remove(&p.entity.to_bits());
    p.menu("CompMenu_Camera", "CompCtx_Remove");
    assert!(p.app.world.get::<Camera3D>(p.entity).is_none());
    assert!(p.app.world.get::<CameraStack2D>(p.entity).is_none());
    assert_eq!(p.history(), (history.0 + 1, 0));
    p.undo();
    assert_eq!(p.app.world.get::<Camera3D>(p.entity), Some(&camera));
    assert_eq!(p.app.world.get::<CameraStack2D>(p.entity), Some(&stack));
}

#[test]
fn animator_camera_and_light_paste_survive_scene_reload() {
    use me_anim::AnimatorController;
    let mut p = Probe::empty(320.0);
    let source = p.object("Copy Source");
    let camera = Camera3D { active: false, fov_y_degrees: 73.5, ..Default::default() };
    let mut animator = AnimatorController::default();
    animator.controller_name = "Test Graph".into();
    let light = SpotLight { intensity: 7.875, ..Default::default() };
    let timeline = me_anim::TimelinePlayer { duration: 9.5, translation_keys: vec![(1.25, me_base::Vec3::X)], ..Default::default() };
    p.app.world.entity_mut(source).insert((camera, animator.clone(), light, timeline.clone()));
    for header in ["CompMenu_Camera", "CompMenu_Animator", "CompMenu_SpotLight", "CompMenu_Timeline"] {
        p.state.select_entity(Some(source), &p.app);
        p.menu(header, "CompCtx_Copy");
        p.state.select_entity(Some(p.entity), &p.app);
        p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    }
    assert_eq!(p.app.world.get::<AnimatorController>(p.entity), Some(&animator));
    assert_eq!(p.app.world.get::<me_anim::TimelinePlayer>(p.entity), Some(&timeline));
    p.save_reload("Edit Target");
    assert_eq!(p.app.world.get::<Camera3D>(p.entity), Some(&camera));
    assert_eq!(p.app.world.get::<AnimatorController>(p.entity), Some(&animator));
    assert_eq!(p.app.world.get::<me_anim::TimelinePlayer>(p.entity), Some(&timeline));
    assert_eq!(p.app.world.get::<SpotLight>(p.entity), Some(&light));
}

#[test]
fn locked_transform_owns_numeric_drag_reset_and_paste() {
    let mut p = Probe::new(320.0, "HeroSphere", None);
    let other = p.app.world.spawn((LocalTransform::IDENTITY, me_scene::SceneName("Other".into()))).id();
    p.app.world.get_mut::<LocalTransform>(p.entity).unwrap().scale = [2.0, 3.0, -4.0];
    let before = p.transform(p.entity);
    let history = p.history();
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    assert_eq!(p.state.inspected_entity(), Some(p.entity));
    p.click("CompMenu_Transform");
    p.click("CompCtx_Copy");
    assert_eq!(p.history(), history);
    assert!(!p.state.scene_dirty);
    p.click("InspUniformScaleBtn");
    p.click("Scrub_Scale_X");
    p.replace_number("-4");
    p.tap(KeyCode::Enter);
    assert_eq!(p.transform(p.entity).scale, [-4.0, -6.0, 8.0]);
    let start = p.press("Scrub_Scale_Y");
    p.drag(start, 50.0);
    p.drag(start, 150.0);
    p.release();
    assert_eq!(p.transform(p.entity).scale, [-2.0, -3.0, 4.0]);
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.click("CompMenu_Transform");
    p.click("CompCtx_ResetScale");
    assert_eq!(p.transform(p.entity), LocalTransform { scale: [1.0; 3], ..before });
    p.click("CompMenu_Transform");
    p.click("CompCtx_Paste");
    assert_eq!(p.transform(p.entity), before);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.transform(p.entity).scale, [1.0; 3]);
    p.state.redo(&mut p.app).unwrap();
    assert_eq!(p.transform(p.entity), before);
    assert_eq!(p.transform(other), LocalTransform::IDENTITY);
}

#[test]
fn transform_interrupted_scrub_does_not_leak_preview() {
    let mut p = Probe::new(200.0, "HeroSphere", None);
    let other = p.app.world.spawn(LocalTransform::IDENTITY).id();
    let before = p.transform(p.entity);
    let history = p.history();
    for cancel in 0..5 {
        let start = p.press("Scrub_Pos_X");
        p.drag(start, 50.0);
        assert_ne!(p.transform(p.entity), before);
        match cancel {
            0 => p.tap(KeyCode::Escape),
            1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
            2 => p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None),
            3 => p.drag(start, 0.0),
            _ => p.state.select_entity(Some(other), &p.app),
        }
        p.release();
        if cancel == 3 { p.tap(KeyCode::Escape); }
        assert_eq!(p.transform(p.entity), before, "cancel {cancel}");
        assert_eq!(p.transform(other), LocalTransform::IDENTITY);
        assert_eq!(p.history(), history);
        assert!(!p.state.scene_dirty);
    }
}

#[test]
fn linked_scale_handles_zero_and_extreme_ratios() {
    use crate::inspector_actions::scaled_axes;
    assert_eq!(scaled_axes([0.0, 1.0, -2.0], 0, 2.0, true), [2.0, 1.0, -2.0]);
    assert_eq!(scaled_axes([0.0; 3], 1, 2.0, true), [2.0; 3]);
    assert_eq!(scaled_axes([1.0; 3], 2, -2.0, false), [1.0, 1.0, -2.0]);
    let extreme = [f32::MIN_POSITIVE, f32::MAX, 1.0];
    assert_eq!(scaled_axes(extreme, 0, 2.0, true), extreme);
}

#[test]
fn precise_fields_support_keyboard_invalid_drafts_and_tab() {
    for width in [200.0, 320.0, 440.0] {
        let mut p = Probe::empty(width);
        let before = MeshRenderer { metallic: 0.12345678, ..Default::default() };
        p.app.world.entity_mut(p.entity).insert(before);
        let history = p.history();
        p.click("Slider_Metallic_Val");
        assert_eq!(p.state.numeric_draft, before.metallic.to_string());
        p.tap(KeyCode::Enter);
        assert_eq!(p.history(), history);
        p.click("Slider_Metallic_Val");
        p.key(KeyCode::Digit1, ModifiersState::empty(), Some("0.123"));
        p.tap(KeyCode::Tab);
        assert_eq!(p.mesh().metallic, 0.123);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Slider_Roughness_Val"));
        p.replace_number("1e400");
        p.tap(KeyCode::Tab);
        p.tap(KeyCode::Enter);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Slider_Roughness_Val"));
        assert_eq!(node(&p.tree(), "Slider_Roughness_Val").style.border_color, pk::ERR);
        assert_eq!(p.mesh().roughness, before.roughness);
        assert_eq!(p.history(), (history.0 + 1, 0));
        p.replace_number("0.6789123");
        p.key(KeyCode::Tab, ModifiersState::SHIFT, None);
        assert_eq!(p.mesh().roughness, 0.6789123);
        assert_eq!(p.state.numeric_field.as_deref(), Some("Slider_Metallic_Val"));
        p.tap(KeyCode::Escape);
        p.click("Scrub_UvTile_X");
        p.replace_number("-2.125");
        p.tap(KeyCode::Tab);
        assert_eq!(p.state.numeric_field.as_deref(), Some("UvTile_Y"));
        assert_eq!(p.mesh().uv_tiling, [-2.125, 1.0]);
        p.replace_number("-");
        p.tap(KeyCode::Enter);
        assert_eq!(node(&p.tree(), "Scrub_UvTile_Y").style.border_color, pk::ERR);
        p.tap(KeyCode::Escape);
        assert_eq!(p.history(), (history.0 + 3, 0));
        for _ in 0..3 { p.undo(); }
        assert_eq!(p.mesh(), before);
    }
}

#[test]
fn material_drag_color_and_uv_preview_are_single_history_steps() {
    let mut p = Probe::empty(320.0);
    let before = MeshRenderer::default();
    p.app.world.entity_mut(p.entity).insert(before);
    let h = p.history().0;
    let start = p.press("Slider_Metallic");
    p.drag(start, 10.0);
    p.drag(start, 30.0);
    assert_ne!(p.mesh(), before);
    assert!(!p.state.scene_dirty);
    assert_eq!(p.history().0, h);
    p.release();
    let edited = p.mesh();
    assert!(edited.metallic > 0.5);
    assert_eq!(p.history().0, h + 1);
    p.undo();
    assert_eq!(p.mesh(), before);
    p.redo();
    let start = p.press("Scrub_UvOff_X");
    p.drag(start, -15.0);
    p.drag(start, -75.0);
    assert_eq!(p.mesh().uv_offset, [-0.75, 0.0]);
    p.release();
    assert_eq!(p.history().0, h + 2);
    let uv = p.mesh();
    p.click("OpenColor_Base");
    let start = p.press("Slider_ColorR");
    p.drag(start, -12.0);
    p.drag(start, -30.0);
    assert_ne!(p.mesh().base_color, uv.base_color);
    p.release();
    assert_eq!(p.history().0, h + 3);
    p.undo();
    assert_eq!(p.mesh(), uv);
    p.undo();
    assert_eq!(p.mesh(), edited);
}

#[test]
fn component_drag_cancellation_restores_owner_and_protects_history() {
    for id in ["Scrub_UvOff_X", "Slider_Roughness", "Slider_ColorB"] {
        let mut p = Probe::empty(320.0);
        let other = p.object("Unrelated");
        p.app.world.entity_mut(other).insert(MeshRenderer::default());
        p.app.world.entity_mut(p.entity).insert(MeshRenderer::default());
        p.command("MatDoubleSidedToggle");
        let history = p.history();
        let before = p.mesh();
        p.state.scene_dirty = false;
        for cancel in 0..5 {
            if id == "Slider_ColorB" && p.state.open_menu != OpenMenu::ColorPicker { p.click("OpenColor_Base"); }
            let start = p.press(id);
            p.drag(start, 40.0);
            assert_ne!(p.mesh(), before);
            match cancel {
                0 => p.tap(KeyCode::Escape),
                1 => p.input.handle_window_focus_lost(&mut p.state, &mut p.app),
                2 => p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None),
                3 if id.starts_with("Scrub_") => p.drag(start, 0.0),
                3 => p.key(KeyCode::KeyY, ModifiersState::CONTROL, None),
                _ => { p.state.select_entity(Some(other), &p.app); p.drag(start, -30.0); }
            }
            p.release();
            if cancel == 3 && id.starts_with("Scrub_") { p.tap(KeyCode::Escape); }
            assert_eq!(p.app.world.get::<MeshRenderer>(p.entity), Some(&before), "{id} {cancel}");
            assert_eq!(p.app.world.get::<MeshRenderer>(other), Some(&MeshRenderer::default()));
            assert_eq!(p.history(), history);
            assert!(!p.state.scene_dirty);
        }
    }
}

#[test]
fn spot_angle_shadow_bias_and_rgb_are_exact_and_reversible() {
    let mut p = Probe::empty(320.0);
    let before = SpotLight::default();
    p.app.world.entity_mut(p.entity).insert(before);
    let h = p.history().0;
    p.click("Slider_SpotShadowBias_Val");
    assert_eq!(p.state.numeric_draft, "0.002");
    p.replace_number("2.75e-4");
    p.tap(KeyCode::Enter);
    let biased = *p.app.world.get::<SpotLight>(p.entity).unwrap();
    assert_eq!(biased.shadow_bias, 0.000275);
    let start = p.press("Slider_SpotInnerAngle");
    p.drag(start, 55.0);
    p.drag(start, -10.0);
    p.release();
    let angled = *p.app.world.get::<SpotLight>(p.entity).unwrap();
    assert!(angled.inner_angle_deg <= angled.outer_angle_deg);
    assert_eq!(angled.outer_angle_deg, before.outer_angle_deg.max(angled.inner_angle_deg));
    assert_eq!(p.history().0, h + 2);
    p.click("OpenColor_Spot");
    assert!(crate::workspace::find_rect(&p.tree(), "Slider_ColorA").is_none());
    p.click("Slider_ColorR");
    assert_ne!(p.app.world.get::<SpotLight>(p.entity).unwrap().color, before.color);
    p.undo();
    assert_eq!(p.app.world.get::<SpotLight>(p.entity), Some(&angled));
    p.undo();
    assert_eq!(p.app.world.get::<SpotLight>(p.entity), Some(&biased));
    p.undo();
    assert_eq!(p.app.world.get::<SpotLight>(p.entity), Some(&before));
}

#[test]
fn timeline_scrub_and_duration_restore_the_full_pose() {
    use me_anim::{CurveInterpMode, TimelinePlayer};
    use me_base::{Quat, Vec3};
    let mut p = Probe::empty(320.0);
    let timeline = TimelinePlayer {
        duration: 4.0, curve_mode: CurveInterpMode::Linear,
        translation_keys: vec![(0.0, Vec3::ZERO), (4.0, Vec3::splat(8.0))],
        rotation_keys: vec![(0.0, Quat::IDENTITY), (4.0, Quat::from_rotation_y(1.0))],
        scale_keys: vec![(0.0, Vec3::ONE), (4.0, Vec3::splat(3.0))],
        ..Default::default()
    };
    p.app.world.entity_mut(p.entity).insert(timeline.clone());
    let h = p.history().0;
    let start = p.press("Slider_TlTime");
    p.drag(start, 20.0);
    assert_ne!(p.transform(p.entity), LocalTransform::IDENTITY);
    p.tap(KeyCode::Escape);
    p.release();
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    assert_eq!(p.app.world.get::<TimelinePlayer>(p.entity), Some(&timeline));
    p.click("Slider_TlTime_Val");
    p.replace_number("2");
    p.tap(KeyCode::Enter);
    let pose = p.transform(p.entity);
    assert_eq!(pose.translation, [4.0; 3]);
    assert_ne!(pose.rotation, LocalTransform::IDENTITY.rotation);
    assert_eq!(pose.scale, [2.0; 3]);
    p.click("Slider_TlDur_Val");
    p.replace_number("1.5");
    p.tap(KeyCode::Enter);
    assert_eq!(p.app.world.get::<TimelinePlayer>(p.entity).unwrap().time, 1.5);
    assert_ne!(p.transform(p.entity), pose);
    assert_eq!(p.history().0, h + 2);
    p.undo();
    assert_eq!(p.transform(p.entity), pose);
    p.undo();
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    assert_eq!(p.app.world.get::<TimelinePlayer>(p.entity), Some(&timeline));
    p.redo();
    assert_eq!(p.transform(p.entity), pose);
}

fn fixture_id() -> String {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("{}-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(), NEXT.fetch_add(1, Ordering::Relaxed))
}

struct Project(std::path::PathBuf);

impl Drop for Project {
    fn drop(&mut self) { std::fs::remove_dir_all(&self.0).unwrap(); }
}

impl Probe {
    fn cache_layer(&mut self, path: String, layer: u32, map: MaterialMap) {
        let textures = &mut self.state.project_textures;
        textures.attach(&self.state.project_root, None);
        let reference = me_scene::TextureReference { path, guid: None };
        assert_eq!(textures.load_with(&reference, map, |_, _| Ok(layer)).unwrap(), layer);
    }

    fn project(&mut self) -> Project {
        let nonce = fixture_id();
        let project = Project(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/inspector-{}-{nonce}", std::process::id())));
        std::fs::create_dir_all(project.0.join("assets")).unwrap();
        self.state.project_root = project.0.clone();
        self.state.assets_root = project.0.join("assets");
        self.state.current_dir = self.state.assets_root.clone();
        self.state.refresh_assets();
        project
    }
}

#[test]
fn material_asset_preserves_precision_protects_existing_pairs_and_undo() {
    use me_asset::{AssetMeta, ImporterKind};
    use std::fs;
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let dir = project.0.join("assets/Materials");
    fs::create_dir(&dir).unwrap();
    let reserved = dir.join("_CON.mat.ron");
    fs::write(AssetMeta::sidecar_path(&reserved), "orphan").unwrap();
    let material = MeshRenderer {
        base_color: [0.12345678, 0.05, 0.375, 0.0], roughness: 0.4567891, metallic: 0.8765432,
        emissive: [0.125, 1.5, 2.0], normal_scale: 1.3333334, shading_model: 3, alpha_cutoff: 0.413579,
        uv_tiling: [-1.3333334, 0.0], uv_offset: [-1.875, 2.55], transparent: true, double_sided: true, ..Default::default()
    };
    p.app.world.entity_mut(p.entity).insert((me_scene::SceneName("CON".into()), material));
    let other = p.object("Other");
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    let h = p.history();
    p.click("SaveMatAssetBtn");
    let first = p.state.selected_asset.clone().unwrap();
    assert_eq!(first, dir.join("_CON 2.mat.ron"));
    assert!(!reserved.exists());
    assert_eq!(fs::read_to_string(AssetMeta::sidecar_path(&reserved)).unwrap(), "orphan");
    let read = |path: &Path| AssetMeta::read(path, "unused", ImporterKind::Raw).unwrap();
    let original = fs::read(&first).unwrap();
    let meta = read(&first);
    assert_eq!(meta.importer, ImporterKind::Material);
    p.click("SaveMatAssetBtn");
    let second = p.state.selected_asset.clone().unwrap();
    assert_eq!(second, dir.join("_CON 3.mat.ron"));
    assert_ne!(meta.guid, read(&second).guid);
    assert_eq!(fs::read(&first).unwrap(), original);
    assert_eq!(read(&first).guid, meta.guid);
    assert_eq!(p.history(), h);
    let before = MeshRenderer { mesh_id: 3, enabled: false, receive_shadows: false, albedo_tex: 9, normal_tex: 2, orm_tex: 4, ..Default::default() };
    p.app.world.entity_mut(p.entity).insert(before);
    p.state.open_asset(&first, &mut p.app, None);
    let expected = MeshRenderer { mesh_id: 3, enabled: false, receive_shadows: false, ..material };
    assert_eq!(p.mesh(), expected);
    assert_eq!(p.history(), (h.0 + 1, 0));
    p.state.open_asset(&first, &mut p.app, None);
    assert_eq!(p.history(), (h.0 + 1, 0));
    p.undo();
    assert_eq!(p.mesh(), before);
    p.redo();
    assert_eq!(p.mesh(), expected);
    p.state.create_asset_file("material");
    let legacy = p.state.selected_asset.clone().unwrap();
    assert_eq!(read(&legacy).importer, ImporterKind::Material);
    p.state.open_asset(&legacy, &mut p.app, None);
    assert_eq!(p.mesh().uv_tiling, [1.0; 2]);
    assert_eq!(p.mesh().normal_scale, 1.0);
    assert_eq!(p.mesh().roughness, 0.45);
    p.undo();
    assert_eq!(p.mesh(), expected);
    p.app.world.entity_mut(p.entity).insert(me_scene::SceneName("../escaped:me".into()));
    p.click("SaveMatAssetBtn");
    let safe = p.state.selected_asset.clone().unwrap();
    assert_eq!(safe.parent(), Some(dir.as_path()));
    assert!(!safe.file_name().unwrap().to_str().unwrap().contains(':'));
    p.app.world.get_mut::<MeshRenderer>(p.entity).unwrap().roughness = f32::NAN;
    let count = fs::read_dir(&dir).unwrap().count();
    p.click("SaveMatAssetBtn");
    assert_eq!(fs::read_dir(dir).unwrap().count(), count);
    assert!(p.app.world.get::<MeshRenderer>(other).is_none());
}

#[test]
fn material_textures_resolve_distinct_paths_and_guid_before_applying() {
    use me_asset::{AssetMeta, ImporterKind};
    use std::fs;
    let mut p = Probe::empty(320.0);
    let project = p.project();
    p.app.world.entity_mut(p.entity).insert(MeshRenderer::default());
    let mut paths = Vec::new();
    for (folder, id, normal) in [("A", 10, false), ("B", 11, false), ("N", 12, true)] {
        let path = project.0.join(format!("assets/{folder}/tile.png"));
        fs::create_dir(path.parent().unwrap()).unwrap();
        image::RgbaImage::new(1, 1).save(&path).unwrap();
        let key = p.state.rel_path(&path);
        AssetMeta::for_path(&key, if normal { ImporterKind::TextureNormal } else { ImporterKind::TextureColor }).write(&path).unwrap();
        p.cache_layer(key, id, if normal { MaterialMap::Normal } else { MaterialMap::Base });
        paths.push(path);
    }
    p.state.refresh_assets();
    for (path, prefix) in paths.iter().zip(["PickAlbTex", "PickAlbTex", "PickNormTex"]) {
        let idx = p.state.asset_index.iter().position(|e| e.path == *path).unwrap();
        p.command(&format!("{prefix}_Asset_{idx}"));
    }
    assert_eq!((p.mesh().albedo_tex, p.mesh().normal_tex), (11, 12));
    p.undo();
    p.undo();
    assert_eq!((p.mesh().albedo_tex, p.mesh().normal_tex), (10, 0));
    p.redo();
    p.redo();
    p.click("SaveMatAssetBtn");
    let mat = p.state.selected_asset.clone().unwrap();
    let saved = fs::read_to_string(&mat).unwrap();
    assert!(saved.contains("assets/B/tile.png") && saved.contains("assets/N/tile.png"));
    let renamed = paths[1].with_file_name("renamed.png");
    fs::rename(&paths[1], &renamed).unwrap();
    fs::rename(AssetMeta::sidecar_path(&paths[1]), AssetMeta::sidecar_path(&renamed)).unwrap();
    p.state.project_textures = Default::default();
    p.cache_layer(p.state.rel_path(&renamed), 2, MaterialMap::Base);
    p.cache_layer(p.state.rel_path(&paths[2]), 4, MaterialMap::Normal);
    p.state.refresh_assets();
    let before = MeshRenderer { metallic: 0.975, ..Default::default() };
    p.app.world.entity_mut(p.entity).insert(before);
    let h = p.history();
    p.state.open_asset(&mat, &mut p.app, None);
    assert_eq!(p.mesh(), MeshRenderer { albedo_tex: 2, normal_tex: 4, ..Default::default() });
    p.undo();
    assert_eq!(p.mesh(), before);
    fs::remove_file(&paths[2]).unwrap();
    p.state.refresh_assets();
    p.state.open_asset(&mat, &mut p.app, None);
    assert_eq!(p.mesh(), before);
    assert_eq!(p.history(), (h.0, 1));
}

#[test]
fn header_camera_and_renderer_commands_remain_on_locked_inspector() {
    use me_scene::{SceneActive, SceneLayer, SceneStatic, SceneTag};
    let mut p = Probe::empty(320.0);
    let original = Camera3D { active: false, ..Default::default() };
    let mesh = MeshRenderer::default();
    p.app.world.entity_mut(p.entity).insert((original, mesh));
    let other = p.object("Other");
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    let h = p.history();
    p.click("InspActiveToggle");
    p.click("InspStaticToggle");
    p.menu("InspTagPick", "SetTag_2");
    p.menu("InspLayerPick", "SetLayer_4");
    assert!(!p.app.world.get::<SceneActive>(p.entity).unwrap().0);
    assert!(p.app.world.get::<SceneStatic>(p.entity).unwrap().0);
    assert_eq!(p.app.world.get::<SceneTag>(p.entity).unwrap().0, "Player");
    assert_eq!(p.app.world.get::<SceneLayer>(p.entity).unwrap().0, 5);
    assert!(p.app.world.get::<SceneTag>(other).is_none());
    assert_eq!(p.history().0, h.0 + 4);
    for _ in 0..4 { p.undo(); }
    assert!(p.app.world.get::<SceneTag>(p.entity).is_none() && p.app.world.get::<SceneLayer>(p.entity).is_none());
    assert!(p.app.world.get::<SceneStatic>(p.entity).is_none() && p.app.world.get::<SceneActive>(p.entity).is_none());
    p.click("CamActiveToggle");
    for (id, text) in [("Slider_CamNear_Val", "0.03125"), ("Slider_CamFar_Val", "1250.5"), ("Slider_CamFov_Val", "67.25")] {
        p.click(id);
        p.replace_number(text);
        p.tap(KeyCode::Enter);
    }
    let edited = Camera3D { active: true, near: 0.03125, far: 1250.5, fov_y_degrees: 67.25, ..original };
    assert_eq!(p.app.world.get::<Camera3D>(p.entity), Some(&edited));
    p.command("MatMesh_3");
    p.menu("CycleShaderBtn", "Shader_3");
    p.click("MatTransparentToggle");
    p.click("MatDoubleSidedToggle");
    assert_eq!(p.mesh(), MeshRenderer { mesh_id: 3, shading_model: 3, transparent: true, double_sided: true, ..mesh });
    assert_eq!(p.history(), (h.0 + 8, 0));
    for _ in 0..8 { p.undo(); }
    assert_eq!(p.mesh(), mesh);
    assert_eq!(p.app.world.get::<Camera3D>(p.entity), Some(&original));
}

#[test]
fn linked_prefab_material_drag_records_only_the_committed_override() {
    use me_scene::PrefabInstanceNode;
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let text = r#"(
        schema_version: 25, name: "Metal", entities: [(
            stable_id: 1, name: "Metal", tag: "", translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            mesh: Some((mesh_id: 1, base_color: (0.9, 0.9, 0.9, 1.0), metallic: 0.1, roughness: 0.4, emissive: (0.0, 0.0, 0.0), shading_model: 0)),
        )],
    )"#;
    let asset = me_asset::create_prefab_asset(&project.0, "assets/Metal.prefab.ron", text.as_bytes()).unwrap();
    p.state.open_asset(&asset.path, &mut p.app, None);
    p.entity = p.state.selected.unwrap();
    let overrides = |p: &Probe| p.app.world.get::<PrefabInstanceNode>(p.entity).unwrap().overridden_fields.clone();
    let before = p.mesh();
    let h = p.history();
    for cancel in [true, false] {
        let start = p.press("Slider_Metallic");
        p.drag(start, 15.0);
        assert_ne!(p.mesh().metallic, before.metallic);
        assert!(overrides(&p).is_empty());
        assert_eq!(p.history(), h);
        if cancel { p.tap(KeyCode::Escape); }
        p.release();
        if cancel { assert_eq!(p.mesh(), before); }
    }
    assert_eq!(p.history(), (h.0 + 1, 0));
    let fields = overrides(&p);
    assert_eq!(fields.len(), 1);
    assert!(fields.iter().next().unwrap().contains("metallic"), "{fields:?}");
    p.undo();
    assert_eq!(p.mesh(), before);
    assert!(overrides(&p).is_empty());
    p.redo();
    assert_eq!(overrides(&p), fields);
    assert_eq!(std::fs::read_to_string(asset.path).unwrap(), text);
}

#[test]
fn project_picker_finds_mesh_and_texture_beyond_the_first_page() {
    let mut p = Probe::empty(200.0);
    let project = p.project();
    p.app.world.entity_mut(p.entity).insert(MeshRenderer::default());
    for n in 0..24 {
        let dir = project.0.join(format!("assets/目录{n:02}"));
        std::fs::create_dir(&dir).unwrap();
        image::RgbaImage::new(1, 1).save(dir.join("wall.png")).unwrap();
    }
    p.state.refresh_assets();
    let index = p.state.asset_index.iter().position(|e| e.path.ends_with("目录23/wall.png")).unwrap();
    let key = p.state.rel_path(&p.state.asset_index[index].path);
    p.cache_layer(key.clone(), 22, MaterialMap::Base);
    p.cache_layer(key, 23, MaterialMap::Normal);
    p.click("AlbedoTexPickBtn");
    let tree = p.tree();
    assert!(crate::workspace::find_rect(&tree, &format!("PickAlbTex_Asset_{index}")).is_none());
    p.input.cursor_px = center(rect(&tree, "ActivePopoverMenu"));
    let scroll = p.state.insp_scroll;
    p.input.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, -6.0), Some(&tree), &mut p.state, &mut p.app);
    assert_eq!(p.state.insp_scroll, scroll);
    assert!(crate::workspace::find_rect(&p.tree(), "PickAlbTex_None").is_none());
    p.tap(KeyCode::End);
    assert_eq!(crate::component_search::focused(&p.state, &p.app), Some(format!("PickAlbTex_Asset_{index}")));
    p.tap(KeyCode::Enter);
    assert_eq!(p.mesh().albedo_tex, 22);
    p.click("NormalTexPickBtn");
    p.input.handle_ime_commit("目录23 wall", &mut p.state);
    assert_eq!(crate::component_search::focused(&p.state, &p.app), Some(format!("PickNormTex_Asset_{index}")));
    p.tap(KeyCode::Enter);
    assert_eq!(p.mesh().normal_tex, 23);
    p.click("InspMeshField");
    p.input.handle_ime_commit("capsule", &mut p.state);
    p.tap(KeyCode::Enter);
    assert_eq!(p.mesh().mesh_id, 3);
    p.undo();
    p.undo();
    p.undo();
    assert_eq!(p.mesh(), MeshRenderer::default());
}

#[test]
fn precise_numbers_use_authoring_limits_and_keep_clip_planes_ordered() {
    let mut p = Probe::empty(320.0);
    let camera = Camera3D { active: false, ..Default::default() };
    p.app.world.entity_mut(p.entity).insert((camera, SpotLight::default(), me_anim::TimelinePlayer::default()));
    let h = p.history().0;
    for (id, text) in [("Slider_CamFar_Val", "5000.5"), ("Slider_CamNear_Val", "18"), ("Slider_CamFov_Val", "130"),
        ("Slider_SpotIntensity_Val", "2750"), ("Slider_SpotRange_Val", "300"), ("Slider_TlDur_Val", "125.25")] {
        p.click(id);
        p.replace_number(text);
        p.tap(KeyCode::Enter);
    }
    let edited = Camera3D { far: 5000.5, near: 18.0, fov_y_degrees: 130.0, ..camera };
    assert_eq!(p.app.world.get::<Camera3D>(p.entity), Some(&edited));
    let spot = p.app.world.get::<SpotLight>(p.entity).unwrap();
    assert_eq!((spot.intensity, spot.range), (2750.0, 300.0));
    assert_eq!(p.app.world.get::<me_anim::TimelinePlayer>(p.entity).unwrap().duration, 125.25);
    p.click("Slider_CamFar_Val");
    p.replace_number("1");
    p.tap(KeyCode::Enter);
    let cam = p.app.world.get::<Camera3D>(p.entity).unwrap();
    assert!(cam.far > cam.near && cam.near == 18.0);
    assert_eq!(p.history(), (h + 7, 0));
    for _ in 0..7 { p.undo(); }
    assert_eq!(p.app.world.get::<Camera3D>(p.entity), Some(&camera));
}

#[test]
fn animation_assets_and_timeline_toggles_use_inspected_owner_and_history() {
    use me_anim::{AnimatorController, TimelinePlayer};
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let other = p.object("Other");
    let target = p.entity;
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    let h = p.history().0;
    let timeline = TimelinePlayer { duration: 12.5, playing: false, looping: false, ..Default::default() };
    let tl_path = project.0.join("assets/Walk.timeline.ron");
    std::fs::write(&tl_path, ron::to_string(&timeline).unwrap()).unwrap();
    p.state.open_asset(&tl_path, &mut p.app, None);
    assert_eq!(p.app.world.get::<TimelinePlayer>(target), Some(&timeline));
    let current_history = p.history();
    p.click("TlPlayToggle");
    assert!(crate::legacy_animation::preview_clock(&p.state, target, &timeline).1);
    assert!(!crate::legacy_animation::preview_clock(&p.state, other, &timeline).1);
    assert_eq!(p.app.world.get::<TimelinePlayer>(target), Some(&timeline));
    assert_eq!(p.history(), current_history);
    p.click("TlLoopToggle");
    let live = p.app.world.get::<TimelinePlayer>(target).unwrap();
    assert!(!live.playing && live.looping);
    let animator = AnimatorController::default_locomotion();
    let graph = project.0.join("assets/Walk.controller.ron");
    std::fs::write(&graph, ron::to_string(&animator).unwrap()).unwrap();
    p.state.open_asset(&graph, &mut p.app, None);
    assert_eq!(p.app.world.get::<AnimatorController>(target), Some(&animator));
    assert!(p.app.world.get::<AnimatorController>(other).is_none() && p.app.world.get::<TimelinePlayer>(other).is_none());
    assert_eq!(p.history(), (h + 3, 0));
    for _ in 0..2 { p.undo(); }
    assert_eq!(p.app.world.get::<TimelinePlayer>(target), Some(&timeline));
    assert!(p.app.world.get::<AnimatorController>(target).is_none());
    p.undo();
    assert!(p.app.world.get::<TimelinePlayer>(target).is_none());
}

#[test]
fn material_picker_targets_the_inspector_and_copies_only_material_values() {
    use std::fs;
    let mut p = Probe::empty(200.0);
    let project = p.project();
    let before = MeshRenderer { mesh_id: 3, enabled: false, receive_shadows: false, albedo_tex: 15, ..Default::default() };
    p.app.world.entity_mut(p.entity).insert(before);
    let other = p.object("Other");
    p.app.world.entity_mut(other).insert(MeshRenderer::default());
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    p.click("MaterialPickBtn");
    assert!(crate::component_search::focused(&p.state, &p.app).is_none());
    p.tap(KeyCode::Escape);
    let target = project.0.join("assets/金属/Glass.mmat");
    fs::create_dir(target.parent().unwrap()).unwrap();
    fs::write(&target, r#"{"shader":"unlit","surface":"blend","base_color":[0.5,0.1,0.3,0.0],"emissive":[1,2,3],"emissive_strength":0,"metallic":0.45}"#).unwrap();
    fs::write(project.0.join("assets/Glass.mat.ron"), "(base_color:(1.0,0.1,0.4,1.0),metallic:0.1,roughness:0.5)").unwrap();
    fs::write(project.0.join("assets/Broken.physmat.ron"), "()").unwrap();
    p.state.refresh_assets();
    let h = p.history().0;
    p.click("MaterialPickBtn");
    let tree = p.tree();
    let field = rect(&tree, "MaterialPickBtn");
    let save = rect(&tree, "SaveMatAssetBtn");
    assert!(field.width >= 100.0 && field.x + field.width < save.x);
    assert_eq!(crate::component_search::entries(&p.state, &p.app).0.len(), 2);
    p.input.handle_ime_commit("金属 glass", &mut p.state);
    p.tap(KeyCode::Enter);
    let copied = p.mesh();
    assert_eq!(copied.base_color, [0.5, 0.1, 0.3, 0.0]);
    assert_eq!((copied.metallic, copied.shading_model, copied.emissive), (0.45, 2, [0.0; 3]));
    assert!(copied.transparent && copied.double_sided && !copied.enabled && !copied.receive_shadows);
    assert_eq!((copied.mesh_id, copied.albedo_tex), (3, 0));
    assert_eq!(p.history(), (h + 1, 0));
    assert_eq!(p.app.world.get::<MeshRenderer>(other), Some(&MeshRenderer::default()));
    p.undo();
    assert_eq!(p.mesh(), before);
    p.redo();
    p.click("MaterialPickBtn");
    p.input.handle_ime_commit("glass.mat.ron", &mut p.state);
    let item = crate::component_search::focused(&p.state, &p.app).unwrap();
    p.click(&item);
    assert_eq!(p.mesh().base_color, [1.0, 0.1, 0.4, 1.0]);
    p.undo();
    assert_eq!(p.mesh(), copied);
    p.click("MaterialPickBtn");
    p.state.refresh_assets();
    assert_eq!(p.state.open_menu, OpenMenu::None);
}

#[test]
fn legacy_material_resolves_all_four_maps_and_rejects_invalid_input_atomically() {
    use std::fs;
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let sample = project.0.join("assets/Sample");
    let path = sample.join("Materials/Test.mmat");
    let source = sample.join("Textures/Tile.png");
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbaImage::new(1, 1).save(&source).unwrap();
    let keys = ["base_color_texture", "normal_texture", "metallic_roughness_texture", "emissive_texture"];
    let mut json = serde_json::json!({"surface":"mask", "alpha_cutoff":0.37, "normal_scale":0.2, "shader":"toon", "emissive":[0.0,0.5,1.0], "emissive_strength":3.0});
    for (i, map) in MaterialMap::ALL.into_iter().enumerate() {
        json[keys[i]] = "Assets/Textures/Tile.png".into();
        p.cache_layer(p.state.rel_path(&source), 8 + i as u32, map);
    }
    fs::write(&path, json.to_string()).unwrap();
    p.state.refresh_assets();
    let before = MeshRenderer { base_color: [0.4, 0.6, 0.8, 0.0], ..Default::default() };
    p.app.world.entity_mut(p.entity).insert(before);
    let h = p.history();
    p.click("MaterialPickBtn");
    p.tap(KeyCode::Enter);
    let applied = p.mesh();
    assert_eq!(MaterialMap::ALL.map(|map| map.layer(&applied)), [8, 9, 10, 11]);
    assert_eq!((applied.base_color, applied.shading_model, applied.emissive), (before.base_color, 1, [0.0, 1.5, 3.0]));
    assert_eq!((applied.alpha_cutoff, applied.normal_scale, applied.transparent), (0.37, 0.2, false));
    for map in MaterialMap::ALL {
        p.click(map.button());
        p.click(&format!("{}_None", map.prefix()));
        assert_eq!(map.layer(&p.mesh()), 0);
        p.undo();
        assert_eq!(p.mesh(), applied);
    }
    p.undo();
    let unchanged = p.history();
    assert_eq!(unchanged, (h.0, 2));
    for invalid in [r#"{"emissive":[3.0e38,0,0],"emissive_strength":4}"#, r#"{"normal_texture":"Assets/Textures/Missing.png"}"#, r#"{"base_color_texture":"../Tile.png"}"#] {
        fs::write(&path, invalid).unwrap();
        p.state.open_asset(&path, &mut p.app, None);
        assert_eq!(p.mesh(), before);
        assert_eq!(p.history(), unchanged);
    }
    p.redo();
    assert_eq!(p.mesh(), applied);
    p.redo();
    assert_eq!(p.mesh().emissive_tex, 0);
}

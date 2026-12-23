//! Exercise the actual dock, pointer, keyboard and history paths.
use super::*;
use crate::state::{CompKind, OpenMenu};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SpotLight};

impl Probe {
    fn press(&mut self, name: &str) -> [f32; 2] {
        let tree = self.tree();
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
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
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

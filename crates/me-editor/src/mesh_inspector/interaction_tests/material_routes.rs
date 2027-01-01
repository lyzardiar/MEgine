use super::*;
use me_render::{ExtractedMeshDraw, ExtractedScene, ShadowCastingMode};

const HEIGHT: f32 = 1380.0;

fn spawn(ui: &mut Inspector, mesh: MeshRenderer) -> Entity {
    ui.app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, mesh)).id()
}

fn mesh(ui: &Inspector, entity: Entity) -> MeshRenderer {
    *ui.app.world.get::<MeshRenderer>(entity).unwrap()
}

fn draw(ui: &Inspector, entity: Entity) -> Option<ExtractedMeshDraw> {
    ui.app.world.resource::<ExtractedScene>().draws.iter().find(|draw| draw.entity == entity).cloned()
}

fn click(ui: &mut Inspector, tree: &UiTree, id: &str) {
    ui.click(tree, center(rect(tree, id)), id);
}

fn open(ui: &mut Inspector, id: &str, menu: OpenMenu) -> UiTree {
    let tree = ui.tree(HEIGHT);
    click(ui, &tree, id);
    assert_eq!(ui.state.open_menu, menu);
    ui.tree(HEIGHT)
}

#[test]
fn audit_route_material_renderer_flags_and_four_shadow_choices() {
    let mut ui = Inspector::new();
    let original = MeshRenderer { metallic: 0.42, uv_tiling: [2.0, 3.0], ..Default::default() };
    let owner = spawn(&mut ui, original);
    ui.select(owner);
    let history = ui.history();
    let tree = ui.tree(HEIGHT);
    click(&mut ui, &tree, "MrEnabledToggle");
    assert_eq!(mesh(&ui, owner), MeshRenderer { enabled: false, ..original });
    assert!(draw(&ui, owner).is_none());
    ui.state.undo(&mut ui.app).unwrap();
    assert!(draw(&ui, owner).is_some());
    let tree = ui.tree(HEIGHT);
    click(&mut ui, &tree, "MrRecvShadowsToggle");
    let tree = ui.tree(HEIGHT);
    click(&mut ui, &tree, "MrDynOccToggle");
    for id in [0, 1, 2, 3] {
        let popup = open(&mut ui, "ShadowModePickBtn", OpenMenu::ShadowModePick);
        click(&mut ui, &popup, &format!("ShadowMode_{id}"));
        assert_eq!(mesh(&ui, owner), MeshRenderer {
            cast_shadows: ShadowCastingMode::from_u8(id), receive_shadows: false,
            dynamic_occlusion: false, ..original
        });
        let draw = draw(&ui, owner).unwrap();
        assert_eq!([draw.render_flags[0], draw.render_flags[2]], [0.0, id as f32]);
        assert!(!draw.dynamic_occlusion);
    }
    assert_eq!(ui.history(), (history.0 + 6, 0));
    let edited = mesh(&ui, owner);
    for _ in 0..6 { ui.state.undo(&mut ui.app).unwrap(); }
    assert_eq!(mesh(&ui, owner), original);
    for _ in 0..6 { ui.state.redo(&mut ui.app).unwrap(); }
    assert_eq!(mesh(&ui, owner), edited);
}

#[test]
fn audit_route_material_shader_choices_reach_extraction_and_history() {
    let mut ui = Inspector::new();
    let original = MeshRenderer { albedo_tex: 8, normal_tex: 9, uv_offset: [0.2, -0.3], ..Default::default() };
    let owner = spawn(&mut ui, original);
    ui.select(owner);
    let history = ui.history();
    for (step, model) in [1, 2, 3, 4, 0].into_iter().enumerate() {
        let popup = open(&mut ui, "CycleShaderBtn", OpenMenu::ShaderPick);
        click(&mut ui, &popup, &format!("Shader_{model}"));
        assert_eq!(mesh(&ui, owner), MeshRenderer { shading_model: model, ..original });
        assert_eq!(draw(&ui, owner).unwrap().metallic_roughness_model[2], model as f32);
        assert_eq!(ui.history(), (history.0 + step + 1, 0));
    }
    let popup = open(&mut ui, "CycleShaderBtn", OpenMenu::ShaderPick);
    click(&mut ui, &popup, "Shader_0");
    assert_eq!(ui.history(), (history.0 + 5, 0));
    for expected in [4, 3, 2, 1, 0] {
        ui.state.undo(&mut ui.app).unwrap();
        assert_eq!(draw(&ui, owner).unwrap().metallic_roughness_model[2], expected as f32);
    }
    for expected in [1, 2, 3, 4, 0] {
        ui.state.redo(&mut ui.app).unwrap();
        assert_eq!(draw(&ui, owner).unwrap().metallic_roughness_model[2], expected as f32);
    }
}

#[test]
fn audit_route_material_repeated_old_popup_rows_cannot_write_replacement_owner() {
    let original = MeshRenderer { albedo_tex: 8, normal_tex: 9, ..Default::default() };
    for (trigger, menu, option) in [
        ("CycleShaderBtn", OpenMenu::ShaderPick, "Shader_3"),
        ("ShadowModePickBtn", OpenMenu::ShadowModePick, "ShadowMode_0"),
        ("AlbedoTexPickBtn", OpenMenu::AlbedoTexPick, "PickAlbTex_None"),
        ("NormalTexPickBtn", OpenMenu::NormalTexPick, "PickNormTex_None"),
    ] {
        let mut ui = Inspector::new();
        let a = spawn(&mut ui, original);
        let b = spawn(&mut ui, original);
        let history = ui.history();
        ui.select(a);
        let old = open(&mut ui, trigger, menu);
        ui.select(b);
        for _ in 0..2 {
            click(&mut ui, &old, option);
            assert_eq!(mesh(&ui, b), original, "{option}");
        }
        assert_eq!(ui.history(), history);

        ui.state.close_menus();
        ui.select(a);
        let old = open(&mut ui, trigger, menu);
        ui.state.close_menus();
        ui.select(b);
        let current = open(&mut ui, trigger, menu);
        click(&mut ui, &old, option);
        assert_eq!(ui.state.open_menu, menu);
        assert_eq!(ui.history(), history);
        assert_eq!(mesh(&ui, a), original);
        assert_eq!(mesh(&ui, b), original);
        click(&mut ui, &current, option);
        assert_eq!(ui.history(), (history.0 + 1, 0));
        assert_ne!(mesh(&ui, b), original, "{option}");
        ui.state.undo(&mut ui.app).unwrap();
        assert_eq!(mesh(&ui, b), original);
        ui.state.redo(&mut ui.app).unwrap();
        assert_ne!(mesh(&ui, b), original);
    }
}

#[test]
fn audit_route_material_uv_gestures_coalesce_and_cancel_on_owner_change_or_blur() {
    let mut ui = Inspector::new();
    let original = MeshRenderer { uv_tiling: [2.0, 3.0], uv_offset: [0.25, 0.5], ..Default::default() };
    let a = spawn(&mut ui, original);
    let b = spawn(&mut ui, original);
    ui.select(a);
    ui.state.scene_dirty = false;
    let history = ui.history();
    let tree = ui.tree(HEIGHT);
    let begin = |ui: &mut Inspector, id: &str| {
        let start = center(rect(&tree, id));
        assert_eq!(hover_name(&tree, start[0], start[1]), id);
        ui.move_to(&tree, start);
        ui.button(&tree, ElementState::Pressed);
        start
    };
    let [x, y] = begin(&mut ui, "Scrub_UvTile_Y");
    ui.move_to(&tree, [x + 25.0, y]);
    assert_eq!(mesh(&ui, a).uv_tiling, [2.0, 3.25]);
    ui.move_to(&tree, [x + 50.0, y]);
    assert_eq!(draw(&ui, a).unwrap().uv_scale_offset, [2.0, 3.5, 0.25, 0.5]);
    assert_eq!(ui.history(), history);
    assert!(!ui.state.scene_dirty);
    ui.button(&tree, ElementState::Released);
    assert_eq!(ui.history(), (history.0 + 1, 0));
    assert!(ui.state.scene_dirty);
    ui.state.undo(&mut ui.app).unwrap();
    assert_eq!(mesh(&ui, a), original);
    ui.state.redo(&mut ui.app).unwrap();
    let edited = mesh(&ui, a);
    assert_eq!(edited.uv_tiling, [2.0, 3.5]);

    let [x, y] = begin(&mut ui, "Scrub_UvOff_Y");
    ui.move_to(&tree, [x - 75.0, y]);
    assert_eq!(mesh(&ui, a).uv_offset, [0.25, -0.25]);
    ui.select(b);
    ui.button(&tree, ElementState::Released);
    assert_eq!(mesh(&ui, a), edited);
    assert_eq!(mesh(&ui, b), original);
    assert_eq!(ui.history(), (history.0 + 1, 0));

    ui.select(a);
    let [x, y] = begin(&mut ui, "Scrub_UvOff_X");
    ui.move_to(&tree, [x + 75.0, y]);
    assert_eq!(mesh(&ui, a).uv_offset, [1.0, 0.5]);
    ui.input.handle_window_focus_lost(&mut ui.state, &mut ui.app);
    assert_eq!(mesh(&ui, a), edited);
    ui.button(&tree, ElementState::Released);
    assert_eq!(mesh(&ui, a), edited);
    assert_eq!(ui.history(), (history.0 + 1, 0));
}

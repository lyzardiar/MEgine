use super::*;
use crate::{control_actions::{apply_slider_value, handle_unity_command}, controls::EditorInputController,
    keyboard::EditorKeyInput, state::{DiskAssetEntry, FocusPanel}};
use me_ecs::{LocalTransform, SceneRecordId, WorldTransform};
use me_scene::{MaterialMap, MaterialMaps, PrefabInstanceNode, TextureReference, TransactionLog};
use me_ui::{UiStyle, UiTree, WidgetKind};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

fn fixture() -> (EditorState, App, Entity) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mesh = MeshRenderer { albedo_tex: 7, normal_tex: 8, uv_offset: [0.123456, 0.0], ..Default::default() };
    let owner = app.world.spawn((SceneRecordId(1140), LocalTransform::IDENTITY, WorldTransform::IDENTITY, mesh)).id();
    state.select_entity(Some(owner), &app);
    state.fold_material = false;
    state.focus_panel = FocusPanel::Inspector;
    state.scene_dirty = false;
    (state, app, owner)
}

fn read(app: &App, owner: Entity) -> MeshRenderer { *app.world.get::<MeshRenderer>(owner).unwrap() }
fn count(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }
fn run(state: &mut EditorState, app: &mut App, id: &str) {
    assert!(handle_unity_command(id, state, app, None), "{id}");
}

#[test]
fn material_fields_blinn_menu_render_data_and_texture_assignment_clear_history() {
    let (mut state, mut app, owner) = fixture();
    let original = read(&app, owner);
    let n = count(&app);
    run(&mut state, &mut app, "Shader_3");
    let draw = app.world.resource::<me_render::ExtractedScene>().draws.iter().find(|draw| draw.entity == owner).unwrap();
    assert_eq!(draw.metallic_roughness_model[2], 3.0);
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle::default());
    state.open_menu = OpenMenu::ShaderPick;
    crate::mesh_inspector::build_unity_mesh_sections(&mut tree, &app, &state, root, owner, &read(&app, owner));
    tree.set_root(root);
    tree.compute_layout(360.0, 1100.0);
    crate::menus::attach_active_popover(&mut tree, root, &mut app, &state, 360.0, 1100.0);
    assert!(tree.iter().any(|(_, node)| node.name == "CycleShaderBtn::lbl" &&
        matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains("Blinn"))));
    assert!(tree.iter().any(|(_, node)| node.name == "Shader_3"));
    state.close_menus();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    std::fs::create_dir_all(&base).unwrap();
    let project = me_project::StagingDir::new(&base).unwrap();
    state.project_root = project.path().canonicalize().unwrap();
    state.assets_root = state.project_root.join("assets");
    std::fs::create_dir(&state.assets_root).unwrap();
    let path = state.assets_root.join("A.png");
    image::RgbaImage::new(1, 1).save(&path).unwrap();
    let reference = TextureReference { path: state.rel_path(&path), guid: None };
    state.asset_index = vec![DiskAssetEntry { name: "A.png".into(), path, is_dir: false, ext: "png".into() }];
    run(&mut state, &mut app, "PickAlbTex_Asset_0");
    assert_eq!(read(&app, owner).albedo_tex, 7);
    assert_eq!(count(&app), n + 1);
    for (map, layer) in [(MaterialMap::Base, 12), (MaterialMap::Normal, 13)] {
        assert_eq!(state.project_textures.load_with(&reference, map, |_, _| Ok(layer)).unwrap(), layer);
    }
    for id in ["PickAlbTex_Asset_0", "PickNormTex_Asset_0", "PickAlbTex_None", "PickNormTex_None", "PickNormTex_None", "Shader_3", "Shader_9"] {
        run(&mut state, &mut app, id);
    }
    let end = MeshRenderer { shading_model: 3, normal_tex: 0, albedo_tex: 0, ..original };
    assert_eq!(read(&app, owner), end);
    assert_eq!(count(&app), n + 5);
    for _ in 0..2 { state.undo(&mut app).unwrap(); }
    assert_eq!(read(&app, owner), MeshRenderer { normal_tex: 13, albedo_tex: 12, ..end });
    let maps = app.world.get::<MaterialMaps>(owner).unwrap();
    assert_eq!(maps.base.as_ref(), Some(&reference));
    assert_eq!(maps.normal.as_ref(), Some(&reference));
    for _ in 0..3 { state.undo(&mut app).unwrap(); }
    assert_eq!(read(&app, owner), original);
    for _ in 0..5 { state.redo(&mut app).unwrap(); }
    assert_eq!(read(&app, owner), end);
}

#[test]
fn material_fields_drag_previews_coalesce_and_preserve_independent_edits() {
    let (mut state, mut app, owner) = fixture();
    let original = read(&app, owner);
    let n = count(&app);
    for (i, id) in ["Slider_Metallic", "Slider_Roughness", "Slider_NormalScale"].into_iter().enumerate() {
        prefab_input::begin(&mut state, &mut app);
        for value in [0.2, 0.5, 1.0] {
            apply_slider_value(id, value, &mut state, &mut app);
            assert_eq!(count(&app), n + i);
            if i == 0 { assert!(!state.scene_dirty); }
        }
        assert!(prefab_input::finish(&mut app, &mut state, true));
    }
    assert_eq!(read(&app, owner), MeshRenderer { metallic: 1.0, roughness: 1.0, normal_scale: 2.0, ..original });
    for (button, id) in [("OpenColor_Base", "Slider_ColorA"), ("OpenColor_Emissive", "Slider_ColorG")] {
        run(&mut state, &mut app, button);
        prefab_input::begin(&mut state, &mut app);
        for value in [0.7, 0.3] { apply_slider_value(id, value, &mut state, &mut app); }
        assert!(crate::color_picker::finish_input_color_drag(&mut app, &mut state, true));
    }
    assert_eq!(read(&app, owner).base_color[3], 0.3);
    assert_eq!(read(&app, owner).emissive, [0.0, 0.3, 0.0]);
    assert!(!read(&app, owner).transparent);
    run(&mut state, &mut app, "MaterialTransparent");
    let draw = app.world.resource::<me_render::ExtractedScene>().draws.iter().find(|d| d.entity == owner).unwrap();
    assert!(draw.is_transparent());
    assert_eq!(draw.base_color[3], 0.3);
    assert_eq!(count(&app), n + 6);
    app.world.get_mut::<MeshRenderer>(owner).unwrap().albedo_tex = 23;
    for _ in 0..6 { state.undo(&mut app).unwrap(); }
    assert_eq!(read(&app, owner), MeshRenderer { albedo_tex: 23, ..original });
    prefab_input::begin(&mut state, &mut app);
    apply_slider_value("Slider_Roughness", 0.8, &mut state, &mut app);
    app.world.get_mut::<MeshRenderer>(owner).unwrap().roughness = 0.23;
    assert!(prefab_input::finish(&mut app, &mut state, true));
    assert_eq!(read(&app, owner).roughness, 0.23);
    assert_eq!(count(&app), n);
}

#[test]
fn relative_numeric_uv_uses_unrounded_value_and_preserves_texture_layers() {
    let (mut state, mut app, owner) = fixture();
    let original = read(&app, owner);
    assert!(begin_uv(&mut state, &mut app, owner, "UvOff_X"));
    release_uv(&mut state, &mut app, "UvOff_X", 0.0);
    assert_eq!(state.numeric_draft, "0.123");
    state.numeric_draft = "*=2".into();
    crate::inspector_actions::commit_inspector_number(&mut state, &mut app);
    assert_eq!(read(&app, owner), MeshRenderer { uv_offset: [0.246912, 0.0], ..original });
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, owner), original);
}

#[test]
fn material_fields_uv_native_scrub_click_tab_escape_and_invalid_number() {
    let (mut state, mut app, owner) = fixture();
    let n = count(&app);
    let mut input = EditorInputController::default();
    let mut tree = UiTree::new();
    let button = tree.spawn("Scrub_UvTile_X", WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle { width: Some(140.0), height: Some(24.0), ..Default::default() });
    tree.set_root(button);
    tree.compute_layout(140.0, 24.0);
    let pointer = |input: &mut EditorInputController, state: &mut EditorState, app: &mut App, x, edge| {
        input.handle_cursor_moved(x, 12.0, Some(&tree), state, app);
        input.handle_mouse_button(MouseButton::Left, edge, &tree, state, app, None);
    };
    let key = |input: &mut EditorInputController, state: &mut EditorState, app: &mut App, code| {
        for pressed in [true, false] {
            input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, state, app, None);
        }
    };
    pointer(&mut input, &mut state, &mut app, 10.0, ElementState::Pressed);
    input.handle_cursor_moved(8000.0, 12.0, Some(&tree), &mut state, &mut app);
    assert_eq!(read(&app, owner).uv_tiling[0], 64.0);
    assert!(!state.scene_dirty);
    pointer(&mut input, &mut state, &mut app, 11.0, ElementState::Released);
    assert_eq!(read(&app, owner).uv_tiling[0], 1.0);
    assert_eq!(count(&app), n);
    state.numeric_draft = "2.4".into();
    key(&mut input, &mut state, &mut app, KeyCode::Tab);
    assert_eq!(state.numeric_field.as_deref(), Some("UvTile_Y"));
    assert_eq!(read(&app, owner).uv_tiling[0], 2.4);
    state.numeric_draft = "3".into();
    key(&mut input, &mut state, &mut app, KeyCode::Escape);
    assert_eq!(state.focused_input, FocusedInput::None);
    assert!(begin_uv(&mut state, &mut app, owner, "UvOff_X"));
    release_uv(&mut state, &mut app, "UvOff_X", 0.0);
    assert_eq!(state.numeric_draft, "0.123");
    key(&mut input, &mut state, &mut app, KeyCode::Enter);
    assert_eq!(state.focused_input, FocusedInput::None);
    assert_eq!(read(&app, owner).uv_offset[0], 0.123456);
    assert!(begin_uv(&mut state, &mut app, owner, "UvOff_X"));
    release_uv(&mut state, &mut app, "UvOff_X", 0.0);
    for text in ["NaN", "1e900", "-"] {
        state.numeric_draft = text.into();
        key(&mut input, &mut state, &mut app, KeyCode::Enter);
        assert_eq!(state.numeric_field.as_deref(), Some("UvOff_X"));
        assert_eq!(read(&app, owner).uv_offset[0], 0.123456);
    }
    key(&mut input, &mut state, &mut app, KeyCode::Escape);
    pointer(&mut input, &mut state, &mut app, 10.0, ElementState::Pressed);
    pointer(&mut input, &mut state, &mut app, -900.0, ElementState::Released);
    assert_eq!(read(&app, owner).uv_tiling, [0.05, 1.0]);
    assert_eq!(count(&app), n + 2);
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, owner).uv_tiling, [2.4, 1.0]);
}

#[test]
fn material_fields_prefab_single_override_undo_redo_and_cancel() {
    let (mut state, mut app, owner) = fixture();
    let source = me_scene::capture_scene_document(&mut app.world, "Material").entities.into_iter().find(|r| r.stable_id == 1140).unwrap();
    let prefab = me_scene::PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Material".into(), entities: vec![source] };
    let source_ref = me_scene::PrefabSourceRef { guid: None, path: "assets/Material.prefab.ron".into() };
    let linked = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source_ref, me_base::Vec3::ZERO).unwrap()[0];
    state.select_entity(Some(linked), &app);
    let n = count(&app);
    let fields = |app: &App| app.world.get::<PrefabInstanceNode>(linked).unwrap().overridden_fields.clone();
    let original = read(&app, linked);
    prefab_input::begin(&mut state, &mut app);
    apply_slider_value("Slider_Metallic", 0.99, &mut state, &mut app);
    assert!(prefab_input::finish(&mut app, &mut state, false));
    assert_eq!(read(&app, linked), original);
    assert!(begin_uv(&mut state, &mut app, linked, "UvOff_Y"));
    scrub_uv(&mut state, &mut app, "UvOff_Y", -61.0);
    assert!(fields(&app).is_empty());
    release_uv(&mut state, &mut app, "UvOff_Y", -50.0);
    assert_eq!(fields(&app).into_iter().collect::<Vec<_>>(), ["mesh.uv_offset"]);
    run(&mut state, &mut app, "Shader_3");
    run(&mut state, &mut app, "PickNormTex_None");
    assert_eq!(fields(&app).into_iter().collect::<Vec<_>>(), ["mesh.normal_tex", "mesh.shading_model", "mesh.uv_offset"]);
    assert_eq!(count(&app), n + 3);
    for _ in 0..3 { state.undo(&mut app).unwrap(); }
    assert!(fields(&app).is_empty());
    assert_eq!(read(&app, linked), original);
    state.redo(&mut app).unwrap();
    assert_eq!(read(&app, linked).uv_offset[1], -0.5);
    assert_eq!(read(&app, owner).uv_offset[1], 0.0);
}

#[test]
fn material_fields_locked_or_changed_owner_never_redirects_edits() {
    let (mut state, mut app, a) = fixture();
    let original = read(&app, a);
    let b = app.world.spawn((LocalTransform::IDENTITY, original)).id();
    state.select_entity(Some(b), &app);
    state.inspector_locked = true;
    state.locked_entity = Some(a);
    let n = count(&app);
    run(&mut state, &mut app, "OpenColor_Base");
    state.locked_entity = Some(b);
    crate::color_picker::apply_color(&mut app, &mut state, [0.0; 4]);
    for (menu, name) in [(OpenMenu::ShaderPick, "Shader_3"), (OpenMenu::NormalTexPick, "PickNormTex_None")] {
        state.skin_ui.mesh_menu_owner = Some((menu, a));
        run(&mut state, &mut app, name);
    }
    state.locked_entity = Some(a);
    assert!(begin_uv(&mut state, &mut app, a, "UvTile_X"));
    release_uv(&mut state, &mut app, "UvTile_X", 0.0);
    state.numeric_draft = "8".into();
    state.locked_entity = Some(b);
    crate::inspector_actions::commit_inspector_number(&mut state, &mut app);
    state.locked_entity = Some(a);
    prefab_input::begin(&mut state, &mut app);
    apply_slider_value("Slider_Roughness", 0.5, &mut state, &mut app);
    state.locked_entity = Some(b);
    apply_slider_value("Slider_Roughness", 0.6, &mut state, &mut app);
    prefab_input::finish(&mut app, &mut state, true);
    state.locked_entities.insert(b.to_bits());
    run(&mut state, &mut app, "PickAlbTex_None");
    state.locked_entities.clear();
    state.is_playing = true;
    run(&mut state, &mut app, "Shader_1");
    state.is_playing = false;
    assert_eq!(read(&app, a), original);
    assert_eq!(read(&app, b), original);
    assert_eq!(count(&app), n);
    state.locked_entity = Some(a);
    run(&mut state, &mut app, "Shader_3");
    assert_eq!(read(&app, a).shading_model, 3);
    assert_eq!(read(&app, b), original);
}

#[test]
fn slider_alpha_cutoff_drag_coalesces_cancels_and_tracks_prefab_override() {
    let (mut state, mut app, owner) = fixture();
    let original = read(&app, owner);
    let n = count(&app);
    assert!(owns_slider(&state, "Slider_AlphaCutoff"));

    prefab_input::begin(&mut state, &mut app);
    for value in [0.2, 0.45, 0.7] {
        apply_slider_value("Slider_AlphaCutoff", value, &mut state, &mut app);
        assert_eq!(count(&app), n);
    }
    assert!((read(&app, owner).alpha_cutoff - 0.7).abs() < 1e-5);
    assert!(prefab_input::finish(&mut app, &mut state, true));
    assert_eq!(count(&app), n + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(read(&app, owner).alpha_cutoff, original.alpha_cutoff);

    prefab_input::begin(&mut state, &mut app);
    apply_slider_value("Slider_AlphaCutoff", 0.35, &mut state, &mut app);
    assert!(prefab_input::finish(&mut app, &mut state, false));
    assert_eq!(read(&app, owner).alpha_cutoff, original.alpha_cutoff);
    assert_eq!(count(&app), n);
}

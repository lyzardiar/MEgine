//! Inspector map edits use the same component transactions as the renderer properties.
use super::*;
use me_asset::{AssetMeta, ImporterKind};
use me_scene::{MaterialMaps, TextureReference};
use std::fs;

fn assign(p: &mut Probe, path: &Path, map: MaterialMap, layer: u32) {
    p.cache_layer(p.state.rel_path(path), layer, map);
    let index = p.state.asset_index.iter().position(|entry| entry.path == path).unwrap();
    p.command(&format!("{}_Asset_{index}", map.prefix()));
    assert_eq!(map.layer(&p.mesh()), layer);
}

#[test]
fn inspector_material_thumb_preserves_endpoints_and_captures_the_pressed_owner() {
    let mut p = Probe::empty(320.0);
    let before = MeshRenderer { metallic: 0.0, ..Default::default() };
    let other = p.object("Other mesh");
    for entity in [p.entity, other] { p.app.world.entity_mut(entity).insert(before); }
    let history = p.history();
    let id = "Slider_Metallic";
    let tree = p.tree();
    p.state.insp_scroll = (rect(&tree, id).y - rect(&tree, "InspectorBody").y - 20.0).max(0.0);
    let tree = p.tree();
    let rail = rect(&tree, id);
    let thumb = node(&tree, id).children.iter().filter_map(|&child| tree.get(child)).find(|n| n.name == "SliderFill::thumb").unwrap();
    let point = center(thumb.computed_rect);
    p.click_point(&tree, point, id);
    assert_eq!((p.mesh(), p.history()), (before, history));
    for switch in [true, false] {
        p.input.cursor_px = point;
        p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
        assert_eq!(p.mesh(), before);
        if switch { p.state.select_entity(Some(other), &p.app); }
        p.input.handle_cursor_moved(rail.x + rail.width * 0.75, point[1], Some(&tree), &mut p.state, &mut p.app);
        assert_eq!(p.history(), history);
        p.release();
        if switch {
            assert_eq!((p.mesh(), p.history()), (before, history));
            p.state.select_entity(Some(p.entity), &p.app);
        } else {
            assert!((p.mesh().metallic - 0.75).abs() < 0.0001);
            assert_eq!(p.history().0, history.0 + 1);
            p.undo();
        }
        assert_eq!(p.mesh(), before);
    }
}

#[test]
fn shared_renderer_menu_disables_remove_when_a_non_primary_mesh_has_a_skin() {
    use crate::menu_engine::MenuEntry;
    let mut p = Probe::empty(320.0);
    let (a, b) = (p.entity, p.object("Static"));
    p.app.world.entity_mut(a).insert((MeshRenderer::default(), me_render::SkinnedMesh3D::default()));
    p.app.world.entity_mut(b).insert(MeshRenderer::default());
    p.state.select_entities(crate::selection::Selection::group(vec![a, b]), &p.app);
    p.click("CompMenu_MeshRenderer");
    let entries = crate::context_menus::build_component_context_menu(&p.state, &p.app);
    assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { id, enabled: false, shortcut, .. } if id == "CompCtx_Remove" && shortcut == "Skinned Mesh requires a renderer")));
    assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { id, enabled: true, .. } if id == "CompCtx_Reset")));
    p.command("CompCtx_Remove");
    assert!([a, b].iter().all(|&e| p.app.world.get::<MeshRenderer>(e).is_some()));
    assert_eq!(p.history(), (0, 0));
}

#[test]
fn project_picker_finds_mesh_and_texture_beyond_the_first_page() {
    let mut p = Probe::empty(200.0);
    let project = p.project();
    p.app.world.entity_mut(p.entity).insert(MeshRenderer::default());
    for n in 0..24 {
        let dir = project.0.join(format!("assets/目录{n:02}"));
        fs::create_dir(&dir).unwrap();
        image::RgbaImage::new(1, 1).save(dir.join("wall.png")).unwrap();
    }
    p.state.refresh_assets();
    let index = p.state.asset_index.iter().rposition(|e| e.name == "wall.png").unwrap();
    let key = p.state.rel_path(&p.state.asset_index[index].path);
    p.state.custom_textures = vec![(key.clone(), 22, false), (key.clone(), 23, true)];
    p.click("AlbedoTexPickBtn");
    let tree = p.tree();
    assert!(crate::workspace::find_rect(&tree, &format!("PickAlbTex_Asset_{index}")).is_none());
    p.input.cursor_px = center(rect(&tree, "SpriteGrid"));
    let scroll = p.state.insp_scroll;
    p.input.handle_wheel(winit::event::MouseScrollDelta::LineDelta(0.0, -6.0), Some(&tree), &mut p.state, &mut p.app);
    assert_eq!(p.state.insp_scroll, scroll);
    let page = p.tree();
    assert!(crate::workspace::find_rect(&page, "PickAlbTex_None::label").is_none());
    assert_eq!(node(&page, "PickAlbTex_None").accessible_label.as_deref(), Some("Clear reference"));
    assert_eq!(node(&page, &format!("PickAlbTex_Asset_{index}")).accessible_label.as_deref(), Some(key.as_str()));
    p.tap(KeyCode::Tab);
    p.tap(KeyCode::End);
    assert!(matches!(&node(&p.tree(), "SpriteBrowser::path").kind, WidgetKind::Label { text, .. } if text.ends_with(&key)));
    p.tap(KeyCode::Enter);
    assert_eq!(p.mesh().albedo_tex, 22);
    p.click("NormalTexPickBtn");
    p.input.handle_ime_commit(&format!("{} wall", key.split('/').nth(1).unwrap()), &mut p.state);
    assert_eq!(node(&p.tree(), &format!("PickNormTex_Asset_{index}")).accessible_label.as_deref(), Some(key.as_str()));
    p.tap(KeyCode::Enter);
    assert_eq!(p.mesh().normal_tex, 23);
    p.click("InspMeshField");
    p.input.handle_ime_commit("capsule", &mut p.state);
    p.tap(KeyCode::Enter);
    assert_eq!(p.mesh().mesh_id, 3);
    for _ in 0..3 { p.undo(); }
    assert_eq!(p.mesh(), MeshRenderer::default());
}

#[test]
fn project_maps_follow_only_material_edits_and_restore_as_one_transaction() {
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let path = project.0.join("assets/Surface.png");
    image::RgbaImage::new(1, 1).save(&path).unwrap();
    let meta = AssetMeta::for_path("assets/Surface.png", ImporterKind::TextureColor);
    meta.write(&path).unwrap();
    p.state.refresh_assets();
    let other = p.object("Second");
    p.app.world.entity_mut(p.entity).insert(MeshRenderer { mesh_id: 2, receive_shadows: false, ..Default::default() });
    p.app.world.entity_mut(other).insert(MeshRenderer { mesh_id: 1, albedo_tex: 3, ..Default::default() });
    for (n, map) in MaterialMap::ALL.into_iter().enumerate() { assign(&mut p, &path, map, 8 + n as u32); }
    let maps = p.app.world.get::<MaterialMaps>(p.entity).unwrap().clone();
    for map in MaterialMap::ALL { assert_eq!(maps.get_map(map).unwrap().guid, Some(meta.guid)); }
    p.menu("CompMenu_Material", "CompCtx_Copy");
    p.state.select_entity(Some(other), &p.app);
    p.menu("CompMenu_Material", "CompCtx_Paste");
    assert_eq!(p.mesh().mesh_id, 1);
    assert!(p.mesh().receive_shadows);
    assert_eq!(p.app.world.get::<MaterialMaps>(other), Some(&maps));
    p.undo();
    assert_eq!(p.mesh().albedo_tex, 3);
    assert!(p.app.world.get::<MaterialMaps>(other).is_none());
    p.redo();
    p.menu("CompMenu_MeshFilter", "CompCtx_Reset");
    p.menu("CompMenu_MeshRenderer", "CompCtx_Reset");
    assert_eq!(p.app.world.get::<MaterialMaps>(other), Some(&maps));
    p.command("PickNormTex_None");
    assert_eq!(p.mesh().normal_tex, 0);
    assert_eq!(p.app.world.get::<MaterialMaps>(other), Some(&MaterialMaps { normal: None, ..maps.clone() }));
    p.undo();
    assert_eq!(p.mesh().normal_tex, 9);
    p.menu("CompMenu_Material", "CompCtx_Reset");
    assert!(p.app.world.get::<MaterialMaps>(other).is_none());
    p.undo();
    assert_eq!(p.app.world.get::<MaterialMaps>(other), Some(&maps));
    p.menu("CompMenu_MeshRenderer", "CompCtx_Remove");
    assert!(p.app.world.get::<MeshRenderer>(other).is_none() && p.app.world.get::<MaterialMaps>(other).is_none());
    p.undo();
    assert_eq!(p.app.world.get::<MaterialMaps>(other), Some(&maps));
    p.save_reload("Second");
    assert_eq!(p.app.world.get::<MaterialMaps>(p.entity), Some(&maps));
    assert_eq!(MaterialMap::ALL.map(|map| map.layer(&p.mesh())), [0; 4]);
}

#[test]
fn missing_texture_can_be_saved_cleared_and_undone_without_a_gpu_layer() {
    let mut p = Probe::empty(320.0);
    let _project = p.project();
    let reference = TextureReference { path: "assets/Lost.png".into(), guid: Some(me_base::AssetGuid([37; 16])) };
    let maps = MaterialMaps { normal: Some(reference), ..Default::default() };
    p.app.world.entity_mut(p.entity).insert((MeshRenderer::default(), maps.clone()));
    p.click("SaveMatAssetBtn");
    let text = fs::read_to_string(p.state.selected_asset.as_ref().unwrap()).unwrap();
    assert!(text.contains("assets/Lost.png") && text.contains("guid: Some("));
    let before = p.history();
    p.click("NormalTexPickBtn");
    p.click("PickNormTex_None");
    assert_eq!(p.history().0, before.0 + 1);
    assert!(p.app.world.get::<MaterialMaps>(p.entity).is_none());
    p.undo();
    assert_eq!(p.app.world.get::<MaterialMaps>(p.entity), Some(&maps));
    p.redo();
    assert!(p.app.world.get::<MaterialMaps>(p.entity).is_none());
}

#[test]
fn texture_guid_refuses_ambiguous_moves_and_different_assets_at_the_original_path() {
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let path = project.0.join("assets/Original.png");
    let meta = AssetMeta::for_path("assets/Original.png", ImporterKind::TextureColor);
    let reference = TextureReference { path: "assets/Original.png".into(), guid: Some(meta.guid) };
    let a = path.with_file_name("A.png");
    let b = path.with_file_name("B.png");
    for file in [&path, &a, &b] { image::RgbaImage::new(1, 1).save(file).unwrap(); }
    AssetMeta::for_path("assets/Other.png", ImporterKind::TextureColor).write(&path).unwrap();
    meta.write(&a).unwrap();
    meta.write(&b).unwrap();
    let cache = &mut p.state.project_textures;
    cache.attach(&project.0, None);
    let map = MaterialMap::Base;
    assert!(cache.load_with(&reference, map, |_, _| panic!("ambiguous GUID")).is_err());
    fs::remove_file(&b).unwrap();
    cache.invalidate();
    assert_eq!(cache.load_with(&reference, map, |_, _| Ok(17)).unwrap(), 17);
    assert_eq!(cache.resolved(&reference).path, "assets/A.png");
    assert_eq!(cache.load_with(&reference, map, |_, _| panic!("re-upload")).unwrap(), 17);
    for path in ["../Other.png", "assets/../Other.png", "C:/Other.png", "assets/A.png.meta"] {
        let bad = TextureReference { path: path.into(), guid: reference.guid };
        assert!(cache.load_with(&bad, map, |_, _| panic!("invalid path")).is_err());
    }
    AssetMeta::for_path("assets/Replaced.png", ImporterKind::TextureColor).write(&a).unwrap();
    let stale = TextureReference { path: "assets/AnotherHint.png".into(), guid: reference.guid };
    assert!(cache.load_with(&stale, map, |_, _| panic!("stale index")).is_err());
    let second = project.0.join("Other");
    fs::create_dir_all(second.join("assets")).unwrap();
    let new_path = second.join("assets/Original.png");
    image::RgbaImage::new(1, 1).save(&new_path).unwrap();
    meta.write(&new_path).unwrap();
    cache.attach(&second, None);
    assert_eq!(cache.load_with(&reference, map, |_, _| Ok(31)).unwrap(), 31);
    assert_eq!(cache.resolved(&reference), &reference);
}

#[test]
fn saving_a_scene_refreshes_texture_hints_but_keeps_missing_and_inherited_maps() {
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let file = project.0.join("assets/New.png");
    image::RgbaImage::new(1, 1).save(&file).unwrap();
    let meta = AssetMeta::for_path("assets/Original.png", ImporterKind::TextureColor);
    meta.write(&file).unwrap();
    let mut maps = MaterialMaps::default();
    maps.set_map(MaterialMap::Base, Some(TextureReference { path: "assets/Original.png".into(), guid: Some(meta.guid) }));
    maps.set_map(MaterialMap::Normal, Some(TextureReference { path: "assets/New.png".into(), guid: None }));
    maps.set_map(MaterialMap::Orm, Some(TextureReference { path: "assets/Missing.png".into(), guid: None }));
    p.app.world.entity_mut(p.entity).insert((MeshRenderer::default(), maps.clone()));
    p.state.active_scene_name = "Saved".into();
    p.state.active_scene_path = Some(project.0.join("assets/scenes/Saved.mscene.ron"));
    p.state.save_current_scene(&mut p.app);
    let mut scene = me_scene::format::load_scene_ron(p.state.active_scene_path.as_ref().unwrap()).unwrap();
    let row = scene.entities.iter_mut().find(|record| record.name == "Edit Target").unwrap();
    let saved = row.mesh_textures.as_ref().unwrap();
    assert_eq!(saved.get_map(MaterialMap::Base), saved.get_map(MaterialMap::Normal));
    assert_eq!(saved.get_map(MaterialMap::Base).unwrap(), &TextureReference { path: "assets/New.png".into(), guid: Some(meta.guid) });
    assert_eq!(saved.orm, maps.orm);
    assert_eq!(p.app.world.get::<MaterialMaps>(p.entity), Some(&maps));
    row.mesh_textures = Some(maps.clone());
    row.prefab_link = Some(me_scene::SerializedPrefabLink { source: Default::default(), instance_root_id: row.stable_id, source_entity_id: 1, overridden_fields: Default::default() });
    let original = scene.clone();
    me_scene::ProjectTextures::refresh_document_maps(&project.0, &mut scene);
    assert_eq!(scene, original);
}

pub(super) fn project_drag(p: &mut Probe, path: &Path, field: &str) {
    drag_to_field(p, path, field);
    assert!(p.state.material_drag.is_some());
}

pub(super) fn drag_to_field(p: &mut Probe, path: &Path, field: &str) {
    p.state.open_folder(path.parent().unwrap().into());
    let id = format!("ProjItem_{}", p.state.project_items().iter().position(|a| a.path == path).unwrap());
    let mut tree = p.tree();
    let body = rect(&tree, "InspectorBody");
    let target = rect(&tree, field);
    if target.y < body.y || bottom(target) > bottom(body) {
        p.state.insp_scroll = (p.state.insp_scroll + target.y - body.y - 16.0).max(0.0);
        tree = p.tree();
    }
    let [x, y] = center(rect(&tree, &id));
    assert_eq!(hover_name(&tree, x, y), id);
    p.input.cursor_px = [x, y];
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
    let point = center(rect(&tree, field));
    assert_eq!(hover_name(&tree, point[0], point[1]), field);
    p.drag(point, 0.0);
}

#[test]
fn mesh_texture_drag_cancels_on_escape_selection_lock_refresh_and_type_mismatch() {
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let file = project.0.join("assets/Test.png");
    image::RgbaImage::new(1, 1).save(&file).unwrap();
    p.state.refresh_assets();
    p.state.apply_layout(crate::state::EditorLayout::Default);
    let other = p.object("Second");
    for e in [p.entity, other] { p.app.world.entity_mut(e).insert(MeshRenderer::default()); }
    let before = p.history();
    let field = MaterialMap::Base.button();
    project_drag(&mut p, &file, field);
    p.tap(KeyCode::Escape);
    assert!(p.state.material_drag.is_none());
    p.release();
    project_drag(&mut p, &file, field);
    p.state.select_entity(Some(other), &p.app);
    p.release();
    p.state.select_entity(Some(p.entity), &p.app);
    p.state.locked_entities.insert(p.entity.to_bits());
    project_drag(&mut p, &file, field);
    p.release();
    p.state.locked_entities.clear();
    project_drag(&mut p, &file, field);
    p.state.refresh_assets();
    p.release();
    assert!(p.state.status_message.contains("Project contents changed"));
    project_drag(&mut p, &file, "MaterialPickBtn");
    p.release();
    assert!(p.state.status_message.contains("texture field"));
    assert_eq!(p.history(), before);
    for e in [p.entity, other] {
        assert_eq!(p.app.world.get::<MeshRenderer>(e), Some(&MeshRenderer::default()));
        assert!(p.app.world.get::<MaterialMaps>(e).is_none());
    }
    p.state.inspector_locked = true;
    p.state.locked_entity = Some(p.entity);
    p.state.select_entity(Some(other), &p.app);
    p.cache_layer("assets/Test.png".into(), 15, MaterialMap::Base);
    project_drag(&mut p, &file, field);
    p.release();
    assert_eq!(p.history(), (before.0 + 1, 0));
    assert_eq!(p.mesh().albedo_tex, 15);
    assert_eq!(p.app.world.get::<MeshRenderer>(other).unwrap().albedo_tex, 0);
    p.undo();
    assert!(p.app.world.get::<MaterialMaps>(p.entity).is_none());
    p.redo();
    assert_eq!(p.mesh().albedo_tex, 15);
}

#[path = "inspector_material_asset_tests.rs"]
mod material_assets;

fn inspect_group(p: &mut Probe, a: Entity, b: Entity) {
    p.state.select_entities(crate::selection::Selection::group(vec![a, b]), &p.app);
}

#[test]
fn multi_map_drag_tracks_exact_owners_and_history_for_every_slot() {
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let path = project.0.join("assets/Color.png");
    image::RgbaImage::new(1, 1).save(&path).unwrap();
    let meta = AssetMeta::for_path("assets/Color.png", ImporterKind::TextureColor);
    meta.write(&path).unwrap();
    p.state.refresh_assets();
    p.state.apply_layout(crate::state::EditorLayout::Default);
    let (a, b, c) = (p.entity, p.object("Other"), p.object("Third"));
    for e in [a, b, c] { p.app.world.entity_mut(e).insert(MeshRenderer::default()); }
    let mut maps = MaterialMaps::default();
    for (e, dir) in [(a, "First"), (b, "Second")] {
        maps.set_map(MaterialMap::Base, Some(TextureReference { path: format!("assets/{dir}/Color.png"), guid: None }));
        p.app.world.entity_mut(e).insert(maps.clone());
    }
    inspect_group(&mut p, a, b);
    assert!(matches!(&node(&p.tree(), "AlbedoTexPickBtn::lbl").kind, WidgetKind::Label { text, .. } if text == "—"));
    let before = [a, b].map(|e| p.app.world.get::<MaterialMaps>(e).cloned());
    let field = MaterialMap::Base.button();
    p.cache_layer("assets/Color.png".into(), 10, MaterialMap::Base);
    project_drag(&mut p, &path, field);
    inspect_group(&mut p, c, b);
    p.release();
    assert_eq!(p.history(), (0, 0));
    inspect_group(&mut p, a, b);
    project_drag(&mut p, &path, field);
    p.state.locked_entities.insert(a.to_bits());
    p.release();
    p.state.locked_entities.clear();
    assert_eq!(p.history(), (0, 0));
    assert_eq!([a, b].map(|e| p.app.world.get::<MaterialMaps>(e).cloned()), before);
    p.click("InspLockBtn");
    p.state.select_entity(Some(c), &p.app);
    for (i, map) in MaterialMap::ALL.into_iter().enumerate() {
        let layer = i as u32 + 10;
        if i != 0 { p.cache_layer("assets/Color.png".into(), layer, map); }
        project_drag(&mut p, &path, map.button());
        assert_eq!(node(&p.tree(), map.button()).style.border_color, pk::OK);
        p.release();
        assert_eq!(p.history(), (i + 1, 0));
        for e in [a, b] {
            assert_eq!(map.layer(p.app.world.get::<MeshRenderer>(e).unwrap()), layer);
            assert_eq!(p.app.world.get::<MaterialMaps>(e).unwrap().get_map(map).unwrap().guid, Some(meta.guid));
        }
        assert!(p.app.world.get::<MaterialMaps>(c).is_none());
    }
    p.click("NormalTexPickBtn");
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), (5, 0));
    for e in [a, b] {
        let maps = p.app.world.get::<MaterialMaps>(e).unwrap();
        assert!(maps.normal.is_none() && maps.base.is_some() && maps.emission.is_some() && maps.orm.is_some());
    }
    p.undo();
    for e in [a, b] { assert_eq!(p.app.world.get::<MeshRenderer>(e).unwrap().normal_tex, 11); }
    for _ in 0..4 { p.undo(); }
    assert_eq!([a, b].map(|e| p.app.world.get::<MaterialMaps>(e).cloned()), before);
    assert_eq!(p.state.inspected_entities(), [a, b]);
}

#[test]
fn multi_material_copy_keeps_local_defaults_and_rejects_partial_assignments() {
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let legacy = project.0.join("assets/Fallback.mmat");
    let ron = project.0.join("assets/Layered.mat.ron");
    fs::write(&legacy, r#"{"shader":"toon","roughness":0.33}"#).unwrap();
    fs::write(&ron, "(base_color:(0.1,0.2,0.3,1.0),metallic:0.35,roughness:0.5)").unwrap();
    p.state.refresh_assets();
    p.state.apply_layout(crate::state::EditorLayout::Default);
    let (a, b) = (p.entity, p.object("Other"));
    let first = MeshRenderer { mesh_id: 2, base_color: [0.1, 0.2, 0.3, 0.4], albedo_tex: 7, ..Default::default() };
    let last = MeshRenderer { mesh_id: 1, base_color: [0.7, 0.8, 0.9, 1.0], normal_tex: 11, receive_shadows: false, ..Default::default() };
    let meshes = |p: &Probe| [a, b].map(|e| *p.app.world.get::<MeshRenderer>(e).unwrap());
    for (e, mesh) in [(a, first), (b, last)] { p.app.world.entity_mut(e).insert(mesh); }
    let maps = MaterialMaps { normal: Some(TextureReference { path: "assets/Existing.png".into(), guid: None }), ..Default::default() };
    p.app.world.entity_mut(b).insert(maps.clone());
    inspect_group(&mut p, a, b);
    p.click("MaterialPickBtn");
    p.input.handle_ime_commit("fallback", &mut p.state);
    p.tap(KeyCode::Enter);
    let [x, y] = meshes(&p);
    assert_eq!(p.history(), (1, 0));
    assert_eq!((x.base_color, y.base_color), (first.base_color, last.base_color));
    assert!(x.transparent && x.double_sided && !y.transparent && !y.double_sided);
    assert_eq!((x.shading_model, y.shading_model, x.albedo_tex, y.normal_tex), (1, 1, 0, 0));
    p.undo();
    assert_eq!(meshes(&p), [first, last]);
    project_drag(&mut p, &ron, "MaterialPickBtn");
    p.release();
    let [x, y] = meshes(&p);
    assert_eq!((x.metallic, y.metallic), (0.35, 0.35));
    assert_eq!((x.mesh_id, y.mesh_id, x.albedo_tex, y.normal_tex), (2, 1, 7, 11));
    assert!(!y.receive_shadows);
    assert_eq!(p.app.world.get::<MaterialMaps>(b), Some(&maps));
    assert_eq!(p.history(), (1, 0));
    p.undo();
    fs::write(&legacy, r#"{"base_color":[1,0,0,1],"emissive_texture":"Missing.png"}"#).unwrap();
    p.state.open_asset(&legacy, &mut p.app, None);
    p.state.locked_entities.insert(a.to_bits());
    p.state.open_asset(&ron, &mut p.app, None);
    p.state.locked_entities.clear();
    assert_eq!(p.history(), (0, 1));
    assert_eq!(meshes(&p), [first, last]);
    p.app.world.entity_mut(a).remove::<MeshRenderer>();
    p.state.open_asset(&ron, &mut p.app, None);
    assert_eq!(p.app.world.get::<MeshRenderer>(b), Some(&last));
    assert_eq!(p.history(), (0, 1));
}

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
    for map in MaterialMap::ALL { assert_eq!(maps.get(map).unwrap().guid, Some(meta.guid)); }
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
    let maps = MaterialMaps { normal: Some(Box::new(reference)), ..Default::default() };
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
    maps.set(MaterialMap::Base, Some(TextureReference { path: "assets/Original.png".into(), guid: Some(meta.guid) }));
    maps.set(MaterialMap::Normal, Some(TextureReference { path: "assets/New.png".into(), guid: None }));
    maps.set(MaterialMap::Orm, Some(TextureReference { path: "assets/Missing.png".into(), guid: None }));
    p.app.world.entity_mut(p.entity).insert((MeshRenderer::default(), maps.clone()));
    p.state.active_scene_name = "Saved".into();
    p.state.active_scene_path = Some(project.0.join("assets/scenes/Saved.mscene.ron"));
    p.state.save_current_scene(&mut p.app);
    let mut scene = me_scene::format::load_scene_ron(p.state.active_scene_path.as_ref().unwrap()).unwrap();
    let row = scene.entities.iter_mut().find(|record| record.name == "Edit Target").unwrap();
    let saved = &row.mesh.as_ref().unwrap().maps;
    assert_eq!(saved.get(MaterialMap::Base), saved.get(MaterialMap::Normal));
    assert_eq!(saved.get(MaterialMap::Base).unwrap(), &TextureReference { path: "assets/New.png".into(), guid: Some(meta.guid) });
    assert_eq!(saved.orm, maps.orm);
    assert_eq!(p.app.world.get::<MaterialMaps>(p.entity), Some(&maps));
    row.mesh.as_mut().unwrap().maps = maps.clone();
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

use super::*;
use me_render::MeshRenderer;

fn fixture() -> (Probe, me_project::StagingDir, std::path::PathBuf, usize) {
    let mut p = Probe::new(360.0, "HeroSphere", None);
    p.state.fold_material = false;
    let (project, source) = isolated_identity_sprite(&mut p);
    for i in 0..25 {
        let dir = p.state.assets_root.join(format!("纹理{i:02}"));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("shared.png");
        std::fs::copy(&source, &file).unwrap();
        me_asset::AssetMeta::for_path(&p.state.rel_path(&file), me_asset::ImporterKind::TextureColor).write(&file).unwrap();
    }
    p.state.refresh_assets();
    // The index walks a stack of subdirectories. Use the last actual match
    // regardless of traversal order, so the legacy twelve-item menu cannot reach it.
    let index = p.state.asset_index.iter().rposition(|e| e.name == "shared.png").unwrap();
    let path = p.state.asset_index[index].path.clone();
    assert!(p.state.asset_index[..index].iter().filter(|e| !e.is_dir).count() > 12);
    let relative = p.state.rel_path(&path);
    p.state.custom_textures = vec![(relative.clone(), 17, false), (relative, 9, true)];
    (p, project, path, index)
}

fn mesh(p: &Probe) -> MeshRenderer { *p.app.world.get(p.entity).unwrap() }

fn search(p: &mut Probe, normal: bool) {
    p.click(if normal { "NormalTexPickBtn" } else { "AlbedoTexPickBtn" });
    assert!(crate::inspector_2d::sprite_browser::active(&p.state));
    let query = p.state.custom_textures[0].0.trim_start_matches("assets/").to_uppercase();
    assert!(query.contains("纹理") && query.ends_with("/SHARED.PNG"));
    let query = if normal { format!(" SHARED.PNG  {} ", query.split_once('/').unwrap().0) } else { query };
    p.key(KeyCode::KeyT, ModifiersState::empty(), Some(&query));
}

fn hit(p: &mut Probe, id: &str) {
    let tree = p.tree();
    p.click_point(&tree, center(rect(&tree, id)), id);
}

#[test]
fn texture_browser_base_normal_same_filename_scene_clear_and_undo() {
    let (mut p, _project, path, index) = fixture();
    let before = mesh(&p);
    let history = p.history();
    search(&mut p, false);
    let tree = p.tree();
    let id = format!("PickAlbTex_Asset_{index}");
    let thumb = node(&tree, &format!("{id}::thumbnail"));
    let WidgetKind::ViewportSlot { view_id, title } = &thumb.kind else { panic!("missing preview") };
    assert_eq!(*view_id, crate::project_panel::thumbnails::picker_id(0));
    assert_eq!(Path::new(title), path);
    assert_eq!(node(&tree, &id).accessible_label.as_deref(), Some(p.state.custom_textures[0].0.as_str()));
    p.click_point(&tree, center(rect(&tree, &id)), &id);
    assert_eq!(mesh(&p).albedo_tex, 17);
    let reference = p.app.world.get::<me_scene::MeshTextureRefs>(p.entity).unwrap().base.clone().unwrap();
    assert_eq!(reference.path, p.state.rel_path(&path));
    assert_eq!(reference.guid, p.state.asset_refresh.sprite_guid(index));
    assert!(reference.guid.is_some());
    assert_eq!(mesh(&p).normal_tex, before.normal_tex);
    assert_eq!(p.history().0, history.0 + 1);
    search(&mut p, true);
    p.tap(KeyCode::Enter);
    assert!(!crate::inspector_2d::sprite_browser::active(&p.state));
    assert_eq!(mesh(&p).normal_tex, 9);
    assert_eq!(mesh(&p).albedo_tex, 17);
    assert_eq!(p.app.world.get::<me_scene::MeshTextureRefs>(p.entity).unwrap().normal.as_ref(), Some(&reference));
    p.click("AlbedoTexPickBtn");
    hit(&mut p, "SpriteBrowserScene");
    let scene = p.tree();
    assert_eq!(scene.iter().filter(|(_, n)| n.name.starts_with("PickAlbTex_Asset_") && n.name.ends_with("::thumbnail")).count(), 1);
    assert!(crate::workspace::find_rect(&scene, &id).is_some());
    hit(&mut p, "PickAlbTex_None");
    assert_eq!(mesh(&p).albedo_tex, 0);
    assert_eq!(p.app.world.get::<me_scene::MeshTextureRefs>(p.entity).unwrap().base, None);
    assert_eq!(mesh(&p).normal_tex, 9);
    assert_eq!(p.history().0, history.0 + 3);
    for _ in 0..3 { p.state.undo(&mut p.app).unwrap(); }
    assert!(p.app.world.get::<me_scene::MeshTextureRefs>(p.entity).is_none());
    assert_eq!((mesh(&p).albedo_tex, mesh(&p).normal_tex), (before.albedo_tex, before.normal_tex));
}

#[test]
fn texture_browser_clear_and_external_retarget_check_the_unbound_source() {
    let (mut p, _project, path, index) = fixture();
    let source = me_scene::MeshTextureRef { path: p.state.rel_path(&path), guid: p.state.asset_refresh.sprite_guid(index) };
    p.app.world.get_mut::<MeshRenderer>(p.entity).unwrap().albedo_tex = 0;
    p.app.world.entity_mut(p.entity).insert(me_scene::MeshTextureRefs { base: Some(source.clone()), normal: None, ..Default::default() });
    let history = p.history();
    p.click("AlbedoTexPickBtn");
    hit(&mut p, "SpriteBrowserScene");
    assert!(crate::workspace::find_rect(&p.tree(), &format!("PickAlbTex_Asset_{index}")).is_some());
    hit(&mut p, "PickAlbTex_None");
    assert_eq!(p.history().0, history.0 + 1);
    assert!(p.app.world.get::<me_scene::MeshTextureRefs>(p.entity).is_none());
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<me_scene::MeshTextureRefs>(p.entity).unwrap().base.as_ref(), Some(&source));
    let after = p.history();
    p.click("AlbedoTexPickBtn");
    let replacement = me_scene::MeshTextureRef { guid: None, path: "assets/sprite.png".into() };
    p.app.world.get_mut::<me_scene::MeshTextureRefs>(p.entity).unwrap().base = Some(replacement.clone());
    hit(&mut p, "PickAlbTex_None");
    assert_eq!(p.history(), after);
    assert_eq!(p.app.world.get::<me_scene::MeshTextureRefs>(p.entity).unwrap().base, Some(replacement));
}

#[test]
fn texture_browser_rejects_replaced_guid_rescan_old_owner_and_overwritten_layer() {
    let (mut p, _project, path, index) = fixture();
    let before = mesh(&p);
    let history = p.history();
    search(&mut p, false);
    let old = p.tree();
    let id = format!("PickAlbTex_Asset_{index}");
    let point = center(rect(&old, &id));
    me_asset::AssetMeta::for_path("assets/replaced.png", me_asset::ImporterKind::TextureColor).write(&path).unwrap();
    p.click_point(&old, point, &id);
    assert_eq!(p.history(), history);
    assert_eq!(mesh(&p).albedo_tex, before.albedo_tex);
    p.state.refresh_assets();
    search(&mut p, false);
    let _ = p.tree();
    p.click_point(&old, point, &id);
    assert!(crate::inspector_2d::sprite_browser::active(&p.state));
    p.state.refresh_assets();
    p.tap(KeyCode::Enter);
    assert_eq!(p.history(), history);
    search(&mut p, true);
    p.app.world.get_mut::<MeshRenderer>(p.entity).unwrap().normal_tex = 11;
    p.tap(KeyCode::Enter);
    assert_eq!(mesh(&p).normal_tex, 11);
    search(&mut p, false);
    let current = p.tree();
    p.state.select_by_name(&mut p.app, "AccentCube");
    let other = p.state.selected.unwrap();
    assert_ne!(other, p.entity);
    let orig = p.app.world.get::<MeshRenderer>(other).unwrap().albedo_tex;
    p.click_point(&current, center(rect(&current, &id)), &id);
    assert_eq!(p.app.world.get::<MeshRenderer>(other).unwrap().albedo_tex, orig);
    assert_eq!(mesh(&p).albedo_tex, before.albedo_tex);
    assert_eq!(p.history(), history);
}

#[test]
fn texture_browser_ten_thousand_rows_use_only_visible_slots_and_fit_small_windows() {
    let (mut p, _project, _path, _) = fixture();
    for i in 0..10_000 {
        let name = format!("virtual_{i}.png");
        p.state.asset_index.push(crate::state::DiskAssetEntry { path: p.state.assets_root.join(&name), name, is_dir: false, ext: "png".into() });
    }
    p.click("AlbedoTexPickBtn");
    let tree = p.tree();
    let thumbs = tree.iter().filter(|(_, n)| n.name.starts_with("PickAlbTex_Asset_") && n.name.ends_with("::thumbnail")).count();
    assert!((1..=21).contains(&thumbs));
    p.tap(KeyCode::Tab);
    p.tap(KeyCode::End);
    assert!(crate::workspace::find_rect(&p.tree(), &format!("PickAlbTex_Asset_{}", p.state.asset_index.len() - 1)).is_some());
    p.size = [240.0, 188.0];
    let tree = p.tree();
    let pop = rect(&tree, "SpriteBrowser");
    assert!(bottom(pop) <= p.size[1] && pop.x + pop.width <= p.size[0]);
    for id in ["SpriteBrowserClose", "SpriteBrowserScene", "CanvasPickerNext", "SpriteBrowserSearch", "SpriteGrid", "SpriteBrowser::path"] {
        let r = rect(&tree, id);
        assert!(r.width > 0.0 && r.height > 0.0 && r.x >= pop.x && r.x + r.width <= pop.x + pop.width && bottom(r) <= bottom(pop), "{id} {r:?} {pop:?}");
    }
    p.tap(KeyCode::Escape);
    assert!(!crate::inspector_2d::sprite_browser::active(&p.state));
}

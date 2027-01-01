use super::{assert_in_panel, capture_panel, commit_text, rect_of};
use crate::headless_canvas::{Verification, auto_layout::{center, click, key, node, redo, reveal, undo}, component_inspectors_extended::inspector_width, find_named_rect};
use me_ui::{DockNode, DockTab, SplitAxis};
use std::path::Path;
use winit::{event::ElementState::{Pressed, Released}, keyboard::{KeyCode, ModifiersState}};

pub(super) fn texture_roundtrip(mut editor: Verification, output: &Path) {
    use crate::asset_db::{MaterialMap, MaterialMapUi};
    use me_asset::{AssetMeta, ImporterKind};
    use me_render::MeshRenderer;
    let project = output.canonicalize().unwrap().join("texture-project");
    let source = project.join("assets/Stone/Surface.png");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 160, 224, 255])).save(&source).unwrap();
    AssetMeta::for_path("assets/Stone/Surface.png", ImporterKind::TextureColor).write(&source).unwrap();
    editor.state.project_root = project.clone();
    editor.state.open_project_assets_dir(project.join("assets"));
    let entity = editor.state.selected.unwrap();
    save_texture_scene(&mut editor, &project, "Control.mscene.ron");
    for map in MaterialMap::ALL {
        click(&mut editor, map.button());
        editor.controls.handle_ime_commit("stone surface", &mut editor.state);
        if map == MaterialMap::Base { editor.capture(&output.join("TexturePicker.png")).unwrap(); }
        key(&mut editor, KeyCode::Enter, ModifiersState::empty());
        assert!(!crate::inspector_2d::sprite_browser::active(&editor.state), "{} picker still open after Enter", map.button());
        assert!(map.layer(editor.app.world.get::<MeshRenderer>(entity).unwrap()) > 0, "{} did not apply the texture", map.button());
    }
    let assigned = *editor.app.world.get::<MeshRenderer>(entity).unwrap();
    let assigned_maps = editor.app.world.get::<me_scene::MaterialMaps>(entity).unwrap().clone();
    let guid = AssetMeta::read(&source, "", ImporterKind::TextureColor).unwrap().guid;
    for map in MaterialMap::ALL {
        let texture = assigned_maps.get_map(map).unwrap();
        assert_eq!((texture.path.as_str(), texture.guid), ("assets/Stone/Surface.png", Some(guid)));
    }
    let scenes = ["Material.mscene.ron", "Material.mscene.bin"];
    for name in scenes { save_texture_scene(&mut editor, &project, name); }
    click(&mut editor, "SaveMatAssetBtn");
    let mat = editor.state.selected_asset.clone().unwrap();
    assert!(AssetMeta::sidecar_path(&mat).is_file());
    let twins = [editor.entity("AccentCube"), entity];
    editor.state.select_entities(crate::selection::Selection::group(twins.to_vec()), &editor.app);
    for map in MaterialMap::ALL { click(&mut editor, map.button()); key(&mut editor, KeyCode::Enter, ModifiersState::empty()); }
    let meshes = |e: &Verification| twins.map(|id| *e.app.world.get::<MeshRenderer>(id).unwrap());
    let maps = |e: &Verification| twins.map(|id| e.app.world.get::<me_scene::MaterialMaps>(id).cloned().unwrap_or_default());
    let (before, cleared) = (meshes(&editor), maps(&editor));
    assert!(cleared.iter().all(|m| *m == me_scene::MaterialMaps::default()));
    commit_text(&mut editor, "MaterialPickBtn", "materials herosphere");
    // The picker and material importer can allocate different GPU layers for the same asset.
    let applied = meshes(&editor);
    let layers = |mesh: &MeshRenderer| MaterialMap::ALL.map(|map| map.layer(mesh));
    assert_eq!(layers(&applied[0]), layers(&applied[1]));
    for ((mesh, original), refs) in applied.into_iter().zip(before).zip(maps(&editor)) {
        assert_eq!(mesh.mesh_id, original.mesh_id);
        assert!(layers(&mesh).into_iter().all(|layer| layer > 0));
        assert_eq!(refs, assigned_maps);
    }
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!((meshes(&editor), maps(&editor)), (before, cleared));
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!((meshes(&editor), maps(&editor)), (applied, [assigned_maps.clone(), assigned_maps]));
    let shared = ["Shared.mscene.ron", "Shared.mscene.bin"];
    for name in shared { save_texture_scene(&mut editor, &project, name); }
    let (gpu, dimensions) = (editor.gpu.clone(), editor.dimensions);
    drop(editor);

    let moved = source.with_file_name("Moved.png");
    std::fs::rename(&source, &moved).unwrap();
    std::fs::rename(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&moved)).unwrap();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(&source).unwrap();
    AssetMeta::for_path("assets/Decoy.png", ImporterKind::TextureColor).write(&source).unwrap();
    for name in scenes.into_iter().chain(shared) { reopen_texture_scene(Verification::with_gpu(&project, dimensions, gpu.clone()), &project, name, output); }
    let mut reopened = Verification::with_gpu(&project, dimensions, gpu);
    let target = reopened.entity("HeroSphere");
    reopened.state.select_entity(Some(target), &reopened.app);
    reopened.state.show_material_preview = false;
    reopened.app.world.entity_mut(target).insert(MeshRenderer::default());
    assert_ne!(reopened.compositor.scene_renderer.upload_albedo_rgba(1, 1, &[255; 4]), 0);
    click(&mut reopened, "MaterialPickBtn");
    reopened.controls.handle_ime_commit("materials herosphere", &mut reopened.state);
    reopened.capture(&output.join("MaterialPicker.png")).unwrap();
    key(&mut reopened, KeyCode::Enter, ModifiersState::empty());
    let loaded = *reopened.app.world.get::<MeshRenderer>(target).unwrap();
    let loaded_maps = reopened.app.world.get::<me_scene::MaterialMaps>(target).unwrap();
    assert_ne!(assigned.albedo_tex, loaded.albedo_tex);
    for map in MaterialMap::ALL {
        assert!(map.layer(&loaded) > 0);
        assert_eq!(loaded_maps.get_map(map).unwrap().path, "assets/Stone/Moved.png");
    }
    assert_eq!(loaded_maps.base.as_ref().unwrap().guid, AssetMeta::read(&moved, "", ImporterKind::TextureColor).ok().map(|meta| meta.guid));
    assert_eq!(loaded.base_color, assigned.base_color);
    reopened.state.undo(&mut reopened.app).unwrap();
    assert_eq!(reopened.app.world.get::<MeshRenderer>(target), Some(&MeshRenderer::default()));
    reopened.state.redo(&mut reopened.app).unwrap();
    assert_eq!(reopened.app.world.get::<MeshRenderer>(target), Some(&loaded));
    verify_material_drops(&mut reopened, &mat, &source, output);
    verify_material_asset(&mut reopened, &mat, &source, output);
}

fn save_texture_scene(editor: &mut Verification, project: &Path, name: &str) {
    let path = project.join("assets/scenes").join(name);
    editor.state.active_scene_name = name.into();
    editor.state.active_scene_path = Some(path.clone());
    editor.state.save_current_scene(&mut editor.app);
    assert!(!editor.state.scene_dirty && path.is_file() && me_asset::AssetMeta::sidecar_path(&path).is_file());
}

fn reopen_texture_scene(mut editor: Verification, project: &Path, name: &str, output: &Path) {
    use me_render::{MeshRenderer, SceneRenderer};
    use me_scene::{MaterialMap, MaterialMaps};
    let scene = project.join("assets/scenes").join(name);
    let renderer = &mut editor.compositor.scene_renderer;
    for upload in [SceneRenderer::upload_albedo_rgba, SceneRenderer::upload_normal_rgba, SceneRenderer::upload_orm_rgba, SceneRenderer::upload_emissive_rgba] {
        assert_eq!(upload(renderer, 1, 1, &[255; 4]), 1);
    }
    editor.state.try_load_mscene_path_into_viewport(&scene, &mut editor.app, Some(renderer)).unwrap();
    let entity = editor.entity("HeroSphere");
    editor.state.select_entity(Some(entity), &editor.app);
    editor.state.show_material_preview = false;
    let layers = |e: &Verification, id| { let mesh = e.app.world.get::<MeshRenderer>(id).unwrap(); MaterialMap::ALL.map(|map| map.layer(mesh)) };
    let maps = editor.app.world.get::<MaterialMaps>(entity).unwrap().clone();
    for map in MaterialMap::ALL {
        let authored = maps.get_map(map).unwrap();
        assert_eq!(authored.path, "assets/Stone/Surface.png");
        assert_eq!(editor.state.project_textures.resolved(authored).path, "assets/Stone/Moved.png");
    }
    assert_eq!(layers(&editor, entity), [2; 4]);
    assert!(!editor.state.scene_dirty && !editor.state.sync_project_textures(&mut editor.app, &mut editor.compositor.scene_renderer));
    if name.starts_with("Shared.") {
        let cube = editor.entity("AccentCube");
        assert_eq!((layers(&editor, cube), editor.app.world.get::<MaterialMaps>(cube)), ([2; 4], Some(&maps)));
        editor.state.select_entities(crate::selection::Selection::group(vec![cube, entity]), &editor.app);
        let tree = reveal(&mut editor, "Scrub_UvOff_Y");
        editor.capture_tree(&tree, None, &output.join(format!("Restored-{name}.png"))).unwrap();
        println!("{name}: two meshes share all four moved texture references after reopen");
        return;
    }
    if name.ends_with(".ron") {
        let tree = reveal(&mut editor, "EmissionTexPickBtn");
        editor.capture_tree(&tree, None, &output.join("SceneRestored.png")).unwrap();
        let (duplicate, moved) = (project.join("assets/Stone/Duplicate.png"), project.join("assets/Stone/Moved.png"));
        let sidecar = me_asset::AssetMeta::sidecar_path;
        std::fs::copy(&moved, &duplicate).unwrap();
        std::fs::copy(sidecar(&moved), sidecar(&duplicate)).unwrap();
        editor.state.refresh_assets();
        let (changed, warnings) = editor.state.project_textures.sync(&mut editor.app.world, project, &mut editor.compositor.scene_renderer);
        assert!(changed && warnings.len() == 1, "{warnings:?}");
        for warning in warnings { editor.state.log("WARN", warning); }
        assert_eq!((layers(&editor, entity), editor.app.world.get::<MaterialMaps>(entity)), ([0; 4], Some(&maps)));
        let (changed, warnings) = editor.state.project_textures.sync(&mut editor.app.world, project, &mut editor.compositor.scene_renderer);
        assert!(!changed && warnings.is_empty());
        let tree = reveal(&mut editor, "EmissionTexPickBtn");
        editor.capture_tree(&tree, None, &output.join("SceneMissing.png")).unwrap();
        std::fs::remove_file(sidecar(&duplicate)).unwrap();
        std::fs::remove_file(duplicate).unwrap();
        editor.state.refresh_assets();
        assert!(editor.state.sync_project_textures(&mut editor.app, &mut editor.compositor.scene_renderer));
        assert_eq!(layers(&editor, entity), [2; 4]);
        let renamed = moved.with_file_name("AfterReset.png");
        std::fs::rename(&moved, &renamed).unwrap();
        std::fs::rename(sidecar(&moved), sidecar(&renamed)).unwrap();
        editor.compositor.scene_renderer.clear_custom_assets();
        assert!(editor.state.sync_project_textures(&mut editor.app, &mut editor.compositor.scene_renderer));
        assert_eq!(layers(&editor, entity), [1; 4]);
        let base = maps.get_map(MaterialMap::Base).unwrap();
        assert_eq!(editor.state.project_textures.resolved(base).path, "assets/Stone/AfterReset.png");
        assert!(editor.state.project_textures.load(project, base.clone(), MaterialMap::Base, None).is_err());
        std::fs::rename(&renamed, &moved).unwrap();
        std::fs::rename(sidecar(&renamed), sidecar(&moved)).unwrap();
    } else {
        editor.state.enter_play_mode(&mut editor.app);
        assert!(editor.state.is_playing);
        editor.state.exit_play_mode(&mut editor.app);
        let restored = editor.entity("HeroSphere");
        editor.state.sync_project_textures(&mut editor.app, &mut editor.compositor.scene_renderer);
        assert_eq!((editor.app.world.get::<MaterialMaps>(restored), layers(&editor, restored)), (Some(&maps), [2; 4]));
    }
    println!("{name}: all four moved maps resolved in fresh renderer, no material asset opened");
}

fn project_item(editor: &mut Verification, path: &Path) -> [f32; 2] {
    editor.state.open_folder(path.parent().unwrap().into());
    let index = editor.state.project_items().iter().position(|a| a.path == path).unwrap();
    let id = format!("ProjItem_{index}");
    let tree = editor.tree();
    let [x, y] = center(rect_of(&tree, &id));
    assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
    [x, y]
}

fn drag_item(editor: &mut Verification, path: &Path, target: [f32; 2]) {
    let start = project_item(editor, path);
    editor.pointer(start, Pressed);
    editor.pointer(target, Released);
}

fn verify_material_drops(editor: &mut Verification, mat: &Path, source: &Path, output: &Path) {
    use crate::asset_db::{MaterialMap, MaterialMapUi};
    use me_render::MeshRenderer;
    use me_scene::MaterialMaps;
    let e = editor.entity("HeroSphere");
    let original = editor.app.world.get::<MaterialMaps>(e).unwrap().clone();
    for (path, id) in MaterialMap::ALL.map(|map| (source, map.button())).into_iter().chain([(mat, "MaterialPickBtn")]) {
        let start = project_item(editor, path);
        let target = center(rect_of(&reveal(editor, id), id));
        editor.pointer(start, Pressed);
        editor.move_cursor(target);
        let tree = editor.tree();
        let field = node(&tree, id);
        assert_eq!((field.style.border_width, field.style.border_color), (2.0, crate::theme_ext::pk::OK), "{id}");
        if id == MaterialMap::Base.button() { editor.capture_tree(&tree, None, &output.join("TextureDrag.png")).unwrap(); }
        editor.pointer(target, Released);
        assert!(editor.state.material_drag.is_none());
        let maps = editor.app.world.get::<MaterialMaps>(e).unwrap();
        if let Some(map) = MaterialMap::ALL.into_iter().find(|map| map.button() == id) {
            assert_eq!(maps.get_map(map).unwrap().path, "assets/Stone/Surface.png");
            assert_ne!(maps.get_map(map).unwrap().guid, original.get_map(map).unwrap().guid);
        } else {
            assert_eq!(maps, &original);
            editor.state.undo(&mut editor.app).unwrap();
            let changed = editor.app.world.get::<MaterialMaps>(e).unwrap();
            assert!(MaterialMap::ALL.into_iter().all(|map| changed.get_map(map).unwrap().path == "assets/Stone/Surface.png"));
            editor.state.redo(&mut editor.app).unwrap();
        }
    }
    let cube = editor.entity("AccentCube");
    let before = *editor.app.world.get::<MeshRenderer>(cube).unwrap();
    let tree = editor.tree();
    let row = center(rect_of(&tree, &format!("EntityRow_{}", cube.to_bits())));
    let viewport = rect_of(&tree, "scene_view");
    let position = editor.app.world.get::<me_ecs::WorldTransform>(cube).unwrap().translation();
    let camera = editor.state.build_scene_camera(viewport.width / viewport.height);
    let clip = camera.proj * camera.view * position.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    let projected = [viewport.x + (1.0 + ndc.x) * viewport.width * 0.5, viewport.y + (1.0 - ndc.y) * viewport.height * 0.5];
    for target in [row, projected] {
        drag_item(editor, mat, target);
        assert_eq!((editor.state.selected, editor.app.world.get::<MaterialMaps>(cube)), (Some(e), Some(&original)), "drop at {target:?}, {}", editor.state.status_message);
        assert_eq!(editor.app.world.get::<MeshRenderer>(cube).unwrap().mesh_id, before.mesh_id);
        editor.state.undo(&mut editor.app).unwrap();
        assert_eq!((editor.app.world.get::<MeshRenderer>(cube), editor.app.world.get::<MaterialMaps>(cube)), (Some(&before), None));
    }
    editor.state.locked_entities.insert(cube.to_bits());
    drag_item(editor, mat, row);
    editor.state.locked_entities.remove(&cube.to_bits());
    assert_eq!(editor.app.world.get::<MeshRenderer>(cube), Some(&before));
    editor.state.select_entity(Some(cube), &editor.app);
    let start = project_item(editor, mat);
    editor.click_position(start);
    assert_eq!((editor.state.selected_asset.as_deref(), editor.app.world.get::<MeshRenderer>(cube)), (Some(mat), Some(&before)));
    editor.click_position(start);
    assert_eq!(editor.app.world.get::<MaterialMaps>(cube), Some(&original));
    println!("Project input: click, double-click, 4 texture fields, Element 0, Hierarchy and Scene mesh drop, undo and redo verified");
}

fn verify_material_asset(editor: &mut Verification, mat: &Path, source: &Path, output: &Path) {
    use crate::asset_db::{MaterialMap, MaterialMapUi, material_inspector as asset};
    use me_render::MeshRenderer;
    let cube = editor.entity("AccentCube");
    let (before, original) = (*editor.app.world.get::<MeshRenderer>(cube).unwrap(), std::fs::read(mat).unwrap());
    assert_eq!(asset::path(&editor.state), Some(mat));
    let sync = |e: &mut Verification| { e.state.sync_project_textures(&mut e.app, &mut e.compositor.scene_renderer); asset::preview(&e.state).unwrap() };
    let initial = sync(editor);
    assert!(initial.albedo_tex == before.albedo_tex && initial.albedo_tex != 0);
    click(editor, "MatDoubleSidedToggle");
    assert_ne!(sync(editor).double_sided, initial.double_sided);
    let id = MaterialMap::Base.button();
    let point = center(rect_of(&reveal(editor, id), id));
    drag_item(editor, source, point);
    let changed = sync(editor);
    assert!(changed.albedo_tex != 0 && changed.albedo_tex != initial.albedo_tex);
    undo(editor);
    assert_eq!(sync(editor).albedo_tex, initial.albedo_tex);
    redo(editor);
    assert_eq!((sync(editor), std::fs::read(mat).unwrap().as_slice(), editor.app.world.get::<MeshRenderer>(cube)), (changed, original.as_slice(), Some(&before)));
    editor.state.show_material_preview = true;
    editor.state.preview_mode = crate::state::PreviewMode::Material;
    editor.state.insp_scroll = 0.0;
    editor.capture(&output.join("MaterialAsset.png")).unwrap();
    for width in [200.0, 320.0, 440.0] {
        inspector_width(editor, width);
        let tree = editor.tree();
        let (panel, footer) = (rect_of(&tree, "InspectorOuter"), rect_of(&tree, "PreviewFooter"));
        assert!(footer.y + footer.height <= panel.y + panel.height + 0.5, "{footer:?} in {panel:?}");
        let mode_ids = ["PreviewMode_Mesh", "PreviewMode_Mat", "PrevShade_Lit", "PrevShade_Wire", "PrevShade_Norm", "PrevResetOrbitBtn"];
        assert_in_panel(&tree, panel, &mode_ids, 0.0, "preview");
        for id in mode_ids {
            let [x, y] = center(rect_of(&tree, id));
            assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
        }
        assert_in_panel(&tree, panel, &["MaterialAssetApply", "MaterialAssetRevert", "MaterialAssetUse", "MaterialAssetSaveAs", "Slider_Metallic_Val", "AlbedoTexPickBtn"], 40.0, "material asset");
        capture_panel(editor, &tree, panel, output, &format!("MaterialAsset-{width}"));
    }
    click(editor, "MaterialAssetApply");
    assert_ne!(std::fs::read(mat).unwrap(), original, "{}", editor.state.status_message);
    click(editor, "MatDoubleSidedToggle");
    click(editor, "MaterialAssetRevert");
    assert_eq!((sync(editor), editor.app.world.get::<MeshRenderer>(cube)), (changed, Some(&before)));
    click(editor, "MaterialAssetUse");
    let mesh = editor.app.world.get::<MeshRenderer>(cube).unwrap();
    assert_eq!((mesh.mesh_id, mesh.double_sided, mesh.albedo_tex), (before.mesh_id, changed.double_sided, changed.albedo_tex));
    undo(editor);
    assert_eq!(editor.app.world.get::<MeshRenderer>(cube), Some(&before));
    println!("Project material: isolated draft and preview, drop, undo, redo, apply, reload, copy and scene undo verified");
}

pub(super) fn verify_timeline(editor: &mut Verification, mesh: me_ecs::Entity, output: &Path) {
    use crate::timeline_panel::preview;
    use me_anim::TimelinePlayer;
    use me_base::{Quat, Vec3};
    use me_ecs::LocalTransform;
    let previous = editor.app.world.entity_mut(mesh).take::<TimelinePlayer>();
    let before = *editor.app.world.get::<LocalTransform>(mesh).unwrap();
    let clip = TimelinePlayer {
        duration: 4.0, time: 1.0, looping: true,
        translation_keys: vec![(0.0, Vec3::ZERO), (1.0, Vec3::new(-1.25, 0.75, 0.0)), (2.5, Vec3::new(1.5, 1.25, -0.25)), (4.0, Vec3::ZERO)],
        rotation_keys: vec![(0.0, Quat::IDENTITY), (2.0, Quat::from_rotation_y(1.0)), (4.0, Quat::IDENTITY)],
        scale_keys: vec![(0.0, Vec3::ONE), (2.0, Vec3::splat(1.25)), (4.0, Vec3::ONE)], ..Default::default()
    };
    editor.app.world.entity_mut(mesh).insert(clip.clone());
    editor.state.select_entity(Some(mesh), &editor.app);
    click(editor, "TlOpenWindow");
    let tabs = |id| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
    let dock = |h, v| DockNode::Split { axis: SplitAxis::Horizontal, ratio: h, first: Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: v, first: tabs("scene_view"), second: tabs("timeline") }), second: tabs("inspector") };
    editor.state.dock.main = dock(0.78, 0.59);
    editor.state.insp_scroll = 0.0;
    click(editor, "TlExpandPosBtn");
    click(editor, "TlKey_0_1");
    let tree = editor.tree();
    editor.capture_tree(&tree, None, &output.join("Dopesheet.png")).unwrap();
    click(editor, "TlTransportPlay");
    preview::advance(&mut editor.state, &editor.app, 0.875);
    click(editor, "TlView_Curves");
    assert!(preview::current(&editor.state).unwrap().running);
    let tree = editor.tree();
    let image = editor.capture_tree(&tree, None, &output.join("TimelineCurves.png")).unwrap();
    let lane = find_named_rect(&tree, "TlLane_0").unwrap();
    let plot = image::imageops::crop_imm(&image, lane.x as u32, lane.y as u32, lane.width as u32, lane.height as u32).to_image();
    for axis in 0..3 {
        let columns = (0..plot.width()).filter(|&x| (0..plot.height()).any(|y| { let p = plot.get_pixel(x, y); p[axis] > p[(axis + 1) % 3].max(p[(axis + 2) % 3]).saturating_add(45) })).count();
        assert!(columns as f32 > lane.width * 0.5, "Missing curve {axis}: only {columns} visible columns");
    }
    let wide = editor.state.dock.main.clone();
    editor.state.dock.main = dock(0.20, 0.72);
    let tree = editor.tree();
    editor.capture_tree(&tree, None, &output.join("TimelineCompact.png")).unwrap();
    editor.state.dock.main = wide;
    click(editor, "TlTransportPlay");
    assert_eq!((preview::current(&editor.state).unwrap().time, editor.app.world.get::<LocalTransform>(mesh), editor.app.world.get::<TimelinePlayer>(mesh)), (1.875, Some(&before), Some(&clip)));
    click(editor, "TlAddKeyBtn");
    assert_eq!(editor.app.world.get::<TimelinePlayer>(mesh).unwrap().translation_keys[2].0, 1.875);
    undo(editor);
    assert_eq!((editor.app.world.get::<TimelinePlayer>(mesh), editor.app.world.get::<LocalTransform>(mesh)), (Some(&clip), Some(&before)));
    editor.app.world.entity_mut(mesh).remove::<TimelinePlayer>();
    if let Some(old) = previous { editor.app.world.entity_mut(mesh).insert(old); }
    inspector_width(editor, 440.0);
    println!("Timeline: isolated GPU transport, curve and dopesheet view, key at preview position and pose undo verified");
}

//! Material asset editing is independent of both selection and scene history.
use super::*;
use crate::asset_db::material_inspector as asset;

fn inspect(p: &mut Probe, path: &Path) {
    p.state.focus_panel = FocusPanel::Project;
    crate::control_actions::inspect_asset(&mut p.state, path.to_owned());
    assert_eq!(asset::path(&p.state), Some(path));
}

fn value(p: &Probe) -> MeshRenderer { asset::preview(&p.state).unwrap() }

fn shortcut(p: &mut Probe, code: KeyCode) { p.key(code, ModifiersState::CONTROL, None); }

#[test]
fn material_asset_without_selection_edits_numbers_shader_color_and_history() {
    let mut p = Probe::empty(200.0);
    let _project = p.project();
    p.state.select_entity(None, &p.app);
    p.state.create_asset_file("material");
    let file = p.state.selected_asset.clone().unwrap();
    let original = fs::read(&file).unwrap();
    let sidecar = AssetMeta::sidecar_path(&file);
    let meta = fs::read(&sidecar).unwrap();
    let initial = value(&p);
    let log = p.history();
    p.click("MatTransparentToggle");
    assert!(value(&p).transparent);
    shortcut(&mut p, KeyCode::KeyZ);
    assert_eq!(value(&p), initial);
    shortcut(&mut p, KeyCode::KeyY);
    p.menu("CycleShaderBtn", "Shader_2");
    assert_eq!(value(&p).shading_model, 2);
    p.menu("OpenColor_Base", "ColorSwatch_5");
    p.tap(KeyCode::Escape);
    assert_eq!(value(&p).base_color, crate::color_picker::SWATCHES[5]);
    for (id, draft) in [("Slider_Metallic_Val", "0.625"), ("Scrub_UvOff_X", "-1.25")] {
        p.click(id);
        p.replace_number(draft);
        p.tap(KeyCode::Enter);
    }
    assert_eq!(value(&p).metallic, 0.625);
    assert_eq!(value(&p).uv_offset[0], -1.25);
    let changed = value(&p);
    let start = p.press("Slider_Roughness");
    p.drag(start, 15.0);
    assert_ne!(value(&p).roughness, changed.roughness);
    p.tap(KeyCode::Escape);
    p.release();
    assert_eq!(value(&p), changed);
    let start = p.press("Slider_Roughness");
    for dx in [3.0, 7.0, 15.0] { p.drag(start, dx); }
    p.release();
    assert_ne!(value(&p).roughness, changed.roughness);
    shortcut(&mut p, KeyCode::KeyZ);
    assert_eq!(value(&p), changed);
    assert_eq!(fs::read(&file).unwrap(), original);
    shortcut(&mut p, KeyCode::KeyS);
    assert_ne!(fs::read(&file).unwrap(), original, "{}", p.state.status_message);
    assert_eq!(fs::read(sidecar).unwrap(), meta);
    p.click("MatDoubleSidedToggle");
    p.click("MaterialAssetRevert");
    assert_eq!(value(&p), changed);
    assert_eq!(p.history(), (log.0 + 1, 0));
    assert!(!p.state.scene_dirty && p.state.selected.is_none());
}

#[test]
fn material_asset_draft_survives_switch_and_rename_and_refuses_external_writes() {
    let mut p = Probe::empty(320.0);
    let _project = p.project();
    p.state.create_asset_file("material");
    let file = p.state.selected_asset.clone().unwrap();
    let sidecar = AssetMeta::sidecar_path(&file);
    let original = fs::read_to_string(&file).unwrap();
    let guid = |path: &Path| AssetMeta::read(path, "", ImporterKind::Material).unwrap().guid;
    let id = guid(&file);
    p.click("MatDoubleSidedToggle");
    p.state.duplicate_selected_asset();
    let copy = p.state.selected_asset.clone().unwrap();
    assert_eq!(copy.file_name().unwrap(), "NewMaterial_Copy1.mat.ron");
    assert_ne!(guid(&copy), id);
    assert!(!value(&p).double_sided);
    inspect(&mut p, &file);
    assert!(value(&p).double_sided);
    let edited = original.replace("metallic: 0.1", "metallic: 0.125");
    fs::write(&file, &edited).unwrap();
    p.state.refresh_assets();
    p.click("MaterialAssetApply");
    assert_eq!(fs::read_to_string(&file).unwrap(), edited);
    assert!(p.state.status_message.contains("changed on disk"));
    assert!(value(&p).double_sided);
    p.click("MaterialAssetRevert");
    assert_eq!(value(&p).metallic, 0.125);
    assert!(!value(&p).double_sided);
    p.click("MatTransparentToggle");
    let old_meta = fs::read(&sidecar).unwrap();
    fs::copy(AssetMeta::sidecar_path(&copy), &sidecar).unwrap();
    p.click("MaterialAssetApply");
    assert_eq!(fs::read_to_string(&file).unwrap(), edited);
    fs::write(&sidecar, &old_meta).unwrap();
    p.state.begin_rename_selected_asset();
    assert_eq!(p.state.asset_rename_draft, "NewMaterial");
    p.state.asset_rename_draft = "石材".into();
    assert!(p.state.commit_asset_rename());
    let renamed = file.with_file_name("石材.mat.ron");
    assert_eq!(guid(&renamed), id);
    assert!(value(&p).transparent);
    p.click("MaterialAssetApply");
    p.click("MaterialAssetRevert");
    assert!(value(&p).transparent);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&renamed)).unwrap(), old_meta);
    assert!(!file.exists() && !sidecar.exists());
}

#[test]
fn project_material_rename_history_uses_keyboard_and_edit_menu_without_discarding_the_draft() {
    let mut p = Probe::empty(320.0);
    let _project = p.project();
    p.state.create_asset_file("material");
    let file = p.state.selected_asset.clone().unwrap();
    let meta = fs::read(AssetMeta::sidecar_path(&file)).unwrap();
    p.click("MatTransparentToggle");
    p.state.focus_panel = FocusPanel::Project;
    p.state.begin_rename_selected_asset();
    p.state.asset_rename_draft = "RenamedMaterial".into();
    p.tap(KeyCode::Enter);
    let renamed = file.with_file_name("RenamedMaterial.mat.ron");
    assert!(renamed.is_file() && !file.exists());
    assert!(value(&p).transparent);

    shortcut(&mut p, KeyCode::KeyZ);
    assert!(file.is_file() && !renamed.exists());
    assert!(value(&p).transparent);
    p.click("Menu_Edit");
    assert!(p.tree().iter().any(|(_, node)| matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text == "Redo Rename Asset")));
    p.click("RedoButton");
    assert!(renamed.is_file() && !file.exists());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&renamed)).unwrap(), meta);

    p.state.focus_panel = FocusPanel::Inspector;
    shortcut(&mut p, KeyCode::KeyZ);
    assert!(renamed.is_file());
    assert!(!value(&p).transparent);
}

#[test]
fn texture_drop_only_updates_the_asset_until_copied_to_an_unlocked_mesh() {
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let file = project.0.join("assets/Test.png");
    image::RgbaImage::new(1, 1).save(&file).unwrap();
    let meta = AssetMeta::for_path("assets/Test.png", ImporterKind::TextureColor);
    meta.write(&file).unwrap();
    let before = MeshRenderer { mesh_id: 3, receive_shadows: false, ..Default::default() };
    p.app.world.entity_mut(p.entity).insert(before);
    p.state.apply_layout(crate::state::EditorLayout::Default);
    p.state.create_asset_file("material");
    let material = p.state.selected_asset.clone().unwrap();
    let disk = fs::read(&material).unwrap();
    let history = p.history();
    p.cache_layer("assets/Test.png".into(), 15, MaterialMap::Base);
    project_drag(&mut p, &file, MaterialMap::Base.button());
    p.release();
    assert_eq!(asset::maps(&p.state).unwrap().get_map(MaterialMap::Base).unwrap().guid, Some(meta.guid));
    shortcut(&mut p, KeyCode::KeyZ);
    assert!(asset::maps(&p.state).unwrap().get_map(MaterialMap::Base).is_none());
    shortcut(&mut p, KeyCode::KeyY);
    p.state.locked_entities.insert(p.entity.to_bits());
    p.command("MaterialAssetUse");
    assert_eq!(p.mesh(), before);
    assert_eq!(p.history(), history);
    assert_eq!(fs::read(&material).unwrap(), disk);
    p.state.locked_entities.clear();
    p.click("MaterialAssetUse");
    assert_eq!(p.history(), (history.0 + 1, 0));
    assert_eq!(p.mesh().albedo_tex, 15);
    assert_eq!(p.mesh().mesh_id, 3);
    assert!(!p.mesh().receive_shadows);
    p.undo();
    assert_eq!(p.mesh(), before);
    p.redo();
    assert_eq!(p.mesh().albedo_tex, 15);
    inspect(&mut p, &material);
    p.click("MaterialAssetApply");
    assert!(fs::read_to_string(&material).unwrap().contains("guid: Some("));
    p.click("MaterialAssetRevert");
    assert_eq!(asset::maps(&p.state).unwrap().get_map(MaterialMap::Base).unwrap().guid, Some(meta.guid));
}

#[test]
fn legacy_and_extended_materials_allow_safe_conversion_and_protect_the_original() {
    let mut p = Probe::empty(320.0);
    let project = p.project();
    let file = project.0.join("assets/Glass.mmat");
    let legacy = r#"{"shader":"toon","metallic":0.25,"custom":3}"#;
    fs::write(&file, legacy).unwrap();
    inspect(&mut p, &file);
    p.click("MatTransparentToggle");
    shortcut(&mut p, KeyCode::KeyS);
    assert_eq!(fs::read_to_string(&file).unwrap(), legacy);
    let saved = asset::path(&p.state).unwrap().to_owned();
    assert!(saved.ends_with("Glass.mat.ron"));
    assert!(AssetMeta::sidecar_path(&saved).exists());
    assert_eq!(value(&p).shading_model, 1);
    let extended = fs::read_to_string(&saved).unwrap().replacen('(', "(custom: 42,", 1);
    fs::write(&saved, &extended).unwrap();
    p.click("MaterialAssetRevert");
    p.click("MatDoubleSidedToggle");
    p.click("MaterialAssetApply");
    assert_eq!(fs::read_to_string(&saved).unwrap(), extended);
    assert!(p.state.status_message.contains("Unknown material"));
    let before = value(&p);
    fs::write(&saved, "broken").unwrap();
    p.click("MaterialAssetRevert");
    assert_eq!(value(&p), before);
    p.click("MaterialAssetSaveAs");
    assert_ne!(asset::path(&p.state), Some(saved.as_path()));
    assert_eq!(fs::read_to_string(&saved).unwrap(), "broken");
    assert_eq!(value(&p), before);
    inspect(&mut p, &saved);
    assert_eq!(value(&p), before);
    let broken = file.with_file_name("Broken.mat.ron");
    fs::write(&broken, "broken").unwrap();
    inspect(&mut p, &broken);
    assert!(!asset::active(&p.state));
    fs::write(&broken, &extended).unwrap();
    p.click("MaterialAssetRevert");
    assert!(asset::active(&p.state));
}

#[test]
fn switching_materials_during_pointer_and_numeric_edits_never_redirects_writes() {
    let mut p = Probe::empty(320.0);
    let _project = p.project();
    p.app.world.entity_mut(p.entity).insert(MeshRenderer::default());
    p.state.create_asset_file("material");
    let a = p.state.selected_asset.clone().unwrap();
    p.state.create_asset_file("material");
    let b = p.state.selected_asset.clone().unwrap();
    let before = value(&p);
    let history = p.history();
    for file in [Some(&a), None] {
        let start = p.press("Slider_Roughness");
        p.drag(start, 40.0);
        assert_ne!(value(&p), before);
        if let Some(file) = file { inspect(&mut p, file); }
        else { p.state.select_entity(Some(p.entity), &p.app); }
        p.drag(start, -30.0);
        p.release();
        assert_eq!(p.mesh(), MeshRenderer::default());
        if file.is_some() { assert_eq!(value(&p), before); }
        inspect(&mut p, &b);
        assert_eq!(value(&p), before);
    }
    p.click("Slider_Metallic_Val");
    p.replace_number("0.875");
    inspect(&mut p, &a);
    p.tap(KeyCode::Enter);
    assert_eq!(value(&p), before);
    let edited = fs::read_to_string(&a).unwrap().replace("metallic: 0.1", "metallic: 0.5");
    fs::write(&a, edited).unwrap();
    inspect(&mut p, &a);
    assert_eq!(value(&p).metallic, 0.5);
    assert_eq!(p.history(), history);
}

#[test]
fn copy_draft_to_selection_preserves_group_source_and_independent_undo() {
    let mut p = Probe::empty(320.0);
    let _project = p.project();
    let (a, b) = (p.entity, p.object("Second"));
    for (e, mesh_id) in [(a, 1), (b, 2)] { p.app.world.entity_mut(e).insert(MeshRenderer { mesh_id, ..Default::default() }); }
    inspect_group(&mut p, a, b);
    p.state.create_asset_file("material");
    let path = p.state.selected_asset.clone().unwrap();
    let disk = fs::read(&path).unwrap();
    p.click("Slider_Metallic_Val");
    p.replace_number("0.71");
    p.tap(KeyCode::Enter);
    let draft = value(&p);
    let meshes = |p: &Probe| [a, b].map(|e| *p.app.world.get::<MeshRenderer>(e).unwrap());
    let before = meshes(&p);
    p.state.locked_entities.insert(a.to_bits());
    assert!(!p.tree().iter().any(|(_, n)| n.name == "MaterialAssetUse"));
    p.command("MaterialAssetUse");
    assert_eq!(meshes(&p), before);
    assert_eq!(p.history(), (0, 0));
    p.state.locked_entities.clear();
    p.click("MaterialAssetUse");
    assert_eq!(p.state.inspected_entities(), [a, b]);
    assert_eq!(meshes(&p).map(|v| (v.mesh_id, v.metallic)), [(1, 0.71), (2, 0.71)]);
    assert_eq!(p.history(), (1, 0));
    p.undo();
    assert_eq!(meshes(&p), before);
    inspect(&mut p, &path);
    assert_eq!(value(&p), draft);
    shortcut(&mut p, KeyCode::KeyZ);
    assert_ne!(value(&p).metallic, 0.71);
    assert_eq!(meshes(&p), before);
    assert_eq!(fs::read(&path).unwrap(), disk);
}

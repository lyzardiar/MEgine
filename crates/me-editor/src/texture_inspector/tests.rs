use super::*;
use crate::{control_actions::handle_unity_command, controls::{EditorInputController, hover_name}, inspector_panel::build_inspector, state::FocusPanel, workspace::{build_editor_ui_tree, find_rect}};
use me_asset::{CookCache, CookedTextureFormat, load_cooked_texture};
use me_project::StagingDir;
use me_ui::WidgetKind;
use std::fs;
use winit::event::{ElementState, MouseButton};

const RELATIVE: &str = "assets/brick.png";

fn fixture() -> (StagingDir, EditorState, App, PathBuf) {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711_editor_runtime");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    let root = stage.path().to_owned();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let path = root.join(RELATIVE);
    image::RgbaImage::from_pixel(256, 128, image::Rgba([96, 140, 255, 255])).save(&path).unwrap();
    let mut state = EditorState::for_project(root, assets);
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path.clone());
    (stage, state, App::new(), path)
}

fn layout(state: &EditorState, app: &App) -> UiTree {
    let mut tree = UiTree::new();
    build_inspector(&mut tree, app, state, 220.0, 400.0);
    tree
}

fn token(state: &EditorState) -> u64 { state.texture_inspector.0.borrow().active.as_ref().unwrap().token }

fn press(id: &str, token: u64, state: &mut EditorState, app: &mut App) {
    assert!(handle_unity_command(&action(token, id), state, app, None), "{id}");
}

fn click_texture_control(input: &mut EditorInputController, field: &str, state: &mut EditorState, app: &mut App) {
    let theme = crate::theme_ext::build_ide_theme();
    let tree = build_editor_ui_tree(&theme, app, state, 1600.0, 900.0);
    let id = action(token(state), field);
    let rect = find_rect(&tree, &id).unwrap_or_else(|| panic!("Expected {id}"));
    let [x, y] = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
    assert_eq!(hover_name(&tree, x, y), id);
    input.handle_cursor_moved(x, y, Some(&tree), state, app);
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, &tree, state, app, None);
    }
}

fn meta(path: &Path) -> AssetMeta { AssetMeta::parse_bytes(&fs::read(AssetMeta::sidecar_path(path)).unwrap()).unwrap() }

#[test]
fn texture_inspector_applies_effective_settings_and_preserves_binary_identity() {
    let (_stage, mut state, mut app, path) = fixture();
    let sidecar = AssetMeta::sidecar_path(&path);
    let mut original = AssetMeta::for_path(RELATIVE, ImporterKind::TextureColor);
    original.sprite.pixels_per_unit = 92.0;
    original.prefab_canvas = Some([640, 360]);
    fs::write(&sidecar, original.encode_bin().unwrap()).unwrap();

    let tree = layout(&state, &app);
    assert!(tree.iter().any(|(_, node)| node.name == "TextureImporter"));
    let token = token(&state);
    press("NormalMap", token, &mut state, &mut app);
    let normal = layout(&state, &app);
    assert!(normal.iter().any(|(_, node)| node.name == action(token, "Srgb") && matches!(node.kind, WidgetKind::Panel)));
    press("Srgb", token, &mut state, &mut app);
    press("GenerateMips", token, &mut state, &mut app);
    press("MaxSize", token, &mut state, &mut app);
    let entries = picker_entries(&state, &action(token, "MaxSize")).unwrap();
    assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { label, checked: true, .. } if label == "4096 px")));
    press("Size128", token, &mut state, &mut app);
    assert_eq!(meta(&path).texture, original.texture);
    press("Reimport", token, &mut state, &mut app);
    assert_eq!(meta(&path).texture, original.texture);
    assert!(state.texture_inspector.0.borrow().drafts[&path].dirty());

    press("Apply", token, &mut state, &mut app);
    let applied = meta(&path);
    assert!(fs::read(&sidecar).unwrap().starts_with(me_base::MEBIN_MAGIC));
    assert_eq!((applied.guid, applied.importer, applied.sprite.pixels_per_unit, applied.prefab_canvas),
        (original.guid, ImporterKind::TextureNormal, 92.0, original.prefab_canvas));
    assert_eq!(applied.texture, TextureImportSettings { srgb: false, normal_map: true, generate_mips: false, max_size: 128, ..Default::default() });
    let cache = CookCache::new(state.project_root.join("Library/Cache"), 0).unwrap();
    let key = applied.texture.native_cook_key(&fs::read(&path).unwrap());
    let cooked = load_cooked_texture(&cache.path_for(key)).unwrap();
    assert_eq!((cooked.width, cooked.height, cooked.format, cooked.mips.len()), (128, 64, CookedTextureFormat::Bc5RgUnorm, 1));
}

#[test]
fn texture_inspector_reimport_rebuilds_corrupt_cache_without_writing_metadata() {
    let (_stage, mut state, _, path) = fixture();
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let mut original = AssetMeta::for_path(RELATIVE, ImporterKind::TextureColor);
    original.texture = TextureImportSettings { srgb: false, generate_mips: false, max_size: 128, desktop_format: DesktopTextureFormat::Rgba8, ..Default::default() };
    let sidecar = AssetMeta::sidecar_path(&path);
    let original_meta = original.encode_bin().unwrap();
    fs::write(&sidecar, &original_meta).unwrap();
    let source = fs::read(&path).unwrap();
    let cache_dir = state.project_root.join("Library/Cache");
    let cache = CookCache::new(&cache_dir, 0).unwrap();
    let payload = cache.path_for(original.texture.native_cook_key(&source));
    fs::create_dir_all(payload.parent().unwrap()).unwrap();
    fs::write(&payload, b"corrupt cached texture").unwrap();

    click_texture_control(&mut input, "Reimport", &mut state, &mut app);
    let rebuilt = load_cooked_texture(&payload).unwrap();
    assert_eq!((rebuilt.width, rebuilt.height, rebuilt.format, rebuilt.mips.len()), (128, 64, CookedTextureFormat::Rgba8Unorm, 1));
    assert_eq!(&rebuilt.data[..4], &[96, 140, 255, 255]);
    assert_eq!(fs::read(&sidecar).unwrap(), original_meta);
    assert_eq!(fs::read(&path).unwrap(), source);
    assert_eq!(state.texture_inspector.0.borrow().drafts[&path].diagnostic(), None);

    let invalid_source = b"undecodable PNG";
    let invalid_payload = cache.path_for(original.texture.native_cook_key(invalid_source));
    fs::create_dir_all(invalid_payload.parent().unwrap()).unwrap();
    fs::write(&invalid_payload, b"old cache bytes").unwrap();
    fs::write(&path, invalid_source).unwrap();
    layout(&state, &app);
    press("Reimport", token(&state), &mut state, &mut app);
    assert!(state.texture_inspector.0.borrow().drafts[&path].diagnostic().is_some());
    assert_eq!(fs::read(&invalid_payload).unwrap(), b"old cache bytes");
    assert_eq!(fs::read(&sidecar).unwrap(), original_meta);
    assert_eq!(load_cooked_texture(&payload).unwrap().data, rebuilt.data);
    assert!(fs::read_dir(cache_dir).unwrap().all(|entry| !entry.unwrap().file_name().to_string_lossy().starts_with(".mengine-stage-")));
}

#[test]
fn raw_image_filter_is_an_applied_color_texture_setting() {
    let (_stage, mut state, mut app, path) = fixture();
    let original = AssetMeta::for_path(RELATIVE, ImporterKind::TextureColor);
    let sidecar = AssetMeta::sidecar_path(&path);
    fs::write(&sidecar, original.encode_bin().unwrap()).unwrap();
    let tree = layout(&state, &app);
    let token = token(&state);
    assert!(tree.iter().any(|(_, node)| node.name == action(token, "RawImageFilter") && node.accessible_label.as_deref() == Some("Raw Image Filter")));

    press("RawImageBilinear", token, &mut state, &mut app);
    assert!(!state.texture_inspector.0.borrow().drafts[&path].dirty());
    press("RawImageFilter", token, &mut state, &mut app);
    assert!(keep_picker(&state, &action(token, "RawImageBilinear")));
    let entries = picker_entries(&state, &action(token, "RawImageFilter")).unwrap();
    assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { label, checked: true, .. } if label == "Point")));
    press("RawImageBilinear", token, &mut state, &mut app);
    assert!(state.texture_inspector.0.borrow().drafts[&path].dirty());
    assert_eq!(meta(&path).texture.raw_image_filter, SpriteFilterMode::Nearest);
    press("Revert", token, &mut state, &mut app);
    assert!(!state.texture_inspector.0.borrow().drafts[&path].dirty());

    press("RawImageFilter", token, &mut state, &mut app);
    press("RawImageBilinear", token, &mut state, &mut app);
    press("Apply", token, &mut state, &mut app);
    let applied = meta(&path);
    assert_eq!(applied.guid, original.guid);
    assert_eq!(applied.texture.raw_image_filter, SpriteFilterMode::Linear);
    let source = fs::read(&path).unwrap();
    assert_eq!(applied.texture.native_cook_key(&source), original.texture.native_cook_key(&source));

    layout(&state, &app);
    let token = self::token(&state);
    press("NormalMap", token, &mut state, &mut app);
    let normal = layout(&state, &app);
    assert!(!normal.iter().any(|(_, node)| node.name == action(token, "RawImageFilter")));
    press("RawImageFilter", token, &mut state, &mut app);
    assert_eq!(state.open_menu, OpenMenu::None);
}

#[test]
fn missing_and_legacy_sidecars_can_be_applied_and_explicit_sprite_stays_on_its_panel() {
    let (_stage, mut state, mut app, path) = fixture();
    let tree = layout(&state, &app);
    assert!(tree.iter().any(|(_, node)| node.name == "SpriteImporter"));
    let sprite = token(&state);
    press("ShowTexture", sprite, &mut state, &mut app);
    layout(&state, &app);
    let texture = token(&state);
    assert_ne!(sprite, texture);
    press("Apply", texture, &mut state, &mut app);
    let ordinary = meta(&path);
    assert_eq!(ordinary.guid, AssetMeta::for_path(RELATIVE, ImporterKind::TextureColor).guid);

    let sidecar = AssetMeta::sidecar_path(&path);
    let guid = AssetMeta::for_path("assets/previous-name.png", ImporterKind::TextureColor).guid;
    fs::write(&sidecar, format!("guid: {guid}\n")).unwrap();
    layout(&state, &app);
    press("Apply", token(&state), &mut state, &mut app);
    assert_eq!(meta(&path).guid, guid);

    let explicit = AssetMeta::for_path(RELATIVE, ImporterKind::Sprite);
    fs::write(&sidecar, ron::to_string(&explicit).unwrap()).unwrap();
    let tree = layout(&state, &app);
    assert!(tree.iter().any(|(_, node)| node.name == "SpriteImporter"));
    assert!(!tree.iter().any(|(_, node)| node.name == "TextureImporter" || node.name.ends_with("_ShowTexture")));
    press("Apply", texture, &mut state, &mut app);
    assert_eq!(meta(&path).importer, ImporterKind::Sprite);
}

#[test]
fn external_sidecar_edits_are_protected_and_revert_refreshes_preview_settings() {
    let (_stage, mut state, mut app, path) = fixture();
    let mut current = AssetMeta::for_path(RELATIVE, ImporterKind::TextureColor);
    let sidecar = AssetMeta::sidecar_path(&path);
    fs::write(&sidecar, ron::to_string(&current).unwrap()).unwrap();
    layout(&state, &app);
    let initial = token(&state);
    press("GenerateMips", initial, &mut state, &mut app);
    current.texture.max_size = 8192;
    let edited = format!("{}\n", ron::to_string(&current).unwrap());
    fs::write(&sidecar, &edited).unwrap();
    press("Apply", initial, &mut state, &mut app);
    assert_eq!(fs::read_to_string(&sidecar).unwrap(), edited);
    let tree = layout(&state, &app);
    assert!(tree.iter().any(|(_, node)| node.name == "TextureImportDiagnostic"));
    let refreshed = token(&state);
    press("Revert", refreshed, &mut state, &mut app);
    let session = state.texture_inspector.0.borrow();
    assert!(!session.drafts[&path].dirty());
    assert_eq!(session.drafts[&path].settings, current.texture);
    assert_eq!(session.drafts[&path].diagnostic(), None);
}

#[test]
fn read_only_and_stale_controls_cannot_mutate_a_texture() {
    let (_stage, mut state, mut app, path) = fixture();
    let original = AssetMeta::for_path(RELATIVE, ImporterKind::TextureColor);
    let sidecar = AssetMeta::sidecar_path(&path);
    let original_bytes = ron::to_string(&original).unwrap();
    fs::write(&sidecar, &original_bytes).unwrap();
    layout(&state, &app);
    let stale = token(&state);
    state.inspector_locked = true;
    state.texture_inspector.invalidate_changed_target(&state);
    state.inspector_locked = false;
    layout(&state, &app);
    let active = token(&state);
    assert_ne!(stale, active);
    press("DesktopFormat", stale, &mut state, &mut app);
    assert_eq!(state.open_menu, OpenMenu::None);
    press("GenerateMips", stale, &mut state, &mut app);
    assert!(!state.texture_inspector.0.borrow().drafts[&path].dirty());
    press("GenerateMips", active, &mut state, &mut app);

    let writable = fs::metadata(&sidecar).unwrap().permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&sidecar, read_only).unwrap();
    let tree = layout(&state, &app);
    let desktop = action(active, "DesktopFormat");
    assert!(tree.iter().any(|(_, node)| node.name == desktop && node.style.hit_test_transparent));
    press("DesktopFormat", active, &mut state, &mut app);
    assert_eq!(state.open_menu, OpenMenu::None);
    press("Apply", active, &mut state, &mut app);
    fs::set_permissions(&sidecar, writable).unwrap();
    assert!(tree.iter().any(|(_, node)| node.name == "TextureImportReadOnly"));
    assert_eq!(fs::read_to_string(&sidecar).unwrap(), original_bytes);
    assert!(state.texture_inspector.0.borrow().drafts[&path].dirty());
}

#[test]
fn texture_max_size_picker_accepts_real_mouse_input() {
    let (_stage, mut state, _, path) = fixture();
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    fs::write(AssetMeta::sidecar_path(&path), ron::to_string(&AssetMeta::for_path(RELATIVE, ImporterKind::TextureColor)).unwrap()).unwrap();
    for field in ["MaxSize", "Size128"] { click_texture_control(&mut input, field, &mut state, &mut app); }
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!(state.texture_inspector.0.borrow().drafts[&path].settings.max_size, 128);
}

#[test]
fn texture_desktop_format_picker_applies_and_reverts_with_real_mouse_input() {
    let (_stage, mut state, _, path) = fixture();
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let original = AssetMeta::for_path(RELATIVE, ImporterKind::TextureColor);
    let sidecar = AssetMeta::sidecar_path(&path);
    let before = original.encode_bin().unwrap();
    fs::write(&sidecar, &before).unwrap();

    click_texture_control(&mut input, "DesktopFormat", &mut state, &mut app);
    let entries = picker_entries(&state, &action(token(&state), "DesktopFormat")).unwrap();
    assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { label, checked: true, .. } if label == "Auto (BC7)")));
    assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { label, checked: false, .. } if label == "RGBA8 (sRGB)")));
    click_texture_control(&mut input, "DesktopFormatRgba8", &mut state, &mut app);
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!(state.texture_inspector.0.borrow().drafts[&path].settings.desktop_format, DesktopTextureFormat::Rgba8);
    assert_eq!(fs::read(&sidecar).unwrap(), before);
    click_texture_control(&mut input, "Revert", &mut state, &mut app);
    {
        let session = state.texture_inspector.0.borrow();
        let draft = &session.drafts[&path];
        assert_eq!(draft.settings.desktop_format, DesktopTextureFormat::Auto);
        assert!(!draft.dirty());
    }

    for field in ["DesktopFormat", "DesktopFormatRgba8", "Apply"] { click_texture_control(&mut input, field, &mut state, &mut app); }
    let source = fs::read(&path).unwrap();
    let cache = CookCache::new(state.project_root.join("Library/Cache"), 0).unwrap();
    let color = meta(&path);
    assert_eq!((color.guid, color.importer), (original.guid, ImporterKind::TextureColor));
    assert_eq!(color.texture.desktop_format, DesktopTextureFormat::Rgba8);
    let color_key = color.texture.native_cook_key(&source);
    assert_ne!(color_key, original.texture.native_cook_key(&source));
    assert_eq!(load_cooked_texture(&cache.path_for(color_key)).unwrap().format, CookedTextureFormat::Rgba8Srgb);

    for field in ["NormalMap", "DesktopFormat"] { click_texture_control(&mut input, field, &mut state, &mut app); }
    let entries = picker_entries(&state, &action(token(&state), "DesktopFormat")).unwrap();
    assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { label, checked: false, .. } if label == "Auto (BC5)")));
    assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { label, checked: true, .. } if label == "RGBA8 (Linear)")));
    for field in ["DesktopFormatRgba8", "Apply"] { click_texture_control(&mut input, field, &mut state, &mut app); }
    let normal = meta(&path);
    assert_eq!((normal.guid, normal.importer), (original.guid, ImporterKind::TextureNormal));
    assert!(!normal.texture.srgb);
    assert_eq!(normal.texture.desktop_format, DesktopTextureFormat::Rgba8);
    let normal_key = normal.texture.native_cook_key(&source);
    assert_ne!(normal_key, color_key);
    assert_eq!(load_cooked_texture(&cache.path_for(normal_key)).unwrap().format, CookedTextureFormat::Rgba8Unorm);
}

#[test]
fn sampler_wrap_and_anisotropy_apply_revert_and_preserve_cook_key() {
    let (_stage, mut state, mut app, path) = fixture();
    let original = AssetMeta::for_path(RELATIVE, ImporterKind::TextureColor);
    let sidecar = AssetMeta::sidecar_path(&path);
    fs::write(&sidecar, original.encode_bin().unwrap()).unwrap();
    let tree = layout(&state, &app);
    let token = token(&state);
    for (field, label) in [("WrapU", "Wrap U"), ("WrapV", "Wrap V"), ("Anisotropy", "Anisotropy")] {
        assert!(tree.iter().any(|(_, node)| node.name == action(token, field) && node.accessible_label.as_deref() == Some(label)));
    }

    // Commands are ignored when their picker is not open.
    press("WrapUClamp", token, &mut state, &mut app);
    press("WrapVMirror", token, &mut state, &mut app);
    press("Aniso8", token, &mut state, &mut app);
    assert!(!state.texture_inspector.0.borrow().drafts[&path].dirty());

    press("WrapU", token, &mut state, &mut app);
    assert!(keep_picker(&state, &action(token, "WrapUClamp")));
    assert!(picker_entries(&state, &action(token, "WrapU")).unwrap().iter().any(|e| matches!(e, MenuEntry::Item { label, checked: true, .. } if label == "Repeat")));
    press("WrapUClamp", token, &mut state, &mut app);
    press("WrapV", token, &mut state, &mut app);
    assert!(keep_picker(&state, &action(token, "WrapVMirror")));
    press("WrapVMirror", token, &mut state, &mut app);
    press("Anisotropy", token, &mut state, &mut app);
    assert!(keep_picker(&state, &action(token, "Aniso8")));
    assert!(picker_entries(&state, &action(token, "Anisotropy")).unwrap().iter().any(|e| matches!(e, MenuEntry::Item { label, checked: true, .. } if label == "Auto")));
    press("Aniso8", token, &mut state, &mut app);

    assert!(state.texture_inspector.0.borrow().drafts[&path].dirty());
    assert_eq!(meta(&path).texture, original.texture);
    press("Revert", token, &mut state, &mut app);
    assert!(!state.texture_inspector.0.borrow().drafts[&path].dirty());
    assert_eq!(state.texture_inspector.0.borrow().drafts[&path].settings, original.texture);

    for (picker, choice) in [("WrapU", "WrapUClamp"), ("WrapV", "WrapVMirror"), ("Anisotropy", "Aniso8")] {
        press(picker, token, &mut state, &mut app);
        press(choice, token, &mut state, &mut app);
    }
    press("Apply", token, &mut state, &mut app);
    let applied = meta(&path);
    assert!(fs::read(&sidecar).unwrap().starts_with(me_base::MEBIN_MAGIC));
    assert_eq!(applied.guid, original.guid);
    assert_eq!((applied.texture.wrap_u, applied.texture.wrap_v, applied.texture.anisotropy), (TextureWrapMode::Clamp, TextureWrapMode::Mirror, 8));
    let source = fs::read(&path).unwrap();
    assert_eq!(applied.texture.native_cook_key(&source), original.texture.native_cook_key(&source));

    // Normal maps keep Wrap U / Wrap V / Anisotropy controls editable.
    layout(&state, &app);
    let token = self::token(&state);
    press("NormalMap", token, &mut state, &mut app);
    let normal = layout(&state, &app);
    for field in ["WrapU", "WrapV", "Anisotropy"] {
        assert!(normal.iter().any(|(_, node)| node.name == action(token, field)));
    }

    // Legacy RON sidecars omitting sampling fields load with defaults.
    let legacy = format!("(schema_version: 2, guid: {}, importer: TextureColor, texture: (srgb: true, normal_map: false, generate_mips: true, max_size: 512))", ron::to_string(&original.guid).unwrap());
    fs::write(&sidecar, legacy).unwrap();
    let reloaded = meta(&path);
    assert_eq!((reloaded.texture.wrap_u, reloaded.texture.wrap_v, reloaded.texture.anisotropy, reloaded.texture.max_size), (TextureWrapMode::Repeat, TextureWrapMode::Repeat, 0, 512));
}

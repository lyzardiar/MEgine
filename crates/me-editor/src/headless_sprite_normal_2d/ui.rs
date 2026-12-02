//! Drive production inputs and persistence on disposable fixture copies.

mod transactions;

use super::{ATLAS, BADGE, Editor, GEM, NORMAL, Result, SIZE, asset, capture, open, require};
use crate::controls_ctx::{find_named_rect, resolve_hit};
use crate::state::FocusPanel;
use me_asset::{AssetMeta, ImporterKind};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, time::Duration};
use winit::{event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

const PICK: &str = "SpriteNormalMapPickBtn";
const CLEAR: &str = "SpriteNormalClearBtn";
const APPLY: &str = "SpriteImportApplyBtn";
const FIX: &str = "Btn_SpriteNormalFixLinear";
const PREVIEW: &str = "SpritePreviewBox";
const ATLAS_PREVIEW: &str = "SpriteAtlasPagePreview";

fn select_asset(editor: &mut Editor, name: &str) -> PathBuf {
    let path = asset(editor, name);
    editor.state.close_menus();
    editor.state.select_entity(None, &editor.app);
    crate::control_actions::inspect_asset(&mut editor.state, path.clone());
    editor.state.focus_panel = FocusPanel::Project;
    editor.state.insp_scroll = 0.0;
    path
}

fn node_rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    find_named_rect(tree, id).ok_or_else(|| format!("missing or clipped widget {id}").into())
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn reveal(editor: &mut Editor, body: &str, id: &str) -> Result<UiTree> {
    let tree = editor.tree();
    let area = node_rect(&tree, body)?;
    let target = tree.iter().find(|(_, node)| node.name == id).ok_or_else(|| format!("missing widget {id}"))?.1.computed_rect;
    let below = target.y + target.height.min(area.height) + 2.0 - area.y - area.height;
    let above = target.y - area.y - 2.0;
    if above < 0.0 || below > 0.0 {
        editor.state.insp_scroll = (editor.state.insp_scroll + below.max(0.0) + above.min(0.0)).max(0.0);
        return Ok(editor.tree());
    }
    Ok(tree)
}

fn click_panel(editor: &mut Editor, body: &str, id: &str) -> Result {
    let tree = reveal(editor, body, id)?;
    let at = center(node_rect(&tree, id)?);
    require(crate::controls_ctx::hover_name(&tree, at[0], at[1]) == id, format!("{id} could not receive input"))?;
    editor.click_at(at);
    Ok(())
}

fn click_asset(editor: &mut Editor, id: &str) -> Result { click_panel(editor, "SpriteImporterBody", id) }

fn picker_rows(tree: &UiTree) -> Vec<(String, UiRect)> {
    tree.iter().filter_map(|(id, node)| {
        let WidgetKind::Label { text, .. } = &node.kind else { return None };
        let (owner, _) = resolve_hit(tree, id)?;
        Some((text.clone(), find_named_rect(tree, &owner)?))
    }).collect()
}

fn binding(editor: &mut Editor) -> Result<Value> {
    open(editor, "FlipRotation")?;
    let probe = asset(editor, "Textures/BadgeProbe_n.png");
    image::RgbaImage::from_pixel(32, 32, image::Rgba([128, 128, 255, 255])).save(&probe)?;
    let rel = format!("{}/Textures/BadgeProbe_n.png", super::PACK);
    let mut normal = AssetMeta::for_path(&rel, ImporterKind::Sprite);
    normal.sprite.srgb = false;
    normal.texture.srgb = false;
    normal.sprite.pixels_per_unit = 32.0;
    normal.write(&probe)?;
    editor.state.refresh_assets();
    let badge = asset(editor, BADGE);
    let sidecar = AssetMeta::sidecar_path(&badge);
    let original = fs::read(&sidecar)?;
    let badge_meta = capture::metadata(editor, BADGE)?;
    let canonical = ron::ser::to_string_pretty(&badge_meta, ron::ser::PrettyConfig::default())?;
    let supplied = std::str::from_utf8(&original)?;
    require(supplied.replace("\r\n", "\n") == canonical.replace("\r\n", "\n"), "unpaired FlatBadge fixture deviates from canonical Sprite sidecar")?;
    // Seed the disposable copy with the platform's serializer line endings.
    fs::write(&sidecar, canonical.as_bytes())?;
    select_asset(editor, BADGE);
    let original = canonical.into_bytes();
    let guid = badge_meta.guid;
    let scene = editor.snapshot();
    let history = editor.history();
    let before = picker_rows(&editor.tree()).into_iter().map(|(label, _)| label).collect::<Vec<_>>();
    click_asset(editor, PICK)?;
    let rows = picker_rows(&editor.tree());
    require(rows.iter().any(|(text, _)| text.contains("Unpaired")), "picker did not expose None (Unpaired)")?;
    require(!rows.iter().any(|(text, _)| text.contains("FlatBadge") && !before.contains(text)), "picker exposed the current albedo")?;
    let item = rows.iter().find(|(text, _)| text.contains("BadgeProbe_n")).ok_or("picker omitted matching linear Sprite")?;
    editor.click_at(center(item.1));
    require(fs::read(&sidecar)? == original, "selecting a normal wrote before Apply")?;
    let draft = editor.state.sprite_import.as_ref().ok_or("normal picker did not begin a draft")?;
    require(draft.undo.len() == 1, "binding did not record exactly one draft checkpoint")?;
    let settings = draft.settings.clone();
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    let undone = editor.state.sprite_import.as_ref().ok_or("draft vanished on undo")?;
    require(undone.settings != settings && editor.history() == history, "asset draft undo changed scene history or failed to undo")?;
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    require(editor.state.sprite_import.as_ref().is_some_and(|draft| draft.settings == settings), "asset draft redo failed")?;
    click_asset(editor, APPLY)?;
    let paired = fs::read_to_string(&sidecar)?;
    require(paired.contains("normal_map_guid: Some(") && paired.contains(&rel) && capture::metadata(editor, BADGE)?.guid == guid,
        "Apply did not persist both normal fields with the original albedo GUID")?;
    click_asset(editor, CLEAR)?;
    click_asset(editor, APPLY)?;
    let unpaired = fs::read(&sidecar)?;
    require(unpaired == original, "Clear + Apply failed byte-identical restoration of the unpaired sidecar")?;
    require(!editor.state.scene_dirty && editor.snapshot() == scene && editor.history() == history,
        "asset binding edited the scene or its undo stack")?;
    Ok(json!({"asset_undo_checkpoints": 1, "scene_undo_delta": 0, "unpaired_sidecar_byte_delta": 0}))
}

pub(super) fn fix(editor: &mut Editor, output: &Path) -> Result<Value> {
    open(editor, "FlipRotation")?;
    let original = capture::metadata(editor, NORMAL)?;
    require(original.sprite.srgb, "Fix Now setup expected an sRGB normal")?;
    select_asset(editor, GEM);
    let history = editor.history();
    click_asset(editor, FIX)?;
    let repaired = capture::metadata(editor, NORMAL)?;
    require(repaired.guid == original.guid && repaired.importer == ImporterKind::Sprite && !repaired.sprite.srgb,
        "Fix Now did not preserve GUID and write a Linear Sprite sidecar")?;
    require(!editor.state.scene_dirty && editor.history() == history, "Fix Now changed scene dirty flag or history")?;
    capture::game(editor, SIZE)?.save(output.join("recovered.png"))?;
    Ok(json!({"guid_preserved": true, "scene_undo_delta": 0}))
}

pub(super) fn overwrite(editor: &mut Editor, root: &Path, output: &Path) -> Result<Value> {
    // The initial degraded capture already warmed this same compositor. Let
    // the production asset poll interval elapse without forcing a refresh.
    let path = asset(editor, NORMAL);
    let sidecar = AssetMeta::sidecar_path(&path);
    let before = fs::read(&sidecar)?;
    require(image::image_dimensions(&path)? == (32, 16), "overwrite setup expected a 32×16 normal")?;
    fs::copy(root.join(super::PACK).join(NORMAL), &path)?;
    std::thread::sleep(Duration::from_millis(300));
    capture::game(editor, SIZE)?.save(output.join("recovered.png"))?;
    require(!editor.state.scene_dirty && fs::read(&sidecar)? == before, "external overwrite changed the scene or sidecar")?;
    Ok(json!({"reopen_count": 0, "force_refresh_count": 0}))
}

pub(super) fn healed_path(editor: &mut Editor) -> Result<Value> {
    let file = select_asset(editor, GEM);
    let history = editor.history();
    let sidecar = AssetMeta::sidecar_path(&file);
    let before = fs::read_to_string(&sidecar)?;
    let normal = capture::metadata(editor, "Textures/BevelGem_renamed_n.png")?;
    let expected = ron::to_string(&Some(normal.guid))?;
    let before_fields: String = before.chars().filter(|ch| !ch.is_whitespace()).collect();
    require(before.contains(NORMAL) && before_fields.contains(&format!("normal_map_guid:{expected}")),
        "renamed normal setup lost the stale path or fixed GUID")?;
    click_asset(editor, APPLY)?;
    let after = fs::read_to_string(&sidecar)?;
    let after_fields: String = after.chars().filter(|ch| !ch.is_whitespace()).collect();
    require(after.contains("Textures/BevelGem_renamed_n.png") && after_fields.contains(&format!("normal_map_guid:{expected}"))
        && !editor.state.scene_dirty && editor.history() == history, "importer did not refresh the remembered path without changing scene history")?;
    Ok(json!({"refreshed_path": true}))
}

pub(super) fn label_contains(tree: &UiTree, text: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text: label, .. } if label.contains(text)))
}

pub(super) fn atlas_pages(editor: &mut Editor) -> Result<Value> {
    select_asset(editor, ATLAS);
    let color = editor.tree();
    require(label_contains(&color, "Page 00") && label_contains(&color, "sRGB"),
        "Sprite Atlas Inspector lacks the page 00 sRGB label")?;
    require(label_contains(&color, "Published"), "cook publication was not loaded by the atlas Inspector")?;
    click_panel(editor, "SpriteAtlasBody", crate::sprite_atlas_ui::PAGE_NEXT)?;
    let linear = editor.tree();
    require(label_contains(&linear, "Page 01") && label_contains(&linear, "Linear") && label_contains(&linear, "#8080FF"),
        "Sprite Atlas Inspector lacks the page 01 Linear neutral background label")?;
    click_panel(editor, "SpriteAtlasBody", "SpriteAtlasPaddingToggle")?;
    let tree = reveal(editor, "SpriteAtlasBody", ATLAS_PREVIEW)?;
    node_rect(&tree, ATLAS_PREVIEW)?;
    let outlines: Vec<_> = tree.iter().filter(|(_, node)| node.name == "SpriteAtlasPagePreview::Padding").collect();
    require(!outlines.is_empty() && outlines.iter().all(|(_, node)| node.style.corner_radius == 0.0),
        "atlas padding outline is missing or has rounded corners")?;
    click_panel(editor, "SpriteAtlasBody", crate::sprite_atlas_ui::PAGE_PREV)?;
    let color = editor.tree();
    require(label_contains(&color, "Page 00") && label_contains(&color, "sRGB"), "previous page did not restore the color label")?;
    Ok(json!({"page_labels": 2, "square_padding_outlines": outlines.len(), "roundtrip_page_selection": true}))
}

pub(super) fn fallback_link(editor: &mut Editor) -> Result<Value> {
    select_asset(editor, GEM);
    click_asset(editor, "Btn_SpriteNormalOpenAtlas")?;
    require(editor.state.selected_asset.as_deref() == Some(asset(editor, ATLAS).as_path()), "fallback link did not open its atlas")?;
    require(label_contains(&editor.tree(), "Repack"), "linked atlas did not expose Repack")?;
    Ok(json!({"source_fallback_link": true}))
}

fn move_pointer(editor: &mut Editor, [x, y]: [f32; 2]) {
    let tree = editor.tree();
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
}

fn mouse(editor: &mut Editor, edge: ElementState) {
    let tree = editor.tree();
    editor.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.state.flush_game_input(&mut editor.app);
    editor.app.tick_edit_only();
}

fn orbit(editor: &mut Editor) -> Result<Value> {
    open(editor, "FlipRotation")?;
    let file = select_asset(editor, GEM);
    let sidecar = AssetMeta::sidecar_path(&file);
    let before = fs::read(&sidecar)?;
    let size = [1600, 900];
    editor.layout(size, 360.0);
    let scene = editor.snapshot();
    for mode in ["Albedo", "Normal", "LitOrbit"] {
        click_asset(editor, &format!("Seg_SpritePreviewMode_{mode}"))?;
        let tree = reveal(editor, "SpriteImporterBody", PREVIEW)?;
        let rect = node_rect(&tree, PREVIEW)?;
        require(rect.width >= 64.0 && rect.height >= 64.0, format!("{mode}: preview is too small"))?;
        editor.render(&tree, size)?;
    }
    let before_tree = reveal(editor, "SpriteImporterBody", PREVIEW)?;
    let before_rect = node_rect(&before_tree, PREVIEW)?;
    let before_height = editor.render(&before_tree, size)?;
    let height = reveal(editor, "SpriteImporterBody", "Slider_SpritePreviewLightHeight")?;
    let height = node_rect(&height, "Slider_SpritePreviewLightHeight")?;
    move_pointer(editor, [height.x + 0.35 * height.width, center(height)[1]]);
    mouse(editor, ElementState::Pressed);
    move_pointer(editor, [height.x + 0.65 * height.width, center(height)[1]]);
    mouse(editor, ElementState::Released);
    let tree = reveal(editor, "SpriteImporterBody", PREVIEW)?;
    let rect = node_rect(&tree, PREVIEW)?;
    let [x, y] = center(rect);
    let radius = rect.width.min(rect.height) * 0.25;
    let after_height = editor.render(&tree, size)?;
    let [old_x, old_y] = center(before_rect);
    require(before_height.get_pixel(old_x as u32, old_y as u32) != after_height.get_pixel(x as u32, y as u32),
        "preview Height drag did not change center irradiance")?;
    let mut grad = Vec::new();
    let mut central = Vec::new();
    for (index, at) in [[x + radius, y], [x, y - radius], [x - radius, y], [x, y + radius]].into_iter().enumerate() {
        move_pointer(editor, at);
        mouse(editor, ElementState::Pressed);
        move_pointer(editor, at);
        mouse(editor, ElementState::Released);
        let tree = editor.tree();
        let frame = editor.render(&tree, size)?;
        let brightness = |at: [f32; 2]| frame.get_pixel(at[0] as u32, at[1] as u32).0[0];
        let opposite = [2.0 * x - at[0], 2.0 * y - at[1]];
        let (toward, away) = (brightness(at), brightness(opposite));
        require(toward > away, format!("orbit cardinal {index}: facing={toward}, away={away}"))?;
        grad.push(toward - away);
        central.push(brightness([x, y]));
    }
    let center_delta = central.iter().max().unwrap() - central.iter().min().unwrap();
    require(center_delta <= 2, format!("orbit center jumped {center_delta} LSB"))?;
    require(fs::read(&sidecar)? == before && editor.snapshot() == scene && !editor.state.scene_dirty, "preview interaction changed disk or scene")?;
    Ok(json!({"cardinal_contrast_lsb": grad, "center_delta_lsb": center_delta}))
}

fn layout_control(editor: &mut Editor, body: &str, id: &str) -> Result {
    let tree = reveal(editor, body, id)?;
    let area = node_rect(&tree, body)?;
    let rect = node_rect(&tree, id)?;
    require(rect.width >= 22.0 && rect.height >= 22.0 && rect.x >= area.x - 0.5 && rect.x + rect.width <= area.x + area.width + 0.5,
        format!("{id} hit size/overflow: {rect:?}, panel={area:?}"))?;
    let at = center(rect);
    require(crate::controls_ctx::hover_name(&tree, at[0], at[1]) == id, format!("{id}: clipped or hit intercepted"))?;
    let owner = tree.iter().find(|(_, node)| node.name == id).ok_or_else(|| format!("missing owner {id}"))?.1;
    for child in &owner.children {
        let Some(node) = tree.get(*child) else { continue };
        if !matches!(node.kind, WidgetKind::Label { .. }) { continue; }
        let [x, y] = center(node.computed_rect);
        require(node.name.contains("::") && crate::controls_ctx::hover_name(&tree, x, y) == id,
            format!("{} did not bubble to {id}", node.name))?;
    }
    Ok(())
}

fn wheel_to_preview(editor: &mut Editor, panel: &str, id: &str) -> Result<usize> {
    let area = node_rect(&editor.tree(), panel)?;
    // Stay in the panel padding so the wheel scrolls the Inspector instead of zooming the preview.
    move_pointer(editor, [area.x + 2.0, center(area)[1]]);
    for steps in 0..=24 {
        let tree = editor.tree();
        if let Ok(view) = node_rect(&tree, id)
            && view.y >= area.y - 0.5 && view.y + view.height <= area.y + area.height + 0.5
        {
            let [x, y] = center(view);
            require(view.x >= area.x - 0.5 && view.x + view.width <= area.x + area.width + 0.5
                && crate::controls_ctx::hover_name(&tree, x, y) == id, format!("{id}: scrolled preview overflows or cannot receive input"))?;
            return Ok(steps);
        }
        editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -1.0), Some(&tree), &mut editor.state, &mut editor.app);
    }
    Err(format!("{id}: wheel could not reach the preview in {panel}").into())
}

fn narrow(editor: &mut Editor) -> Result<Value> {
    open(editor, "FlipRotation")?;
    let normal = asset(editor, NORMAL);
    let mut meta = capture::metadata(editor, NORMAL)?;
    meta.sprite.srgb = true;
    meta.write(&normal)?;
    editor.state.refresh_assets();
    let mut narrow_steps = [0; 2];
    for (w, h, width) in [(1600, 900, 360.0), (1024, 720, 280.0), (880, 640, 200.0)] {
        editor.layout([w, h], width);
        select_asset(editor, GEM);
        let tree = editor.tree();
        let body = node_rect(&tree, "SpriteImporterBody")?;
        require((body.width - width).abs() <= 2.0, format!("{w}×{h}: importer width {:.1}, expected {width}", body.width))?;
        layout_control(editor, "SpriteImporterBody", PICK)?;
        layout_control(editor, "SpriteImporterBody", FIX)?;
        editor.state.insp_scroll = 0.0;
        let importer_steps = wheel_to_preview(editor, "SpriteImporter", PREVIEW)?;
        select_asset(editor, ATLAS);
        require(label_contains(&editor.tree(), "Last successful pack"), "atlas Inspector did not retain its last publication after the normal changed")?;
        let atlas_steps = wheel_to_preview(editor, "SpriteAtlasInspector", ATLAS_PREVIEW)?;
        if width == 200.0 { narrow_steps = [importer_steps, atlas_steps]; }
        editor.state.selected_asset = None;
        editor.select("GemWest_FlipX")?;
        layout_control(editor, "InspectorBody", "Slider_SpriteNormalScale")?;
        editor.select("PointLight")?;
        layout_control(editor, "InspectorBody", "Slider_Light2dHeight")?;
    }
    require(narrow_steps.iter().all(|&steps| steps > 0), "200 px previews were not reached through the scroll route")?;
    Ok(json!({"layouts": ["1600x900", "1024x720", "880x640 / 200px"], "narrow_preview_wheel_steps": narrow_steps}))
}

pub(super) fn verify(editor: &mut Editor, output: &Path, check: &mut impl FnMut(&str, Result<Value>)) {
    check("NL-02 and NL-09 bind, clear and isolated draft history", binding(editor));
    check("NL-06 preview modes and cardinal orbit", orbit(editor));
    check("NL-07 Scene lighting toggle / Game isolation", transactions::scene_toggle(editor));
    check("NL-09 sliders, Undo/Redo and save/reopen", transactions::undo(editor, output));
    check("NL-10 clean and dirty Play/Pause/Stop", transactions::play_stop(editor));
    check("NL-01 / NL-11 static layout, hit targets and scroll", narrow(editor));
}

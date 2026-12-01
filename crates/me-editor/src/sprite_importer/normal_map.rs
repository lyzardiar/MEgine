//! Normal binding recovery and transient Importer preview controls.

mod authoring;
pub(crate) use authoring::*;
use super::SpriteImportDraft;
use crate::{insp_widgets::picker_field, inspector_lighting_2d::{button, note, slider}, kit, state::EditorState, theme_ext::pk};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(crate) const PICK: &str = "SpriteNormalMapPickBtn";
pub(crate) const HEIGHT: &str = "Slider_SpritePreviewLightHeight";
pub(crate) const RESET: &str = "Btn_SpritePreviewResetLight";
pub(crate) const MIN_HEIGHT: f32 = 0.10;
pub(crate) const MAX_HEIGHT: f32 = 5.00;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PreviewMode { #[default] Albedo, Normal, LitOrbit }

#[derive(Clone, Copy)]
pub(crate) enum PreviewDrag { Orbit(UiRect), Pan([f32; 2]) }

pub(crate) struct Preview {
    pub(crate) mode: PreviewMode,
    pub(crate) angle: f32,
    pub(crate) height: f32,
    pub(crate) drag: Option<PreviewDrag>,
    pub(crate) zoom: f32,
    pub(crate) pan: [f32; 2],
}

impl Default for Preview {
    fn default() -> Self { Self { mode: PreviewMode::Albedo, angle: 35.0, height: 1.50, drag: None, zoom: 1.0, pan: [0.0; 2] } }
}

impl Preview {
    pub(crate) fn point(&mut self, [x, y]: [f32; 2]) -> bool {
        let Some(drag) = self.drag else { return false };
        let rect = match drag {
            PreviewDrag::Orbit(rect) => rect,
            PreviewDrag::Pan([px, py]) => {
                self.pan[0] += x - px;
                self.pan[1] += y - py;
                self.drag = Some(PreviewDrag::Pan([x, y]));
                return true;
            }
        };
        let dx = x - (rect.x + rect.width * 0.5);
        let dy = (rect.y + rect.height * 0.5) - y;
        if dx.hypot(dy) > 1.0 { self.angle = dy.atan2(dx).to_degrees().rem_euclid(360.0); }
        true
    }
}

pub(super) fn binding(tree: &mut UiTree, state: &EditorState, body: UiNodeId, draft: &SpriteImportDraft, status: &Binding, w: f32) {
    note(tree, body, "SpriteNormalSection", "Secondary Textures (2D Lighting)", pk::IC_CANVAS);
    let narrow = w < 260.0;
    let row = kit::row(tree, "SpriteNormalMapRow", 24.0, 5.0, [0.0; 2]);
    let label = kit::text(tree, "SpriteNormalMapLabel", "Normal Map", 11.0, pk::TEXT, FontKind::Sans, None);
    tree.add_child(if narrow { body } else { row }, label);
    let configured = configured(&draft.settings);
    let value = status.path().map(|path| path.file_name().unwrap_or_default().to_string_lossy().into_owned())
        .unwrap_or_else(|| if configured { "Missing normal".into() } else { "None (Unpaired)".into() });
    let value = if status.usable() { format!("{value} (Linear)") } else { value };
    let icon = configured.then_some((me_ui::icons::lucide::IMAGE, pk::IC_CANVAS));
    let pick = picker_field(tree, state, PICK, icon, &value, picker_open(state));
    tree.set_style(pick, UiStyle { width: if narrow { None } else { Some(0.0) }, flex_grow: if narrow { 0.0 } else { 1.0 }, height: Some(24.0), ..tree.get(pick).unwrap().style });
    tree.add_child(if narrow { body } else { row }, pick);
    button(tree, state, row, "SpriteNormalPingBtn", "Locate", false, pk::TEXT, status.path().is_some());
    button(tree, state, row, "SpriteNormalClearBtn", if narrow { "✕ Clear" } else { "✕" }, false, pk::TEXT, configured);
    if !narrow {
        let children = &tree.get(row).unwrap().children;
        let (locate, clear) = (children[children.len() - 2], children[children.len() - 1]);
        for (id, width) in [(locate, 52.0), (clear, 26.0)] {
            tree.set_style(id, UiStyle { width: Some(width), flex_grow: 0.0, flex_shrink: 0.0, ..tree.get(id).unwrap().style });
        }
    }
    tree.add_child(body, row);
    if status.usable() {
        note(tree, body, "SpriteNormalShareHint::lbl", "Shares 1:1 size, PPU, Pivot & Multiple slices (reusable across skins)", pk::MUTED);
    }
    diagnostic(tree, state, body, draft, status);
}

fn diagnostic(tree: &mut UiTree, state: &EditorState, body: UiNodeId, draft: &SpriteImportDraft, status: &Binding) {
    let (id, text, color, buttons): (_, String, _, &[(&str, &str)]) = match status {
        Binding::Color { path, importer } => ("SpriteNormalSrgbWarn",
            format!("{} {}. Flat fallback (0,0,+1) active.", path.file_name().unwrap_or_default().to_string_lossy(),
                if *importer { "requires the Sprite importer and Linear color" } else { "has sRGB Color enabled" }),
            pk::WARN, &[("Btn_SpriteNormalFixLinear", "Fix Now (Set Sprite · Linear)")]),
        Binding::Size { albedo, normal, .. } => ("SpriteNormalSizeWarn",
            format!("Size mismatch: Normal ({}×{} px) != Albedo ({}×{} px). Flat fallback active.", normal[0], normal[1], albedo[0], albedo[1]),
            pk::WARN, &[("Btn_SpriteNormalPickMatching", "Pick Matching Texture…"), ("Btn_SpriteNormalClearSize", "Clear Normal Map"), ("Btn_SpriteNormalLocateSize", "Locate")]),
        Binding::Missing => ("SpriteNormalMissingCard", format!("Normal missing or invalid. Flat fallback active. GUID {} · Last path {}",
            draft.settings.normal_map_guid.map_or_else(|| "None".into(), |guid| guid.to_string()), draft.settings.normal_map_path),
            pk::ERR, &[("Btn_SpriteNormalRebind", "Rebind Normal…"), ("Btn_SpriteNormalClearMissing", "Clear Normal Map")]),
        Binding::SourceFallback { .. } => ("SpriteNormalAtlasFallback", "Linear atlas page missing or stale — using source normal texture fallback.".into(),
            pk::WARN, &[("Btn_SpriteNormalOpenAtlas", "Open Sprite Atlas")]),
        _ => return,
    };
    let card = crate::inspector_lighting_2d::card(tree, body, id, color);
    note(tree, card, &format!("{id}::message"), &text, color);
    for &(id, label) in buttons { button(tree, state, card, id, label, false, color, true); }
}

pub(super) fn preview_controls(tree: &mut UiTree, state: &EditorState, body: UiNodeId, w: f32) {
    let preview = &state.sprite_normal_preview;
    let row = kit::row(tree, "Seg_SpritePreviewMode", 24.0, 3.0, [0.0; 2]);
    for (id, label, mode) in [
        ("Seg_SpritePreviewMode_Albedo", "Albedo", PreviewMode::Albedo),
        ("Seg_SpritePreviewMode_Normal", if w < 260.0 { "Norm" } else { "Normal" }, PreviewMode::Normal),
        ("Seg_SpritePreviewMode_LitOrbit", if w < 260.0 { "Orbit" } else { "Lit Orbit" }, PreviewMode::LitOrbit),
    ] {
        button(tree, state, row, id, label, mode == preview.mode, pk::IC_CANVAS, true);
    }
    tree.add_child(body, row);
    if preview.mode == PreviewMode::LitOrbit {
        note(tree, body, "SpritePreviewLightReadout", &format!("Light Height {:.2} · Angle {:.0}°", preview.height, preview.angle), pk::TEXT);
        let row = kit::row(tree, "SpritePreviewLightControls", 24.0, 5.0, [0.0; 2]);
        slider(tree, row, HEIGHT, (preview.height - MIN_HEIGHT) / (MAX_HEIGHT - MIN_HEIGHT), pk::WARN, true);
        button(tree, state, row, RESET, "Reset Light", false, pk::TEXT, true);
        tree.add_child(body, row);
    }

}

pub(super) fn preview_slices(tree: &mut UiTree, state: &EditorState, view: UiNodeId, draft: &SpriteImportDraft, source: [u32; 2], size: [f32; 2]) {
    if state.sprite_normal_preview.mode != PreviewMode::Albedo || source.contains(&0) { return; }
    let [x, y, width, height] = super::preview_image_rect(state, draft.path(), source, size, false);
    let (sx, sy) = (width / source[0] as f32, height / source[1] as f32);
    for slice in &draft.settings.slices {
        let [a, b, w, h] = slice.rect_px.map(|value| value as f32);
        let border = tree.spawn(format!("SpritePreviewBox::slice_{}", slice.id), WidgetKind::Panel, UiStyle {
            overlay: true, absolute_pos: Some([x + a * sx, y + b * sy]), width: Some(w * sx), height: Some(h * sy),
            corner_radius: 0.0, border_width: 1.0, border_color: pk::IC_CANVAS, ..Default::default()
        });
        tree.add_child(view, border);
    }
}

pub(super) fn preview_marker(tree: &mut UiTree, state: &EditorState, view: UiNodeId, status: &Binding, [w, h]: [f32; 2]) {
    let mode = state.sprite_normal_preview.mode;
    if mode != PreviewMode::Albedo && !status.usable() {
        let label = kit::text(tree, "SpritePreviewBox::flat_fallback", "FLAT FALLBACK (128,128,255)", 10.0, pk::HI, FontKind::SansSemibold, Some((w - 16.0).max(1.0)));
        tree.set_style(label, UiStyle { absolute_pos: Some([8.0, h - 23.0]), overlay: true, fill_color: [0.08, 0.08, 0.10, 0.75], ..tree.get(label).unwrap().style });
        tree.add_child(view, label);
    }
    if mode != PreviewMode::LitOrbit { return; }
    let (y, x) = state.sprite_normal_preview.angle.to_radians().sin_cos();
    let r = (w.min(h) * 0.5 - 14.0).max(0.0);
    let pos = [w * 0.5 + r * x, h * 0.5 - r * y];
    for step in 7..19 {
        let d = step as f32;
        let stem = tree.spawn(format!("SpritePreviewBox::light_stem_{step}"), WidgetKind::Panel, UiStyle {
            overlay: true, absolute_pos: Some([pos[0] - d * x - 1.0, pos[1] + d * y - 1.0]),
            width: Some(2.0), height: Some(2.0), corner_radius: 0.0, fill_color: pk::WARN, ..Default::default()
        });
        tree.add_child(view, stem);
    }
    let marker = kit::icon(tree, "SpritePreviewBox::orbit_sun", me_ui::icons::lucide::SUN, 15.0, pk::WARN);
    tree.set_style(marker, UiStyle { overlay: true, absolute_pos: Some([pos[0] - 8.0, pos[1] - 8.0]), ..tree.get(marker).unwrap().style });
    tree.add_child(view, marker);
}

//! Flipbook Inspector presentation and responsive frame rows.

use super::{flipbook_actions as actions, ui::Form};
use actions::{ADD, CYCLES, DROP, DropFeedback, FPS, FrameAssetProblem, LIMIT, PAGE, PREFIX, START};
use crate::{canvas_preview::asset_meta, insp_widgets::{checkbox_box, picker_field}, kit, state::{EditorState, OpenMenu}, theme_ext::pk};
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use me_vfx::{FlipbookStartPhase2D as Phase, FlipbookWrap2D as Wrap, ParticleFlipbook2D, ParticleFlipbookFrame2D as Frame, ParticleFlipbookMode2D as Mode, ParticleSystem2D};

use crate::theme_ext::hex;

const SOLID_BG: [f32; 4] = hex(0x23272E);
const SOLID_EDGE: [f32; 4] = hex(0x4B5263);
const MUTED: [f32; 4] = hex(0x9DA5B4);
const OK_BG: [f32; 4] = hex(0x162C22);
const WARN_BG: [f32; 4] = hex(0x2A2115);
const ERR_BG: [f32; 4] = hex(0x2A1619);
const PREFAB_BLUE: [f32; 4] = hex(0x4CA6FF);

pub(crate) fn mark_override(tree: &mut UiTree, header: UiNodeId) {
    let stripe = tree.spawn("Particle2DFoldFlipbook::override", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, 0.0]), width: Some(3.0), height: Some(28.0), fill_color: PREFAB_BLUE, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(header, stripe);
}

pub(super) fn outer_sprite_note(form: &mut Form<'_>, len: usize) {
    let id = "Particle2D::note-outerSpriteBypassed";
    let node = form.tree.spawn(id, WidgetKind::Panel, UiStyle { gap: 0.0, flex_shrink: 0.0, ..Default::default() });
    form.tree.add_child(form.body, node);
    super::note(form.tree, node, id, &format!("Ignored while Flipbook is active ({len} frames). Disable Flipbook to restore."), form.inner, pk::MUTED, false);
}

pub(super) fn build(form: &mut Form<'_>, particle: &ParticleSystem2D) {
    let value = &particle.flipbook;
    let len = value.frames.len();
    let enabled = row(form.tree, form.body, "Particle2DFlipbook::enabled", 24.0, 4.0);
    text(form.tree, enabled, "Particle2DFlipbookEnabled::label", "Enable Flipbook", pk::TEXT, None);
    let check = checkbox_box(form.tree, "Particle2DFlipbookEnabled", value.enabled);
    if !form.editable { disable(form.tree, check); }
    form.tree.add_child(enabled, check);
    if !value.enabled && len > 0 {
        let hint = &format!("({len} saved frames — inactive)");
        if form.inner >= 320.0 { text(form.tree, enabled, "Particle2DFlipbookEnabled::saved", hint, MUTED, Some(160.0)); }
        else { form.note("savedFlipbookFrames", hint, MUTED, false); }
    }
    if !value.enabled && form.state.particle_inspector.repair.is_none() { return; }

    drop_zone(form);
    action_bar(form, len);
    line(form.tree, form.body, "Particle2DFlipbook::paramsLine");
    params(form, value);
    line(form.tree, form.body, "Particle2DFlipbook::framesLine");
    diagnostics(form, value);
    let page = actions::page(value, form.state.particle_inspector.flipbook.page);
    let pages = len.div_ceil(PAGE).max(1);
    let bar = row(form.tree, form.body, "Particle2DFlipbook::pages", 24.0, 2.0);
    text(form.tree, bar, "Particle2DFlipbook::count", &format!("Frames ({len} / {LIMIT})"), pk::HI, None);
    button(form, bar, "Particle2DFlipbookPagePrev", "‹", [22.0, 20.0], page > 0);
    text(form.tree, bar, "Particle2DFlipbook::page", &format!("{} / {pages}", page + 1), MUTED, Some(39.0));
    button(form, bar, "Particle2DFlipbookPageNext", "›", [22.0, 20.0], page + 1 < pages);
    for (i, frame) in value.frames.iter().enumerate().skip(page * PAGE).take(PAGE) { frame_row(form, value, i, frame); }
}

fn row(tree: &mut UiTree, parent: UiNodeId, id: &str, height: f32, gap: f32) -> UiNodeId {
    let node = kit::row(tree, id, height, gap, [0.0, 0.0]);
    tree.add_child(parent, node);
    node
}

fn text(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4], width: Option<f32>) {
    let label = if let Some(width) = width { kit::text(tree, id, value, 11.0, color, FontKind::Sans, Some(width)) }
        else { kit::text_grow(tree, id, value, 11.0, color, FontKind::Sans) };
    tree.add_child(parent, label);
}

fn disable(tree: &mut UiTree, id: UiNodeId) { tree.get_mut(id).unwrap().kind = WidgetKind::Panel; }

fn line(tree: &mut UiTree, parent: UiNodeId, id: &str) {
    let line = tree.spawn(id, WidgetKind::Panel, UiStyle { height: Some(1.0), flex_shrink: 0.0, fill_color: pk::INPUT_BORDER, corner_radius: 0.0, ..Default::default() });
    tree.add_child(parent, line);
}

fn button(form: &mut Form<'_>, parent: UiNodeId, id: &str, label: &str, [width, height]: [f32; 2], enabled: bool) {
    let color = if enabled { pk::TEXT } else { MUTED };
    let node = kit::text_btn(form.tree, form.state, id, None, label, false, height, true, false, color);
    let style = form.tree.get(node).unwrap().style;
    let pad = if width == 22.0 { Some([0.0; 4]) } else { style.pad };
    form.tree.set_style(node, UiStyle { width: Some(width), height: Some(height), pad, ..style });
    let label = *form.tree.get(node).unwrap().children.last().unwrap();
    form.tree.get_mut(label).unwrap().style.text_align = me_ui::TextAlign::Center;
    if !enabled { disable(form.tree, node); }
    form.tree.add_child(parent, node);
}

fn hovered(state: &EditorState, id: &str) -> Option<DropFeedback> {
    state.particle_inspector.flipbook.hover.as_ref().filter(|(target, _)| target == id).map(|(_, feedback)| *feedback)
}

fn drop_zone(form: &mut Form<'_>) {
    let feedback = hovered(form.state, DROP);
    let (hint, extra, edge, bg) = match feedback {
        Some(DropFeedback::Replace(count)) if form.inner < 228.0 => (format!("Replace with {count} slices"), Some("sorted by Slice ID"), pk::OK, OK_BG),
        Some(DropFeedback::Replace(count)) => (format!("Replace with {count} slices sorted by Slice ID"), None, pk::OK, OK_BG),
        Some(DropFeedback::Append) => ("Append Sprite frame".into(), None, pk::OK, OK_BG),
        Some(DropFeedback::Slot) => ("Replace Sprite frame".into(), None, pk::OK, OK_BG),
        Some(DropFeedback::Full) => ("Maximum 64 frames reached".into(), None, pk::WARN, WARN_BG),
        Some(DropFeedback::Invalid) => ("Choose an imported Sprite or slice".into(), None, pk::ERR, ERR_BG),
        None if form.width < 260.0 => ("Drop Multiple / Slice".into(), None, pk::IC_CANVAS, pk::CLEAR),
        None if form.inner < 385.0 => ("Drop Multiple Sprite (fills all slices)".into(), Some("or Single Slice (appends)"), pk::IC_CANVAS, pk::CLEAR),
        None => ("Drop Multiple Sprite (fills all slices) or Single Slice (appends)".into(), None, pk::IC_CANVAS, pk::CLEAR),
    };
    let zone = row(form.tree, form.body, DROP, 32.0, 5.0);
    let style = form.tree.get(zone).unwrap().style;
    form.tree.set_style(zone, UiStyle { pad: Some([7.0, 0.0, 7.0, 0.0]), border_color: edge, border_width: if feedback.is_some() { 1.0 } else { 0.0 }, fill_color: bg, ..style });
    if feedback.is_none() {
        for x in (0..form.inner as u32).step_by(8) {
            let w = (form.inner - x as f32).min(5.0);
            for y in [0.0, 31.0] { dash(form.tree, zone, [x as f32, y], [w, 1.0]); }
        }
        for y in [5.0, 13.0, 21.0] {
            for x in [0.0, form.inner - 1.0] { dash(form.tree, zone, [x, y], [1.0, 5.0]); }
        }
    }
    let icon = kit::icon(form.tree, format!("{DROP}::ic"), ic::IMAGE, 13.0, edge);
    form.tree.add_child(zone, icon);
    if let Some(extra) = extra {
        let labels = form.tree.spawn(format!("{DROP}::hint"), WidgetKind::Panel, UiStyle { gap: 0.0, height: Some(30.0), ..Default::default() });
        let width = Some(form.inner - 34.0);
        for (suffix, label) in [("summary", hint.as_str()), ("detail", extra)] {
            let line = kit::text(form.tree, format!("{DROP}::{suffix}"), label, 10.0, edge, FontKind::Sans, width);
            form.tree.add_child(labels, line);
        }
        form.tree.add_child(zone, labels);
    } else { text(form.tree, zone, "Particle2DFlipbookDropZone::hint", &hint, edge, None); }
}

fn dash(tree: &mut UiTree, parent: UiNodeId, pos: [f32; 2], [width, height]: [f32; 2]) {
    let dash = tree.spawn(format!("{DROP}::dash-{}-{}", pos[0], pos[1]), WidgetKind::Panel, UiStyle {
        absolute_pos: Some(pos), width: Some(width), height: Some(height), fill_color: pk::IC_CANVAS, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(parent, dash);
}

fn action_bar(form: &mut Form<'_>, len: usize) {
    let width = form.inner;
    let body = form.body;
    let can_fill = form.editable && actions::selected_multiple(form.state).is_some();
    let can_add = form.editable && len < LIMIT;
    let wide = width >= 448.0;
    let first = if wide { row(form.tree, body, "Particle2DFlipbook::actions", 24.0, 6.0) } else { body };
    button(form, first, "Particle2DFlipbookFillSelected", "⚡ Fill Selected Slices", [if wide { 152.0 } else { width }, 24.0], can_fill);
    let pair = if wide { first } else { row(form.tree, body, "Particle2DFlipbook::add", 24.0, 6.0) };
    let half = if wide { 98.0 } else { (width - 6.0) / 2.0 };
    button(form, pair, ADD, if width < 225.0 { "+ Add Frame" } else { "+ Add Frame…" }, [half, 24.0], can_add);
    button(form, pair, "Particle2DFlipbookAddEmpty", "+ Solid Slot", [half, 24.0], can_add);
    button(form, first, "Particle2DFlipbookClearAll", "Clear All", [if wide { 78.0 } else { width }, if wide { 24.0 } else { 22.0 }], form.editable && len > 0);
}

fn dropdown(form: &mut Form<'_>, id: &str, title: &str, label: &str, enabled: bool) {
    let stacked = form.width < 260.0;
    let label_parent = if stacked { form.body } else { row(form.tree, form.body, &format!("{id}::row"), 24.0, 5.0) };
    text(form.tree, label_parent, &format!("{id}::label"), title, pk::TEXT, Some(if stacked { form.inner } else { 96.0 }));
    let open = form.state.open_menu == OpenMenu::CanvasPicker && form.state.canvas_picker.as_deref() == Some(id);
    let picker = picker_field(form.tree, form.state, id, None, label, open);
    if !enabled { disable(form.tree, picker); }
    let style = form.tree.get(picker).unwrap().style;
    form.tree.set_style(picker, UiStyle { width: Some(if stacked { form.inner } else { form.inner - 101.0 }), flex_grow: 0.0, ..style });
    form.tree.add_child(label_parent, picker);
}

fn number(form: &mut Form<'_>, label: &str, field: &str, value: impl ToString) {
    form.field(label, field, value);
    if form.width < 260.0 {
        let id = format!("{}{field}", super::fields::PREFIX);
        let input = form.tree.iter().find_map(|(node, data)| (data.name == id).then_some(node));
        if let Some(input) = input {
            let style = form.tree.get(input).unwrap().style;
            form.tree.set_style(input, UiStyle { width: Some(76.0), flex_grow: 0.0, ..style });
        }
    }
}

fn params(form: &mut Form<'_>, value: &ParticleFlipbook2D) {
    let mode = match value.mode { Mode::OverLifetime { .. } => "Over Lifetime", Mode::FixedFps { .. } => "Fixed FPS", Mode::Static => "Static" };
    dropdown(form, "Particle2DFlipbookMode", "Mode", mode, form.editable);
    match value.mode {
        Mode::OverLifetime { cycles } => number(form, "Cycles", CYCLES, cycles),
        Mode::FixedFps { fps } => number(form, "FPS", FPS, fps),
        Mode::Static => {}
    }
    dropdown(form, "Particle2DFlipbookStartPhase", "Start Phase", if value.start_phase == Phase::RandomFrame { "Random Frame" } else { "Fixed Frame" }, form.editable);
    match value.start_phase {
        Phase::FixedFrame(index) => number(form, "Start Frame", START, index),
        Phase::RandomFrame => form.note("flipbookPhase", "Uses stateless PCG slot #6 — preserves particle trajectory", MUTED, false),
    }
    let wrap = if value.mode == Mode::Static { "Static (Hold Birth Frame)" } else if value.wrap == Wrap::Loop { "Loop" } else { "Clamp" };
    dropdown(form, "Particle2DFlipbookWrap", "Wrap", wrap, form.editable && value.mode != Mode::Static);
}

fn card(form: &mut Form<'_>, id: &str, color: [f32; 4], fill: [f32; 4], stripe: bool) -> UiNodeId {
    let node = form.tree.spawn(id, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(form.inner), gap: 3.0, pad: Some([6.0, 4.0, 6.0, 4.0]), flex_shrink: 0.0,
        fill_color: fill, border_color: color, border_width: 1.0, corner_radius: 3.0, ..Default::default()
    });
    if stripe {
        let line = form.tree.spawn(format!("{id}::stripe"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([0.0, 0.0]), height: Some(24.0), width: Some(2.0), fill_color: color, corner_radius: 0.0, ..Default::default()
        });
        form.tree.add_child(node, line);
    }
    form.tree.add_child(form.body, node);
    node
}

fn diagnostics(form: &mut Form<'_>, value: &ParticleFlipbook2D) {
    let width = form.inner - 12.0;
    if value.enabled && value.frames.is_empty() {
        let id = "Particle2DFlipbookEmptyBanner";
        let panel = card(form, id, pk::WARN, WARN_BG, true);
        super::note(form.tree, panel, &format!("{id}::empty"), "Flipbook enabled with 0 frames — falling back to outer Sprite.", width, pk::WARN, false);
        button(form, panel, "Particle2DFlipbookDisableBtn", "Disable Flipbook", [width, 24.0], form.editable);
    }
    let broken: Vec<_> = value.frames.iter().enumerate().filter_map(|(i, frame)| actions::missing(form.state, frame).map(|reason| (i, frame, reason))).collect();
    if !broken.is_empty() {
        let id = "Particle2DFlipbookMissingCard";
        let panel = card(form, id, pk::ERR, ERR_BG, true);
        for (i, frame, reason) in broken {
            super::note(form.tree, panel, &format!("{id}::reason-{i}"), &format!("#{i} · Missing Slice #{} · {reason}", frame.sprite_slice_id), width, pk::ERR, false);
            for (action, label, enabled) in [("Rebind", "Reselect Valid Slice…", form.editable), ("LocateBroken", "Locate Source", actions::source(form.state, frame).is_some()), ("SetEmpty", "Convert to Solid", form.editable)] {
                button(form, panel, &format!("{PREFIX}{action}_{i}"), label, [width, 24.0], enabled);
            }
        }
    }
    if let Some(reason) = value.frames.iter().find_map(|frame| match form.state.particle_inspector.frame_assets.get(frame)? {
        FrameAssetProblem::Fallback(_, reason) => Some(reason), _ => None,
    }) {
        let id = "Particle2D::note-flipbookFallback";
        let panel = card(form, id, pk::WARN, WARN_BG, true);
        super::note(form.tree, panel, &format!("{id}::reason"), &format!("Source Sprite fallback · {reason}"), width, pk::WARN, false);
        button(form, panel, "Particle2DFlipbookOpenAtlas", "Open Sprite Atlas", [width, 24.0], true);
    }
}

fn frame_row(form: &mut Form<'_>, value: &ParticleFlipbook2D, index: usize, frame: &Frame) {
    let row_id = format!("{PREFIX}Row_{index}");
    let slot = format!("{PREFIX}Frame_{index}");
    let is_missing = actions::missing(form.state, frame).is_some();
    let solid = frame.is_empty();
    let single = form.inner >= 310.0;
    let panel = card(form, &row_id, if is_missing { pk::ERR } else { SOLID_EDGE }, if is_missing { ERR_BG } else { SOLID_BG }, false);
    let style = form.tree.get(panel).unwrap().style;
    form.tree.set_style(panel, UiStyle { pad: Some([4.0; 4]), gap: 2.0, ..style });
    let top = row(form.tree, panel, &format!("{row_id}::top"), 24.0, 4.0);
    let star = value.start_phase == Phase::FixedFrame(index as u32);
    text(form.tree, top, &format!("{row_id}::index"), &format!("#{index}{}", if star { "★" } else { "" }), if star { pk::IC_CANVAS } else { MUTED }, Some(24.0));

    let src = (!solid && !is_missing).then(|| actions::source_slice(form.state, frame)).flatten();
    let meta = src.as_deref().and_then(asset_meta);
    let slice = meta.as_ref().and_then(|meta| meta.sprite.slices.iter().find(|slice| slice.id == frame.sprite_slice_id));
    let label = if solid { "None (Solid Quad)".into() } else if let Some(src) = &src {
        let name = if single { src.file_name() } else { src.file_stem() }.unwrap_or_default().to_string_lossy();
        slice.map_or_else(|| name.to_string(), |slice| format!("{name} / {} #{}", slice.name, slice.id))
    } else { format!("! Missing Slice #{}", frame.sprite_slice_id) };
    let thumbnail = meta.as_ref().and_then(|meta| crate::timeline_2d_panel::thumbnail_id(form.state, meta.guid, frame.sprite_slice_id));
    thumb(form.tree, top, &row_id, thumbnail, solid, is_missing);
    let picker = picker_field(form.tree, form.state, &slot, None, &label, form.state.canvas_picker.as_deref() == Some(slot.as_str()));
    if !form.editable { disable(form.tree, picker); }
    if solid || is_missing {
        let child = form.tree.get(picker).unwrap().children[0];
        form.tree.get_mut(child).unwrap().kind = WidgetKind::Label { text: label, font_size: 11.0 };
        let style = form.tree.get(child).unwrap().style;
        form.tree.set_style(child, UiStyle { text_color: if solid { MUTED } else { pk::ERR }, ..style });
    }
    let mut style = form.tree.get(picker).unwrap().style;
    if !single { style.pad = Some([4.0, 0.0, 4.0, 0.0]); style.gap = 3.0; }
    style.width = Some((form.inner - 60.0 - if single { 130.0 } else { 0.0 }).max(1.0));
    style.flex_grow = 0.0;
    style.border_color = if matches!(hovered(form.state, &slot), Some(DropFeedback::Slot)) { style.fill_color = OK_BG; pk::OK }
        else if is_missing { pk::ERR } else { SOLID_EDGE };
    form.tree.set_style(picker, style);
    form.tree.add_child(top, picker);

    let bottom = if single { top } else { row(form.tree, panel, &format!("{row_id}::actions"), 20.0, 2.0) };
    if !single {
        let size = slice.map(|slice| [slice.rect_px[2], slice.rect_px[3]]).or_else(|| src.as_ref().and_then(|path| image::image_dimensions(path).ok().map(|(w, h)| [w, h])));
        let summary = match (meta, size) {
            (Some(meta), Some([w, h])) => format!("{} {w}×{h}", if meta.sprite.srgb { "sRGB" } else { "Linear" }),
            _ if solid => "Solid".into(),
            _ => "Missing".into(),
        };
        let color = match form.state.particle_inspector.frame_assets.get(frame) {
            Some(FrameAssetProblem::Atlas) => pk::OK, Some(FrameAssetProblem::Fallback(..)) => pk::WARN,
            _ if is_missing => pk::ERR, _ => MUTED,
        };
        text(form.tree, bottom, &format!("{row_id}::summary"), &summary, color, None);
    }
    for (action, glyph, enabled) in [
        ("Up", "↑", form.editable && index > 0), ("Down", "↓", form.editable && index + 1 < value.frames.len()),
        ("Ping", "⌖", src.is_some()), (if is_missing { "Convert" } else { "SetEmpty" }, "∅", form.editable && !solid),
        ("Delete", "✕", form.editable),
    ] { button(form, bottom, &format!("{PREFIX}{action}_{index}"), glyph, [22.0, 20.0], enabled); }
}

fn thumb(tree: &mut UiTree, parent: UiNodeId, id: &str, view: Option<u32>, solid: bool, missing: bool) {
    let kind = view.map_or(WidgetKind::Panel, |view_id| WidgetKind::ViewportSlot { view_id, title: String::new() });
    let node = tree.spawn(format!("{id}::thumbnail"), kind, UiStyle {
        width: Some(20.0), height: Some(20.0), flex_shrink: 0.0, corner_radius: 0.0,
        fill_color: SOLID_BG, border_color: if missing { pk::ERR } else { SOLID_EDGE }, border_width: 1.0, ..Default::default()
    });
    tree.add_child(parent, node);
    if solid { text(tree, node, &format!("{id}::solid"), "□", MUTED, Some(17.0)); }
    if missing {
        for i in 0..16 {
            let tile = tree.spawn(format!("{id}::tile-{i}"), WidgetKind::Panel, UiStyle {
                absolute_pos: Some([5.0 * (i % 4) as f32, 5.0 * (i / 4) as f32]), width: Some(5.0), height: Some(5.0),
                fill_color: if (i + i / 4) % 2 == 0 { [1.0, 0.0, 1.0, 1.0] } else { [0.16, 0.0, 0.16, 1.0] },
                corner_radius: 0.0, ..Default::default()
            });
            tree.add_child(node, tile);
        }
    }
}

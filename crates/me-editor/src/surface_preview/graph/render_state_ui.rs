//! Toolbar controls for material graph render state (Blend, Cull, Depth Write, Alpha Cutoff).
use super::{Document, EditorState, editable, view};
use crate::{kit, theme_ext::pk};
use me_asset::surface_shader::{BlendMode, CullMode, RenderState};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const CUTOFF_STEP: f32 = 0.05;
const BAR_PAD_Y: f32 = 3.0;
const ROW_H: f32 = 22.0;
const ROW_STEP: f32 = 25.0;
const STEP_BTN_W: f32 = 22.0;
const CUTOFF_READOUT_W: f32 = 68.0;
const CUTOFF_GAP: f32 = 2.0;

pub(super) fn inferred_depth_override(state: &RenderState) -> bool {
    state.blend.is_transparent() == state.depth_write
}

fn step_cutoff(current: f32, delta: f32) -> f32 {
    let stepped = ((current + delta) / CUTOFF_STEP).round() * CUTOFF_STEP;
    let clamped = stepped.clamp(0.0, 1.0);
    if clamped == 0.0 { 0.0 } else { clamped }
}

pub(super) fn handle_click(doc: &mut Document, name: &str) -> bool {
    let before = doc.graph.clone();
    let mut next = doc.graph.render_state;
    match name {
        "GraphBlend" => {
            next.blend = next.blend.next();
            if !doc.depth_write_override {
                if next.blend.is_transparent() {
                    next.depth_write = false;
                } else {
                    next.depth_write = true;
                }
            }
        }
        "GraphCull" => {
            next.cull = next.cull.next();
        }
        "GraphDepthWrite" => {
            next.depth_write = !next.depth_write;
            doc.depth_write_override = inferred_depth_override(&next);
        }
        "GraphAlphaDec" => {
            next.alpha_cutoff = step_cutoff(next.alpha_cutoff, -CUTOFF_STEP);
        }
        "GraphAlphaInc" => {
            next.alpha_cutoff = step_cutoff(next.alpha_cutoff, CUTOFF_STEP);
        }
        _ => return false,
    }
    if next != before.render_state {
        doc.graph.render_state = next;
        doc.changed(before);
    }
    true
}

pub(super) fn draw_bar(
    tree: &mut UiTree,
    state: &EditorState,
    doc: &Document,
    root: UiNodeId,
    top_y: f32,
    width: f32,
) -> f32 {
    let rs = doc.graph.render_state;
    let can_edit = editable(state);

    let blend_text = format!("Blend: {}", rs.blend.label());
    let cull_text = format!("Cull: {}", rs.cull.label());
    let depth_text = if rs.depth_write { "Depth: On" } else { "Depth: Off" };
    let cutoff_text = format!("Cut: {:.2}", rs.alpha_cutoff);

    let max_w = (width - 20.0).max(24.0);
    let blend_w = kit::text_btn_width("Blend: AlphaBlend", false, false).min(max_w);
    let cull_w = kit::text_btn_width("Cull: Front", false, false).min(max_w);
    let depth_w = kit::text_btn_width("Depth: Off", false, false).min(max_w);
    let cutoff_group_w = STEP_BTN_W + CUTOFF_GAP + CUTOFF_READOUT_W + CUTOFF_GAP + STEP_BTN_W;

    let mut x = 54.0;
    let mut y = BAR_PAD_Y;
    let mut place = |w: f32| {
        if x + w + 10.0 > width && x > 10.0 {
            x = 10.0;
            y += ROW_STEP;
        }
        let rect = [x, y, w, ROW_H];
        x += w + 4.0;
        rect
    };

    let blend_rect = place(blend_w);
    let cull_rect = place(cull_w);
    let depth_rect = place(depth_w);
    let cutoff_rect = place(cutoff_group_w);
    let bar_h = y + ROW_H + BAR_PAD_Y;

    let bar = view::panel(tree, root, "GraphRenderStateBar", [0.0, top_y, width, bar_h], pk::MENU_BAR, true);
    view::label(tree, bar, "GraphRenderStateLabel", [11.0, BAR_PAD_Y, 41.0, ROW_H], "State", 11.0, pk::MUTED, FontKind::SansSemibold);

    view::button(tree, state, bar, "GraphBlend", blend_rect, &blend_text, None, can_edit, rs.blend != BlendMode::Opaque);
    view::button(tree, state, bar, "GraphCull", cull_rect, &cull_text, None, can_edit, rs.cull != CullMode::Back);
    view::button(tree, state, bar, "GraphDepthWrite", depth_rect, depth_text, None, can_edit, !rs.depth_write);

    let [cx, cy, _, ch] = cutoff_rect;
    view::button(tree, state, bar, "GraphAlphaDec", [cx, cy, STEP_BTN_W, ch], "-", None, can_edit && rs.alpha_cutoff > 0.0, false);

    let rx = cx + STEP_BTN_W + CUTOFF_GAP;
    let readout = tree.spawn(
        "GraphAlphaValue",
        WidgetKind::Panel,
        UiStyle {
            absolute_pos: Some([rx, cy]),
            width: Some(CUTOFF_READOUT_W),
            height: Some(ch),
            fill_color: pk::INPUT,
            border_color: if rs.alpha_cutoff > 0.0 { pk::ACCENT } else { pk::INPUT_BORDER },
            border_width: 1.0,
            corner_radius: 3.0,
            clip_children: true,
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(bar, readout);
    let val = view::label(tree, readout, "GraphAlphaText", [4.0, 0.0, CUTOFF_READOUT_W - 8.0, ch], cutoff_text, 10.5, pk::HI, FontKind::Mono);
    tree.get_mut(val).unwrap().style.text_align = TextAlign::Center;

    let ix = rx + CUTOFF_READOUT_W + CUTOFF_GAP;
    view::button(tree, state, bar, "GraphAlphaInc", [ix, cy, STEP_BTN_W, ch], "+", None, can_edit && rs.alpha_cutoff < 1.0, false);

    bar_h
}

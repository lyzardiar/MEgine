//! Unity-aligned `Animator` Controller State-Machine Graph Window (`"animator"` — 11th Dockable Panel):
//! - Left `Parameters | Layers` sidebar with live `Float` sliders, `Bool` checkboxes, `Trigger` radio pulses, & selected State/Transition inspector
//! - Right interactive Blueprint Graph Canvas: `Entry` (green), `Any State` (teal), `Exit` (red), `Default` (Unity orange), and custom State cards
//! - Directed transition links with clickable condition badges, live state progress bars, LMB state node dragging, & MMB/RMB canvas panning.

use crate::insp_widgets::slider_row;
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use crate::tool_state::{AnimatorSelection, AnimatorSidebarTab};
use me_anim::{AnimatorController, AnimatorParamValue};
use me_app::App;
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 30.0;
const COL_DEFAULT: [f32; 4] = [0.88, 0.42, 0.08, 1.0];

pub fn build_animator_body(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn(
        "AnimatorBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 0.0,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let Some(e) = state.inspected_entity().filter(|e| app.world.get_entity(*e).is_ok()) else {
        build_empty_animator(tree, root, state, w, h, "No GameObject selected", "Select an entity in Hierarchy to inspect or edit its Animator Controller.", false);
        return root;
    };
    let ent_name = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
    let Some(ctrl) = crate::inspector_anim2d::controller(state, app) else {
        build_empty_animator(
            tree,
            root,
            state,
            w,
            h,
            &format!("'{ent_name}' has no AnimatorController"),
            "Attach an AnimatorController component to author state machines, parameters, and cross-fade transitions.",
            true,
        );
        return root;
    };

    let live = crate::inspector_anim2d::live_controller(state, app, ctrl);
    let mut parameters = None;
    if state.is_playing && state.animator2d.active.is_some() && live.is_none() {
        let mut ctrl = ctrl.clone();
        crate::animator_blend_preview::live_parameters(state, &mut ctrl);
        parameters = Some(ctrl);
    }
    let ctrl = live.as_ref().or(parameters.as_ref()).unwrap_or(ctrl);

    // 1. Top Toolbar
    let compact = w < 680.0;
    let narrow = w < 480.0;
    let bar_h = if narrow { 52.0 } else { BAR_H };
    let bar = if narrow {
        tree.spawn("AnimatorBar", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(bar_h), direction: FlexDir::Column, flex_shrink: 0.0, ..Default::default() })
    } else { kit::row(tree, "AnimatorBar", bar_h, 4.0, [6.0, 6.0]) };
    let title_row = if narrow {
        let row = kit::row(tree, "AnimatorBar::primary", 26.0, 4.0, [6.0; 2]);
        tree.add_child(bar, row);
        row
    } else { bar };
    let tools_row = if narrow {
        let row = kit::row(tree, "AnimatorBar::tools", 26.0, 4.0, [6.0; 2]);
        tree.add_child(bar, row);
        row
    } else { bar };
    for (id, lbl, tab) in [
        ("AnimTab_Params", if compact { "Params" } else { "Parameters" }, AnimatorSidebarTab::Parameters),
        ("AnimTab_Layers", "Layers", AnimatorSidebarTab::Layers),
    ] {
        let act = state.tools.anim_sidebar == tab;
        let b = kit::text_btn(tree, state, id, None, lbl, false, 21.0, true, act, if act { pk::PINK } else { pk::MUTED });
        tree.add_child(title_row, b);
    }
    let v1 = kit::vsep(tree, "AnimatorBar::v1", 16.0);
    tree.add_child(title_row, v1);
    let title = if compact { crate::inspector_anim2d::short(&ctrl.controller_name, if narrow { 12 } else { 16 }) } else { format!("{ent_name} · {}.controller", ctrl.controller_name) };
    let (name, title, color) = state.tools.anim_pending_src.as_ref().map_or(("AnimatorBar::ctrl", title, pk::HI),
        |src| ("AnimatorBar::pend", if compact { "Pick target · Esc".into() } else { format!("Select target state for '{src} → …' (Esc to cancel)") }, pk::WARN));
    let badge = kit::text_grow(tree, name, &title, 11.5, color, FontKind::SansSemibold);
    tree.add_child(title_row, badge);
    if crate::inspector_anim2d::controller_dirty(state) {
        let dirty = kit::text(tree, "AnimatorBar::dirty", "Clip *", 11.0, pk::HI, FontKind::SansSemibold, None);
        tree.add_child(title_row, dirty);
    }

    let live_b = kit::text_btn(
        tree,
        state,
        "AnimLiveLinkBtn",
        if compact { None } else { Some(ic::ACTIVITY) },
        if compact { "Live" } else { "Auto Live Link" },
        false,
        21.0,
        true,
        state.tools.anim_live_link,
        if state.tools.anim_live_link { pk::OK } else { pk::MUTED },
    );
    let add_s = kit::text_btn(tree, state, "AnimAddStateBtn", if compact { None } else { Some(ic::PLUS) }, if compact { "+State" } else { "Add State" }, false, 21.0, true, false, pk::PINK);
    let rst_v = kit::icon_btn(tree, state, "AnimResetViewBtn", ic::CROSSHAIR, 22.0, 12.5, false, pk::TEXT);
    tree.set_style(rst_v, UiStyle { height: Some(21.0), ..tree.get(rst_v).unwrap().style });
    let save_b = if compact {
        let id = "AnimSaveAssetBtn";
        let button = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: state.hovered == id, pressed: false },
            UiStyle { width: Some(22.0), height: Some(21.0), align_items: Some(Align::Center), justify: Some(Align::Center), corner_radius: 4.0,
                fill_color: if state.hovered == id { pk::HOVER } else { pk::CLEAR }, flex_shrink: 0.0, ..Default::default() });
        let icon = kit::icon(tree, "AnimSaveAssetBtn::lbl", ic::SAVE, 12.5, pk::TEXT);
        tree.add_child(button, icon);
        button
    } else { kit::text_btn(tree, state, "AnimSaveAssetBtn", Some(ic::SAVE), "Save", false, 21.0, true, false, pk::TEXT) };
    for b in [live_b, add_s, rst_v, save_b] {
        tree.add_child(tools_row, b);
    }
    tree.add_child(root, bar);
    let bl = kit::hline(tree, "AnimatorBar::line");
    tree.add_child(root, bl);

    // 2. Main Split: Left Parameters/Layers + Mini-Inspector | Right Blueprint Canvas
    let content_h = (h - bar_h - 1.0).max(0.0);
    let side_w = if narrow { w } else if compact { 212.0 } else { 248.0 };
    let canvas_h = if narrow { (content_h * 0.52).floor() } else { content_h };
    let side_h = if narrow { (content_h - canvas_h - 1.0).max(0.0) } else { content_h };
    let split = tree.spawn("AnimatorSplit", WidgetKind::Panel, UiStyle {
        direction: if narrow { FlexDir::Column } else { FlexDir::Row }, width: Some(w), height: Some(content_h), flex_shrink: 0.0, ..Default::default()
    });
    let side = build_animator_sidebar(tree, app, state, ctrl, side_w, side_h, narrow);
    let canvas_w = if narrow { w } else { w - side_w - 1.0 };
    let canvas = crate::animator_panel_canvas::build_graph_canvas(tree, state, ctrl, app, canvas_w, canvas_h);
    let divider = tree.spawn("AnimatorSplit::line", WidgetKind::Panel, UiStyle {
        width: Some(if narrow { w } else { 1.0 }), height: Some(if narrow { 1.0 } else { content_h }), corner_radius: 0.0, fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default()
    });
    for child in if narrow { [canvas, divider, side] } else { [side, divider, canvas] } { tree.add_child(split, child); }
    tree.add_child(root, split);
    root
}

fn build_animator_sidebar(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    ctrl: &AnimatorController,
    w: f32,
    h: f32,
    narrow: bool,
) -> UiNodeId {
    let scroll = tree.spawn("AnimatorSidebarScroll", WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(h), clip_children: true, fill_color: pk::SIDE, flex_shrink: 0.0, ..Default::default()
    });
    let side = tree.spawn(
        "AnimatorSidebar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            absolute_pos: Some([0.0, -state.tools.anim_scroll]),
            gap: 5.0,
            pad: Some([6.0, 8.0, 6.0, 8.0]),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    if state.tools.anim_sidebar == AnimatorSidebarTab::Layers {
        let hdr = kit::text(tree, "AnimLay::hdr", "CONTROLLER LAYERS", 10.0, pk::MUTED, FontKind::SansSemibold, None);
        tree.add_child(side, hdr);
        let card = tree.spawn(
            "AnimLayerCard_0",
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Column,
                gap: 3.0,
                pad: Some([8.0, 6.0, 8.0, 6.0]),
                corner_radius: 4.0,
                border_width: 1.0,
                border_color: pk::PINK,
                fill_color: pk::SEL,
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let t1 = kit::text(tree, "AnimLay::n", "Base Layer  (Weight: 1.00)", 11.5, pk::WHITE, FontKind::SansSemibold, None);
        let t2 = kit::text(
            tree,
            "AnimLay::s",
            &format!("{} states · {} transitions · Override", ctrl.states.len(), ctrl.transitions.len()),
            10.0,
            pk::TEXT,
            FontKind::Mono,
            None,
        );
        tree.add_child(card, t1);
        tree.add_child(card, t2);
        tree.add_child(side, card);
    } else {
        let add_row = kit::row(tree, "AnimParamAddRow", 22.0, 4.0, [0.0, 0.0]);
        let ph = kit::text_grow(tree, "AnimParam::hdr", "PARAMS", 10.0, pk::MUTED, FontKind::SansSemibold);
        tree.add_child(add_row, ph);
        for (id, lbl) in [
            ("AnimAddParam_Float", "+Float"),
            ("AnimAddParam_Bool", "+Bool"),
            ("AnimAddParam_Trig", "+Trig"),
        ] {
            let b = kit::text_btn(tree, state, id, None, lbl, false, 20.0, true, false, pk::TEXT);
            tree.add_child(add_row, b);
        }
        tree.add_child(side, add_row);

        for (pi, p) in ctrl.parameters.iter().enumerate() {
            let box_n = tree.spawn(
                format!("AnimParamBox_{pi}"),
                WidgetKind::Panel,
                UiStyle {
                    direction: FlexDir::Column,
                    gap: 2.0,
                    pad: Some([6.0, 4.0, 6.0, 4.0]),
                    corner_radius: 4.0,
                    fill_color: if pi % 2 == 0 { pk::ZEBRA } else { pk::TITLE },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
            );
            match p.value {
                AnimatorParamValue::Float(v) => {
                    slider_row(tree, box_n, &format!("Slider_AnimParam_{pi}"), &p.name, v, 0.0, 2.0);
                }
                AnimatorParamValue::Bool(b) => {
                    crate::inspector_anim2d::button(tree, state, box_n, &format!("AnimParamToggle_{pi}"), &format!("{} {} (Bool)", if b { "✓" } else { "□" }, crate::inspector_anim2d::short(&p.name, 19)), pk::TEXT);
                }
                AnimatorParamValue::Trigger(armed) => {
                    let queued = armed && crate::animator_blend_preview::queued(state, app, ctrl);
                    let r = kit::row(tree, format!("AnimTrigRow_{pi}"), 22.0, 6.0, [2.0, 2.0]);
                    let l = kit::text_grow(tree, format!("AnimTrigRow_{pi}::l"), &format!("{} (Trigger)", p.name), 11.5, pk::TEXT, FontKind::Sans);
                    let fire = kit::text_btn(
                        tree,
                        state,
                        &format!("AnimParamTrig_{pi}"),
                        Some(ic::CIRCLE),
                        if queued { "Armed! (Queued)" } else if armed { "Armed!" } else { "Fire" },
                        false,
                        20.0,
                        true,
                        armed,
                        if armed { pk::WARN } else { pk::INFO },
                    );
                    if queued {
                        tree.set_style(fire, UiStyle { fill_color: crate::theme_ext::hex(0x332614), border_color: pk::WARN, ..tree.get(fire).unwrap().style });
                    }
                    tree.add_child(r, l);
                    tree.add_child(r, fire);
                    tree.add_child(box_n, r);
                }
                AnimatorParamValue::Int(iv) => {
                    let r = kit::row(tree, format!("AnimIntRow_{pi}"), 22.0, 4.0, [2.0, 2.0]);
                    let l = kit::text_grow(tree, format!("AnimIntRow_{pi}::l"), &format!("{} (Int)", p.name), 11.5, pk::TEXT, FontKind::Sans);
                    let dec = kit::icon_btn(tree, state, &format!("AnimParamDec_{pi}"), ic::MINUS, 20.0, 11.0, false, pk::TEXT);
                    let vl = kit::text(tree, format!("AnimIntRow_{pi}::v"), &format!("{iv}"), 11.0, pk::HI, FontKind::Mono, Some(24.0));
                    let inc = kit::icon_btn(tree, state, &format!("AnimParamInc_{pi}"), ic::PLUS, 20.0, 11.0, false, pk::TEXT);
                    for c in [l, dec, vl, inc] {
                        tree.add_child(r, c);
                    }
                    tree.add_child(box_n, r);
                }
            }
            tree.add_child(side, box_n);
        }
    }

    let sln = kit::hline(tree, "AnimSide::line");
    tree.add_child(side, sln);

    // Selected Node / Transition Mini-Inspector
    match state.tools.anim_selected {
        AnimatorSelection::State(si) if si < ctrl.states.len() => {
            let st = &ctrl.states[si];
            let hdr = kit::text(tree, "AnimSel::hdr", &format!("STATE: {}", st.name), 10.5, pk::WARN, FontKind::SansSemibold, None);
            let mot = kit::text(tree, "AnimSel::mot", &format!("Motion: {}", st.motion), 10.0, pk::MUTED, FontKind::Mono, None);
            tree.add_child(side, hdr);
            if state.animator2d.active.is_some() { crate::inspector_anim2d::animator_state(tree, app, state, side, st.motion_2d.as_ref()); }
            else { tree.add_child(side, mot); }
            slider_row(tree, side, "Slider_AnimStateSpeed", "Speed", st.speed, 0.1, 3.0);
            crate::inspector_anim2d::button(tree, state, side, "AnimStateLoopToggle", if st.looping { "✓ Loop Time" } else { "□ Loop Time" }, pk::TEXT);
            let acts = kit::row(tree, "AnimSel::acts", 22.0, 4.0, [0.0, 0.0]);
            let mk = kit::text_btn(tree, state, "AnimBeginTransBtn", Some(ic::ARROW_RIGHT), "Transition", false, 20.0, true, false, pk::INFO);
            let df = kit::text_btn(tree, state, "AnimSetDefaultBtn", Some(ic::STAR), "Set Default", false, 20.0, true, ctrl.default_state == st.name, COL_DEFAULT);
            tree.add_child(acts, mk);
            tree.add_child(acts, df);
            tree.add_child(side, acts);
        }
        AnimatorSelection::Transition(ti) if ti < ctrl.transitions.len() => {
            let tr = &ctrl.transitions[ti];
            if state.animator2d.active.is_some() {
                crate::inspector_anim2d_blend::build(tree, app, state, side, ctrl, tr, w - 12.0, narrow || w < 240.0);
            } else {
                let hdr = kit::text(tree, "AnimSel::thdr", &format!("TRANSITION: {} → {}", tr.from_state, tr.to_state), 10.5, pk::INFO, FontKind::SansSemibold, None);
                tree.add_child(side, hdr);
                slider_row(tree, side, "Slider_AnimTransDur", "Blend (s)", tr.duration, 0.02, 1.0);
                crate::inspector_anim2d::button(tree, state, side, "AnimTransExitToggle", if tr.has_exit_time { "✓ Has Exit Time" } else { "□ Has Exit Time" }, pk::TEXT);
            }
        }
        AnimatorSelection::AnyState => {
            crate::inspector_anim2d::button(tree, state, side, "AnimBeginTransBtn", "Make Transition", pk::INFO);
        }
        _ => {
            let tip = kit::text(tree, "AnimSel::none", "Click a State or Transition pill to edit", 10.0, pk::MUTED, FontKind::Sans, None);
            tree.add_child(side, tip);
        }
    }
    crate::inspector_anim2d_blend::readout(tree, app, state, side, ctrl, w - 12.0, narrow);
    tree.add_child(scroll, side);
    scroll
}

#[allow(clippy::too_many_arguments)]
fn build_empty_animator(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32, h: f32, title: &str, subtitle: &str, show_add: bool) {
    let b = tree.spawn(
        "AnimatorEmpty",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 8.0, align_items: Some(Align::Center), justify: Some(Align::Center), ..Default::default() },
    );
    let t1 = tree.spawn("AnimatorEmpty::t1", WidgetKind::Label { text: title.into(), font_size: 13.0 }, UiStyle { height: Some(20.0), text_color: pk::HI, font: FontKind::SansSemibold, text_align: TextAlign::Center, ..Default::default() });
    let t2 = tree.spawn("AnimatorEmpty::t2", WidgetKind::Label { text: subtitle.into(), font_size: 12.0 }, UiStyle { height: Some(18.0), text_color: pk::MUTED, text_align: TextAlign::Center, ..Default::default() });
    tree.add_child(b, t1);
    tree.add_child(b, t2);
    if show_add {
        let btn = kit::text_btn(tree, state, "AddComp_Animator", Some(ic::PLUS), "Create Locomotion Animator", false, 26.0, true, true, pk::PINK);
        tree.add_child(b, btn);
    }
    tree.add_child(parent, b);
}

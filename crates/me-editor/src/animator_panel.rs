//! Unity-aligned `Animator` Controller State-Machine Graph Window (`"animator"` — 11th Dockable Panel):
//! - Left `Parameters | Layers` sidebar with live `Float` sliders, `Bool` checkboxes, `Trigger` radio pulses, & selected State/Transition inspector
//! - Right interactive Blueprint Graph Canvas: `Entry` (green), `Any State` (teal), `Exit` (red), `Default` (Unity orange), and custom State cards
//! - Directed transition links with clickable condition badges, live state progress bars, LMB state node dragging, & MMB/RMB canvas panning.

use crate::insp_widgets::{checkbox_box, checkbox_row, slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::{pk, with_alpha};
use crate::tool_state::{AnimatorSelection, AnimatorSidebarTab};
use me_anim::{AnimatorController, AnimatorParamValue, ConditionOp};
use me_app::App;
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 30.0;
const SIDE_W: f32 = 228.0;
const NODE_W: f32 = 124.0;
const NODE_H: f32 = 48.0;
const SPEC_W: f32 = 114.0;
const SPEC_H: f32 = 40.0;

const COL_ENTRY: [f32; 4] = [0.10, 0.56, 0.28, 1.0];
const COL_ANY: [f32; 4] = [0.06, 0.52, 0.49, 1.0];
const COL_EXIT: [f32; 4] = [0.72, 0.16, 0.18, 1.0];
const COL_DEFAULT: [f32; 4] = [0.88, 0.42, 0.08, 1.0];
const COL_STATE: [f32; 4] = [0.22, 0.27, 0.36, 1.0];
const COL_ACTIVE: [f32; 4] = [0.12, 0.54, 0.86, 1.0];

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

    let skin3d = crate::animator_skin3d_ext::entity_controller(app, e);
    let skin_compact = skin3d && w < 520.0;
    let live = if state.is_playing && state.animator2d.active.is_some() { crate::inspector_anim2d::live_controller(state, app, ctrl) } else { None };
    let ctrl = live.as_ref().unwrap_or(ctrl);

    // 1. Top Toolbar
    let compact = w < 680.0;
    let bar = kit::row(tree, "AnimatorBar", BAR_H, 5.0, [8.0, 8.0]);
    crate::animator_skin3d_ext::sidebar_tabs(tree, state, bar, skin_compact);
    let v1 = kit::vsep(tree, "AnimatorBar::v1", 16.0);
    tree.add_child(bar, v1);
    let title = if compact { ctrl.controller_name.clone() } else { format!("{ent_name} · {}.controller", ctrl.controller_name) };
    let (name, title, color) = state.tools.anim_pending_src.as_ref().map_or(("AnimatorBar::ctrl", title, pk::HI),
        |src| ("AnimatorBar::pend", format!("Click target state for '{src} → ...'"), pk::WARN));
    let badge = kit::text_grow(tree, name, &title, 11.5, color, FontKind::SansSemibold);
    tree.add_child(bar, badge);
    if crate::inspector_anim2d::controller_dirty(state) {
        let dirty = kit::text(tree, "AnimatorBar::dirty", "Clip *", 11.0, pk::HI, FontKind::SansSemibold, None);
        tree.add_child(bar, dirty);
    }

    let live_b = kit::text_btn(
        tree,
        state,
        "AnimLiveLinkBtn",
        Some(ic::ACTIVITY),
        if compact { "Live Link" } else { "Auto Live Link" },
        false,
        21.0,
        true,
        state.tools.anim_live_link,
        if state.tools.anim_live_link { pk::OK } else { pk::MUTED },
    );
    let add_s = kit::text_btn(tree, state, "AnimAddStateBtn", Some(ic::PLUS), "Add State", false, 21.0, true, false, pk::PINK);
    let rst_v = kit::icon_btn(tree, state, "AnimResetViewBtn", ic::CROSSHAIR, 22.0, 12.5, false, pk::TEXT);
    let save_b = kit::text_btn(tree, state, "AnimSaveAssetBtn", Some(ic::SAVE), "Save", false, 21.0, true, false, pk::TEXT);
    for b in [live_b, add_s, rst_v, save_b] {
        if state.is_playing && state.animator2d.active.is_some() && (b == add_s || b == save_b) { continue; }
        tree.add_child(bar, b);
    }
    tree.add_child(root, bar);
    let bl = kit::hline(tree, "AnimatorBar::line");
    tree.add_child(root, bl);

    // 2. Main Split: Left Parameters/Layers + Mini-Inspector | Right Blueprint Canvas
    let content_h = (h - BAR_H - 1.0).max(80.0);
    let show_side = !skin_compact && (w >= 520.0 || state.animator2d.active.is_some());
    let side_w = if show_side { SIDE_W.min(w * 0.48) } else { 0.0 };
    let split = tree.spawn(
        "AnimatorSplit",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(w), height: Some(content_h), flex_shrink: 0.0, ..Default::default() },
    );

    if show_side {
        let side = build_animator_sidebar(tree, app, state, ctrl, skin3d.then_some(e), side_w, content_h);
        tree.add_child(split, side);
        let vs = tree.spawn("AnimatorSplit::v", WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(content_h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(split, vs);
    }

    let canvas_w = (w - if show_side { side_w + 1.0 } else { 0.0 }).max(180.0);
    let canvas = build_graph_canvas(tree, state, ctrl, canvas_w, content_h);
    tree.add_child(split, canvas);
    if skin_compact && state.skin_ui.sidebar {
        let sidebar = build_animator_sidebar(tree, app, state, ctrl, Some(e), SIDE_W.min(w), content_h);
        crate::animator_skin3d_ext::float_sidebar(tree, sidebar);
        tree.add_child(split, sidebar);
    }
    tree.add_child(root, split);
    root
}

fn build_animator_sidebar(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    ctrl: &AnimatorController,
    skin3d: Option<me_ecs::Entity>,
    w: f32,
    h: f32,
) -> UiNodeId {
    let is_2d = skin3d.is_none() && state.animator2d.active.is_some();
    let viewport = tree.spawn(
        "AnimatorSidebar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 5.0,
            pad: if is_2d { None } else { Some([10.0, 8.0, 10.0, 8.0]) },
            fill_color: pk::SIDE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let side = if is_2d {
        let content = tree.spawn("Animator2dSidebarContent", WidgetKind::Panel, UiStyle {
            direction: FlexDir::Column, width: Some(w), gap: 5.0, pad: Some([10.0, 8.0, 10.0, 8.0]),
            absolute_pos: Some([0.0, -state.animator2d.blend.scroll.get()]), ..Default::default()
        });
        tree.add_child(viewport, content);
        content
    } else { viewport };
    let selection = if is_2d {
        let column = tree.spawn("Animator2dState", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 5.0, ..Default::default() });
        tree.add_child(side, column);
        column
    } else { side };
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
    } else if !is_2d || !state.is_playing {
        let add_row = kit::row(tree, "AnimParamAddRow", 22.0, 4.0, [0.0, 0.0]);
        let ph = kit::text_grow(tree, "AnimParam::hdr", "PARAMS", 10.0, pk::MUTED, FontKind::SansSemibold);
        if !is_2d || w >= 215.0 { tree.add_child(add_row, ph); }
        for (id, lbl) in [
            ("AnimAddParam_Float", "+Float"),
            ("AnimAddParam_Bool", "+Bool"),
            ("AnimAddParam_Trig", "+Trig"),
        ] {
            let b = kit::text_btn(tree, state, id, None, lbl, false, 19.0, true, false, pk::TEXT);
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
            if is_2d {
                crate::inspector_anim2d::blend::parameter(tree, state, box_n, pi, p, w - 28.0);
                tree.add_child(side, box_n);
                continue;
            }
            match p.value {
                AnimatorParamValue::Float(v) => {
                    slider_row(tree, box_n, &format!("Slider_AnimParam_{pi}"), &p.name, v, 0.0, 2.0);
                }
                AnimatorParamValue::Bool(b) => {
                    checkbox_row(tree, box_n, &format!("AnimParamToggle_{pi}"), &format!("{} (Bool)", p.name), b);
                }
                AnimatorParamValue::Trigger(armed) => {
                    let r = kit::row(tree, format!("AnimTrigRow_{pi}"), 22.0, 6.0, [2.0, 2.0]);
                    let l = kit::text_grow(tree, format!("AnimTrigRow_{pi}::l"), &format!("{} (Trigger)", p.name), 11.5, pk::TEXT, FontKind::Sans);
                    let fire = kit::text_btn(
                        tree,
                        state,
                        &format!("AnimParamTrig_{pi}"),
                        Some(ic::CIRCLE),
                        if armed { "Armed!" } else { "Fire" },
                        false,
                        20.0,
                        true,
                        armed,
                        if armed { pk::WARN } else { pk::INFO },
                    );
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

    let ssp = kit::spacer(tree, "AnimSide::sp");
    let sln = kit::hline(tree, "AnimSide::line");
    if !is_2d { tree.add_child(side, ssp); }
    tree.add_child(selection, sln);

    // Selected Node / Transition Mini-Inspector
    let selected = if is_2d && state.is_playing && state.tools.anim_selected == AnimatorSelection::None {
        ctrl.states.iter().position(|node| node.name == ctrl.current_state).map_or(AnimatorSelection::None, AnimatorSelection::State)
    } else { state.tools.anim_selected };
    let side = selection;
    match selected {
        AnimatorSelection::State(si) if si < ctrl.states.len() => {
            let st = &ctrl.states[si];
            let name = if is_2d { crate::inspector_anim2d::short(&st.name, ((w - 62.0) / 6.0).max(4.0) as usize) } else { st.name.clone() };
            let hdr = kit::text(tree, "AnimSel::hdr", &format!("STATE: {name}"), 10.5, pk::WARN, FontKind::SansSemibold, None);
            let mot = kit::text(tree, "AnimSel::mot", &format!("Motion: {}", st.motion), 10.0, pk::MUTED, FontKind::Mono, None);
            tree.add_child(side, hdr);
            if let Some(entity) = skin3d { crate::animator_skin3d_ext::motion_picker(tree, app, state, side, entity, st, w - 20.0); }
            else if is_2d { crate::inspector_anim2d::blend::build(tree, state, app, side, st, w - 20.0); }
            if is_2d && state.is_playing { return viewport; }
            if !is_2d && skin3d.is_none() { tree.add_child(side, mot); }
            slider_row(tree, side, "Slider_AnimStateSpeed", "Speed", st.speed, 0.1, 3.0);
            checkbox_row(tree, side, "AnimStateLoopToggle", "Loop Time", st.looping);
            let acts = kit::row(tree, "AnimSel::acts", 22.0, 4.0, [0.0, 0.0]);
            let icons = !is_2d || w > 215.0;
            let mk = kit::text_btn(tree, state, "AnimBeginTransBtn", icons.then_some(ic::ARROW_RIGHT), "Transition", false, 20.0, true, false, pk::INFO);
            let df = kit::text_btn(tree, state, "AnimSetDefaultBtn", icons.then_some(ic::STAR), "Set Default", false, 20.0, true, ctrl.default_state == st.name, COL_DEFAULT);
            tree.add_child(acts, mk);
            tree.add_child(acts, df);
            tree.add_child(side, acts);
        }
        AnimatorSelection::Transition(ti) if ti < ctrl.transitions.len() => {
            let tr = &ctrl.transitions[ti];
            let hdr = kit::text(tree, "AnimSel::thdr", &format!("TRANSITION: {} → {}", tr.from_state, tr.to_state), 10.5, pk::INFO, FontKind::SansSemibold, None);
            let cnd = tr.condition.as_ref().map(|c| c.summary()).unwrap_or_else(|| "Exit Time Only".into());
            let cl = kit::text(tree, "AnimSel::tcnd", &format!("Cond: {cnd}"), 10.0, pk::HI, FontKind::Mono, None);
            tree.add_child(side, hdr);
            tree.add_child(side, cl);
            if is_2d {
                crate::inspector_anim2d::events::animator_transition(tree, state, side, ctrl, tr, w - 20.0);
                if state.is_playing { return viewport; }
            } else { slider_row(tree, side, "Slider_AnimTransDur", "Blend (s)", tr.duration, 0.02, 1.0); }
            let exit = kit::row(tree, "AnimTransExitToggle_Row", 22.0, 5.0, [0.0, 0.0]);
            let label = kit::text(tree, "AnimTransExitToggle_Row::lbl", "Has Exit Time", 12.0, pk::TEXT, FontKind::Sans, None);
            let toggle = checkbox_box(tree, "AnimTransExitToggle", tr.has_exit_time);
            tree.add_child(exit, label);
            tree.add_child(exit, toggle);
            tree.add_child(side, exit);
        }
        _ => {
            let tip = kit::text(tree, "AnimSel::none", "Click a State or Transition pill to edit", 10.0, pk::MUTED, FontKind::Sans, None);
            tree.add_child(side, tip);
        }
    }
    if skin3d.is_some() { crate::animator_skin3d_ext::guard(tree, side, w - 20.0); }
    viewport
}

fn build_graph_canvas(
    tree: &mut UiTree,
    state: &EditorState,
    ctrl: &AnimatorController,
    w: f32,
    h: f32,
) -> UiNodeId {
    let canvas = tree.spawn(
        "AnimatorCanvas",
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            width: Some(w),
            height: Some(h),
            fill_color: [0.065, 0.072, 0.092, 1.0],
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let pan = state.tools.anim_pan;
    // Blueprint gridlines
    let step = 48.0f32;
    let ox = pan[0].rem_euclid(step);
    let oy = pan[1].rem_euclid(step);
    let mut gx = ox;
    let mut gi = 0usize;
    while gx < w {
        let gl = tree.spawn(
            format!("AnimGrid_v{gi}"),
            WidgetKind::Panel,
            UiStyle { width: Some(1.0), height: Some(h), fill_color: [0.11, 0.12, 0.16, 0.65], absolute_pos: Some([gx, 0.0]), ..Default::default() },
        );
        tree.add_child(canvas, gl);
        gx += step;
        gi += 1;
    }
    let mut gy = oy;
    let mut hj = 0usize;
    while gy < h {
        let gl = tree.spawn(
            format!("AnimGrid_h{hj}"),
            WidgetKind::Panel,
            UiStyle { width: Some(w), height: Some(1.0), fill_color: [0.11, 0.12, 0.16, 0.65], absolute_pos: Some([0.0, gy]), ..Default::default() },
        );
        tree.add_child(canvas, gl);
        gy += step;
        hj += 1;
    }

    let node_box = |name: &str| -> Option<[f32; 4]> {
        match name {
            "Entry" => Some([ctrl.entry_pos[0] + pan[0], ctrl.entry_pos[1] + pan[1] + 4.0, SPEC_W, SPEC_H]),
            "Any State" => Some([ctrl.any_state_pos[0] + pan[0], ctrl.any_state_pos[1] + pan[1] + 4.0, SPEC_W, SPEC_H]),
            "Exit" => Some([ctrl.exit_pos[0] + pan[0], ctrl.exit_pos[1] + pan[1] + 4.0, SPEC_W, SPEC_H]),
            other => {
                let p = ctrl.states.iter().find(|s| s.name == other)?.position;
                Some([p[0] + pan[0], p[1] + pan[1], NODE_W, NODE_H])
            }
        }
    };

    // Entry -> Default State orange wire
    if let (Some(ra), Some(rb)) = (node_box("Entry"), node_box(&ctrl.default_state)) {
        let (a, b) = edge_ports(ra, rb, 0.0);
        draw_wire(tree, canvas, "AnimWire_Entry", a, b, COL_DEFAULT, None, false, state);
    }

    // All Transitions (anchored cleanly to box borders + right-hand lane separation for bidirectional pairs!)
    for (ti, tr) in ctrl.transitions.iter().enumerate() {
        let (Some(ra), Some(rb)) = (node_box(&tr.from_state), node_box(&tr.to_state)) else {
            continue;
        };
        let has_reverse = ctrl.transitions.iter().any(|o| o.from_state == tr.to_state && o.to_state == tr.from_state);
        let (a, b) = edge_ports(ra, rb, if has_reverse { 10.5 } else { 0.0 });
        let is_blending = ctrl.active_transition.is_some_and(|(idx, _)| idx == ti);
        let is_sel = state.tools.anim_selected == AnimatorSelection::Transition(ti);
        let wire_col = if is_blending {
            pk::OK
        } else if is_sel {
            pk::WARN
        } else {
            [0.62, 0.72, 0.88, 0.85]
        };
        let pill_txt = tr
            .condition
            .as_ref()
            .map(|c| match c.op {
                ConditionOp::IfTrue => c.param.clone(),
                ConditionOp::IfFalse => format!("!{}", c.param),
                _ => format!("{} {} {:.1}", c.param, c.op.symbol(), c.threshold),
            })
            .unwrap_or_else(|| format!("Exit {:.0}%", tr.exit_time * 100.0));
        draw_wire(tree, canvas, &format!("AnimTrans_{ti}"), a, b, wire_col, Some(&pill_txt), is_sel || is_blending, state);
    }

    // Built-in Special Nodes (`Entry`, `Any State`, `Exit`)
    spawn_special_node(tree, canvas, "AnimNode_Entry", "Entry", "Default Entry", ctrl.entry_pos, pan, COL_ENTRY);
    spawn_special_node(tree, canvas, "AnimNode_Any", "Any State", "Global Interrupt", ctrl.any_state_pos, pan, COL_ANY);
    spawn_special_node(tree, canvas, "AnimNode_Exit", "Exit", "Machine Exit", ctrl.exit_pos, pan, COL_EXIT);

    // Authorable Locomotion States
    for (si, st) in ctrl.states.iter().enumerate() {
        let id = format!("AnimState_{si}");
        let is_def = st.name == ctrl.default_state;
        let is_cur = st.name == ctrl.current_state;
        let is_sel = state.tools.anim_selected == AnimatorSelection::State(si);
        let hdr_col = if is_def {
            COL_DEFAULT
        } else if is_cur {
            COL_ACTIVE
        } else {
            COL_STATE
        };
        let nx = st.position[0] + pan[0];
        let ny = st.position[1] + pan[1];

        let card = tree.spawn(
            id.clone(),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Column,
                width: Some(NODE_W),
                height: Some(NODE_H),
                corner_radius: 6.0,
                border_width: if is_sel || is_cur { 2.0 } else { 1.0 },
                border_color: if is_sel { pk::WHITE } else if is_cur { pk::OK } else { pk::INPUT_BORDER },
                shadow_blur: 10.0,
                fill_color: [0.12, 0.14, 0.18, 0.96],
                clip_children: true,
                absolute_pos: Some([nx, ny]),
                ..Default::default()
            },
        );
        let hdr = kit::row(tree, format!("{id}::hdr"), 22.0, 5.0, [8.0, 8.0]);
        tree.set_style(hdr, UiStyle { width: Some(NODE_W), fill_color: hdr_col, ..tree.get(hdr).unwrap().style });
        let glyph = if is_cur { ic::PLAY } else if is_def { ic::STAR } else { ic::ACTIVITY };
        let ic_n = kit::icon(tree, format!("{id}::ic"), glyph, 11.0, pk::WHITE);
        let ttl = kit::text_grow(tree, format!("{id}::t"), &st.name, 11.5, pk::WHITE, FontKind::SansSemibold);
        let spd = kit::text(tree, format!("{id}::s"), &format!("{:.1}x", st.speed), 9.5, pk::WHITE, FontKind::Mono, None);
        tree.add_child(hdr, ic_n);
        tree.add_child(hdr, ttl);
        tree.add_child(hdr, spd);
        tree.add_child(card, hdr);

        let body = kit::row(tree, format!("{id}::b"), 22.0, 4.0, [8.0, 8.0]);
        let clip_short = if state.animator2d.active.is_some() && st.blend_tree_2d_directional.is_some() { "2D Directional" } else if state.animator2d.active.is_some() && st.blend_tree_1d.is_some() { "1D Blend Tree" } else if state.animator2d.active.is_some() { st.motion_2d.as_ref().map_or("Empty Pose", |m| m.path.rsplit('/').next().unwrap_or(&m.path)) } else { st.motion.rsplit('/').next().unwrap_or(&st.motion) };
        let sub = kit::text_grow(tree, format!("{id}::m"), clip_short, 10.0, pk::TEXT, FontKind::Mono);
        tree.add_child(body, sub);
        tree.add_child(card, body);

        if is_cur {
            let prog_w = (ctrl.normalized_time.clamp(0.05, 1.0) * (NODE_W - 8.0)).max(6.0);
            let pbar = tree.spawn(
                format!("{id}::prog"),
                WidgetKind::Panel,
                UiStyle { width: Some(prog_w), height: Some(3.5), corner_radius: 1.5, fill_color: pk::OK, absolute_pos: Some([4.0, NODE_H - 5.5]), ..Default::default() },
            );
            tree.add_child(card, pbar);
        }
        tree.add_child(canvas, card);
    }
    canvas
}

#[allow(clippy::too_many_arguments)]
fn spawn_special_node(tree: &mut UiTree, canvas: UiNodeId, id: &str, title: &str, sub: &str, pos: [f32; 2], pan: [f32; 2], col: [f32; 4]) {
    let card = tree.spawn(
        format!("{id}::box"),
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(SPEC_W),
            height: Some(SPEC_H),
            corner_radius: SPEC_H * 0.5,
            border_width: 1.5,
            border_color: with_alpha(pk::WHITE, 0.45),
            shadow_blur: 8.0,
            fill_color: col,
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            absolute_pos: Some([pos[0] + pan[0], pos[1] + pan[1] + 4.0]),
            ..Default::default()
        },
    );
    let t1 = kit::text(tree, format!("{id}::t1"), title, 11.5, pk::WHITE, FontKind::SansSemibold, None);
    let t2 = kit::text(tree, format!("{id}::t2"), sub, 9.0, with_alpha(pk::WHITE, 0.82), FontKind::Sans, None);
    tree.add_child(card, t1);
    tree.add_child(card, t2);
    tree.add_child(canvas, card);
}

fn edge_ports(ra: [f32; 4], rb: [f32; 4], lane_offset: f32) -> ([f32; 2], [f32; 2]) {
    let ca = [ra[0] + ra[2] * 0.5, ra[1] + ra[3] * 0.5];
    let cb = [rb[0] + rb[2] * 0.5, rb[1] + rb[3] * 0.5];
    let dx = cb[0] - ca[0];
    let dy = cb[1] - ca[1];
    let len = dx.hypot(dy).max(1.0);
    let (ux, uy) = (dx / len, dy / len);
    let (ox, oy) = (-uy * lane_offset, ux * lane_offset);
    let clip_dist = |w: f32, h: f32| {
        let tx = if ux.abs() > 1e-4 { (w * 0.5 + 3.0) / ux.abs() } else { 1e9 };
        let ty = if uy.abs() > 1e-4 { (h * 0.5 + 3.0) / uy.abs() } else { 1e9 };
        tx.min(ty)
    };
    let da = clip_dist(ra[2], ra[3]);
    let db = clip_dist(rb[2], rb[3]);
    if da + db >= len - 8.0 {
        return ([ca[0] + ox, ca[1] + oy], [cb[0] + ox, cb[1] + oy]);
    }
    ([ca[0] + ox + ux * da, ca[1] + oy + uy * da], [cb[0] + ox - ux * db, cb[1] + oy - uy * db])
}

#[allow(clippy::too_many_arguments)]
fn draw_wire(
    tree: &mut UiTree,
    canvas: UiNodeId,
    id: &str,
    a: [f32; 2],
    b: [f32; 2],
    col: [f32; 4],
    badge: Option<&str>,
    highlight: bool,
    state: &EditorState,
) {
    let steps = 18usize;
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let px = a[0] + (b[0] - a[0]) * t;
        let py = a[1] + (b[1] - a[1]) * t;
        let sz = if s == steps - 3 { 6.0 } else if highlight { 4.0 } else { 3.0 };
        let dot = tree.spawn(
            format!("{id}::d{s}"),
            WidgetKind::Panel,
            UiStyle { width: Some(sz), height: Some(sz), corner_radius: sz * 0.5, fill_color: col, absolute_pos: Some([px - sz * 0.5, py - sz * 0.5]), ..Default::default() },
        );
        tree.add_child(canvas, dot);
    }
    if let Some(txt) = badge {
        let mx = (a[0] + b[0]) * 0.5;
        let my = (a[1] + b[1]) * 0.5;
        let pw = (kit::measure(txt, 9.0, FontKind::Mono) + 12.0).max(46.0);
        let pill = tree.spawn(
            id,
            WidgetKind::Button { label: txt.into(), hovered: false, pressed: false },
            UiStyle {
                width: Some(pw),
                height: Some(17.0),
                corner_radius: 8.5,
                border_width: 1.0,
                border_color: if highlight { pk::WHITE } else { col },
                fill_color: if state.hovered == id { pk::HOVER } else { [0.09, 0.11, 0.15, 0.95] },
                text_color: if highlight { pk::WARN } else { pk::HI },
                font: FontKind::Mono,
                font_size: 9.0,
                text_align: TextAlign::Center,
                absolute_pos: Some([mx - pw * 0.5, my - 8.5]),
                ..Default::default()
            },
        );
        tree.add_child(canvas, pill);
    }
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

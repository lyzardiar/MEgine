//! Animator graph geometry and transition visual states.
use crate::{kit, state::EditorState, theme_ext::{pk, with_alpha}, tool_state::AnimatorSelection, inspector_anim2d::CYAN};
use me_anim::{AnimatorController, ConditionOp};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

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

pub(crate) fn build_graph_canvas(
    tree: &mut UiTree,
    state: &EditorState,
    ctrl: &AnimatorController,
    app: &me_app::App,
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
    let is_2d = state.animator2d.active.is_some();
    let frame = crate::animator_blend_preview::frame(state, app);
    let blend = frame.and_then(|frame| frame.blend.as_ref());
    let selected = match state.tools.anim_selected { AnimatorSelection::Transition(i) => ctrl.transitions.get(i), _ => None };
    // Blueprint gridlines
    let step = 48.0f32;
    let ox = pan[0].rem_euclid(step);
    let oy = pan[1].rem_euclid(step);
    let mut gx = ox;
    let mut gi = 0usize;
    while gx < w {
        let gl = tree.spawn(
            format!("AnimGrid::v{gi}"),
            WidgetKind::Panel,
            UiStyle { width: Some(1.0), height: Some(h), corner_radius: 0.0, fill_color: [0.11, 0.12, 0.16, 0.65], absolute_pos: Some([gx, 0.0]), ..Default::default() },
        );
        tree.add_child(canvas, gl);
        gx += step;
        gi += 1;
    }
    let mut gy = oy;
    let mut hj = 0usize;
    while gy < h {
        let gl = tree.spawn(
            format!("AnimGrid::h{hj}"),
            WidgetKind::Panel,
            UiStyle { width: Some(w), height: Some(1.0), corner_radius: 0.0, fill_color: [0.11, 0.12, 0.16, 0.65], absolute_pos: Some([0.0, gy]), ..Default::default() },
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
        draw_wire(tree, canvas, "AnimWire_Entry", a, b, COL_DEFAULT, 3.0, false);
    }

    // All Transitions (anchored cleanly to box borders + right-hand lane separation for bidirectional pairs!)
    for (ti, tr) in ctrl.transitions.iter().enumerate() {
        let (Some(ra), Some(rb)) = (node_box(&tr.from_state), node_box(&tr.to_state)) else {
            continue;
        };
        let loopback = tr.from_state == tr.to_state;
        let has_reverse = !loopback && ctrl.transitions.iter().any(|o| o.from_state == tr.to_state && o.to_state == tr.from_state);
        let (a, b) = edge_ports(ra, rb, if has_reverse { 10.5 } else { 0.0 });
        let active = ctrl.active_transition.filter(|(idx, _)| *idx == ti).map(|(_, weight)| weight);
        let frozen = active.is_some() && blend.is_some_and(|blend| blend.source_is_frozen);
        let is_sel = state.tools.anim_selected == AnimatorSelection::Transition(ti);
        let config = tr.blend_2d.sanitized();
        let (color, line_width) = if active.is_some() { (pk::OK, 4.5) } else if is_sel { (pk::WARN, 4.5) }
            else if is_2d && config.duration_sec > 0.0 { (CYAN, 3.5) } else { ([0.62, 0.72, 0.88, 0.85], 3.0) };
        let condition = tr.condition.as_ref().map(|c| match c.op {
            ConditionOp::IfTrue => c.param.clone(),
            ConditionOp::IfFalse => format!("!{}", c.param),
            _ => format!("{} {} {:.1}", c.param, c.op.symbol(), c.threshold),
        }).unwrap_or_else(|| if tr.has_exit_time { format!("Exit {:.0}%", tr.exit_time * 100.0) } else { "Unreachable".into() });
        let condition = crate::inspector_anim2d::short(&condition, 16);
        let caption = if !is_2d { condition } else if let Some(weight) = active {
            format!("{}{condition} · w {:.0}%", if frozen { "⚡ " } else { "" }, weight * 100.0)
        } else if config.duration_sec == 0.0 { format!("{condition} · 0s") } else {
            format!("{condition} · {:.2}s{}", config.duration_sec, if config.curve == me_anim::anim2d::BlendCurve2D::SmoothStep { " S" } else { "" })
        };
        let id = format!("AnimTrans_{ti}");
        let pos = if loopback {
            let x = ra[0] + ra[2];
            let y = ra[1];
            let points = [[x, y + 15.0], [x + 32.0, y + 15.0], [x + 32.0, y - 16.0], [x - 33.0, y - 16.0], [x - 33.0, y]];
            for (i, pair) in points.windows(2).enumerate() {
                draw_wire(tree, canvas, &format!("{id}::loop{i}"), pair[0], pair[1], if frozen && i < 2 { pk::IC_LIGHT } else { color }, line_width, i == 3);
            }
            [x, y - 16.0]
        } else {
            if frozen {
                let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
                draw_wire(tree, canvas, &format!("{id}::frozen"), a, mid, pk::IC_LIGHT, line_width, false);
                draw_wire(tree, canvas, &id, mid, b, color, line_width, true);
            } else { draw_wire(tree, canvas, &id, a, b, color, line_width, true); }
            [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
        };
        let border = if active.is_some() { pk::OK } else if is_sel { pk::WHITE } else if !tr.has_exit_time && tr.condition.is_none() && is_2d { pk::WARN } else { color };
        transition_pill(tree, canvas, state, &id, &caption, pos, border, if is_sel { pk::WARN } else if frozen { pk::IC_LIGHT } else { pk::HI }, active);
    }
    if let Some(src) = state.tools.anim_pending_src.as_deref()
        && let Some([x, y, width, height]) = node_box(src)
        && let Some(cursor) = state.tools.anim_wire_cursor
    {
        draw_wire(tree, canvas, "AnimPending::wire", [x + width * 0.5, y + height * 0.5], cursor, pk::WARN, 3.0, false);
    }

    // Built-in Special Nodes (`Entry`, `Any State`, `Exit`)
    spawn_special_node(tree, canvas, "AnimNode_Entry", "Entry", "Default Entry", ctrl.entry_pos, pan, COL_ENTRY, is_2d, false);
    spawn_special_node(tree, canvas, "AnimNode_Any", "Any State", "Global Interrupt", ctrl.any_state_pos, pan, COL_ANY, is_2d, selected.is_some_and(|tr| tr.from_state == "Any State") || state.tools.anim_selected == AnimatorSelection::AnyState);
    spawn_special_node(tree, canvas, "AnimNode_Exit", "Exit", "Machine Exit", ctrl.exit_pos, pan, COL_EXIT, is_2d, false);

    // Authorable Locomotion States
    for (si, st) in ctrl.states.iter().enumerate() {
        let id = format!("AnimState_{si}");
        let is_def = st.name == ctrl.default_state;
        let is_cur = st.name == ctrl.current_state;
        let is_sel = state.tools.anim_selected == AnimatorSelection::State(si);
        let edge_color = selected.and_then(|tr| {
            if st.name == tr.to_state { Some(pk::INFO) } else if st.name == tr.from_state { Some(CYAN) } else { None }
        });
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
                border_width: if is_sel || is_cur { 2.0 } else if edge_color.is_some() { 1.5 } else { 1.0 },
                border_color: edge_color.unwrap_or(if is_sel { pk::WHITE } else if is_cur { pk::OK } else { pk::INPUT_BORDER }),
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
        let clip_short = if state.animator2d.active.is_some() { st.motion_2d.as_ref().map_or("Empty Pose", |m| m.path.rsplit('/').next().unwrap_or(&m.path)) } else { st.motion.rsplit('/').next().unwrap_or(&st.motion) };
        let sub = kit::text_grow(tree, format!("{id}::m"), clip_short, 10.0, pk::TEXT, FontKind::Mono);
        tree.add_child(body, sub);
        tree.add_child(card, body);

        if is_cur { progress(tree, card, &format!("{id}::prog"), ctrl.normalized_time, NODE_H - 4.0, pk::OK); }
        if let Some(blend) = blend.filter(|blend| blend.source_state_index == si && !blend.source_is_frozen)
            && let Some(normalized) = crate::animator_blend_preview::normalized(state, app, st, blend.source_tick)
        { progress(tree, card, &format!("{id}::src"), normalized, NODE_H - if is_cur { 8.0 } else { 4.0 }, CYAN); }
        tree.add_child(canvas, card);
    }
    canvas
}

#[allow(clippy::too_many_arguments)]
fn spawn_special_node(tree: &mut UiTree, canvas: UiNodeId, id: &str, title: &str, sub: &str, pos: [f32; 2], pan: [f32; 2], col: [f32; 4], interactive: bool, selected: bool) {
    let card = tree.spawn(
        id,
        if interactive { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel },
        UiStyle {
            direction: FlexDir::Column,
            width: Some(SPEC_W),
            height: Some(SPEC_H),
            corner_radius: SPEC_H * 0.5,
            border_width: 1.5,
            border_color: if selected { CYAN } else { with_alpha(pk::WHITE, 0.45) },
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

fn progress(tree: &mut UiTree, parent: UiNodeId, id: &str, weight: f32, y: f32, color: [f32; 4]) {
    let bar = tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some((NODE_W - 8.0) * weight.clamp(0.0, 1.0)), height: Some(3.5), corner_radius: 0.0,
        fill_color: color, absolute_pos: Some([4.0, y]), ..Default::default() });
    tree.add_child(parent, bar);
}

fn draw_wire(tree: &mut UiTree, canvas: UiNodeId, id: &str, a: [f32; 2], b: [f32; 2], color: [f32; 4], width: f32, arrow: bool) {
    let steps = ((b[0] - a[0]).hypot(b[1] - a[1]) / 8.0).ceil().clamp(1.0, 100.0) as usize;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let size = if arrow && i == steps.saturating_sub(1) { 6.0 } else { width };
        let pos = [a[0] + (b[0] - a[0]) * t - size * 0.5, a[1] + (b[1] - a[1]) * t - size * 0.5];
        let dot = tree.spawn(format!("{id}::d{i}"), WidgetKind::Panel, UiStyle { width: Some(size), height: Some(size), corner_radius: 0.0, fill_color: color, absolute_pos: Some(pos), ..Default::default() });
        tree.add_child(canvas, dot);
    }
}

fn transition_pill(tree: &mut UiTree, canvas: UiNodeId, state: &EditorState, id: &str, text: &str, [x, y]: [f32; 2], border: [f32; 4], color: [f32; 4], weight: Option<f32>) {
    let width = (kit::measure(text, 9.0, FontKind::Mono) + 12.0).max(46.0);
    let pill = tree.spawn(id, WidgetKind::Button { label: text.into(), hovered: state.hovered == id, pressed: false },
        UiStyle { width: Some(width), height: Some(20.0), corner_radius: 8.0, border_width: 1.0, border_color: border,
            fill_color: if state.hovered == id { pk::HOVER } else { [0.09, 0.11, 0.15, 0.95] }, text_color: color, font: FontKind::Mono,
            font_size: 9.0, text_align: TextAlign::Center, absolute_pos: Some([x - width * 0.5, y - 10.0]), ..Default::default() });
    tree.add_child(canvas, pill);
    if let Some(weight) = weight {
        let fill = tree.spawn(format!("{id}::fill"), WidgetKind::Panel, UiStyle { width: Some((width - 8.0) * weight), height: Some(3.0), corner_radius: 0.0,
            fill_color: pk::OK, absolute_pos: Some([4.0, 16.0]), ..Default::default() });
        tree.add_child(pill, fill);
    }
}

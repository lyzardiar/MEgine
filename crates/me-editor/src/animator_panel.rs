//! Unity-aligned `Animator` Controller State-Machine Graph Window (`"animator"` — 11th Dockable Panel):
//! - Left `Parameters | Layers` sidebar with live `Float` sliders, `Bool` checkboxes, `Trigger` radio pulses, & selected State/Transition inspector
//! - Right interactive Blueprint Graph Canvas: `Entry` (green), `Any State` (teal), `Exit` (red), `Default` (Unity orange), and custom State cards
//! - Directed transition links with clickable condition badges, live state progress bars, LMB state node dragging, & MMB/RMB canvas panning.

use crate::animator_sub_state_machine as ssm;
use crate::inspector_components::animator::graph as entity_graph;
use crate::{animator_override_layers as layers, animator_override_preview as preview, inspector_anim2d as doc};
use me_anim::controller::{GraphEntry2D, GraphScope2D, GraphSource2D, GraphTarget2D};
use crate::insp_widgets::{checkbox_box, checkbox_row, slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::{pk, with_alpha};
use crate::tool_state::{AnimatorSelection, AnimatorSidebarTab};
use me_anim::{AnimatorController, BlendTree3D, ConditionOp};
use me_app::App;
use me_scene::SceneName;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 30.0;
const SIDE_MIN_W: f32 = 200.0;
const SIDE_W: f32 = 228.0;
const SKIN_CANVAS_MIN_W: f32 = 312.0;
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
        build_empty_animator(tree, root, state, w, h, "No GameObject selected", &["Select an entity in Hierarchy to inspect or edit its Animator Controller."], false);
        return root;
    };
    let ent_name = app.world.get::<SceneName>(e).map(|n| n.0.clone()).unwrap_or_else(|| format!("Entity#{}", e.index()));
    let Some(authored) = doc::controller(state, app) else {
        if let Some(reference) = &state.animator2d.active {
            let guid;
            let asset = if reference.path.is_empty() { guid = reference.guid.to_string(); guid.as_str() } else { reference.path.as_str() };
            let play_details = [asset, "Stop Play Mode to relink the asset."];
            let edit_details = [asset, "Inspector → Animation Player 2D", "Controller → Relink Asset…"];
            let details: &[&str] = if state.is_playing { &play_details } else { &edit_details };
            build_empty_animator(tree, root, state, w, h, "Cannot load 2D Animator Controller", details, false);
            return root;
        }
        build_empty_animator(
            tree,
            root,
            state,
            w,
            h,
            &format!("'{ent_name}' has no AnimatorController"),
            &["Attach an AnimatorController component to author state machines, parameters, and cross-fade transitions."],
            true,
        );
        return root;
    };

    let is_2d = state.animator2d.active.is_some();
    let skin3d = !is_2d && crate::animator_skin3d_ext::entity_controller(app, e);
    let skin_compact = !is_2d && w < 520.0;
    let layers_compact = is_2d && w < 381.0;
    let layers_only = layers_compact && state.animator2d.layer.compact_sidebar;
    let side_only = layers_only || skin_compact && state.skin_ui.sidebar && w < SIDE_MIN_W + 1.0 + SKIN_CANVAS_MIN_W;
    let split_toolbar = w < if is_2d { 520.0 } else { 640.0 };
    let graph = doc::graph(state, app).expect("selected Controller");
    let live = if state.is_playing && state.tools.anim_live_link && is_2d { doc::live_controller(state, app, &graph) } else { None };
    let ctrl = live.as_ref().unwrap_or(&graph);

    // 1. Top Toolbar
    let compact = w < 680.0;
    let narrow = !is_2d && w < 381.0;
    let bar = kit::row(tree, "AnimatorBar", BAR_H, if layers_compact { 3.0 } else { 5.0 }, if layers_compact { [4.0, 4.0] } else { [8.0, 8.0] });
    crate::animator_skin3d_ext::sidebar_tabs(tree, state, bar, skin_compact, side_only);
    let secondary = if split_toolbar { kit::row(tree, if layers_compact { "AnimatorCompactBar" } else { "AnimatorGraphBar" }, BAR_H, 4.0, [8.0, 8.0]) } else { bar };
    if !split_toolbar {
        let v1 = kit::vsep(tree, "AnimatorBar::v1", 16.0);
        tree.add_child(bar, v1);
    }
    let title = if compact { ctrl.controller_name.clone() } else { format!("{ent_name} · {}", ctrl.controller_name) };
    let group = ctrl.sub_state_machine_2d.as_ref().and_then(|graph| graph.groups.iter().find(|group| Some(group.id) == state.animator2d.graph.group));
    let title = group.map_or(title.clone(), |group| format!("{} › {}", ctrl.controller_name, group.name));
    let layer_name = if state.animator2d.layer.override_selected { "Override Layer" } else { "Base Layer" };
    let title = if is_2d { format!("{layer_name} · {title}") } else { title };
    if group.is_some() { doc::button(tree, state, secondary, "AnimSSMRoot", if split_toolbar { "Root" } else { &ctrl.controller_name }, pk::INFO); }
    if ctrl.sub_state_machine_2d.is_some() && state.is_playing {
        doc::button(tree, state, secondary, "AnimSSMLocate", if layers_compact { "定位" } else { "定位当前状态" }, pk::INFO);
    }
    crate::animator_sub_state_machine_3d::build_toolbar(tree, state, secondary, ctrl);
    let (name, title, color) = state.tools.anim_pending_src.as_ref().map_or(("AnimatorGraphTitle", title, pk::HI),
        |src| ("AnimatorGraphTitle", format!("Click target state for '{src} → ...'"), pk::WARN));
    let badge = kit::text_grow(tree, name, &title, 11.5, color, FontKind::SansSemibold);
    tree.get_mut(badge).unwrap().accessible_label = Some(title);
    tree.add_child(secondary, badge);
    if crate::inspector_anim2d::controller_dirty(state) {
        let dirty = kit::text(tree, "AnimatorBar::dirty", "Clip *", 11.0, pk::HI, FontKind::SansSemibold, None);
        tree.add_child(secondary, dirty);
    }

    let live_b = kit::text_btn(
        tree,
        state,
        "AnimLiveLinkBtn",
        Some(ic::ACTIVITY),
        if narrow { "Live" } else if compact { "Live Link" } else { "Auto Live Link" },
        false,
        21.0,
        true,
        state.tools.anim_live_link,
        if state.tools.anim_live_link { pk::OK } else { pk::MUTED },
    );
    let add_s = kit::text_btn(tree, state, "AnimAddStateBtn", (!layers_compact).then_some(ic::PLUS), if narrow { "State" } else { "Add State" }, false, 21.0, true, false, pk::PINK);
    let rst_v = kit::icon_btn(tree, state, "AnimResetViewBtn", ic::CROSSHAIR, 22.0, 12.5, false, pk::TEXT);
    let file_button = |tree: &mut UiTree, id: &str, icon, label: &str, lead| {
        if !is_2d && w < 320.0 {
            let button = kit::icon_btn(tree, state, id, icon, 24.0, 14.0, false, pk::TEXT);
            tree.get_mut(button).unwrap().accessible_label = Some(label.into());
            button
        } else {
            kit::text_btn(tree, state, id, lead, label, false, 21.0, true, false, pk::TEXT)
        }
    };
    let save_b = file_button(tree, "AnimSaveAssetBtn", ic::SAVE, if is_2d { "Save" } else { "Save As" }, (!layers_compact && !narrow).then_some(ic::SAVE));
    for b in [live_b, add_s, rst_v, save_b] {
        if state.is_playing && (b == add_s || b == save_b) { continue; }
        if split_toolbar && b == save_b {
            let spacer = kit::spacer(tree, "AnimatorBar::space");
            tree.add_child(bar, spacer);
            tree.add_child(bar, b);
        } else if !layers_compact || b == add_s || b == live_b && state.is_playing { tree.add_child(secondary, b); }
    }
    if !is_2d && !state.is_playing {
        let export = file_button(tree, "AnimExportCopyBtn", ic::COPY_PLUS, "Export Copy", None);
        tree.add_child(bar, export);
    }
    tree.add_child(root, bar);
    if split_toolbar { tree.add_child(root, secondary); }
    let bl = kit::hline(tree, "AnimatorBar::line");
    tree.add_child(root, bl);

    // 2. Main Split: Left Parameters/Layers + Mini-Inspector | Right Blueprint Canvas
    let content_h = (h - if split_toolbar { 2.0 * BAR_H + 1.0 } else { BAR_H + 1.0 }).max(24.0);
    let show_side = if is_2d { !layers_compact || layers_only } else { !skin_compact || state.skin_ui.sidebar };
    let min_canvas_w = if is_2d { 180.0 } else { SKIN_CANVAS_MIN_W };
    let side_w = if side_only { w } else { (w - 1.0 - min_canvas_w).clamp(SIDE_MIN_W, SIDE_W) };
    let split = tree.spawn(
        "AnimatorSplit",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(w), height: Some(content_h), gap: 0.0, flex_shrink: 0.0, ..Default::default() },
    );

    if show_side {
        let side = build_animator_sidebar(tree, app, state, ctrl, authored, skin3d.then_some(e), side_w, content_h, layers_only);
        tree.add_child(split, side);
        if !side_only {
            let vs = tree.spawn("AnimatorSplit::v", WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(content_h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
            tree.add_child(split, vs);
        }
    }

    if !side_only {
        let canvas_w = (w - if show_side { side_w + 1.0 } else { 0.0 }).max(180.0);
        let canvas = build_graph_canvas(tree, app, e, state, ctrl, skin3d, canvas_w, content_h);
        tree.add_child(split, canvas);
    }
    tree.add_child(root, split);
    root
}

fn build_animator_sidebar(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    ctrl: &AnimatorController,
    authored: &AnimatorController,
    skin3d: Option<me_ecs::Entity>,
    w: f32,
    h: f32,
    side_only: bool,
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
            fill_color: pk::SIDE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let side = {
        let content = tree.spawn("AnimatorSidebarContent", WidgetKind::Panel, UiStyle {
            direction: FlexDir::Column, width: Some(w), gap: 5.0, pad: Some([10.0, 8.0, 10.0, 8.0]),
            absolute_pos: Some([0.0, -state.animator2d.blend.scroll.get()]), ..Default::default()
        });
        tree.add_child(viewport, content);
        content
    };
    if side_only { doc::button(tree, state, side, "AnimLayerGraph", "Graph", pk::INFO); }
    if is_2d && state.tools.anim_sidebar == AnimatorSidebarTab::Layers {
        layers::sidebar(tree, state, side, authored, w - 20.0);
        preview::sidebar(tree, app, state, side, w - 20.0);
    }
    let selection = if is_2d {
        tree.spawn("Animator2dState", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 5.0, ..Default::default() })
    } else if skin3d.is_some() {
        // Keep the clip binding reachable even when a compact sidebar contains many parameters.
        let column = tree.spawn("AnimatorSkinState", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w - 20.0), gap: 5.0, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(side, column);
        let line = kit::hline(tree, "AnimSide::line");
        tree.add_child(side, line);
        column
    } else { side };
    if state.tools.anim_sidebar == AnimatorSidebarTab::Layers && !is_2d {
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
        crate::animator_layers_3d::build(tree, state, side, ctrl, w - 20.0);
    } else if state.tools.anim_sidebar == AnimatorSidebarTab::Parameters && (!is_2d || !state.is_playing) {
        if !state.is_playing {
            let buttons = [("AnimAddParam_Float", "+Float"), ("AnimAddParam_Bool", "+Bool"), ("AnimAddParam_Int", "+Int"), ("AnimAddParam_Trig", "+Trig")];
            let width = |labels: [(&str, &str); 4]| labels.iter().map(|(_, label)| kit::text_btn_width(label, false, false)).sum::<f32>() + 12.0;
            let available = w - 20.0;
            let buttons = if width(buttons) <= available { buttons } else { buttons.map(|(id, label)| (id, label.trim_start_matches('+'))) };
            let columns = if width(buttons) <= available { 4 } else { 2 };
            for (row, buttons) in buttons.chunks(columns).enumerate() {
                let add_row = kit::row(tree, if row == 0 { "AnimParamAddRow" } else { "AnimParamAddRow2" }, 22.0, 4.0, [0.0, 0.0]);
                for &(id, label) in buttons {
                    let button = kit::text_btn(tree, state, id, None, label, false, 19.0, true, false, pk::TEXT);
                    tree.add_child(add_row, button);
                }
                tree.add_child(side, add_row);
            }
        }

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
            if is_2d { doc::blend::parameter(tree, state, box_n, pi, p, w - 28.0); }
            else { entity_graph::parameter_row(tree, state, box_n, pi, p, w - 32.0, skin3d.is_some()); }
            tree.add_child(side, box_n);
        }
    }

    if skin3d.is_none() {
        let spacer = if is_2d { selection } else { kit::spacer(tree, "AnimSide::sp") };
        tree.add_child(side, spacer);
        let line = kit::hline(tree, "AnimSide::line");
        tree.add_child(selection, line);
    }

    // Selected Node / Transition Mini-Inspector
    let selected = if !is_2d && state.ssm3d.layer_index.is_some() {
        AnimatorSelection::None
    } else if is_2d && state.is_playing && state.tools.anim_selected == AnimatorSelection::None {
        ctrl.states.iter().position(|node| node.name == ctrl.current_state).map_or(AnimatorSelection::None, AnimatorSelection::State)
    } else { state.tools.anim_selected };
    let side = selection;
    if state.is_playing && ctrl.sub_state_machine_2d.is_some()
        && let Some(frame) = state.inspected_entity().and_then(|entity| app.world.get_resource::<me_scene::animation_2d::AnimationRuntime2D>()?.animator_fixed_frame(entity))
        && frame.transition.active.is_some_and(|blend| blend.source_is_frozen) {
        let frozen = kit::text(tree, "AnimSSMFrozenSource", "源：冻结姿态", 11.0, pk::INFO, FontKind::Sans, None);
        tree.add_child(side, frozen);
    }
    ssm::sidebar(tree, state, side, ctrl, w);
    crate::animator_sub_state_machine_3d::build_sidebar(tree, state, side, ctrl, w - 20.0);
    if !state.is_playing && state.animator2d.graph.has_preview() { return viewport; }
    match selected {
        AnimatorSelection::State(si) if si < ctrl.states.len() => {
            let st = &ctrl.states[si];
            let name = doc::short(&st.name, ((w - 62.0) / 6.0).max(4.0) as usize);
            let hdr = kit::text(tree, "AnimSelectedStateName", &format!("STATE: {name}"), 10.5, pk::WARN, FontKind::SansSemibold, Some(w - 20.0));
            tree.get_mut(hdr).unwrap().accessible_label = Some(st.name.clone());
            tree.add_child(side, hdr);
            if !is_2d && !state.is_playing { entity_graph::state_fields(tree, state, side, st, w - 20.0, skin3d.is_some()); }
            if let Some(entity) = skin3d {
                crate::animator_skin3d_ext::motion_picker(tree, app, state, side, entity, st, w - 20.0);
                crate::animator_skin3d_ext::authoring::build(tree, state, app, side, entity, st, w - 20.0);
            }
            else if is_2d && state.animator2d.layer.override_selected && !state.is_playing {
                crate::animator_override_layers::state_name_field(tree, state, side, &st.name, w - 20.0);
                doc::animator_state(tree, state, side, st.motion_2d.as_ref(), w - 20.0);
            }
            else if is_2d { doc::blend::build(tree, state, app, side, st, w - 20.0); }
            if state.is_playing { return viewport; }
            if is_2d { slider_row(tree, side, "Slider_AnimStateSpeed", "Speed", st.speed, 0.1, 3.0); }
            checkbox_row(tree, side, "AnimStateLoopToggle", "Loop Time", st.looping);
            let acts = kit::row(tree, "AnimSel::acts", 22.0, 4.0, [0.0, 0.0]);
            let icons = w > 215.0;
            let mk = kit::text_btn(tree, state, "AnimBeginTransBtn", icons.then_some(ic::ARROW_RIGHT), "Transition", false, 20.0, true, false, pk::INFO);
            let df = kit::text_btn(tree, state, "AnimSetDefaultBtn", icons.then_some(ic::STAR), "Set Default", false, 20.0, true, ctrl.default_state == st.name, COL_DEFAULT);
            tree.add_child(acts, mk);
            tree.add_child(acts, df);
            tree.add_child(side, acts);
            if state.animator2d.layer.override_selected || !is_2d && ctrl.states.len() > 1 { doc::button(tree, state, side, "AnimDelStateBtn", "Delete State", pk::ERR); }
        }
        AnimatorSelection::Transition(ti) if ti < ctrl.transitions.len() => {
            let tr = &ctrl.transitions[ti];
            let endpoints = format!("{} → {}", tr.from_state, tr.to_state);
            let hdr = kit::text(tree, "AnimSelectedTransitionName", &format!("TRANSITION: {endpoints}"), 10.5, pk::INFO, FontKind::SansSemibold, Some(w - 20.0));
            tree.get_mut(hdr).unwrap().accessible_label = Some(endpoints);
            tree.add_child(side, hdr);
            if is_2d || state.is_playing {
                let cnd = tr.condition.as_ref().map(|c| c.summary()).unwrap_or_else(|| "Exit Time Only".into());
                let cl = kit::text(tree, "AnimSel::tcnd", &format!("Cond: {cnd}"), 10.0, pk::HI, FontKind::Mono, Some(w - 20.0));
                tree.add_child(side, cl);
                if !is_2d { return viewport; }
            }
            if is_2d {
                if state.animator2d.layer.override_selected && !state.is_playing {
                    crate::animator_override_layers::transition_controls(tree, state, side, ctrl, tr, w - 20.0);
                } else { crate::inspector_anim2d::events::animator_transition(tree, state, side, ctrl, tr, w - 20.0); }
                if state.is_playing { return viewport; }
            } else { entity_graph::transition(tree, state, side, ctrl, tr, w - 20.0); }
            let exit = kit::row(tree, "AnimTransExitToggle_Row", 22.0, 5.0, [0.0, 0.0]);
            let label = kit::text(tree, "AnimTransExitToggle_Row::lbl", "Has Exit Time", 12.0, pk::TEXT, FontKind::Sans, None);
            let toggle = checkbox_box(tree, "AnimTransExitToggle", tr.has_exit_time);
            tree.add_child(exit, label);
            tree.add_child(exit, toggle);
            tree.add_child(side, exit);
            if !is_2d {
                entity_graph::exit_time(tree, state, side, tr, w - 20.0);
                doc::button(tree, state, side, "AnimDelTransitionBtn", "Delete Transition", pk::ERR);
            }
        }
        _ => {
            let tip = kit::text(tree, "AnimSel::none", "Click a State or Transition pill to edit", 10.0, pk::MUTED, FontKind::Sans, None);
            tree.add_child(side, tip);
        }
    }
    if skin3d.is_some() { crate::animator_skin3d_ext::guard(tree, side, w - 20.0); }
    viewport
}

pub(crate) fn next_state_position(ctrl: &AnimatorController) -> [f32; 2] {
    let open = |[x, y]: [f32; 2]| {
        ctrl.states.iter().map(|s| s.position).chain([ctrl.entry_pos, ctrl.any_state_pos, ctrl.exit_pos])
            .all(|[px, py]| !((x - px).abs() < NODE_W + 12.0 && (y - py).abs() < NODE_H + 12.0))
    };
    (0..).map(|i| [158.0 + (i % 4) as f32 * 168.0, 220.0 + (i / 4) as f32 * 76.0]).find(|&pos| open(pos)).unwrap()
}

fn build_graph_canvas(
    tree: &mut UiTree,
    app: &App,
    owner: me_ecs::Entity,
    state: &EditorState,
    ctrl: &AnimatorController,
    skin3d: bool,
    w: f32,
    h: f32,
) -> UiNodeId {
    let canvas = tree.spawn(
        "AnimatorCanvas",
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            width: Some(w),
            height: Some(h),
            fill_color: crate::theme_ext::hex(0x272727),
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let graph = ctrl.sub_state_machine_2d.as_ref();
    let ssm3d = crate::animator_sub_state_machine_3d::is_active_3d_ssm(state, ctrl);
    let resolved = graph.map(|graph| graph.resolve(ctrl));
    let local = state.animator2d.graph.group.map_or(GraphScope2D::Root, GraphScope2D::Group);
    let group = graph.and_then(|graph| graph.groups.iter().find(|group| Some(group.id) == state.animator2d.graph.group));
    let (entry_pos, any_pos, exit_pos) = group.map_or((ctrl.entry_pos, ctrl.any_state_pos, ctrl.exit_pos), |group| (group.entry_pos, group.any_state_pos, group.exit_pos));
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
            UiStyle { width: Some(1.0), height: Some(h), fill_color: with_alpha(pk::TITLE, 0.72), absolute_pos: Some([gx, 0.0]), ..Default::default() },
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
            UiStyle { width: Some(w), height: Some(1.0), fill_color: with_alpha(pk::TITLE, 0.72), absolute_pos: Some([0.0, gy]), ..Default::default() },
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
    if graph.is_none() && !ssm3d && let (Some(ra), Some(rb)) = (node_box("Entry"), node_box(&ctrl.default_state)) {
        let (a, b) = edge_ports(ra, rb, 0.0);
        draw_wire(tree, canvas, "AnimWire_Entry", a, b, COL_DEFAULT, None, false, state);
    }

    let mut labels = Vec::new();
    let boxes: Vec<_> = if state.animator2d.active.is_none() {
        ctrl.states.iter().map(|node| [node.position[0] + pan[0], node.position[1] + pan[1], NODE_W, NODE_H])
            .chain(["Entry", "Any State", "Exit"].into_iter().filter_map(node_box)).collect()
    } else { Vec::new() };
    for (ti, tr) in ctrl.transitions.iter().enumerate().filter(|_| graph.is_none() && !ssm3d) {
        let (Some(ra), Some(rb)) = (node_box(&tr.from_state), node_box(&tr.to_state)) else {
            continue;
        };
        let has_reverse = ctrl.transitions.iter().any(|o| o.from_state == tr.to_state && o.to_state == tr.from_state);
        let (a, b) = edge_ports(ra, rb, if has_reverse { 10.5 } else { 0.0 });
        let is_blending = (!state.is_playing || state.tools.anim_live_link) && ctrl.active_transition.is_some_and(|(idx, _)| idx == ti);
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
                _ => format!("{} {} {}", c.param, c.op.symbol(), c.threshold),
            })
            .unwrap_or_else(|| format!("Exit {:.0}%", tr.exit_time * 100.0));
        let id = format!("AnimTrans_{ti}");
        let highlight = is_sel || is_blending;
        if state.animator2d.active.is_some() {
            draw_wire(tree, canvas, &id, a, b, wire_col, Some(&pill_txt), highlight, state);
            continue;
        }
        let width = badge_width(&pill_txt).min(146.0);
        let center = graph_badge_center(a, b, width, labels.iter().copied(), &boxes);
        labels.push((center, width));
        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        if center != mid {
            draw_wire(tree, canvas, &format!("{id}::from"), a, center, wire_col, None, highlight, state);
            draw_wire(tree, canvas, &format!("{id}::to"), center, b, wire_col, None, highlight, state);
        } else { draw_wire(tree, canvas, &id, a, b, wire_col, None, highlight, state); }
        draw_badge(tree, canvas, &id, center, &pill_txt, width, wire_col, highlight, state);
    }

    // Built-in Special Nodes (`Entry`, `Any State`, `Exit`)
    let active_leaf = graph.and_then(|graph| graph.leaves.iter().find(|leaf| leaf.state == ctrl.current_state && state.is_playing && state.tools.anim_live_link));
    if let Some(graph) = graph && let Some(resolved) = &resolved {
        let rect = |position: [f32; 2], special: bool| [position[0] + pan[0], position[1] + pan[1],
            if special { SPEC_W } else { NODE_W }, if special { SPEC_H } else { NODE_H }];
        let leaf = |id| resolved.leaves.get(&id).map(|&(index, _)| rect(ctrl.states[index].position, false));
        let group_rect = |id| graph.groups.iter().find(|group| group.id == id).map(|group| rect(group.position, true));
        let target = |node| match node { GraphEntry2D::Leaf(id) => leaf(id), GraphEntry2D::GroupEntry(id) => group_rect(id) };
        let default = group.map_or(graph.root_entry, |group| group.default_leaf.map(GraphEntry2D::Leaf));
        if let Some(default) = default.and_then(target) {
            let (a, b) = edge_ports(rect(entry_pos, true), default, 0.0);
            draw_wire(tree, canvas, "AnimWire_Entry", a, b, COL_DEFAULT, None, false, state);
        }
        let mut lanes = std::collections::HashMap::new();
        let mut badges = Vec::new();
        for (index, edge) in graph.edges.iter().enumerate().filter(|(index, _)| resolved.edges[*index].is_some()) {
            let (source, source_scope) = match edge.source {
                GraphSource2D::Leaf(id) => (leaf(id), resolved.leaves[&id].1),
                GraphSource2D::AnyState(scope) => (Some(rect(any_pos, true)), scope),
            };
            let exit = matches!(edge.target, GraphTarget2D::ViaExit(_));
            let destination = ssm::target_entry(edge.target);
            let endpoints = match (source_scope, local, exit) {
                (source_scope, local, false) if source_scope == local => (source, target(destination)),
                (source_scope, local, true) if source_scope == local => (source, Some(rect(exit_pos, true))),
                (GraphScope2D::Group(id), GraphScope2D::Root, true) => (group_rect(id), target(destination)),
                _ => continue,
            };
            let (Some(from), Some(to)) = endpoints else { continue };
            let pair = (from.map(f32::to_bits), to.map(f32::to_bits));
            let lane = lanes.entry(pair).or_insert(0);
            let (a, b) = edge_ports(from, to, 6.0 + *lane as f32 * 12.0);
            *lane += 1;
            let active = ctrl.active_transition.filter(|(active, _)| *active == index && (!state.is_playing || state.tools.anim_live_link));
            let selected = state.animator2d.graph.selection == Some(ssm::Selection::Edge(edge.id));
            let mut label = format!("#{} {}", edge.id, ssm::entry_name(graph, destination));
            let width = badge_width(&format!("{label} 100%"));
            if let Some((_, weight)) = active { label = format!("{label} {:.0}%", weight * 100.0); }
            let color = if active.is_some() { pk::OK } else if selected { pk::WARN } else { pk::INFO };
            let id = format!("AnimSSMEdge_{}", edge.id);
            let highlight = selected || active.is_some();
            draw_wire(tree, canvas, &id, a, b, color, None, highlight, state);
            let center = graph_badge_center(a, b, width, badges.iter().map(|(_, _, center, width, _, _)| (*center, *width)), &[]);
            badges.push((id, label, center, width, color, highlight));
        }
        for (id, label, center, width, color, highlight) in badges {
            draw_badge(tree, canvas, &id, center, &label, width, color, highlight, state);
        }
        if local == GraphScope2D::Root {
            for group in &graph.groups {
                let active = active_leaf.is_some_and(|leaf| leaf.scope == GraphScope2D::Group(group.id));
                let entry = match group.default_leaf {
                    None => "未设置入口",
                    Some(_) if resolved.issues.iter().any(|issue| issue.id == Some(group.id) && issue.field.ends_with(".default_leaf")) => "入口无效",
                    Some(id) => ssm::entry_name(graph, GraphEntry2D::Leaf(id)),
                };
                let members = graph.leaves.iter().filter(|leaf| leaf.scope == GraphScope2D::Group(group.id)).count();
                let label = format!("▣ {}{}", group.name, if active { " ▶" } else { "" });
                let selected = state.animator2d.graph.selection == Some(ssm::Selection::Node(GraphEntry2D::GroupEntry(group.id)));
                let color = if active { pk::OK } else if selected { pk::WARN } else { pk::INFO };
                spawn_special_node(tree, canvas, &format!("AnimSSMGroup_{}", group.id), &label, &format!("{entry} · {members}"), group.position, pan, color, true);
            }
        }
    }
    let spec_interactive = graph.is_some() || ssm3d;
    spawn_special_node(tree, canvas, "AnimNode_Entry", "Entry", "Default Entry", entry_pos, pan, COL_ENTRY, spec_interactive);
    spawn_special_node(tree, canvas, "AnimNode_Any", "Any State", "Interrupt", any_pos, pan, COL_ANY, spec_interactive);
    spawn_special_node(tree, canvas, "AnimNode_Exit", "Exit", "Machine Exit", exit_pos, pan, COL_EXIT, spec_interactive);
    if ssm3d {
        crate::animator_sub_state_machine_3d::build_canvas_nodes(tree, app, owner, state, canvas, ctrl, pan);
        return canvas;
    }
    if graph.is_some() && !state.is_playing {
        spawn_link_port(tree, canvas, "AnimSSMPort_Entry", [entry_pos[0] + pan[0] + SPEC_W - 16.0, entry_pos[1] + pan[1] + 11.0]);
        spawn_link_port(tree, canvas, "AnimSSMPort_Any", [any_pos[0] + pan[0] + SPEC_W - 16.0, any_pos[1] + pan[1] + 11.0]);
    }
    if !state.is_playing && (state.animator2d.layer.override_selected || state.animator2d.active.is_none() && graph.is_none()) {
        let id = if state.animator2d.layer.override_selected { "AnimLayerAny" } else { "AnimGraphAny" };
        spawn_link_port(tree, canvas, id, [any_pos[0] + pan[0] + SPEC_W - 16.0, any_pos[1] + pan[1] + 11.0]);
    }

    // Authorable Locomotion States
    for (si, st) in ctrl.states.iter().enumerate() {
        let id = format!("AnimState_{si}");
        let leaf = resolved.as_ref().and_then(|graph| graph.state_identity(si));
        if graph.is_some() && leaf.is_none_or(|(_, scope)| scope != local) { continue; }
        let default = group.map_or_else(|| graph.and_then(|graph| graph.root_entry), |group| group.default_leaf.map(GraphEntry2D::Leaf));
        let is_def = if graph.is_some() { leaf.is_some_and(|(id, _)| default == Some(GraphEntry2D::Leaf(id))) } else { st.name == ctrl.default_state };
        let is_cur = st.name == ctrl.current_state && (graph.is_none() || state.is_playing) && (!state.is_playing || state.tools.anim_live_link);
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
                fill_color: with_alpha(pk::SUB_BAR, 0.96),
                clip_children: true,
                absolute_pos: Some([nx, ny]),
                ..Default::default()
            },
        );
        tree.get_mut(card).unwrap().accessible_label = Some(st.name.clone());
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
        let clip_short = if state.animator2d.active.is_some() {
            if st.blend_tree_2d_cartesian.is_some() { "2D Freeform Cartesian" }
            else if st.blend_tree_2d_directional.is_some() { "2D Directional" }
            else if st.blend_tree_1d.is_some() { "1D Blend Tree" }
            else { st.motion_2d.as_ref().map_or("Empty Pose", |m| m.path.rsplit('/').next().unwrap_or(&m.path)) }
        } else {
            match st.blend_tree_3d.as_deref().filter(|_| skin3d) {
                Some(BlendTree3D::Linear(_)) => "1D Blend Tree",
                Some(BlendTree3D::Directional(_)) => "2D Directional",
                None => st.motion.rsplit('/').next().unwrap_or(&st.motion),
            }
        };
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
        if let Some((id, _)) = leaf && !state.is_playing {
            spawn_link_port(tree, canvas, &format!("AnimSSMPort_{id}"), [nx + NODE_W - 16.0, ny + NODE_H - 18.0]);
        }
    }
    canvas
}

fn spawn_link_port(tree: &mut UiTree, canvas: UiNodeId, id: &str, position: [f32; 2]) {
    let node = tree.spawn(id, WidgetKind::Button { label: "→".into(), hovered: false, pressed: false }, UiStyle {
        width: Some(16.0), height: Some(16.0), corner_radius: 4.0, fill_color: pk::INPUT_BORDER, text_color: pk::WHITE,
        text_align: TextAlign::Center, absolute_pos: Some(position), ..Default::default()
    });
    tree.add_child(canvas, node);
}

#[allow(clippy::too_many_arguments)]
fn spawn_special_node(tree: &mut UiTree, canvas: UiNodeId, id: &str, title: &str, sub: &str, pos: [f32; 2], pan: [f32; 2], col: [f32; 4], interactive: bool) {
    let group = id.starts_with("AnimSSMGroup_");
    let card = tree.spawn(
        if group { id.to_owned() } else { format!("{id}::box") },
        if interactive { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel },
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

fn badge_width(text: &str) -> f32 {
    (kit::measure(text, 9.0, FontKind::Mono) + 12.0).max(46.0)
}

fn graph_badge_center(a: [f32; 2], b: [f32; 2], width: f32, occupied: impl Iterator<Item = ([f32; 2], f32)> + Clone, boxes: &[[f32; 4]]) -> [f32; 2] {
    let mid = [a[0] * 0.5 + b[0] * 0.5, a[1] * 0.5 + b[1] * 0.5];
    if !mid.into_iter().all(f32::is_finite) { return [0.0; 2]; }
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    // Separate along the axis closest to perpendicular to the wire.
    let (axis, stride) = if dx.abs() >= dy.abs() { (1, 21.0_f32.copysign(dx)) } else { (0, (width + 4.0).copysign(-dy)) };
    let lanes = 1 + 12 * boxes.len() + 6 * occupied.clone().count();
    for lane in 0..lanes {
        let magnitude = ((lane + 1) / 2) as f32;
        let mut center = mid;
        center[axis] += if lane % 2 == 0 { -magnitude } else { magnitude } * stride;
        if boxes.iter().any(|&[x, y, w, h]| (center[0] - x - w * 0.5).abs() < (width + w) * 0.5 + 1.0 && (center[1] - y - h * 0.5).abs() < (h + 19.0) * 0.5) { continue; }
        if occupied.clone().all(|(other, other_width)| (center[0] - other[0]).abs() >= (width + other_width) * 0.5 + 4.0
            || (center[1] - other[1]).abs() >= 21.0) { return center; }
    }
    mid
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
            UiStyle { width: Some(sz), height: Some(sz), corner_radius: sz * 0.5, fill_color: col, absolute_pos: Some([px - sz * 0.5, py - sz * 0.5]), hit_test_transparent: true, ..Default::default() },
        );
        tree.add_child(canvas, dot);
    }
    if let Some(txt) = badge {
        draw_badge(tree, canvas, id, [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5], txt, badge_width(txt), col, highlight, state);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_badge(tree: &mut UiTree, canvas: UiNodeId, id: &str, [mx, my]: [f32; 2], txt: &str, pw: f32, col: [f32; 4], highlight: bool, state: &EditorState) {
    let pill = tree.spawn(
        id,
        WidgetKind::Button { label: txt.into(), hovered: false, pressed: false },
        UiStyle {
            width: Some(pw),
            height: Some(17.0),
            corner_radius: 8.5,
            border_width: 1.0,
            border_color: if highlight { pk::WHITE } else { col },
            fill_color: if state.hovered == id { pk::HOVER } else { with_alpha(pk::POPOVER, 0.95) },
            text_color: if highlight { pk::WARN } else { pk::HI },
            font: FontKind::Mono,
            font_size: 9.0,
            text_align: TextAlign::Center,
            ellipsis: true,
            absolute_pos: Some([mx - pw * 0.5, my - 8.5]),
            ..Default::default()
        },
    );
    tree.get_mut(pill).unwrap().accessible_label = Some(txt.to_owned());
    tree.add_child(canvas, pill);
}

#[allow(clippy::too_many_arguments)]
fn build_empty_animator(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32, h: f32, title: &str, details: &[&str], show_add: bool) {
    let b = tree.spawn(
        "AnimatorEmpty",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 8.0, align_items: Some(Align::Center), justify: Some(Align::Center), ..Default::default() },
    );
    let t1 = tree.spawn("AnimatorEmpty::t1", WidgetKind::Label { text: title.into(), font_size: 13.0 }, UiStyle { height: Some(20.0), text_color: pk::HI, font: FontKind::SansSemibold, text_align: TextAlign::Center, ..Default::default() });
    tree.add_child(b, t1);
    let fit_details = details.len() > 1;
    for (i, &detail) in details.iter().enumerate() {
        let label = tree.spawn(format!("AnimatorEmpty::t{}", i + 2), WidgetKind::Label { text: detail.into(), font_size: 12.0 }, UiStyle { width: fit_details.then_some((w - 16.0).max(0.0)), height: Some(18.0), text_color: pk::MUTED, text_align: TextAlign::Center, ellipsis: fit_details, ..Default::default() });
        if fit_details { tree.get_mut(label).unwrap().accessible_label = Some(detail.into()); }
        tree.add_child(b, label);
    }
    if show_add {
        let create = kit::text_btn(tree, state, "AddComp_Animator", Some(ic::PLUS), "Create Animator Controller", false, 26.0, true, true, pk::PINK);
        let example = kit::text_btn(tree, state, "AddComp_AnimatorExample", None, "Add Locomotion Example", false, 26.0, true, false, pk::TEXT);
        tree.add_child(b, create);
        tree.add_child(b, example);
    }
    tree.add_child(parent, b);
}

#[cfg(test)]
#[path = "animator_panel_missing_tests.rs"]
mod missing_tests;

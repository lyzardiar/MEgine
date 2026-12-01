//! Transition authoring, scrub transport, and shared 2D Animator readouts.
use crate::{animator_blend_preview as preview, inspector_anim2d::{button, field, short, CYAN}, kit, state::EditorState, theme_ext::{hex, pk}};
use me_anim::{AnimatorController, AnimatorParamValue, AnimatorTransition};
use me_app::App;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

fn note(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
    let node = if tree.get(parent).is_some_and(|n| n.style.direction == FlexDir::Row) {
        kit::text_grow(tree, id, text, 11.0, color, FontKind::Sans)
    } else {
        let node = kit::text(tree, id, text, 11.0, color, FontKind::Sans, None);
        tree.set_style(node, UiStyle { width: None, flex_shrink: 1.0, ..tree.get(node).unwrap().style });
        node
    };
    tree.add_child(parent, node);
}

fn row(tree: &mut UiTree, parent: UiNodeId, id: &str) -> UiNodeId {
    let row = kit::row(tree, id, 22.0, 4.0, [0.0; 2]);
    tree.add_child(parent, row);
    row
}

fn stretch(tree: &mut UiTree, id: UiNodeId) {
    tree.set_style(id, UiStyle { width: Some(0.0), flex_grow: 1.0, ..tree.get(id).unwrap().style });
}

fn slider(tree: &mut UiTree, parent: UiNodeId, id: &str, width: f32, t: f32) {
    let slider = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle { width: Some(width.max(20.0)), height: Some(20.0), corner_radius: 0.0, align_items: Some(Align::Center), ..Default::default() });
    for (name, w, color) in [("track", width, pk::INPUT_BORDER), ("fill", width * t.clamp(0.0, 1.0), CYAN)] {
        let rail = tree.spawn(format!("{id}::{name}"), WidgetKind::Panel, UiStyle {
            width: Some(w), height: Some(3.0), corner_radius: 0.0, absolute_pos: Some([0.0, 8.0]), fill_color: color, ..Default::default()
        });
        tree.add_child(slider, rail);
    }
    let thumb = tree.spawn(format!("{id}::thumb"), WidgetKind::Panel, UiStyle {
        width: Some(10.0), height: Some(10.0), corner_radius: 5.0, fill_color: pk::HI,
        absolute_pos: Some([(width - 10.0).max(0.0) * t.clamp(0.0, 1.0), 5.0]), ..Default::default()
    });
    tree.add_child(slider, thumb);
    tree.add_child(parent, slider);
}

fn number(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, value: f32, limit: f32, width: f32, narrow: bool, color: [f32; 4]) {
    let r = row(tree, parent, &format!("AnimTrans::{id}"));
    let label_node = kit::text(tree, format!("AnimTrans::{id}::label"), label, 11.0, color, FontKind::Sans, if narrow { None } else { Some(92.0) });
    if narrow { stretch(tree, label_node); }
    tree.add_child(r, label_node);
    let fraction = if value.is_finite() { value / limit } else { 0.0 };
    if !narrow { slider(tree, r, &format!("Slider_{id}"), width - 152.0, fraction); }
    let input = format!("Input_{id}");
    field(tree, state, r, &input, if narrow { 56.0 } else { 52.0 }, &format!("{value:.2}"));
    if let Some((_, invalid, _)) = state.tools.anim_field_feedback.as_ref().filter(|(name, _, until)| name == &input && std::time::Instant::now() < *until) {
        let field = tree.iter().find(|(_, node)| node.name == input).map(|(id, node)| (id, node.style));
        if let Some((id, style)) = field { tree.set_style(id, UiStyle { border_color: if *invalid { pk::ERR } else { pk::WARN }, ..style }); }
    }
    if narrow { slider(tree, parent, &format!("Slider_{id}"), width, fraction); }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, ctrl: &AnimatorController, tr: &AnimatorTransition, width: f32, narrow: bool) {
    let config = tr.blend_2d.sanitized();
    let hard = config.duration_sec == 0.0;
    let tone = if hard { pk::MUTED } else { pk::TEXT };
    let title = row(tree, parent, "AnimTrans::title");
    note(tree, title, "AnimSel::thdr", &format!("{} → {}", short(&tr.from_state, 12), short(&tr.to_state, 12)), pk::INFO);
    if !state.is_playing { button(tree, state, title, "AnimDelTransBtn", "Delete", pk::ERR); }
    let step = preview::step_seconds(state, app);
    let mode = if hard { "Instant Cut → tick 0 (0.00s)".into() } else if step > 0.0 {
        format!("2D Crossfade · {} steps", preview::blend_steps(config.duration_sec, step))
    } else { "2D Crossfade · Speed is zero".into() };
    let badge = tree.spawn("AnimTrans2dModeBadge", WidgetKind::Label { text: mode, font_size: 11.0 }, UiStyle {
        height: Some(20.0), text_color: if hard { CYAN } else { pk::OK }, ..Default::default()
    });
    tree.add_child(parent, badge);
    if state.is_playing { return; }
    let quick = row(tree, parent, "AnimTrans::quick");
    button(tree, state, quick, "Btn_AnimTransQuickCut", if hard { "Set 0.25s Blend" } else { "Set 0s Cut" }, if hard { CYAN } else { pk::OK });
    if hard && config.is_default_hard_cut() && tr.duration > 0.0 {
        note(tree, parent, "AnimTrans::legacy", &format!("Legacy 3D duration ({:.2}s)", tr.duration), pk::MUTED);
        note(tree, parent, "AnimTrans::legacyNote", "Ignored by 2D runtime", pk::MUTED);
    }
    let exit = row(tree, parent, "AnimTransExitToggle_Row");
    let label = kit::text(tree, "AnimTransExitToggle_Row::lbl", "Has Exit Time", 12.0, pk::TEXT, FontKind::Sans, None);
    tree.add_child(exit, label);
    let toggle = kit::icon_btn(tree, state, "AnimTransExitToggle", if tr.has_exit_time { me_ui::icons::lucide::CHECK } else { me_ui::icons::lucide::SQUARE }, 20.0, 11.0, tr.has_exit_time, if tr.has_exit_time { CYAN } else { pk::MUTED });
    tree.add_child(exit, toggle);
    if tr.has_exit_time { number(tree, state, parent, "AnimTransExitTime", "Exit Time (norm)", tr.exit_time, 1.0, width, narrow, pk::TEXT); }
    let cond = row(tree, parent, "AnimTrans::condition");
    note(tree, cond, "AnimTrans::condition::label", "Condition", pk::TEXT);
    let label = tr.condition.as_ref().map_or("None ▾".into(), |c| format!("{} ▾", short(&c.param, 13)));
    button(tree, state, cond, "Btn_AnimTransCondParam", &label, pk::HI);
    if state.tools.anim_condition_picker {
        button(tree, state, parent, "AnimCondPick_None", "None (Exit Time Only)", pk::MUTED);
        for (index, param) in ctrl.parameters.iter().enumerate() {
            button(tree, state, parent, &format!("AnimCondPick_{index}"), &short(&param.name, 24), pk::TEXT);
        }
    }
    if let Some(c) = &tr.condition {
        let r = row(tree, parent, "AnimTrans::predicate");
        let param = ctrl.parameters.iter().find(|p| p.name == c.param);
        match param.map(|p| &p.value) {
            Some(AnimatorParamValue::Trigger(_)) => note(tree, r, "AnimTrans::trigger", "Consume Trigger", pk::TEXT),
            Some(AnimatorParamValue::Bool(_)) => { button(tree, state, r, "Btn_AnimTransCondOp", c.op.symbol(), pk::TEXT); }
            Some(_) => {
                button(tree, state, r, "Btn_AnimTransCondOp", c.op.symbol(), pk::TEXT);
                field(tree, state, r, "Input_AnimTransCondVal", 56.0, &format!("{:.2}", c.threshold));
            }
            None => note(tree, r, "AnimTrans::missingparam", "Missing parameter", pk::ERR),
        }
        button(tree, state, r, "Btn_AnimTransCondClear", "Clear", pk::MUTED);
    } else if !tr.has_exit_time {
        note(tree, parent, "AnimTrans::unreachable", "Unreachable transition", pk::WARN);
        note(tree, parent, "AnimTrans::unreachableFix", "Enable Exit Time or add a Condition", pk::WARN);
    }
    let divider = tree.spawn("AnimTrans::line", WidgetKind::Panel, UiStyle { height: Some(1.0), corner_radius: 0.0, fill_color: pk::LINE, ..Default::default() });
    tree.add_child(parent, divider);
    number(tree, state, parent, "AnimTransBlendDur", "Blend Duration (s)", config.duration_sec, 5.0, width, narrow, pk::TEXT);
    if !hard && step > 0.0 && f64::from(config.duration_sec) <= step + 1e-8 {
        note(tree, parent, "AnimTrans::substep", "Duration ≤ 1 fixed step", pk::WARN);
        note(tree, parent, "AnimTrans::substepResult", "Target pose on the trigger step", pk::WARN);
    }
    let curve = row(tree, parent, "AnimTrans::curve");
    note(tree, curve, "AnimTrans::curve::label", "Blend Curve", tone);
    button(tree, state, curve, "Seg_AnimTransBlendCurve", if config.curve == me_anim::anim2d::BlendCurve2D::Linear { "● Linear | Smooth" } else { "Linear | ● Smooth" }, tone);
    number(tree, state, parent, "AnimTransSwitchWeight", "Sprite Switch Weight", config.discrete_switch_weight, 1.0, width, narrow, tone);
    let presets = row(tree, parent, "AnimTrans::presets");
    for (id, label) in [("Btn_AnimTransSwPreset_0", "0.0 Now"), ("Btn_AnimTransSwPreset_50", "0.5 Mid"), ("Btn_AnimTransSwPreset_100", "1.0 End")] {
        let node = button(tree, state, presets, id, label, tone);
        stretch(tree, node);
    }
    note(tree, parent, "AnimTrans::switchRule", &format!("w < {:.2}: Source · w ≥ {:.2}: Target", config.discrete_switch_weight, config.discrete_switch_weight), tone);
    button(tree, state, parent, "Chk_AnimTransInterruptible", if config.interruptible { "✓ Interruptible" } else { "□ Interruptible" }, tone);
    note(tree, parent, "AnimTrans::interruptRule", if hard { "Set Blend Duration above 0s to activate crossfade." } else if config.interruptible {
        "An interruption folds the current blend into FrozenPose."
    } else { "Trigger inputs stay queued until the blend completes." }, tone);
    button(tree, state, parent, "Btn_AnimTransPreview", "▶ Preview Transition", CYAN);
    slider(tree, parent, "Slider_AnimBlendPreviewStep", width, preview::fraction(state));
}

pub(crate) fn readout(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, ctrl: &AnimatorController, width: f32, narrow: bool) {
    let frame = preview::frame(state, app);
    let owner = state.inspected_entity();
    let faults = preview::diagnostics(state, app);
    if frame.is_none() && !preview::active(state) && !faults.iter().any(|d| Some(d.key.player) == owner) { return; }
    let parent = card(tree, parent);
    if let Some(frame) = frame {
        let index = frame.blend.as_ref().map(|b| b.transition_index)
            .or_else(|| preview::selected_transition(state)).or(frame.started_transition).or(frame.completed_transition);
        let transition = index.and_then(|i| ctrl.transitions.get(i));
        if let Some(blend) = &frame.blend {
            let blend_cfg = transition.map(|tr| tr.blend_2d.sanitized()).unwrap_or_default();
            let total = preview::blend_steps(blend_cfg.duration_sec, preview::step_seconds(state, app));
            if width >= 230.0 && !narrow && let Some(tr) = transition {
                note(tree, parent, "AnimBlendReadout::edge", &format!("{} → {} · {:.2}s", short(&tr.from_state, 12), short(&tr.to_state, 12), blend_cfg.duration_sec), pk::OK);
            }
            let target_side = blend.weight >= f64::from(blend_cfg.discrete_switch_weight);
            let progress = if narrow { format!("Step {}/{} · w {:.1}%", blend.steps, total, blend.weight * 100.0) }
                else { format!("Step {}/{} · u {:.3} · w {:.1}%", blend.steps, total, blend.progress, blend.weight * 100.0) };
            note(tree, parent, "AnimBlendReadout::progress", &progress, pk::OK);
            let bar = tree.spawn("AnimBlendReadout::bar", WidgetKind::Panel, UiStyle {
                width: Some((width - 8.0) * blend.weight as f32), height: Some(3.0), corner_radius: 0.0, fill_color: pk::OK, ..Default::default()
            });
            tree.add_child(parent, bar);
            let source = ctrl.states.get(blend.source_state_index);
            let dest = frame.state.as_deref().and_then(|name| ctrl.states.iter().find(|st| st.name == name));
            let same = source.zip(dest).is_some_and(|(src, dst)| src.name == dst.name);
            let slices = preview::slices(state, app);
            if narrow && !blend.source_is_frozen {
                let tick = |tick: Option<f64>| tick.map_or("—".into(), |value| format!("T{value:.0}"));
                let slice = slices.first().map_or(String::new(), |(_, value)| format!(" · slice #{value}"));
                note(tree, parent, "AnimBlendReadout::discrete", &format!("S:{} → D:{}{slice}", tick(blend.source_tick), tick(blend.target_tick)), if target_side { pk::OK } else { CYAN });
            } else {
                if blend.source_is_frozen {
                    let label = frame.interrupted.as_ref().and_then(|b| ctrl.transitions.get(b.transition_index).map(|t| format!("⚡ Src: FrozenPose ({} → {} @ {:.1}%)", t.from_state, t.to_state, b.weight * 100.0))).unwrap_or_else(|| "⚡ Src: FrozenPose · Static Pose".into());
                    let row = row(tree, parent, "AnimBlendReadout::frozen");
                    tree.set_style(row, UiStyle { fill_color: hex(0x2E2714), ..tree.get(row).unwrap().style });
                    note(tree, row, "AnimBlendReadout::src", &label, pk::IC_LIGHT);
                } else { clock(tree, parent, state, app, source, blend.source_tick, if same { "Src · Prev Cycle" } else { "Src" }, CYAN, width, narrow); }
                clock(tree, parent, state, app, dest, blend.target_tick, if same { "Dst · Restart" } else { "Dst" }, pk::OK, width, narrow);
                for (index, (slot, slice)) in slices.into_iter().enumerate() {
                    let id = if index == 0 { "AnimBlendReadout::discrete".into() } else { format!("AnimBlendReadout::discrete{index}") };
                    note(tree, parent, &id, &format!("{} · Slot {slot} · slice #{slice}", if target_side { "Target" } else { "Source" }), if target_side { pk::OK } else { CYAN });
                }
            }
        } else if let Some(started) = frame.started_transition.and_then(|i| ctrl.transitions.get(i)).filter(|t| t.blend_2d.sanitized().duration_sec == 0.0) {
            note(tree, parent, "AnimBlendReadout::cut", &format!("{} → {} · Tick 0 (0 blend steps)", if frame.interrupted.is_some() { "⚡ Interrupted by Hard Cut" } else { "Hard Cut @ Trigger Step" }, started.to_state), CYAN);
        } else {
            let dest = frame.state.as_deref().and_then(|name| ctrl.states.iter().find(|st| st.name == name));
            clock(tree, parent, state, app, dest, frame.tick, "State", pk::OK, width, narrow);
        }
        if let Some(tr) = transition {
            let channels = preview::one_sided(state, app, ctrl, tr);
            if !channels.is_empty() {
                let freed = frame.completed_transition.is_some() && channels.iter().any(|&(_, _, source_only)| source_only);
                let message = if freed { "Released to Author Baseline (0 pop)".into() } else { format!("{} one-sided channel(s) use Author Baselines", channels.len()) };
                note(tree, parent, "AnimBlendReadout::baseline", &message, CYAN);
                if !state.is_playing && let Some(owner) = state.inspected_entity() {
                    for (slot, property, source_only) in channels {
                        let value = crate::timeline_2d_actions::slot_target(&app.world, owner, slot)
                            .and_then(|target| crate::timeline_2d_actions::author_value(&app.world, target, property));
                        let Some(value) = value else { continue };
                        use me_anim::anim2d::TrackValue2D::*;
                        let baseline = match value {
                            SpriteFrame(reference) => format!("slice #{}", reference.sprite_slice_id),
                            Rgb([r, g, b]) => format!("[{r:.2}, {g:.2}, {b:.2}]"),
                            Opacity(alpha) => format!("{alpha:.2}"),
                            AnchoredPosition([x, y]) => format!("[{x:.2}, {y:.2}]"),
                        };
                        note(tree, parent, "AnimBlendReadout::baselineChannel", &format!("Slot {slot} {property:?} {} Author {baseline}", if source_only { "→" } else { "←" }), CYAN);
                    }
                }
            }
        }
    }
    if preview::queued(state, app, ctrl) {
        let queued = ctrl.parameters.iter().filter(|p| p.value == AnimatorParamValue::Trigger(true)).map(|p| p.name.as_str()).collect::<Vec<_>>();
        if !queued.is_empty() {
            let row = row(tree, parent, "AnimBlendReadout::queue");
            tree.set_style(row, UiStyle { fill_color: hex(0x332614), ..tree.get(row).unwrap().style });
            note(tree, row, "AnimBlendReadout::queued", &format!("🔒 {} queued until u = 1.0", queued.join(", ")), pk::WARN);
        }
    }
    if preview::active(state) {
        let first = row(tree, parent, "AnimBlendReadout::transport");
        for (id, label) in [("Btn_AnimPrevPre", "⏮ -10"), ("Btn_AnimPrevBack", "◂ -1"), ("Btn_AnimPrevPlay", if preview::playing(state) { "Ⅱ" } else { "▶" }), ("Btn_AnimPrevNext", "+1 ▸")] {
            button(tree, state, first, id, label, CYAN);
        }
        let last = row(tree, parent, "AnimBlendReadout::locate");
        for (id, label) in [("Btn_AnimPrevJumpSwitch", "w=τ"), ("Btn_AnimPrevEnd", "End u=1"), ("Btn_AnimPrevStop", "Exit")] {
            button(tree, state, last, id, label, CYAN);
        }
    }
    let mut recovery = std::collections::HashSet::new();
    for diagnostic in faults.iter().filter(|d| Some(d.key.player) == owner) {
        use me_scene::animation_2d::AnimationFaultKind2D::*;
        let r = row(tree, parent, "AnimBlendReadout::fault");
        match diagnostic.key.kind {
            Overridden => {
                note(tree, r, "AnimBlendReadout::overridden", &format!("Overridden by {}", diagnostic.winner.map_or_else(|| "Player".into(), |e| crate::timeline_2d_actions::entity_name(&app.world, e))), pk::WARN);
                if diagnostic.winner.is_some() && recovery.insert(Overridden) { button(tree, state, r, "Btn_AnimBlendSelectWinner", "Select Winner", pk::WARN); }
            }
            MissingSpriteSlice => {
                note(tree, r, "AnimBlendReadout::missingSlice", "Missing Sprite Slice", pk::ERR);
                if !state.is_playing && recovery.insert(MissingSpriteSlice) { button(tree, state, r, "Btn_AnimBlendReselectSlice", "Reselect…", pk::ERR); }
            }
            MotionMissing => {
                note(tree, r, "AnimBlendReadout::missing", "MotionMissing", pk::ERR);
                if !state.is_playing && ctrl.states.iter().any(|node| node.motion_2d.as_ref().is_some_and(|motion| motion.guid == diagnostic.key.asset)) && recovery.insert(MotionMissing) {
                    button(tree, state, r, "Btn_AnimBlendRelinkClip", "Relink Clip…", pk::ERR);
                }
            }
            TargetMissing | BindingMissing => note(tree, r, "AnimBlendReadout::missing", &format!("Slot {} · {:?}", diagnostic.key.slot.unwrap_or_default(), diagnostic.key.kind), pk::ERR),
            _ => {}
        }
    }
}

fn card(tree: &mut UiTree, parent: UiNodeId) -> UiNodeId {
    let card = tree.spawn("AnimBlendReadoutCard", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, gap: 3.0, pad: Some([4.0; 4]), fill_color: hex(0x16282A), corner_radius: 4.0, flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(parent, card);
    card
}

fn clock(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, app: &App, node: Option<&me_anim::AnimatorStateNode>, tick: Option<f64>, side: &str, color: [f32; 4], width: f32, narrow: bool) {
    let Some(node) = node else { return };
    let id = if side.starts_with("Src") { "AnimBlendReadout::src" } else { "AnimBlendReadout::dst" };
    let clock = preview::clip(state, app, node).zip(tick).map_or_else(|| "Empty Pose".into(), |(clip, tick)| {
        if width < 230.0 || narrow { format!("T{tick:.0}/{}", clip.duration_ticks) }
        else { format!("T{tick:.0}/{} · {:.2}s · N {:.2} · {}", clip.duration_ticks, tick / f64::from(clip.ticks_per_second),
            tick / f64::from(clip.duration_ticks), if node.looping { "Loop" } else { "Once" }) }
    });
    note(tree, parent, id, &format!("{side} {} · {clock}", short(&node.name, 14)), color);
}


pub(crate) fn attach_tooltip(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2]) -> bool {
    if state.hovered != "AnimBlendReadoutCard" { return false; }
    let Some(anchor) = crate::workspace::find_rect(tree, "AnimBlendReadoutCard") else { return false };
    let Some(frame) = preview::frame(state, app) else { return false };
    let Some(blend) = frame.blend.as_ref() else { return false };
    let Some(ctrl) = crate::inspector_anim2d::controller(state, app) else { return false };
    let Some(tr) = ctrl.transitions.get(blend.transition_index) else { return false };
    let config = tr.blend_2d.sanitized();
    let size = [310.0_f32.min(width - 12.0), 84.0];
    let x = (anchor.x + anchor.width + 6.0).min(width - size[0] - 6.0).max(6.0);
    let y = if x > anchor.x + anchor.width { anchor.y } else { anchor.y - size[1] - 6.0 };
    let tooltip = tree.spawn("AnimBlendReadout::tooltip", WidgetKind::Panel, UiStyle {
        width: Some(size[0]), height: Some(size[1]), absolute_pos: Some([x, y.clamp(0.0, (height - size[1]).max(0.0))]), overlay: true,
        fill_color: hex(0x16282A), border_width: 1.0, border_color: CYAN, pad: Some([6.0; 4]), direction: FlexDir::Column, ..Default::default()
    });
    note(tree, tooltip, "AnimBlendReadout::tooltip::heading", &format!("{} → {} · Step {} · u={:.3} · w={:.1}%", short(&tr.from_state, 10), short(&tr.to_state, 10), blend.steps, blend.progress, blend.weight * 100.0), pk::HI);
    if blend.source_is_frozen { note(tree, tooltip, "AnimBlendReadout::tooltip::frozen", "Src: FrozenPose · Static Pose", pk::IC_LIGHT); }
    else { clock(tree, tooltip, state, app, ctrl.states.get(blend.source_state_index), blend.source_tick, "Src", CYAN, size[0], false); }
    clock(tree, tooltip, state, app, ctrl.states.iter().find(|node| node.name == tr.to_state), blend.target_tick, "Dst", pk::OK, size[0], false);
    note(tree, tooltip, "AnimBlendReadout::tooltip::switch", &format!("Switch at τ={:.2}", config.discrete_switch_weight), pk::MUTED);
    tree.add_child(root, tooltip);
    true
}

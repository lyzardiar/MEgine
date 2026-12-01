//! Read-only source and target lanes linked to the selected Animator edge.
use crate::{animator_blend_preview as preview, inspector_anim2d::{button, short, CYAN, MAGENTA}, kit, state::EditorState, theme_ext::{pk, with_alpha}};
use me_anim::anim2d::{AnimationClip2D, TrackProperty2D};
use me_app::App;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(super) struct View<'a> {
    pub clip: Option<&'a AnimationClip2D>,
    pub tick: f64,
    pub absent: Vec<(u32, TrackProperty2D, bool)>,
    source: String,
    target: String,
    source_tick: Option<f64>,
    target_tick: Option<f64>,
    show_target: bool,
    start: f64,
    end: f64,
    switch: f64,
    threshold: f32,
}

impl<'a> View<'a> {
    pub fn new(state: &'a EditorState, app: &'a App) -> Option<Self> {
        if state.anim2d.blend_repair { return None; }
        let index = preview::selected_transition(state)?;
        let ctrl = crate::inspector_anim2d::controller(state, app)?;
        let tr = ctrl.transitions.get(index)?;
        let frame = preview::frame(state, app);
        let blend = frame.and_then(|f| f.blend.as_ref()).filter(|b| b.transition_index == index);
        let source_node = blend.and_then(|b| ctrl.states.get(b.source_state_index))
            .or_else(|| ctrl.states.iter().find(|node| node.name == tr.from_state))
            .or_else(|| (tr.from_state == "Any State").then(|| ctrl.states.iter().find(|node| node.name == ctrl.default_state && node.name != tr.to_state)
                .or_else(|| ctrl.states.iter().find(|node| node.name != tr.to_state))).flatten());
        let target_node = ctrl.states.iter().find(|node| node.name == tr.to_state)?;
        let show_target = state.animator2d.preview.target_side;
        let node = if show_target { Some(target_node) } else { source_node };
        let clip = node.and_then(|node| preview::clip(state, app, node));
        let source_tick = blend.and_then(|b| b.source_tick).or_else(|| frame.filter(|f| f.state.as_deref() == source_node.map(|n| n.name.as_str())).and_then(|f| f.tick));
        let target_tick = blend.and_then(|b| b.target_tick).or_else(|| frame.filter(|f| f.state.as_deref() == Some(target_node.name.as_str())).and_then(|f| f.tick));
        let tick = if show_target { target_tick } else { source_tick }.unwrap_or_default();
        let config = tr.blend_2d.sanitized();
        let dt = preview::step_seconds(state, app);
        let steps = preview::blend_steps(config.duration_sec, dt).max(1);
        let stride = clip.zip(node).map_or(0.0, |(clip, node)| dt * f64::from(clip.ticks_per_second) * f64::from(node.speed.max(0.0)));
        let start = if show_target { 0.0 } else if let Some(blend) = blend {
            blend.source_tick.map_or(0.0, |tick| tick - stride * blend.steps.saturating_sub(1) as f64)
        } else {
            preview::source_trigger_tick(state, app, tr, node, clip)
        };
        let end = start + stride * steps.saturating_sub(1) as f64;
        let switch = start + stride * preview::switch_step(tr, steps, dt).saturating_sub(1) as f64;
        let absent = preview::one_sided(state, app, ctrl, tr).into_iter().filter(|&(_, _, source_only)| source_only == show_target).collect();
        Some(Self { clip, tick, absent, source: source_node.map_or_else(|| tr.from_state.clone(), |node| node.name.clone()), target: tr.to_state.clone(),
            source_tick, target_tick, show_target, start, end, switch, threshold: config.discrete_switch_weight })
    }

    pub fn header(&self, tree: &mut UiTree, state: &EditorState, parent: UiNodeId) {
        let name = if self.show_target { &self.target } else { &self.source };
        button(tree, state, parent, "Seg_Tl2dBlendSide", &format!("{} {} ⇄", if self.show_target { "Dst" } else { "Src" }, short(name, 14)), if self.show_target { pk::OK } else { CYAN });
        let src = self.source_tick.map_or("—".into(), |tick| format!("T{tick:.0}"));
        let dst = self.target_tick.map_or("—".into(), |tick| format!("T{tick:.0}"));
        let label = kit::text_grow(tree, "Tl2dBlendSide::times", &if self.clip.is_none() { "Empty Pose".into() } else { format!("S:{src} · D:{dst}") }, 11.0, pk::MUTED, FontKind::Mono);
        tree.add_child(parent, label);
    }

    pub fn markers(&self, tree: &mut UiTree, parent: UiNodeId, clip: &AnimationClip2D, width: f32, height: f32, ruler: bool) {
        let color = if self.show_target { pk::OK } else { CYAN };
        let pos = |tick: f64| (tick / f64::from(clip.duration_ticks) * f64::from(width)).clamp(0.0, f64::from(width - 1.5)) as f32;
        let (a, b) = (pos(self.start), pos(self.end));
        marker(tree, parent, "Tl2dBlend::band", [a, 0.0, (b - a).max(1.0), height], with_alpha(color, 0.16));
        let x = pos(self.switch);
        let mark_color = if self.show_target { pk::OK } else { MAGENTA };
        if ruler {
            let mark = marker(tree, parent, "Tl2dSwitchMarker", [x, 0.0, 1.0, height], pk::CLEAR);
            for y in (0..height.ceil() as u32).step_by(5) { marker(tree, mark, "Tl2dSwitchMarker::dash", [0.0, y as f32, 1.0, (height - y as f32).min(3.0)], mark_color); }
            let label = kit::text(tree, "Tl2dSwitchMarker::label", &format!("Switch @ τ={:.2}", self.threshold), 9.0, mark_color, FontKind::Mono, Some(width.min(83.0)));
            tree.set_style(label, UiStyle { absolute_pos: Some([(x + 3.0).min((width - 83.0).max(0.0)), 1.0]), ..tree.get(label).unwrap().style });
            tree.add_child(parent, label);
        } else { marker(tree, parent, "Tl2dSwitchMarker::lane", [x, 0.0, 1.0, height], with_alpha(mark_color, 0.55)); }
        marker(tree, parent, "Tl2dBlend::cursor", [pos(self.tick), 0.0, 1.5, height], color);
    }
}

fn marker(tree: &mut UiTree, parent: UiNodeId, id: &str, [x, y, width, height]: [f32; 4], color: [f32; 4]) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(width), height: Some(height),
        corner_radius: 0.0, fill_color: color, ..Default::default() });
    tree.add_child(parent, node);
    node
}

use crate::controls_ctx::{find_named_rect, region_at};
use crate::state::EditorState;
use crate::theme_ext::{pk, with_alpha};
use crate::tool_state::TimelineViewMode;
use me_anim::TimelinePlayer;
use me_app::App;
use me_ecs::Entity;
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(crate) struct Marquee {
    pub owner: Entity,
    start: [f32; 2],
    pub point: [f32; 2],
    canvas: String,
    origin: UiRect,
    bounds: UiRect,
    toggle: bool,
}

impl Marquee {
    pub(crate) fn begin(tree: &UiTree, state: &EditorState, app: &App, start: [f32; 2], toggle: bool) -> Option<Self> {
        let owner = state.inspected_entity()?;
        if !available(state, app, owner) { return None; }
        let (canvas, origin, bounds) = canvas(tree, state)?;
        if !bounds.contains(start[0], start[1]) || region_at(tree, start[0], start[1], &[&canvas]).is_none() { return None; }
        Some(Self { owner, start, point: start, canvas, origin, bounds, toggle })
    }

    fn rect(&self, bounds: UiRect) -> Option<UiRect> {
        let [x, y] = self.start;
        let [end_x, end_y] = self.point;
        if (x - end_x).hypot(y - end_y) < 3.0 { return None; }
        let rect = UiRect { x: x.min(end_x), y: y.min(end_y), width: (x - end_x).abs().max(1.0), height: (y - end_y).abs().max(1.0) };
        intersect(rect, bounds)
    }

    pub(crate) fn finish(self, state: &mut EditorState, app: &App, tree: &UiTree) {
        if !available(state, app, self.owner) { return; }
        let Some((canvas, _, bounds)) = canvas(tree, state).filter(|(canvas, _, _)| *canvas == self.canvas) else { return };
        let mut keys = if self.toggle { state.tools.tl_selected_keys.clone() } else { Vec::new() };
        if let Some(rect) = self.rect(bounds) {
            let mut inside = Vec::new();
            for (id, node) in tree.iter() {
                let Some((track, index, _)) = crate::timeline_curves::handle_identity(&node.name) else { continue };
                if !in_canvas(tree, id, &canvas, rect) { continue; }
                if let Some(key) = crate::timeline_curves::visible_key(state, app, track, index).filter(|key| !inside.contains(key)) { inside.push(key); }
            }
            for key in inside {
                if let Some(index) = keys.iter().position(|old| *old == key) { keys.remove(index); }
                else { keys.push(key); }
            }
        }
        state.tools.select_timeline_keys(keys, None);
    }
}

fn available(state: &EditorState, app: &App, owner: Entity) -> bool {
    !state.is_playing && state.dock.is_tab_active("timeline") && state.inspected_entity() == Some(owner)
        && app.world.get::<TimelinePlayer>(owner).is_some() && !super::preview::group_active(state) && !crate::timeline_2d_actions::uses_panel(state, app)
}

fn canvas(tree: &UiTree, state: &EditorState) -> Option<(String, UiRect, UiRect)> {
    if state.tools.tl_view == TimelineViewMode::Curves {
        let name = format!("TlLane_{}", state.tools.tl_curve_track);
        let rect = find_named_rect(tree, &name)?;
        return Some((name, rect, rect));
    }
    let name = "TlDopesheetBody";
    let origin = find_named_rect(tree, name)?;
    let lane = find_named_rect(tree, "TlLane_0")?;
    let bounds = intersect(origin, UiRect { x: lane.x, width: lane.width, ..origin })?;
    Some((name.into(), origin, bounds))
}

fn intersect(a: UiRect, b: UiRect) -> Option<UiRect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let width = (a.x + a.width).min(b.x + b.width) - x;
    let height = (a.y + a.height).min(b.y + b.height) - y;
    (width > 0.0 && height > 0.0).then_some(UiRect { x, y, width, height })
}

fn in_canvas(tree: &UiTree, id: UiNodeId, canvas: &str, rect: UiRect) -> bool {
    let Some(node) = tree.get(id) else { return false };
    let Some(mut rect) = intersect(rect, node.computed_rect) else { return false };
    let mut belongs = false;
    let mut parent = node.parent;
    while let Some(id) = parent {
        let Some(node) = tree.get(id) else { return false };
        belongs |= node.name == canvas;
        if node.style.clip_children {
            let Some(clipped) = intersect(rect, node.computed_rect) else { return false };
            rect = clipped;
        }
        parent = node.parent;
    }
    belongs
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let Some(marquee) = crate::legacy_animation::marquee(state).filter(|drag| state.inspected_entity() == Some(drag.owner)) else { return };
    if tree.get(parent).is_none_or(|node| node.name != marquee.canvas) { return; }
    let Some(rect) = marquee.rect(marquee.bounds) else { return };
    let overlay = tree.spawn("TlMarquee", WidgetKind::Panel, UiStyle {
        width: Some(rect.width), height: Some(rect.height), fill_color: with_alpha(pk::INFO, 0.16), border_width: 1.0, border_color: pk::INFO,
        absolute_pos: Some([rect.x - marquee.origin.x, rect.y - marquee.origin.y]), hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(parent, overlay);
}

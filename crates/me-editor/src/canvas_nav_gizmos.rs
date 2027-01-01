//! Read-only Canvas focus overlays on the Scene 2D UI tree.
use crate::canvas_nav_actions::{self as nav, DIRECTIONS};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_base::Vec2;
use me_ecs::{Entity, World};
use me_platform::NavDirection;
use me_scene::{CanvasEntityBinding, NavigationMode as Mode, UiCanvas, UiNavigation};
use me_ui::focus_nav::{DirectionalNavigation as GeometryMode, FocusCandidate, directional_neighbor, directional_score};
use me_ui::rect_layout::intersect_rect;
use me_ui::{FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree};

const BLUE: [f32; 4] = [0x38 as f32 / 255.0, 0xBD as f32 / 255.0, 0xF8 as f32 / 255.0, 0.72];
const STROKE: &str = "scene_view::nav_stroke";

type Candidate = FocusCandidate<Entity, ()>;

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &mut App, state: &EditorState, viewport: UiRect, toolbar: bool) {
    let pick = nav::active_pick(state, &app.world);
    if !state.scene_is_2d || (!state.canvas_nav.visualize && pick.is_none()) { return; }
    let frame = crate::rect_tool::cached_viewport_frame(app, viewport, state);
    debug_assert_eq!(frame.view().map(|view| view.id), Some(0));
    let world = &app.world;
    let area = |entity| frame.clipped_screen_rect(entity).and_then(|rect| intersect_rect(rect, viewport));
    if state.canvas_nav.visualize {
        for root in &frame.roots {
            let Some(canvas) = world.get::<UiCanvas>(root.entity) else { continue };
            let Some(target) = canvas.first_selected.resolve(world) else { continue };
            if nav::first_issue(app, root.entity, canvas.first_selected).is_some()
                || !frame.effective_group(target).effective_interactable { continue; }
            let Some(rect) = area(target) else { continue };
            let mut pos = Vec2::new(rect.x, rect.y - 16.0);
            if state.show_gizmos && let Some(root_rect) = area(root.entity) {
                let title_end = root_rect.x + crate::kit::measure(nav::name(world, root.entity), 11.0, FontKind::SansSemibold) + 16.0;
                if (pos.y - (root_rect.y - 16.0)).abs() < 16.0 && pos.x < title_end { pos.x = title_end; }
            }
            caption(tree, parent, viewport, "scene_view::nav_first", "◆ 1st", pos, pk::WHITE, pk::OK);
        }
        let candidates: Vec<_> = frame.nodes.iter().enumerate().filter_map(|(hierarchy_order, node)| {
            let id = node.entity;
            if node.entity == node.canvas || state.hidden_entities.contains(&id.to_bits()) || nav::kind(world, id).is_none()
                || !node.effective_group.effective_interactable || nav::activity(app, id).is_some() || !world.get::<UiCanvas>(node.canvas)?.send_navigation_events { return None; }
            Some(Candidate { id, rect: area(id)?, hierarchy_order, canvas_priority: (), stable_id: id.to_bits() })
        }).collect();
        let selected = state.selected;
        let group = selected.and_then(|entity| nav::canvas_ancestor(world, entity));
        for source in &candidates {
            if selected != Some(source.id) && !(state.canvas_nav.alt && frame.node(source.id).is_some_and(|node| Some(node.canvas) == group)) { continue; }
            draw_edges(tree, parent, viewport, world, source, &candidates, &frame);
        }
    }
    if let Some(pick) = pick {
        let message = format!("Picking Select On {} for '{}' — Click a UI Button / InputField or press Esc", pick.direction.name, nav::name(world, pick.owner));
        let width = (crate::kit::measure(&message, 11.0, FontKind::Sans) + 16.0).min(viewport.width - 12.0);
        if width > 16.0 {
            let banner = tree.spawn("scene_view::nav_pick_banner", me_ui::WidgetKind::Panel, UiStyle {
                absolute_pos: Some([(viewport.width - width) * 0.5, if toolbar { 46.0 } else { 8.0 }]),
                width: Some(width), pad: Some([8.0, 5.0, 8.0, 5.0]), overlay: true,
                fill_color: [0.06, 0.07, 0.09, 0.88], corner_radius: 3.0, ..Default::default()
            });
            crate::canvas_binding_ui::wrapped_label(tree, banner, "scene_view::nav_pick_banner::help", &message, pk::WHITE, width - 16.0);
            tree.add_child(parent, banner);
        }
        if let Some(point) = state.canvas_nav.cursor {
            let cursor = Vec2::from_array(point);
            for offset in [Vec2::X, Vec2::Y] {
                stroke(tree, parent, viewport, [cursor - offset * 6.0, cursor + offset * 6.0], pk::PINK, false);
            }
            if let Some(target) = crate::rect_tool::pick_in_frame(world, state, &frame, point, |e| nav::validate(app, pick.owner, pick.direction.picker, e).is_ok())
                && let (Some(from), Some(to)) = (area(pick.owner), area(target))
            {
                let delta = center(from) - center(to);
                stroke(tree, parent, viewport, [center(from), edge(to, delta)], pk::OK, false);
            }
        }
    }
}

fn draw_edges(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, world: &World, source: &Candidate, candidates: &[Candidate], frame: &me_ui_bridge::CanvasFrame) {
    let navigation = world.get::<UiNavigation>(source.id).copied().unwrap_or_default();
    for dir in DIRECTIONS {
        let axis = vector(dir.axis);
        let from = edge(source.rect, axis);
        if navigation.mode == Mode::Explicit {
            let binding = dir.binding(navigation);
            match binding.status(world) {
                CanvasEntityBinding::Entity(_) => {
                    let target = binding.resolve(world).unwrap();
                    if let Some(target) = candidates.iter().find(|c| c.id == target) {
                        let reciprocal = world.get::<UiNavigation>(target.id).is_some_and(|other| other.mode == Mode::Explicit
                            && DIRECTIONS.into_iter().any(|d| d.binding(*other).resolve(world) == Some(source.id)));
                        let side = (center(target.rect) - center(source.rect)).normalize_or_zero().perp() * if reciprocal { 3.5 } else { 0.0 };
                        arrow(tree, parent, viewport, from + side, edge(target.rect, from - center(target.rect)) + side, pk::OK, false);
                    } else if !frame.effective_group(target).effective_interactable
                        && let Some(rect) = frame.clipped_screen_rect(target).and_then(|rect| intersect_rect(rect, viewport))
                    {
                        let end = edge(rect, from - center(rect));
                        arrow(tree, parent, viewport, from, end, pk::WARN, true);
                        caption(tree, parent, viewport, "scene_view::nav_group_disabled", "Disabled by Group", end + Vec2::new(2.0, -16.0), pk::WARN, pk::EDITOR);
                    } else { lock(tree, parent, viewport, from, axis); }
                }
                CanvasEntityBinding::Missing(id) => {
                    let end = from + axis * 22.0;
                    stroke(tree, parent, viewport, [from, end], pk::ERR, false);
                    caption(tree, parent, viewport, "scene_view::nav_missing", &format!("⊗ #{id}"), end + Vec2::new(2.0, -8.0), pk::ERR, pk::EDITOR);
                }
                CanvasEntityBinding::Unassigned => lock(tree, parent, viewport, from, axis),
            }
        } else {
            let mode = match navigation.mode {
                Mode::Horizontal => GeometryMode::Horizontal { wrap_around: navigation.wrap_around },
                Mode::Vertical => GeometryMode::Vertical { wrap_around: navigation.wrap_around },
                _ => GeometryMode::Automatic,
            };
            if let Some(target) = directional_neighbor(source, candidates, dir.axis, mode).and_then(|id| candidates.iter().find(|c| c.id == id)) {
                let wrap = directional_score(source.rect, target.rect, dir.axis).is_none();
                let exit = if wrap { edge(source.rect, center(target.rect) - center(source.rect)) } else { from };
                arrow(tree, parent, viewport, exit, edge(target.rect, exit - center(target.rect)), BLUE, wrap);
            }
        }
    }
}

fn vector(dir: NavDirection) -> Vec2 {
    match dir { NavDirection::Up => -Vec2::Y, NavDirection::Down => Vec2::Y, NavDirection::Left => -Vec2::X, NavDirection::Right => Vec2::X }
}

fn center(rect: UiRect) -> Vec2 { Vec2::new(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5) }

fn edge(rect: UiRect, direction: Vec2) -> Vec2 {
    let half = Vec2::new(rect.width, rect.height) * 0.5;
    let scale = (direction.abs() / half).max_element();
    center(rect) + if scale > 0.0 { direction / scale } else { Vec2::ZERO }
}

fn lock(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, start: Vec2, axis: Vec2) {
    let stop = start + axis * 3.0;
    let side = axis.perp() * 4.0;
    stroke(tree, parent, viewport, [start, stop], pk::WARN, false);
    stroke(tree, parent, viewport, [stop - side, stop + side], pk::WARN, false);
}

fn arrow(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, from: Vec2, to: Vec2, color: [f32; 4], dashed: bool) {
    let Some(axis) = (to - from).try_normalize() else { return };
    let base = to - axis * from.distance(to).min(7.0);
    stroke(tree, parent, viewport, [from, base], color, dashed);
    for side in [-3.0, -1.5, 0.0, 1.5, 3.0] { stroke(tree, parent, viewport, [base + axis.perp() * side, to], color, false); }
}

fn stroke(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, points: [Vec2; 2], color: [f32; 4], dashed: bool) {
    crate::rect_tool_layout::named_stroke_segment(tree, parent, viewport, points, color, 1.5, dashed, STROKE);
}

fn caption(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, id: &str, text: &str, pos: Vec2, color: [f32; 4], background: [f32; 4]) {
    let height = 16.0;
    let width = (crate::kit::measure(text, 11.0, FontKind::SansSemibold) + 12.0).min(viewport.width);
    let x = pos.x.clamp(0.0, viewport.width - width);
    let y = pos.y.clamp(0.0, (viewport.height - height).max(0.0));
    let label = crate::kit::text(tree, id, text, 11.0, color, FontKind::SansSemibold, Some(width));
    tree.set_style(label, UiStyle { absolute_pos: Some([x, y]), height: Some(height), overlay: true, clip_children: true,
        fill_color: background, corner_radius: 3.0, text_align: TextAlign::Center, ..tree.get(label).unwrap().style });
    tree.add_child(parent, label);
}

fn scene_rect(tree: &me_ui::UiTree, [x, y]: [f32; 2]) -> Option<me_ui::UiRect> {
    if crate::controls_ctx::hover_name(tree, x, y) != "scene_view" { return None; }
    crate::workspace::find_rect(tree, "scene_view")
}

pub(crate) fn scene_point(tree: &me_ui::UiTree, point: [f32; 2]) -> Option<[f32; 2]> {
    let rect = scene_rect(tree, point)?;
    Some([point[0] - rect.x, point[1] - rect.y])
}

pub(crate) fn scene_press(state: &mut EditorState, app: &mut App, tree: &me_ui::UiTree, point: [f32; 2], button: winit::event::MouseButton) -> bool {
    use winit::event::MouseButton;
    let Some(pick) = nav::active_pick(state, &app.world) else { state.canvas_nav.pick = None; return false };
    let Some(rect) = scene_rect(tree, point) else { return false };
    if button == MouseButton::Right { state.canvas_nav.pick = None; return true; }
    if button != MouseButton::Left { return false; }
    let frame = crate::rect_tool::viewport_frame(app, rect, state);
    if let Some(target) = crate::rect_tool::pick_in_frame(&app.world, state, &frame, point, |target| nav::validate(app, pick.owner, pick.direction.picker, target).is_ok()) {
        nav::complete_pick(state, app, pick, target);
    }
    true
}

use super::{
    grid_mode, project_grid_id,
    rows::{self, Cursor},
    selection,
};
use crate::{
    state::{EditorState, FocusPanel, OpenMenu},
    theme_ext::pk,
};
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::collections::HashSet;
use winit::event::{ElementState, MouseButton};

const THRESHOLD: f32 = 4.0;
const VISIBLE_ROWS: &str = "ProjectGrid::visible_rows";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Replace,
    Add,
    Toggle,
}

pub(super) struct Marquee {
    generation: u64,
    grid_name: String,
    start: [f32; 2],
    grid: UiRect,
    clip: UiRect,
    scroll: f32,
    start_offset: f32,
    offset: f32,
    layer_origin: [f32; 2],
    layer_width: f32,
    cursor: [f32; 2],
    expansion: u64,
    two_column: bool,
    zoom: f32,
    mode: Mode,
    preview: Option<Preview>,
}

struct Preview {
    rect: UiRect,
    items: HashSet<Cursor>,
    last: Option<Cursor>,
}

fn intersect(a: UiRect, b: UiRect) -> Option<UiRect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let width = (a.x + a.width).min(b.x + b.width) - x;
    let height = (a.y + a.height).min(b.y + b.height) - y;
    (width > 0.0 && height > 0.0).then_some(UiRect {
        x,
        y,
        width,
        height,
    })
}

fn grid_at(tree: &UiTree, [x, y]: [f32; 2], name: &str) -> Option<(UiNodeId, UiRect, UiRect)> {
    let mut node = tree.hit_test(x, y)?;
    while tree.get(node)?.name != name {
        node = tree.get(node)?.parent?;
    }
    let rect = tree.get(node)?.computed_rect;
    let mut clip = rect;
    let mut ancestor = tree.get(node)?.parent;
    while let Some(id) = ancestor {
        let node = tree.get(id)?;
        if node.style.clip_children {
            clip = intersect(clip, node.computed_rect)?;
        }
        ancestor = node.parent;
    }
    clip.contains(x, y).then_some((node, rect, clip))
}

fn available(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::None
        && state.submenu_id.is_none()
        && !crate::modal_windows::blocks_workspace(state)
        && !state.game_capture_owned()
        && state.code.debugger.paused.is_none()
}

fn matches_view(gesture: &Marquee, state: &EditorState, generation: u64) -> bool {
    state.focus_panel == FocusPanel::Project
        && available(state)
        && gesture.generation == generation
        && gesture.scroll == state.project_scroll
        && gesture.zoom == state.project_zoom
        && gesture.two_column == state.project_two_column
}

pub(crate) fn begin(
    tree: &UiTree,
    state: &mut EditorState,
    start: [f32; 2],
    ctrl: bool,
    shift: bool,
) -> bool {
    if !available(state) {
        return false;
    }
    let grid_name = project_grid_id(state);
    let Some((node, grid, clip)) = grid_at(tree, start, &grid_name) else {
        return false;
    };
    if !grid_mode(state, grid.width) {
        return false;
    }
    let Some(layer) = tree.get(node).and_then(|grid| {
        grid.children
            .iter()
            .filter_map(|&id| tree.get(id))
            .find(|n| n.name == VISIBLE_ROWS)
    }) else {
        return false;
    };
    let Some((offset, first_top, expansion)) = rows::marquee_view(state) else {
        return false;
    };
    let layer = layer.computed_rect;
    let mode = if shift {
        Mode::Add
    } else if ctrl {
        Mode::Toggle
    } else {
        Mode::Replace
    };
    let generation = state.project_display_revision.generation(state);
    state.focus_panel = FocusPanel::Project;
    *state.project_selection.marquee.borrow_mut() = Some(Marquee {
        generation,
        grid_name,
        start,
        grid,
        clip,
        scroll: state.project_scroll,
        start_offset: offset,
        offset,
        layer_origin: [layer.x, layer.y - first_top + offset],
        layer_width: layer.width,
        cursor: start,
        expansion,
        two_column: state.project_two_column,
        zoom: state.project_zoom,
        mode,
        preview: None,
    });
    true
}

pub(crate) fn active(state: &EditorState) -> bool {
    state.project_selection.marquee.borrow().is_some()
}

pub(crate) fn cancel(state: &EditorState) -> bool {
    state
        .project_selection
        .marquee
        .borrow_mut()
        .take()
        .is_some()
}

// The layout only creates visible rows, so this never walks the asset index or offscreen rows.
fn visible_items(
    tree: &UiTree,
    grid: UiNodeId,
    state: &EditorState,
    rect: UiRect,
) -> (HashSet<Cursor>, Option<Cursor>) {
    let mut items = HashSet::new();
    let mut last = None;
    let Some(rows) = tree.get(grid).and_then(|grid| {
        grid.children
            .iter()
            .filter_map(|id| tree.get(*id))
            .find(|row| row.name == VISIBLE_ROWS)
    }) else {
        return (items, last);
    };
    for (index, &row) in rows.children.iter().enumerate() {
        let Some(node) = tree.get(row) else { continue };
        let cells = if node.name.starts_with("ProjectGrid::row_") {
            &node.children[..]
        } else {
            std::slice::from_ref(&row)
        };
        for (column, &cell) in cells.iter().enumerate() {
            let Some(node) = tree.get(cell) else { continue };
            let Some(region) = intersect(rect, node.computed_rect) else {
                continue;
            };
            let [x, y] = [
                region.x + region.width * 0.5,
                region.y + region.height * 0.5,
            ];
            let mut hit = tree.hit_test(x, y);
            while let Some(id) = hit {
                if id == cell {
                    break;
                }
                hit = tree.get(id).and_then(|node| node.parent);
            }
            if hit.is_none() {
                continue;
            }
            if let Some(cursor) = rows::marquee_cursor(state, index, column) {
                last = Some(cursor.clone());
                items.insert(cursor);
            }
        }
    }
    (items, last)
}

impl Marquee {
    fn validate(&self, tree: &UiTree, state: &EditorState) -> Option<UiNodeId> {
        let generation = state.project_display_revision.generation(state);
        let (grid_id, grid, clip) = grid_at(tree, self.start, &self.grid_name)?;
        let (offset, _, expansion) = rows::marquee_view(state)?;
        (matches_view(self, state, generation)
            && grid == self.grid
            && clip == self.clip
            && offset == self.offset
            && expansion == self.expansion)
            .then_some(grid_id)
    }

    /// The pointer is clamped to the viewport, but the original corner travels with the rows.
    fn area(&self) -> UiRect {
        let [sx, sy] = self.start;
        let sy = sy + (self.start_offset - self.offset);
        let x = self.cursor[0].clamp(self.clip.x, self.clip.x + self.clip.width);
        let y = self.cursor[1].clamp(self.clip.y, self.clip.y + self.clip.height);
        UiRect {
            x: sx.min(x),
            y: sy.min(y),
            width: (sx - x).abs(),
            height: (sy - y).abs(),
        }
    }

    fn projected(&self, state: &EditorState, rect: UiRect) -> (HashSet<Cursor>, Option<Cursor>) {
        let area = UiRect {
            x: rect.x - self.layer_origin[0],
            y: rect.y - self.layer_origin[1] + self.offset,
            ..rect
        };
        rows::marquee_items(state, area, self.layer_width)
    }

    fn finish(mut self, state: &mut EditorState, app: &mut me_app::App) {
        let Some(mut preview) = self.preview.take() else {
            return;
        };
        // Visible hits were just tested against the real UI. Only the strip between
        // the original corner and the current viewport needs the virtual row index.
        let area = self.area();
        let bottom = self.clip.y + self.clip.height;
        let below = area.y + area.height > bottom;
        if below || area.y < self.clip.y {
            let hidden = if below {
                UiRect {
                    y: bottom,
                    height: area.y + area.height - bottom,
                    ..area
                }
            } else {
                UiRect {
                    height: self.clip.y - area.y,
                    ..area
                }
            };
            let (items, last) = self.projected(state, hidden);
            preview.items.extend(items);
            if below || preview.last.is_none() {
                preview.last = last.or(preview.last);
            }
        }
        selection::commit_marquee(state, preview.items, preview.last, self.mode);
        selection::preview_single(state, app);
    }
}

pub(crate) fn motion(tree: Option<&UiTree>, state: &EditorState, cursor: [f32; 2]) -> bool {
    let mut slot = state.project_selection.marquee.borrow_mut();
    let Some(gesture) = slot.as_mut() else {
        return false;
    };
    let Some((tree, grid)) =
        tree.and_then(|tree| gesture.validate(tree, state).map(|id| (tree, id)))
    else {
        *slot = None;
        return true;
    };
    let [sx, sy] = gesture.start;
    let [x, y] = cursor;
    if !x.is_finite() || !y.is_finite() {
        *slot = None;
        return true;
    }
    gesture.cursor = cursor;
    if gesture.preview.is_none() && (sx - x).hypot(sy - y) < THRESHOLD {
        return true;
    }
    // Keep the capture armed when the drag temporarily collapses to a line.
    let rect = intersect(gesture.area(), gesture.clip).unwrap_or_default();
    let (items, last) = visible_items(tree, grid, state, rect);
    gesture.preview = Some(Preview { rect, items, last });
    true
}

/// Called exactly once per redraw, before layout. A held pointer need not generate motion.
pub(crate) fn advance(tree: Option<&UiTree>, state: &mut EditorState, dt: f32) {
    let drag = state.project_selection.marquee.borrow_mut().take();
    let Some(mut gesture) = drag else { return };
    if tree
        .and_then(|tree| gesture.validate(tree, state))
        .is_none()
    {
        return;
    }
    let [x, y] = gesture.cursor;
    let clip = gesture.clip;
    if gesture.preview.is_some()
        && x >= clip.x
        && x <= clip.x + clip.width
        && dt.is_finite()
        && dt > 0.0
    {
        let edge = (clip.height * 0.25).min(32.0);
        let top = (clip.y + edge - y).max(0.0);
        let bottom = (y - (clip.y + clip.height - edge)).max(0.0);
        let speed = ((bottom - top) / edge).clamp(-1.0, 1.0);
        let step = speed * (dt.min(0.05) * 720.0).min(clip.height * 0.5);
        let next = (gesture.offset + step).clamp(0.0, state.scroll_max.get()[2]);
        if next != gesture.offset {
            rows::marquee_scroll(state, next);
            gesture.scroll = state.project_scroll;
            gesture.offset = state.project_scroll;
            let rect = intersect(gesture.area(), clip).unwrap_or_default();
            let (items, last) = gesture.projected(state, rect);
            gesture.preview = Some(Preview { rect, items, last });
        }
    }
    *state.project_selection.marquee.borrow_mut() = Some(gesture);
}

pub(crate) fn pointer(
    tree: &UiTree,
    state: &mut EditorState,
    app: &mut me_app::App,
    cursor: [f32; 2],
    button: MouseButton,
    event: ElementState,
) -> bool {
    if !active(state) {
        return false;
    }
    if button == MouseButton::Left && event == ElementState::Released {
        motion(Some(tree), state, cursor);
        let drag = state.project_selection.marquee.borrow_mut().take();
        if let Some(drag) = drag {
            drag.finish(state, app);
        }
    } else if button == MouseButton::Right && event.is_pressed() {
        cancel(state);
    }
    true
}

pub(super) fn highlighted(
    state: &EditorState,
    cursor: &Cursor,
    generation: Option<u64>,
    prior: bool,
) -> bool {
    let marquee = state.project_selection.marquee.borrow();
    let Some(gesture) = marquee
        .as_ref()
        .filter(|drag| generation.is_some_and(|g| matches_view(drag, state, g)))
    else {
        return prior;
    };
    let Some(preview) = &gesture.preview else {
        return prior;
    };
    let hit = preview.items.contains(cursor);
    match gesture.mode {
        Mode::Replace => hit,
        Mode::Add => prior || hit,
        Mode::Toggle => prior ^ hit,
    }
}

pub(super) fn draw(tree: &mut UiTree, state: &EditorState, grid: UiNodeId) {
    let marquee = state.project_selection.marquee.borrow();
    let Some(gesture) = &*marquee else { return };
    let Some(preview) = &gesture.preview else {
        return;
    };
    let generation = state.project_display_revision.generation(state);
    let rect = preview.rect;
    if !matches_view(gesture, state, generation) || rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let overlay = tree.spawn(
        "ProjectGrid::marquee",
        WidgetKind::Panel,
        UiStyle {
            width: Some(rect.width),
            height: Some(rect.height),
            absolute_pos: Some([rect.x - gesture.grid.x, rect.y - gesture.grid.y]),
            fill_color: pk::SEL,
            border_color: pk::SEL_BORDER,
            border_width: 1.0,
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(grid, overlay);
}

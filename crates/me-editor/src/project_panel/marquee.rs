use super::{grid_mode, project_grid_id, rows::Cursor, selection};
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
        && state.script_debug.paused.is_none()
}

fn matches_view(gesture: &Marquee, state: &EditorState, generation: u64) -> bool {
    state.focus_panel == FocusPanel::Project
        && available(state)
        && gesture.generation == generation
        && gesture.scroll == state.project_scroll
        && gesture.zoom == state.project_zoom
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
    if !grid_mode(state, grid.width)
        || !tree.get(node).is_some_and(|grid| {
            grid.children
                .iter()
                .any(|id| tree.get(*id).is_some_and(|row| row.name == VISIBLE_ROWS))
        })
    {
        return false;
    }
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
    for &row in &rows.children {
        let Some(node) = tree.get(row) else { continue };
        let cells = if node.name.starts_with("ProjectGrid::row_") {
            &node.children[..]
        } else {
            std::slice::from_ref(&row)
        };
        for &cell in cells {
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
            let cursor = if let Some(index) = node
                .name
                .strip_prefix("ProjItem_")
                .and_then(|s| s.parse().ok())
            {
                state
                    .project_item(index)
                    .map(|asset| Cursor::Asset(asset.path))
            } else {
                state
                    .project_slice_at(&node.name)
                    .map(|(path, key)| Cursor::Slice {
                        path: path.to_owned(),
                        key,
                    })
            };
            if let Some(cursor) = cursor {
                last = Some(cursor.clone());
                items.insert(cursor);
            }
        }
    }
    (items, last)
}

pub(crate) fn motion(tree: Option<&UiTree>, state: &EditorState, cursor: [f32; 2]) -> bool {
    let mut slot = state.project_selection.marquee.borrow_mut();
    let Some(gesture) = slot.as_mut() else {
        return false;
    };
    let generation = state.project_display_revision.generation(state);
    let Some((tree, (grid_id, grid, clip))) = tree
        .and_then(|tree| grid_at(tree, gesture.start, &gesture.grid_name).map(|info| (tree, info)))
    else {
        *slot = None;
        return true;
    };
    if !matches_view(gesture, state, generation) || grid != gesture.grid || clip != gesture.clip {
        *slot = None;
        return true;
    }
    let [sx, sy] = gesture.start;
    let [x, y] = cursor;
    if gesture.preview.is_none() && (sx - x).hypot(sy - y) < THRESHOLD {
        return true;
    }
    let rect = UiRect {
        x: sx.min(x),
        y: sy.min(y),
        width: (sx - x).abs(),
        height: (sy - y).abs(),
    };
    // Keep the capture armed when the drag temporarily collapses to a line.
    let rect = intersect(rect, clip).unwrap_or_default();
    let (items, last) = visible_items(tree, grid_id, state, rect);
    gesture.preview = Some(Preview { rect, items, last });
    true
}

pub(crate) fn pointer(
    tree: &UiTree,
    state: &mut EditorState,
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
        if let Some(Marquee {
            mode,
            preview: Some(preview),
            ..
        }) = drag
        {
            selection::commit_marquee(state, preview.items, preview.last, mode);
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

//! Project's inner divider uses a preferred pixel width, independent of the surrounding dock tree.
use super::*;
use me_ui::UiRect;
use std::{fs, io::{self, Read, Write}, path::Path};

pub(crate) const ID: &str = "ProjectColumnDivider";
pub(super) const GRIP: f32 = 7.0;
pub(super) const MIN_ASSETS: f32 = 212.0;
const MIN_TREE: f32 = 124.0;
pub(super) const MIN_WIDTH: f32 = MIN_TREE + MIN_ASSETS + GRIP;
const DEFAULT_WIDTH: f32 = 196.0;
const PREF: &str = "Library/EditorLayouts/project-tree-width";
const VIEW: &str = "Library/EditorLayouts/project-view";

fn pin_preferences(root: &Path, create: bool) -> io::Result<[fs::File; 3]> {
    let base = me_project::pin_plain_directory(root)?;
    let pin = |path: &Path| {
        if create && let Err(error) = fs::create_dir(path) && error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error);
        }
        me_project::pin_plain_directory(path)
    };
    let library = pin(&root.join("Library"))?;
    let layouts = pin(&root.join("Library/EditorLayouts"))?;
    Ok([base, library, layouts])
}

fn read_preference(root: &Path, name: &str) -> Option<String> {
    let _pins = pin_preferences(root, false).ok()?;
    let mut data = String::new();
    let file = me_project::open_plain_file(&root.join(name), false, false).ok()?;
    file.take(65).read_to_string(&mut data).ok()?;
    (data.len() <= 64).then_some(data)
}

// Preserve the original plain text format. Never truncate a shared file or
// follow a link in a project's Library when a drag ends.
fn save_preference(root: &Path, name: &str, data: &str) -> io::Result<()> {
    let _pins = pin_preferences(root, true)?;
    let path = root.join(name);
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file() || me_project::cache_paths::is_reparse_or_symlink(&meta) =>
            return Err(io::Error::other("Invalid Project preference file")),
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let stage = me_project::StagingDir::new(&root.join("Library/EditorLayouts")).map_err(io::Error::other)?;
    let next = stage.path().join("preference");
    fs::File::create_new(&next)?.write_all(data.as_bytes())?;
    fs::rename(next, path)
}

pub(crate) fn load_view(root: &Path) -> (bool, f32) {
    let Some(data) = read_preference(root, VIEW) else { return (true, 72.0); };
    let Some((columns, zoom)) = data.trim().split_once(' ') else { return (true, 72.0); };
    let Ok(zoom) = zoom.parse::<u8>().map(f32::from) else { return (true, 72.0); };
    if !matches!(columns, "1" | "2") || zoom != ZOOM_MIN && !(LIST_MODE_ZOOM..=ZOOM_MAX).contains(&zoom) {
        return (true, 72.0);
    }
    (columns == "2", zoom)
}

pub(crate) fn save_view(state: &mut EditorState) {
    state.project_split.wheel_changed = false;
    let data = format!("{} {:.0}", if state.project_two_column { 2 } else { 1 }, state.project_zoom);
    if let Err(error) = save_preference(&state.project_root, VIEW, &data) {
        state.log("WARN", format!("Could not save the Project view: {error}"));
    }
}

pub(crate) fn zoom_wheel(tree: &UiTree, state: &mut EditorState, [x, y]: [f32; 2], scroll: f32) -> bool {
    if !scroll.is_finite() || scroll == 0.0 || state.project_split.dragging()
        || crate::controls_ctx::region_at(tree, x, y, &["ProjectMain"]).is_none()
        || crate::controls_ctx::find_named_rect(tree, "Slider_ProjZoom").is_none() { return false; }
    let old = state.project_zoom;
    let next = old + scroll.signum() * (scroll.abs() * 8.0).clamp(1.0, 40.0);
    state.project_zoom = if old < LIST_MODE_ZOOM && scroll > 0.0 { next.max(LIST_MODE_ZOOM) }
        else if next < LIST_MODE_ZOOM { ZOOM_MIN } else { next.round().min(ZOOM_MAX) };
    state.project_split.wheel_changed |= state.project_zoom != old;
    true
}

pub(crate) fn finish_wheel(state: &mut EditorState) {
    if state.project_split.wheel_changed { save_view(state); }
}

pub(crate) struct ColumnSplit {
    preferred: f32,
    wheel_changed: bool,
    drag: Option<Resize>,
}

struct Resize {
    start: f32,
    width_at_press: f32,
    panel_width: f32,
    before: f32,
    reset_on_click: bool,
    moved: bool,
}

fn bounded(width: f32, panel: f32) -> f32 {
    width.round().clamp(MIN_TREE, (panel - MIN_ASSETS - GRIP).max(MIN_TREE))
}

impl ColumnSplit {
    pub(crate) fn load(root: &Path) -> Self {
        let preferred = read_preference(root, PREF)
            .and_then(|v| v.trim().parse::<u16>().ok())
            .map(f32::from).filter(|w| *w >= MIN_TREE).unwrap_or(DEFAULT_WIDTH);
        Self { preferred, drag: None, wheel_changed: false }
    }

    pub(super) fn width(&self, panel: f32) -> f32 {
        bounded(self.preferred, panel)
    }

    pub(crate) fn dragging(&self) -> bool { self.drag.is_some() }

    pub(crate) fn begin(&mut self, x: f32, panel: UiRect, double: bool) {
        self.drag = Some(Resize {
            start: x, width_at_press: self.width(panel.width), panel_width: panel.width,
            before: self.preferred, reset_on_click: double, moved: false,
        });
    }

    pub(crate) fn motion(&mut self, x: f32) -> bool {
        let Some(drag) = &mut self.drag else { return false };
        let delta = x - drag.start;
        drag.moved |= delta.abs() >= 2.0;
        if drag.moved {
            self.preferred = bounded(drag.width_at_press + delta, drag.panel_width);
        }
        true
    }

    pub(crate) fn cancel(&mut self) {
        if let Some(drag) = self.drag.take() { self.preferred = drag.before; }
    }
}

pub(crate) fn finish(state: &mut EditorState, x: f32) {
    let split = &mut state.project_split;
    split.motion(x);
    let Some(drag) = split.drag.take() else { return };
    if drag.moved { state.last_click = None; }
    else if drag.reset_on_click { split.preferred = DEFAULT_WIDTH; }
    if split.preferred == drag.before { return; }
    // Persist on mouse-up only. A temporarily narrow dock must never overwrite the preference.
    let width = split.preferred as u16;
    if let Err(error) = save_preference(&state.project_root, PREF, &width.to_string()) {
        state.log("WARN", format!("Could not remember the Project column width: {error}"));
    }
}

pub(super) fn divider(tree: &mut UiTree, state: &EditorState, height: f32) -> UiNodeId {
    let hot = state.hovered == ID || state.project_split.dragging();
    let grip = tree.spawn(ID, WidgetKind::Panel, UiStyle {
        width: Some(GRIP), height: Some(height), flex_shrink: 0.0, align_items: Some(Align::Center),
        justify: Some(Align::Center), fill_color: if hot { pk::PRESSED } else { pk::SIDE }, ..Default::default()
    });
    tree.get_mut(grip).unwrap().accessible_label = Some("Resize Project folders. Double-click to reset.".into());
    let rule = tree.spawn("ProjectColumnDivider::line", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([3.0, 0.0]), width: Some(1.0), height: Some(height),
        fill_color: if hot { pk::IC_CANVAS } else { pk::LINE }, hit_test_transparent: true, ..Default::default()
    });
    let handle = tree.spawn("ProjectColumnDivider::grip", WidgetKind::Panel, UiStyle {
        width: Some(3.0), height: Some(28.0_f32.min(height)), corner_radius: 1.5,
        fill_color: if hot { pk::IC_CANVAS } else { pk::INPUT_BORDER }, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(grip, rule);
    tree.add_child(grip, handle);
    grip
}

#[cfg(test)]
mod tests;

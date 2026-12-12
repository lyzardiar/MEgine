use crate::{
    kit,
    state::{EditorState, FocusPanel, FocusedInput},
    theme_ext::pk,
};
use me_app::App;
use me_ui::{UiNodeId, UiTree, WidgetKind, icons::lucide as ic};
use std::path::{Path, PathBuf};
use winit::keyboard::KeyCode;

const LIMIT: usize = 64;
pub(super) const BUTTON_WIDTH: f32 = 24.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Back,
    Forward,
    Up,
    Crumb(usize),
}

impl Action {
    fn id(self) -> &'static str {
        match self {
            Self::Back => "ProjectPathBack",
            Self::Forward => "ProjectPathForward",
            Self::Up => "ProjectPathUp",
            Self::Crumb(_) => unreachable!(),
        }
    }

    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "ProjectPathBack" => Self::Back,
            "ProjectPathForward" => Self::Forward,
            "ProjectPathUp" => Self::Up,
            _ => Self::Crumb(name.strip_prefix("Crumb_")?.parse().ok()?),
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Mount {
    project: PathBuf,
    assets: PathBuf,
}

impl Mount {
    fn current(state: &EditorState) -> Self {
        Self {
            project: state.project_root.clone(),
            assets: state.assets_root.clone(),
        }
    }

    fn matches(&self, state: &EditorState) -> bool {
        self.project == state.project_root && self.assets == state.assets_root
    }
}

#[derive(Default)]
pub(crate) struct History {
    mount: Option<Mount>,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
}

fn push(stack: &mut Vec<PathBuf>, path: PathBuf) {
    if stack.last() == Some(&path) {
        return;
    }
    if stack.len() == LIMIT {
        stack.remove(0);
    }
    stack.push(path);
}

pub(crate) fn record(state: &mut EditorState, next: &Path) {
    if state
        .project_path_history
        .mount
        .as_ref()
        .is_none_or(|mount| !mount.matches(state))
    {
        state.project_path_history = History {
            mount: Some(Mount::current(state)),
            ..Default::default()
        };
    }
    if state.current_dir != next && catalog_contains(state, next) {
        if catalog_contains(state, &state.current_dir) {
            push(
                &mut state.project_path_history.back,
                state.current_dir.clone(),
            );
        }
        state.project_path_history.forward.clear();
    }
}

fn catalog_contains(state: &EditorState, dir: &Path) -> bool {
    dir == state.assets_root
        || (dir.starts_with(&state.assets_root) && state.asset_children.contains_key(dir))
}

fn stack(state: &EditorState, action: Action) -> &[PathBuf] {
    let history = &state.project_path_history;
    if history
        .mount
        .as_ref()
        .is_none_or(|mount| !mount.matches(state))
    {
        return &[];
    }
    match action {
        Action::Back => &history.back,
        Action::Forward => &history.forward,
        _ => &[],
    }
}

fn ancestor(state: &EditorState, action: Action) -> Option<PathBuf> {
    let wanted = match action {
        Action::Up => state.current_dir.parent()?.to_owned(),
        Action::Crumb(count) => {
            let path = state.current_dir.strip_prefix(&state.assets_root).ok()?;
            if count >= path.components().count() {
                return None;
            }
            state
                .assets_root
                .join(path.components().take(count).collect::<PathBuf>())
        }
        _ => return None,
    };
    catalog_contains(state, &wanted).then_some(wanted)
}

pub(super) fn identity(state: &EditorState, dir: &Path) -> Option<me_project::DirectoryFileId> {
    let remaining = dir.strip_prefix(&state.assets_root).ok()?;
    let mut path = state.assets_root.clone();
    let mut pins = vec![me_project::pin_plain_directory(&path).ok()?];
    for part in remaining.components() {
        let std::path::Component::Normal(part) = part else {
            return None;
        };
        path.push(part);
        pins.push(me_project::pin_plain_directory(&path).ok()?);
    }
    me_project::directory_file_id(&path).ok()
}

#[derive(Clone)]
pub(super) struct Request {
    mount: Mount,
    from: PathBuf,
    to: PathBuf,
    identity: me_project::DirectoryFileId,
    action: Action,
}

impl Request {
    fn new(state: &EditorState, action: Action) -> Option<Self> {
        let (to, identity) = match action {
            Action::Back | Action::Forward => stack(state, action)
                .iter()
                .rev()
                .filter(|path| *path != &state.current_dir && catalog_contains(state, path))
                .find_map(|path| identity(state, path).map(|identity| (path.clone(), identity)))?,
            Action::Up | Action::Crumb(_) => {
                let path = ancestor(state, action)?;
                let identity = identity(state, &path)?;
                (path, identity)
            }
        };
        Some(Self {
            mount: Mount::current(state),
            from: state.current_dir.clone(),
            to,
            identity,
            action,
        })
    }

    pub(super) fn available(&self, state: &EditorState) -> bool {
        self.mount.matches(state)
            && self.from == state.current_dir
            && catalog_contains(state, &self.to)
            && match self.action {
                Action::Back | Action::Forward => stack(state, self.action).contains(&self.to),
                _ => true,
            }
            && identity(state, &self.to) == Some(self.identity)
    }

    pub(super) fn enter(self, state: &mut EditorState) {
        let history = &mut state.project_path_history;
        let source = match self.action {
            Action::Back => Some((&mut history.back, &mut history.forward)),
            Action::Forward => Some((&mut history.forward, &mut history.back)),
            _ => None,
        };
        if let Some((from, to)) = source {
            let Some(index) = from.iter().rposition(|path| path == &self.to) else {
                return;
            };
            from.truncate(index);
            push(to, self.from);
            state.enter_project_folder(self.to);
        } else {
            state.open_folder(self.to);
        }
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(action) = Action::parse(name) else {
        return false;
    };
    navigate(state, app, action);
    true
}

fn navigate(state: &mut EditorState, app: &mut App, action: Action) {
    if state.active_modal == crate::state::ActiveModal::None
        && let Some(request) = Request::new(state, action)
    {
        super::hit::Context::navigate(request).open(state, app);
    }
}

pub(crate) fn shortcut(state: &mut EditorState, app: &mut App, key: KeyCode) -> bool {
    if !matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets)
        || !matches!(
            state.focused_input,
            FocusedInput::None | FocusedInput::ProjectSearch
        )
        || state.active_modal != crate::state::ActiveModal::None
        || state.open_menu != crate::state::OpenMenu::None
    {
        return false;
    }
    let action = match key {
        KeyCode::ArrowLeft => Action::Back,
        KeyCode::ArrowRight => Action::Forward,
        KeyCode::ArrowUp => Action::Up,
        _ => return false,
    };
    if state.focused_input == FocusedInput::ProjectSearch {
        crate::keyboard::finish_text_focus(state, app);
    }
    navigate(state, app, action);
    true
}

pub(super) fn attach_buttons(tree: &mut UiTree, state: &EditorState, bar: UiNodeId) {
    for (action, glyph, label) in [
        (Action::Back, ic::ARROW_LEFT, "Back (Alt+Left)"),
        (Action::Forward, ic::ARROW_RIGHT, "Forward (Alt+Right)"),
        (Action::Up, ic::CHEVRON_UP, "Parent folder (Alt+Up)"),
    ] {
        let enabled = match action {
            Action::Back | Action::Forward => stack(state, action)
                .iter()
                .any(|dir| dir != &state.current_dir && catalog_contains(state, dir)),
            _ => ancestor(state, action).is_some(),
        };
        let node = kit::icon_btn(
            tree,
            state,
            action.id(),
            glyph,
            BUTTON_WIDTH,
            14.0,
            false,
            if enabled { pk::TEXT } else { pk::DIM },
        );
        let widget = tree.get_mut(node).unwrap();
        widget.accessible_label = Some(label.into());
        if !enabled {
            widget.kind = WidgetKind::Panel;
            widget.style.hit_test_transparent = true;
        }
        tree.add_child(bar, node);
    }
}

#[cfg(test)]
mod tests;

use super::{EditorLayout, EditorState, GameAspect, audio, layout_file};
use crate::game_input::{game_viewport_metrics, resolution};
use me_app::App;
use me_ui::{DockNode, DockWorkspace};
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

pub(crate) mod profiles;

const FILE: &str = "Library/EditorLayouts/custom.ron";
const MAX_BYTES: u64 = 1024 * 1024;
const VERSION: u32 = 1;

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct CustomLayout {
    version: u32,
    pub(super) dock: DockWorkspace,
    #[serde(default)]
    pub(super) game: Option<GamePreview>,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct GamePreview {
    aspect: GameAspect,
    last_custom: Option<[u32; 2]>,
    stats: bool,
    gizmos: bool,
    mute: bool,
    maximize_on_play: bool,
}

impl GamePreview {
    fn capture(state: &EditorState) -> Self {
        Self {
            aspect: state.game_aspect,
            last_custom: state.game_resolution.last_custom(),
            stats: state.game_show_stats,
            gizmos: state.game_show_gizmos,
            mute: state.game_mute_audio,
            maximize_on_play: state.game_maximize_on_play,
        }.validate_resolution(u32::MAX)
    }

    fn validate_resolution(mut self, texture_limit: u32) -> Self {
        if let GameAspect::Fixed(size) = self.aspect && resolution::validate(size, texture_limit).is_err() {
            self.aspect = GameAspect::Free;
        }
        self.last_custom = self.last_custom.filter(|size| resolution::validate(*size, texture_limit).is_ok());
        self
    }

    pub(super) fn install(self, state: &mut EditorState) {
        let value = self.validate_resolution(u32::MAX);
        state.game_aspect = value.aspect;
        state.game_resolution = resolution::Draft::from_saved_custom(value.last_custom);
        state.game_show_stats = value.stats;
        state.game_show_gizmos = value.gizmos;
        state.game_mute_audio = value.mute;
        state.game_maximize_on_play = value.maximize_on_play;
    }
}

fn has_finite_geometry(dock: &DockWorkspace) -> bool {
    fn node_valid(node: &DockNode) -> bool {
        match node {
            DockNode::Tabs { .. } => true,
            DockNode::Split { ratio, first, second, .. } => ratio.is_finite() && node_valid(first) && node_valid(second),
        }
    }
    // Duplicate IDs would acquire the same native swapchain twice in one frame.
    let mut ids = std::collections::HashSet::new();
    node_valid(&dock.main) && dock.floating.iter().all(|window| {
        ids.insert(window.window_id) && window.position.into_iter().all(f32::is_finite)
            && window.size.into_iter().all(|side| side.is_finite() && side > 0.0)
            && node_valid(&window.root)
    })
}

fn duplicate_viewport(dock: &DockWorkspace) -> Option<&'static str> {
    fn visit(node: &DockNode, seen: &mut [bool; 2]) -> Option<&'static str> {
        match node {
            DockNode::Tabs { tabs, .. } => {
                for tab in tabs {
                    let (index, title) = match tab.id.as_str() {
                        "scene_view" => (0, "Scene"),
                        "game_view" => (1, "Game"),
                        _ => continue,
                    };
                    if std::mem::replace(&mut seen[index], true) {
                        return Some(title);
                    }
                }
                None
            }
            DockNode::Split { first, second, .. } => {
                visit(first, seen).or_else(|| visit(second, seen))
            }
        }
    }

    // The maximized tab references a panel already in the dock.
    let mut seen = [false; 2];
    visit(&dock.main, &mut seen)
        .or_else(|| dock.floating.iter().find_map(|window| visit(&window.root, &mut seen)))
}

pub(super) fn load(root: &Path) -> io::Result<CustomLayout> {
    let data = layout_file::read(root, FILE, MAX_BYTES)?;
    let value = match ron::from_str::<CustomLayout>(&data) {
        Ok(value) => value,
        Err(current_error) => {
            // Versionless files contained a bare workspace.
            let dock = ron::from_str::<DockWorkspace>(&data)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, current_error))?;
            CustomLayout { version: VERSION, dock, game: None }
        }
    };
    validate(&value)?;
    Ok(value)
}

fn validate(value: &CustomLayout) -> io::Result<()> {
    if value.version != VERSION || !has_finite_geometry(&value.dock) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Unsupported or invalid custom layout"));
    }
    if let Some(title) = duplicate_viewport(&value.dock) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("Duplicate {title} viewport")));
    }
    Ok(())
}

impl EditorState {
    fn capture_layout(&self) -> io::Result<CustomLayout> {
        let mut dock = self.dock.clone();
        if let Some(prior) = &self.play_restore.pre_play_maximized { dock.maximized = prior.clone(); }
        if !has_finite_geometry(&dock) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid docking geometry"));
        }
        if let Some(title) = duplicate_viewport(&dock) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("duplicate {title} viewport")));
        }
        Ok(CustomLayout { version: VERSION, dock, game: Some(GamePreview::capture(self)) })
    }

    pub fn save_custom_layout(&mut self) {
        let result = self.capture_layout()
            .and_then(|value| ron::ser::to_string_pretty(&value, ron::ser::PrettyConfig::default()).map_err(io::Error::other))
            .and_then(|text| {
                if text.len() as u64 > MAX_BYTES {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "Layout file is too large"));
                }
                layout_file::write(&self.project_root, FILE, &text)
            });
        match result {
            Ok(()) => {
                self.layout = EditorLayout::Custom;
                self.log("INFO", "Saved custom layout and Game preview settings");
            }
            Err(error) => self.log("ERR", format!("Save layout failed: {error}")),
        }
    }

    pub(crate) fn restore_custom_layout(&mut self, app: &mut App) {
        let saved = match load(&self.project_root) {
            Ok(value) => value,
            Err(error) => {
                self.status_message = if error.kind() == io::ErrorKind::NotFound { "No custom layout has been saved.".into() }
                    else { format!("Could not load custom layout: {error}") };
                return;
            }
        };
        self.install_layout(app, saved);
        self.log("INFO", "Loaded saved custom layout");
    }

    fn install_layout(&mut self, app: &mut App, saved: CustomLayout) {
        if self.game_capture_owned() {
            self.release_game_input();
            self.flush_game_pointer(app);
        }
        self.dock = saved.dock;
        self.layout = EditorLayout::Custom;
        if self.play_restore.pre_play_maximized.is_some() {
            self.play_restore.pre_play_maximized = Some(self.dock.maximized.clone());
        }
        if let Some(preview) = saved.game {
            preview.install(self);
            self.sync_game_layout(app);
        }
    }

    /// Initialize the preview resources after the audio host and, when available, GPU limits are set.
    pub(crate) fn sync_game_layout(&mut self, app: &mut App) {
        let limit = game_viewport_metrics(&app.world).texture_limit;
        if let GameAspect::Fixed(size) = self.game_aspect && resolution::validate(size, limit).is_err() {
            self.game_aspect = GameAspect::Free;
            self.log("WARN", "Saved Game resolution is unavailable on this device. Using Free Aspect.");
        }
        self.game_resolution.filter_saved_custom(limit);
        resolution::sync(&mut app.world, self.game_aspect);
        audio::lifecycle(app, audio::Lifecycle::GameMute(self.game_mute_audio));
    }
}

#[cfg(test)]
mod tests;

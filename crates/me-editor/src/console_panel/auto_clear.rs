use crate::state::{EditorState, layout_file};
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

const FILE: &str = "Library/EditorLayouts/console.ron";

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Preferences {
    pub(crate) play: bool,
    pub(crate) build: bool,
    pub(crate) reload: bool,
}

impl Preferences {
    pub(crate) fn load(root: &Path) -> Self {
        layout_file::read(root, FILE, 256)
            .ok()
            .and_then(|text| ron::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn save(self, root: &Path) -> io::Result<()> {
        let text = ron::to_string(&self).map_err(io::Error::other)?;
        layout_file::write(root, FILE, &text)
    }
}

pub(crate) const PLAY: &str = "ConsoleClearOnPlayBtn";
pub(crate) const BUILD: &str = "ConsoleClearOnBuildBtn";
pub(crate) const RELOAD: &str = "ConsoleClearOnReloadBtn";
pub(crate) const RELOAD_LABEL: &str = "Clear on Compile/Reload";
pub(crate) const RELOAD_SCOPE: &str = "Play mode script changes";

pub(crate) fn toggle(state: &mut EditorState, command: &str) {
    let mut prefs = Preferences {
        play: state.console_clear_on_play,
        build: state.console_clear_on_build,
        reload: state.console_clear_on_reload,
    };
    match command {
        PLAY => prefs.play = !prefs.play,
        BUILD => prefs.build = !prefs.build,
        RELOAD => prefs.reload = !prefs.reload,
        _ => return,
    }
    state.console_clear_on_play = prefs.play;
    state.console_clear_on_build = prefs.build;
    state.console_clear_on_reload = prefs.reload;
    if let Err(error) = prefs.save(&state.project_root) {
        state.log("WARN", format!("Console settings are active for this session only: {error}"));
    }
}

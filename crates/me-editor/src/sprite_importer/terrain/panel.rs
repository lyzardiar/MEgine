use super::{App, EditorState, Panel, Path, Settings, blocked, candidate, execute, running};
use crate::{inspector_2d::{action, picker}, menu_engine::{MenuEntry, item}, sprite_authoring_ui as ui, state::OpenMenu, theme_ext::pk};
use me_ui::{UiNodeId, UiTree};

const GRID: &[u32] = &[8, 16, 32, 64, 96, 128];
const SIZE: &[u32] = &[4, 8, 16, 24, 32, 48, 64, 96, 128, 256, 512];
const HEIGHT: &[u32] = &[0, 1, 2, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128];
const PINES: &[u32] = &[0, 12, 24, 48, 96, 128, 256, 512];

fn values(id: &str) -> Option<&'static [u32]> {
    Some(match id {
        "TerrainWidth" | "TerrainDepth" => SIZE,
        "TerrainHeight" => HEIGHT,
        "TerrainGrid" => GRID,
        "TerrainPines" => PINES,
        _ => return None,
    })
}

fn caption(id: &str, v: u32) -> String {
    match id {
        "TerrainGrid" => format!("{v} × {v}"),
        "TerrainPines" if v == 0 => "None".into(),
        "TerrainPines" => v.to_string(),
        _ => format!("{v} m"),
    }
}

pub(crate) fn entries(id: &str) -> Option<Vec<MenuEntry>> {
    Some(values(id)?.iter().enumerate().map(|(i, &v)| item(format!("SpriteImportPick_{id}_{i}"), None, caption(id, v), "")).collect())
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, body: UiNodeId, path: &Path) {
    if !candidate(state, path) { return; }
    let panel = state.tools.terrain.as_ref().filter(|p| !p.closed && p.path == path);
    crate::insp_widgets::section_fold(tree, state, body, "TerrainToggle", "Terrain from heightmap", panel.is_some());
    let Some(panel) = panel else { return };
    let s = panel.settings;
    if panel.job.is_some() {
        ui::message(tree, body, "TerrainProgress", &format!("Preparing {} × {} terrain…", s.cells, s.cells), pk::TEXT);
        return;
    }
    for (id, label, value) in [
        ("TerrainWidth", "Width", s.size[0] as u32), ("TerrainDepth", "Depth", s.size[1] as u32),
        ("TerrainHeight", "Peak height", s.height as u32), ("TerrainGrid", "Grid cells", s.cells), ("TerrainPines", "Pine limit", s.trees),
    ] { picker(tree, state, body, id, label, &caption(id, value)); }
    if s.trees != 0 {
        let row = ui::property_row(tree, body, "TerrainSeedRow", "Tree seed");
        action(tree, state, row, "TerrainSeed", &format!("{}   ·   Next seed", s.seed));
    }
    let reason = blocked(state, path);
    if let Some(message) = reason.or(panel.error.as_deref()) { ui::error(tree, body, "TerrainIssue", message); }
    if let Some(ready) = &panel.ready {
        let stats = format!("{} ground triangles  ·  {} pines", 2 * s.cells * s.cells, ready.trees);
        ui::message(tree, body, "TerrainStats", &stats, pk::TEXT);
        let info = format!("Create {} and place at the Scene pivot. Undo keeps the GLB.", ready.output.file_name().unwrap_or_default().to_string_lossy());
        ui::message(tree, body, "TerrainOutput", &info, pk::MUTED);
        ui::action_enabled(tree, state, body, "TerrainPlace", "Create and place terrain", reason.is_none());
    } else {
        ui::message(tree, body, "TerrainHint", "White is high. Only the ground has collision.", pk::MUTED);
        ui::action_enabled(tree, state, body, "TerrainPrepare", "Prepare terrain", reason.is_none());
    }
}

fn change(settings: &mut Settings, id: &str, index: usize) {
    let Some(&v) = values(id).and_then(|options| options.get(index)) else { return };
    match id {
        "TerrainWidth" => settings.size[0] = v as f32,
        "TerrainDepth" => settings.size[1] = v as f32,
        "TerrainHeight" => settings.height = v as f32,
        "TerrainGrid" => settings.cells = v,
        "TerrainPines" => settings.trees = v,
        _ => {}
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App, path: &Path) -> bool {
    if !name.starts_with("Terrain") && !name.starts_with("SpriteImportPick_Terrain") { return false; }
    if !candidate(state, path) || state.native_sprite_preview.enabled && state.native_sprite_preview.ready(state, path).is_none() { return true; }
    if name == "TerrainToggle" {
        if running(state) {
            if let Some(panel) = &mut state.tools.terrain { panel.closed = true; }
        } else if state.tools.terrain.as_ref().is_some_and(|p| p.path == path && !p.closed) {
            state.tools.terrain = None;
        } else {
            state.tools.terrain = Some(Box::new(Panel { path: path.into(), settings: Settings::default(), job: None, ready: None, error: None, closed: false }));
        }
        return true;
    }
    let Some(panel) = state.tools.terrain.as_mut().filter(|p| !p.closed && p.path == path && p.job.is_none()) else { return true };
    if values(name).is_some() {
        state.canvas_picker = Some(name.into());
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if matches!(name, "TerrainPrepare" | "TerrainPlace") {
        let place = name == "TerrainPlace";
        if place != panel.ready.is_some() { return true; }
        let mut panel = state.tools.terrain.take().unwrap();
        panel.error = None;
        if let Err(error) = execute(state, app, &mut panel, place) {
            state.log("WARN", &error);
            panel.error = Some(error);
            panel.ready = None;
        } else if place { return true; }
        state.tools.terrain = Some(panel);
        return true;
    }
    let before = panel.settings;
    if name == "TerrainSeed" && panel.settings.trees != 0 {
        panel.settings.seed = panel.settings.seed.wrapping_add(1);
    } else if let Some((id, index)) = name.strip_prefix("SpriteImportPick_").and_then(|s| s.rsplit_once('_'))
        && let Ok(index) = index.parse::<usize>() {
        change(&mut panel.settings, id, index);
    }
    if panel.settings != before {
        panel.ready = None;
        panel.error = None;
    }
    true
}

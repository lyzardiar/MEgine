use super::{App, EditorState, Panel, Path, Request, Settings, blocked, candidate, execute, running};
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
        "TerrainRadius" => &[1, 2, 4, 8, 16, 32],
        "TerrainStrength" => &[1, 5, 10, 25, 50, 100],
        _ => return None,
    })
}

pub(super) fn caption(id: &str, v: u32) -> String {
    match id {
        "TerrainGrid" => format!("{v} × {v}"),
        "TerrainPines" if v == 0 => "None".into(),
        "TerrainPines" => v.to_string(),
        "TerrainRadius" if v == 1 => "1 vertex".into(),
        "TerrainRadius" => format!("{v} cells"),
        "TerrainStrength" => format!("{v}%"),
        _ => format!("{v} m"),
    }
}

pub(crate) fn entries(id: &str) -> Option<Vec<MenuEntry>> {
    Some(values(id)?.iter().enumerate().map(|(i, &v)| item(format!("SpriteImportPick_{id}_{i}"), None, caption(id, v), "")).collect())
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, body: UiNodeId, path: &Path) {
    if !candidate(state, path) { return; }
    let panel = state.tools.terrain.as_ref().filter(|p| !p.closed && !p.folded && p.path == path);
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
    ] {
        if id == "TerrainGrid" && panel.draft.is_some() {
            ui::message(tree, body, "TerrainFixedGrid", &format!("Grid {value} × {value} · Discard edits to change resolution."), pk::MUTED);
        } else { picker(tree, state, body, id, label, &caption(id, value)); }
    }
    if s.trees != 0 {
        let row = ui::property_row(tree, body, "TerrainSeedRow", "Tree seed");
        action(tree, state, row, "TerrainSeed", &format!("{}   ·   Next seed", s.seed));
    }
    let reason = blocked(state, path);
    if let Some(message) = reason.or(panel.error.as_deref()) { ui::error(tree, body, "TerrainIssue", message); }
    if let Some(draft) = &panel.draft {
        draft.build(tree, state, body, s.height, reason.is_none());
    } else {
        ui::action_enabled(tree, state, body, "TerrainEdit", "Edit heights", reason.is_none());
    }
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

fn change(panel: &mut Panel, id: &str, index: usize) {
    let Some(&v) = values(id).and_then(|options| options.get(index)) else { return };
    let settings = &mut panel.settings;
    match id {
        "TerrainWidth" => settings.size[0] = v as f32,
        "TerrainDepth" => settings.size[1] = v as f32,
        "TerrainHeight" => settings.height = v as f32,
        "TerrainGrid" if panel.draft.is_none() => settings.cells = v,
        "TerrainPines" => settings.trees = v,
        "TerrainRadius" => if let Some(draft) = &mut panel.draft { draft.radius = v; },
        "TerrainStrength" => if let Some(draft) = &mut panel.draft { draft.strength = v; },
        _ => {}
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App, path: &Path) -> bool {
    if !name.starts_with("Terrain") && !name.starts_with("SpriteImportPick_Terrain") { return false; }
    if !candidate(state, path) || state.native_sprite_preview.enabled && state.native_sprite_preview.ready(state, path).is_none() { return true; }
    if name == "TerrainToggle" {
        if let Some(panel) = state.tools.terrain.as_mut().filter(|p| p.path == path && !p.closed && p.draft.is_some()) {
            panel.folded = !panel.folded;
        } else if running(state) {
            if let Some(panel) = &mut state.tools.terrain { panel.closed = true; }
        } else if state.tools.terrain.as_ref().is_some_and(|p| p.path == path && !p.closed) {
            state.tools.terrain = None;
        } else {
            state.tools.terrain = Some(Box::new(Panel { path: path.into(), settings: Settings::default(), job: None, draft: None, ready: None, error: None, folded: false, closed: false }));
        }
        return true;
    }
    let can_edit = blocked(state, path).is_none();
    let Some(panel) = state.tools.terrain.as_mut().filter(|p| !p.closed && !p.folded && p.path == path && p.job.is_none()) else { return true };
    if name == "TerrainGrid" && panel.draft.is_some() { return true; }
    if values(name).is_some() {
        state.canvas_picker = Some(name.into());
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    let request = match name {
        "TerrainEdit" if panel.draft.is_none() => Some(Request::Edit),
        "TerrainPrepare" if panel.ready.is_none() => Some(Request::Prepare),
        "TerrainPlace" if panel.ready.is_some() => Some(Request::Place),
        _ => None,
    };
    if let Some(request) = request {
        let mut panel = state.tools.terrain.take().unwrap();
        panel.error = None;
        if let Err(error) = execute(state, app, &mut panel, request) {
            state.log("WARN", &error);
            panel.error = Some(error);
            panel.ready = None;
        } else if request == Request::Place { return true; }
        state.tools.terrain = Some(panel);
        return true;
    }
    let before = panel.settings;
    let mut edited = false;
    if name == "TerrainSeed" && panel.settings.trees != 0 {
        panel.settings.seed = panel.settings.seed.wrapping_add(1);
    } else if let Some((id, index)) = name.strip_prefix("SpriteImportPick_").and_then(|s| s.rsplit_once('_'))
        && let Ok(index) = index.parse::<usize>() {
        change(panel, id, index);
    } else if name == "TerrainDiscard" {
        edited = panel.draft.take().is_some();
    } else if can_edit && let Some(draft) = &mut panel.draft {
        edited = draft.command(name, panel.settings.height);
    }
    if edited || panel.settings != before {
        panel.ready = None;
        panel.error = None;
    }
    true
}

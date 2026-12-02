//! Drive the fixture through the same Editor Game route used by the viewport.

use super::Result;
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_ecs::Entity;
use me_scene::SceneName;
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasRuntime, canvas_replay::{CanvasEvent, parse_event_script}};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, path::Path};

#[derive(Deserialize)]
struct CanvasAcceptance { frames: Vec<Frame> }

#[derive(Deserialize)]
struct Frame { input: String, checks: Vec<Checkpoint> }

#[derive(Deserialize)]
struct Checkpoint { id: String, clicks: Vec<(String, u32)>, rects: Vec<(String, [f32; 4])> }

pub(super) fn replay(app: &mut App, state: &mut EditorState, [width, height]: [u32; 2], fixture: &Path) -> Result<Vec<Value>> {
    let source = fs::read_to_string(fixture)?;
    let script: CanvasAcceptance = ron::from_str(&source)?;
    let [width, height] = [width as f32, height as f32];
    let slot = UiRect { x: 0.0, y: 0.0, width, height };
    let mut tree = UiTree::new();
    let root = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
        UiStyle { width: Some(width), height: Some(height), corner_radius: 0.0, ..Default::default() });
    tree.set_root(root);
    tree.compute_layout(width, height);
    state.game_window_focus(app, true);
    state.focus_panel = FocusPanel::Game;
    state.sync_game_slot(app, slot);
    let names = app.world.query::<(Entity, &SceneName)>().iter(&app.world).map(|(entity, name)| (entity, name.0.clone())).collect::<Vec<_>>();
    let entity = |label: &str| {
        let mut matches = names.iter().filter(|(_, name)| name == label);
        match (matches.next(), matches.next()) {
            (Some((entity, _)), None) => Ok(*entity),
            _ => Err(format!("expected exactly one fixture entity named {label}")),
        }
    };
    let mut observed = Vec::new();
    for frame in script.frames {
        for event in parse_event_script(&frame.input, fixture)?.into_iter().flatten() {
            let CanvasEvent::Pointer(action, Some(position)) = event else { return Err("expected a fixture pointer action".into()); };
            if !state.game_pointer(&tree, position, action) { return Err("Game did not capture the fixture pointer".into()); }
            state.flush_game_pointer(app);
        }
        let runtime = app.world.resource::<CanvasRuntime>();
        for check in frame.checks {
            let mut clicks = Vec::new();
            let mut rects = Vec::new();
            for (name, expected) in check.clicks {
                let got = runtime.click_count(entity(&name)?);
                if expected != got { return Err(format!("{} {name} click count {got}, expected {expected}", check.id).into()); }
                clicks.push((name, got));
            }
            for (name, expected) in check.rects {
                let rect = runtime.frame().node(entity(&name)?).ok_or("missing Canvas layout node")?.target_rect;
                let got = [rect.x, rect.y, rect.width, rect.height];
                if got != expected { return Err(format!("{} {name} rect {got:?}, expected {expected:?}", check.id).into()); }
                rects.push((name, got));
            }
            observed.push(json!({ "id": check.id, "clicks": clicks, "rects": rects }));
        }
    }
    Ok(observed)
}

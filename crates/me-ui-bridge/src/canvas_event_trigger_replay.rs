//! Shared EventTrigger acceptance input and trace interchange. Truth lives in the QA fixtures.

use crate::{CanvasEventTriggerRoute, CanvasEventTriggerTraceRow, CanvasRuntime, PointerAction};
use me_ecs::{Entity, Resource, SceneRecordId, World};
use me_platform::{KeyCode, Modifiers};
use me_scene::{RectMask2D, SceneActive, SceneName};
use me_script::{ScriptComponents, ScriptSlot};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, io::{BufWriter, Write}, path::{Path, PathBuf}};

pub const SIZE: [u32; 2] = [320, 180];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replay {
    pub case: String,
    #[serde(default)]
    pub start_in_play: bool,
    pub steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case", tag = "action")]
pub enum Step {
    Play,
    Sync,
    Move { position: [f32; 2] },
    Down { position: [f32; 2] },
    Up { position: [f32; 2] },
    Key { key: KeyCode, down: bool, #[serde(default)] shift: bool },
    Focused { focused: bool },
    Pause,
    Freeze,
    Resume,
    Step,
    Stop,
    ReleaseCapture,
    Select { entity: String },
    Layout { edits: Vec<LayoutEdit> },
    AttachReplacementSlot { target_id: u64, missing_slot_id: u32, same_asset_as_slot_id: u32 },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case", tag = "edit")]
pub enum LayoutEdit {
    Active { entity: String, active: bool },
    Despawn { entity: String },
    MaskLeft { entity: String, padding: f32 },
}

impl Replay {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|err| format!("read EventTrigger replay {}: {err}", path.display()))?;
        let replay: Self = serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
            .map_err(|err| format!("parse EventTrigger replay {}: {err}", path.display()))?;
        if replay.case.trim().is_empty() || replay.steps.is_empty() { return Err("EventTrigger replay requires a case and at least one step".into()); }
        Ok(replay)
    }
}

impl Step {
    pub fn pointer(&self) -> Option<(PointerAction, [f32; 2])> {
        use me_platform::MouseButton::Left;
        match *self {
            Self::Move { position } => Some((PointerAction::Move, position)),
            Self::Down { position } => Some((PointerAction::Press(Left), position)),
            Self::Up { position } => Some((PointerAction::Release(Left), position)),
            _ => None,
        }
    }

    pub fn key(&self) -> Option<(KeyCode, bool, Modifiers)> {
        match *self {
            Self::Key { key, down, shift } => Some((key, down, Modifiers { shift, ..Default::default() })),
            _ => None,
        }
    }
}

pub fn entity(world: &mut World, name: &str) -> Result<Entity, String> {
    let mut query = world.query::<(Entity, &SceneName)>();
    let mut matches = query.iter(world).filter(|(_, label)| label.0 == name);
    let entity = matches.next().map(|(entity, _)| entity).ok_or_else(|| format!("missing fixture entity {name:?}"))?;
    if matches.next().is_some() { return Err(format!("ambiguous fixture entity {name:?}")); }
    Ok(entity)
}

pub fn edit_layout(world: &mut World, edits: &[LayoutEdit]) -> Result<(), String> {
    for edit in edits {
        match edit {
            LayoutEdit::Active { entity: name, active } => {
                let target = entity(world, name)?;
                world.entity_mut(target).insert(SceneActive(*active));
            }
            LayoutEdit::Despawn { entity: name } => {
                let target = entity(world, name)?;
                world.despawn(target);
            }
            LayoutEdit::MaskLeft { entity: name, padding } => {
                let target = entity(world, name)?;
                world.get_mut::<RectMask2D>(target).ok_or_else(|| format!("missing RectMask2D on {name:?}"))?.padding[0] = *padding;
            }
        }
    }
    Ok(())
}

pub fn attach_replacement_slot(world: &mut World, target_id: u64, missing_slot_id: u32, same_asset_as_slot_id: u32) -> Result<(), String> {
    let target = world.query::<(Entity, &SceneRecordId)>().iter(world).find(|(_, id)| id.0 == target_id)
        .map(|(entity, _)| entity).ok_or_else(|| format!("missing fixture target #{target_id}"))?;
    let mut scripts = world.get_mut::<ScriptComponents>(target).ok_or_else(|| format!("no script slots on fixture target #{target_id}"))?;
    if missing_slot_id == 0 || scripts.slots.iter().any(|slot| slot.slot_id == missing_slot_id)
        || scripts.next_slot_id.max(ScriptComponents::inferred_next_slot_id(&scripts.slots)) <= missing_slot_id {
        return Err(format!("slot #{missing_slot_id} must be retired on fixture target #{target_id}"));
    }
    let source = scripts.slots.iter().find(|slot| slot.slot_id == same_asset_as_slot_id && !slot.script_path.is_empty())
        .ok_or_else(|| format!("no script asset in slot #{same_asset_as_slot_id} on fixture target #{target_id}"))?;
    let slot = ScriptSlot { script_guid: source.script_guid, script_path: source.script_path.clone(), ..Default::default() };
    scripts.add_slot(slot).ok_or_else(|| format!("script slot IDs exhausted on fixture target #{target_id}"))?;
    Ok(())
}

#[derive(Resource)]
pub struct Trace {
    case: String,
    step: usize,
    routes: Vec<CanvasEventTriggerRoute>,
    host: Vec<Value>,
    events: Vec<CanvasEventTriggerTraceRow>,
}

impl Trace {
    pub fn install(world: &mut World, case: String) {
        world.insert_resource(Self { case, step: 0, routes: Vec::new(), host: Vec::new(), events: Vec::new() });
    }

    pub fn begin(world: &mut World, step: usize) {
        world.resource_scope(|world, mut trace: me_ecs::Mut<Self>| {
            trace.step = step;
            world.resource_mut::<CanvasRuntime>().canvas_event_trigger_trace_step(&trace.case, step);
        });
    }

    pub fn finish_step(world: &mut World, state: Value) {
        world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
            let focused = runtime.focused_entity().and_then(|entity| label(world, entity));
            let capture = runtime.pointer_capture(crate::MOUSE_POINTER_ID).and_then(|capture| label(world, capture.entity));
            let diagnostics: Vec<_> = runtime.take_canvas_event_trigger_diagnostics().into_iter().map(|diagnostic|
                json!({"source": label(world, diagnostic.source), "kind": format!("{:?}", diagnostic.kind), "row": diagnostic.row, "reason": diagnostic.reason})).collect();
            let trace = world.resource::<Self>();
            let row = json!({"case": trace.case, "step": trace.step, "focused": focused, "capture": capture, "diagnostics": diagnostics, "state": state});
            let mut trace = world.resource_mut::<Self>();
            trace.host.push(row);
            trace.events.extend(runtime.take_canvas_event_trigger_trace());
            trace.routes.extend(runtime.take_canvas_event_trigger_routes());
        });
    }

    pub fn paths(path: &Path) -> Result<[PathBuf; 3], String> {
        if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl")) {
            return Err("EventTrigger report requires a .jsonl path".into());
        }
        Ok([path.to_owned(), path.with_extension("route.jsonl"), path.with_extension("host.jsonl")])
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        let [events, routes, host] = Self::paths(path)?;
        if let Some(parent) = events.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|err| format!("create EventTrigger report directory {}: {err}", parent.display()))?;
        }
        write_rows(&events, &self.events)?;
        write_rows(&routes, &self.routes)?;
        write_rows(&host, &self.host)
    }
}

fn label(world: &World, target: Entity) -> Option<&str> { world.get::<SceneName>(target).map(|name| name.0.as_str()) }

fn write_rows(path: &Path, rows: &[impl Serialize]) -> Result<(), String> {
    let write = || -> Result<(), Box<dyn std::error::Error>> {
        let mut out = BufWriter::new(fs::File::create(path)?);
        for row in rows {
            serde_json::to_writer(&mut out, row)?;
            out.write_all(b"\n")?;
        }
        out.flush()?;
        Ok(())
    };
    write().map_err(|err| format!("write EventTrigger report {}: {err}", path.display()))
}

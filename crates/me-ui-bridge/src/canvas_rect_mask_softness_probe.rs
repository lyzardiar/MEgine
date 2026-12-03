//! Shared fixture input and production-frame evidence for the native Canvas hosts.

mod observe;
mod fixtures;

use crate::{CanvasRuntime, canvas_replay::{CanvasEvent, parse_event_script}, canvas_text_overflow_report::TextOverflowEventTrace};
use me_ecs::{Entity, World};
use me_scene::{RectMask2D, SceneName, UiButton};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, path::Path};

pub use observe::read_stencil;
pub use fixtures::FixturePack;

#[derive(Deserialize)]
#[serde(rename = "RectMaskSoftnessProbe", deny_unknown_fields)]
pub struct Probe {
    pub child: String,
    pub under: Option<String>,
    pub template: Option<String>,
    pub scroll: Option<String>,
    pub archive_mask: Option<String>,
    pub frames: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    #[serde(default)]
    input: String,
    pub softness: Option<(String, [u32; 2])>,
    #[serde(default)]
    samples: Vec<[u32; 2]>,
    #[serde(default)]
    template_samples: Vec<[u32; 2]>,
    #[serde(default)]
    sample_nodes: Vec<([u32; 2], String)>,
    #[serde(skip)]
    replay: Vec<CanvasEvent>,
    #[serde(skip)]
    pub initial: bool,
}

impl Probe {
    pub fn load(path: &Path) -> Result<Self, String> {
        let source = std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}", path.display()))?;
        Self::parse(&source, path)
    }

    pub fn parse(source: &str, path: &Path) -> Result<Self, String> {
        let source = source.trim_start_matches('\u{feff}').trim_start();
        let probe: Self = ron::from_str(source).map_err(|err| format!("parse RectMaskSoftnessProbe {}: {err}", path.display()))?;
        probe.validate().map_err(|err| format!("{}: {err}", path.display()))?;
        Ok(probe)
    }

    fn validate(&self) -> Result<(), String> {
        if self.frames.is_empty() { return Err("fixture has no replay frames".into()); }
        let mut ids = HashSet::new();
        for step in &self.frames {
            if !valid_id(&step.id) || !ids.insert(&step.id) { return Err(format!("invalid or duplicate replay frame ID {:?}", step.id)); }
            let points: HashSet<_> = step.samples.iter().collect();
            if points.len() != step.samples.len() || step.template_samples.iter().any(|point| !points.contains(point)) {
                return Err(format!("frame {} has duplicate samples or unlisted template points", step.id));
            }
            let overrides: HashSet<_> = step.sample_nodes.iter().map(|(point, _)| point).collect();
            if overrides.len() != step.sample_nodes.len() || overrides.iter().any(|point| !points.contains(*point)) {
                return Err(format!("frame {} has duplicate or unlisted sample node overrides", step.id));
            }
            if !step.template_samples.is_empty() && self.template.is_none() { return Err(format!("frame {} requires a template entity", step.id)); }
        }
        Ok(())
    }

    pub fn resolve(&self, world: &World, scene: &Path) -> Result<Replay, String> {
        let child = named(world, &self.child)?;
        let under = if self.frames.first().is_some_and(|step| step.initial) && self.under.is_none() {
            find_named(world, "Underlay")?
        } else { self.under.as_deref().map(|name| named(world, name)).transpose()? };
        if under.is_some_and(|entity| world.get::<UiButton>(entity).is_none()) { return Err("replay underlay requires UiButton".into()); }
        let template = self.template.as_deref().map(|name| named(world, name)).transpose()?;
        let scroll = self.scroll.as_deref().map(|name| named(world, name)).transpose()?;
        let archive = self.archive_mask.as_deref().map(|name| {
            let mask = named(world, name)?;
            let authored = world.get::<RectMask2D>(mask).ok_or("archive mask requires RectMask2D")?;
            let format = match scene.extension().and_then(|ext| ext.to_str()) {
                Some("ron") => "ron",
                Some("bin") => "binary",
                _ => return Err("archive replay requires an .mscene.ron or .mscene.bin scene".into()),
            };
            Ok::<_, String>(json!({"format": format, "authored_softness": authored.softness}))
        }).transpose()?;
        Ok(Replay { child, under, template, scroll, archive, events: Vec::new(), cancels: 0, wheels: 0, last_pointer: None })
    }
}

impl Step {
    pub fn input(&mut self, script: &Path) -> Result<Vec<CanvasEvent>, String> {
        let events = if self.input.is_empty() { std::mem::take(&mut self.replay) }
            else { parse_event_script(&self.input, script)?.into_iter().flatten().collect() };
        if events.iter().any(|event| !matches!(event, CanvasEvent::Pointer(..) | CanvasEvent::Wheel { .. })) {
            return Err(format!("frame {} supports pointer and wheel input", self.id));
        }
        Ok(events)
    }
}

pub fn valid_id(id: &str) -> bool { !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')) }

fn named(world: &World, name: &str) -> Result<Entity, String> {
    find_named(world, name)?.ok_or_else(|| format!("fixture entity {name:?} is missing"))
}

fn find_named(world: &World, name: &str) -> Result<Option<Entity>, String> {
    let Some(mut query) = world.try_query::<(Entity, &SceneName)>() else { return Ok(None); };
    let mut matches = query.iter(world).filter(|(_, label)| label.0 == name);
    let entity = matches.next().map(|(entity, _)| entity);
    if matches.next().is_some() { return Err(format!("fixture entity {name:?} is ambiguous")); }
    Ok(entity)
}

pub struct Replay {
    child: Entity,
    under: Option<Entity>,
    pub template: Option<Entity>,
    scroll: Option<Entity>,
    archive: Option<Value>,
    events: Vec<Value>,
    cancels: usize,
    wheels: usize,
    last_pointer: Option<Value>,
}

impl Replay {
    pub fn apply(&mut self, world: &mut World, step: &Step) -> Result<(), String> {
        let Some((name, softness)) = &step.softness else { return Ok(()); };
        let entity = named(world, name)?;
        let mut mask = world.get_mut::<RectMask2D>(entity).ok_or_else(|| format!("{name:?} requires RectMask2D"))?;
        let previous_softness = std::mem::replace(&mut mask.softness, *softness);
        self.events.push(json!({"kind": "edit", "xy": self.last_pointer, "target": "mask", "previous_softness": previous_softness, "softness": mask.softness}));
        Ok(())
    }

    pub fn observe_input(&mut self, world: &mut World, expected: usize) -> Result<Vec<Value>, String> {
        let trace = TextOverflowEventTrace::take(world);
        let name = |entity| world.get::<SceneName>(entity).map(|name| name.0.as_str());
        let child = name(self.child);
        let under = self.under.and_then(name);
        let scroll = self.scroll.and_then(name);
        let mut routed = 0;
        for event in &trace {
            let action = event["action"].as_str().ok_or("Canvas observation has no action")?;
            if !event["cancel_reason"].is_null() || !event["link_cancel"].is_null() || action == "Cancel" {
                self.cancels += 1;
            }
            if event["queued"] == true { continue; }
            routed += 1;
            let xy = event["target_px"].clone();
            if action == "Wheel" {
                self.wheels += 1;
                let target = scroll.filter(|name| event["scroll_entity"]["name"].as_str() == Some(*name)).map(|_| "scroll");
                self.events.push(json!({"kind": "wheel", "xy": xy, "target": target, "delta": event["delta"]}));
                continue;
            }
            self.last_pointer = Some(xy.clone());
            let kind = match action {
                "Press(Left)" => "press", "Release(Left)" => "release", "Move" => "move",
                _ => return Err(format!("unexpected routed Canvas action {action}")),
            };
            let hit = event["button_click"]["entity"]["name"].as_str().or(event["hit"]["name"].as_str());
            let target = if hit.is_some() && hit == child { Some("child") }
                else if hit.is_some() && hit == under { Some("under") }
                else { None };
            self.events.push(json!({"kind": kind, "xy": xy, "target": target}));
        }
        if routed != expected { return Err(format!("Canvas routed {routed} of {expected} replay inputs")); }
        Ok(trace)
    }

    fn counts(&self, runtime: &CanvasRuntime) -> Value {
        json!({"child_clicks": runtime.click_count(self.child), "under_clicks": self.under.map_or(0, |id| runtime.click_count(id)),
            "cancels": self.cancels, "wheels": self.wheels})
    }
}

pub fn write_json(path: &Path, document: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(document).map_err(|err| err.to_string())?;
    std::fs::write(path, bytes).map_err(|err| format!("write {}: {err}", path.display()))
}

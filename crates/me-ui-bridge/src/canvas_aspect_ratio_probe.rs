//! Shared headless scripting and frame reports for the AspectRatioFitter fixtures.
//!
//! Load once, apply each frame's edits before replaying its inputs, and sample
//! after the host has finished the frame it will capture.

mod edits;
mod sample;

pub use edits::AspectRatioProbeEdit;
pub use sample::{AspectRatioProbeIssue, AspectRatioProbeReport, ProbeHit, ProbeNode, ProbeNodeId, ProbePointSample, ProbeScroll, ProbeScrollState};

use crate::canvas_replay::{CanvasEvent, parse_event_script};
use bevy_ecs::prelude::{Entity, World};
use me_scene::SceneName;
use serde::Deserialize;
use std::{collections::{HashMap, HashSet}, path::Path};

pub struct AspectRatioProbe {
    pub frames: Vec<AspectRatioProbeFrame>,
}

pub struct AspectRatioProbeFrame {
    pub id: String,
    pub before: Vec<AspectRatioProbeEdit>,
    /// Already parsed in replay order. The host can take the events before sampling.
    pub input: Vec<CanvasEvent>,
    pub nodes: Vec<String>,
    pub points: Vec<AspectRatioProbePoint>,
    pub scroll: Vec<String>,
    /// Request an offscreen capture of this frame from the host.
    pub capture: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AspectRatioProbePoint {
    pub id: String,
    /// Top-left-origin physical render-target pixels, independent of the host slot.
    pub target: [f32; 2],
}

#[derive(Deserialize)]
#[serde(rename = "AspectRatioProbe", deny_unknown_fields)]
struct Script {
    frames: Vec<ScriptFrame>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScriptFrame {
    id: String,
    #[serde(default)]
    before: Vec<AspectRatioProbeEdit>,
    #[serde(default)]
    input: String,
    #[serde(default)]
    nodes: Vec<String>,
    #[serde(default)]
    points: Vec<AspectRatioProbePoint>,
    #[serde(default)]
    scroll: Vec<String>,
    #[serde(default)]
    capture: bool,
}

impl AspectRatioProbe {
    pub fn load(path: &Path) -> Result<Self, String> {
        let source = std::fs::read_to_string(path).map_err(|err| format!("read AspectRatioProbe {}: {err}", path.display()))?;
        Self::parse(&source, path)
    }

    /// The input string uses the standard Canvas event list. All its events
    /// are dispatched in order in this one probe frame.
    pub fn parse(source: &str, path: &Path) -> Result<Self, String> {
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        let script: Script = ron::from_str(source).map_err(|err| format!("parse AspectRatioProbe {}: {err}", path.display()))?;
        let mut ids = HashSet::new();
        let mut frames = Vec::with_capacity(script.frames.len());
        for ScriptFrame { id, before, input, nodes, points, scroll, capture } in script.frames {
            let context = || format!("AspectRatioProbe {} frame {id:?}", path.display());
            if id.trim().is_empty() { return Err(format!("{} requires a nonempty ID", context())); }
            if !ids.insert(id.clone()) { return Err(format!("{} has a duplicate frame ID", context())); }
            let mut point_ids = HashSet::new();
            for point in &points {
                if point.id.trim().is_empty() || !point_ids.insert(&point.id) || !point.target.into_iter().all(f32::is_finite) {
                    return Err(format!("{} invalid or duplicate point {:?}", context(), point.id));
                }
            }
            let input = if input.is_empty() { Vec::new() } else {
                parse_event_script(&input, path).map_err(|err| format!("{} input: {err}", context()))?.into_iter().flatten().collect()
            };
            frames.push(AspectRatioProbeFrame { id, before, input, nodes, points, scroll, capture });
        }
        Ok(Self { frames })
    }
}

struct FixtureNames<'a>(HashMap<&'a str, Option<Entity>>);

impl<'a> FixtureNames<'a> {
    fn new(world: &'a World) -> Self {
        let mut names = HashMap::new();
        if let Some(mut query) = world.try_query::<(Entity, &SceneName)>() {
            for (entity, name) in query.iter(world).filter(|(_, name)| !name.0.trim().is_empty()) {
                names.entry(name.0.as_str()).and_modify(|slot| *slot = None).or_insert(Some(entity));
            }
        }
        Self(names)
    }

    fn resolve(&self, name: &str) -> Result<Entity, String> {
        match self.0.get(name) {
            Some(Some(entity)) => Ok(*entity),
            Some(None) => Err(format!("ambiguous fixture node {name:?}")),
            None => Err(format!("unknown fixture node {name:?}")),
        }
    }
}

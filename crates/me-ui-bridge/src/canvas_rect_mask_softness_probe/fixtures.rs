//! Bind the authored softness-fixtures manifest to production event groups.

use super::{Probe, Step, valid_id};
use crate::canvas_replay::CanvasEvent;
use serde::Deserialize;
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};

#[derive(Deserialize)]
pub struct FixturePack {
    schema_version: u32,
    pub cases: Vec<FixtureCase>,
}

#[derive(Deserialize)]
pub struct FixtureCase {
    pub id: String,
    pub scene: PathBuf,
    pub replay: PathBuf,
    pub viewport: [u32; 2],
    frames: Vec<FixtureFrame>,
    pixel_sets: HashMap<String, Vec<Pixel>>,
    template_comparison: Option<EntityRef>,
    clips: Vec<Clip>,
    archive: Option<serde::de::IgnoredAny>,
    legacy_ron: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct FixtureFrame {
    frame: usize,
    replay_index: Option<usize>,
    pixel_set: String,
    scroll: Option<EntityRef>,
    softness_edit: Option<(String, [u32; 2])>,
}

#[derive(Deserialize)]
struct EntityRef { entity: String }

#[derive(Deserialize)]
struct Clip { entity: String }

#[derive(Deserialize)]
struct Pixel {
    xy: [u32; 2],
    template: Option<TemplatePixel>,
}

#[derive(Deserialize)]
struct TemplatePixel {
    #[serde(default)]
    sibling_draws: bool,
}

impl FixturePack {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|err| format!("read fixture manifest {}: {err}", path.display()))?;
        Self::parse(&bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let pack: Self = serde_json::from_slice(bytes).map_err(|err| format!("invalid RectMask2D fixture manifest: {err}"))?;
        if pack.schema_version != 1 || pack.cases.is_empty() { return Err("expected version 1 fixture manifest with cases".into()); }
        let mut ids = HashSet::new();
        for case in &pack.cases {
            if !valid_id(&case.id) || !ids.insert(&case.id) || case.viewport.contains(&0) {
                return Err(format!("invalid or duplicate fixture case {}", case.id));
            }
        }
        Ok(pack)
    }
}

impl FixtureCase {
    pub fn probe(&self, events: Vec<Vec<CanvasEvent>>) -> Result<Probe, String> {
        if events.len() + 1 != self.frames.len() {
            return Err(format!("fixture {} has {} input frames and {} samples including F0", self.id, events.len(), self.frames.len()));
        }
        let mut groups = events.into_iter();
        let mut frames = Vec::with_capacity(self.frames.len());
        for (index, frame) in self.frames.iter().enumerate() {
            if frame.frame != index || frame.replay_index != index.checked_sub(1) {
                return Err(format!("fixture {} has a frame or replay index gap at F{index}", self.id));
            }
            let pixels = self.pixel_sets.get(&frame.pixel_set).ok_or_else(|| format!("missing pixel set {:?} in fixture {}", frame.pixel_set, self.id))?;
            let id = if index + 1 == self.frames.len() { self.id.clone() } else { format!("{}-f{index:02}", self.id) };
            frames.push(Step {
                id, input: String::new(), softness: frame.softness_edit.clone(), initial: index == 0, replay: if index == 0 { Vec::new() } else {
                    groups.next().ok_or("missing Canvas replay frame")?
                },
                samples: pixels.iter().map(|pixel| pixel.xy).collect(),
                template_samples: pixels.iter().filter(|pixel| pixel.template.is_some()).map(|pixel| pixel.xy).collect(),
                sample_nodes: pixels.iter().filter(|pixel| pixel.template.as_ref().is_some_and(|template| template.sibling_draws))
                    .map(|pixel| (pixel.xy, "LaterSibling".to_owned())).collect(),
            });
        }
        let archive_mask = if self.archive.is_some() || self.legacy_ron.is_some() {
            Some(self.clips.first().ok_or("archive fixture is missing its RectMask2D")?.entity.clone())
        } else { None };
        let probe = Probe {
            child: "Child".into(), under: None, template: self.template_comparison.as_ref().map(|source| source.entity.clone()),
            scroll: self.frames.iter().find_map(|frame| frame.scroll.as_ref().map(|source| source.entity.clone())), archive_mask, frames,
        };
        probe.validate()?;
        Ok(probe)
    }
}

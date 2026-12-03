use crate::{CanvasFrame, CanvasRuntime, canvas_replay::{CanvasEvent, parse_event_script}};
use me_ecs::{Entity, World};
use me_scene::{InlineSpriteRef, RectTransform, SceneName, UiText, UiTextOverflow};
use serde::Deserialize;
use std::{collections::HashSet, path::Path};

pub const REFERENCE_SIZE: [u32; 2] = [320, 180];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanvasTextOverflowReplay {
    pub frames: Vec<ReplayFrame>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayFrame {
    pub id: String,
    #[serde(default)]
    pub before: Vec<Edit>,
    #[serde(default)]
    pub(super) input: String,
    #[serde(default)]
    pub(super) input_local: Option<String>,
    #[serde(default)]
    pub texts: Vec<String>,
    #[serde(default)]
    pub semantics: Vec<String>,
    #[serde(default)]
    pub points: Vec<ProbePoint>,
    #[serde(default)]
    capture: bool,
    #[serde(skip)]
    events: Vec<CanvasEvent>,
}

#[derive(Deserialize)]
pub enum Edit {
    Mode(String, UiTextOverflow),
    Size(String, f32, f32),
    Sprite(String, String, InlineSpriteRef),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbePoint {
    pub id: String,
    pub at: Point,
}

#[derive(Deserialize)]
pub enum Point {
    Logical(f32, f32),
    Local(String, f32, f32),
}

impl CanvasTextOverflowReplay {
    pub fn recognizes(source: &str) -> bool {
        source.trim_start_matches('\u{feff}').trim_start().strip_prefix("CanvasTextOverflowReplay")
            .is_some_and(|tail| tail.trim_start().starts_with('('))
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let source = std::fs::read_to_string(path).map_err(|err| format!("read Canvas text overflow replay {}: {err}", path.display()))?;
        Self::parse(&source, path)
    }

    pub fn parse(source: &str, path: &Path) -> Result<Self, String> {
        if !Self::recognizes(source) { return Err(format!("{} requires a CanvasTextOverflowReplay root", path.display())); }
        let source = source.trim_start_matches('\u{feff}').trim_start();
        let mut script: Self = ron::from_str(source).map_err(|err| format!("parse Canvas text overflow replay {}: {err}", path.display()))?;
        let mut ids = HashSet::new();
        if script.frames.is_empty() { return Err(format!("{} requires at least one frame", path.display())); }
        for frame in &mut script.frames {
            let context = || format!("{} frame {:?}", path.display(), frame.id);
            if frame.id.trim().is_empty() || !ids.insert(frame.id.as_str()) { return Err(format!("{} has an empty or duplicate frame ID", context())); }
            let mut points = HashSet::new();
            for point in &frame.points {
                let (x, y) = match point.at { Point::Logical(x, y) | Point::Local(_, x, y) => (x, y) };
                if point.id.trim().is_empty() || !points.insert(&point.id) || !x.is_finite() || !y.is_finite() {
                    return Err(format!("{} has an invalid or duplicate point {:?}", context(), point.id));
                }
            }
            if !frame.input.is_empty() {
                frame.events = parse_event_script(&frame.input, path).map_err(|err| format!("{} input: {err}", context()))?.into_iter().flatten().collect();
                if frame.events.iter().any(|event| !matches!(event, CanvasEvent::Pointer(..) | CanvasEvent::Wheel { .. } | CanvasEvent::StepMs(_))) {
                    return Err(format!("{} only accepts Move, Press, Release, Wheel and StepMs input", context()));
                }
            }
        }
        Ok(script)
    }
}

impl ReplayFrame {
    pub fn saves_png(&self) -> bool { self.capture || self.points.is_empty() }

    pub fn apply_before(&self, world: &mut World) -> Result<(), String> {
        for edit in &self.before {
            match edit {
                Edit::Mode(name, mode) => {
                    let entity = text_entity(world, name)?;
                    if *mode == UiTextOverflow::Legacy { world.entity_mut(entity).remove::<UiTextOverflow>(); }
                    else { world.entity_mut(entity).insert(*mode); }
                }
                Edit::Size(name, width, height) => {
                    if !width.is_finite() || !height.is_finite() { return Err(format!("invalid size for {name:?}")); }
                    let entity = text_entity(world, name)?;
                    world.get_mut::<RectTransform>(entity).ok_or_else(|| format!("{name:?} has no RectTransform"))?.size_delta = [*width, *height];
                }
                Edit::Sprite(name, key, reference) => {
                    let entity = text_entity(world, name)?;
                    let mut text = world.get_mut::<UiText>(entity).unwrap();
                    let binding = text.inline_sprite_bindings.iter_mut().find(|binding| binding.key == *key)
                        .ok_or_else(|| format!("{name:?} has no sprite binding {key:?}"))?;
                    binding.sprite = reference.clone();
                }
            }
        }
        Ok(())
    }

    pub fn inputs(&mut self, world: &World) -> Result<Vec<CanvasEvent>, String> {
        if self.events.is_empty() { return Ok(Vec::new()); }
        let frame = world.resource::<CanvasRuntime>().frame();
        let viewport = frame.view().ok_or("missing production Canvas view for replay input")?.viewport;
        let window = |point: [f32; 2]| -> Result<[f32; 2], String> {
            let target = match &self.input_local {
                Some(name) => local_target(world, frame, name, point)?,
                None => logical_target(point, viewport.target_size),
            };
            viewport.target_to_window(target).ok_or_else(|| "cannot project replay input to the host window".to_owned())
        };
        std::mem::take(&mut self.events).into_iter().map(|event| Ok(match event {
            CanvasEvent::Pointer(action, Some(point)) => CanvasEvent::Pointer(action, Some(window(point)?)),
            CanvasEvent::Wheel { position, delta, shift } => CanvasEvent::Wheel { position: window(position)?, delta, shift },
            event => event,
        })).collect()
    }
}

impl Point {
    pub(super) fn target(&self, world: &World, frame: &CanvasFrame, size: [u32; 2]) -> Result<[f32; 2], String> {
        match self {
            Self::Logical(x, y) => Ok(logical_target([*x, *y], size)),
            Self::Local(name, x, y) => local_target(world, frame, name, [*x, *y]),
        }
    }
}

fn logical_target([x, y]: [f32; 2], [width, height]: [u32; 2]) -> [f32; 2] {
    [x * (width as f32 / REFERENCE_SIZE[0] as f32), y * (height as f32 / REFERENCE_SIZE[1] as f32)]
}

fn local_target(world: &World, frame: &CanvasFrame, name: &str, [x, y]: [f32; 2]) -> Result<[f32; 2], String> {
    let entity = named_entity(world, name)?;
    let rect = frame.node(entity).ok_or_else(|| format!("{name:?} has no solved Canvas rectangle"))?.local_rect.top_down();
    frame.project_local(entity, [rect.x + x, -rect.y - y]).ok_or_else(|| format!("cannot project {name:?} local point [{x}, {y}]"))
}

pub(super) fn named_entity(world: &World, name: &str) -> Result<Entity, String> {
    let mut query = world.try_query::<(Entity, &SceneName)>().ok_or("no named scene entities")?;
    let mut found = query.iter(world).filter(|(_, label)| label.0 == name);
    match (found.next(), found.next()) {
        (Some((entity, _)), None) => Ok(entity),
        _ => Err(format!("expected exactly one scene entity named {name:?}")),
    }
}

pub(super) fn text_entity(world: &World, name: &str) -> Result<Entity, String> {
    let entity = named_entity(world, name)?;
    world.get::<UiText>(entity).ok_or_else(|| format!("{name:?} has no UiText"))?;
    Ok(entity)
}

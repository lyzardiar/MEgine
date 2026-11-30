//! Shared Player event payloads and the background RON adapter.

use crate::canvas::PlayerCanvas;
use crate::presentation::Presentation;
use me_app::App;
use me_gpu::GpuDevice;
use me_scene::SceneName;
use me_platform::{KeyCode, Modifiers, MouseButton};
use me_ui_bridge::{CanvasImeEvent, CanvasRuntime, CanvasWheelDelta, PointerAction};
use serde::Deserialize;
use std::path::Path;

pub enum CanvasEvent {
    Resize(u32, u32),
    Dpi(f32),
    Pointer(PointerAction, Option<[f32; 2]>),
    Wheel { position: [f32; 2], delta: CanvasWheelDelta, shift: bool },
    Key { key: KeyCode, modifiers: Modifiers },
    Text(String),
    Ime(ImeEvent),
    FocusLost,
}

impl CanvasEvent {
    pub fn left(position: Option<[f32; 2]>, pressed: bool) -> Self {
        let action = if pressed { PointerAction::Press(MouseButton::Left) } else { PointerAction::Release(MouseButton::Left) };
        Self::Pointer(action, position)
    }
}

pub enum ImeEvent {
    Preedit(String, Option<(usize, usize)>),
    Commit(String),
    Disabled,
}

impl ImeEvent {
    pub fn sample(&self) -> CanvasImeEvent<'_> {
        match self {
            Self::Preedit(text, cursor) => CanvasImeEvent::Preedit(text, *cursor),
            Self::Commit(text) => CanvasImeEvent::Commit(text),
            Self::Disabled => CanvasImeEvent::Disabled,
        }
    }
}

#[derive(Deserialize)]
enum ScriptEvent {
    Frame(Vec<ScriptEvent>),
    Check(Checkpoint),
    Resize(u32, u32),
    Move(f32, f32),
    Press(f32, f32),
    Release(f32, f32),
    Wheel(f32, f32, f32, f32),
    Key(ScriptKey),
    Text(String),
    ImePreedit(String, Option<(usize, usize)>),
    ImeCommit(String),
    FocusLost,
}

#[derive(Deserialize)]
enum ScriptKey {
    Enter, Escape, Backspace, Delete, ArrowLeft, ArrowRight, Home, End,
}

pub enum ScriptStep {
    Input(CanvasEvent),
    Check(Checkpoint),
}

pub type ScriptFrame = Vec<ScriptStep>;

pub fn load_event_script(path: &Path) -> Result<Vec<ScriptFrame>, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read Canvas event script {}: {err}", path.display()))?;
    parse_event_script(&source, path)
}

fn parse_event_script(source: &str, path: &Path) -> Result<Vec<ScriptFrame>, String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let events: Vec<ScriptEvent> = ron::from_str(source).map_err(|err| format!("parse Canvas event script {} at {}", path.display(), err.span))?;
    events.into_iter().enumerate().map(|(index, event)| match event {
        ScriptEvent::Frame(events) => events.into_iter().map(|event| event.step(path, index)).collect(),
        event => Ok(vec![event.step(path, index)?]),
    }).collect()
}

impl ScriptEvent {
    fn step(self, path: &Path, index: usize) -> Result<ScriptStep, String> {
        let pair = |x: f32, y: f32| {
            [x, y].into_iter().all(f32::is_finite).then_some([x, y]).ok_or_else(|| {
                format!("Canvas event script {} event #{} requires finite coordinates and wheel deltas", path.display(), index + 1)
            })
        };
        Ok(ScriptStep::Input(match self {
            Self::Frame(_) => return Err(format!("Canvas event script {} event #{} contains a nested frame", path.display(), index + 1)),
            Self::Check(checkpoint) => return Ok(ScriptStep::Check(checkpoint)),
            ScriptEvent::Resize(width, height) => CanvasEvent::Resize(width, height),
            ScriptEvent::Move(x, y) => CanvasEvent::Pointer(PointerAction::Move, Some(pair(x, y)?)),
            ScriptEvent::Press(x, y) => CanvasEvent::left(Some(pair(x, y)?), true),
            ScriptEvent::Release(x, y) => CanvasEvent::left(Some(pair(x, y)?), false),
            ScriptEvent::Wheel(x, y, dx, dy) => CanvasEvent::Wheel { position: pair(x, y)?, delta: CanvasWheelDelta::Lines(pair(dx, dy)?), shift: false },
            ScriptEvent::Key(key) => CanvasEvent::Key { key: key.into(), modifiers: Modifiers::default() },
            ScriptEvent::Text(text) => CanvasEvent::Text(text),
            ScriptEvent::ImePreedit(text, cursor) => CanvasEvent::Ime(ImeEvent::Preedit(text, cursor)),
            ScriptEvent::ImeCommit(text) => CanvasEvent::Ime(ImeEvent::Commit(text)),
            ScriptEvent::FocusLost => CanvasEvent::FocusLost,
        }))
    }
}

impl From<ScriptKey> for KeyCode {
    fn from(key: ScriptKey) -> Self {
        match key {
            ScriptKey::Enter => Self::Enter,
            ScriptKey::Escape => Self::Escape,
            ScriptKey::Backspace => Self::Backspace,
            ScriptKey::Delete => Self::Delete,
            ScriptKey::ArrowLeft => Self::ArrowLeft,
            ScriptKey::ArrowRight => Self::ArrowRight,
            ScriptKey::Home => Self::Home,
            ScriptKey::End => Self::End,
        }
    }
}

#[derive(Deserialize)]
pub struct Checkpoint {
    id: String,
    #[serde(default)]
    rects: Vec<(String, [f32; 4])>,
    #[serde(default)]
    roots: Vec<(String, [f32; 2])>,
    #[serde(default)]
    sizes: Vec<(String, [f32; 2])>,
    #[serde(default)]
    fit_issues: Option<Vec<(String, String, usize)>>,
    #[serde(default)]
    scroll: Option<(String, f32, f32, f32)>,
    #[serde(default)]
    clicks: Vec<(String, u32)>,
    #[serde(default)]
    pixels: Vec<(u32, u32, [u8; 3])>,
    #[serde(default)]
    text_rows: Option<(u32, u32, u32, u32, u32)>,
}

impl Checkpoint {
    pub fn verify(&self, app: &mut App, canvas: &PlayerCanvas, presentation: &mut Presentation, gpu: &GpuDevice, capture: Option<&Path>) -> Result<(), String> {
        self.check(app, canvas, presentation, gpu, capture).map_err(|error| format!("Canvas checkpoint {}: {error}", self.id))?;
        println!("Canvas checkpoint {} PASS", self.id);
        Ok(())
    }

    fn check(&self, app: &mut App, canvas: &PlayerCanvas, presentation: &mut Presentation, gpu: &GpuDevice, capture: Option<&Path>) -> Result<(), String> {
        if self.id.is_empty() || !self.id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
            return Err("checkpoint id must use letters, digits or hyphens".into());
        }
        let entities: Vec<_> = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world).collect();
        let entity = |name: &str| {
            let mut found = entities.iter().filter(|(_, candidate)| candidate.0 == name);
            match (found.next(), found.next()) {
                (Some(&(entity, _)), None) => Ok(entity),
                _ => Err(format!("expected exactly one entity named {name}")),
            }
        };
        let runtime = app.world.resource::<CanvasRuntime>();
        for (name, expected) in &self.rects {
            let node = runtime.frame().node(entity(name)?).ok_or_else(|| format!("{name} has no solved rectangle"))?;
            let r = node.target_rect;
            equal(&format!("{name} rectangle"), [r.x, r.y, r.width, r.height], *expected)?;
        }
        for (name, expected) in &self.roots {
            let root = runtime.frame().root(entity(name)?).ok_or_else(|| format!("{name} has no Canvas root"))?;
            equal(&format!("{name} root size"), root.local_rect.size().to_array(), *expected)?;
        }
        for (name, expected) in &self.sizes {
            let node = runtime.frame().node(entity(name)?).ok_or_else(|| format!("{name} has no solved rectangle"))?;
            equal(&format!("{name} size"), [node.target_rect.width, node.target_rect.height], *expected)?;
        }
        if let Some(expected) = &self.fit_issues {
            let mut observed: Vec<_> = runtime.frame().content_fit_issues().iter().map(|issue| {
                let name = app.world.get::<SceneName>(issue.entity).map_or("", |name| name.0.as_str());
                (name.to_owned(), format!("{:?}", issue.kind), issue.axis)
            }).collect();
            observed.sort_unstable();
            let mut expected = expected.clone();
            expected.sort_unstable();
            equal("content fit issues", observed, expected)?;
        }
        if let Some((name, overflow, top, normalized)) = &self.scroll {
            let status = runtime.scroll_status(&app.world, entity(name)?).ok_or_else(|| format!("{name} has no scroll status"))?;
            let frame = runtime.frame();
            let viewport = frame.node(status.viewport).ok_or("missing viewport")?.target_rect;
            let content = frame.node(status.content).ok_or("missing content")?.target_rect;
            let actual = [status.overflow[1], viewport.y - content.y, status.normalized_position[1]];
            equal(&format!("{name} overflow/offset/normalized"), actual, [*overflow, *top, *normalized])?;
        }
        for (name, count) in &self.clicks {
            equal(&format!("{name} dispatched clicks"), runtime.click_count(entity(name)?), *count)?;
        }
        if self.pixels.is_empty() && self.text_rows.is_none() { return Ok(()); }
        let [width, height] = canvas.target_size();
        if width == 0 || height == 0 { return Err("checkpoint needs a nonzero capture target".into()); }
        let (rgba, _) = presentation.capture(app, gpu, width, height).map_err(|err| err.to_string())?;
        let image = image::RgbaImage::from_raw(width, height, rgba).ok_or("invalid capture size")?;
        for &(x, y, expected) in &self.pixels {
            let actual = image.get_pixel_checked(x, y).ok_or_else(|| format!("pixel ({x},{y}) outside {width}x{height}"))?.0;
            equal(&format!("pixel ({x},{y})"), [actual[0], actual[1], actual[2]], expected)?;
        }
        if let Some((x, y, width, band_height, count)) = self.text_rows {
            if width == 0 || band_height == 0 || !x.checked_add(width).is_some_and(|end| end <= image.width())
                || !band_height.checked_mul(4).and_then(|h| y.checked_add(h)).is_some_and(|end| end <= image.height()) {
                return Err("text row probe is outside the capture".into());
            }
            let bands = (0..4).map(|band| {
                let start = y + band * band_height;
                (start..start + band_height).any(|row| (x..x + width).any(|col| {
                    let [r, g, b, _] = image.get_pixel(col, row).0;
                    r > 128 && r == g && g == b
                }))
            }).collect::<Vec<_>>();
            equal("visible glyph bands", bands, (0..4).map(|band| band < count).collect())?;
        }
        if let Some(path) = capture {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let checkpoint = path.with_file_name(format!("{stem}-{}.png", self.id));
            if let Some(parent) = checkpoint.parent().filter(|parent| !parent.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent).map_err(|err| format!("create {}: {err}", parent.display()))?;
            }
            image.save(&checkpoint).map_err(|err| format!("save {}: {err}", checkpoint.display()))?;
        }
        Ok(())
    }
}

fn equal<T: PartialEq + std::fmt::Debug>(label: &str, actual: T, expected: T) -> Result<(), String> {
    if actual == expected { Ok(()) } else { Err(format!("{label}: {actual:?}, expected {expected:?}")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_bom_and_both_versions_without_dumping_invalid_text() {
        let path = Path::new("events.ron");
        let old = parse_event_script("[Press(1,2), Move(1,2), Release(1,2), Resize(0,0)]", path).unwrap();
        assert_eq!(old.len(), 4);
        let new = parse_event_script("\u{feff}[Wheel(1,2,0,-2), Text(\"Hero\"), Key(Home), ImePreedit(\"zhang\",Some((0,5))), ImeCommit(\"张三\"), FocusLost]", path).unwrap();
        assert!(matches!(new[2][0], ScriptStep::Input(CanvasEvent::Key { key: KeyCode::Home, .. })));
        assert!(matches!(new[4][0], ScriptStep::Input(CanvasEvent::Ime(ImeEvent::Commit(ref text))) if text == "张三"));
        let Err(error) = parse_event_script("[Text(\"private\",)] , \"private\"", path) else { panic!("malformed script accepted"); };
        assert!(!error.contains("private"));
        let Err(error) = parse_event_script("[Wheel(1,2,0,NaN)]", path) else { panic!("nonfinite wheel accepted"); };
        assert!(error.contains("event #1"));
    }

    #[test]
    fn canvas_events_replay_text_and_focus_alongside_fixed_steps() {
        use crate::canvas::PlayerCanvas;
        use me_app::Time;
        use me_ecs::ParentEntity;
        use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiInputField};
        use me_ui_bridge::CanvasRuntime;
        let mut app = crate::build_app(Path::new("."), None, None).unwrap();
        let world = &mut app.world;
        let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let field = world.spawn((ParentEntity(root), RectTransform { anchored_position: [-50.0, 0.0], size_delta: [90.0, 32.0], ..Default::default() },
            UiInputField { character_limit: 5, ..Default::default() })).id();
        let confirm = world.spawn((ParentEntity(root), RectTransform { anchored_position: [50.0, 0.0], size_delta: [90.0, 32.0], ..Default::default() },
            UiButton::default(), UiImage::default())).id();
        let mut canvas = PlayerCanvas::new(&mut app, 300, 180, 1.0, 4096).unwrap();
        canvas.refresh(&mut app);
        assert_eq!(app.world.resource::<Time>().frame_count, 0);

        let source = r#"[
            Press(100,90), Release(100,90), Text("AB"),
            ImePreedit("quxiao",None), ImePreedit("",None),
            ImePreedit("zhong",Some((0,5))), ImeCommit("中文输入"),
            ImePreedit("discard",None), Press(200,90), Release(200,90),
            Press(100,90), Release(100,90), FocusLost, ImeCommit("旧")
        ]"#;
        let events = parse_event_script(source, Path::new("controls.ron")).unwrap();
        let frame_count = events.len() as u64;
        let fixed_dt = app.world.resource::<Time>().fixed_dt;
        for mut frame in events {
            let ScriptStep::Input(event) = frame.remove(0) else { panic!("expected input"); };
            canvas.apply(&mut app, event).unwrap();
            canvas.tick(&mut app, fixed_dt);
            assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 1);
        }
        let runtime = app.world.resource::<CanvasRuntime>();
        assert_eq!(app.world.resource::<Time>().frame_count, frame_count);
        assert_eq!(app.world.get::<UiInputField>(field).unwrap().text, "AB中文输");
        assert_eq!(runtime.input_history(&app.world, field).value_changed, 2);
        assert_eq!(runtime.focused_input(), None);
        assert_eq!(runtime.click_count(confirm), 1);
    }
}

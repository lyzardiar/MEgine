//! Player acceptance checkpoints for the shared Canvas input replay.

pub use me_ui_bridge::canvas_replay::{CanvasEvent, ImeEvent, KeyPhase};
use crate::canvas::PlayerCanvas;
use crate::presentation::Presentation;
use me_app::App;
use me_gpu::GpuDevice;
use me_scene::SceneName;
use me_ui_bridge::{CanvasRuntime, canvas_replay::parse_event_script};
use serde::Deserialize;
use std::path::Path;

#[derive(Default)]
pub struct ScriptFrame {
    pub events: Vec<CanvasEvent>,
    pub checks: Vec<Checkpoint>,
}

#[derive(Deserialize)]
struct CanvasAcceptance {
    frames: Vec<AcceptanceFrame>,
}

#[derive(Deserialize)]
struct AcceptanceFrame {
    #[serde(default)]
    input: String,
    checks: Vec<Checkpoint>,
}

pub fn load_event_script(path: &Path) -> Result<Vec<ScriptFrame>, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read Canvas event script {}: {err}", path.display()))?;
    let source = source.trim_start_matches('\u{feff}').trim_start();
    if !source.starts_with("CanvasAcceptance(") {
        return Ok(parse_event_script(source, path)?.into_iter().map(|events| ScriptFrame { events, checks: Vec::new() }).collect());
    }
    let acceptance: CanvasAcceptance = ron::from_str(source).map_err(|err| format!("parse Canvas acceptance {} at {}", path.display(), err.span))?;
    acceptance.frames.into_iter().map(|frame| {
        let events = if frame.input.is_empty() { Vec::new() } else { parse_event_script(&frame.input, path)?.into_iter().flatten().collect() };
        Ok(ScriptFrame { events, checks: frame.checks })
    }).collect()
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
        if let Some((_, overflow, offset, norm)) = self.scroll {
            println!("Canvas metrics {}: {} rectangles, {} click counts, {} pixels, overflow={overflow} offset={offset} normalized={norm}",
                self.id, self.rects.len(), self.clicks.len(), self.pixels.len());
        }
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
    use me_platform::{GamepadButton, KeyCode, MouseButton};
    use me_ui_bridge::canvas_replay::parse_event_script;
    use std::path::Path;
    use super::*;

    #[test]
    fn canvas_image_fill_fixture_replays_ten_clicks_without_a_gpu() {
        use me_base::SpriteDrawMode;
        use me_scene::UiImage;

        let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pack = Path::new("assets/canvas-image-fill");
        let mut app = crate::build_app(&project, Some(&pack.join("scenes/canvas_image_fill_matrix.mscene.ron")), None).unwrap();
        let names: std::collections::HashMap<_, _> = app.world.query::<(me_ecs::Entity, &SceneName)>()
            .iter(&app.world).map(|(entity, name)| (name.0.clone(), entity)).collect();
        let zero = names["Btn_ZeroFill_Cooldown"];
        let image = app.world.get::<UiImage>(zero).unwrap();
        assert_eq!(image.draw_mode, SpriteDrawMode::Filled);
        assert_eq!(image.fill.amount, 0.0);
        assert!(image.raycast_target);
        assert_eq!(app.world.get::<UiImage>(names["Btn_LegacySimple"]).unwrap().draw_mode, SpriteDrawMode::Simple);
        assert_eq!(app.world.get::<UiImage>(names["Btn_LegacySliced"]).unwrap().draw_mode, SpriteDrawMode::Sliced);

        let mut canvas = PlayerCanvas::new(&mut app, 1280, 720, 1.0, 4096).unwrap();
        canvas.refresh(&mut app);
        let runtime = app.world.resource::<CanvasRuntime>();
        let hit = runtime.frame().hit_test([664.0, 376.0]).unwrap();
        assert_eq!(hit.entity, names["Overlay_Mask_Blocker"]);
        assert!(hit.button.is_none(), "empty blocker sector must intercept rather than dispatch");
        for (name, rect) in [
            ("M01_Fill", [24.0, 344.0, 128.0, 64.0]),
            ("M02_Fill", [176.0, 344.0, 64.0, 128.0]),
            ("M03_Fill", [24.0, 504.0, 128.0, 64.0]),
        ] {
            let clip = runtime.frame().clipped_screen_rect(names[name]).unwrap();
            assert_eq!([clip.x, clip.y, clip.width, clip.height], rect, "{name} ancestor clip");
        }
        let draws = runtime.draw_commands(&app.world, |_, _, slice| {
            let size = if slice == 2 { 32 } else { 64 };
            Some(me_render::SpriteTexture { rect_px: [0, 0, size, size], texture_size: [size, size], ..Default::default() })
        });
        assert!(draws.iter().all(|item| item.entity != zero), "zero fill emits no draw command");
        let mut full = draws.iter().filter(|item| item.entity == names["P04_Rad360_100_CW"]);
        let quad = full.next().expect("full fill emits one command");
        assert!(!quad.projected && quad.sectors.is_none() && full.next().is_none(), "full fill uses one quad");
        let frames = load_event_script(&project.join(pack).join("repros/fill_click_events.ron")).unwrap();
        assert_eq!(frames.len(), 10);
        for (index, frame) in frames.into_iter().enumerate() {
            canvas.apply_frame(&mut app, frame.events, 0.0, &[], None).unwrap();
            let runtime = app.world.resource::<CanvasRuntime>();
            let [checkpoint] = frame.checks.as_slice() else { panic!("expected one checkpoint per click") };
            assert_eq!(checkpoint.id, format!("F{}", index + 1));
            assert_eq!(checkpoint.clicks.len(), 5);
            for (name, count) in &checkpoint.clicks {
                assert_eq!(runtime.click_count(names[name]), *count, "{} {name}", checkpoint.id);
            }
            if index == 0 {
                let rect = runtime.frame().node(zero).unwrap().target_rect;
                assert_eq!([rect.x, rect.y, rect.width, rect.height], [328.0, 344.0, 128.0, 128.0]);
            }
        }
        let runtime = app.world.resource::<CanvasRuntime>();
        let counts = ["Btn_ZeroFill_Cooldown", "Btn_Under_PassThrough", "Btn_Under_Blocked", "Btn_LegacySimple", "Btn_LegacySliced"];
        assert_eq!(counts.map(|name| runtime.click_count(names[name])), [5, 2, 0, 1, 1]);
    }

    #[test]
    fn loads_bom_and_both_versions_without_dumping_invalid_text() {
        let path = Path::new("events.ron");
        let old = parse_event_script("[Press(1,2), Move(1,2), Release(1,2), Resize(0,0)]", path).unwrap();
        assert_eq!(old.len(), 4);
        let new = parse_event_script("\u{feff}[Wheel(1,2,0,-2), Text(\"Hero\"), Key(Home), ImePreedit(\"zhang\",Some((0,5))), ImeCommit(\"张三\"), FocusLost]", path).unwrap();
        assert!(matches!(new[2][0], CanvasEvent::Key { key: KeyCode::Home, .. }));
        assert!(matches!(new[4][0], CanvasEvent::Ime(ImeEvent::Commit(ref text)) if text == "张三"));
        let Err(error) = parse_event_script("[Text(\"private\",)] , \"private\"", path) else { panic!("malformed script accepted"); };
        assert!(!error.contains("private"));
        let Err(error) = parse_event_script("[Wheel(1,2,0,NaN)]", path) else { panic!("nonfinite wheel accepted"); };
        assert!(error.contains("event #1"));
    }

    #[test]
    fn frame_preserves_keyboard_and_pad_pulses_and_filters_game_input() {
        use crate::canvas::PlayerCanvas;
        use crate::canvas_input::GameInputState;
        use me_ecs::ParentEntity;
        use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage};
        use me_ui_bridge::CanvasRuntime;

        let mut app = crate::build_app(Path::new("."), None, None).unwrap();
        let root = app.world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let button = |position| (
            ParentEntity(root),
            RectTransform { anchored_position: [position, 0.0], size_delta: [90.0, 40.0], ..Default::default() },
            UiButton::default(),
            UiImage::default(),
        );
        let left = app.world.spawn(button(-100.0)).id();
        let right = app.world.spawn(button(100.0)).id();
        let mut canvas = PlayerCanvas::new(&mut app, 1280, 720, 1.0, 4096).unwrap();
        canvas.refresh(&mut app);

        let source = r#"[
            KeyDown(ArrowRight), StepMs(400), KeyUp(ArrowRight), Key(ArrowLeft),
            Frame([GamepadButton(DPadRight, true), GamepadButton(DPadRight, false)]),
            Frame([KeyDown(NumpadEnter), KeyUp(NumpadEnter)]),
            KeyDown(Enter), KeyRepeat(Enter), StepMs(500),
            Frame([GamepadButton(South, true), KeyUp(Enter)]),
            GamepadButton(South, false),
            Frame([Press(740,360), Release(740,360), Key(Space)]),
            Key(ShiftTab), KeyDown(Escape), FocusLost, KeyUp(Escape)
        ]"#;
        let frames = parse_event_script(source, Path::new("focus.ron")).unwrap();
        assert_eq!(frames.len(), 16);
        for (index, frame) in frames.into_iter().enumerate() {
            canvas.apply_frame(&mut app, frame, 0.0, &[], None).unwrap();
            let runtime = app.world.resource::<CanvasRuntime>();
            let game = app.world.resource::<GameInputState>();
            let expected = match index {
                0 | 3 | 12 | 13 => Some(left),
                14 | 15 => None,
                _ => Some(right),
            };
            assert_eq!(runtime.focused_entity(), expected, "frame {index}");
            let clicks = match index { 0..=4 => 0, 5..=8 => 1, 9..=10 => 2, _ => 3 };
            assert_eq!(runtime.click_count(right), clicks, "frame {index}");
            assert_eq!(runtime.click_count(left), 0);
            if (6..=9).contains(&index) {
                let visual = if index == 9 { me_ui::SelectableVisualState::Focused } else { me_ui::SelectableVisualState::Pressed };
                assert_eq!(runtime.selectable_visual_state(&app.world, right), visual, "frame {index}");
            }
            assert!(!game.keyboard_pointer.is_key_just_pressed(KeyCode::NumpadEnter));
            assert!(!game.keyboard_pointer.is_mouse_just_pressed(MouseButton::Left));
            if index == 4 {
                assert!(game.gamepads.iter().all(|(_, pad)| !pad.just_pressed.contains(GamepadButton::DPadRight)
                    && !pad.just_released.contains(GamepadButton::DPadRight)));
            }
            assert_eq!(game.keyboard_pointer.is_key_just_pressed(KeyCode::Escape), index == 13);
            assert!(!game.keyboard_pointer.is_key_just_released(KeyCode::Escape));
        }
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
        for event in events {
            canvas.apply_frame(&mut app, event, 0.0, &[], None).unwrap();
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

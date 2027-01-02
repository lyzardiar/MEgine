//! Player acceptance checkpoints for the shared Canvas input replay.

pub use me_ui_bridge::canvas_replay::{CanvasEvent, ImeEvent, KeyPhase};

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) mod aspect;

#[cfg(any(test, feature = "qa-harness"))]
use crate::canvas::PlayerCanvas;
#[cfg(any(test, feature = "qa-harness"))]
use crate::presentation::Presentation;
#[cfg(any(test, feature = "qa-harness"))]
use me_app::App;
#[cfg(any(test, feature = "qa-harness"))]
use me_ecs::{Entity, World};
#[cfg(any(test, feature = "qa-harness"))]
use me_gpu::GpuDevice;
#[cfg(any(test, feature = "qa-harness"))]
use me_scene::{CanvasBindingSlot, SceneName, UiInputField};
#[cfg(any(test, feature = "qa-harness"))]
use me_ui_bridge::{CanvasRuntime, canvas_replay::parse_event_script, canvas_rect_mask_softness_probe::Probe, canvas_stack_probe::{CameraStackProbe, ProbeEdit}};
#[cfg(any(test, feature = "qa-harness"))]
use me_ui_bridge::canvas_text_overflow_report::{CanvasTextOverflowReplay, ReplayFrame};
#[cfg(any(test, feature = "qa-harness"))]
use me_ui_bridge::canvas_virtual_list_replay::{self, VirtualListCheck};
#[cfg(any(test, feature = "qa-harness"))]
use serde::Deserialize;
#[cfg(any(test, feature = "qa-harness"))]
use std::{collections::HashSet, path::Path};

#[cfg(any(test, feature = "qa-harness"))]
#[derive(Default)]
pub struct ScriptFrame {
    pub events: Vec<CanvasEvent>,
    pub checks: Vec<Checkpoint>,
    pub before: Vec<ProbeEdit>,
    pub observe_stack: bool,
    pub aspect: Option<aspect::AspectFrame>,
    pub text_overflow: Option<ReplayFrame>,
}

#[cfg(any(test, feature = "qa-harness"))]
#[derive(Deserialize)]
struct CanvasAcceptance {
    frames: Vec<AcceptanceFrame>,
}

#[cfg(any(test, feature = "qa-harness"))]
#[derive(Deserialize)]
struct AcceptanceFrame {
    #[serde(default)]
    input: String,
    checks: Vec<Checkpoint>,
}

#[cfg(any(test, feature = "qa-harness"))]
pub enum EventScript {
    Frames(Vec<ScriptFrame>),
    RectMaskSoftness(Probe),
}

#[cfg(any(test, feature = "qa-harness"))]
pub fn load_event_script(path: &Path) -> Result<EventScript, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read Canvas event script {}: {err}", path.display()))?;
    let source = source.trim_start_matches('\u{feff}').trim_start();
    if source.starts_with("RectMaskSoftnessProbe(") { return Probe::parse(source, path).map(EventScript::RectMaskSoftness); }
    parse_frames(source, path).map(EventScript::Frames)
}

#[cfg(any(test, feature = "qa-harness"))]
fn parse_frames(source: &str, path: &Path) -> Result<Vec<ScriptFrame>, String> {
    if source.starts_with("AspectRatioProbe(") { return aspect::parse(source, path); }
    if CanvasTextOverflowReplay::recognizes(source) {
        let replay = CanvasTextOverflowReplay::parse(source, path)?;
        return Ok(replay.frames.into_iter().map(|step| ScriptFrame { text_overflow: Some(step), ..Default::default() }).collect());
    }
    if source.starts_with("CameraStackProbe(") {
        let probe: CameraStackProbe = ron::from_str(source).map_err(|err| format!("parse camera stack probe {}: {err}", path.display()))?;
        return probe.frames.into_iter().map(|frame| {
            Ok(ScriptFrame { events: frame.events(path)?, before: frame.before, observe_stack: true, ..Default::default() })
        }).collect();
    }
    if !source.starts_with("CanvasAcceptance(") {
        return Ok(parse_event_script(source, path)?.into_iter().map(|events| ScriptFrame { events, ..Default::default() }).collect());
    }
    let acceptance: CanvasAcceptance = ron::from_str(source).map_err(|err| format!("parse Canvas acceptance {} at {}", path.display(), err.span))?;
    acceptance.frames.into_iter().map(|frame| {
        let events = if frame.input.is_empty() { Vec::new() } else { parse_event_script(&frame.input, path)?.into_iter().flatten().collect() };
        Ok(ScriptFrame { events, checks: frame.checks, ..Default::default() })
    }).collect()
}

#[cfg(any(test, feature = "qa-harness"))]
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
    pixel_tolerance: u8,
    #[serde(default)]
    texts: Vec<(String, String)>,
    #[serde(default)]
    entity_count: Option<usize>,
    #[serde(default)]
    sprite_bindings: Vec<(String, String, bool)>,
    #[serde(default)]
    text_rows: Option<(u32, u32, u32, u32, u32)>,
    #[serde(default)]
    pub text_metrics: Vec<(String, usize, f32, f32)>,
    #[serde(default)]
    pub font_diagnostics: Option<(usize, Vec<u32>)>,
    #[serde(default)]
    pub input_state: Vec<(String, String, Option<usize>)>,
    #[serde(default, deserialize_with = "present")]
    action_events: Option<Vec<(String, String)>>,
    #[serde(default, deserialize_with = "present")]
    pressed_actions: Option<Vec<String>>,
    #[serde(default)]
    binding_labels: Vec<(String, usize, String)>,
    #[serde(default)]
    pub virtual_list: Option<VirtualListCheck>,
}

#[cfg(any(test, feature = "qa-harness"))]
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

#[cfg(any(test, feature = "qa-harness"))]
impl Checkpoint {
    fn check_actions(&self, world: &World) -> Result<(), String> {
        if self.action_events.is_none() && self.pressed_actions.is_none() && self.binding_labels.is_empty() { return Ok(()); }
        let state = world.get_resource::<me_script::ScriptActionState>().ok_or("Player action state is unavailable")?;
        let evaluator = state.evaluator();
        if let Some(expected) = &self.action_events {
            let actual: Vec<_> = evaluator.events().iter().map(|event| (event.action_id.clone(), format!("{:?}", event.phase))).collect();
            equal("ordered action events", actual.as_slice(), expected.as_slice())?;
        }
        if let Some(expected) = &self.pressed_actions {
            let mut actual: Vec<_> = evaluator.pressed_actions().collect();
            actual.sort_unstable();
            let mut expected: Vec<_> = expected.iter().map(String::as_str).collect();
            expected.sort_unstable();
            equal("pressed actions", actual, expected)?;
        }
        for (id, slot, expected) in &self.binding_labels {
            let actual = evaluator.binding_label(id, *slot).ok_or_else(|| format!("unknown action binding {id} slot {slot}"))?;
            equal(&format!("{id} slot {slot} binding label"), &actual, expected)?;
        }
        Ok(())
    }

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
        self.check_actions(&app.world)?;
        if self.id.is_empty() || !self.id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
            return Err("checkpoint id must use letters, digits or hyphens".into());
        }
        if let Some(check) = &self.virtual_list { check.verify(&mut app.world, &self.id)?; }
        let entities = if self.virtual_list.is_some() { canvas_virtual_list_replay::named_entities(&mut app.world) } else {
            app.world.query::<(Entity, &SceneName)>().iter(&app.world).map(|(entity, name)| (entity, name.0.clone())).collect()
        };
        let entity = |name: &str| {
            let mut found = entities.iter().filter(|(_, candidate)| candidate == name);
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
        self.check_font_frame(&app.world, runtime, entity)?;
        for (name, expected) in &self.texts {
            let text = app.world.get::<me_scene::UiText>(entity(name)?).ok_or_else(|| format!("{name} has no UiText"))?;
            equal(&format!("{name} text"), &text.text, expected)?;
        }
        if let Some(count) = self.entity_count { equal("named scene entity count", entities.len(), count)?; }
        for (guid, path, expected) in &self.sprite_bindings {
            let guid: me_base::AssetGuid = guid.parse().map_err(|err| format!("invalid sprite GUID for {path}: {err}"))?;
            let slot = presentation.sprite_sample(Some(guid), path, 0).map(|sample| sample.sprite.texture.texture);
            equal(&format!("Sprite binding {path}"), slot.is_some(), *expected)?;
            println!("Canvas binding {} {path} {slot:?}", self.id);
        }
        if self.pixels.is_empty() && self.text_rows.is_none() { return Ok(()); }
        let [width, height] = canvas.target_size();
        if width == 0 || height == 0 { return Err("checkpoint needs a nonzero capture target".into()); }
        let (rgba, _) = presentation.capture(app, gpu, width, height).map_err(|err| err.to_string())?;
        let image = image::RgbaImage::from_raw(width, height, rgba).ok_or("invalid capture size")?;
        for &(x, y, expected) in &self.pixels {
            let actual = image.get_pixel_checked(x, y).ok_or_else(|| format!("pixel ({x},{y}) outside {width}x{height}"))?.0;
            if !expected.into_iter().zip(actual).all(|(want, got)| want.abs_diff(got) <= self.pixel_tolerance) {
                return Err(format!("pixel ({x},{y}): found {actual:?}, expected RGB {expected:?} within {}", self.pixel_tolerance));
            }
            if self.virtual_list.is_some() {
                equal("virtual-list pixel alpha", actual[3], 255)?;
                println!("VirtualList pixel {}", serde_json::json!({"frame": self.id, "pixel": [serde_json::json!(x), serde_json::json!(y), serde_json::json!(actual)]}));
            }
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

    fn check_font_frame(&self, world: &World, runtime: &CanvasRuntime, entity: impl Fn(&str) -> Result<Entity, String>) -> Result<(), String> {
        let frame = runtime.frame();
        for (name, lines, width, height) in &self.text_metrics {
            let owner = entity(name)?;
            let text = if world.get::<UiInputField>(owner).is_some() {
                CanvasBindingSlot::InputText.resolve(world, owner).map_err(|_| format!("{name} has no bound input text"))?
            } else { owner };
            let metrics = frame.text_intrinsic(text).ok_or_else(|| format!("{name} has no solved text metrics"))?;
            equal(&format!("{name} line count"), metrics.line_count, *lines)?;
            equal(&format!("{name} preferred text size"), [metrics.preferred_width, metrics.preferred_height], [*width, *height])?;
        }
        if let Some((expected_count, expected_codepoints)) = &self.font_diagnostics {
            let missing_assets: HashSet<_> = frame.missing_font_assets().iter().filter_map(|issue| issue.reference.as_ref()).map(|reference| {
                match reference.guid.filter(|guid| !guid.is_zero()) {
                    Some(guid) => (Some(guid), None),
                    None => (None, Some(reference.path.replace('\\', "/"))),
                }
            }).collect();
            let mut missing_codepoints: Vec<_> = frame.missing_glyphs().into_iter().map(|issue| issue.codepoint).collect();
            missing_codepoints.sort_unstable();
            missing_codepoints.dedup();
            equal("missing font asset count", missing_assets.len(), *expected_count)?;
            equal("missing glyph codepoints", missing_codepoints.as_slice(), expected_codepoints.as_slice())?;
        }
        for (name, expected_text, expected_caret) in &self.input_state {
            let owner = entity(name)?;
            let field = world.get::<UiInputField>(owner).ok_or_else(|| format!("{name} is not a Canvas input field"))?;
            if field.text != *expected_text { return Err(format!("{name} committed text differs")); }
            let caret = runtime.input_caret_index(owner);
            equal(&format!("{name} caret index"), caret, *expected_caret)?;
        }
        Ok(())
    }
}

#[cfg(any(test, feature = "qa-harness"))]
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
    fn action_checkpoint_reads_override_and_checks_first_tap() {
        use me_platform::action_model::{ActionBindings, ConflictPolicy, InputBinding, InputTrigger, INPUT_ACTIONS_PATH};
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        let overrides = project.join("f16-snapshot.ron");
        let mut bindings = ActionBindings::load(&project.join(INPUT_ACTIONS_PATH), None).unwrap();
        let key = |key| InputBinding { trigger: InputTrigger::Key(key), ..InputBinding::UNBOUND };
        let original = bindings.effective_binding("Gameplay/Jump", 0);
        assert_eq!(bindings.bind_action("Gameplay/Jump", 0, key(KeyCode::K), ConflictPolicy::Reject),
            Err(me_platform::action_model::BindingError::SameMapExactConflict {
                conflicting_action: "Gameplay/SecondaryAction".into(), conflicting_slot: 1,
            }));
        assert_eq!(bindings.effective_binding("Gameplay/Jump", 0), original);
        assert_eq!(bindings.effective_binding("Gameplay/SecondaryAction", 1), Some(key(KeyCode::K)));
        bindings.bind_action("Gameplay/Jump", 0, key(KeyCode::L), ConflictPolicy::Reject).unwrap();
        bindings.save_overrides(&overrides).unwrap();
        let before = std::fs::read(&overrides).unwrap();

        let mut app = crate::new_player_app(true);
        app.world.insert_resource(crate::action_input::OverridePath(overrides.clone()));
        crate::begin_player_session(&mut app, project, None).unwrap();
        let mut canvas = PlayerCanvas::new(&mut app, 320, 180, 1.0, 4096).unwrap();
        canvas.refresh(&mut app);
        let source = r#"CanvasAcceptance(frames: [(input: "[Key(L)]", checks: [(id: "RB-REOPEN", action_events: [("Gameplay/Jump", "Started"), ("Gameplay/Jump", "Released")], pressed_actions: [], binding_labels: [("Gameplay/Jump", 0, "L")])])])"#;
        let frame = parse_frames(source, Path::new("reopen-l.ron")).unwrap().pop().unwrap();
        canvas.apply_frame(&mut app, frame.events, 0.0, &[], None).unwrap();
        frame.checks[0].check_actions(&app.world).unwrap();
        crate::action_input::flush(&mut app.world).unwrap();
        assert_eq!(std::fs::read(overrides).unwrap(), before);
        assert!(!project.join(INPUT_ACTIONS_PATH).exists());
    }

    #[test]
    fn font_checkpoints_decode_with_and_without_new_fields() {
        let acceptance: CanvasAcceptance = ron::from_str(r#"CanvasAcceptance(frames: [
            (checks: [(id: "old", rects: [("Label", (0.0, 0.0, 80.0, 25.0))])]),
            (checks: [(id: "fonts",
                text_metrics: [("Label", 2, 150.0, 50.0)],
                font_diagnostics: Some((1, [40856])),
                input_state: [("Input", "AB", Some(1)), ("Other", "", None)],
            )]),
        ])"#).unwrap();
        let old = &acceptance.frames[0].checks[0];
        assert_eq!(old.rects.len(), 1);
        assert!(old.text_metrics.is_empty() && old.font_diagnostics.is_none() && old.input_state.is_empty());
        let fonts = &acceptance.frames[1].checks[0];
        assert_eq!(fonts.text_metrics, [("Label".into(), 2, 150.0, 50.0)]);
        assert_eq!(fonts.font_diagnostics, Some((1, vec![0x9f98])));
        assert_eq!(fonts.input_state, [("Input".into(), "AB".into(), Some(1)), ("Other".into(), "".into(), None)]);
    }

    #[test]
    fn font_checkpoint_checks_the_layout_and_edit_state_from_fixed_replay() {
        use me_app::Time;
        use me_ecs::{Mut, ParentEntity};
        use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, RuntimeCanvasEntityBinding, UiCanvas, UiText};
        use me_ui_bridge::CanvasFontAssets;

        let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let font_path = "assets/ProjectSans.ttf";
        std::fs::create_dir_all(project.path().join("assets")).unwrap();
        std::fs::write(project.path().join(font_path), include_bytes!("../../me-ui/assets/fonts/engine-builtin-sans.ttf")).unwrap();
        let (meta, _) = me_asset::import_font(project.path(), font_path, me_asset::FontImportSettings::default()).unwrap();
        let project_font = me_base::FontAssetRef { guid: Some(meta.guid), path: font_path.into() };
        let missing = me_base::FontAssetRef { guid: None, path: "assets/missing.ttf".into() };
        me_project::ProjectFontSettings { default_font: Some(project_font), fallback_fonts: vec![missing.clone()], ..Default::default() }
            .save(project.path()).unwrap();
        let mut app = crate::build_app(project.path(), None, None).unwrap();
        let root = app.world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let input = app.world.spawn((ParentEntity(root), RectTransform { size_delta: [160.0, 32.0], ..Default::default() },
            SceneName("Input".into()), UiInputField { text: "A龘B".into(), ..Default::default() })).id();
        let text = app.world.spawn((ParentEntity(input), RectTransform { size_delta: [150.0, 28.0], ..Default::default() },
            UiText { font_size: 20.0, line_height_scale: 1.25, ..Default::default() })).id();
        app.world.get_mut::<UiInputField>(input).unwrap().text_entity = RuntimeCanvasEntityBinding::bind(text);
        app.world.spawn((ParentEntity(root), RectTransform { anchored_position: [0.0, 60.0], size_delta: [120.0, 30.0], ..Default::default() },
            UiText { text: "龘".into(), font: Some(missing), font_size: 20.0, ..Default::default() }));

        let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()).unwrap();
        let mut canvas = PlayerCanvas::new(&mut app, 320, 180, 1.0, gpu.device.limits().max_texture_dimension_2d).unwrap();
        let mut presentation = Presentation::new(&mut app, std::sync::Arc::clone(&gpu), crate::presentation::HEADLESS_FORMAT, project.path(), None).unwrap();
        let epoch = app.world.resource::<CanvasFontAssets>().epoch();
        canvas.refresh(&mut app);
        let runtime = app.world.resource::<CanvasRuntime>();
        assert_eq!(runtime.frame().font_epoch(), epoch);
        assert_eq!(app.world.resource::<Time>().frame_count, 0);
        let initial = runtime.frame().text_intrinsic(text).unwrap();
        assert_eq!(initial.line_count, 1);
        assert!(runtime.frame().missing_font_assets().iter().all(|issue| issue.reference.as_ref().is_none_or(|font| font.path != font_path)));
        app.world.resource_scope(|world, mut runtime: Mut<CanvasRuntime>| {
            assert!(runtime.set_input_focus(world, Some(input)));
        });
        for events in parse_event_script("[Key(ArrowLeft), Key(Backspace)]", Path::new("font-checkpoint.ron")).unwrap() {
            canvas.apply_frame(&mut app, events, 0.0, &[], None).unwrap();
            assert!(canvas.tick_fixed(&mut app));
        }
        let runtime = app.world.resource::<CanvasRuntime>();
        let metrics = runtime.frame().text_intrinsic(text).unwrap();
        assert_eq!((metrics.line_count, metrics.preferred_height), (1, 25.0));
        assert!(metrics.preferred_width < initial.preferred_width);
        assert_eq!(app.world.resource::<Time>().frame_count, 2);
        let (rgba, _) = presentation.capture(&mut app, &gpu, 320, 180).unwrap();
        assert_eq!(rgba.len(), 320 * 180 * 4);
        assert_eq!(app.world.resource::<CanvasRuntime>().frame().font_epoch(), epoch);
        let mut checkpoint: Checkpoint = ron::from_str(r#"(id: "font",
            font_diagnostics: Some((1, [40856])), input_state: [("Input", "AB", Some(1))])"#).unwrap();
        checkpoint.text_metrics.push(("Input".into(), 1, metrics.preferred_width, 25.0));
        let mut check = |checkpoint: &Checkpoint| checkpoint.check(&mut app, &canvas, &mut presentation, &gpu, None);
        check(&checkpoint).unwrap();

        checkpoint.text_metrics[0].1 = 2;
        assert!(check(&checkpoint).unwrap_err().contains("line count"));
        checkpoint.text_metrics[0].1 = 1;
        checkpoint.text_metrics[0].2 += 1.0;
        assert!(check(&checkpoint).unwrap_err().contains("preferred text size"));
        checkpoint.text_metrics[0].2 = metrics.preferred_width;
        checkpoint.text_metrics[0].3 += 1.0;
        assert!(check(&checkpoint).unwrap_err().contains("preferred text size"));
        checkpoint.text_metrics[0].3 = 25.0;
        checkpoint.font_diagnostics = Some((0, vec![0x9f98]));
        assert!(check(&checkpoint).unwrap_err().contains("missing font asset count"));
        checkpoint.font_diagnostics = Some((1, vec![]));
        assert!(check(&checkpoint).unwrap_err().contains("missing glyph codepoints"));
        checkpoint.font_diagnostics = Some((1, vec![0x9f98]));
        checkpoint.input_state[0].1 = "A龘B".into();
        assert!(check(&checkpoint).unwrap_err().contains("committed text"));
        checkpoint.input_state[0].1 = "AB".into();
        checkpoint.input_state[0].2 = None;
        assert!(check(&checkpoint).unwrap_err().contains("caret index"));
    }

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
        let EventScript::Frames(frames) = load_event_script(&project.join(pack).join("repros/fill_click_events.ron")).unwrap() else { panic!("expected Canvas event frames"); };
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
            canvas.tick(&mut app, fixed_dt, |_| {});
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

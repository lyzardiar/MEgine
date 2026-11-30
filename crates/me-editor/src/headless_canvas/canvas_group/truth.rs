//! Independent replay expectations and compact observations for the two hosts.

use super::{Verification, runtime, playback::{Replay, focus}};
use me_scene::{UiDropdown, UiInputField, UiSlider};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

const SCROLLS: [(&str, f32); 3] = [("S2_UnderB_Scroll", 128.0), ("S4_Interact_Scroll", 200.0), ("S4_Raycast_Scroll", 200.0)];
const SLIDERS: [&str; 2] = ["Slider_Interact", "Slider_Raycast"];
const DROPDOWNS: [&str; 2] = ["Dropdown_Interact", "Dropdown_Raycast"];
const UNDER: [&str; 2] = ["Under_Interact", "Under_Raycast"];
const INVALID: &str = "Canvas cancel: reason=ReceiverInvalid";

#[derive(Deserialize)]
pub(super) struct GroupTruth {
    pub step: usize,
    engine_frame: u64,
    focus: Option<String>,
    mode: String,
    offsets: [f32; 3],
    text: String,
    preedit: String,
    ime: bool,
    logs: Vec<String>,
}

pub(super) fn read_groups(dir: &Path) -> Result<Vec<GroupTruth>, Box<dyn std::error::Error>> {
    let rows: Vec<GroupTruth> = serde_json::from_slice(&fs::read(dir.join("group-truth.json"))?)?;
    assert_eq!(rows.iter().map(|row| row.step).collect::<Vec<_>>(), (0..24).collect::<Vec<_>>(), "G truth steps");
    assert_eq!(rows.iter().map(|row| row.logs.len()).sum::<usize>(), 28, "G truth event count");
    Ok(rows)
}

impl GroupTruth {
    pub(super) fn verify(&self, editor: &mut Verification, replay: &mut Replay) -> Value {
        let (focus, mode) = focus(editor);
        let engine_frame = editor.app.world.resource::<me_app::Time>().frame_count;
        let input = editor.entity("S5_Name_Input");
        let scrolls = SCROLLS.map(|(name, _)| editor.entity(name));
        let runtime = runtime(editor);
        let world = &editor.app.world;
        let field = world.get::<UiInputField>(input).expect("G input field");
        let history = runtime.input_history(world, input);
        let ime = runtime.nav_ime_request(world);
        assert_eq!(engine_frame, self.engine_frame, "G{} engine frame", self.step);
        assert_eq!((&focus, &mode), (&self.focus, &self.mode), "G{} focus", self.step);
        assert_eq!(field.text, self.text, "G{} committed text", self.step);
        assert_eq!((history.value_changed, history.submitted), (u32::from(self.step >= 20), 0), "G{} input callbacks", self.step);
        assert_eq!((ime.allowed, ime.cursor_area_px.is_some()), (self.ime, self.ime), "G{} IME request", self.step);
        assert_eq!(runtime.input_is_composing(), !self.preedit.is_empty(), "G{} composing", self.step);
        let samples: Vec<_> = scrolls.into_iter().zip(SCROLLS).zip(self.offsets).map(|((entity, (name, overflow)), offset)| {
            let status = runtime.scroll_status(world, entity).unwrap_or_else(|| panic!("G{} missing scroll {name}", self.step));
            let frame = runtime.frame();
            let viewport = frame.node(status.viewport).expect("scroll viewport").target_rect;
            let content = frame.node(status.content).expect("scroll content").target_rect;
            let normalized = 1.0 - offset / overflow;
            for (observed, expected) in [(status.overflow[1], overflow), (status.offset[1], offset),
                (viewport.y - content.y, offset * replay.scale()), (status.normalized_position[1], normalized)] {
                assert!((observed - expected).abs() <= 0.0001, "G{} {name}: expected {expected}, got {observed}", self.step);
            }
            json!({"entity": name, "overflow": status.overflow[1], "offset": status.offset[1], "normalized": status.normalized_position[1],
                "physical_offset": viewport.y - content.y})
        }).collect();
        let measured = json!({"step": self.step, "engine_frame": engine_frame, "focus": focus, "mode": mode,
            "text": field.text, "composing": runtime.input_is_composing(), "ime": ime.allowed, "scroll": samples});
        let actual = replay.take_logs(editor);
        assert_eq!(actual, self.logs, "G{} event order", self.step);
        let mut measured = measured;
        measured["logs"] = json!(actual);
        measured
    }
}

pub(super) fn pixels(image: &image::RgbaImage) {
    let scale = image.width() as f32 / 1280.0;
    let sample = |[x, y]: [f32; 2]| image.get_pixel((x * scale) as u32, (y * scale) as u32).0;
    assert_eq!(sample([256.0, 128.0]), [32, 160, 240, 255], "G transparency over underlay");
    assert_eq!(sample([256.0, 128.0]), sample([104.0, 128.0]), "G ghost and uncovered underlay");
    for (nested, direct) in [([1144.0, 128.0], [300.0, 690.0]), ([912.0, 128.0], [92.0, 690.0]),
        ([912.0, 224.0], [404.0, 690.0]), ([912.0, 300.0], [196.0, 690.0])] {
        let actual = sample(nested);
        let expected = sample(direct);
        assert!(expected[0] <= 1 && expected[1] > 0 && expected[2] > 0 && expected[3] == 255, "G calibration swatch {direct:?}: {expected:?}");
        assert!(actual.into_iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1), "G alpha probe {nested:?}: {actual:?} vs {expected:?}");
    }
    let levels = [[92.0, 690.0], [196.0, 690.0], [300.0, 690.0], [404.0, 690.0]].map(|point| sample(point)[1]);
    assert!(levels.windows(2).all(|pair| pair[0] < pair[1]), "G distinguishable calibration levels: {levels:?}");
}

pub(super) struct ControlTruth(BTreeMap<String, Value>);

pub(super) fn read_controls(dir: &Path) -> Result<BTreeMap<usize, ControlTruth>, Box<dyn std::error::Error>> {
    let rows: Vec<BTreeMap<String, Value>> = serde_json::from_slice(&fs::read(dir.join("controls-truth.json"))?)?;
    let mut indexed = BTreeMap::new();
    for mut row in rows {
        let step = row.remove("step").and_then(|step| step.as_u64()).expect("C truth step") as usize;
        assert!(indexed.insert(step, ControlTruth(row)).is_none(), "duplicate C{step}");
    }
    assert!(indexed.contains_key(&0) && indexed.contains_key(&31), "C truth endpoints");
    Ok(indexed)
}

impl ControlTruth {
    pub(super) fn verify(&self, editor: &mut Verification, replay: &mut Replay, step: usize) -> Value {
        let actual = observe_controls(editor, replay, step);
        self.check(&actual, step);
        actual
    }

    pub(super) fn check(&self, observed: &Value, step: usize) {
        assert_eq!(observed["invalid"], self.0.get("invalid").cloned().unwrap_or_else(|| json!(0)), "C{step} receiver invalidation");
        for (key, expected) in &self.0 {
            match key.as_str() {
                "lost_focus" => assert_ne!(observed["focus"], *expected, "C{step} disabled control retained focus"),
                _ => assert_eq!(observed[key], *expected, "C{step} {key}"),
            }
        }
    }
}

pub(super) fn observe_controls(editor: &mut Verification, replay: &mut Replay, step: usize) -> Value {
    let logs = replay.take_logs(editor);
    let (focus, _) = focus(editor);
    let sliders = SLIDERS.map(|name| editor.entity(name));
    let dropdowns = DROPDOWNS.map(|name| editor.entity(name));
    let under = UNDER.map(|name| editor.entity(name));
    let world = &editor.app.world;
    let rt = runtime(editor);
    let values = [world.get::<UiSlider>(sliders[0]).unwrap().value as i32, world.get::<UiSlider>(sliders[1]).unwrap().value as i32,
        world.get::<UiDropdown>(dropdowns[0]).unwrap().value, world.get::<UiDropdown>(dropdowns[1]).unwrap().value];
    let callbacks = replay.callbacks;
    let popup = rt.open_dropdown().map(|state| world.get::<me_scene::SceneName>(state.host.entity).unwrap().0.as_str());
    let highlight = rt.open_dropdown().and_then(|state| state.highlighted_index);
    json!({"step": step, "engine_frame": world.resource::<me_app::Time>().frame_count, "focus": focus, "popup": popup, "highlight": highlight,
        "values": values, "callbacks": callbacks, "under": under.map(|entity| rt.click_count(entity)),
        "invalid": logs.iter().filter(|line| line.as_str() == INVALID).count(), "logs": logs})
}

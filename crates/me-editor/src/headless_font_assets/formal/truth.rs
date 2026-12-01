use super::{Host, require};
use me_scene::UiText;
use me_ui::CanvasFontFaceKey;
use me_ui_bridge::{CanvasFontScope, CanvasPrimitive, CanvasRuntime};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize)]
pub(super) struct Truth {
    pub scene: String,
    pub resolutions: Vec<[u32; 2]>,
    units: Colors,
    cases: BTreeMap<String, Case>,
}

#[derive(Deserialize)]
struct Colors { background: [u8; 3], foreground: [u8; 3] }

#[derive(Deserialize)]
struct Case {
    node: Option<String>,
    #[serde(default)]
    same_as: Option<String>,
    #[serde(default)]
    stack: Vec<String>,
    #[serde(default)]
    lines: Vec<(String, f32)>,
    line_height: Option<f32>,
    preferred: Option<[f32; 2]>,
    rect: Option<[f32; 4]>,
    #[serde(default)]
    pixels: Vec<(u32, u32, Color)>,
    #[serde(default)]
    node_missing_codepoints: Vec<u32>,
    missing_asset_guid: Option<String>,
    committed_text: Option<String>,
    caret: Option<usize>,
    #[serde(default)]
    related: BTreeMap<String, Related>,
}

#[derive(Deserialize)]
struct Related {
    lines: Vec<(String, f32)>,
    preferred: [f32; 2],
    rect: [f32; 4],
}

#[derive(Deserialize, Clone, Copy)]
enum Color { FG, BG }

#[derive(Debug, Serialize)]
pub(super) struct Sample {
    lines: Vec<(String, f32)>,
    line_height: f32,
    preferred: [f32; 2],
    rect: [f32; 4],
    stack: Vec<String>,
    missing_codepoints: Vec<u32>,
    asset_issues: Vec<(String, Option<me_base::AssetGuid>)>,
    committed_text: Option<String>,
    caret: Option<usize>,
}

impl Truth {
    pub fn load(root: &Path) -> Result<Self, String> {
        let file = root.join("scripts/fa_truth.json");
        let contents = std::fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        let truth: Self = serde_json::from_slice(&contents).map_err(|error| format!("{}: {error}", file.display()))?;
        require(truth.resolutions == [[1280, 720], [1024, 768]], "expected both signed-off FA sizes")?;
        require(truth.cases.get("FA-03").and_then(|case| case.preferred) == Some([150.0, 50.0])
            && truth.cases.get("FA-07").and_then(|case| case.preferred) == Some([180.0, 75.0]), "unexpected FA-07 geometry truth")?;
        Ok(truth)
    }

    pub fn check(&self, host: &Host, id: &str, image: &image::RgbaImage) -> Result<serde_json::Value, String> {
        let case = self.cases.get(id).ok_or_else(|| format!("missing truth case {id}"))?;
        let expected = if let Some(source) = &case.same_as { self.cases.get(source).ok_or("same_as target missing")? } else { case };
        let node = case.node.as_deref().ok_or_else(|| format!("{id}: truth has no node"))?;
        let sample = sample(host, node, expected.committed_text.is_some())?;
        let measurements = (|| {
            equal(id, "line count", &sample.lines.len(), &expected.lines.len())?;
            for ((text, width), (want_text, want_width)) in sample.lines.iter().zip(&expected.lines) {
                equal(id, "line text", text, want_text)?;
                near(id, "line width", [*width], [*want_width])?;
            }
            near(id, "line height", [sample.line_height], [expected.line_height.ok_or("line height truth missing")?])?;
            near(id, "preferred size", sample.preferred, expected.preferred.ok_or("preferred truth missing")?)?;
            near(id, "target rect", sample.rect, expected.rect.ok_or("rect truth missing")?)?;
            // Both Latin variants publish the same GUID, face index and family. Their shapes are checked above.
            let expected_stack: Vec<_> = expected.stack.iter().map(|name| name.replace("LatinWide#", "Latin#")).collect();
            equal(id, "font stack", &sample.stack, &expected_stack)?;
            equal(id, "missing codepoints", &sample.missing_codepoints, &expected.node_missing_codepoints)?;
            let guid = expected.missing_asset_guid.as_deref().map(str::parse).transpose().map_err(super::error)?;
            let issue = guid.map(|guid| ("FileMissing".into(), Some(guid)));
            equal(id, "asset issues", &sample.asset_issues, &issue.into_iter().collect())?;
            equal(id, "committed text", &sample.committed_text, &expected.committed_text)?;
            equal(id, "caret index", &sample.caret, &expected.caret)?;
            for (name, related) in &expected.related {
                let actual = self::sample(host, name, false)?;
                equal(id, "related lines", &actual.lines, &related.lines)?;
                near(id, "related preferred size", actual.preferred, related.preferred)?;
                near(id, "related target rect", actual.rect, related.rect)?;
            }
            Ok::<(), String>(())
        })();
        let mut pixels = Vec::new();
        for &(x, y, role) in &expected.pixels {
            let rgb = match role { Color::FG => self.units.foreground, Color::BG => self.units.background };
            let want = [rgb[0], rgb[1], rgb[2], 255];
            let actual = image.get_pixel_checked(x, y).ok_or_else(|| format!("{id}: pixel outside capture {x},{y}"))?.0;
            pixels.push(serde_json::json!({ "x": x, "y": y, "actual": actual, "expected": want }));
        }
        let failures: Vec<_> = pixels.iter().filter(|sample| sample["actual"] != sample["expected"]).collect();
        if measurements.is_err() || !failures.is_empty() {
            return Err(format!("{id}: {} pixel mismatches {} (actual {sample:?})",
                measurements.err().unwrap_or_default(), serde_json::to_string(&failures).map_err(super::error)?));
        }
        Ok(serde_json::json!({ "layout": sample, "pixels": pixels }))
    }
}

fn sample(host: &Host, name: &str, input: bool) -> Result<Sample, String> {
    let world = &host.app.world;
    let runtime = world.resource::<CanvasRuntime>();
    let frame = runtime.frame();
    let entity = host.entity(name)?;
    let edit = if input { Some(runtime.input_state(world, entity).ok_or("input state missing from Game")?) } else { None };
    let text_entity = edit.as_ref().map_or(entity, |edit| edit.text_entity);
    let command = runtime.draw_commands(world, |_, _, _| None).into_iter()
        .find(|command| command.entity == text_entity && matches!(command.primitive, CanvasPrimitive::Text { .. }))
        .ok_or_else(|| format!("{name}: production text command missing"))?;
    let CanvasPrimitive::Text { text, .. } = command.primitive else { unreachable!() };
    let layout = frame.shape_command_text(&command).ok_or_else(|| format!("{name}: text layout missing"))?;
    let lines = layout.lines().map(|(range, width, _)| {
        text.get(range).map(|line| (line.to_owned(), width)).ok_or_else(|| format!("{name}: line is outside UTF-8 text"))
    }).collect::<Result<_, _>>()?;
    let preferred = frame.text_intrinsic(text_entity).ok_or_else(|| format!("{name}: intrinsic size missing"))?;
    let rect = frame.node(entity).ok_or_else(|| format!("{name}: Canvas node missing"))?.target_rect;
    let mut keys = frame.font_query(Some(text_entity)).stack.to_vec();
    let backend = crate::font_watcher::backend(&host.app).ok_or("published Editor font backend missing")?;
    for reference in me_project::ProjectFontSettings::load(&host.state.project_root).map_err(super::error)?.ordered_refs() {
        if let Ok(font) = backend.resolve(&host.app, reference) && let Some(key) = font.key() {
            let key = CanvasFontFaceKey { guid: key.guid, face_index: key.face_index };
            if !keys.contains(&key) { keys.push(key); }
        }
    }
    let choices = backend.choices(&host.app);
    let stack = keys.iter().map(|key| {
        let font = choices.iter().find(|choice| choice.reference.guid == Some(key.guid) && choice.face == key.face_index)
            .ok_or_else(|| format!("published face missing for {key:?}"))?;
        let name = match Path::new(&font.reference.path).file_stem().and_then(|stem| stem.to_str()) {
            Some("MeTestLatin") => "Latin",
            Some("MeTestCjk") => "Cjk",
            Some("MeTestCollection") => "Collection",
            Some("MeTestExtra") => "Extra",
            _ => return Err(format!("unexpected fixture font path {}", font.reference.path)),
        };
        Ok(format!("{name}#{}", key.face_index))
    }).collect::<Result<_, String>>()?;
    let asset_issues = frame.missing_font_assets().iter().filter(|issue| issue.scope == CanvasFontScope::Text(text_entity))
        .map(|issue| (issue.issue.code().into(), issue.reference.as_ref().and_then(|reference| reference.guid))).collect();
    require(world.get::<UiText>(text_entity).is_some(), "layout target has no UiText")?;
    Ok(Sample { lines, line_height: layout.metrics().line_height, preferred: [preferred.preferred_width, preferred.preferred_height],
        rect: [rect.x, rect.y, rect.width, rect.height], stack, missing_codepoints: layout.missing_codepoints().iter().map(|&ch| ch as u32).collect(),
        asset_issues, committed_text: edit.as_ref().and_then(|edit| edit.committed_text.clone()), caret: edit.and_then(|edit| edit.caret_index) })
}

pub(super) fn equal<T: std::fmt::Debug + PartialEq>(id: &str, field: &str, actual: &T, expected: &T) -> Result<(), String> {
    require(actual == expected, format!("{id}: {field} {actual:?} != {expected:?}"))
}

fn near<const N: usize>(id: &str, field: &str, actual: [f32; N], expected: [f32; N]) -> Result<(), String> {
    require(actual.into_iter().zip(expected).all(|(a, b)| (a - b).abs() <= 0.01), format!("{id}: {field} {actual:?} != {expected:?}"))
}

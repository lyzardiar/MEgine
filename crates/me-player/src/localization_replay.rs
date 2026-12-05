//! Run a cooked or authoring localization project through native Player frames.

mod controls;

use crate::{args::Options, canvas::PlayerCanvas, canvas_events::CanvasEvent, headless_capture::begin_offscreen_session_with};
use me_app::App;
use me_ecs::{Entity, World};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_project::{StagingDir, localization_settings::{PROJECT_LOCALIZATION_REL_PATH, ProjectLocalizationSettings, StartupLocalePolicy, USER_LOCALE_REL_PATH, save_user_locale}};
use me_scene::{LocalizedParamValue, SceneName};
use me_script::{ScriptHost, call_canvas_global_callback, localization_api::LocalizationRuntime};
use me_ui_bridge::{CanvasRuntime, CanvasWheelDelta, canvas_localization::{ResolvedCanvasTexts, effective_ui_text, load_catalog, plain_text_layout, plain_text_lines}};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Deserialize)]
struct Replay { steps: Vec<Step> }

#[derive(Deserialize)]
struct Step {
    id: String,
    locales: Vec<String>,
    expected_locale: String,
    texts: BTreeMap<String, String>,
    #[serde(default)] params: Vec<ParamEdit>,
    #[serde(default)] scroll_to_end: bool,
    #[serde(default)] preserve_controls: bool,
    #[serde(default)] capture: Option<String>,
    #[serde(default)] button_width: Option<f32>,
    #[serde(default)] quest_height: Option<f32>,
    #[serde(default)] scroll: Option<(f32, f32, f32)>,
}

#[derive(Deserialize)]
struct ParamEdit { entity: String, name: String, value: LocalizedParamValue }

pub(super) fn run(app: &mut App, project: &Path, script_entry: Option<String>, options: &Options, input: &Path, output: &Path) -> Result<(), String> {
    let source = fs::read_to_string(input).map_err(|error| format!("{}: {error}", input.display()))?;
    let replay: Replay = ron::from_str(source.trim_start_matches('\u{feff}')).map_err(|error| format!("{}: {error}", input.display()))?;
    if replay.steps.is_empty() { return Err("Localization replay has no steps".into()); }
    let settings_path = project.join(PROJECT_LOCALIZATION_REL_PATH);
    let settings_before = fs::read(&settings_path).map_err(|error| error.to_string())?;
    let pref = project.join(USER_LOCALE_REL_PATH);
    let pref_before = fs::read(&pref).ok();
    fs::create_dir_all(output).map_err(|error| error.to_string())?;
    let sandbox = StagingDir::new(output).map_err(|error| error.to_string())?;
    let startup = check_startup(sandbox.path())?;
    let writable = sandbox.path().join("frame-session");
    fs::create_dir_all(&writable).map_err(|error| error.to_string())?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: options.no_gpu_timestamps, ..Default::default() }).map_err(|error| error.to_string())?;
    let (mut canvas, mut presentation) = begin_offscreen_session_with(app, project, None, script_entry, options, &gpu, (Some(&writable), |_| Ok(())))?;
    install_script(&mut app.world, &replay)?;
    canvas.refresh(app);
    let anchor = named(&mut app.world, "BtnConfirm")?;
    let button = app.world.resource::<CanvasRuntime>().frame().clipped_screen_rect(anchor).ok_or("BtnConfirm has no hit rectangle")?;
    let wide_only = [button.x + button.width - 5.0, button.y + button.height / 2.0];
    let [width, height] = canvas.target_size();
    let quest = named(&mut app.world, "Content")?;
    let mut english_layout = None;
    let mut points = Vec::new();
    for (index, step) in replay.steps.iter().enumerate() {
        let before_locale = app.world.resource::<LocalizationRuntime>().active_locale().to_owned();
        let before = counts(&app.world, &presentation);
        let mut queued = before;
        let before_epoch = app.world.resource::<LocalizationRuntime>().locale_epoch;
        let apply = |world: &mut World| call_canvas_global_callback(world, anchor, "playerLocalizationReplay", index as u32).map_err(|error| error.to_string());
        let controls = if step.preserve_controls {
            Some(controls::run(app, &mut canvas, &apply, &before_locale)?)
        } else {
            apply(&mut app.world)?;
            require(app.world.resource::<LocalizationRuntime>().active_locale() == before_locale, &step.id, "script changed the applied locale before the Canvas frame")?;
            queued = counts(&app.world, &presentation);
            tick(app, &canvas)?;
            let expected = before_epoch.wrapping_add(u64::from(before_locale != step.expected_locale));
            require(app.world.resource::<LocalizationRuntime>().locale_epoch == expected, &step.id, "locale changes were not coalesced to the final frame")?;
            None
        };
        if let Some(locale) = &step.capture {
            require(locale == &step.expected_locale, &step.id, "capture name must match the expected locale")?;
            let (rgba, _) = presentation.capture(app, &gpu, width, height)?;
            crate::write_png(&output.join(format!("player-{locale}-{width}x{height}.png")), &rgba, width, height)?;
        }
        if step.scroll_to_end { scroll_to_end(app, &mut canvas)?; }
        let mut row = check(&mut app.world, step, anchor, wide_only, [width, height], controls)?;
        if matches!(step.id.as_str(), "LC-04" | "LC-05-coalesce") {
            presentation.prepare_frame(app, &gpu)?;
        }
        let after = counts(&app.world, &presentation);
        let world = &app.world;
        let frame = world.resource::<CanvasRuntime>().frame();
        if matches!(step.id.as_str(), "LC-01" | "LC-04" | "LC-05-coalesce") {
            let layout = plain_text_layout(world, frame, quest).ok_or("quest layout unavailable")?;
            if step.id == "LC-01" { english_layout = Some(layout.clone()); }
            if step.id == "LC-04" {
                let display = effective_ui_text(world, quest).ok_or("quest text unavailable")?;
                let lines = plain_text_lines(display, &layout);
                let exact = lines.len() == 2 && lines.iter().zip([("任务 A{gold}", 120.0), ("收集 120 金币", 120.0)])
                    .all(|(&(text, width), (expected, px))| text == expected && (width - px).abs() <= 0.05);
                require(exact, &step.id, format!("same-frame quest lines: {lines:?}"))?;
                row["line_layout"] = json!(lines);
            }
            if step.id == "LC-05-coalesce" {
                let reused = english_layout.as_ref().is_some_and(|initial| std::sync::Arc::ptr_eq(initial, &layout));
                let delta = std::array::from_fn::<_, 4, _>(|index| after[index] - queued[index]);
                let queued_delta = std::array::from_fn::<_, 4, _>(|index| queued[index] - before[index]);
                require(queued_delta == [0; 4] && delta[0] > 0 && delta[2] == 0 && delta[3] == 1 && reused,
                    &step.id, format!("work queued={queued_delta:?}, frame={delta:?}, English quest reused={reused}"))?;
                row["work"] = json!({"queued": queued_delta, "frame": delta, "order": ["cache_hits", "shapes", "glyph_uploads", "locale_publications"], "english_quest_reused": reused});
            }
        }
        points.push(row);
    }
    require(fs::read(&settings_path).is_ok_and(|bytes| bytes == settings_before) && fs::read(&pref).ok() == pref_before, "startup", "replay changed the source configuration or preference")?;
    require(writable.join(USER_LOCALE_REL_PATH).is_file(), "startup", "runtime did not write the isolated Save preference")?;
    let report = json!({"schema_version":1,"dimensions":[width,height],"startup":startup,"checkpoints":points});
    fs::write(output.join(format!("player-{width}x{height}.json")), serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    println!("Player localization replay passed {} checkpoints at {width}x{height}", points.len());
    Ok(())
}

fn counts(world: &World, presentation: &crate::presentation::Presentation) -> [u64; 4] {
    let [hits, shapes] = world.resource::<CanvasRuntime>().frame().with_layout_text(|engine| engine.canvas_layout_counts());
    [hits, shapes, presentation.glyph_upload_count(), world.resource::<ResolvedCanvasTexts>().locale_publications()]
}

fn install_script(world: &mut World, replay: &Replay) -> Result<(), String> {
    let actions: Vec<_> = replay.steps.iter().map(|step| {
        let params: Vec<_> = step.params.iter().map(|edit| {
            let value = match &edit.value {
                LocalizedParamValue::Text(value) => json!(value),
                LocalizedParamValue::Int(value) => json!(value),
                LocalizedParamValue::Float { value, .. } => json!(value),
            };
            json!([edit.entity, edit.name, value])
        }).collect();
        json!({"locales":step.locales,"expected":step.expected_locale,"params":params})
    }).collect();
    let data = serde_json::to_string(&actions).map_err(|error| error.to_string())?;
    let script = format!(r#"
        const replay = {data};
        globalThis.playerLocalizationReplay = (_lo, _hi, index) => {{
            const row = replay[index];
            if (!Localization.getSupportedLocales().includes(row.expected)) throw Error("Missing supported locale " + row.expected);
            if (Localization.setLocale("not a tag")) throw Error("Invalid locale accepted");
            for (const tag of row.locales) if (!Localization.setLocale(tag)) throw Error("Rejected locale " + tag);
            if (Localization.getLocale() !== row.expected) throw Error("Unexpected pending locale");
            if (Localization.resolve("status.server") !== "SERVER ONLINE") throw Error("Unexpected script fallback");
            for (const [entity, name, value] of row.params) ME.uiText.setLocalizationParam(ME.findEntityByName(entity), name, value);
        }};
    "#);
    world.non_send_mut::<ScriptHost>().load_module(&script).map_err(|error| error.to_string())
}

fn scroll_to_end(app: &mut App, canvas: &mut PlayerCanvas) -> Result<(), String> {
    let viewport = named(&mut app.world, "Viewport")?;
    let position = controls::center(&app.world, viewport)?;
    canvas.apply_frame(app, vec![CanvasEvent::Wheel { position, delta: CanvasWheelDelta::Lines([0.0, -100.0]), shift: false }], 0.0, &[], None)?;
    Ok(())
}

fn check(world: &mut World, step: &Step, button: Entity, wide_only: [f32; 2], size: [u32; 2], controls: Option<Value>) -> Result<Value, String> {
    let mut texts = BTreeMap::new();
    let ids = step.texts.keys().map(|name| named(world, name).map(|entity| (name, entity))).collect::<Result<Vec<_>, _>>()?;
    let quest = named(world, "Content")?;
    let banner = named(world, "StretchBannerText")?;
    let scroller = named(world, "QuestScroll")?;
    let warnings = world.resource::<ResolvedCanvasTexts>().warning_count();
    let locale = world.resource::<LocalizationRuntime>();
    require(locale.active_locale() == step.expected_locale, &step.id, "unexpected applied locale")?;
    let runtime = world.resource::<CanvasRuntime>();
    let frame = runtime.frame();
    for (name, entity) in ids {
        let expected = &step.texts[name];
        let actual = effective_ui_text(world, entity).ok_or_else(|| format!("{} has no UiText", name))?;
        require(actual == expected, &step.id, format!("{name} is {actual:?}, expected {expected:?}"))?;
        let result = world.resource::<ResolvedCanvasTexts>().get(entity);
        let level = result.map(|result| result.level);
        let expected_level = match (name.as_str(), step.expected_locale.as_str()) {
            ("MissingKeyLabel", _) => Some(5),
            ("ServerFallbackLabel", tag) if tag != "en-US" => Some(4),
            ("ConfirmLabel", "zh-TW") => Some(2),
            ("LiteralVersionLabel", _) => None,
            _ => level,
        };
        require(level == expected_level, &step.id, format!("{name} has fallback level {level:?}, expected {expected_level:?}"))?;
        texts.insert(name, json!({"text":actual,"level":level,"source_locale":result.and_then(|result| result.locale.as_deref())}));
    }
    let rect = |entity| frame.effective_layout_rect(entity).map(|rect| rect.size().to_array()).ok_or_else(|| format!("missing layout for {entity:?}"));
    let button_size = rect(button)?;
    let quest_size = rect(quest)?;
    let banner_size = rect(banner)?;
    let content = runtime.scroll_status(world, scroller).ok_or("QuestScroll has no status")?;
    let scroll = [content.overflow[1], content.offset[1], content.normalized_position[1]];
    if let Some(width) = step.button_width {
        approx(&step.id, "button width and height", &button_size, &[width, 41.0])?;
        let hit = frame.hit_test(wide_only).is_some_and(|hit| hit.button == Some(button));
        require(hit == (width >= 149.0), &step.id, "button hit box did not follow the resolved text width")?;
    }
    if let Some(height) = step.quest_height { approx(&step.id, "quest width and height", &quest_size, &[160.0, height])?; }
    if let Some((overflow, offset, normalized)) = step.scroll { approx(&step.id, "scroll overflow, offset and normalized position", &scroll, &[overflow, offset, normalized])?; }
    if step.id == "LC-01" { require(warnings == 2, &step.id, format!("expected two distinct initial diagnostics, got {warnings}"))?; }
    let clipped = frame.clipped_screen_rect(quest).ok_or("quest content has no clipped bounds")?;
    let viewport = frame.clipped_screen_rect(content.viewport).ok_or("quest viewport has no clipped bounds")?;
    require(clipped.y >= viewport.y - 0.6 && clipped.y + clipped.height <= viewport.y + viewport.height + 0.6, &step.id, "quest content escaped its viewport clip")?;
    let lines = frame.text_intrinsic(banner).ok_or("banner has no measured text")?.line_count;
    let expected_banner = match (size, step.expected_locale.as_str()) {
        ([1280, 720], "en-US") => Some((384.0, 2)),
        ([1280, 720], "zh-CN") => Some((384.0, 1)),
        ([1024, 768], "en-US") => Some((332.55, 3)),
        ([1024, 768], "zh-CN") => Some((332.55, 2)),
        _ => None,
    };
    if let Some((width, count)) = expected_banner {
        approx(&step.id, "banner width and height", &banner_size, &[width, count as f32 * 25.0])?;
        require(lines == count, &step.id, format!("banner wraps to {lines} lines, expected {count}"))?;
    }
    Ok(json!({"id":step.id,"locale":locale.active_locale(),"locale_epoch":locale.locale_epoch,"warning_count":warnings,"texts":texts,
        "button":button_size,"quest":quest_size,"banner":banner_size,"banner_lines":lines,"scroll":scroll,"quest_clip":[clipped.x,clipped.y,clipped.width,clipped.height],"controls":controls}))
}

fn check_startup(root: &Path) -> Result<Value, String> {
    let first = root.join("policy-first");
    let second = root.join("policy-second");
    fs::create_dir_all(&first).and_then(|()| fs::create_dir_all(&second)).map_err(|error| error.to_string())?;
    let mut settings = ProjectLocalizationSettings { supported_locales: vec!["en-US".into(), "zh-CN".into()], ..Default::default() };
    settings.save(&first)?;
    save_user_locale(&first, "zh-CN")?;
    let boot = |writable: &Path| load_catalog(&first).map(|catalog| LocalizationRuntime::new(catalog, Some(writable)));
    require(boot(&first)?.active_locale() == "en-US", "startup", "DefaultLocale consumed the saved preference")?;
    settings.startup_policy = StartupLocalePolicy::SavedUserPreferenceOrDefault;
    settings.save(&first)?;
    let config = fs::read(first.join(PROJECT_LOCALIZATION_REL_PATH)).map_err(|error| error.to_string())?;
    require(boot(&first)?.active_locale() == "zh-CN", "startup", "second launch failed to restore the saved preference")?;
    require(boot(&second)?.active_locale() == "en-US", "startup", "second writable root inherited the first preference")?;
    let mut running = boot(&second)?;
    require(running.set_locale(" zh_cn "), "startup", "runtime rejected a normalized supported locale")?;
    running.apply_pending();
    require(boot(&second)?.active_locale() == "zh-CN", "startup", "runtime Save preference was not restored")?;
    save_user_locale(&first, "fr-FR")?;
    require(boot(&first)?.active_locale() == "en-US", "startup", "unsupported saved preference did not fall back")?;
    require(fs::read(first.join(PROJECT_LOCALIZATION_REL_PATH)).is_ok_and(|bytes| bytes == config) && !second.join(PROJECT_LOCALIZATION_REL_PATH).exists(), "startup", "runtime rewrote a project configuration")?;
    Ok(json!({"default_ignored_saved":true,"saved_restored":true,"separate_saves":true,"unsupported_fell_back":true,"settings_unchanged":true}))
}

fn tick(app: &mut App, canvas: &PlayerCanvas) -> Result<(), String> {
    canvas.tick_fixed(app).then_some(()).ok_or_else(|| "Player did not advance the localization frame".into())
}

fn named(world: &mut World, name: &str) -> Result<Entity, String> {
    world.query::<(Entity, &SceneName)>().iter(world).find_map(|(entity, found)| (found.0 == name).then_some(entity)).ok_or_else(|| format!("Missing fixture entity {name}"))
}

fn require(condition: bool, step: &str, message: impl std::fmt::Display) -> Result<(), String> {
    if condition { Ok(()) } else { Err(format!("{step}: {message}")) }
}

fn approx(step: &str, label: &str, actual: &[f32], expected: &[f32]) -> Result<(), String> {
    require(actual.iter().zip(expected).all(|(actual, expected)| (actual - expected).abs() <= 0.05), step, format_args!("{label} is {actual:?}, expected {expected:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localization_replay_fixture_and_startup_policies() {
        let input = include_str!("../../../assets/canvas-localization/inputs/replay.ron");
        let replay: Replay = ron::from_str(input).unwrap();
        assert_eq!(replay.steps.len(), 7);
        let sandbox = StagingDir::new(&std::env::temp_dir()).unwrap();
        check_startup(sandbox.path()).unwrap();
    }
}

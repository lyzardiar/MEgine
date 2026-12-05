//! Exercises the production editor world, Canvas frame and offscreen Game capture.

use std::{error::Error, fs, path::{Path, PathBuf}};

use me_app::App;
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_platform::{KeyCode, Modifiers, MouseButton};
use me_scene::{LocalizedTextBinding, SceneName, TransactionLog, UiText, load_scene_ron};
use me_script::localization_api::LocalizationRuntime;
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind, pointer::PointerAction};
use me_ui_bridge::{CanvasImeEvent, CanvasKeySample, CanvasPointerSample, CanvasRuntime, CanvasWheelDelta, CanvasWheelSample, canvas_localization::{ResolvedCanvasTexts, effective_dropdown_caption, effective_ui_text, plain_text_layout, plain_text_lines}};
use serde_json::{Value, json};

use crate::{compositor::EditorCompositor, localization_preview, state::{EditorState, GameAspect}};

#[path = "headless_localization_authoring.rs"]
mod authoring;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;
const FIXTURE: &str = "assets/canvas-localization";
const EVIDENCE: &str = "tmp/docs-artifacts";
const LARGE: [u32; 2] = [1280, 720];
const SMALL: [u32; 2] = [1024, 768];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-localization")?;
    Some((|| {
        if !args.iter().any(|arg| arg == "--nographics") { return Err("expected --nographics".into()); }
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected --verify-localization <dir>")?;
        let output = PathBuf::from(output);
        std::thread::Builder::new().name("localization-editor-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Localization verification panicked")??;
        Ok(())
    })())
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

struct Editor {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
}

impl Editor {
    fn open(project: &Path) -> Result<Self> {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
        let limits = gpu.device.limits();
        let mut app = crate::build_editor_app(true);
        app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: limits.max_texture_dimension_2d, dpi_scale: 1.0 });
        let mut state = EditorState::for_project(project.to_owned(), me_project::asset_mount(project));
        state.game_aspect = GameAspect::Free;
        state.game_maximize_on_play = false;
        state.show_gizmos = false;
        state.open_scene_document(&scene_path(project)?, &mut app)?;
        app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        app.tick_edit_only();
        let mut compositor = EditorCompositor::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        crate::font_watcher::frame_start(&mut state, &mut app, &mut compositor, std::time::Instant::now());
        Ok(Self { app, state, compositor })
    }

    fn entity(&mut self, name: &str) -> Result<Entity> {
        Ok(self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world).find_map(|(entity, candidate)| (candidate.0 == name).then_some(entity))
            .ok_or_else(|| format!("missing fixture entity {name}"))?)
    }

    fn locale(&mut self, tags: &[&str]) -> Result {
        if self.state.is_playing {
            let mut runtime = self.app.world.resource_mut::<LocalizationRuntime>();
            for tag in tags {
                if !runtime.set_locale(tag) { return Err(format!("fixture locale was rejected: {tag}").into()); }
            }
        } else { self.state.tools.localization.preview_locale = tags.last().map(|tag| (*tag).to_owned()); }
        Ok(())
    }

    fn quest_layout(&mut self) -> Result<std::sync::Arc<me_ui::CachedLayout>> {
        let entity = self.entity("Content")?;
        let world = &self.app.world;
        plain_text_layout(world, world.resource::<CanvasRuntime>().frame(), entity).ok_or_else(|| "quest layout unavailable".into())
    }

    fn localization_counts(&self) -> [u64; 4] {
        let world = &self.app.world;
        let [hits, shapes] = world.resource::<CanvasRuntime>().frame().with_layout_text(|engine| engine.canvas_layout_counts());
        [hits, shapes, self.compositor.canvas_atlas.upload_count(), world.resource::<ResolvedCanvasTexts>().locale_publications()]
    }

    fn observe(&mut self, [width, height]: [u32; 2], capture: Option<&Path>) -> Result<Value> {
        let [button, label, scroll, content, bonus, missing, server, literal, banner, dropdown] =
            ["BtnConfirm", "ConfirmLabel", "QuestScroll", "Content", "BonusLabel", "MissingKeyLabel", "ServerFallbackLabel", "LiteralVersionLabel", "StretchBannerText", "LocaleDropdown"]
                .map(|name| self.entity(name));
        let (button, label, scroll, content, bonus, missing, server, literal, banner, dropdown) =
            (button?, label?, scroll?, content?, bonus?, missing?, server?, literal?, banner?, dropdown?);
        let slot = UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
        self.state.sync_game_slot(&mut self.app, slot);
        let (scene, w, h) = self.compositor.prepare_game_capture(&mut self.app, &mut self.state, slot).ok_or("Game viewport unavailable")?;
        if let Some(path) = capture { self.compositor.capture_prepared_game(&scene, w, h)?.save(path)?; }
        let world = &self.app.world;
        let runtime = world.resource::<CanvasRuntime>();
        let frame = runtime.frame();
        let texts = world.resource::<ResolvedCanvasTexts>();
        let scroll = runtime.scroll_status(world, scroll).ok_or("ScrollRect unavailable")?;
        let rect = frame.effective_layout_rect(button).ok_or("button geometry unavailable")?;
        let button_rect = frame.node(button).ok_or("button unavailable")?.target_rect;
        let center = [button_rect.x + 0.5 * button_rect.width, button_rect.y + 0.5 * button_rect.height];
        let content_node = frame.node(content).ok_or("content geometry unavailable")?;
        let quest = frame.text_intrinsic(content).ok_or("quest text unavailable")?;
        let banner_metrics = frame.text_intrinsic(banner).ok_or("banner text unavailable")?;
        let banner_rect = frame.effective_layout_rect(banner).ok_or("banner geometry unavailable")?;
        let language = world.resource::<LocalizationRuntime>();
        Ok(json!({
            "active": language.active_locale(), "epoch": language.locale_epoch, "warnings": texts.warning_count(),
            "button": effective_ui_text(world, label), "button_size": rect.size().to_array(),
            "button_fallback_level": texts.get(label).map(|result| result.level),
            "button_source_locale": texts.get(label).and_then(|result| result.locale.as_deref()),
            "hit_button": frame.hit_test(center).is_some_and(|hit| hit.button == Some(button)),
            "quest": effective_ui_text(world, content), "quest_lines": quest.line_count, "quest_height": quest.preferred_height,
            "clip_matches_viewport": content_node.clip == frame.node(scroll.viewport).map(|node| node.target_rect),
            "overflow": scroll.overflow[1], "top": scroll.offset[1], "normalized_y": scroll.normalized_position[1],
            "bonus": effective_ui_text(world, bonus), "missing": effective_ui_text(world, missing),
            "dropdown": world.get::<me_scene::UiDropdown>(dropdown).map(|dropdown_value| dropdown_value.options.iter().enumerate().map(|(i, option)| texts.option(dropdown, i).map_or(option.text.as_str(), |result| result.text.as_str())).collect::<Vec<_>>()),
            "server": effective_ui_text(world, server), "literal": effective_ui_text(world, literal),
            "banner_width": banner_rect.size().x, "banner_height": banner_rect.size().y, "banner_lines": banner_metrics.line_count
        }))
    }

    fn scroll_quest(&mut self, lines: f32) -> Result {
        let entity = self.entity("Viewport")?;
        let rect = self.app.world.resource::<CanvasRuntime>().frame().node(entity).ok_or("viewport geometry unavailable")?.target_rect;
        self.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
            runtime.route_wheel(world, CanvasWheelSample { pointer_id: 0,
                position: [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0],
                delta: CanvasWheelDelta::Lines([0.0, lines]), shift: false, time: 1 });
        });
        Ok(())
    }

    fn param(&mut self, entity: &str, name: &str, value: me_scene::LocalizedParamValue) -> Result {
        let entity = self.entity(entity)?;
        self.app.world.get_mut::<LocalizedTextBinding>(entity).ok_or("missing author binding")?.params.insert(name.to_owned(), value);
        Ok(())
    }

    fn click_canvas(&mut self, entity: Entity, time: u64) -> Result {
        let rect = self.app.world.resource::<CanvasRuntime>().frame().node(entity).ok_or("control geometry unavailable")?.target_rect;
        let position = Some([rect.x + rect.width / 2.0, rect.y + rect.height / 2.0]);
        self.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
            for action in [PointerAction::Press(MouseButton::Left), PointerAction::Release(MouseButton::Left)] {
                runtime.route_pointer(world, CanvasPointerSample { pointer_id: 0, action, position, time });
            }
        });
        Ok(())
    }

    fn transaction_depths(&self) -> [usize; 2] {
        let log = self.app.world.resource::<TransactionLog>();
        [log.undo_len(), log.redo_len()]
    }
}

fn scene_path(project: &Path) -> Result<PathBuf> {
    Ok(me_project::Project::open(project)?.scene(None, me_project::Role::Editor, true)?.absolute)
}

fn verify(output: &Path) -> Result {
    let evidence = std::path::absolute(EVIDENCE)?;
    let output = std::path::absolute(output)?;
    if output == evidence || !output.starts_with(&evidence) || output.components().any(|part| matches!(part, std::path::Component::ParentDir)) {
        return Err(format!("output must be a subdirectory of {EVIDENCE}").into());
    }
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    if !output.starts_with(evidence.canonicalize()?) { return Err("output resolves outside the evidence directory".into()); }
    let project = output.join(format!("editor-project-{}", std::process::id()));
    fs::create_dir(&project)?;
    let scratch = Scratch(project);
    crate::headless_canvas::copy_fixture(Path::new(FIXTURE), &scratch.0)?;
    let mut editor = Editor::open(&scratch.0)?;
    let mut report = json!({});
    let mut failures = Vec::new();
    let result = (|| -> Result {
        verify_runtime(&mut editor, &output, &mut report, &mut failures)?;
        verify_preview(&mut editor, &scratch.0, &mut report, &mut failures)?;
        authoring::verify(&mut editor, &scratch.0, &mut report, &mut failures)
    })();
    if let Err(error) = result { failures.push(error.to_string()); }
    report["failures"] = json!(failures);
    fs::write(output.join("editor_localization.json"), serde_json::to_vec_pretty(&report)?)?;
    if failures.is_empty() { println!("Localization Editor verification passed: {}", output.display()); Ok(()) }
    else { Err(failures.join("; ").into()) }
}

fn expect(failures: &mut Vec<String>, name: &str, pass: bool) {
    if !pass { failures.push(name.to_owned()); }
}

fn near(value: &Value, expected: f64) -> bool { value.as_f64().is_some_and(|actual| (actual - expected).abs() <= 0.05) }

fn geometry(row: &Value, width: f64, lines: usize, distance: f64, top: f64) -> bool {
    near(&row["button_size"][0], width) && near(&row["button_size"][1], 41.0) && row["quest_lines"] == lines
        && near(&row["quest_height"], lines as f64 * 25.0) && near(&row["overflow"], distance) && near(&row["top"], top)
        && near(&row["normalized_y"], if distance == 0.0 { 1.0 } else { 1.0 - top / distance })
        && row["hit_button"] == true && row["clip_matches_viewport"] == true
}

fn verify_runtime(editor: &mut Editor, output: &Path, report: &mut Value, failures: &mut Vec<String>) -> Result {
    use me_scene::LocalizedParamValue::{Int, Text};
    editor.state.enter_play_mode(&mut editor.app);
    if !editor.state.is_playing { return Err("Editor did not enter Play".into()); }
    let wide_en = editor.observe(LARGE, Some(&output.join("editor_en_1280x720.png")))?;
    let narrow_en = editor.observe(SMALL, Some(&output.join("editor_en_1024x768.png")))?;
    editor.observe(LARGE, None)?;
    let english_layout = editor.quest_layout()?;
    editor.scroll_quest(-30.0)?;
    let initial = editor.observe(LARGE, None)?;
    expect(failures, "LC-01 English geometry, diagnostics and literal", geometry(&initial, 149.0, 6, 75.0, 75.0)
        && initial["button"] == "CONFIRM ORDER" && initial["warnings"] == 2 && initial["bonus"] == "Bonus: {bonus} GP"
        && initial["missing"] == "[!hud.missing_key]" && initial["literal"] == "v2.0 LITERAL");
    editor.locale(&["fr-FR"])?;
    let french = editor.observe(LARGE, None)?;
    expect(failures, "LC-02 French layout and partial clamp", geometry(&french, 114.0, 4, 25.0, 25.0)
        && french["button"] == "CONFIRMER" && french["server"] == "SERVER ONLINE");
    editor.locale(&["zh-CN"])?;
    let chinese = editor.observe(LARGE, Some(&output.join("editor_zh_1280x720.png")))?;
    let narrow_zh = editor.observe(SMALL, Some(&output.join("editor_zh_1024x768.png")))?;
    expect(failures, "LC-03 Chinese layout and zero clamp", geometry(&chinese, 64.0, 2, 0.0, 0.0)
        && chinese["button"] == "确认" && chinese["server"] == "SERVER ONLINE");
    editor.param("BonusLabel", "bonus", Int(250))?;
    editor.param("Content", "player", Text("A{gold}".into()))?;
    let mut params = editor.observe(LARGE, Some(&output.join("editor_lc04.png")))?;
    let layout = editor.quest_layout()?;
    let lines = plain_text_lines(params["quest"].as_str().ok_or("missing quest text")?, &layout);
    let exact = lines.len() == 2 && lines.iter().zip([("任务 A{gold}", 120.0), ("收集 120 金币", 120.0)])
        .all(|(&(text, width), (expected, px))| text == expected && (width - px).abs() <= 0.05);
    expect(failures, "LC-04 single-pass parameter expansion and exact lines", params["bonus"] == "奖励 250 GP"
        && params["quest"] == "任务 A{gold} 收集 120 金币" && exact && geometry(&params, 64.0, 2, 0.0, 0.0));
    params["line_layout"] = json!(lines);
    editor.locale(&["zh-TW"])?;
    let chain = editor.observe(LARGE, None)?;
    editor.param("Content", "player", Text("Hero".into()))?;
    let before = editor.localization_counts();
    editor.locale(&["en-US", "fr-FR", "zh-CN", "en-US"])?;
    let queued = editor.localization_counts();
    let combined = editor.observe(LARGE, Some(&output.join("editor_lc05.png")))?;
    let after = editor.localization_counts();
    let reused = std::sync::Arc::ptr_eq(&english_layout, &editor.quest_layout()?);
    let delta = std::array::from_fn::<_, 4, _>(|index| after[index] - queued[index]);
    let queued_delta = std::array::from_fn::<_, 4, _>(|index| queued[index] - before[index]);
    expect(failures, "LC-05 intermediate languages perform no work; final English reuses layout and glyphs",
        queued_delta == [0; 4] && delta[0] > 0 && delta[2] == 0 && delta[3] == 1 && reused);
    let work = json!({"queued": queued_delta, "frame": delta, "order": ["cache_hits", "shapes", "glyph_uploads", "locale_publications"], "english_quest_reused": reused});
    expect(failures, "LC-05 explicit chain and one locale epoch", chain["active"] == "zh-TW" && chain["button"] == "确认"
        && chain["button_fallback_level"] == 2 && chain["button_source_locale"] == "zh-CN" && geometry(&chain, 64.0, 2, 0.0, 0.0)
        && combined["active"] == "en-US" && combined["button"] == "CONFIRM ORDER" && combined["bonus"] == "Bonus: 250 GP"
        && combined["epoch"].as_u64() == chain["epoch"].as_u64().map(|epoch| epoch + 1) && geometry(&combined, 149.0, 6, 75.0, 0.0));
    expect(failures, "LC-08 responsive banner geometry", near(&wide_en["banner_width"], 384.0) && near(&narrow_en["banner_width"], 332.55)
        && near(&chinese["banner_width"], 384.0) && near(&narrow_zh["banner_width"], 332.55)
        && [(&wide_en, 2), (&narrow_en, 3), (&chinese, 1), (&narrow_zh, 2)].into_iter()
            .all(|(row, lines)| row["banner_lines"] == lines && near(&row["banner_height"], f64::from(lines) * 25.0)));
    *report = json!({"LC-01": initial, "LC-02": french, "LC-03": chinese, "LC-04": params, "LC-05": {"chain": chain, "combined": combined, "work": work},
        "LC-08": {"1280x720": {"en-US": wide_en, "zh-CN": chinese}, "1024x768": {"en-US": narrow_en, "zh-CN": narrow_zh}}});
    report["LC-06"] = verify_controls(editor, failures)?;
    editor.state.exit_play_mode(&mut editor.app);
    Ok(())
}

fn verify_controls(editor: &mut Editor, failures: &mut Vec<String>) -> Result<Value> {
    let input = editor.entity("NameInput")?;
    let placeholder = editor.entity("EmptyInputPlaceholder")?;
    let dropdown = editor.entity("LocaleDropdown")?;
    editor.click_canvas(input, 10)?;
    editor.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
        runtime.route_text(world, "User_9", 11);
        runtime.route_key(world, CanvasKeySample { key: KeyCode::ArrowLeft, modifiers: Modifiers { shift: true, ..Default::default() }, time: 12 }, None);
        runtime.route_ime(world, CanvasImeEvent::Preedit("昵称", Some((0, 6))), 13);
    });
    let input_state = |editor: &Editor| editor.app.world.resource::<CanvasRuntime>().input_state(&editor.app.world, input);
    let before = input_state(editor).ok_or("input state unavailable")?;
    editor.locale(&["zh-CN"])?;
    editor.observe(LARGE, None)?;
    let after = input_state(editor).ok_or("input state unavailable after switch")?;
    let matching_input = before.committed_text.as_deref() == Some("User_9") && before.composing && after.composing
        && before.committed_text == after.committed_text && before.caret_index == after.caret_index && before.selection == after.selection
        && before.preedit_underlines == after.preedit_underlines
        && effective_ui_text(&editor.app.world, placeholder) == Some("请输入昵称");
    expect(failures, "LC-06 input, selection, IME and localized placeholder", matching_input);
    editor.locale(&["en-US"])?;
    editor.observe(LARGE, None)?;
    editor.click_canvas(dropdown, 20)?;
    let read_dropdown = |editor: &Editor| {
        let world = &editor.app.world;
        let value = world.get::<me_scene::UiDropdown>(dropdown)?.value;
        let popup = world.resource::<CanvasRuntime>().open_dropdown()?;
        (popup.host.entity == dropdown).then_some((value, popup.highlighted_index))
    };
    let before = read_dropdown(editor);
    editor.locale(&["zh-CN"])?;
    editor.observe(LARGE, None)?;
    let after = read_dropdown(editor);
    let localized = editor.app.world.resource::<ResolvedCanvasTexts>();
    let options = [0, 1, 2].map(|index| localized.option(dropdown, index).map(|result| result.text.as_str()));
    let matching_dropdown = before.is_some() && before == after && options.iter().all(Option::is_some)
        && effective_dropdown_caption(&editor.app.world, dropdown) == options[1];
    expect(failures, "LC-06 open dropdown survives localization", matching_dropdown);
    Ok(json!({"input": matching_input, "dropdown": matching_dropdown, "dropdown_state": after, "options": options}))
}

fn verify_preview(editor: &mut Editor, project: &Path, report: &mut Value, failures: &mut Vec<String>) -> Result {
    let depths = editor.transaction_depths();
    let dirty_before = editor.state.scene_dirty;
    localization_preview::sync(&mut editor.state, &mut editor.app.world);
    editor.locale(&["fr-FR"])?;
    let preview = editor.observe(LARGE, None)?;
    expect(failures, "LC-07 clean preview preserves history", !dirty_before && !editor.state.scene_dirty && editor.transaction_depths() == depths);
    editor.state.scene_dirty = true;
    editor.state.enter_play_mode(&mut editor.app);
    let play = editor.observe(LARGE, None)?;
    editor.locale(&["zh-CN"])?;
    let switched = editor.observe(LARGE, None)?;
    editor.state.exit_play_mode(&mut editor.app);
    let stopped = editor.observe(LARGE, None)?;
    let author_locale = editor.state.tools.localization.preview_locale.as_deref();
    let stop_isolated = play["active"] == "en-US" && switched["active"] == "zh-CN" && stopped["active"] == "fr-FR"
        && author_locale == Some("fr-FR") && editor.state.scene_dirty && editor.transaction_depths() == depths
        && !project.join("Save/localization_user.ron").exists();
    expect(failures, "UE-LC-05 Play startup and Stop isolation", stop_isolated);
    report["UE-LC-05-play-stop"] = json!({"pass": stop_isolated, "start": play["active"], "runtime": switched["active"],
        "stopped": stopped["active"], "author_preview": author_locale, "dirty_after_stop": editor.state.scene_dirty, "undo_redo": editor.transaction_depths()});
    let path = scene_path(project)?;
    let label = editor.entity("ConfirmLabel")?;
    let literal = editor.app.world.get::<UiText>(label).ok_or("fixture missing author label")?.text.clone();
    let binding = editor.app.world.get::<LocalizedTextBinding>(label).cloned().ok_or("fixture missing localization binding")?;
    editor.state.save_current_scene(&mut editor.app);
    let first = fs::read(&path)?;
    let document = load_scene_ron(&path)?;
    let binary = project.join("verification.mscene.bin");
    me_scene::format::save_scene_bin(&binary, &document)?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    let label = editor.entity("ConfirmLabel")?;
    editor.state.save_current_scene(&mut editor.app);
    expect(failures, "LC-07 saved author fields, stable bytes and binary equality", first == fs::read(&path)?
        && document == me_scene::format::load_scene_bin(&binary)? && editor.app.world.get::<UiText>(label).is_some_and(|text| text.text == literal)
        && editor.app.world.get::<LocalizedTextBinding>(label) == Some(&binding));
    let toolbar = verify_toolbar(&editor.state);
    expect(failures, "UE-LC-06 Game toolbar geometry", toolbar["pass"] == true);
    report["LC-07"] = json!({"preview": preview["active"], "play": play["active"], "stopped": stopped["active"], "undo_redo": depths});
    report["UE-LC-06-toolbar"] = json!(toolbar);
    Ok(())
}

fn verify_toolbar(state: &EditorState) -> Value {
    let mut samples = Vec::new();
    let mut failures = Vec::new();
    let mut max_overflow = 0.0_f64;
    for width_px in 220..=800 {
        let width = width_px as f32;
        let mut tree = UiTree::new();
        let root = tree.spawn("LocalizationToolbarCheck", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(32.0), ..Default::default() });
        tree.set_root(root);
        let bar = crate::viewport_tabs::build_game_toolbar(&mut tree, state, crate::game_input::GamePixelStatus::Disabled, width, 0, false);
        tree.add_child(root, bar);
        tree.compute_layout(width, 32.0);
        let (mut row, controls) = authoring::audit_surface(&tree, &["GameToolbar"], UiRect { x: 0.0, y: 0.0, width, height: 32.0 });
        let misses = controls.iter().filter(|id| !authoring::hit_control(&tree, id)).collect::<Vec<_>>();
        let required = ["GameAspectBtn", "GameLocalePreviewBtn", "GameMaxOnPlayBtn", "GameMuteBtn", "GameStatsBtn", "GameGizmosBtn"]
            .into_iter().chain((width_px >= 560).then_some(["GameLocalePrevBtn", "GameLocaleNextBtn"]).into_iter().flatten())
            .all(|id| controls.iter().any(|name| name == id));
        let overflow = row["overflow_x"].as_f64().unwrap();
        max_overflow = max_overflow.max(overflow);
        row["width"] = json!(width);
        row["hit_misses"] = json!(misses);
        row["pass"] = json!(row["pass"] == true && overflow == 0.0 && misses.is_empty() && required);
        if row["pass"] != true { failures.push(row.clone()); }
        if [220, 240, 359, 360, 559, 560, 660, 674, 675, 800].contains(&width_px) { samples.push(row); }
    }
    json!({"pass": failures.is_empty(), "checked_widths": 581, "failed_widths": failures.len(),
        "max_overflow_x": max_overflow, "samples": samples, "first_failures": failures.into_iter().take(12).collect::<Vec<_>>()})
}

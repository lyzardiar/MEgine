//! No-window verification for the Editor font surfaces and publication scheduling.

mod formal;
mod runtime;

use crate::{compositor::EditorCompositor, controls_ctx::hover_name, font_importer, font_settings_ui,
    font_watcher::{EditorFontBridge, FontBackend, FontChoice, FontIssue, FontRef, FontSnapshot, ImportView, Observation, Specimen, Watcher},
    inspector_font_ui as font_ui, state::{EditorState, FocusPanel}, workspace::find_rect};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_scene::{TransactionLog, UiText};
use me_ui::{UiStyle, UiTree, WidgetKind};
use std::{fs, path::Path, sync::Arc, time::{Duration, Instant}};
use winit::{event::Ime, keyboard::KeyCode};

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result<(), String>> {
    let index = args.iter().position(|arg| arg == "--verify-canvas-font-assets")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-font-assets requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected --verify-canvas-font-assets <output directory>")?;
        let output = Path::new(output);
        let project = args.iter().position(|arg| arg == "--project").map(|index| {
            args.get(index + 1).filter(|arg| !arg.starts_with("--")).map(Path::new).ok_or("expected --project <project directory>")
        }).transpose()?;
        let contract_only = args.iter().any(|arg| arg == "--editor-contract-only");
        if args.iter().any(|arg| arg == "--fa-dynamics") {
            require(!contract_only, "--fa-dynamics requires offscreen Game capture")?;
            let project = project.ok_or("--fa-dynamics requires --project <FA fixture>")?;
            let wide = args.iter().position(|arg| arg == "--wide-font").and_then(|index| args.get(index + 1))
                .filter(|arg| !arg.starts_with("--")).ok_or("--fa-dynamics requires --wide-font <signed-off MeTestLatin.ttf>")?;
            return formal::run(project, Path::new(wide), output);
        }
        require(project.is_none() || !contract_only, "--project requires the full offscreen font probe")?;
        let mut receipt = verify(output)?;
        if !contract_only {
            let runtime = runtime::verify(output).and_then(|mut line| {
                if let Some(project) = project { line.push_str(&format!("\n{}", runtime::capture_project(project, output)?)); }
                Ok(line)
            });
            receipt.push_str(&format!("{}\n", runtime.as_ref().map_or_else(|error| format!("live_scene_game=FAILED {error}"), |line| line.clone())));
            fs::write(output.join("canvas-font-editor.txt"), &receipt).map_err(|error| error.to_string())?;
            print!("{receipt}");
            runtime.map(|_| ())
        } else {
            fs::write(output.join("canvas-font-editor.txt"), &receipt).map_err(|error| error.to_string())?;
            print!("{receipt}");
            Ok(())
        }
    })())
}

fn require(test: bool, message: impl Into<String>) -> Result<(), String> { if test { Ok(()) } else { Err(message.into()) } }

fn verify(out: &Path) -> Result<String, String> {
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let stage = me_project::StagingDir::new(out).map_err(|e| e.to_string())?;
    let root = stage.path();
    let path = root.join("assets/Fixture.ttc");
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&path, "complete").map_err(|e| e.to_string())?;
    let mut app = crate::build_editor_app(true);
    let actual = real_asset_roundtrip(root, &mut app)?;
    app.world.insert_resource(EditorFontBridge(Arc::new(FixtureBridge)));
    app.tick_edit_only();
    let mut state = EditorState::for_project(root.to_owned(), root.join("assets"));
    let settings = settings(&mut state, &mut app)?;
    let importer = importer(&mut state, &mut app, &path)?;
    let inspector = inspector(&mut state, &mut app)?;
    publisher(root)?;
    Ok(format!("editor_authoring=real shared assets and scene transactions; fixture registry for narrow controls\n{actual}\n{settings}\n{importer}\n{inspector}\npublisher=6 retry intervals keep epoch; complete input publishes once; duplicate suppressed\nFixed FA-01..08 fixture and package parity: run in QA batch\n"))
}

fn make_collection() -> Vec<u8> {
    let font = include_bytes!("../../me-ui/assets/fonts/lucide.ttf");
    let count = u16::from_be_bytes([font[4], font[5]]) as usize;
    let mut collection = b"ttcf\0\x01\0\0\0\0\0\x02\0\0\0\0\0\0\0\0".to_vec();
    for i in 0..2 {
        let start = collection.len();
        collection[12 + i * 4..16 + i * 4].copy_from_slice(&(start as u32).to_be_bytes());
        let mut face = font.to_vec();
        for j in 0..count {
            let offset = 12 + j * 16 + 8;
            let current = u32::from_be_bytes(face[offset..offset + 4].try_into().unwrap());
            face[offset..offset + 4].copy_from_slice(&(current + start as u32).to_be_bytes());
        }
        collection.extend(face);
        while collection.len() % 4 != 0 { collection.push(0); }
    }
    collection
}

fn real_asset_roundtrip(root: &Path, app: &mut App) -> Result<String, String> {
    let stage = me_project::StagingDir::new(root).map_err(|error| error.to_string())?;
    let root = stage.path();
    let dir = root.join("assets");
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let ttc = dir.join("RealCollection.ttc");
    let bytes = make_collection();
    fs::write(&ttc, &bytes).map_err(|error| error.to_string())?;
    let mut state = EditorState::for_project(root.to_owned(), dir);
    state.selected_asset = Some(ttc.clone());
    state.focus_panel = FocusPanel::Project;
    font_importer::sync(&mut state, app);
    let sidecar = me_asset::AssetMeta::sidecar_path(&ttc);
    let parse = || me_asset::AssetMeta::read(&ttc, "assets/RealCollection.ttc", me_asset::ImporterKind::Font).map_err(|error| error.to_string());
    let first = parse()?;
    require(first.font.face_index == 0, "fresh shared font sidecar is not face 0")?;
    require(font_importer::command("FontFaceNextBtn", &mut state, app, None), "real collection selector did not open")?;
    require(font_importer::command("FontImportApplyBtn", &mut state, app, None), "real Apply was not routed")?;
    let applied = parse()?;
    require(applied.font.face_index == 1 && applied.guid == first.guid, "real Apply did not change face with stable GUID")?;
    let saved = fs::read(&sidecar).map_err(|error| error.to_string())?;
    let backend = crate::font_watcher::backend(app).ok_or("shared asset host missing")?;
    require(matches!(backend.observe(root, false), Observation::Ready { .. }), "real font scan did not prepare a snapshot")?;
    require(font_importer::command("FontFacePrevBtn", &mut state, app, None), "real previous collection face was not routed")?;
    fs::write(&ttc, b"ttcf").map_err(|error| error.to_string())?;
    require(font_importer::command("FontImportApplyBtn", &mut state, app, None), "real failed Apply was not routed")?;
    require(fs::read(&sidecar).map_err(|error| error.to_string())? == saved && !state.scene_dirty, "real failed Apply changed sidecar or scene")?;
    require(matches!(backend.observe(root, false), Observation::PendingWrite), "real half-write did not defer publication")?;
    fs::write(&ttc, &bytes).map_err(|error| error.to_string())?;
    match backend.observe(root, false) { Observation::Ready { .. } | Observation::Unchanged => {}, _ => return Err("restored real font is still pending".into()) }
    Ok("shared_importer=real TTC 0→1, same GUID, failed Apply preserves sidecar bytes, half-write defers snapshot".into())
}

fn click(state: &mut EditorState, app: &mut App, id: &str) -> Result<(), String> {
    require(crate::control_actions::handle_unity_command(id, state, app, None), format!("unhandled {id}"))
}

fn center(tree: &UiTree, id: &str, width: f32) -> Result<(), String> {
    let rect = find_rect(tree, id).ok_or_else(|| format!("missing {id}"))?;
    require(rect.width >= 20.0 && rect.height >= 20.0 && rect.x >= -0.01 && rect.x + rect.width <= width + 0.01,
        format!("{id} exceeds {width}px or has a small hit target: {rect:?}"))?;
    let hit = hover_name(tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    require(hit == id, format!("{id} center hits {hit:?}"))
}

fn settings(state: &mut EditorState, app: &mut App) -> Result<String, String> {
    click(state, app, "SettingsCat_TextFonts")?;
    let model = state.project_root.join("ProjectSettings/FontSettings.ron");
    let mut tree = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), app, state, 880.0, 640.0);
    require(find_rect(&tree, "SettingsPane").is_some() && !model.exists(), "880x640 Settings browsing must not write")?;
    click(state, app, "ProjFontInitDeterministicBtn")?;
    require(model.is_file() && !state.scene_dirty, "settings init must leave scene clean")?;
    require(font_ui::key(state, app, Some(KeyCode::KeyZ), None, true, false, false), "project Ctrl+Z not mapped")?;
    require(!model.exists() && !state.scene_dirty, "project Ctrl+Z must restore no file and leave scene clean")?;
    click(state, app, "ProjFontRedoBtn")?;
    for n in 0..17 {
        font_settings_ui::pick(state, app, font_ui::Placement::Add, Some(FixtureBridge::extra(n)));
    }
    tree = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), app, state, 880.0, 640.0);
    let add = tree.iter().find_map(|(_, item)| (item.name == "ProjFontAddFallbackBtn").then_some(&item.kind));
    let scroll = state.font_settings.scroll_max.get();
    require(matches!(add, Some(WidgetKind::Panel)) && (scroll - 527.0).abs() < 0.1, "16/16 cap or 527px narrow Settings scroll missing")?;
    let pane = find_rect(&tree, "SettingsPane").ok_or("Settings pane missing")?;
    require(font_ui::wheel(&tree, state, app, [pane.x + pane.width / 2.0, pane.y + pane.height / 2.0], -100.0),
        "wheel did not reach the Settings pane")?;
    tree = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), app, state, 880.0, 640.0);
    center(&tree, "ProjFontSystemFallbackToggle", 880.0)?;
    state.is_playing = true;
    let before = fs::read(&model).map_err(|error| error.to_string())?;
    click(state, app, "ProjFontSystemFallbackToggle")?;
    require(fs::read(&model).map_err(|error| error.to_string())? == before && !state.scene_dirty, "Play settings write escaped")?;
    state.is_playing = false;
    state.active_modal = crate::state::ActiveModal::None;
    Ok(format!("settings=880x640, browse zero writes, independent Undo/Redo, 16/16 capped, Play read only, scroll_max={:.1}px", state.font_settings.scroll_max.get()))
}

fn importer(state: &mut EditorState, app: &mut App, path: &Path) -> Result<String, String> {
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(path.to_owned());
    font_importer::sync(state, app);
    let meta = me_asset::AssetMeta::sidecar_path(path);
    let applied = fs::read_to_string(&meta).map_err(|e| e.to_string())?;
    click(state, app, "FontFaceNextBtn")?;
    let mut tree = UiTree::new();
    let root = font_importer::build(&mut tree, app, state, path, 200.0, 700.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 700.0);
    let ids = ["FontImportFacePicker", "FontFacePrevBtn", "FontImportApplyBtn", "FontImportRevertBtn", "FontSpecimenSize14Btn", "FontSpecimenSize20Btn", "FontSpecimenSize32Btn"];
    for id in ids { center(&tree, id, 200.0)?; }
    require(find_rect(&tree, "FontSpecimenBox").is_some_and(|rect| (rect.width - 184.0).abs() <= 0.01), "specimen width is not 184 px")?;
    click(state, app, font_importer::SPECIMEN)?;
    state.game_window_focus(app, true);
    state.sync_replay_ime(app);
    state.route_native_ime(app, Ime::Preedit("zi ti".into(), None));
    require(state.ime_preedit == "zi ti", "specimen did not own native IME")?;
    state.route_native_ime(app, Ime::Commit("字体".into()));
    let mut ime_tree = UiTree::new();
    font_importer::build(&mut ime_tree, app, state, path, 200.0, 700.0);
    require(ime_tree.iter().any(|(_, node)| node.name == font_importer::SPECIMEN &&
        matches!(&node.kind, WidgetKind::TextInput { value, .. } if value.ends_with("字体"))), "specimen lost committed Chinese text")?;
    click(state, app, "FontImportApplyBtn")?;
    let after = fs::read_to_string(&meta).map_err(|e| e.to_string())?;
    require(after.ends_with(" 1") && after.split_once(' ').map(|parts| parts.0) == applied.split_once(' ').map(|parts| parts.0), "Apply changed fixture GUID")?;
    click(state, app, "FontFacePrevBtn")?;
    fs::write(path, "half").map_err(|e| e.to_string())?;
    click(state, app, "FontImportApplyBtn")?;
    require(fs::read_to_string(&meta).map_err(|e| e.to_string())? == after && !state.scene_dirty, "failed Apply changed saved sidecar or dirtied scene")?;
    let unsupported = path.with_extension("woff2");
    fs::write(&unsupported, "wOF2").map_err(|e| e.to_string())?;
    state.selected_asset = Some(unsupported.clone());
    font_importer::sync(state, app);
    require(!me_asset::AssetMeta::sidecar_path(&unsupported).exists(), "unsupported file gained a sidecar")?;
    Ok(format!("importer=200px, {} centers hit, 0px overflow, 184px specimen well, replayed Chinese IME commit, Apply/failed Apply fixture sidecar checked", ids.len()))
}

fn inspector(state: &mut EditorState, app: &mut App) -> Result<String, String> {
    state.selected_asset = None;
    let entity = app.world.spawn((UiText::default(), me_scene::SceneName("Font Probe".into()))).id();
    state.focus_panel = FocusPanel::Inspector;
    state.select_entity(Some(entity), app);
    click(state, app, "UiTextFontPickBtn")?;
    state.sync_replay_ime(app);
    state.route_native_ime(app, Ime::Preedit("fixture".into(), None));
    require(state.ime_preedit == "fixture", "font picker did not own native IME")?;
    state.route_native_ime(app, Ime::Commit("fixture #1".into()));
    require(font_ui::key(state, app, Some(KeyCode::ArrowDown), None, false, false, false)
        && font_ui::key(state, app, Some(KeyCode::Enter), None, false, false, false), "picker does not accept keyboard")?;
    require(app.world.get::<UiText>(entity).and_then(|text| text.font.clone()) == Some(FixtureBridge::font().reference), "UiText.font did not change")?;
    let log = app.world.resource::<TransactionLog>();
    require(log.undo_len() == 1 && log.last_undo_label() == Some("Set UI Text Font"), "picker did not issue 1 scene transaction")?;
    state.scene_dirty = false;
    font_ui::choose(state, app, font_ui::Target::Text(entity, font_ui::Placement::Primary), Some(FixtureBridge::font().reference));
    require(app.world.resource::<TransactionLog>().undo_len() == 1 && !state.scene_dirty, "same value selection dirtied history")?;
    let mut tree = UiTree::new();
    let root = tree.spawn("Probe", WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(640.0), padding: 8.0, ..Default::default() });
    font_ui::primary(&mut tree, root, app, state, entity);
    font_ui::build(&mut tree, root, app, state, entity, 200.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 640.0);
    let ids = ["UiTextFontPickBtn", "UiTextFontPingBtn", "UiTextFontResetBtn", "Fold_UiTextFallbacks", "UiTextFbAddBtn", "UiTextOpenProjFontsBtn"];
    for id in ids { center(&tree, id, 200.0)?; }
    require(state.undo(app).as_deref() == Some("Set UI Text Font") && app.world.resource::<TransactionLog>().undo_len() == 0, "single undo did not undo the edit")?;
    let first = FixtureBridge::extra(0);
    let second = FixtureBridge::extra(1);
    let target = font_ui::Target::Text(entity, font_ui::Placement::Add);
    font_ui::choose(state, app, target, Some(first.clone()));
    font_ui::choose(state, app, target, Some(second.clone()));
    click(state, app, "UiTextFbUp_1")?;
    let ordered = |app: &App| app.world.get::<UiText>(entity).unwrap().fallback_fonts.clone();
    require(ordered(app) == [second.clone(), first.clone()] && app.world.resource::<TransactionLog>().undo_len() == 3,
        "fallback reorder changed other slots or wrote multiple transactions")?;
    require(state.undo(app).as_deref() == Some("Reorder UI Text Fallback Fonts") && ordered(app) == [first, second], "single Undo did not restore fallback order")?;
    let mut tree = UiTree::new();
    let root = tree.spawn("Probe", WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(640.0), padding: 8.0, ..Default::default() });
    font_ui::primary(&mut tree, root, app, state, entity);
    font_ui::build(&mut tree, root, app, state, entity, 200.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 640.0);
    let fallback = ["UiTextFbPick_0", "UiTextFbDown_0", "UiTextFbPing_1", "UiTextFbUp_1", "UiTextFbRemove_1"];
    for id in fallback { center(&tree, id, 200.0)?; }
    Ok(format!("inspector=200px, {} centers hit, 0px overflow, picker AND filter, primary and fallback use single transactions; same-value no-op and Undo", ids.len() + fallback.len()))
}

fn publisher(root: &Path) -> Result<(), String> {
    let mut watcher = Watcher::default();
    let stamp = Instant::now();
    let event = |byte| Observation::Ready { fingerprint: [byte; 32], snapshot: Box::new(FixtureSnapshot) };
    require(watcher.poll(root, stamp, |_| event(1)).map(|(epoch, _)| epoch) == Some(1), "initial publish missing")?;
    for attempt in 1..=6 {
        let mut observed = None;
        let result = watcher.poll(root, stamp + Duration::from_millis(50 * attempt), |final_read| { observed = Some(final_read); Observation::PendingWrite });
        require(observed == Some(false) && result.is_none(), "pending write published or exhausted early")?;
    }
    let mut exhausted = false;
    let completed = watcher.poll(root, stamp + Duration::from_millis(350), |final_read| { exhausted = final_read; event(2) });
    require(exhausted && completed.map(|(epoch, _)| epoch) == Some(2), "final read failed to publish once")?;
    require(watcher.poll(root, stamp + Duration::from_millis(400), |_| event(2)).is_none(), "duplicate fingerprint changed epoch")
}

struct FixtureSnapshot;
impl FontSnapshot for FixtureSnapshot {
    fn publish(self: Box<Self>, _: &mut App, _: &mut EditorCompositor, _: u64) {}
}

struct FixtureBridge;
impl FixtureBridge {
    fn extra(n: u32) -> FontRef { let path = format!("assets/Fallback{n}.ttf"); FontRef { guid: Some(AssetGuid::from_hash(path.as_bytes())), path } }
    fn font() -> FontChoice {
        let path = "assets/Fixture.ttc";
        FontChoice { reference: FontRef { guid: Some(AssetGuid::from_hash(path.as_bytes())), path: path.into() },
            face: 1, count: 2, fields: ["Fixture", "Fixture-Editor-Probe", "Regular 400", "glyf", "1000", "800 / -200 / 0", "40", "Allowed"].map(str::to_owned), restricted: false }
    }
    fn invalid() -> FontIssue { FontIssue { code: "CorruptFontData", message: "Incomplete fixture".into() } }
}

impl FontBackend for FixtureBridge {
    fn observe(&self, _: &Path, _: bool) -> Observation { Observation::Unchanged }
    fn inspect(&self, _: &Path, path: &Path, face: Option<u32>) -> Result<ImportView, FontIssue> {
        let meta = fs::read_to_string(me_asset::AssetMeta::sidecar_path(path)).ok();
        let selected_face = face.or_else(|| meta.as_ref()?.split_once(' ')?.1.parse().ok()).unwrap_or(0);
        let mut summary = Self::font();
        summary.face = selected_face;
        let valid = fs::read_to_string(path).is_ok_and(|text| text == "complete");
        Ok(ImportView { selected_face, persisted: meta.is_some(), summary: if valid { Ok(summary) } else { Err(Self::invalid()) },
            faces: vec!["Fixture Regular".into(), "Fixture Wide".into()] })
    }
    fn apply(&self, _: &Path, path: &Path, face: Option<u32>) -> Result<(), FontIssue> {
        if !fs::read_to_string(path).is_ok_and(|text| text == "complete") { return Err(Self::invalid()); }
        fs::write(me_asset::AssetMeta::sidecar_path(path), format!("{} {}", Self::font().reference.guid.unwrap(), face.unwrap_or(0))).map_err(|_| Self::invalid())
    }
    fn choices(&self, _: &App) -> Vec<FontChoice> { vec![Self::font()] }
    fn resolve(&self, _: &App, reference: &FontRef) -> Result<FontChoice, FontIssue> {
        Ok(FontChoice { reference: reference.clone(), ..Self::font() })
    }
    fn missing_glyphs(&self, _: &App, _: Entity) -> Vec<char> { Vec::new() }
    fn specimen(&self, _: &Path, _: &Path, _: u32, _: &str, _: f32, _: Option<f32>) -> Result<Specimen, FontIssue> {
        Ok(Specimen { baseline: 22.0, covered: 1, missing: vec!['龘'], segments: vec![[10.0, 2.0, 8.0, 12.0]] })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn editor_font_contract_verification() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let summary = super::verify(stage.path()).unwrap();
        assert!(summary.contains("importer=200px") && summary.contains("inspector=200px"));
        println!("{summary}");
    }
}

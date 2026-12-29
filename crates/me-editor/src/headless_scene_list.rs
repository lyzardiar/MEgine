//! Headless acceptance for the project scene list and native runtime switch.

use super::{Verification, copy_fixture};
use crate::{controls_ctx::{find_named_rect, hover_name}, headless_project_save::open_project_scene, keyboard::EditorKeyInput, state::GameAspect};
use me_asset::{AssetMeta, ImporterKind};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_project::Project;
use me_render::sprite_assets::SpriteReference;
use me_scene::{SceneName, TransactionLog, UiText, capture_scene_document};
use me_ui::{UiRect, UiTree, WidgetKind};
use me_ui_bridge::PointerAction;
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState as Mods};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FIXTURE: &str = "assets/project-scene-list";
const EVIDENCE: &str = "tmp/docs-artifacts/testing-batches/project-scene-list";
const OUTPOST: &str = "assets/scenes/Outpost.mscene.ron";
const SANCTUM: &str = "assets/scenes/Sanctum.mscene.ron";
const DRAFT: &str = "assets/scenes/DraftSandbox.mscene.ron";
const BROKEN: &str = "assets/scenes/BrokenCorrupt.ron.fixture";
const BROKEN_SCENE: &str = "assets/scenes/BrokenCorrupt.mscene.ron";
const REPLACEMENT: &str = "assets/scenes/Replacement.mscene.ron";
const SLOT: UiRect = UiRect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 };
const TEXTURES: [&str; 3] = ["outpost_emblem", "sanctum_crest", "wayfinder_pin"];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-project-scene-list-ui")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "scene-list verification requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected --verify-project-scene-list-ui <output>")?.clone();
        let fixture_only = args.iter().any(|arg| arg == "--scene-list-fixture-only");
        std::thread::Builder::new().name("project-scene-list".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output), fixture_only).map_err(|err| err.to_string()))?
            .join().map_err(|_| "scene-list verification thread panicked")??;
        Ok(())
    })())
}
fn verify(output: &Path, fixture_only: bool) -> Result {
    let root = std::env::current_dir()?;
    let evidence = root.join(EVIDENCE);
    let output = std::path::absolute(output)?;
    require(output.starts_with(&evidence) && !output.components().any(|part| matches!(part, std::path::Component::ParentDir)), "output must be under the scene-list evidence directory")?;
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    require(output.starts_with(evidence.canonicalize()?), "output resolves outside the scene-list evidence directory")?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let mut cases = Vec::new();
    let mut run = |id: &str, check: &mut dyn FnMut() -> Result<Value>| {
        let (status, detail) = match check() {
            Ok(detail) => ("passed", detail),
            Err(error) => ("failed", json!(error.to_string())),
        };
        println!("Project scene list Editor {id} {status}: {detail}");
        cases.push(json!({"id": id, "status": status, "detail": detail}));
    };
    let open = |case: &str, variant: fn(&Path) -> Result| -> Result<Verification> {
        let sandbox = output.join(case);
        require(!sandbox.exists(), format!("sandbox already exists: {}", sandbox.display()))?;
        copy_fixture(&root.join(FIXTURE), &sandbox)?;
        variant(&sandbox)?;
        let (mut state, mut app, _) = open_project_scene(Project::open(&sandbox)?, (case != "sandbox").then_some(Path::new(OUTPOST)))?;
        state.game_aspect = GameAspect::Free;
        state.console_auto_clear.play = true;
        app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        Ok(Verification::with_editor(app, state, [880, 640], gpu.clone()))
    };
    let unchanged = |_: &Path| Ok(());
    run("fixture", &mut || fixture(&mut open("sandbox", unchanged)?, &output));
    if !fixture_only {
        run("PSL-01", &mut || shared_entries(&mut open("entries", unchanged)?));
        run("PSL-02", &mut || reorder(&mut open("reordered", unchanged)?));
        run("PSL-03", &mut || legacy(&mut open("legacy", remove_scene_list)?));
        run("PSL-04", &mut || all_disabled(&mut open("disabled", unchanged)?));
        run("PSL-05", &mut || relocation(&mut open("moved", move_sanctum)?, &mut open("missing", remove_sanctum)?));
        run("PSL-06", &mut || corrupt_location(&mut open("corrupt", corrupt_sanctum)?));
        run("PSL-07", &mut || rejected(&mut open("rejected", unchanged)?, &output, false));
        run("corruption", &mut || rejected(&mut open("runtime-corrupt", stage_corrupt_scene)?, &output, true));
        run("PSL-08", &mut || round_trip(&mut open("round-trip", unchanged)?, &output, false));
        run("PSL-09", &mut || round_trip(&mut open("stop", unchanged)?, &output, true));
        run("PSL-10", &mut || keyboard(&mut open("keyboard", unchanged)?));
    }
    let failed = cases.iter().filter(|case| case["status"] == "failed").count();
    fs::write(output.join("editor.json"), serde_json::to_vec_pretty(&json!({"gpu": crate::gpu_label(&gpu), "cases": cases, "failed": failed}))?)?;
    require(failed == 0, format!("{failed} checks failed; see editor.json"))
}
fn require(condition: bool, detail: impl Into<String>) -> Result { if condition { Ok(()) } else { Err(detail.into().into()) } }
fn key(editor: &mut Verification, code: KeyCode, modifiers: Mods) {
    editor.controls.modifiers = modifiers;
    for pressed in [true, false] { editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer)); }
    editor.controls.modifiers = Mods::empty();
}
fn click(editor: &mut Verification, id: &str) -> Result {
    let tree = editor.tree();
    let rect = find_named_rect(&tree, id).ok_or_else(|| format!("missing {id}"))?;
    let [x, y] = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
    require(hover_name(&tree, x, y) == id, format!("{id} is blocked by {}", hover_name(&tree, x, y)))?;
    editor.click_position([x, y]);
    Ok(())
}
fn text(tree: &UiTree, section: &str) -> Option<String> {
    let (id, _) = tree.iter().find(|(_, node)| node.name == section)?;
    let labels = tree.iter().filter(|(node_id, _)| std::iter::successors(Some(*node_id), |&child| tree.get(child)?.parent).any(|ancestor| ancestor == id)).filter_map(|(_, node)| match &node.kind {
        WidgetKind::Button { label, .. } | WidgetKind::Toggle { label, .. } => Some(label.as_str()),
        WidgetKind::Label { text, .. } => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>();
    Some(labels.join(" "))
}
fn contains(tree: &UiTree, section: &str, expected: &str) -> Result {
    let actual = text(tree, section).ok_or_else(|| format!("missing {section}"))?;
    require(actual.contains(expected), format!("{section} lacks {expected}: {actual}"))
}
fn build(editor: &mut Verification) -> Result {
    key(editor, KeyCode::KeyB, Mods::CONTROL | Mods::SHIFT);
    contains(&editor.tree(), "BuildSceneRow_0", "Outpost")
}
fn history(editor: &Verification) -> (usize, usize) {
    let log = editor.app.world.resource::<TransactionLog>();
    (log.undo_len(), log.redo_len())
}
fn shared_entries(editor: &mut Verification) -> Result<Value> {
    build(editor)?;
    let initial = history(editor);
    let manifest = fs::read(editor.state.project_root.join("meproject.ron"))?;
    let tree = editor.tree();
    let first = text(&tree, "BuildSceneRow_0");
    contains(&tree, "Btn_BuildAddOpenScene", "In List")?;
    key(editor, KeyCode::KeyZ, Mods::CONTROL);
    contains(&editor.tree(), "BuildSceneRow_2", "Sanctum")?;
    click(editor, "Btn_BuildRemove_2")?;
    require(text(&editor.tree(), "BuildSceneRow_2").is_none() && editor.state.project_root.join(SANCTUM).is_file(), "remove must affect only the draft")?;
    for (code, present) in [(KeyCode::KeyZ, true), (KeyCode::KeyY, false), (KeyCode::KeyZ, true)] {
        key(editor, code, Mods::CONTROL);
        require(text(&editor.tree(), "BuildSceneRow_2").is_some() == present, "manifest undo/redo selected wrong list revision")?;
    }
    key(editor, KeyCode::Escape, Mods::empty());
    click(editor, "Menu_Edit")?;
    click(editor, "OpenProjectSettingsBtn")?;
    click(editor, "SettingsCat_Scenes")?;
    let tree = editor.tree();
    require(text(&tree, "BuildSceneRow_0") == first, "Project Settings and Build Settings show different startup rows")?;
    contains(&tree, "BuildSceneRow_2", "Sanctum")?;
    require(history(editor) == initial && fs::read(editor.state.project_root.join("meproject.ron"))? == manifest, "manifest history modified the scene undo stack or disk")?;
    Ok(json!({"scene_undo_redo": initial, "manifest_bytes_unchanged": true}))
}
fn reorder(editor: &mut Verification) -> Result<Value> {
    build(editor)?;
    click(editor, "Chk_BuildScene_0")?;
    contains(&editor.tree(), "StartupBanner", "Sanctum")?;
    click(editor, "Chk_BuildScene_0")?;
    click(editor, "BuildSceneRow_2")?;
    for _ in 0..2 { key(editor, KeyCode::ArrowUp, Mods::ALT); }
    contains(&editor.tree(), "BuildSceneRow_0", "Sanctum")?;
    contains(&editor.tree(), "BuildSceneRow_2", "DraftSandbox")?;
    key(editor, KeyCode::KeyS, Mods::CONTROL);
    let project = Project::open(&editor.state.project_root)?;
    require(project.manifest.startup_scene == SANCTUM, "saved startup_scene did not follow the reorder")?;
    Ok(json!({"startup": project.manifest.startup_scene}))
}
fn remove_scene_list(root: &Path) -> Result {
    let file = root.join("meproject.ron");
    let source = fs::read_to_string(&file)?;
    Ok(fs::write(file, format!("{})\n", source.split_once("    scenes: Some([").ok_or("fixture scenes field missing")?.0))?)
}
fn legacy(editor: &mut Verification) -> Result<Value> {
    let file = editor.state.project_root.join("meproject.ron");
    let before = fs::read(&file)?;
    fs::write(editor.state.project_root.join("implicit-manifest.ron"), &before)?;
    build(editor)?;
    contains(&editor.tree(), "StartupBanner", "Legacy Implicit List")?;
    require(text(&editor.tree(), "BuildSceneRow_1").is_none(), "legacy list did not derive exactly one scene")?;
    key(editor, KeyCode::Escape, Mods::empty());
    require(fs::read(&file)? == before, "viewing the implicit list wrote to disk")?;
    build(editor)?;
    click(editor, "Btn_BuildSaveManifest")?;
    let source = fs::read_to_string(&file)?;
    require(source.contains("scenes: Some") && Project::open(&editor.state.project_root)?.manifest.schema_version == 1, "explicit legacy save did not persist a schema-1 scene list")?;
    Ok(json!({"bytes_before": before.len(), "bytes_after": source.len(), "schema": 1}))
}
fn all_disabled(editor: &mut Verification) -> Result<Value> {
    build(editor)?;
    for i in [0, 2] { click(editor, &format!("Chk_BuildScene_{i}"))?; }
    let tree = editor.tree();
    contains(&tree, "StartupBanner", "NoEnabledStartupScene")?;
    for id in ["RunBuildBtn", "Btn_PlayFromStartup"] {
        let rect = find_named_rect(&tree, id).ok_or_else(|| format!("missing {id}"))?;
        let hit = hover_name(&tree, rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        require(hit != id, format!("{id} remains actionable without an enabled scene"))?;
    }
    key(editor, KeyCode::KeyS, Mods::CONTROL);
    click(editor, "Btn_BuildEnableFirst")?;
    contains(&editor.tree(), "StartupBanner", "Outpost")?;
    key(editor, KeyCode::KeyS, Mods::CONTROL);
    Ok(json!({"restored": OUTPOST}))
}
fn move_sanctum(root: &Path) -> Result {
    let from = root.join(SANCTUM);
    let to = root.join("assets/scenes/sub/Sanctum.mscene.ron");
    fs::create_dir_all(root.join("assets/scenes/sub"))?;
    fs::rename(AssetMeta::sidecar_path(&from), AssetMeta::sidecar_path(&to))?;
    Ok(fs::rename(from, to)?)
}
fn remove_sanctum(root: &Path) -> Result {
    let file = root.join(SANCTUM);
    fs::remove_file(AssetMeta::sidecar_path(&file))?;
    fs::remove_file(file)?;
    fs::copy(root.join(DRAFT), root.join(REPLACEMENT))?;
    Ok(AssetMeta::for_path(REPLACEMENT, ImporterKind::Scene).write(&root.join(REPLACEMENT))?)
}
fn corrupt_sanctum(root: &Path) -> Result { fs::copy(root.join(BROKEN), root.join(SANCTUM))?; Ok(()) }
fn diagnostic(tree: &UiTree, code: &str) -> Result<String> {
    tree.iter().filter(|(_, node)| node.name.starts_with("PreflightItem_") && !node.name.contains("::"))
        .find_map(|(_, node)| text(tree, &node.name).is_some_and(|message| message.contains(code)).then(|| node.name.clone()))
        .ok_or_else(|| format!("preflight has no {code} row").into())
}
fn relocation(moved: &mut Verification, missing: &mut Verification) -> Result<Value> {
    let manifest = moved.state.project_root.join("meproject.ron");
    let original = fs::read(&manifest)?;
    build(moved)?;
    contains(&moved.tree(), "BuildSceneRow_2", "Relocated")?;
    require(fs::read(&manifest)? == original, "GUID relocation wrote to disk on open")?;
    key(moved, KeyCode::KeyS, Mods::CONTROL);
    require(fs::read_to_string(&manifest)?.contains("assets/scenes/sub/Sanctum.mscene.ron"), "explicit save did not accept relocated path")?;
    build(missing)?;
    let row = diagnostic(&missing.tree(), "SceneFileMissing")?;
    click(missing, &row)?;
    contains(&missing.tree(), "BuildSceneRow_2", "Missing")?;
    click(missing, "Chk_BuildScene_2")?;
    contains(&missing.tree(), "BuildSceneRow_2", "Excluded")?;
    click(missing, "Btn_BuildRelink_2")?;
    let tree = missing.tree();
    let (_, node) = tree.iter().find(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } | WidgetKind::Button { label: text, .. } if text.contains("Replacement.mscene.ron"))).ok_or("replacement missing from relink picker")?;
    let r = node.computed_rect;
    click(missing, &hover_name(&tree, r.x + r.width / 2.0, r.y + r.height / 2.0))?;
    contains(&missing.tree(), "BuildSceneRow_2", "Replacement")?;
    click(missing, "Chk_BuildScene_2")?;
    require(diagnostic(&missing.tree(), "SceneFileMissing").is_err(), "relinked enabled row still reports missing")?;
    Ok(json!({"relocated": "assets/scenes/sub/Sanctum.mscene.ron", "missing_diagnostic": row, "relinked": REPLACEMENT}))
}
fn corrupt_location(editor: &mut Verification) -> Result<Value> {
    build(editor)?;
    let row = diagnostic(&editor.tree(), "SceneCorruptOrUnsupported")?;
    click(editor, &row)?;
    contains(&editor.tree(), "BuildSceneRow_2", "Corrupt")?;
    Ok(json!({"diagnostic": row, "scene": SANCTUM}))
}
fn keyboard(editor: &mut Verification) -> Result<Value> {
    build(editor)?;
    let tree = editor.tree();
    let scroll = find_named_rect(&tree, "BuildScenesScroll").ok_or("missing scene list scroll viewport")?;
    let mut overflow = 0.0f32;
    for i in 0..3 {
        let row = format!("BuildSceneRow_{i}");
        let rect = find_named_rect(&tree, &row).ok_or_else(|| format!("missing {row}"))?;
        overflow = overflow.max(scroll.x - rect.x).max(rect.x + rect.width - scroll.x - scroll.width);
        let id = format!("Chk_BuildScene_{i}");
        let hit = find_named_rect(&tree, &id).ok_or_else(|| format!("missing {id}"))?;
        require(rect.height >= 24.0 && hover_name(&tree, hit.x + hit.width / 2.0, hit.y + hit.height / 2.0) == id, format!("{id} is clipped or misses its hit target"))?;
    }
    require(overflow <= 0.01, format!("horizontal row overflow {overflow}px"))?;
    let focus = |tree: &UiTree| -> Option<String> {
        tree.iter().find(|(_, node)| (node.style.border_width - 1.5).abs() <= 0.01 && node.style.border_color == crate::theme_ext::pk::PINK).map(|(_, node)| node.name.clone())
    };
    let (first, mut visited) = (focus(&tree), Vec::new());
    for _ in 0..16 {
        key(editor, KeyCode::Tab, Mods::empty());
        let next = focus(&editor.tree()).ok_or("Tab left the modal or dropped the 1.5px focus outline")?;
        if first.as_ref() == Some(&next) { break; }
        visited.push(next.clone());
        if next.contains("BuildScene") { break; }
    }
    require(visited.last().is_some_and(|name| name.contains("BuildScene")), format!("Tab did not enter the scene list: {visited:?}"))?;
    key(editor, KeyCode::ArrowDown, Mods::empty());
    key(editor, KeyCode::Space, Mods::empty());
    contains(&editor.tree(), "BuildSceneRow_1", "1")?;
    key(editor, KeyCode::ArrowUp, Mods::ALT);
    contains(&editor.tree(), "StartupBanner", "DraftSandbox")?;
    key(editor, KeyCode::KeyS, Mods::CONTROL);
    key(editor, KeyCode::Escape, Mods::empty());
    require(text(&editor.tree(), "BuildSceneRow_0").is_none(), "Escape did not close the clean modal")?;
    require(Project::open(&editor.state.project_root)?.manifest.startup_scene == DRAFT, "keyboard-only save persisted the wrong startup")?;
    Ok(json!({"viewport": [880, 640], "overflow_x": overflow, "focus": visited, "startup": DRAFT}))
}
fn refs(root: &Path) -> Result<[SpriteReference; 3]> {
    let [a, b, c] = TEXTURES.map(|stem| -> Result<SpriteReference> {
        let path = format!("assets/textures/{stem}.png");
        Ok(SpriteReference { guid: Some(AssetMeta::read(&root.join(&path), &path, ImporterKind::Sprite)?.guid), path, slice_id: 0 })
    });
    Ok([a?, b?, c?])
}
fn bindings(editor: &Verification, refs: &[SpriteReference; 3]) -> [Option<u16>; 3] {
    refs.each_ref().map(|reference| editor.compositor.resolved_sprite(reference).map(|binding| binding.texture.texture))
}
fn frame(editor: &mut Verification, output: &Path, label: &str, sanctum: bool) -> Result<Value> {
    let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, SLOT)?;
    require(image.dimensions() == (320, 180), format!("expected 320x180, got {:?}", image.dimensions()))?;
    let samples = [[8, 8], [160, 90], [98, 90]].map(|[x, y]| image.get_pixel(x, y).0);
    image.save(output.join(format!("editor-{label}.png")))?;
    let expected = if sanctum { [[66, 20, 36], [255, 182, 171], [255, 224, 132]] } else { [[15, 31, 61], [185, 237, 255], [255, 224, 132]] };
    require(samples.into_iter().zip(expected).all(|(actual, want)| actual[3] == 255 && want.into_iter().zip(actual).all(|(want, got): (u8, u8)| want.abs_diff(got) <= 3)),
        format!("{label}: observed RGB probes {samples:?}, expected {expected:?} within 3"))?;
    Ok(json!(samples))
}
fn tick(editor: &mut Verification) {
    editor.state.flush_game_input(&mut editor.app);
    editor.app.tick_fixed_once();
    crate::script_ui::consume_diagnostics(&mut editor.state, &mut editor.app);
}
fn game_click(editor: &mut Verification, at: [f32; 2], name: &str, count: u32) -> Result {
    let button = editor.app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&editor.app.world)
        .find_map(|(entity, tag)| (tag.0 == name).then_some(entity)).ok_or_else(|| format!("missing game button {name}"))?;
    let down = editor.state.route_game_pointer(&mut editor.app, SLOT, Some(at), PointerAction::Press(me_platform::MouseButton::Left));
    let up = editor.state.route_game_pointer(&mut editor.app, SLOT, Some(at), PointerAction::Release(me_platform::MouseButton::Left));
    require(down.hit.map(|hit| hit.entity) == Some(button) && down.click.is_none() && up.click.map(|click| (click.button, click.count)) == Some((button, count)),
        format!("{name} at {at:?} failed its real Canvas press/release assertion"))?;
    for _ in 0..2 { tick(editor); }
    Ok(())
}
fn probe(editor: &Verification, expected: &str, count: usize) -> Result {
    let found = editor.state.console_logs.iter().filter(|log| log.message.contains(&format!("PSL-PROBE {expected}"))).count();
    require(found == count, format!("PSL-PROBE {expected}: observed {found}, expected {count}"))
}
fn counter(editor: &mut Verification, n: usize) -> Result {
    let expected = format!("Clicks: {n}");
    require(editor.app.world.query::<(&SceneName, &UiText)>().iter(&editor.app.world).any(|(name, text)| name.0 == "PortalClicks" && text.text == expected), expected)
}
fn fixture(editor: &mut Verification, output: &Path) -> Result<Value> {
    for path in [OUTPOST, DRAFT, SANCTUM] {
        let full = editor.state.project_root.join(path);
        me_scene::load_scene_ron(&full)?;
        AssetMeta::read(&full, path, ImporterKind::Scene)?;
    }
    require(me_scene::load_scene_ron(&editor.state.project_root.join(BROKEN)).is_err(), "broken fixture decoded successfully")?;
    let rgb = frame(editor, output, "startup-outpost", false)?;
    editor.state.enter_play_mode(&mut editor.app);
    tick(editor);
    counter(editor, 0)?;
    game_click(editor, [60.0, 140.0], "BtnIncrement", 1)?;
    counter(editor, 1)?;
    probe(editor, "clicks 1", 1)?;
    Ok(json!({"outpost_pixels": rgb, "clicks": 1}))
}
fn stage_corrupt_scene(root: &Path) -> Result {
    let scene = root.join(BROKEN_SCENE);
    fs::copy(root.join(DRAFT), &scene)?;
    let meta = AssetMeta::for_path(BROKEN_SCENE, ImporterKind::Scene);
    meta.write(&scene)?;
    let (file, guid) = (root.join("meproject.ron"), ron::to_string(&meta.guid)?);
    fs::write(&file, fs::read_to_string(&file)?.replace("    ]),", &format!("        (guid: {guid}, path: \"{BROKEN_SCENE}\", enabled: true),\n    ]),")))?;
    let file = root.join(OUTPOST);
    Ok(fs::write(&file, fs::read_to_string(&file)?.replace("Str(\"missing\")", "Str(\"corrupt\")"))?)
}
fn rejected(editor: &mut Verification, output: &Path, corrupt: bool) -> Result<Value> {
    let refs = refs(&editor.state.project_root)?;
    editor.state.enter_play_mode(&mut editor.app);
    tick(editor);
    if corrupt { fs::copy(editor.state.project_root.join(BROKEN), editor.state.project_root.join(BROKEN_SCENE))?; }
    frame(editor, output, if corrupt { "before-corruption" } else { "before-failures" }, false)?;
    let before = bindings(editor, &refs);
    game_click(editor, [60.0, 140.0], "BtnIncrement", 1)?;
    let failures: &[([f32; 2], &str, &str)] = if corrupt { &[([130.0, 140.0], "BtnFailMissing", "BrokenCorrupt SceneCorruptOrUnsupported")] }
        else { &[([130.0, 140.0], "BtnFailMissing", "NonExistentVault SceneNotFound"), ([200.0, 140.0], "BtnFailDisabled", "DraftSandbox SceneDisabled")] };
    for &(at, name, error) in failures {
        game_click(editor, at, name, 1)?;
        probe(editor, &format!("rejected {error} Outpost"), 1)?;
        counter(editor, 1)?;
        probe(editor, "destroy Outpost", 0)?;
    }
    game_click(editor, [60.0, 140.0], "BtnIncrement", 2)?;
    counter(editor, 2)?;
    probe(editor, "velocity 0.750 0.000", failures.len())?;
    let pixels = frame(editor, output, if corrupt { "after-corruption" } else { "after-failures" }, false)?;
    require(bindings(editor, &refs) == before, "failure changed Sprite bindings")?;
    Ok(json!({"clicks": [1, 2], "destroy": 0, "bindings": before, "pixels": pixels, "errors": failures.iter().map(|failure| failure.2).collect::<Vec<_>>()}))
}
fn round_trip(editor: &mut Verification, output: &Path, stop: bool) -> Result<Value> {
    let refs = refs(&editor.state.project_root)?;
    let scene = editor.state.project_root.join(OUTPOST);
    let authored_bytes = fs::read(&scene)?;
    if stop { editor.state.spawn_gameobject("empty", None, &mut editor.app); }
    let selected = editor.state.selected.and_then(|e| editor.app.world.get::<SceneName>(e)).map(|name| name.0.clone());
    let authored = capture_scene_document(&mut editor.app.world, "Author");
    let undo = history(editor);
    if stop { require(editor.state.scene_dirty && undo == (1, 0) && selected.is_some(), "authoring change lacks dirty, selection or Undo record")?; }
    editor.state.enter_play_mode(&mut editor.app);
    tick(editor);
    frame(editor, output, if stop { "stop-outpost" } else { "cycle-outpost-0" }, false)?;
    let initial = bindings(editor, &refs);
    let count_entities = |editor: &mut Verification| editor.app.world.query::<&SceneName>().iter(&editor.app.world).count();
    let (outpost_count, mut sanctum_count) = (count_entities(editor), None);
    require(matches!(initial, [Some(_), None, Some(_)]), format!("unexpected initial bindings {initial:?}"))?;
    for cycle in 1..=if stop { 1 } else { 3 } {
        game_click(editor, [270.0, 140.0], "BtnGoSanctum", 1)?;
        probe(editor, "destroy Outpost", cycle)?;
        contains(&editor.tree(), "PlayRuntimeSceneBar", "Sanctum")?;
        frame(editor, output, &format!("{}-sanctum-{cycle}", if stop { "stop" } else { "cycle" }), true)?;
        let current = bindings(editor, &refs);
        require(matches!(current, [None, Some(_), Some(_)]) && current[2] == initial[2], format!("Sanctum bindings {current:?}; Outpost bindings {initial:?}"))?;
        let count = count_entities(editor);
        require(sanctum_count.replace(count).is_none_or(|expected| expected == count), "Sanctum named entity count grew across switches")?;
        if stop { break; }
        game_click(editor, [160.0, 140.0], "BtnReturnOutpost", 1)?;
        probe(editor, "destroy Sanctum", cycle)?;
        counter(editor, 0)?;
        frame(editor, output, &format!("cycle-outpost-{cycle}"), false)?;
        let current = bindings(editor, &refs);
        require(matches!(current, [Some(_), None, Some(_)]) && current[2] == initial[2], format!("return bindings {current:?}; initial {initial:?}"))?;
        require(count_entities(editor) == outpost_count, "Outpost named entity count changed across switches")?;
    }
    if stop {
        require(editor.state.active_scene_path.as_deref() == Some(scene.as_path()), "Play replaced the active authoring document")?;
        editor.state.exit_play_mode(&mut editor.app);
        let restored = capture_scene_document(&mut editor.app.world, "Author");
        let selection = editor.state.selected.and_then(|e| editor.app.world.get::<SceneName>(e)).map(|name| name.0.clone());
        require(editor.state.scene_dirty && history(editor) == undo && restored == authored && selection == selected && fs::read(&scene)? == authored_bytes, "Stop failed to restore exact authoring scene, dirty flag, selection, Undo/Redo or disk bytes")?;
    }
    Ok(json!({"outpost_entities": outpost_count, "sanctum_entities": sanctum_count, "shared_slot": initial[2], "stop": stop, "undo_redo": undo, "selection": selected}))
}

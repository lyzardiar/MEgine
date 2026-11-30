//! Offscreen Editor acceptance for the fixed 2D lighting fixture.

use super::{Verification, copy_fixture};
use crate::controls::{hover_name, EditorInputController};
use crate::controls_ctx::find_named_rect;
use crate::keyboard::EditorKeyInput;
use crate::state::EditorLayout;
use image::RgbaImage;
use me_asset::AssetMeta;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_gpu::OffscreenCaptureTarget;
use me_render::{Camera3D, Light2D, Light2DKind, PixelPerfectCamera2D, ShadowCaster2D, ShadowShape2D};
use me_scene::{SceneName, TransactionLog};
use me_ui::{UiRect, UiTree};
use std::{fs, path::Path};
use winit::keyboard::KeyCode;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const FIXTURE: &str = "assets/lighting-2d-mvp";
const TORCH: &str = "TorchPoint";
const AMBIENT: &str = "GlobalAmbient";
const WALL: &str = "WallCaster";
const CAMERA: &str = "MainCamera";
const VARIANTS: [&str; 6] = ["TorchOff", "GlobalOff", "AllLightsOff", "OccluderMoved", "SelfShadowOn", "PixelPerfect"];

pub(super) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == "--verify-lighting-2d") else { return false; };
    let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).map(Path::new);
    let result = (|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-lighting-2d requires --nographics")?;
        let output = output.ok_or("--verify-lighting-2d requires an output directory")?;
        fs::create_dir_all(output)?;
        let result = verify(&output.canonicalize()?);
        let report = match &result {
            Ok(()) => "PASS: 2D lighting Editor authoring, persistence and fixed Game pixels\n".to_owned(),
            Err(err) => format!("FAIL: {err}\n"),
        };
        fs::write(output.join("report.txt"), format!("{report}L2D-10 Frame Debugger: pending an integrated lightmap event backend.\n"))?;
        result
    })();
    if let Err(err) = result {
        eprintln!("2D lighting verification failed: {err}");
        std::process::exit(1);
    }
    true
}

fn require(condition: bool, message: impl Into<String>) -> Result<()> {
    if condition { Ok(()) } else { Err(message.into().into()) }
}

fn verify(out: &Path) -> Result<()> {
    let source = std::env::current_dir()?.join(FIXTURE);
    let project = out.join("project");
    let pack = project.join(FIXTURE);
    require(source.join("scenes/Main.mscene.ron").is_file(), format!("missing lighting fixture at {}", source.display()))?;
    require(!pack.exists() || pack.canonicalize()? != source.canonicalize()?, "output project must be separate from the lighting fixture source")?;
    copy_fixture(&source, &pack)?;
    let [scenes, ui, game] = [pack.join("scenes"), out.join("ui"), out.join("game")];
    for dir in [&ui, &game] { fs::create_dir_all(dir)?; }
    let main = scenes.join("Main.mscene.ron");
    let mut editor = Verification::new(&project)?;
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    editor.state.apply_layout(EditorLayout::TwoByThree);
    open(&mut editor, &main)?;
    let base_meta = fs::read(AssetMeta::sidecar_path(&main))?;

    let mut stats = Vec::new();
    let mut failures = Vec::new();
    let baseline = game_pixels(&mut editor, [320, 180])?;
    baseline.save(game.join("Main.png"))?;
    sample(&baseline, "Main", 0, &mut stats, &mut failures);
    for (i, name) in VARIANTS.into_iter().enumerate() {
        open(&mut editor, &main)?;
        match name {
            "TorchOff" => toggle(&mut editor, TORCH)?,
            "GlobalOff" => toggle(&mut editor, AMBIENT)?,
            "AllLightsOff" => { toggle(&mut editor, TORCH)?; toggle(&mut editor, AMBIENT)?; }
            "OccluderMoved" => move_wall(&mut editor)?,
            "SelfShadowOn" => { select(&mut editor, WALL)?; click(&mut editor, "Chk_Shadow2dSelfShadows")?; }
            "PixelPerfect" => {
                select(&mut editor, CAMERA)?;
                click(&mut editor, "CamPixelPerfectToggle")?;
                number(&mut editor, "CanvasEdit_CamPixelPpu", "16")?;
                let camera = entity(&mut editor, CAMERA)?;
                require(editor.app.world.get::<Camera3D>(camera).and_then(|camera| camera.pixel_perfect_2d)
                    == Some(PixelPerfectCamera2D { reference_resolution: [320, 180], assets_pixels_per_unit: 16 }), "pixel camera Inspector values did not persist in ECS")?;
            }
            _ => unreachable!(),
        }
        require(editor.state.scene_dirty, format!("{name} edit did not dirty the scene"))?;
        let path = scenes.join(format!("{name}.mscene.ron"));
        save_reopen(&mut editor, &path)?;
        if name == "PixelPerfect" {
            pixel_camera(&mut editor, &game, &baseline, &mut stats, &mut failures)?;
        } else {
            let image = game_pixels(&mut editor, [320, 180])?;
            image.save(game.join(format!("{name}.png")))?;
            sample(&image, name, i + 1, &mut stats, &mut failures);
        }
    }
    fs::write(out.join("pixels.txt"), stats.join("\n") + "\n" + &failures.join("\n"))?;
    println!("2D lighting pixels: {} checks, {} mismatches; saved {} scene variants", stats.len(), failures.len(), VARIANTS.len());
    require(failures.is_empty(), format!("{} pixel mismatches (first: {}); see pixels.txt", failures.len(), failures.first().map_or("-", String::as_str)))?;
    open(&mut editor, &main)?;
    save_reopen(&mut editor, &main)?;
    require(fs::read(AssetMeta::sidecar_path(&main))? == base_meta, "Main scene sidecar changed on Save/reopen")?;
    verify_preview(&mut editor, &ui, &baseline)?;
    verify_invalid_caster(&mut editor, &ui, &baseline)?;
    verify_play(&mut editor, &baseline)?;
    verify_authoring(&mut editor, &ui)?;
    println!("2D lighting Editor verification passed; artifacts: {}", out.display());
    Ok(())
}

fn open(editor: &mut Verification, path: &Path) -> Result<()> {
    editor.controls = EditorInputController::default();
    editor.state.close_menus();
    editor.state.open_scene_document(path, &mut editor.app)?;
    Ok(())
}

fn entity(editor: &mut Verification, name: &str) -> Result<Entity> {
    editor.app.world.query::<(Entity, &SceneName)>().iter(&editor.app.world).find_map(|(entity, scene_name)| (scene_name.0 == name).then_some(entity))
        .ok_or_else(|| format!("missing fixture entity {name}").into())
}

fn select(editor: &mut Verification, name: &str) -> Result<Entity> {
    let entity = entity(editor, name)?;
    editor.state.select_entity(Some(entity), &mut editor.app);
    editor.state.insp_scroll = 0.0;
    Ok(entity)
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    find_named_rect(tree, id).ok_or_else(|| format!("missing UiTree node {id}").into())
}

fn reveal(editor: &mut Verification, id: &str) -> Result<(UiTree, UiRect)> {
    let mut tree = editor.tree();
    let mut r = rect(&tree, id)?;
    if let Some(body) = find_named_rect(&tree, "InspectorBody")
        && r.x >= body.x && r.x + r.width <= body.x + body.width && r.y + r.height > body.y + body.height
    {
        editor.state.insp_scroll += r.y + r.height - (body.y + body.height) + 4.0;
        tree = editor.tree();
        r = rect(&tree, id)?;
    }
    Ok((tree, r))
}

fn click(editor: &mut Verification, id: &str) -> Result<()> {
    let (tree, r) = reveal(editor, id)?;
    let [x, y] = [r.x + r.width * 0.5, r.y + r.height * 0.5];
    let hit = hover_name(&tree, x, y);
    require(hit == id, format!("UiTree target {id} at ({x:.0}, {y:.0}) resolved to {hit}"))?;
    editor.click_position([x, y]);
    Ok(())
}

fn key(editor: &mut Verification, key: KeyCode, ctrl: bool) {
    if ctrl { editor.controls.modifiers = winit::keyboard::ModifiersState::CONTROL; }
    for pressed in [true, false] {
        editor.controls.route_key(EditorKeyInput { code: Some(key), pressed, repeat: false, text: None }, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    }
    if ctrl { editor.controls.modifiers = winit::keyboard::ModifiersState::empty(); }
    editor.app.tick_edit_only();
}

fn number(editor: &mut Verification, id: &str, value: &str) -> Result<()> {
    click(editor, id)?;
    require(editor.state.numeric_field.is_some(), format!("{id} did not take numeric focus"))?;
    editor.state.numeric_draft.clear();
    editor.controls.handle_ime_commit(value, &mut editor.state);
    key(editor, KeyCode::Enter, false);
    Ok(())
}

fn history(editor: &Verification) -> (usize, usize, Option<String>, Option<String>) {
    let log = editor.app.world.resource::<TransactionLog>();
    (log.undo_len(), log.redo_len(), log.last_undo_label().map(str::to_owned), log.last_redo_label().map(str::to_owned))
}

fn toggle(editor: &mut Verification, name: &str) -> Result<()> {
    let entity = select(editor, name)?;
    let enabled = editor.app.world.get::<Light2D>(entity).ok_or("fixture entity has no Light2D")?.enabled;
    click(editor, "Chk_Light2dEnabled")?;
    require(editor.app.world.get::<Light2D>(entity).is_some_and(|light| light.enabled != enabled), format!("{name} did not toggle"))
}

fn move_wall(editor: &mut Verification) -> Result<()> {
    let wall = select(editor, WALL)?;
    number(editor, "Scrub_Pos_Y", "3")?;
    require(editor.app.world.get::<LocalTransform>(wall).is_some_and(|pose| pose.translation == [-1.5, 3.0, 0.0]), "WallCaster did not move to (-1.5, 3, 0)")
}

fn save_reopen(editor: &mut Verification, path: &Path) -> Result<()> {
    let expected = editor.snapshot();
    editor.state.active_scene_name = path.file_name().ok_or("invalid scene path")?.to_string_lossy().into_owned();
    editor.state.active_scene_path = Some(path.to_owned());
    click(editor, "Menu_File")?;
    click(editor, "SaveSceneBtn")?;
    require(!editor.state.scene_dirty && path.is_file(), format!("Editor did not save {}", path.display()))?;
    let sidecar = AssetMeta::sidecar_path(path);
    let meta = fs::read(&sidecar)?;
    let _: AssetMeta = ron::de::from_bytes(&meta)?;
    open(editor, path)?;
    require(editor.snapshot() == expected, format!("scene roundtrip changed {}", path.display()))?;
    key(editor, KeyCode::KeyS, true);
    require(fs::read(sidecar)? == meta, format!("save/reopen changed sidecar for {}", path.display()))
}

fn game_pixels(editor: &mut Verification, [w, h]: [u32; 2]) -> Result<RgbaImage> {
    let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, UiRect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 })?;
    require(image.dimensions() == (w, h), format!("Game readback {:?}, expected {w}x{h}", image.dimensions()))?;
    Ok(image)
}

fn verify_preview(editor: &mut Verification, ui: &Path, baseline: &RgbaImage) -> Result<()> {
    let torch = select(editor, TORCH)?;
    let scene = rect(&editor.tree(), "scene_view")?;
    let on = editor.capture(&ui.join("lighting-on-1600x900.png"))?;
    let before = history(editor);
    let dirty = editor.state.scene_dirty;
    click(editor, "Btn_SceneToggle2dLighting")?;
    require(!editor.state.scene_lighting_2d && editor.state.scene_dirty == dirty && history(editor) == before, "Scene preview toggle changed authored state")?;
    let off = editor.capture(&ui.join("lighting-off-1600x900.png"))?;
    let x = (scene.x + scene.width * 0.15) as u32..(scene.x + scene.width * 0.85) as u32;
    let y = (scene.y + scene.height * 0.30) as u32..(scene.y + scene.height * 0.75) as u32;
    let changed = y.flat_map(|y| x.clone().map(move |x| (x, y))).filter(|&(x, y)| on.get_pixel(x, y) != off.get_pixel(x, y)).count();
    require(changed > 0 && game_pixels(editor, [320, 180])? == *baseline, "Scene-only lighting did not change Scene pixels or changed Game pixels")?;
    click(editor, "Btn_SceneToggle2dLighting")?;
    require(editor.state.scene_lighting_2d && editor.state.scene_dirty == dirty && history(editor) == before, "Scene preview toggle did not restore its session state")?;
    require(editor.app.world.get::<Light2D>(torch).is_some_and(|light| light.enabled), "Scene preview altered TorchPoint")?;
    click(editor, "DockTab_r1_1")?;
    click(editor, "LightTab_Real")?;
    rect(&editor.tree(), "LightSec_2D")?;
    editor.capture(&ui.join("lighting-mixer-1600x900.png"))?;
    click(editor, "DockTab_r1_0")?;
    println!("Scene-only preview: {changed} interior pixels changed, Game max channel diff=0");
    Ok(())
}

fn crossed_polygon() -> ShadowShape2D {
    ShadowShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]] }
}

fn verify_invalid_caster(editor: &mut Verification, ui: &Path, baseline: &RgbaImage) -> Result<()> {
    let wall = select(editor, WALL)?;
    crate::lighting_2d_actions::edit_caster(&mut editor.state, &mut editor.app, wall, |caster| caster.shape = crossed_polygon());
    editor.app.tick_edit_only();
    require(game_pixels(editor, [320, 180])?.get_pixel(160, 90).0 == [255; 4], "invalid caster still blocked the point light")?;
    let (tree, _) = reveal(editor, "Shadow2dPolyIssue")?;
    editor.capture_tree(&tree, None, &ui.join("invalid-polygon-1600x900.png"))?;
    key(editor, KeyCode::KeyZ, true);
    require(game_pixels(editor, [320, 180])? == *baseline, "undo invalid wall edit did not restore the shadow")?;
    Ok(())
}

fn verify_play(editor: &mut Verification, baseline: &RgbaImage) -> Result<()> {
    toggle(editor, TORCH)?;
    toggle(editor, AMBIENT)?;
    key(editor, KeyCode::KeyZ, true);
    let before = history(editor);
    let dirty = editor.state.scene_dirty;
    require(before.0 > 0 && before.1 > 0 && dirty, "pre-Play fixture needs dirty state and both history stacks")?;
    let snapshot = editor.snapshot();
    let authored = game_pixels(editor, [320, 180])?;
    click(editor, "PlayButton")?;
    require(editor.state.is_playing, "Play control did not enter simulation")?;
    toggle(editor, TORCH)?;
    move_wall(editor)?;
    editor.app.tick(1.0 / 60.0);
    let playing = game_pixels(editor, [320, 180])?;
    require(playing != authored && playing != *baseline && playing.get_pixel(160, 90).0 == [255; 4], "Play light/pose changes did not update the Game image")?;
    click(editor, "PlayButton")?;
    require(!editor.state.is_playing && editor.state.scene_dirty == dirty && history(editor) == before && editor.snapshot() == snapshot, "Stop failed to restore authoring, dirty flag or undo/redo history")?;
    require(game_pixels(editor, [320, 180])? == authored, "Stop did not restore Game pixels")?;
    key(editor, KeyCode::KeyY, true);
    let ambient = entity(editor, AMBIENT)?;
    require(editor.app.world.get::<Light2D>(ambient).is_some_and(|light| !light.enabled), "restored redo did not apply the ambient edit")?;
    key(editor, KeyCode::KeyZ, true);
    require(editor.snapshot() == snapshot && history(editor) == before, "restored undo did not revert the ambient edit")?;
    println!("Play/Stop: live light and caster edit rendered; snapshot, dirty flag, undo={} and redo={} restored", before.0, before.1);
    Ok(())
}

fn verify_authoring(editor: &mut Verification, ui: &Path) -> Result<()> {
    click(editor, "Menu_File")?;
    click(editor, "New2DSceneBtn")?;
    for (id, kind) in [("Create_GlobalLight2D", Light2DKind::Global), ("Create_PointLight2D", Light2DKind::Point)] {
        let prior = history(editor).0;
        click(editor, "Menu_GameObject")?;
        click(editor, "MenuSub_go-light")?;
        click(editor, id)?;
        require(editor.state.selected.and_then(|e| editor.app.world.get::<Light2D>(e)).is_some_and(|light| light.kind == kind) && history(editor).0 == prior + 1, format!("creation action {id} did not create a single transaction"))?;
    }
    let point = editor.state.selected.ok_or("created point light not selected")?;
    let prior = history(editor).0;
    number(editor, "Input_Light2dInnerRadius", "8")?;
    let light = editor.app.world.get::<Light2D>(point).ok_or("missing created point light")?;
    require([light.inner_radius, light.outer_radius] == [8.0, 8.0] && history(editor).0 == prior + 1, "raising inner radius did not clamp both in one transaction")?;
    number(editor, "Input_Light2dOuterRadius", "3")?;
    let light = editor.app.world.get::<Light2D>(point).ok_or("missing created point light")?;
    require([light.inner_radius, light.outer_radius] == [3.0, 3.0] && history(editor).0 == prior + 2, "lowering outer radius did not clamp both in one transaction")?;
    number(editor, "Input_Light2dOuterRadius", "5")?;
    capture_narrow(editor, ui)?;
    click(editor, "Menu_GameObject")?;
    click(editor, "MenuSub_go-2d")?;
    click(editor, "Create_ShadowCaster2D")?;
    let caster = editor.state.selected.ok_or("created caster not selected")?;
    require(editor.app.world.get::<ShadowCaster2D>(caster).is_some(), "creation menu did not attach ShadowCaster2D")?;
    attach(editor, "AddComp_Light2D")?;
    require(editor.app.world.get::<Light2D>(caster).is_some(), "component menu did not attach Light2D")?;
    editor.state.select_entity(Some(point), &mut editor.app);
    attach(editor, "AddComp_ShadowCaster2D")?;
    require(editor.app.world.get::<ShadowCaster2D>(point).is_some(), "component menu did not attach ShadowCaster2D")?;
    verify_polygon(editor, caster, point)?;
    println!("Authoring: 3 create actions, 2 component attachments, radius limits, polygon repair, delete and Ctrl+Z passed");
    Ok(())
}

fn attach(editor: &mut Verification, id: &str) -> Result<()> {
    let prior = history(editor).0;
    click(editor, "Menu_Component")?;
    click(editor, "MenuSub_comp-render-2d")?;
    click(editor, id)?;
    require(history(editor).0 == prior + 1, format!("{id} must write one transaction"))
}

fn verify_polygon(editor: &mut Verification, caster: Entity, parent: Entity) -> Result<()> {
    editor.state.reparent_entity(caster, Some(parent), &mut editor.app);
    editor.state.select_entity(Some(caster), &mut editor.app);
    let invalid = crossed_polygon();
    // Inject the malformed input as a transaction, like loading a hand-edited outline.
    crate::lighting_2d_actions::edit_caster(&mut editor.state, &mut editor.app, caster, |caster| caster.shape = invalid.clone());
    editor.app.tick_edit_only();
    rect(&editor.tree(), "Shadow2dPolyIssue")?;
    let prior = history(editor).0;
    click(editor, "Btn_Shadow2dResetBox")?;
    require(history(editor).0 == prior + 1 && find_named_rect(&editor.tree(), "Shadow2dPolyIssue").is_none(), "Reset to Unit Box did not clear the polygon diagnostic in one transaction")?;
    key(editor, KeyCode::KeyZ, true);
    require(editor.app.world.get::<ShadowCaster2D>(caster).is_some_and(|caster| caster.shape == invalid), "Undo did not restore invalid polygon data")?;
    key(editor, KeyCode::KeyY, true);
    let expected = editor.snapshot();
    editor.state.focus_panel = crate::state::FocusPanel::Hierarchy;
    key(editor, KeyCode::Delete, false);
    require(editor.app.world.get_entity(caster).is_err(), "Delete did not remove the caster")?;
    key(editor, KeyCode::KeyZ, true);
    let restored = editor.state.selected.ok_or("Undo Delete did not restore the caster selection")?;
    require(editor.app.world.get::<ParentEntity>(restored).is_some_and(|p| p.0 == parent) && editor.snapshot() == expected, "Undo Delete did not restore component fields or hierarchy")
}

fn capture_narrow(editor: &mut Verification, ui: &Path) -> Result<()> {
    let narrow = [880, 640];
    let size = editor.dimensions;
    editor.dimensions = narrow;
    editor.state.dock.set_split_ratio("r", 0.772);
    let tree = editor.tree();
    let body = rect(&tree, "InspectorBody")?;
    let inner = rect(&tree, "Input_Light2dInnerRadius")?;
    let outer = rect(&tree, "Input_Light2dOuterRadius")?;
    let toggle = rect(&tree, "Btn_SceneToggle2dLighting")?;
    require((199.0..=205.0).contains(&body.width) && inner.y == outer.y && inner.x + inner.width <= outer.x && outer.x + outer.width <= body.x + body.width && toggle.width <= 26.0,
        format!("880x640 compact geometry mismatch: inspector={:.1}, inner={inner:?}, outer={outer:?}, toggle={toggle:?}", body.width))?;
    rect(&tree, "Drop_Light2dLayers")?;
    let target = OffscreenCaptureTarget::new(&editor.gpu, narrow[0], narrow[1]);
    let image = editor.capture_tree(&tree, Some((&target, narrow)), &ui.join("lighting-880x640.png"))?;
    image::imageops::crop_imm(&image, (body.x + (body.width - 200.0).max(0.0) * 0.5).round().min(680.0) as u32, 0, 200, narrow[1]).to_image().save(ui.join("inspector-200px.png"))?;
    click(editor, "Drop_Light2dLayers")?;
    click(editor, "Chk_Light2dLayer_0")?;
    key(editor, KeyCode::Escape, false);
    let selected = editor.state.selected.ok_or("missing narrow Inspector light")?;
    require(editor.app.world.get::<Light2D>(selected).is_some_and(|light| light.target_sorting_layers.bits() == 30), "narrow layer selection did not toggle Background")?;
    editor.dimensions = size;
    editor.state.apply_layout(EditorLayout::TwoByThree);
    editor.state.insp_scroll = 0.0;
    println!("Narrow Inspector: {:.1}px pane, {:.1}/{:.1}px paired fields, 200px evidence crop", body.width, inner.width, outer.width);
    Ok(())
}

const POINTS: [(u32, u32); 10] = [(96, 42), (96, 90), (136, 90), (160, 90), (224, 90), (96, 130), (90, 124), (72, 82), (256, 42), (40, 28)];
const MAIN: [[u8; 3]; 10] = [[137; 3], [255; 3], [255, 0, 0], [137; 3], [137; 3], [0, 255, 255], [0; 3], [0; 3], [255, 0, 255], [0, 255, 0]];
const COLORS: [[[u8; 3]; 10]; 6] = [
    MAIN,
    [[137; 3], [137; 3], [137, 0, 0], [137; 3], [137; 3], [0, 137, 137], MAIN[6], MAIN[7], MAIN[8], MAIN[9]],
    [[0; 3], [225; 3], [225, 0, 0], [0; 3], [0; 3], [0, 225, 225], MAIN[6], MAIN[7], MAIN[8], MAIN[9]],
    [[255; 3], [255; 3], MAIN[2], [255; 3], [255; 3], MAIN[5], MAIN[6], [255; 3], MAIN[8], MAIN[9]],
    [MAIN[0], MAIN[1], [255; 3], [255; 3], MAIN[4], MAIN[5], MAIN[6], MAIN[7], MAIN[8], MAIN[9]],
    [MAIN[0], MAIN[1], [137, 0, 0], MAIN[3], MAIN[4], MAIN[5], MAIN[6], MAIN[7], MAIN[8], MAIN[9]],
];

fn sample(image: &RgbaImage, name: &str, column: usize, stats: &mut Vec<String>, failures: &mut Vec<String>) {
    for ((x, y), [r, g, b]) in POINTS.into_iter().zip(COLORS[column]) {
        record(name, [x, y], image.get_pixel(x, y).0, [r, g, b, 255], true, stats, failures);
    }
}

fn record(name: &str, [x, y]: [u32; 2], actual: [u8; 4], expected: [u8; 4], quantized: bool, stats: &mut Vec<String>, failures: &mut Vec<String>) {
    let pass = actual.into_iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= u8::from(quantized && e != 0 && e != 255));
    let line = format!("{name} ({x},{y}) actual={actual:?} expected={expected:?} {}", if pass { "PASS" } else { "FAIL" });
    if !pass { failures.push(line.clone()); }
    stats.push(line);
}

fn pixel_camera(editor: &mut Verification, game: &Path, baseline: &RgbaImage, stats: &mut Vec<String>, failures: &mut Vec<String>) -> Result<()> {
    let large = game_pixels(editor, [1280, 720])?;
    large.save(game.join("PixelPerfect-1280x720.png"))?;
    for (x, y) in POINTS.into_iter().take(9) {
        record("PixelPerfect-4x", [4*x + 2, 4*y + 2], large.get_pixel(4*x + 2, 4*y + 2).0, baseline.get_pixel(x, y).0, false, stats, failures);
    }
    let mut bad_blocks = 0;
    for (x, y) in (144..160).flat_map(|x| (62..78).map(move |y| (4*x, 4*y))) {
        let origin = large.get_pixel(x, y);
        if (0..4).any(|dy| (0..4).any(|dx| large.get_pixel(x + dx, y + dy) != origin)) { bad_blocks += 1; }
    }
    let blocks = format!("PixelPerfect-4x shadow: 256 blocks, {bad_blocks} nonconstant RGBA blocks");
    if bad_blocks != 0 { failures.push(blocks.clone()); }
    stats.push(blocks);
    let small = game_pixels(editor, [1024, 768])?;
    small.save(game.join("PixelPerfect-1024x768.png"))?;
    for ([x, y], expected) in [([513, 385], [137, 137, 137, 255]), ([40, 28], [0, 255, 0, 255]), ([900, 20], [0, 0, 0, 255])] {
        record("PixelPerfect-3x", [x, y], small.get_pixel(x, y).0, expected, true, stats, failures);
    }
    Ok(())
}

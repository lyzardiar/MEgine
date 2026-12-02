//! AR-08 / AR-UE-01,04 through the real workspace and offscreen Game view.

mod input;
mod scene;

use super::auto_layout::{click, history, redo, select, undo};
use super::content_fit::{frame, set_narrow_inspector, sync};
use super::{Verification, VerifyResult};
use crate::game_input::GameViewportMetrics;
use crate::scene_document::save_scene_document;
use crate::state::GameAspect;
use me_ecs::LocalTransform;
use me_render::{Camera3D, RenderPipelineAsset};
use me_scene::{AspectRatioFitMode as Mode, AspectRatioFitter, CanvasComponentEdit as Edit, CanvasRenderMode, CanvasScaleMode, CanvasScaler, RectTransform, SceneAsset, SceneOp, TransactionBatch, UiCanvas, UiImage};
use me_scene::transaction::{CanvasSpawn, CanvasSpawnParent};
use me_ui::UiRect;
use serde_json::{Value, json};
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::Path};

const WINDOW: [u32; 2] = [880, 640];
const GAME: [u32; 2] = [800, 600];
const ROOT: &str = "AuthorCanvas";
const CHILD: &str = "AspectChild";
const PARENT: &str = "AspectParent";
const INITIAL: &str = "assets/AspectAuthoring.mscene.ron";
const RATIO: f32 = 16.0 / 9.0;
const AUTHOR_RECT: RectTransform = RectTransform {
    anchor_min: [0.0; 2], anchor_max: [0.0; 2], pivot: [0.25, 0.75], anchored_position: [160.0, 150.0], size_delta: [320.0, 90.0], rotation_degrees: 0.0,
};
const FIT_SIZE: [f32; 2] = [400.0, 225.0];
const ENVELOPE_SIZE: [f32; 2] = [1600.0 / 3.0, 300.0];
const BACKGROUND: [u8; 3] = [0x18, 0x20, 0x28];
const FILL: [u8; 3] = [0x45, 0xB8, 0x6A];
const REPORT: &str = "editor-authoring-report.json";

/// Editor-only acceptance entry for the same-commit Editor/Player candidate runner.
pub(crate) fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("canvas-aspect-authoring".into()).stack_size(8 * 1024 * 1024);
        worker.spawn_scoped(scope, || verify_workspace(&output).map_err(|e| e.to_string()))?.join()
            .map_err(|_| "Aspect Ratio Fitter authoring worker panicked")?.map_err(Into::into)
    })
}

fn verify_workspace(output: &Path) -> VerifyResult {
    let mut checks = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| replay(output, &mut checks)));
    let error = match result {
        Ok(result) => result.err().map(|err| err.to_string()),
        Err(panic) => Some(panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("assertion failed").to_owned()),
    };
    let receipt = json!({ "cases": ["AR-08", "AR-UE-01", "AR-UE-02", "AR-UE-03", "AR-UE-04"], "window": WINDOW, "game": GAME,
        "inspector_target_px": 200, "passed": error.is_none(), "error": error, "checks": checks });
    fs::write(output.join(REPORT), serde_json::to_vec_pretty(&receipt)?)?;
    if let Some(error) = error { return Err(format!("{error}; see {}", output.join(REPORT).display()).into()); }
    println!("Aspect Ratio Fitter authoring passed; {}", output.join(REPORT).display());
    Ok(())
}

fn replay(output: &Path, checks: &mut Vec<Value>) -> VerifyResult {
    let project = output.join("authoring-project");
    fs::create_dir_all(project.join("assets"))?;
    let mut editor = Verification::with_dimensions(&project, WINDOW)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    let scene = fixture(&mut editor);
    save_scene_document(&project.join(INITIAL), INITIAL, &scene)?;
    editor.state.open_scene_document(Path::new(INITIAL), &mut editor.app)?;
    editor.state.game_aspect = GameAspect::Free;
    editor.state.game_maximize_on_play = false;
    select(&mut editor, CHILD);
    set_narrow_inspector(&mut editor);
    let inspector = input::inspector_rect(&editor.tree());
    checks.push(json!({ "step": "workspace", "inspector": inspector }));
    assert!((inspector[2] - 200.0).abs() < 0.5, "Inspector width {}px", inspector[2]);

    let baseline = history(&editor).undo_len();
    input::narrow(&mut editor, output, checks)?;
    scene::enable(&mut editor);
    state(&mut editor, checks, "Fit", Mode::FitInParent, RATIO, AUTHOR_RECT, FIT_SIZE, baseline);
    input::effective(&mut editor, checks, "Fit", FIT_SIZE, [false; 2]);
    pixels(&mut editor, output, checks, "fit", false)?;
    scene::record(&mut editor, output, checks, "ar-ue-02-fit", scene::Expected::parent(FIT_SIZE))?;

    input::confirm_envelope(&mut editor, checks, baseline);
    state(&mut editor, checks, "Envelope", Mode::EnvelopeParent, RATIO, AUTHOR_RECT, ENVELOPE_SIZE, baseline + 1);
    input::effective(&mut editor, checks, "Envelope", ENVELOPE_SIZE, [false; 2]);
    pixels(&mut editor, output, checks, "envelope", true)?;
    scene::record(&mut editor, output, checks, "ar-ue-02-envelope", scene::Expected::parent(ENVELOPE_SIZE))?;
    undo(&mut editor);
    state(&mut editor, checks, "Undo", Mode::FitInParent, RATIO, AUTHOR_RECT, FIT_SIZE, baseline);
    input::effective(&mut editor, checks, "Undo", FIT_SIZE, [false; 2]);
    pixels(&mut editor, output, checks, "undo", false)?;
    scene::record(&mut editor, output, checks, "ar-ue-04-mode-undo", scene::Expected::parent(FIT_SIZE))?;
    redo(&mut editor);
    state(&mut editor, checks, "Redo", Mode::EnvelopeParent, RATIO, AUTHOR_RECT, ENVELOPE_SIZE, baseline + 1);
    input::effective(&mut editor, checks, "Redo", ENVELOPE_SIZE, [false; 2]);
    pixels(&mut editor, output, checks, "redo", true)?;
    scene::record(&mut editor, output, checks, "ar-ue-04-mode-redo", scene::Expected::parent(ENVELOPE_SIZE))?;

    for draft in ["0", "-2", "NaN", "Inf"] {
        input::reject_ratio(&mut editor, checks, draft);
        state(&mut editor, checks, "Rejected draft", Mode::EnvelopeParent, RATIO, AUTHOR_RECT, ENVELOPE_SIZE, baseline + 1);
        input::escape(&mut editor);
    }
    input::cancel_ratio(&mut editor, checks);
    state(&mut editor, checks, "Cancelled ratio", Mode::EnvelopeParent, RATIO, AUTHOR_RECT, ENVELOPE_SIZE, baseline + 1);

    input::enter_ratio(&mut editor, "2");
    state(&mut editor, checks, "Confirmed ratio", Mode::EnvelopeParent, 2.0, AUTHOR_RECT, [600.0, 300.0], baseline + 2);
    undo(&mut editor);
    state(&mut editor, checks, "Undo ratio", Mode::EnvelopeParent, RATIO, AUTHOR_RECT, ENVELOPE_SIZE, baseline + 1);
    scene::record(&mut editor, output, checks, "ar-ue-04-ratio-undo", scene::Expected::parent(ENVELOPE_SIZE))?;
    redo(&mut editor);
    state(&mut editor, checks, "Redo ratio", Mode::EnvelopeParent, 2.0, AUTHOR_RECT, [600.0, 300.0], baseline + 2);
    scene::record(&mut editor, output, checks, "ar-ue-04-ratio-redo", scene::Expected::parent([600.0, 300.0]))?;
    undo(&mut editor);
    play_stop(&mut editor, checks, baseline + 1);
    archives(&mut editor, output, checks)?;
    editor.state.open_scene_document(Path::new(INITIAL), &mut editor.app)?;
    scene::matrix(&mut editor, output, checks)
}

fn color(rgb: [u8; 3]) -> [f32; 4] {
    let [r, g, b] = rgb.map(|channel| f32::from(channel) / 255.0);
    [r, g, b, 1.0]
}

fn fixture(editor: &mut Verification) -> SceneAsset {
    let backdrop = RectTransform { anchor_min: [0.0; 2], anchor_max: [1.0; 2], size_delta: [0.0; 2], ..Default::default() };
    let nodes = vec![
        CanvasSpawn { name: ROOT.into(), components: vec![Edit::Canvas(Some(UiCanvas { pixel_perfect: false, ..Default::default() })),
            Edit::Scaler(Some(CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() }))], ..Default::default() },
        CanvasSpawn { name: "Background".into(), parent: Some(CanvasSpawnParent::Earlier(0)), components: vec![Edit::Rect(Some(backdrop)), Edit::Image(Some(UiImage { color: color(BACKGROUND), raycast_target: false, ..Default::default() }))], ..Default::default() },
        CanvasSpawn { name: PARENT.into(), parent: Some(CanvasSpawnParent::Earlier(0)), components: vec![Edit::Rect(Some(RectTransform { size_delta: [400.0, 300.0], ..Default::default() }))], ..Default::default() },
        CanvasSpawn { name: CHILD.into(), parent: Some(CanvasSpawnParent::Earlier(2)), components: vec![Edit::Rect(Some(AUTHOR_RECT)), Edit::Image(Some(UiImage { color: color(FILL), ..Default::default() })), Edit::AspectRatioFitter(Some(AspectRatioFitter { mode: Mode::FitInParent, aspect_ratio: RATIO }))], ..Default::default() },
        CanvasSpawn { name: "Camera".into(), local: LocalTransform { translation: [0.0, 0.0, 10.0].into(), ..Default::default() },
            components: vec![Edit::Camera(Some(Camera3D::default()))], ..Default::default() },
    ];
    editor.state.commit_tx(&mut editor.app, TransactionBatch { label: "Create AR-08 fixture".into(), ops: vec![SceneOp::SpawnCanvas(nodes)] }).expect("AR-08 fixture");
    editor.snapshot()
}

fn state(editor: &mut Verification, checks: &mut Vec<Value>, step: &str, mode: Mode, ratio: f32, author: RectTransform, size: [f32; 2], depth: usize) {
    sync(editor, GAME);
    let entity = editor.entity(CHILD);
    let fitter = *editor.app.world.get::<AspectRatioFitter>(entity).expect(CHILD);
    let authored = *editor.app.world.get::<RectTransform>(entity).expect(CHILD);
    let canvas = frame(editor);
    let size_now = canvas.node(entity).expect("AspectChild in CanvasFrame").local_rect.size().to_array();
    let axes = [0, 1].map(|axis| format!("{:?}", canvas.layout_axis(entity, axis)));
    let undo_len = history(editor).undo_len();
    let redo_len = history(editor).redo_labels().len();
    checks.push(json!({ "step": step, "mode": format!("{:?}", fitter.mode), "expected_mode": format!("{mode:?}"),
        "ratio": fitter.aspect_ratio.to_string(), "expected_ratio": ratio.to_string(), "author_rect": authored,
        "size": size_now, "expected_size": size, "axes": axes, "undo_depth": undo_len, "expected_undo_depth": depth, "redo_depth": redo_len, "playing": editor.state.is_playing }));
    assert_eq!(fitter.mode, mode, "{step} mode");
    assert_eq!(fitter.aspect_ratio.to_bits(), ratio.to_bits(), "{step} ratio");
    assert_eq!(authored, author, "{step} author RectTransform");
    assert!(size_now.into_iter().zip(size).all(|(actual, expected)| (actual - expected).abs() <= 0.001), "{step} size {size_now:?} expected {size:?}");
    assert_eq!(undo_len, depth, "{step} Undo depth");
}

fn pixels(editor: &mut Verification, output: &Path, checks: &mut Vec<Value>, step: &str, envelope: bool) -> VerifyResult {
    let slot = UiRect { x: 0.0, y: 0.0, width: GAME[0] as f32, height: GAME[1] as f32 };
    let bitmap = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
    assert_eq!([bitmap.width(), bitmap.height()], GAME);
    bitmap.save(output.join(format!("ar-08-{step}-game.png")))?;
    sync(editor, GAME);
    let entity = editor.entity(CHILD);
    let frame = frame(editor);
    for ([x, y], inside) in [([400, 300], true), ([400, 170], envelope), ([180, 300], envelope)] {
        let actual = bitmap.get_pixel(x, y).0;
        let expected = if inside { FILL } else { BACKGROUND };
        let hit = frame.hit_test([x as f32, y as f32]).map(|hit| hit.entity == entity);
        checks.push(json!({ "step": step, "game_point": [x, y], "pixel": actual, "expected_rgb": expected, "child_hit": hit, "expected_hit": inside }));
        assert_eq!(hit, inside.then_some(true), "{step} Game hit ({x}, {y})");
        assert!(actual.into_iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1), "{step} Game pixel ({x}, {y}): {actual:?} expected {expected:?}");
    }
    Ok(())
}

fn aspect_edges(editor: &mut Verification, scene: &mut SceneAsset, output: &Path, checks: &mut Vec<Value>) -> VerifyResult {
    use me_ui_bridge::{CanvasAspectFitIssue as Issue, CanvasLayoutAxisSource as Source};
    let zero = RectTransform { size_delta: [0.0, 90.0], ..AUTHOR_RECT };
    for (archive, author, ratio, size, writable, reason) in [
        ("Overflow", AUTHOR_RECT, f32::MIN_POSITIVE, AUTHOR_RECT.size_delta, [true; 2], Some("Size is outside the supported range")),
        ("LegalZero", zero, RATIO, [0.0; 2], [true, false], None),
    ] {
        let child = scene.entities.iter_mut().find(|record| record.name == CHILD).unwrap();
        child.rect_transform = Some(author);
        child.aspect_ratio_fitter = Some(AspectRatioFitter { mode: Mode::WidthControlsHeight, aspect_ratio: ratio });
        open_variant(editor, scene, archive, CHILD)?;
        state(editor, checks, archive, Mode::WidthControlsHeight, ratio, author, size, 0);
        input::effective(editor, checks, archive, size, writable);
        input::expect_reason(editor, checks, archive, reason);
        let mut expected = scene::Expected::ordinary(size);
        if archive == "LegalZero" {
            expected.source[1] = Source::AspectRatioFitter;
            expected.locks = 1;
            expected.resize = 0;
            expected.recovery = Some([true, false]);
        } else { expected.issue = Some(Issue::AspectSizeOutOfRange { axes: [false, true] }); }
        scene::record(editor, output, checks, &format!("ar-ue-04-{archive}"), expected)?;
    }

    for (archive, render_mode, mode, size, reason) in [
        ("ScreenRoot", CanvasRenderMode::ScreenSpaceOverlay, Mode::WidthControlsHeight, [800.0, 600.0], Some("Root size driven by Viewport")),
        ("WorldRoot", CanvasRenderMode::WorldSpace, Mode::WidthControlsHeight, [320.0, 180.0], None),
        ("NoParent", CanvasRenderMode::WorldSpace, Mode::FitInParent, [320.0, 90.0], Some("Parent bounds unavailable")),
    ] {
        let root = scene.entities.iter_mut().find(|record| record.name == ROOT).unwrap();
        root.rect_transform = Some(AUTHOR_RECT);
        root.ui_canvas.as_mut().unwrap().render_mode = render_mode;
        root.aspect_ratio_fitter = Some(AspectRatioFitter { mode, aspect_ratio: RATIO });
        open_variant(editor, scene, archive, ROOT)?;
        sync(editor, GAME);
        let root = editor.entity(ROOT);
        let actual = frame(editor).layout(root).expect("Canvas root frame layout").logical_size;
        let shown = input::effective_size(editor, checks, archive, size);
        checks.push(json!({ "step": archive, "frame_size": actual, "inspector_size": shown, "expected_size": size }));
        assert!(actual.into_iter().zip(size).all(|(a, b)| (a - b).abs() <= 0.001), "{archive} root size {actual:?}");
        input::expect_reason(editor, checks, archive, reason);
        editor.state.cam_target = me_base::Vec3::ZERO;
        let mut expected = scene::Expected::ordinary(size);
        match archive {
            "ScreenRoot" => {
                expected.source = [Source::ScreenCanvasRoot; 2];
                expected.position = Source::ScreenCanvasRoot;
                expected.issue = Some(Issue::UnsupportedScreenCanvasRoot);
                expected.resize = 0;
            }
            "WorldRoot" => { expected.source[1] = Source::AspectRatioFitter; expected.locks = 2; expected.resize = 2; }
            _ => { expected.issue = Some(Issue::AspectParentBoundsUnavailable); }
        }
        scene::record(editor, output, checks, &format!("ar-ue-04-{archive}"), expected)?;
    }
    Ok(())
}

fn open_variant(editor: &mut Verification, scene: &SceneAsset, archive: &str, selection: &str) -> VerifyResult {
    let relative = format!("assets/Aspect{archive}.mscene.bin");
    save_scene_document(&editor.state.project_root.join(&relative), &relative, scene)?;
    editor.state.open_scene_document(Path::new(&relative), &mut editor.app)?;
    select(editor, selection);
    Ok(())
}

fn play_stop(editor: &mut Verification, checks: &mut Vec<Value>, author_depth: usize) {
    let pre_play = (history(editor).undo_labels(), history(editor).redo_labels(), editor.state.scene_dirty);
    let pre_play_rect = *editor.app.world.get::<RectTransform>(editor.state.selected.expect("Play selection")).unwrap();
    click(editor, "PlayButton");
    assert!(editor.state.is_playing, "PlayButton starts Play");
    let depth = history(editor).undo_len();
    input::pick_mode(editor, 0);
    input::enter_ratio(editor, "2");
    input::edit_number(editor, "CanvasEdit_RectWidth", "240");
    input::pick_mode(editor, 1);
    let runtime_rect = RectTransform { size_delta: [240.0, AUTHOR_RECT.size_delta[1]], ..AUTHOR_RECT };
    state(editor, checks, "Play edits", Mode::WidthControlsHeight, 2.0, runtime_rect, [240.0, 120.0], depth + 4);
    input::effective(editor, checks, "Play edits", [240.0, 120.0], [true, false]);
    click(editor, "PlayButton");
    assert!(!editor.state.is_playing, "PlayButton stops Play");
    state(editor, checks, "Stop", Mode::EnvelopeParent, RATIO, pre_play_rect, ENVELOPE_SIZE, author_depth);
    input::effective(editor, checks, "Stop", ENVELOPE_SIZE, [false; 2]);
    assert_eq!((history(editor).undo_labels(), history(editor).redo_labels(), editor.state.scene_dirty), pre_play, "Stop restores author history and dirty flag");
    let restored = editor.entity(CHILD);
    assert_eq!(editor.state.selected, Some(restored), "Stop remaps selection");
}

fn archives(editor: &mut Verification, output: &Path, checks: &mut Vec<Value>) -> VerifyResult {
    let mut scene = editor.snapshot();
    for (relative, step) in [("assets/AspectReopen.mscene.ron", "RON reopen"), ("assets/AspectReopen.mscene.bin", "binary reopen")] {
        save_scene_document(&editor.state.project_root.join(relative), relative, &scene)?;
        editor.state.open_scene_document(Path::new(relative), &mut editor.app)?;
        state(editor, checks, step, Mode::EnvelopeParent, RATIO, AUTHOR_RECT, ENVELOPE_SIZE, 0);
    }

    for (index, ratio) in [0.0, -2.0, f32::NAN, f32::INFINITY].into_iter().enumerate() {
        // Produce a bad archive through the serializer. The editor's author transaction rejects these values.
        scene.entities.iter_mut().find(|record| record.name == CHILD).unwrap().aspect_ratio_fitter = Some(AspectRatioFitter { mode: Mode::EnvelopeParent, aspect_ratio: ratio });
        let relative = format!("assets/AspectBadRatio{index}.mscene.bin");
        save_scene_document(&editor.state.project_root.join(&relative), &relative, &scene)?;
        editor.state.open_scene_document(Path::new(&relative), &mut editor.app)?;
        select(editor, CHILD);
        state(editor, checks, "Bad archive", Mode::EnvelopeParent, ratio, AUTHOR_RECT, AUTHOR_RECT.size_delta, 0);
        input::effective(editor, checks, "Bad archive", AUTHOR_RECT.size_delta, [true; 2]);
        input::bad_archive(editor, checks, ratio, index == 0);
        if index == 0 {
            let expected = scene::Expected { issue: Some(me_ui_bridge::CanvasAspectFitIssue::InvalidAspectRatio), ..scene::Expected::ordinary(AUTHOR_RECT.size_delta) };
            scene::record(editor, output, checks, "ar-ue-04-bad-archive", expected)?;
        }
    }
    aspect_edges(editor, &mut scene, output, checks)
}

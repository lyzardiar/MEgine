//! Offscreen Editor acceptance for Canvas drag and drop.

mod author_evidence;
mod replay;
mod truth;

use super::{Verification, VerifyResult, author_click, author_node, author_reveal, copy_fixture, set_narrow_inspector};
use super::auto_layout::{history, redo, undo};
use crate::controls_ctx::find_named_rect;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_scene::{CanvasScaler, RectTransform, SceneName, TransactionLog, UiButton, UiCanvas, UiDragSource, UiDropZone, UiImage, capture_scene_document, load_scene_ron, save_scene_bin, save_scene_ron};
use me_ui_bridge::canvas_replay::load_event_script;
use std::{fs, path::Path, process::Command};
use winit::keyboard::{KeyCode, ModifiersState};

const FLAG: &str = "--verify-canvas-drag-drop";
const WORKER: &str = "--verify-canvas-drag-drop-worker";
const MINIMAL: &str = "--canvas-drag-drop-minimal";
const DD01_ONLY: &str = "--canvas-drag-drop-dd01-only";
const SUPPLEMENT_ONLY: &str = "--canvas-drag-drop-supplement-only";
const PACK: &str = "assets/canvas-drag-drop";
const MAIN: &str = "assets/canvas-drag-drop/scenes/Main.mscene.ron";
const POTION: &str = "Source_Potion";
const WIDE: [u32; 2] = [1280, 720];
const SMALL: [u32; 2] = [960, 540];
const CASES: [&str; 5] = ["dd01", "dd02", "dd03", "dd04", "dd05"];
const MARKER: &str = "Canvas drag/drop replay: ";

pub(super) fn dispatch(args: &[String]) -> bool {
    if !args.iter().any(|arg| arg == FLAG || arg == WORKER) { return false; }
    if let Err(error) = run(args) {
        eprintln!("Canvas drag/drop Editor: {error}");
        std::process::exit(1);
    }
    true
}

fn run(args: &[String]) -> VerifyResult {
    let index = args.iter().position(|arg| arg == FLAG || arg == WORKER).unwrap();
    ensure(args.iter().any(|arg| arg == "--nographics"), "requires --nographics")?;
    let out = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).ok_or("requires an output directory")?;
    fs::create_dir_all(out)?;
    let out = Path::new(out).canonicalize()?;
    let minimal = args.iter().any(|arg| arg == MINIMAL);
    let dd01_only = args.iter().any(|arg| arg == DD01_ONLY);
    let supplement_only = args.iter().any(|arg| arg == SUPPLEMENT_ONLY);
    ensure([minimal, dd01_only, supplement_only].into_iter().filter(|&active| active).count() <= 1, "drag/drop verification modes are mutually exclusive")?;
    if args[index] == WORKER {
        let worker = std::thread::Builder::new().name("canvas-drag-drop-verification".into()).stack_size(8 * 1024 * 1024);
        return match worker.spawn(move || verify(&out, minimal, dd01_only, supplement_only).map_err(|error| error.to_string()))?.join() {
            Ok(result) => result.map_err(Into::into),
            Err(panic) => std::panic::resume_unwind(panic),
        };
    }

    // The shared Player/Editor CanvasTrace writer emits to stdout. Capture that
    // stream at the process boundary so comparisons use the same formatter.
    let mut worker = Command::new(std::env::current_exe()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        worker.creation_flags(0x0800_0000);
    }
    worker.arg("--nographics").arg(WORKER).arg(&out);
    if minimal { worker.arg(MINIMAL); }
    if dd01_only { worker.arg(DD01_ONLY); }
    if supplement_only { worker.arg(SUPPLEMENT_ONLY); }
    let result = worker.output()?;
    fs::write(out.join("editor.log"), &result.stdout)?;
    fs::write(out.join("editor.stderr.log"), &result.stderr)?;
    let stdout = String::from_utf8(result.stdout)?;
    let traces = truth::write_traces(&out, &stdout)?;
    if !result.status.success() {
        eprint!("{}", String::from_utf8_lossy(&result.stderr));
        return Err(format!("offscreen worker exited {}; see {}", result.status, out.join("editor.log").display()).into());
    }
    if !supplement_only { truth::verify_traces(&traces, minimal, dd01_only)?; }
    let label = if supplement_only { "CDDU-02/03/05/12 supplemental probes" } else if minimal { "programmatic minimum" } else if dd01_only { "DD-01, dual-resolution Editor trace" } else { "DD-01..DD-07, dual-resolution Editor trace" };
    println!("Canvas drag/drop Editor PASS ({label}) at {}", out.display());
    Ok(())
}

fn verify(out: &Path, minimal: bool, dd01_only: bool, supplement_only: bool) -> VerifyResult {
    let project = out.join("project");
    fs::create_dir_all(project.join("assets"))?;
    if !minimal {
        if !Path::new(MAIN).is_file() { return Err(format!("missing formal fixture {MAIN}; use {MINIMAL} for the programmatic probe").into()); }
        copy_fixture(Path::new(PACK), &project.join(PACK))?;
    }
    let mut editor = Verification::with_dimensions(&project, WIDE)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    editor.state.scene_is_2d = true;
    if minimal {
        authoring(&mut editor, None)?;
        return minimal_replay(&mut editor, &project);
    }
    if !dd01_only {
        open(&mut editor, Path::new(MAIN))?;
        author_evidence::repair(&mut editor, out)?;
        open(&mut editor, Path::new(MAIN))?;
        authoring(&mut editor, Some(out))?;
        replay::wheel_occlusion(&mut editor, out)?;
    }
    if supplement_only { return Ok(()); }
    let cases = if dd01_only { &CASES[..1] } else { &CASES };
    for (label, size) in [("720p", WIDE), ("540p", SMALL)] {
        for &case in cases {
            let name = format!("{case}-{label}");
            let script = load_event_script(&project.join(PACK).join(format!("repros/{name}.ron")))?;
            ensure(!script.is_empty(), format!("{name} has no replay frames"))?;
            open(&mut editor, Path::new(MAIN))?;
            replay::run(&mut editor, size, &name, script, case == "dd05")?;
        }
    }
    if dd01_only { return Ok(()); }
    replay::cancellation_inputs(&mut editor)?;
    archive_and_stop(&mut editor, &project, out)
}

fn open(editor: &mut Verification, path: &Path) -> VerifyResult {
    editor.state.open_scene_document(path, &mut editor.app)?;
    Ok(())
}

fn ensure(ok: bool, message: impl Into<String>) -> VerifyResult {
    if !ok { return Err(message.into().into()); }
    Ok(())
}

fn mount(editor: &mut Verification, id: &str) -> VerifyResult {
    author_click(editor, "OpenAddCompBtn");
    editor.click("MenuSub_comp-ui");
    ensure(find_named_rect(&editor.tree(), id).is_some(), format!("Component > UI missing {id}"))?;
    editor.click(id);
    Ok(())
}

fn select(editor: &mut Verification, entity: Entity) {
    editor.state.select_entity(Some(entity), &mut editor.app);
    editor.state.focus_panel = crate::state::FocusPanel::Inspector;
}

fn has(editor: &mut Verification, id: &str) -> bool { find_named_rect(&editor.tree(), id).is_some() }

fn authoring(editor: &mut Verification, out: Option<&Path>) -> VerifyResult {
    const COMPONENTS: [(&str, &str); 2] = [("Add2D_DragSource", "Fold_UiDragSource"), ("Add2D_DropZone", "Fold_UiDropZone")];
    let empty = editor.app.world.spawn((LocalTransform::default(), SceneName("DragDrop_AuthorProbe".into()))).id();
    select(editor, empty);
    set_narrow_inspector(editor);
    let mut badges = Vec::new();
    let before_mounts = history(editor).undo_len();
    for ((action, fold), badge) in COMPONENTS.into_iter().zip(["DRAG", "DROP"]) {
        let before = history(editor).undo_len();
        mount(editor, action)?;
        ensure(history(editor).undo_len() == before + 1 && has(editor, fold), format!("{action} did not mount in one transaction"))?;
        ensure(editor.app.world.get::<RectTransform>(empty).is_some(), format!("{action} did not add RectTransform"))?;
        badges.push(author_evidence::hierarchy_badges(editor, empty, action, &[badge])?);
        undo(editor);
        ensure(history(editor).undo_len() == before && !has(editor, fold), format!("{action} was not undone"))?;
        ensure(editor.app.world.get::<RectTransform>(empty).is_none(), format!("{action} left its generated RectTransform after Undo"))?;
        badges.push(author_evidence::hierarchy_badges(editor, empty, &format!("{action} Undo"), &[])?);
        redo(editor);
        ensure(has(editor, fold) && editor.app.world.get::<RectTransform>(empty).is_some(), format!("{action} redo lost its component or dependency"))?;
        undo(editor);
    }
    for (action, _) in COMPONENTS { mount(editor, action)?; }
    for (_, fold) in COMPONENTS { ensure(has(editor, fold), format!("co-mounted entity lost {fold}"))?; }
    badges.push(author_evidence::hierarchy_badges(editor, empty, "co-mounted", &["DRAG", "DROP"])?);
    author_evidence::hierarchy_hits(editor, empty)?;
    undo(editor);
    ensure(history(editor).undo_len() == before_mounts + 1 && editor.app.world.get::<RectTransform>(empty).is_some()
        && has(editor, COMPONENTS[0].1) && !has(editor, COMPONENTS[1].1), "CDDU-02 co-mount Undo lost DRAG or retained DROP")?;
    badges.push(author_evidence::hierarchy_badges(editor, empty, "co-mounted Undo", &["DRAG"])?);
    redo(editor);
    badges.push(author_evidence::hierarchy_badges(editor, empty, "co-mounted Redo", &["DRAG", "DROP"])?);
    if let Some(out) = out { author_evidence::hierarchy_frame(editor, out, badges)?; }
    println!("CDDU-02 PASS: 880x640, single/co-mounted glyph boxes, Undo/Redo, Hierarchy row/eye/lock clicks");
    if !has(editor, "CanvasEdit_DragThresholdPx") { author_click(editor, "Chk_DragCustomThreshold"); }
    replace_text(editor, "CanvasEdit_DragChannel", " item ");
    ensure(editor.app.world.get::<UiDragSource>(empty).is_some_and(|source| source.channel == "item"), "Drag Channel did not trim on commit")?;
    author_click(editor, "Btn_DropAddChannel");
    replace_text(editor, "CanvasEdit_DropChannel_0", "   ");
    ensure(editor.app.world.get::<UiDropZone>(empty).is_some_and(|zone| zone.accepted_channels == ["default"]), "Drop Channel whitespace did not normalize to default")?;
    let mut geometry = Vec::new();
    for id in ["Chk_DragSourceInteractable", "CanvasEdit_DragChannel", "CanvasEdit_DragPayloadTag", "CanvasEdit_DragPayloadQty",
        "Chk_DragCustomThreshold", "CanvasEdit_DragThresholdPx", "Pick_DragScrollPolicy", "Pick_DragPreviewMode",
        "DragPreviewAlphaSlider", "CanvasEdit_DragPreviewAlpha", "CanvasEdit_DragOffsetX", "CanvasEdit_DragOffsetY", "Pick_DragEventKind",
        "Chk_DropZoneInteractable", "Chk_DropAllowSelf", "CanvasEdit_DropChannel_0", "Btn_DropAddChannel", "Btn_DropRemoveChannel_0",
        "Btn_DropClearChannels", "Slot_DropTargetGraphic", "OpenColor_DropNormal",
        "OpenColor_DropAccept", "OpenColor_DropReject", "OpenColor_DropDisabled", "Pick_DropEventKind"] {
        let tree = author_reveal(editor, id);
        let body = author_node(&tree, "InspectorBody").computed_rect;
        let rect = author_node(&tree, id).computed_rect;
        ensure(rect.width >= 20.0 && rect.height >= 20.0 && rect.x >= body.x - 0.5 && rect.x + rect.width <= body.x + body.width + 0.5
            && rect.y >= body.y - 0.5 && rect.y + rect.height <= body.y + body.height + 0.5,
            format!("200px Inspector clips {id}: {rect:?} in {body:?}"))?;
        let caption = find_named_rect(&tree, &format!("{id}::caption"));
        if let Some(caption) = caption {
            ensure(caption.y + caption.height <= rect.y + 0.5, format!("200px Inspector did not stack the {id} caption"))?;
        }
        geometry.push(serde_json::json!({"control": id, "rect": author_evidence::bounds(rect), "body": author_evidence::bounds(body), "caption": caption.map(author_evidence::bounds)}));
    }
    let tree = editor.tree();
    let offset_x = author_node(&tree, "CanvasEdit_DragOffsetX").computed_rect;
    let offset_y = author_node(&tree, "CanvasEdit_DragOffsetY").computed_rect;
    ensure(offset_x.y + offset_x.height <= offset_y.y, "200px Inspector did not put preview X/Y on separate rows")?;
    author_click(editor, "CanvasEdit_DragChannel");
    let gizmo = editor.state.gizmo_mode;
    let mut focus = Vec::new();
    for key in [KeyCode::KeyQ, KeyCode::KeyW, KeyCode::KeyE, KeyCode::KeyR, KeyCode::KeyT, KeyCode::KeyF, KeyCode::Delete, KeyCode::Backspace] {
        super::author_key(editor, key, ModifiersState::empty());
        ensure(editor.state.focused_input == crate::state::FocusedInput::InspectorCanvas && editor.state.gizmo_mode == gizmo
            && editor.app.world.get::<SceneName>(empty).is_some(), format!("200px Inspector leaked {key:?} to the viewport"))?;
        focus.push(format!("{key:?}"));
    }
    if let Some(out) = out { author_evidence::workspace(editor, out, geometry, focus, offset_x, offset_y)?; }
    super::author_key(editor, KeyCode::Escape, ModifiersState::empty());
    ensure(editor.app.world.get::<UiDragSource>(empty).is_some_and(|source| source.channel == "item"), "Escape changed the authored Drag Channel")?;
    println!("Canvas drag/drop authoring PASS: co-mount, Undo/Redo, badges, 200px Inspector");
    Ok(())
}

fn minimal_replay(editor: &mut Verification, project: &Path) -> VerifyResult {
    let world = &mut editor.app.world;
    let canvas = world.spawn((SceneName("Root_Canvas".into()), UiCanvas::default())).id();
    world.get_mut::<CanvasScaler>(canvas).unwrap().reference_resolution = [1280.0, 720.0];
    for (name, position, size, action) in [
        (POTION, [160.0, -200.0], [80.0, 80.0], "Add2D_DragSource"),
        ("DropZone_Equip", [560.0, -200.0], [160.0, 160.0], "Add2D_DropZone"),
    ] {
        let rect = RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], anchored_position: position, size_delta: size, ..Default::default() };
        let entity = editor.app.world.spawn((SceneName(name.into()), ParentEntity(canvas), rect, UiImage::default())).id();
        if name == POTION { editor.app.world.entity_mut(entity).insert(UiButton::default()); }
        select(editor, entity);
        mount(editor, action)?;
    }
    let scene = project.join("assets/DragDropMinimum.mscene.ron");
    save_scene_ron(&scene, &capture_scene_document(&mut editor.app.world, "DragDropMinimum"))?;
    open(editor, &scene)?;
    replay::run(editor, WIDE, "minimum", replay::minimum(), false)
}

fn replace_text(editor: &mut Verification, id: &str, value: &str) {
    author_click(editor, id);
    super::author_key(editor, KeyCode::KeyA, ModifiersState::CONTROL);
    editor.controls.handle_ime_commit(value, &mut editor.state);
    super::author_key(editor, KeyCode::Enter, ModifiersState::empty());
}

fn archive_and_stop(editor: &mut Verification, project: &Path, out: &Path) -> VerifyResult {
    open(editor, Path::new(MAIN))?;
    let original = capture_scene_document(&mut editor.app.world, "Main");
    ensure(original.entities.len() == 16, format!("DD-06 expected 16 authored entities, got {}", original.entities.len()))?;
    let a = out.join("roundtrip-a.mscene.ron");
    let b = out.join("roundtrip-b.mscene.ron");
    let bin = out.join("roundtrip.mscene.bin");
    save_scene_ron(&a, &original)?;
    open(editor, &a)?;
    let reopened = capture_scene_document(&mut editor.app.world, "Main");
    ensure(reopened == original && load_scene_ron(&a)? == original, "DD-06 RON changed authored data")?;
    save_scene_ron(&b, &reopened)?;
    let saved = fs::read(&a)?;
    ensure(saved == fs::read(&b)?, "DD-06 RON changed on second save")?;
    let sha256 = crate::headless_physics_3d::evidence::sha256(saved.as_slice())?;
    println!("Canvas drag/drop DD-06 RON bytes={} sha256={sha256}", saved.len());
    save_scene_bin(&bin, &reopened)?;
    open(editor, &bin)?;
    ensure(capture_scene_document(&mut editor.app.world, "Main") == original, "DD-06 binary reopen changed authored data")?;
    let dd01 = project.join(PACK).join("repros/dd01-720p.ron");
    replay::run(editor, WIDE, "dd06-bin", load_event_script(&dd01)?, false)?;
    open(editor, Path::new(MAIN))?;
    replay::stop_and_restore(editor, load_event_script(&dd01)?)?;
    replay::legacy(editor, project, out)?;
    println!("Canvas drag/drop DD-06 archive and DD-07 Play/Stop PASS");
    Ok(())
}

fn history_labels(editor: &Verification) -> [Vec<(u64, String)>; 2] {
    let log = editor.app.world.resource::<TransactionLog>();
    [log.undo_labels(), log.redo_labels()]
}

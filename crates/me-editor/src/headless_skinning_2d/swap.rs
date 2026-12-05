//! Offscreen replay of the Game viewport and the real Sprite swap Inspector controls.

use super::{Verification, VerifyResult, skinning_2d::{click, game, key, layout, rect, reveal, seek, select, slot, undo_len}};
use me_render::{RenderPipelineAsset, SpriteSkin2D};
use me_scene::{TransactionLog, sprite_parts_2d::{SpritePartFault2D, SpritePartRuntime2D}, sprite_swap_replay as replay};
use me_ui::{WidgetKind, paint::{PaintOutput, ViewportSlotRect}};
use serde_json::{Value, json};
use std::{fs::{self, File}, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

const AUTHOR: &str = "SkinSwapAuthorPart";
const REQUEST: &str = "SkinSwapRequestPart";
const EMPTY: ModifiersState = ModifiersState::empty();

pub(super) fn dispatch(args: &[String]) -> bool {
    if !args.iter().any(|arg| arg == replay::FLAG) { return false; }
    let run = || -> VerifyResult {
        let [headless, flag, mode, project, scene, output] = args else { return Err(usage().into()); };
        if headless != "--nographics" || flag != replay::FLAG { return Err(usage().into()); }
        let (mode, project, scene, output) = (mode.clone(), project.clone(), scene.clone(), output.clone());
        std::thread::Builder::new().name("sprite-swap-replay".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || run_mode(&mode, Path::new(&project), Path::new(&scene), Path::new(&output)).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Sprite swap Editor replay panicked")??;
        Ok(())
    };
    if let Err(error) = run() {
        eprintln!("Sprite swap Editor replay: {error}");
        std::process::exit(1);
    }
    true
}

fn usage() -> String {
    format!("usage: me-editor --nographics {} replay|session|inspect|inspect-narrow|fault|fault-narrow|archive PROJECT SCENE OUTPUT", replay::FLAG)
}

fn run_mode(mode: &str, project: &Path, scene: &Path, output: &Path) -> VerifyResult {
    if mode == "archive" { return archive(&project.join(scene), output); }
    if !matches!(mode, "replay" | "session" | "inspect" | "inspect-narrow" | "fault" | "fault-narrow") { return Err(usage().into()); }
    let project = project.canonicalize()?;
    let path = project.join(scene);
    let (dimensions, inspector) = if mode.ends_with("-narrow") { ([880, 640], 200.0) } else { ([1600, 900], 340.0) };
    let mut editor = Verification::with_dimensions(&project, dimensions)?;
    layout(&mut editor, inspector, true, if mode.starts_with("fault") { "project" } else { "timeline" });
    open(&mut editor, &path)?;
    let mut log = replay::output(output)?;
    let info = editor.gpu.adapter.get_info();
    replay::record(&mut log, "adapter", json!({"name": info.name, "backend": format!("{:?}", info.backend), "vendor": info.vendor, "device": info.device}))?;
    match mode {
        "fault" | "fault-narrow" => faults(&mut editor, output, &mut log),
        "session" => authoring(&mut editor, &path, output, &mut log, false),
        _ => {
            let inspect = mode.starts_with("inspect");
            if inspect { authoring(&mut editor, &path, output, &mut log, true)?; }
            play(&mut editor, output, &mut log, inspect)
        }
    }
}

fn open(editor: &mut Verification, path: &Path) -> VerifyResult {
    editor.state.open_scene_document(path, &mut editor.app)?;
    editor.state.game_aspect = crate::state::GameAspect::Free;
    editor.state.show_gizmos = false;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    Ok(())
}

fn choose(editor: &mut Verification, control: &str, last: bool) {
    reveal(editor, control);
    click(editor, control);
    key(editor, if last { KeyCode::End } else { KeyCode::Home }, EMPTY);
    key(editor, KeyCode::Enter, EMPTY);
}

fn author_part(editor: &mut Verification) -> u32 {
    let sleeve = editor.entity("Sleeve");
    editor.app.world.get::<SpriteSkin2D>(sleeve).and_then(|skin| skin.shared_member).expect("Sleeve shared binding").part_id
}

fn check_author(editor: &mut Verification, part_id: u32) {
    editor.tree();
    assert_eq!(author_part(editor), part_id);
    let part = editor.app.world.resource::<SpritePartRuntime2D>().frame(replay::SLOT).expect("author preview render part");
    assert_eq!(part.part_id, part_id);
}

fn scene_guid(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    Ok(me_asset::AssetMeta::read(path, "", me_asset::ImporterKind::Scene)?.guid.to_string())
}

fn authoring(editor: &mut Verification, path: &Path, output: &Path, log: &mut File, inspect: bool) -> VerifyResult {
    let guid = scene_guid(path)?;
    select(editor, "Swap Root");
    if inspect {
        inspector(editor, output, log, "edit-root")?;
        fold(editor, "Fold_SkinSwapRoot", "SkinSwapLibrary");
    }
    select(editor, "Sleeve");
    if inspect {
        inspector(editor, output, log, "edit-member")?;
        fold(editor, "Fold_SpriteSkin2D", AUTHOR);
        root_navigation(editor, output, log)?;
    }
    let undo = undo_len(editor);
    reveal(editor, AUTHOR);
    click(editor, AUTHOR);
    key(editor, KeyCode::ArrowDown, EMPTY);
    key(editor, KeyCode::Escape, EMPTY);
    assert_eq!((author_part(editor), undo_len(editor)), (201, undo));
    if inspect {
        key(editor, KeyCode::Tab, ModifiersState::SHIFT);
        assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some("SkinSwapCategory"));
        inspector(editor, output, log, "tab-reverse")?;
        key(editor, KeyCode::Tab, EMPTY);
        assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(AUTHOR));
        inspector(editor, output, log, "tab-forward")?;
    }
    key(editor, KeyCode::Enter, EMPTY);
    key(editor, KeyCode::ArrowDown, EMPTY);
    key(editor, KeyCode::Enter, EMPTY);
    check_author(editor, 202);
    assert_eq!(undo_len(editor), undo + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    check_author(editor, 201);
    assert!(editor.state.redo(&mut editor.app).is_some());
    check_author(editor, 202);
    editor.state.save_current_scene(&mut editor.app);
    assert!(!editor.state.scene_dirty);
    open(editor, path)?;
    check_author(editor, 202);
    assert_eq!(scene_guid(path)?, guid);
    fs::copy(path, output.join("author-202.mscene.ron"))?;
    select(editor, "Sleeve");
    choose(editor, AUTHOR, false);
    editor.state.save_current_scene(&mut editor.app);
    assert!(!editor.state.scene_dirty);
    assert_eq!(author_part(editor), 201);
    assert_eq!(scene_guid(path)?, guid);
    replay::record(log, "authoring", json!({"before": 201, "undo": 201, "redo": 202, "reopen": 202, "restored": 201, "guid": guid}))?;
    if !inspect {
        choose(editor, AUTHOR, true);
        assert!(editor.state.undo(&mut editor.app).is_some());
        assert_eq!(author_part(editor), 201);
        assert!(editor.state.scene_dirty && history(editor).1 > 0);
        play(editor, output, log, false)?;
    }
    Ok(())
}

fn root_navigation(editor: &mut Verification, output: &Path, log: &mut File) -> VerifyResult {
    const ROOT: &str = "SkinSwapGroupRoot";
    const NAV: &str = "SkinSwapSelectRoot";
    reveal(editor, ROOT);
    click(editor, ROOT);
    key(editor, KeyCode::Escape, EMPTY);
    key(editor, KeyCode::Tab, EMPTY);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(NAV));
    key(editor, KeyCode::Tab, EMPTY);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some("SkinSwapCategory"));
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(NAV));

    let tree = editor.tree();
    let (_, label) = tree.iter().find(|(_, node)| node.name == "SkinSwapSelectRoot::lbl").expect("Select Root label");
    let WidgetKind::Label { text, font_size } = &label.kind else { panic!("missing Select Root text") };
    let bounds = rect(&tree, "InspectorBody");
    let r = label.computed_rect;
    assert_eq!(text, "Select Root");
    assert!(r.width >= crate::kit::measure(text, *font_size, label.style.font), "Select Root label is truncated");
    assert!(r.x >= bounds.x && r.x + r.width <= bounds.x + bounds.width && r.y >= bounds.y && r.y + r.height <= bounds.y + bounds.height,
        "keyboard focus did not reveal Select Root inside InspectorBody");
    inspector(editor, output, log, "select-root-focus")?;
    key(editor, KeyCode::Enter, EMPTY);
    assert_eq!(editor.state.inspected_entity(), Some(editor.entity("Swap Root")));
    select(editor, "Sleeve");
    Ok(())
}

fn fold(editor: &mut Verification, header: &str, field: &str) {
    reveal(editor, header);
    click(editor, header);
    assert!(crate::controls_ctx::find_named_rect(&editor.tree(), field).is_none(), "collapsed {header} retains {field}");
    click(editor, header);
    assert!(crate::controls_ctx::find_named_rect(&editor.tree(), field).is_some(), "expanded {header} lost {field}");
}

fn step(editor: &mut Verification, root: me_ecs::Entity) -> Result<Value, Box<dyn std::error::Error>> {
    let mut paint = PaintOutput::default();
    paint.viewports.push(ViewportSlotRect { view_id: 2, rect: slot(replay::SIZE) });
    let (_, _, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let (scene, _, _) = game.ok_or("Game viewport unavailable")?;
    Ok(replay::step(&editor.app.world, root, &scene, &editor.compositor.scene_renderer)?)
}

fn history(editor: &Verification) -> (usize, usize, bool) {
    let log = editor.app.world.resource::<TransactionLog>();
    (log.undo_len(), log.redo_len(), editor.state.scene_dirty)
}

fn play(editor: &mut Verification, output: &Path, log: &mut File, inspect: bool) -> VerifyResult {
    select(editor, "Swap Root");
    seek(editor, 7);
    let preview = editor.state.anim2d.preview.ok_or("tick 7 Edit preview unavailable")?;
    let before = game(editor, replay::SIZE)?;
    let saved = history(editor);
    click(editor, "PlayButton");
    click(editor, "PauseButton");
    assert!(editor.state.is_paused);
    select(editor, "Sleeve");
    let root = replay::root(&mut editor.app.world)?;
    for frame in 0..=33 {
        if frame == 15 {
            choose(editor, REQUEST, true);
            editor.app.tick_edit_only();
            game(editor, replay::SIZE)?.save(output.join("pause-f14.png"))?;
            replay::record(log, "paused", step(editor, root)?)?;
            if inspect {
                inspector(editor, output, log, "pause-f14-queued")?;
                select(editor, "Swap Root");
                reveal_suffix(editor, "::Queued");
                inspector(editor, output, log, "pause-f14-root")?;
                select(editor, "Sleeve");
            }
        }
        if frame == 16 {
            assert!(crate::inspector_skin2d::swap::queue_request(&mut editor.state, &mut editor.app, replay::ROOT, replay::SLEEVE, 101));
        }
        if frame == 17 { replay::interleave(&mut editor.app.world)?; }
        if frame >= 31 { replay::queue_case(&mut editor.app.world, frame)?; }
        if frame > 0 { click(editor, "StepButton"); }
        if replay::FRAMES.contains(&frame) { game(editor, replay::SIZE)?.save(output.join(format!("f{frame}.png")))?; }
        replay::record(log, if frame <= 30 { "frame" } else { "queue-check" }, step(editor, root)?)?;
        if inspect && [0, 15, 16].contains(&frame) {
            if frame == 16 { reveal_suffix(editor, "::Result"); }
            inspector(editor, output, log, &format!("play-f{frame}-member"))?;
            select(editor, "Swap Root");
            if frame == 16 { reveal_suffix(editor, "::Result"); }
            inspector(editor, output, log, &format!("play-f{frame}-root"))?;
            select(editor, "Sleeve");
        }
    }
    choose(editor, REQUEST, false);
    let pending = editor.app.world.resource::<SpritePartRuntime2D>().status(replay::SLOT).ok_or("missing Sleeve status before Stop")?;
    assert_eq!((pending.pending_part_id, pending.active_part_id), (Some(201), Some(202)));
    if inspect { inspector(editor, output, log, "pre-stop-queued")?; }
    click(editor, "PlayButton");
    let root = replay::root(&mut editor.app.world)?;
    assert_eq!(editor.state.selected, Some(root));
    assert!(!editor.state.is_playing);
    assert_eq!(history(editor), saved);
    assert_eq!(author_part(editor), 201);
    let status = editor.app.world.resource::<SpritePartRuntime2D>().status(replay::SLOT).ok_or("missing Sleeve status after Stop")?;
    assert!(status.pending_part_id.is_none() && status.last_rejection.is_none());
    let restored = editor.state.anim2d.preview.ok_or("Stop did not restore Edit preview")?;
    assert_eq!((restored.guid, restored.tick, restored.playing), (preview.guid, 7, false));
    assert_eq!(game(editor, replay::SIZE)?, before);
    if inspect {
        inspector(editor, output, log, "stop-root")?;
        select(editor, "Sleeve");
        inspector(editor, output, log, "stop-member")?;
    }
    click(editor, "PlayButton");
    let root = replay::root(&mut editor.app.world)?;
    let frame = step(editor, root)?;
    replay::record(log, "restart", frame)?;
    if inspect {
        select(editor, "Swap Root");
        inspector(editor, output, log, "restart-f0-root")?;
        select(editor, "Sleeve");
        reveal(editor, "SkinSwap::Member::Active");
        inspector(editor, output, log, "restart-f0-member")?;
    }
    replay::record(log, "stop", json!({"selected_id": replay::ROOT, "author": 201, "edit_tick": restored.tick, "undo": saved.0, "redo": saved.1, "dirty": saved.2}))?;
    click(editor, "PlayButton");
    Ok(())
}

fn reveal_suffix(editor: &mut Verification, suffix: &str) {
    let tree = editor.tree();
    let id = tree.iter().find(|(_, node)| node.name.starts_with("SkinSwap::") && node.name.ends_with(suffix))
        .unwrap_or_else(|| panic!("missing status {suffix}")).1.name.clone();
    reveal(editor, &id);
    let tree = editor.tree();
    let bounds = rect(&tree, "InspectorBody");
    let field = rect(&tree, &id);
    assert!(field.y >= bounds.y && field.y + field.height <= bounds.y + bounds.height, "status {id} is outside InspectorBody after scrolling");
}

fn inspector(editor: &mut Verification, output: &Path, log: &mut File, checkpoint: &str) -> VerifyResult {
    let tree = editor.tree();
    let has = |id| crate::controls_ctx::find_named_rect(&tree, id).is_some();
    if checkpoint.starts_with("play-") && checkpoint.ends_with("-member") {
        for id in ["Chk_Skin2dEnabled", "SkinSwapMode", "SkinSwapGroupRoot", "SkinSwapCategory", AUTHOR] {
            assert!(!has(id), "{id} must be read-only in Play");
        }
        assert!(has("SkinSwap::Member::Active") && has(REQUEST));
    }
    if checkpoint == "stop-member" {
        assert!(has(AUTHOR) && !has(REQUEST), "Stop did not restore the Edit controls");
    }
    let body = rect(&tree, "InspectorBody");
    let controls = tree.iter().filter(|(_, node)| node.name.starts_with("SkinSwap") || node.name.starts_with("Fold_SkinSwap") || node.name.starts_with("CanvasPick_SkinSwap") || node.name == "Fold_SpriteSkin2D")
        .map(|(_, node)| {
            let text = match &node.kind { WidgetKind::Label { text, .. } => Some(text), WidgetKind::Button { label, .. } => Some(label), _ => None };
            let r = node.computed_rect;
            json!({"id": node.name, "text": text, "rect": [r.x, r.y, r.width, r.height]})
        }).collect::<Vec<_>>();
    assert!(!controls.is_empty(), "missing Inspector controls at {checkpoint}");
    editor.capture(&output.join(format!("{checkpoint}.png")))?;
    replay::record(log, "inspector", json!({"checkpoint": checkpoint, "width": body.width, "focus": editor.state.canvas_controls.focus, "controls": controls}))?;
    Ok(())
}

fn faults(editor: &mut Verification, output: &Path, log: &mut File) -> VerifyResult {
    editor.app.tick_edit_only();
    select(editor, "Sleeve");
    let mut paint = PaintOutput::default();
    paint.viewports.push(ViewportSlotRect { view_id: 2, rect: slot(replay::SIZE) });
    let (_, _, game_slot) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let (scene, _, _) = game_slot.ok_or("fault Game viewport unavailable")?;
    let runtime = editor.app.world.get_resource::<SpritePartRuntime2D>().ok_or("fault runtime did not load the scene")?;
    let faults = runtime.binding_faults();
    let missing_slice = faults.iter().any(|fault| matches!(fault.reason, SpritePartFault2D::MissingSlice(_)));
    let mut members = Vec::new();
    for id in [3, 4] {
        let draw = scene.sprites.iter().find(|draw| me_scene::scene_record_id(&editor.app.world, draw.entity) == Some(id)).ok_or("missing fallback Sprite draw")?;
        members.push(json!({"member_id": id, "skinned": draw.skin.is_some(), "source_guid": draw.sprite_guid.map(|guid| guid.to_string()), "slice_id": draw.sprite_slice_id}));
    }
    replay::record(log, "fault", json!({"faults": faults, "members": members}))?;
    game(editor, replay::SIZE)?.save(output.join("fallback.png"))?;
    inspector(editor, output, log, "fault-member")?;
    if editor.app.world.resource::<SpritePartRuntime2D>().binding_faults().is_empty() {
        let before = history(editor);
        choose(editor, AUTHOR, true);
        assert_eq!((author_part(editor), history(editor)), (201, before));
        assert!(crate::inspector_skin2d::swap::is_open(&editor.state));
        assert!(crate::controls_ctx::find_named_rect(&editor.tree(), "CanvasPick_SkinSwap_1::reason").is_some());
        inspector(editor, output, log, "disabled-candidate")?;
        key(editor, KeyCode::Escape, EMPTY);
    }
    select(editor, "Swap Root");
    if missing_slice { reveal(editor, "SkinSwap::Category10"); }
    inspector(editor, output, log, "fault-root")
}

fn archive(path: &Path, output: &Path) -> VerifyResult {
    let scene = if path.extension().is_some_and(|ext| ext == "bin") { me_scene::load_scene_bin(path)? } else { me_scene::load_scene_ron(path)? };
    let records = scene.entities.iter().filter_map(|entity| entity.sprite_skin_2d.as_ref().map(|skin| {
        json!({"member_id": entity.stable_id, "group_root_id": skin.shared_member.map(|member| member.group_root_id),
            "category_id": skin.shared_member.map(|member| member.category_id), "part_id": skin.shared_member.map(|member| member.part_id),
            "rig": skin.rig_guid.map(|id| id.to_string())})
    })).collect::<Vec<_>>();
    let canonical = ron::to_string(&scene)?;
    let mut log = replay::output(output)?;
    fs::write(output.join("decoded.ron"), canonical)?;
    replay::record(&mut log, "archive", json!({"name": scene.name, "records": records}))?;
    Ok(())
}

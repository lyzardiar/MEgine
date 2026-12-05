//! Offscreen replay of the Game viewport and the real Sprite swap Inspector controls.

use super::{Verification, VerifyResult, skinning_2d::{click, game, key, layout, rect, reveal, seek, select, slot, undo_len}};
use me_render::{RenderPipelineAsset, SpriteSkin2D};
use me_scene::{TransactionLog, sprite_parts_2d::{SpritePartFault2D, SpritePartRuntime2D}, sprite_swap_replay as replay};
use me_ui::{UiRect, UiTree, WidgetKind, paint::{PaintOutput, ViewportSlotRect}};
use serde_json::{Value, json};
use std::{fs::{self, File}, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

const AUTHOR: &str = "SkinSwapAuthorPart";
const REQUEST: &str = "SkinSwapRequestPart";
const ROOT_FOLD: &str = "Fold_SkinSwapRoot";
const MEMBER_FOLD: &str = "Fold_SpriteSkin2D";
const SELECT_ROOT: &str = "SkinSwapSelectRoot";
const MEMBER_EDIT: &[&str] = &[MEMBER_FOLD, "Chk_Skin2dEnabled", "SkinSwapMode", "SkinSwapGroupRoot", SELECT_ROOT,
    "SkinSwapCategory", AUTHOR, "Chk_Skin2dShowBones", "Chk_Skin2dShowWire"];
const MEMBER_PLAY: &[&str] = &[MEMBER_FOLD, SELECT_ROOT, "SkinSwapInspectMemberLibrary", REQUEST, "Chk_Skin2dShowBones", "Chk_Skin2dShowWire"];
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

fn selected_id(editor: &Verification) -> Option<u64> {
    editor.state.inspected_entity().and_then(|entity| me_scene::scene_record_id(&editor.app.world, entity))
}

fn inside(outer: UiRect, inner: UiRect) -> bool {
    let epsilon = 0.01;
    inner.width > 0.0 && inner.height > 0.0 && inner.x >= outer.x - epsilon && inner.y >= outer.y - epsilon
        && inner.x + inner.width <= outer.x + outer.width + epsilon && inner.y + inner.height <= outer.y + outer.height + epsilon
}

fn focus_step(editor: &mut Verification, log: &mut File, phase: &str, input: &str, expected: &str) -> VerifyResult {
    let tree = editor.tree();
    let focus = editor.state.canvas_controls.focus.as_deref();
    let field = tree.iter().find(|(_, node)| node.name == expected).map(|(_, node)| node);
    let visible = field.is_some_and(|node| inside(rect(&tree, "InspectorBody"), node.computed_rect));
    let outline = field.is_some_and(|node| node.style.border_width > 0.0 && node.style.border_color == crate::theme_ext::pk::HI);
    replay::record(log, "focus", json!({"phase": phase, "input": input, "expected": expected, "focus": focus,
        "selected_id": selected_id(editor), "visible": visible, "outline": outline, "scroll": editor.state.insp_scroll}))?;
    assert_eq!(focus, Some(expected), "{phase}: {input}");
    assert!(visible && outline, "{phase}: {expected} has no visible focus outline");
    Ok(())
}

fn focus_chain(editor: &mut Verification, log: &mut File, phase: &str, order: &[&str]) -> VerifyResult {
    reveal(editor, order[0]);
    click(editor, order[0]);
    editor.tree();
    let collapsed: Vec<_> = editor.state.canvas_tab_order.borrow().1.iter()
        .filter(|(id, _)| crate::inspector_skin2d::swap::tab_control(id))
        .map(|(id, _)| id.clone()).collect();
    replay::record(log, "folded-focus", json!({"phase": phase, "selected_id": selected_id(editor), "order": collapsed}))?;
    assert_eq!(collapsed, [order[0]], "{phase}: collapsed card still contributes Tab stops");
    click(editor, order[0]);
    focus_step(editor, log, phase, "header", order[0])?;
    for &id in &order[1..] {
        key(editor, KeyCode::Tab, EMPTY);
        focus_step(editor, log, phase, "Tab", id)?;
    }
    for &id in order[..order.len() - 1].iter().rev() {
        key(editor, KeyCode::Tab, ModifiersState::SHIFT);
        focus_step(editor, log, phase, "Shift+Tab", id)?;
    }
    Ok(())
}

fn root_chain(editor: &mut Verification, log: &mut File, phase: &str) -> VerifyResult {
    let badge = format!("SkinSwapSelectMember_{}", editor.entity("Badge").to_bits());
    let sleeve = format!("SkinSwapSelectMember_{}", editor.entity("Sleeve").to_bits());
    let mut order = vec![ROOT_FOLD];
    if !editor.state.is_playing { order.push("SkinSwapLibrary"); }
    order.extend(["SkinSwapLocateLibrary", "SkinSwapInspectLibrary", "SkinSwapInspectSkeleton", &badge, &sleeve]);
    focus_chain(editor, log, phase, &order)
}

fn independent_chain(editor: &mut Verification, log: &mut File) -> VerifyResult {
    let sleeve = editor.entity("Sleeve");
    let original = editor.app.world.get::<SpriteSkin2D>(sleeve).expect("Sleeve skin").clone();
    {
        let mut skin = editor.app.world.get_mut::<SpriteSkin2D>(sleeve).expect("Sleeve skin");
        skin.shared_member = None;
        skin.rig_guid = Some(Default::default()); // An isolated unresolved rig exercises its repair action.
    }
    let result = focus_chain(editor, log, "edit-independent", &[MEMBER_FOLD, "Chk_Skin2dEnabled", "SkinSwapMode",
        "Slot_Skin2dRig", "Btn_Skin2dLocateRig", "Btn_Skin2dInspectRig", "Btn_Skin2dRepairRig", "Chk_Skin2dShowBones", "Chk_Skin2dShowWire"]);
    *editor.app.world.get_mut::<SpriteSkin2D>(sleeve).expect("Sleeve skin") = original;
    result
}

fn click_child(editor: &mut Verification, button: &str, child: &str) -> (String, [f32; 2]) {
    let tree = editor.tree();
    let r = rect(&tree, child);
    let point = [r.x + r.width * 0.5, r.y + r.height * 0.5];
    let hit = tree.hit_test(point[0], point[1]).and_then(|id| tree.get(id)).expect("missing raw pointer hit");
    assert_eq!(hit.name, child, "pointer did not hit the button child");
    let resolved = crate::controls_ctx::hover_name(&tree, point[0], point[1]);
    assert_eq!(resolved, button, "button child did not resolve to its parent");
    editor.click_position(point);
    (resolved, point)
}

fn navigate_child(editor: &mut Verification, log: &mut File, button: &str, expected: u64) -> VerifyResult {
    reveal(editor, button);
    let child = format!("{button}::lbl");
    let from = selected_id(editor);
    let (resolved, point) = click_child(editor, button, &child);
    let target = selected_id(editor);
    replay::record(log, "child-click", json!({"child": child, "resolved": resolved, "point": point,
        "from_id": from, "expected_id": expected, "selected_id": target}))?;
    assert_eq!(target, Some(expected), "click on {child} did not select the target");
    Ok(())
}

fn authoring(editor: &mut Verification, path: &Path, output: &Path, log: &mut File, inspect: bool) -> VerifyResult {
    let guid = scene_guid(path)?;
    select(editor, "Swap Root");
    if inspect {
        inspector(editor, output, log, "edit-root")?;
        fold(editor, ROOT_FOLD, "SkinSwapLibrary");
        root_chain(editor, log, "edit-root")?;
        let badge = format!("SkinSwapSelectMember_{}", editor.entity("Badge").to_bits());
        navigate_child(editor, log, &badge, 3)?;
        navigate_child(editor, log, SELECT_ROOT, replay::ROOT)?;
        let sleeve = format!("SkinSwapSelectMember_{}", editor.entity("Sleeve").to_bits());
        navigate_child(editor, log, &sleeve, 4)?;
    }
    select(editor, "Sleeve");
    if inspect {
        inspector(editor, output, log, "edit-member")?;
        fold(editor, MEMBER_FOLD, AUTHOR);
        focus_chain(editor, log, "edit-member", MEMBER_EDIT)?;
        independent_chain(editor, log)?;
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
    if inspect {
        root_chain(editor, log, "play-root")?;
        select(editor, "Sleeve");
        focus_chain(editor, log, "play-member", MEMBER_PLAY)?;
    }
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
                reveal_status(editor, &["SkinSwap::Member::Queued"]);
                inspector(editor, output, log, "pause-f14-queued")?;
                select(editor, "Swap Root");
                let queued = sleeve_status(editor, "Queued");
                reveal_status(editor, &[&queued]);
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
            if frame == 0 { focus_chain(editor, log, "pause-member", MEMBER_PLAY)?; }
            if frame == 16 { reveal_status(editor, &["SkinSwap::Member::Result"]); }
            inspector(editor, output, log, &format!("play-f{frame}-member"))?;
            select(editor, "Swap Root");
            if frame == 0 { root_chain(editor, log, "pause-root")?; }
            if frame == 16 {
                let rejected = sleeve_status(editor, "Result");
                reveal_status(editor, &[&rejected]);
            }
            inspector(editor, output, log, &format!("play-f{frame}-root"))?;
            select(editor, "Sleeve");
        }
    }
    choose(editor, REQUEST, false);
    let pending = editor.app.world.resource::<SpritePartRuntime2D>().status(replay::SLOT).ok_or("missing Sleeve status before Stop")?;
    assert_eq!((pending.pending_part_id, pending.active_part_id), (Some(201), Some(202)));
    if inspect {
        focus_step(editor, log, "stop-restored-selection", "before Stop", REQUEST)?;
        inspector(editor, output, log, "pre-stop-queued")?;
        key(editor, KeyCode::KeyP, ModifiersState::CONTROL);
        focus_step(editor, log, "stop-restored-selection", "Ctrl+P", ROOT_FOLD)?;
    } else { click(editor, "PlayButton"); }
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
        root_chain(editor, log, "stop-root")?;
        inspector(editor, output, log, "stop-root")?;
        select(editor, "Sleeve");
        focus_chain(editor, log, "stop-member", MEMBER_EDIT)?;
        inspector(editor, output, log, "stop-member")?;
    }
    click(editor, "PlayButton");
    let root = replay::root(&mut editor.app.world)?;
    if inspect {
        select(editor, "Swap Root");
        let [badge, sleeve] = restart_root_rows(editor);
        reveal_status(editor, &[&badge, &sleeve]);
    }
    let frame = step(editor, root)?;
    replay::record(log, "restart", frame)?;
    if inspect {
        inspector(editor, output, log, "restart-f0-root")?;
        select(editor, "Sleeve");
        reveal_status(editor, &["SkinSwap::Member::Active"]);
        inspector(editor, output, log, "restart-f0-member")?;
    }
    replay::record(log, "stop", json!({"selected_id": replay::ROOT, "author": 201, "edit_tick": restored.tick, "undo": saved.0, "redo": saved.1, "dirty": saved.2}))?;
    if inspect {
        // Restart began on Sleeve. Stop through the shortcut while Request Part owns focus.
        choose(editor, REQUEST, true);
        focus_step(editor, log, "stop-same-member", "before Stop", REQUEST)?;
        key(editor, KeyCode::KeyP, ModifiersState::CONTROL);
        assert_eq!(selected_id(editor), Some(4));
        assert!(!editor.state.is_playing);
        focus_step(editor, log, "stop-same-member", "Ctrl+P", AUTHOR)?;

        click(editor, "PlayButton");
        click(editor, "PauseButton");
        choose(editor, REQUEST, true);
        let (resolved, point) = click_child(editor, "PlayButton", "PlayButton::ic");
        replay::record(log, "child-click", json!({"child": "PlayButton::ic", "resolved": resolved, "point": point,
            "action": "Stop", "playing": editor.state.is_playing, "selected_id": selected_id(editor),
            "focus": editor.state.canvas_controls.focus, "focus_panel": format!("{:?}", editor.state.focus_panel)}))?;
        assert!(!editor.state.is_playing);
        assert_eq!(selected_id(editor), Some(4));
        assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some("PlayButton"), "Stop lost toolbar focus");
    } else { click(editor, "PlayButton"); }
    Ok(())
}

fn sleeve_status(editor: &mut Verification, suffix: &str) -> String {
    format!("SkinSwap::Category20::{}::{suffix}", editor.entity("Sleeve").to_bits())
}

fn restart_root_rows(editor: &mut Verification) -> [String; 2] {
    [format!("SkinSwap::Category10::{}::Active", editor.entity("Badge").to_bits()), sleeve_status(editor, "Active")]
}

fn status_lines<'a>(tree: &'a UiTree, id: &str) -> Vec<(&'a str, &'a str, UiRect)> {
    let prefix = format!("{id}::line_");
    tree.iter().filter_map(|(_, node)| {
        if node.name != id && !node.name.starts_with(&prefix) { return None; }
        let WidgetKind::Label { text, .. } = &node.kind else { return None; };
        Some((node.name.as_str(), text.as_str(), node.computed_rect))
    }).collect()
}

fn reveal_status(editor: &mut Verification, ids: &[&str]) {
    let tree = editor.tree();
    let body = rect(&tree, "InspectorBody");
    let first = rect(&tree, ids[0]);
    if ids.iter().flat_map(|id| status_lines(&tree, id)).any(|(_, _, line)| !inside(body, line)) {
        editor.state.insp_scroll = (editor.state.insp_scroll + first.y - body.y - 24.0).max(0.0);
    }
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
    let image = editor.capture(&output.join(format!("{checkpoint}.png")))?;
    replay::record(log, "inspector", json!({"checkpoint": checkpoint, "width": body.width, "focus": editor.state.canvas_controls.focus,
        "selected_id": selected_id(editor), "controls": controls}))?;
    if checkpoint == "restart-f0-root" {
        assert_eq!(selected_id(editor), Some(replay::ROOT));
        let frame = slot([image.width(), image.height()]);
        for (id, (member, part)) in restart_root_rows(editor).into_iter().zip([("Badge", "Green #101"), ("Sleeve", "Cyan #201")]) {
            let prefix = id.strip_suffix("::Active").unwrap();
            assert!(status_lines(&tree, &format!("{prefix}::Queued")).is_empty() && status_lines(&tree, &format!("{prefix}::Result")).is_empty(),
                "{checkpoint}: {member} still shows request state");
            let lines = status_lines(&tree, &id);
            let text = lines.iter().map(|&(_, text, _)| text).collect::<Vec<_>>().join(" ");
            assert_eq!(text, format!("Active Part · {part}"), "{checkpoint}: wrong {member} Active Part");
            for (line, text, r) in lines {
                let visible = inside(body, r) && inside(frame, r);
                let ink = if visible {
                    // Sample the value end of each rendered line, past the shared Active Part caption.
                    (r.y.ceil() as u32..(r.y + r.height).floor() as u32).flat_map(|y|
                        ((r.x + r.width * 0.65).ceil() as u32..(r.x + r.width).floor() as u32).map(move |x| (x, y)))
                        .filter(|&(x, y)| {
                            let [red, green, blue, _] = image.get_pixel(x, y).0;
                            red.min(green).min(blue) > 145 && red.max(green).max(blue) - red.min(green).min(blue) <= 12
                        }).count()
                } else { 0 };
                replay::record(log, "restart-root-visibility", json!({"checkpoint": checkpoint, "member": member, "part": part,
                    "line": line, "text": text, "rect": [r.x, r.y, r.width, r.height], "body": [body.x, body.y, body.width, body.height],
                    "visible": visible, "value_pixels": ink}))?;
                assert!(visible && ink > 0, "{checkpoint}: {member} line {line} is clipped or missing from the rendered frame");
            }
        }
    }
    if checkpoint.starts_with("play-f16-") {
        let member = checkpoint.ends_with("-member");
        assert_eq!(selected_id(editor), Some(if member { 4 } else { replay::ROOT }));
        let id = if member { "SkinSwap::Member::Result".to_owned() } else { sleeve_status(editor, "Result") };
        let lines = status_lines(&tree, &id);
        let text = lines.iter().map(|&(_, text, _)| text).collect::<Vec<_>>().join(" ");
        assert!(text.contains("Rejected · #101 · Part is not in Sleeve #20"), "{checkpoint}: wrong rejection: {text}");
        let frame = slot([image.width(), image.height()]);
        for (line, text, r) in lines {
            let visible = inside(body, r) && inside(frame, r);
            let ink = if visible {
                (r.y.ceil() as u32..(r.y + r.height).floor() as u32).flat_map(|y|
                    (r.x.ceil() as u32..(r.x + r.width).floor() as u32).map(move |x| (x, y)))
                    .filter(|&(x, y)| {
                        let [red, green, blue, _] = image.get_pixel(x, y).0;
                        red > 110 && red.saturating_sub(green.max(blue)) > 35
                    }).count()
            } else { 0 };
            replay::record(log, "rejection-visibility", json!({"checkpoint": checkpoint, "selected_id": selected_id(editor),
                "line": line, "text": text, "rect": [r.x, r.y, r.width, r.height], "visible": visible, "error_pixels": ink}))?;
            assert!(visible && ink > 0, "{checkpoint}: rejection line {line} is clipped or missing from the rendered frame");
        }
    }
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

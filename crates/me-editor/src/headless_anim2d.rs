//! Native offscreen acceptance for the Editor Animation 2D authoring and playback path.
use super::{Verification, VerifyResult, copy_fixture};
use crate::{control_actions::handle_unity_command, controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput,
    state::FocusPanel, timeline_2d_actions as tl, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, TimelinePlayer, anim2d::AnimationClip2D};
use me_asset::{AssetMeta, SpriteAssetIndex, SpriteAtlasCatalog, bake_sprite_atlases};
use me_ecs::Entity;
use me_render::{RenderPipelineAsset, SpriteRenderer, sprite_assets::SpriteReference};
use me_scene::{RectTransform, TransactionLog, UiImage, animation_2d::{AnimationFaultKind2D as Fault, AnimationPlayer2D, AnimationRuntime2D, RuntimeAnimationTarget2D}, transaction::CanvasComponentEdit};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect};
use std::path::Path;
use winit::keyboard::{KeyCode, ModifiersState};

#[path = "headless_anim2d/authoring.rs"]
mod authoring;
#[path = "headless_anim2d/playback.rs"]
mod playback;
#[path = "headless_anim2d/layout_fixes.rs"]
mod layout_fixes;

const PACK: &str = "assets/sprite-canvas-animation";
const LOOP: &str = "assets/sprite-canvas-animation/scenes/Loop.mscene.ron";
const MOTION: &str = "assets/sprite-canvas-animation/Animations/Loop.anim2d.ron";
const SOURCE: &str = "assets/sprite-canvas-animation/Textures/AnimationFrames.png";

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == "--verify-animation-2d-editor") else { return false };
    assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-animation-2d-editor requires --nographics");
    let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-animation-2d-editor requires an output directory");
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("animation-2d-editor-verification".into()).stack_size(8 * 1024 * 1024);
        let job = worker.spawn_scoped(scope, || verify(Path::new(output)).expect("Animation 2D Editor verification"))
            .expect("spawn Animation 2D Editor verification");
        if let Err(panic) = job.join() { std::panic::resume_unwind(panic); }
    });
    true
}

fn verify(output: &Path) -> VerifyResult {
    std::fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    let ui = output.join("ui");
    std::fs::create_dir_all(&ui)?;
    let cwd = std::env::current_dir()?;
    copy_fixture(&cwd.join(PACK), &project.join(PACK))?;
    bake_sprite_atlases(&project, false)?;
    let mut editor = Verification::with_dimensions(&project, [1600, 900])?;
    println!("AN Editor GPU {}", crate::gpu_label(&editor.gpu));
    layout(&mut editor, "scene_view", "timeline", 310.0);
    open(&mut editor, &project.join(LOOP))?;
    verify_authoring(&mut editor, &project, &ui)?;
    authoring::verify(&mut editor, &project, &ui)?;
    verify_preview_play(&mut editor, &project, &output)?;
    verify_faults(&mut editor, &project, &output)?;
    verify_atlas(&mut editor, &project, &output)?;
    verify_animator(&mut editor, &project, &ui)?;
    playback::verify(&mut editor, &project, &output)?;
    verify_legacy(&mut editor, &project)?;
    layout_fixes::verify(&mut editor, &project, &ui, 310.0)?;

    let mut narrow = Verification::with_dimensions(&project, [880, 640])?;
    layout(&mut narrow, "scene_view", "timeline", 200.0);
    open(&mut narrow, &project.join(LOOP))?;
    let tree = narrow.tree();
    let headers = find_named_rect(&tree, "Tl2dRulerHeader").unwrap();
    let transport = find_named_rect(&tree, "Tl2dTransport").unwrap();
    let metadata = find_named_rect(&tree, "Tl2dMetadata").unwrap();
    assert_eq!(headers.width, 144.0);
    assert!(metadata.y >= transport.y + transport.height);
    let bounds = find_named_rect(&tree, "InspectorBody").unwrap();
    assert!((bounds.width - 200.0).abs() < 1.1, "narrow inspector {}", bounds.width);
    let awake = find_named_rect(&tree, "Chk_Anim2dPlayOnAwake").unwrap();
    let label = find_named_rect(&tree, "Chk_Anim2dPlayOnAwake::label").unwrap();
    assert!(label.width >= 96.0 && label.x + label.width <= awake.x && awake.x + awake.width <= bounds.x + bounds.width);
    let slot = find_named_rect(&tree, "Slot_Anim2dBind_1").unwrap();
    let header = find_named_rect(&tree, "Anim2dBindHeader_1").unwrap();
    assert!(slot.y > header.y && slot.x + slot.width <= bounds.x + bounds.width);
    narrow.capture(&ui.join("timeline-inspector-880x640.png"))?;
    open(&mut narrow, &project.join(PACK).join("scenes/Animator.mscene.ron"))?;
    layout(&mut narrow, "animator", "timeline", 200.0);
    select(&mut narrow, "Animation");
    narrow.state.tools.anim_selected = AnimatorSelection::State(0);
    assert!(find_named_rect(&narrow.tree(), "Slot_AnimStateMotion2D").is_some());
    narrow.capture(&ui.join("animator-880x640.png"))?;
    layout_fixes::verify(&mut narrow, &project, &ui, 200.0)?;
    println!("AN-12: 880x640 output, Timeline header 144 px and Inspector {:.0} px with stacked bindings", bounds.width);
    println!("AN Editor verification passed");
    Ok(())
}

pub(super) fn open(editor: &mut Verification, scene: &Path) -> VerifyResult {
    editor.state.open_scene_document(scene, &mut editor.app)?;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    select(editor, "Animation");
    Ok(())
}

pub(super) fn select(editor: &mut Verification, name: &str) {
    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.state.select_by_name(&mut editor.app, name);
}

fn tabs(ids: &[&str]) -> Box<DockNode> {
    Box::new(DockNode::Tabs { tabs: ids.iter().map(|id| DockTab::new(id, id, true)).collect(), active: 0 })
}

fn layout(editor: &mut Verification, view: &str, tray: &str, inspector: f32) {
    let width = editor.dimensions[0] as f32;
    editor.state.dock.maximized = None;
    editor.state.show_activity_bar = false;
    let main = DockNode::Split {
        axis: SplitAxis::Horizontal, ratio: (width - 3.0 - inspector) / (width - 3.0),
        first: Box::new(DockNode::Split {
            axis: SplitAxis::Vertical, ratio: 0.52,
            first: tabs(&[view, if view == "scene_view" { "game_view" } else { "scene_view" }]),
            second: tabs(&[tray, if tray == "timeline" { "project" } else { "timeline" }]),
        }),
        second: tabs(&["inspector"]),
    };
    editor.state.dock.main = if width < 1000.0 {
        let w = width - 103.0;
        let DockNode::Split { axis, first, second, .. } = main else { unreachable!() };
        DockNode::Split { axis: SplitAxis::Horizontal, ratio: 100.0 / (width - 3.0), first: tabs(&["hierarchy"]),
            second: Box::new(DockNode::Split { axis, ratio: (w - 3.0 - inspector) / (w - 3.0), first, second }) }
    } else { main };
}

pub(super) fn cmd(editor: &mut Verification, id: &str) {
    assert!(handle_unity_command(id, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer)), "unhandled {id}");
}

fn press(editor: &mut Verification, code: KeyCode, modifiers: ModifiersState) {
    editor.controls.modifiers = modifiers;
    editor.controls.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
    editor.controls.modifiers = ModifiersState::empty();
    editor.controls.route_key(EditorKeyInput { code: Some(code), pressed: false, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
}

fn click(editor: &mut Verification, id: &str) {
    let rect = find_named_rect(&editor.tree(), id).unwrap_or_else(|| panic!("missing {id}"));
    let position = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(&editor.tree(), position[0], position[1]), id, "blocked {id}");
    editor.click_position(position);
}

fn seek(editor: &mut Verification, tick: u32) {
    let rect = find_named_rect(&editor.tree(), "Timeline2dRuler").unwrap();
    let duration = tl::clip(&editor.state).unwrap().duration_ticks;
    let fraction = (tick as f32 / duration as f32).min(0.99999);
    editor.click_position([rect.x + rect.width * fraction.max(0.0001), rect.y + rect.height * 0.5]);
    assert_eq!(editor.state.anim2d.cursor, tick);
}

fn assert_binding(editor: &Verification, owner: Entity, slot: u32, target: Entity) {
    assert_eq!(tl::slot_target(&editor.app.world, owner, slot), Some(target));
}

fn verify_authoring(editor: &mut Verification, project: &Path, ui: &Path) -> VerifyResult {
    let sprite = editor.entity("Sprite");
    let panel = editor.entity("Panel");
    let owner = editor.entity("Animation");
    editor.state.open_folder(project.join(PACK).join("Animations"));
    layout(editor, "scene_view", "project", 310.0);
    cmd(editor, "ProjCreate_Anim2dClip");
    let new_path = editor.state.selected_asset.clone().unwrap();
    assert!(AssetMeta::sidecar_path(&new_path).is_file());
    assert_eq!(editor.state.rename_asset_path.as_deref(), Some(new_path.as_path()));
    let (new, _) = AnimationClip2D::from_ron(&std::fs::read_to_string(&new_path)?)?;
    assert_eq!((new.ticks_per_second, new.duration_ticks, new.tracks.len()), (60, 60, 0));
    press(editor, KeyCode::Escape, ModifiersState::empty());
    let clip_index = editor.state.project_items().iter().position(|asset| asset.path == new_path).unwrap();
    let id = format!("ProjItem_{clip_index}");
    click(editor, &id);
    click(editor, &id);
    assert!(tl::clip(&editor.state).is_some_and(|c| c.tracks.is_empty()));

    // Open the fixed clip from the same Project dispatch and explicitly pick both stable targets.
    editor.state.open_asset(&project.join(MOTION), &mut editor.app, None);
    layout(editor, "scene_view", "timeline", 310.0);
    for (slot, target) in [(1, sprite), (2, panel)] {
        click(editor, &format!("Slot_Anim2dBind_{slot}"));
        click(editor, &format!("Anim2dBind_{slot}_{}", target.to_bits()));
        assert_binding(editor, owner, slot, target);
    }
    click(editor, "Tl2dTrack_0");
    seek(editor, 14);
    press(editor, KeyCode::KeyK, ModifiersState::empty());
    assert!(find_named_rect(&editor.tree(), "Popover_Tl2dSpriteSlicePicker").is_some());
    editor.capture(&ui.join("slice-picker-1600x900.png"))?;
    click(editor, "Tl2dPickSlice_3");
    assert!(tl::clip(&editor.state).unwrap().tracks[0].kind.key_ticks().windows(2).any(|pair| pair == [14, 15]));
    press(editor, KeyCode::Delete, ModifiersState::empty());
    assert!(!tl::clip(&editor.state).unwrap().tracks[0].kind.key_ticks().contains(&14));
    assert!(editor.app.world.get_entity(owner).is_ok());
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(tl::clip(&editor.state).unwrap().tracks[0].kind.key_ticks().contains(&14));
    click(editor, "Btn_Tl2dSave");
    let guid = crate::canvas_preview::asset_meta(&project.join(MOTION)).unwrap().guid;
    let (reloaded, _) = AnimationClip2D::from_ron(&std::fs::read_to_string(project.join(MOTION))?)?;
    assert!(reloaded.tracks[0].kind.key_ticks().windows(2).any(|pair| pair == [14, 15]));
    select(editor, "Panel");
    press(editor, KeyCode::F2, ModifiersState::empty());
    editor.state.rename_draft = "Panel Renamed".into();
    press(editor, KeyCode::Enter, ModifiersState::empty());
    press(editor, KeyCode::KeyS, ModifiersState::CONTROL);
    open(editor, &project.join(LOOP))?;
    let owner = editor.entity("Animation");
    let panel = editor.entity("Panel Renamed");
    assert_binding(editor, owner, 2, panel);
    assert_eq!(crate::canvas_preview::asset_meta(&project.join(MOTION)).unwrap().guid, guid);
    editor.capture(&ui.join("timeline-inspector-1600x900.png"))?;
    println!("AN-01/02/03/05/06: Project double click, paired sidecar, slot picks, 14/15 save/reopen, Delete and Clip Undo");
    Ok(())
}

fn verify_preview_play(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    open(editor, &project.join(LOOP))?;
    layout(editor, "scene_view", "timeline", 310.0);
    let owner = editor.entity("Animation");
    let panel = editor.entity("Panel Renamed");
    select(editor, "Sprite");
    editor.state.begin_rename_selected(&editor.app);
    editor.state.rename_draft = "Sprite Visible".into();
    editor.state.commit_rename(&mut editor.app);
    select(editor, "Animation");
    seek(editor, 45);
    click(editor, "Tl2dDiamond_2_30");
    seek(editor, 45);
    // Keep a dirty Clip and its selected key while Play replaces the scene world.
    cmd(editor, "Seg_Tl2dWrapMode");
    let key = editor.state.anim2d.selection;
    let preview = editor.state.anim2d.preview.unwrap();
    let undo = editor.app.world.resource::<TransactionLog>().undo_len();
    let author_image = editor.app.world.get::<UiImage>(panel).unwrap().clone();
    let author_rect = *editor.app.world.get::<RectTransform>(panel).unwrap();
    let image = capture_game(editor)?;
    pixel(&image, [100,70], [255,255,0]);
    pixel(&image, [250,45], [0,137,137]);
    assert_eq!(editor.app.world.get::<RectTransform>(panel), Some(&author_rect));
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), undo);
    assert!(editor.state.anim2d.dirty() && editor.state.scene_dirty);
    image.save(output.join("preview-t45.png"))?;

    click(editor, "PlayButton");
    assert_eq!(step_count(editor), 0);
    assert_eq!(editor.app.world.resource::<AnimationRuntime2D>().frame(owner).unwrap().tick, Some(0.0));
    click(editor, "PauseButton");
    let sprite = editor.entity("Sprite Visible");
    for (steps, tick, slice, point, color) in [
        (0, 0, 3, [160, 90], [137, 0, 0]),
        (14, 14, 3, [188, 76], [139, 131, 0]),
        (15, 15, 7, [190, 75], [137, 137, 0]),
        (30, 30, 11, [220, 60], [0, 225, 0]),
        (45, 45, 19, [250, 45], [0, 137, 137]),
        (60, 0, 3, [160, 90], [137, 0, 0]),
        (75, 15, 7, [190, 75], [137, 137, 0]),
    ] {
        while step_count(editor) < steps { cmd(editor, "StepButton"); }
        assert_eq!(step_count(editor), steps);
        assert_eq!(editor.app.world.resource::<AnimationRuntime2D>().frame(owner).unwrap().tick, Some(f64::from(tick)));
        assert_eq!(editor.app.world.get::<SpriteRenderer>(sprite).unwrap().sprite_slice_id, slice);
        assert_eq!(editor.app.world.get::<RectTransform>(panel).unwrap().anchored_position, [2.0 * tick as f32, tick as f32]);
        let frame = capture_game(editor)?;
        pixel(&frame, point, color);
        frame.save(output.join(format!("Loop-f{steps}.png")))?;
        let canvas = editor.app.world.resource::<me_ui_bridge::CanvasRuntime>();
        assert!(canvas.frame().hit_test(point.map(|v| v as f32)).is_some_and(|hit| hit.entity == panel));
        if tick != 0 { assert!(canvas.frame().hit_test([160.0, 90.0]).is_none_or(|hit| hit.entity != panel)); }
        for _ in 0..3 { editor.app.tick_edit_only(); }
        assert_eq!(step_count(editor), steps);
    }
    click(editor, "PlayButton");
    assert!(!editor.state.is_playing);
    let restored = editor.entity("Panel Renamed");
    assert_eq!(editor.app.world.get::<UiImage>(restored).unwrap().color, author_image.color);
    assert_eq!(editor.app.world.get::<RectTransform>(restored), Some(&author_rect));
    let restored_owner = editor.entity("Animation");
    assert_eq!(editor.state.selected, Some(restored_owner));
    assert_eq!(editor.state.anim2d.selection, key);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), undo);
    assert!(editor.state.scene_dirty && editor.state.anim2d.dirty());
    let resumed = editor.state.anim2d.preview.unwrap();
    assert_eq!((resumed.tick, resumed.playing, resumed.guid), (preview.tick, false, preview.guid));
    click(editor, "PlayButton");
    assert_eq!(step_count(editor), 0);
    let owner = editor.entity("Animation");
    assert_eq!(editor.app.world.resource::<AnimationRuntime2D>().frame(owner).unwrap().tick, Some(0.0));
    click(editor, "PlayButton");
    editor.state.focus_panel = FocusPanel::Timeline;
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(!editor.state.anim2d.dirty());
    println!("AN-10/11: preview T45 pixels, F0/14/15/30/45/60/75, Pause/Step, animated layout hit, six Stop restores, repeat F0");
    Ok(())
}

fn verify_faults(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    open(editor, &project.join(LOOP))?;
    layout(editor, "scene_view", "timeline", 310.0);
    seek(editor, 15);
    select(editor, "Panel Renamed");
    press(editor, KeyCode::Delete, ModifiersState::empty());
    editor.tree();
    let player = editor.entity("Animation");
    assert!(matches!(editor.app.world.get::<AnimationPlayer2D>(player).unwrap().bindings().get(&2), Some(RuntimeAnimationTarget2D::Missing(_))));
    assert_eq!(editor.state.anim2d.diagnostics.iter().filter(|diag| diag.key.kind == Fault::TargetMissing).count(), 3);
    let logs = editor.state.console_logs.len();
    editor.tree();
    assert_eq!(editor.state.console_logs.len(), logs);
    pixel(&capture_game(editor)?, [100,70], [0,255,0]);
    press(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    let panel = editor.entity("Panel Renamed");
    select(editor, "Animation");
    assert_binding(editor, player, 2, panel);
    editor.tree();
    assert!(editor.state.anim2d.diagnostics.is_empty());
    pixel(&capture_game(editor)?, [190,75], [137,137,0]);
    crate::canvas_ops::edit_components(&mut editor.state, &mut editor.app, panel, "Remove UiImage", [CanvasComponentEdit::Image(None)]);
    assert!(editor.tree().iter().any(|(_, node)| node.name.starts_with("Btn_Tl2dAddMissingComp_")));
    click(editor, "Btn_Tl2dAddMissingComp_1");
    assert!(editor.app.world.get::<UiImage>(panel).is_some());

    let missing_project = output.join("missing-slice/project");
    copy_fixture(&project.join(PACK), &missing_project.join(PACK))?;
    let source = missing_project.join(SOURCE);
    let mut meta = crate::canvas_preview::asset_meta(&source).unwrap();
    meta.sprite.slices.retain(|slice| slice.id != 7);
    meta.write(&source)?;
    let mut broken = Verification::with_dimensions(&missing_project, [1600, 900])?;
    layout(&mut broken, "scene_view", "timeline", 310.0);
    open(&mut broken, &missing_project.join(LOOP))?;
    seek(&mut broken, 15);
    broken.tree();
    assert_eq!(broken.state.anim2d.diagnostics.iter().filter(|diag| diag.key.kind == Fault::MissingSpriteSlice).count(), 1);
    let image = capture_game(&mut broken)?;
    let magenta = (91..109).flat_map(|x| (62..78).map(move |y| (x, y))).filter(|(x, y)| {
        let [r,g,b,_] = image.get_pixel(*x, *y).0;
        r > 140 && b > 140 && g < 100
    }).count();
    assert!(magenta > 0, "missing slice checkerboard absent");
    image.save(output.join("missing-slice-editor.png"))?;
    broken.capture(&output.join("ui/missing-slice-1600x900.png"))?;
    click(&mut broken, "Tl2dStepKey_0_15");
    click(&mut broken, "Btn_Tl2dFixMissingSlice");
    click(&mut broken, "Tl2dPickSlice_11");
    pixel(&capture_game(&mut broken)?, [100,70], [0,0,255]);
    press(&mut broken, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(broken.state.anim2d.preview.is_some());
    broken.tree();
    assert!(broken.state.anim2d.diagnostics.iter().any(|diag| diag.key.kind == Fault::MissingSpriteSlice));
    println!("AN-07/08: Missing(id), one log per broken track, Undo reconnects T15, + Add UiImage, magenta missing slice ({magenta} px)");
    Ok(())
}

fn verify_atlas(editor: &mut Verification, project: &Path, output: &Path) -> VerifyResult {
    open(editor, &project.join(LOOP))?;
    let guid = crate::canvas_preview::asset_meta(&project.join(SOURCE)).unwrap().guid;
    let reference = SpriteReference { guid: Some(guid), path: SOURCE.into(), slice_id: 7 };
    seek(editor, 15);
    let before = capture_game(editor)?;
    let record = |editor: &Verification| {
        let source = SpriteAssetIndex::scan(project).unwrap();
        let catalog = SpriteAtlasCatalog::open(project, &source).unwrap();
        let actual = editor.compositor.resolved_sprite(&reference).expect("Game actually resolved slice #7");
        let (generation, region) = catalog.lookup(actual.key).expect("slice #7 in published atlas");
        let page = &generation.pages[region.page_index as usize];
        assert_eq!(actual.texture.rect_px, region.content_rect_px, "Game source rect must come from published page");
        assert_eq!(actual.texture.texture_size, [page.width, page.height]);
        (generation.content_key.clone(), region.content_rect_px)
    };
    let prior = record(editor);
    let authored = [std::fs::read(project.join(LOOP))?, std::fs::read(project.join(MOTION))?];
    let atlas = project.join(PACK).join("Animation.spriteatlas.ron");
    let original = std::fs::read_to_string(&atlas)?;
    let changed = original.replace("padding_px: 2", "padding_px: 8");
    assert_ne!(original, changed);
    std::fs::write(atlas, changed)?;
    bake_sprite_atlases(project, false)?;
    editor.state.refresh_assets();
    let after = capture_game(editor)?;
    let next = record(editor);
    assert_ne!(prior.0, next.0);
    assert_ne!(prior.1, next.1);
    assert_eq!(before.as_raw(), after.as_raw(), "repack changed Game pixels");
    assert_eq!(authored, [std::fs::read(project.join(LOOP))?, std::fs::read(project.join(MOTION))?]);
    after.save(output.join("atlas-repacked-t15.png"))?;
    println!("AN-06: actual atlas rect {:?} → {:?}, equal Game pixels and author files", prior.1, next.1);
    Ok(())
}

fn verify_animator(editor: &mut Verification, project: &Path, ui: &Path) -> VerifyResult {
    open(editor, &project.join(PACK).join("scenes/Animator.mscene.ron"))?;
    layout(editor, "animator", "timeline", 310.0);
    let owner = editor.entity("Animation");
    click(editor, "AnimState_0");
    assert!(find_named_rect(&editor.tree(), "Slot_AnimStateMotion2D").is_some());
    editor.capture(&ui.join("animator-motion-1600x900.png"))?;
    authoring::verify_controller_asset(editor, project)?;
    cmd(editor, "AnimTrans_0");
    assert!(editor.tree().iter().any(|(_, node)| node.name == "AnimSel::instant"));
    editor.capture(&ui.join("animator-instant-cut-1600x900.png"))?;
    cmd(editor, "PlayButton");
    for _ in 0..29 { cmd(editor, "StepButton"); }
    assert_eq!(editor.app.world.resource::<AnimationRuntime2D>().frame(owner).unwrap().state.as_deref(), Some("Idle"));
    capture_game(editor)?.save(ui.parent().unwrap().join("Animator-f29.png"))?;
    cmd(editor, "StepButton");
    let frame = editor.app.world.resource::<AnimationRuntime2D>().frame(owner).unwrap();
    assert_eq!((frame.state.as_deref(), frame.tick), (Some("Alert"), Some(0.0)));
    let panel = editor.entity("Panel");
    assert_eq!(editor.app.world.get::<UiImage>(panel).unwrap().color, [1.0; 4]);
    assert_eq!(editor.app.world.get::<RectTransform>(panel).unwrap().anchored_position, [0.0; 2]);
    capture_game(editor)?.save(ui.parent().unwrap().join("Animator-f30.png"))?;
    cmd(editor, "StopButton");
    println!("AN-09: Motion slot, Instant Cut, F29 Idle → F30 Alert tick 0, Slot 2 returns baseline");
    Ok(())
}

fn verify_legacy(editor: &mut Verification, project: &Path) -> VerifyResult {
    open(editor, &project.join(LOOP))?;
    editor.state.open_asset(&project.join(PACK).join("Legacy/Frozen.timeline.ron"), &mut editor.app, None);
    let owner = editor.entity("Animation");
    let timeline = editor.app.world.get::<TimelinePlayer>(owner).unwrap();
    assert_eq!(timeline.evaluate_translation_at(1.0).unwrap().to_array(), [1.0,2.0,3.0]);
    assert_eq!(timeline.evaluate_scale_at(1.0).unwrap().to_array(), [2.0; 3]);
    let rotation = timeline.evaluate_rotation_at(1.0).unwrap();
    assert!(((rotation * me_base::Vec3::Z) - me_base::Vec3::X).length() < 1.0e-5);
    editor.state.open_asset(&project.join(PACK).join("Legacy/HeroLocomotion.controller.ron"), &mut editor.app, None);
    let mut controller = editor.app.world.get::<AnimatorController>(owner).unwrap().clone();
    controller.set_float("Speed", 0.2);
    assert_eq!(controller.evaluate_transitions().unwrap().0, "Walk");
    controller.fire_trigger("Jump");
    assert_eq!(controller.evaluate_transitions().unwrap().0, "Jump");
    assert!(controller.parameters.iter().any(|p| p.name == "Jump" && p.value == me_anim::AnimatorParamValue::Trigger(false)));
    cmd(editor, "PlayButton");
    cmd(editor, "StepButton");
    cmd(editor, "StopButton");
    let owner = editor.entity("Animation");
    assert!(editor.app.world.get::<TimelinePlayer>(owner).is_some());
    assert!(editor.app.world.get::<AnimatorController>(owner).is_some());
    println!("AN-01 legacy: Position/Rotation/Scale, Animator condition and consumed trigger, Play/Stop");
    Ok(())
}

fn step_count(editor: &Verification) -> u64 { editor.app.world.resource::<AnimationRuntime2D>().steps() }

pub(super) fn capture_game(editor: &mut Verification) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    editor.compositor.capture_game(&mut editor.app, &mut editor.state, UiRect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 })
}

fn pixel(image: &image::RgbaImage, [x, y]: [u32; 2], expected: [u8; 3]) {
    let actual = image.get_pixel(x,y).0;
    assert!(expected.into_iter().zip(actual).all(|(want, got)| want.abs_diff(got) <= 1), "pixel ({x},{y}): {actual:?}, expected {expected:?}");
}

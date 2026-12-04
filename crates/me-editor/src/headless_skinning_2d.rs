//! Offscreen Sprite Skin 2D verification through the native Editor controls and compositor.

use super::{Verification, VerifyResult, copy_fixture};
use crate::{controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput, state::{FocusPanel, GameAspect}, timeline_2d_actions as tl};
use me_render::{RenderPipelineAsset, SpriteSkinPose2D};
use me_scene::{TransactionLog, animation_2d::{AnimationFaultKind2D, AnimationRuntime2D}};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree, paint::{PaintOutput, ViewportSlotRect}};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

#[path = "headless_skinning_2d/authoring.rs"]
mod authoring;
#[path = "headless_skinning_2d/part_swap.rs"]
mod part_swap;
#[path = "headless_skinning_2d/weight_brush.rs"]
mod weight_brush;

const PACK: &str = "assets/sprite-skinning-2d";
const RIG: &str = "Rigs/TwoJointArm.spriterig.ron";
const CLIP: &str = "Animations/ArmBend.anim2d.ron";
const ARM: &str = "TwoJointArm";
const OWNER: &str = "Animation";
const SIZE: [u32; 2] = [320, 180];

pub(super) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| matches!(arg.as_str(), "--verify-sprite-skinning-2d" | "--verify-sprite-skin-weight-brush" | "--verify-sprite-part-swap-inspector")) else { return false };
    let command = &args[index];
    let swap = command == "--verify-sprite-part-swap-inspector";
    let capture = args.iter().any(|arg| arg == "--capture-inspector");
    let verify = if command == "--verify-sprite-skin-weight-brush" { weight_brush::verify } else { verify };
    let run = || -> VerifyResult {
        if !args.iter().any(|arg| arg == "--nographics") { return Err(format!("{command} requires --nographics").into()); }
        let out = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("missing Sprite Skin 2D verification output directory")?.clone();
        std::thread::Builder::new().name(command.trim_start_matches('-').into()).stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let out = Path::new(&out);
                if swap { part_swap::verify(out, capture) } else { verify(out) }.map_err(|error| error.to_string())
            })?.join().map_err(|_| "Sprite Skin 2D verification panicked")??;
        Ok(())
    };
    if let Err(error) = run() {
        eprintln!("Sprite Skin 2D verification: {error}");
        std::process::exit(1);
    }
    true
}

fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    copy_fixture(&std::env::current_dir()?.join(PACK), &project.join(PACK))?;
    me_asset::bake_sprite_atlases(&project, false)?;
    let mut editor = Verification::with_dimensions(&project, [1600, 900])?;
    layout(&mut editor, 340.0, true, "timeline");
    open(&mut editor, &project, "Bend")?;
    let info = editor.gpu.adapter.get_info();
    let adapter = json!({"name": info.name, "backend": format!("{:?}", info.backend), "vendor": info.vendor, "device": info.device});

    let mut samples = serde_json::Map::new();
    select(&mut editor, ARM);
    reveal(&mut editor, "Chk_Skin2dShowWire");
    click(&mut editor, "Chk_Skin2dShowWire");
    select(&mut editor, OWNER);
    let clean = !editor.state.scene_dirty;
    let undo = undo_len(&editor);
    for tick in [0, 15, 30] {
        seek(&mut editor, tick);
        samples.insert(format!("edit-f{tick}"), vertices(&mut editor)?);
        let arm = editor.entity(ARM);
        assert!(editor.app.world.get::<SpriteSkinPose2D>(arm).is_none());
    }
    assert!(clean && !editor.state.scene_dirty && undo_len(&editor) == undo);
    pass("SK-05", "Edit scrub generated three production vertex samples with zero author changes");

    seek(&mut editor, 15);
    click(&mut editor, "scene_view::bone_joint_2");
    let pose = game(&mut editor, SIZE)?;
    assert_overlay(&editor.tree());
    editor.state.show_gizmos = false;
    assert_eq!(game(&mut editor, SIZE)?, pose);
    editor.state.show_gizmos = true;
    editor.capture(&output.join("ui-02-scene-bones-and-timeline-f15-1600x900.png"))?;
    pass("SK-03", "Scene guides are hit-testable and Game RGBA is identical with guides on or off");

    let mut compact = Verification::with_gpu(&project, [1024, 720], editor.gpu.clone());
    layout(&mut compact, 300.0, true, "timeline");
    authoring::persistence(&mut editor, &project)?;
    authoring::stop(&mut compact, &project, &output, &mut samples)?;
    let geometry = output.join("geometry.json");
    write_geometry(&geometry, &adapter, &samples)?;
    faults(&mut compact, &project, &output, &mut samples)?;
    write_geometry(&geometry, &adapter, &samples)?;
    open(&mut compact, &project, "PixelPerfect")?;
    seek(&mut compact, 30);
    for size in [[1280, 720], [1025, 769]] {
        game(&mut compact, size)?.save(output.join(format!("PixelPerfect-{}x{}-f30.png", size[0], size[1])))?;
    }
    game(&mut compact, SIZE)?.save(output.join("PixelPerfect-320x180-f30.png"))?;

    let mut narrow = Verification::with_gpu(&project, [880, 640], editor.gpu.clone());
    authoring::narrow(&mut narrow, &project, &output)?;
    open(&mut editor, &project, "Bend")?;
    authoring::rig(&mut editor, &project, &output)?;
    Ok(())
}

fn write_geometry(path: &Path, adapter: &Value, samples: &serde_json::Map<String, Value>) -> VerifyResult {
    fs::write(path, serde_json::to_vec_pretty(&json!({"adapter": adapter, "samples": samples}))?)?;
    Ok(())
}

fn pass(id: &str, detail: &str) { println!("SpriteSkin2D {id} PASS {detail}"); }

fn open(editor: &mut Verification, project: &Path, scene: &str) -> VerifyResult {
    editor.state.open_scene_document(&project.join(PACK).join(format!("scenes/{scene}.mscene.ron")), &mut editor.app)?;
    editor.state.game_aspect = GameAspect::Free;
    editor.state.show_gizmos = true;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    select(editor, OWNER);
    Ok(())
}

pub(super) fn select(editor: &mut Verification, name: &str) {
    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.state.select_by_name(&mut editor.app, name);
    editor.state.insp_scroll = 0.0;
    editor.tree();
}

fn tabs(ids: &[&str]) -> Box<DockNode> {
    Box::new(DockNode::Tabs { tabs: ids.iter().map(|id| DockTab::new(id, id, true)).collect(), active: 0 })
}

fn split(axis: SplitAxis, ratio: f32, first: Box<DockNode>, second: Box<DockNode>) -> Box<DockNode> {
    Box::new(DockNode::Split { axis, ratio, first, second })
}

pub(super) fn layout(editor: &mut Verification, inspector: f32, side_by_side: bool, tray: &str) {
    let divider = crate::dock_host::DOCK_SPLIT_PX;
    let width = editor.dimensions[0] as f32 - divider;
    let hierarchy_ratio = (100.0 / width).clamp(0.10, 0.90);
    let hierarchy_width = (width * hierarchy_ratio).floor().max(80.0);
    let views = if side_by_side { split(SplitAxis::Horizontal, 0.5, tabs(&["scene_view"]), tabs(&["game_view"])) }
        else { tabs(&["scene_view", "game_view"]) };
    let work = split(SplitAxis::Vertical, 0.53, views, tabs(&[tray, if tray == "project" { "timeline" } else { "project" }]));
    let rest = width - hierarchy_width - divider;
    let center = split(SplitAxis::Horizontal, (rest - inspector) / rest, work, tabs(&["inspector"]));
    editor.state.dock.main = *split(SplitAxis::Horizontal, hierarchy_ratio, tabs(&["hierarchy"]), center);
    editor.state.dock.maximized = None;
    editor.state.show_activity_bar = false;
}

pub(super) fn rect(tree: &UiTree, id: &str) -> UiRect { find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }

pub(super) fn click(editor: &mut Verification, id: &str) {
    let tree = editor.tree();
    let r = rect(&tree, id);
    let p = [r.x + r.width * 0.5, r.y + r.height * 0.5];
    assert_eq!(hover_name(&tree, p[0], p[1]), id, "blocked {id}");
    editor.click_position(p);
}

pub(super) fn key(editor: &mut Verification, code: KeyCode, modifiers: ModifiersState) {
    editor.controls.modifiers = modifiers;
    for pressed in [true, false] {
        editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
            &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    }
    editor.controls.modifiers = ModifiersState::empty();
    editor.app.tick_edit_only();
}

pub(super) fn reveal(editor: &mut Verification, id: &str) {
    let tree = editor.tree();
    let bounds = rect(&tree, "InspectorBody");
    let field = rect(&tree, id);
    if field.y < bounds.y || field.y + field.height > bounds.y + bounds.height {
        editor.state.insp_scroll = (editor.state.insp_scroll + field.y - bounds.y - 24.0).max(0.0);
    }
}

fn field(editor: &mut Verification, id: &str, value: &str) {
    click(editor, id);
    key(editor, KeyCode::KeyA, ModifiersState::CONTROL);
    editor.controls.handle_ime_commit(value, &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
}

pub(super) fn seek(editor: &mut Verification, tick: u32) {
    let ruler = rect(&editor.tree(), "Timeline2dRuler");
    editor.click_position([ruler.x + (ruler.width * tick as f32 / 60.0).max(1.0), ruler.y + ruler.height * 0.5]);
    assert_eq!(editor.state.anim2d.cursor, tick);
}

pub(super) fn undo_len(editor: &Verification) -> usize { editor.app.world.resource::<TransactionLog>().undo_len() }

pub(super) fn slot(size: [u32; 2]) -> UiRect { UiRect { x: 0.0, y: 0.0, width: size[0] as f32, height: size[1] as f32 } }

pub(super) fn game(editor: &mut Verification, size: [u32; 2]) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot(size))
}

fn vertices(editor: &mut Verification) -> Result<Value, Box<dyn std::error::Error>> {
    let mut paint = PaintOutput::default();
    paint.viewports.push(ViewportSlotRect { view_id: 2, rect: slot(SIZE) });
    let (_, _, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let (scene, _, _) = game.ok_or("Game viewport unavailable")?;
    // Edit preview uses a separate world. Identify the submitted sprite by its stable source slice.
    let arm = scene.sprites.iter().find(|sprite| sprite.sprite_slice_id == 5 && sprite.sprite_path.ends_with("Sprites/TwoJointArm.png")).ok_or("extracted arm unavailable")?;
    let geometry = editor.compositor.scene_renderer.evaluate_sprite_skin(&scene, arm.entity).ok_or("missing production Sprite skin geometry")?;
    Ok(json!(geometry.vertices.iter().map(|vertex| vertex.world_position.to_array()).collect::<Vec<_>>()))
}

fn assert_overlay(tree: &UiTree) {
    for id in ["scene_view::skin_bone", "scene_view::skin_direction", "scene_view::skin_wire"] {
        assert!(tree.iter().any(|(_, node)| node.name == id && node.style.corner_radius == 0.0), "missing guide {id}");
    }
    assert!(tree.iter().any(|(_, node)| node.name == "scene_view::skin_bone" && node.style.fill_color == crate::theme_ext::hex(0xFF8E26)));
    let joint = rect(tree, "scene_view::bone_joint_2");
    assert_eq!(hover_name(tree, joint.x + joint.width * 0.5, joint.y + joint.height * 0.5), "scene_view::bone_joint_2");
    for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("scene_view::skin_") || node.name.starts_with("scene_view::bone_")) {
        let mut parent = node.parent;
        while let Some(id) = parent {
            let ancestor = tree.get(id).unwrap();
            assert_ne!(ancestor.name, "game_view");
            parent = ancestor.parent;
        }
    }
}

fn faults(editor: &mut Verification, project: &Path, output: &Path, samples: &mut serde_json::Map<String, Value>) -> VerifyResult {
    open(editor, project, "InvalidWeights")?;
    seek(editor, 30);
    select(editor, ARM);
    let frame = game(editor, SIZE)?;
    assert_eq!(frame.get_pixel(192, 95).0, [0, 255, 255, 255]);
    assert_eq!(frame.get_pixel(180, 76).0, [0, 0, 0, 255]);
    frame.save(output.join("InvalidWeights-fallback.png"))?;
    let tree = editor.tree();
    assert!(tree.iter().any(|(_, node)| node.name == "Btn_Skin2dRepairRig"));
    assert_eq!(editor.state.console_logs.iter().filter(|log| log.message.contains("Sprite Skin 2D InvalidWeights")).count(), 1);
    reveal(editor, "Btn_Skin2dRepairRig");
    let evidence = output.join("ui-03-editor-static-fallback-and-unknown-track-1024x720.png");
    let invalid = editor.capture(&evidence)?;
    pass("SK-09", "InvalidWeights emitted once and Game rendered the static horizontal quad");

    open(editor, project, "BrokenTrack")?;
    seek(editor, 30);
    let tree = editor.tree();
    assert!(tree.iter().any(|(_, node)| node.name == "Btn_Tl2dRebindJoint_1_999"));
    assert!(editor.state.anim2d.diagnostics.iter().any(|diag| diag.key.kind == AnimationFaultKind2D::UnknownJointTrack));
    assert_eq!(editor.state.console_logs.iter().filter(|log| log.message.contains("UnknownJointTrack") && log.message.contains("999")).count(), 1);
    samples.insert("broken-f30".into(), vertices(editor)?);
    game(editor, SIZE)?.save(output.join("BrokenTrack-f30.png"))?;
    // The two fault scenes are mutually exclusive. Preserve the static Game and Inspector above the live broken Timeline.
    let timeline = rect(&tree, "Timeline2dRuler");
    let split_y = (timeline.y - 47.0).max(0.0) as u32;
    let mut broken = editor.capture(&evidence)?;
    image::imageops::replace(&mut broken, &image::imageops::crop_imm(&invalid, 0, 0, 1024, split_y).to_image(), 0, 0);
    broken.save(&evidence)?;
    click(editor, "Btn_Tl2dRemoveBone_1_999");
    assert!(!tl::clip(&editor.state).unwrap().tracks.iter().any(|track| track.kind.property() == me_anim::TrackProperty2D::BonePose2D(999)));
    pass("SK-10", "UnknownJointTrack #999 emitted once and the active tracks produced F30");
    Ok(())
}

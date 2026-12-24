//! Canvas Image Fill acceptance through the native Editor host.

mod authoring;
mod layout;
mod playback;
mod recovery;

use super::{Verification, VerifyResult, copy_fixture};
use crate::{game_input::GameViewportMetrics, state::{EditorLayout, FocusPanel, GameAspect}};
use me_ecs::Entity;
use me_scene::{TransactionLog, UiImage};
use me_ui::{UiNode, UiRect, UiTree, WidgetKind};
use std::{fs, path::{Path, PathBuf}};

const PACK: &str = "assets/canvas-image-fill";
const SCENE: &str = "assets/canvas-image-fill/scenes/canvas_image_fill_matrix.mscene.ron";
const GAUGE: &str = "assets/canvas-image-fill/textures/quad_gauge.png";
const EVENTS: &str = "assets/canvas-image-fill/repros/fill_click_events.ron";
const FULL: &str = "P04_Rad360_100_CW";
const HALF: &str = "P03_Rad360_050_CW";
const ZERO: &str = "Btn_ZeroFill_Cooldown";
const SIZE: [u32; 2] = [1280, 720];

pub(super) fn run(args: &[String], index: usize) -> bool {
    assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-image-fill requires --nographics");
    let path_after = |index: usize| args.get(index + 1).filter(|arg| !arg.starts_with("--")).map(PathBuf::from);
    let output = path_after(index).expect("--verify-canvas-image-fill requires an output directory");
    let project = args.iter().position(|arg| arg == "--project").map(|index| path_after(index).expect("--project requires a directory"));
    let capture_only = args.iter().any(|arg| arg == "--canvas-image-fill-capture-only");
    let job = std::thread::Builder::new().name("canvas-image-fill-verification".into()).stack_size(8 * 1024 * 1024)
        .spawn(move || verify(&output, project.as_deref(), capture_only).expect("Canvas Image Fill Editor verification"))
        .expect("spawn Canvas Image Fill verification");
    if let Err(panic) = job.join() { std::panic::resume_unwind(panic); }
    true
}

fn verify(output: &Path, project: Option<&Path>, capture_only: bool) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let staged = output.join("project");
    let project = if let Some(project) = project { project.canonicalize()? } else {
        copy_fixture(Path::new(PACK), &staged.join(PACK))?;
        staged.canonicalize()?
    };
    let mut editor = Verification::new(&project)?;
    editor.state.apply_layout(EditorLayout::TwoByThree);
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.state.game_aspect = GameAspect::Free;
    open(&mut editor, Path::new(SCENE))?;
    capture(&mut editor)?.save(output.join("s0-editor.png"))?;
    if capture_only { return Ok(()); }

    if project != staged {
        // Keep every editable path private even when the caller supplies a source project.
        fs::create_dir(&staged)?;
        copy_fixture(&project.join(PACK), &staged.join(PACK))?;
        let staged = staged.canonicalize()?;
        editor.state.project_root = staged.clone();
        editor.state.open_project_assets_dir(staged.join("assets"));
        open(&mut editor, Path::new(SCENE))?;
    }
    authoring::verify(&mut editor, &output)?;
    open(&mut editor, Path::new(SCENE))?;
    playback::geometry_and_clicks(&mut editor)?;
    recovery::missing(&mut editor, &output)?;
    playback::play_restore(&mut editor)?;
    println!("CIFU-11 Linked-instance overrides are verified separately by --verify-prefab-overrides <output_dir>");
    println!("CIFU-04 PENDING native mouse Shift feel and Alt+Tab belong to independent desktop verification");
    Ok(())
}

fn open(editor: &mut Verification, path: &Path) -> VerifyResult {
    editor.state.open_scene_document(path, &mut editor.app)?;
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    editor.state.game_aspect = GameAspect::Free;
    editor.app.tick_edit_only();
    editor.state.sync_game_slot(&mut editor.app, slot());
    Ok(())
}

fn capture(editor: &mut Verification) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot())?;
    assert_eq!([image.width(), image.height()], SIZE, "Game capture dimensions");
    Ok(image)
}

fn slot() -> UiRect { UiRect { x: 0.0, y: 0.0, width: SIZE[0] as f32, height: SIZE[1] as f32 } }

fn select(editor: &mut Verification, name: &str) -> Entity {
    let entity = editor.entity(name);
    editor.state.select_entity(Some(entity), &editor.app);
    editor.state.focus_panel = FocusPanel::Inspector;
    editor.state.insp_scroll = 0.0;
    entity
}

fn image(editor: &Verification, entity: Entity) -> &UiImage { editor.app.world.get(entity).expect("fixture UiImage") }

fn history(editor: &Verification) -> [usize; 2] {
    let log = editor.app.world.resource::<TransactionLog>();
    [log.undo_len(), log.redo_len()]
}

fn node<'a>(tree: &'a UiTree, id: &str) -> &'a UiNode {
    tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).unwrap_or_else(|| panic!("missing Editor node {id}"))
}

fn label<'a>(tree: &'a UiTree, id: &str) -> &'a str {
    match &node(tree, id).kind { WidgetKind::Label { text, .. } => text, _ => panic!("{id} is not a label") }
}

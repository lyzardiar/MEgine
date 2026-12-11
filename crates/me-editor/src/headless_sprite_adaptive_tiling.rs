//! Offscreen Sprite adaptive tiling authoring and submitted geometry replay.

mod author;
mod fixture;
mod game;

use crate::headless_lighting_2d::Editor;
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::{RenderPipelineAsset, SpriteRenderer};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::Path};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const WIDE: [u32; 2] = [1600, 900];
const NARROW: [u32; 2] = [880, 640];
const PANEL: &str = "World Panel";
const MAIN: &str = "assets/Main.mscene.ron";

pub(crate) fn run_if_requested(args: &[String]) -> bool {
    let Some(index) = args.iter().position(|arg| arg == "--verify-sprite-adaptive-tiling") else { return false; };
    let result: Result = (|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-sprite-adaptive-tiling requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
            .ok_or("expected --verify-sprite-adaptive-tiling <new output directory>")?;
        let output = std::path::absolute(output)?;
        std::thread::Builder::new().name("sprite-adaptive-tiling".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Sprite adaptive tiling replay thread panicked")??;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("Sprite adaptive tiling verification failed: {error}");
        std::process::exit(1);
    }
    true
}

fn verify(output: &Path) -> Result {
    fs::create_dir_all(output.parent().ok_or("output directory has no parent")?)?;
    fs::create_dir(output)?;
    let project = output.join("project");
    fixture::write(&project)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() })?;
    let adapter = crate::gpu_label(&gpu);
    let mut editor = Editor::new(&project, gpu);
    let mut checks = Vec::new();
    let mut check = |id, result: Result<Value>| {
        checks.push(match result {
            Ok(detail) => json!({"id": id, "passed": true, "detail": detail}),
            Err(error) => json!({"id": id, "passed": false, "error": error.to_string()}),
        });
    };
    check("SAT-U01", author::visibility(&mut editor));
    check("SAT-U02", author::text_values(&mut editor));
    check("SAT-U03", author::keyboard(&mut editor, output));
    check("SAT-U04", author::drag(&mut editor, output));
    check("SAT-U05", game::thresholds_and_atlas(&mut editor, output));
    check("SAT-U06", game::diagnostics(&mut editor, output));
    check("SAT-U07", author::archives(&mut editor, output));
    let failed = checks.iter().filter(|check| check["passed"] == false).count();
    let passed = checks.len() - failed;
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&json!({"adapter": adapter, "passed": passed, "failed": failed, "checks": checks}))?)?;
    println!("Sprite adaptive tiling Editor: {passed} passed, {failed} failed ({adapter})");
    require(failed == 0, format!("{failed} scenarios failed. See {}", output.join("summary.json").display()))
}

fn open(editor: &mut Editor, path: &Path) -> Result<Entity> {
    editor.state.close_frame_debugger(None);
    editor.state.close_menus();
    editor.state.selected_asset = None;
    editor.state.open_scene_document(path, &mut editor.app)?;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    editor.select(PANEL)
}

fn reset(editor: &mut Editor) -> Result<Entity> {
    editor.layout(WIDE, 360.0);
    let path = editor.state.project_root.join(MAIN);
    open(editor, &path)
}

fn require(ok: bool, message: impl Into<String>) -> Result {
    if ok { Ok(()) } else { Err(message.into().into()) }
}

fn sprite(editor: &Editor, entity: Entity) -> Result<&SpriteRenderer> {
    editor.app.world.get(entity).ok_or_else(|| "World Panel lost SpriteRenderer".into())
}

fn control<'a>(tree: &'a UiTree, id: &str) -> Option<&'a me_ui::UiNode> {
    tree.iter().find_map(|(_, node)| (node.name == id).then_some(node))
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    control(tree, id).map(|node| node.computed_rect).ok_or_else(|| format!("missing control {id}").into())
}

fn text(tree: &UiTree, id: &str) -> Result<String> {
    match &control(tree, id).ok_or_else(|| format!("missing control {id}"))?.kind {
        WidgetKind::Label { text, .. } => Ok(text.clone()),
        WidgetKind::TextInput { value, .. } => Ok(value.clone()),
        kind => Err(format!("{id} has an unexpected widget kind {kind:?}").into()),
    }
}

fn rect_values(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

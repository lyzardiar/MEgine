//! Replays the joint UE through the Editor's document, pointer, keyboard and Play controls.

mod archive;
mod authoring;
mod runtime;

use super::{Verification, VerifyResult, copy_fixture};
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::game_input::GameViewportMetrics;
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, GameAspect};
use me_ecs::Entity;
use me_scene::TransactionLog;
use me_ui::{UiRect, UiTree};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::{event::MouseScrollDelta, keyboard::{KeyCode, ModifiersState}};

const PACK: &str = "assets/physics-2d-joints";
const MAIN: &str = "assets/physics-2d-joints/scenes/Main.mscene.ron";
const BROKEN: &str = "assets/physics-2d-joints/scenes/BrokenRef.mscene.ron";
const LEGACY: &str = "assets/physics-2d-mvp/scenes/Main.mscene.ron";
const WIDE: [u32; 2] = [1600, 900];

pub(super) fn run(args: &[String], index: usize) -> bool {
    let result = (|| -> VerifyResult {
        if !args.iter().any(|arg| arg == "--nographics") { return Err("--verify-physics-2d-joints requires --nographics".into()); }
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("--verify-physics-2d-joints requires an output directory")?.to_owned();
        let job = std::thread::Builder::new().name("physics-joints-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output)).map_err(|err| err.to_string()))?;
        job.join().map_err(|_| "joint verification worker panicked")??;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("Physics 2D joints: {error}");
        std::process::exit(1);
    }
    true
}

fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    fs::create_dir(&project)?;
    copy_fixture(Path::new(PACK), &project.join(PACK))?;
    let legacy_pack = Path::new("assets/physics-2d-mvp");
    copy_fixture(legacy_pack, &project.join(legacy_pack))?;
    let mut editor = Verification::with_dimensions(&project, WIDE)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    editor.state.game_aspect = GameAspect::Free;
    editor.state.apply_layout(EditorLayout::TwoByThree);
    let adapter = editor.gpu.adapter.get_info();
    let mut report = Report { path: &output, rows: Vec::new() };
    let cases: [(&str, fn(&mut Verification) -> VerifyResult); 11] = [
        ("JU-01", authoring::isolation), ("JU-02", authoring::create), ("JU-03", authoring::pick),
        ("JU-04", authoring::mirror), ("JU-05", authoring::anchors), ("JU-06", authoring::angles),
        ("JU-07", authoring::cancel_undo), ("JU-08", authoring::recover), ("JU-09", runtime::release),
        ("JU-10", authoring::narrow), ("JU-11", runtime::snapshot),
    ];
    for (id, check) in cases {
        let native = match id {
            "JU-06" => Some("continuous physical Shift-drag on a native Windows desktop"),
            "JU-07" => Some("native Alt+Tab window focus loss"),
            _ => None,
        };
        report.case(id, native, None, || {
            editor.state.inspector_locked = false;
            editor.state.locked_entity = None;
            editor.state.apply_layout(EditorLayout::TwoByThree);
            open(&mut editor, if id == "JU-08" { BROKEN } else { MAIN })?;
            check(&mut editor)
        })?;
    }
    let capture = checked(|| runtime::capture_cases(&mut editor, &output));
    report.case("JU-12", None, Some("same-resolution Player comparison"), || {
        let archive = checked(|| archive::verify(&mut editor, &output));
        match (capture, archive) {
            (Ok(()), Ok(())) => Ok(()),
            (a, b) => Err(format!("Game capture: {} | archive: {}", summary(a), summary(b)).into()),
        }
    })?;
    write_json(&output.join("editor-platform.json"), &json!({ "adapter": adapter.name, "backend": format!("{:?}", adapter.backend) }))?;
    if report.rows.iter().any(|row| row["status"] == "fail") { return Err("one or more JU assertions failed; see editor-ju.json".into()); }
    Ok(())
}

fn summary(result: VerifyResult) -> String { result.err().map_or_else(|| "passed".to_owned(), |err| err.to_string()) }

fn checked(check: impl FnOnce() -> VerifyResult) -> VerifyResult {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(check)) {
        Ok(result) => result,
        Err(error) => Err(error.downcast_ref::<String>().map(String::as_str)
            .or_else(|| error.downcast_ref::<&str>().copied()).unwrap_or("assertion panicked").to_owned().into()),
    }
}

struct Report<'a> { path: &'a Path, rows: Vec<Value> }

impl Report<'_> {
    fn case(&mut self, id: &str, native: Option<&str>, cross_host: Option<&str>, check: impl FnOnce() -> VerifyResult) -> VerifyResult {
        let error = checked(check).err().map(|err| err.to_string().lines().next().unwrap_or_default().to_owned());
        let status = if error.is_some() { "fail" } else { "pass" };
        println!("{id} {status}{}", error.as_ref().map_or(String::new(), |err| format!(" {err}")));
        self.rows.push(json!({ "id": id, "status": status, "scope": "Editor background",
            "error": error, "native_pending": native, "cross_host_pending": cross_host }));
        write_json(&self.path.join("editor-ju.json"), &self.rows)
    }
}

fn write_json(path: &Path, data: &impl serde::Serialize) -> VerifyResult {
    fs::write(path, serde_json::to_vec_pretty(data)?)?;
    Ok(())
}

fn open(editor: &mut Verification, path: &str) -> VerifyResult {
    editor.state.open_scene_document(Path::new(path), &mut editor.app)?;
    assert!(editor.state.scene_is_2d, "expected an orthographic authoring scene");
    Ok(())
}

fn select(editor: &mut Verification, name: &str) -> Entity {
    let target = editor.entity(name);
    editor.state.select_entity(Some(target), &editor.app);
    target
}

fn key(editor: &mut Verification, code: KeyCode, modifiers: ModifiersState) {
    editor.controls.modifiers = modifiers;
    for pressed in [true, false] {
        editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
            &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    }
    editor.controls.modifiers = ModifiersState::empty();
    editor.app.tick_edit_only();
}

fn undo(editor: &mut Verification) { key(editor, KeyCode::KeyZ, ModifiersState::CONTROL); }
fn redo(editor: &mut Verification) { key(editor, KeyCode::KeyY, ModifiersState::CONTROL); }
fn history(editor: &Verification) -> usize { editor.app.world.resource::<TransactionLog>().undo_len() }

fn rect(tree: &UiTree, id: &str) -> UiRect { find_named_rect(tree, id).unwrap_or_else(|| panic!("missing control {id}")) }
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn reveal(editor: &mut Verification, id: &str) -> [f32; 2] {
    let tree = editor.tree();
    let box_rect = rect(&tree, id);
    let body = rect(&tree, "InspectorBody");
    let desired = center(box_rect)[1];
    let delta = if desired < body.y + 12.0 { desired - body.y - 12.0 } else { (desired - body.y - body.height + 12.0).max(0.0) };
    if delta != 0.0 {
        editor.move_cursor(center(body));
        let tree = editor.tree();
        editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -delta / 66.0), Some(&tree), &mut editor.state, &mut editor.app);
    }
    center(rect(&editor.tree(), id))
}

fn click(editor: &mut Verification, id: &str, inspector: bool) {
    let point = if inspector { reveal(editor, id) } else { center(rect(&editor.tree(), id)) };
    assert_eq!(hover_name(&editor.tree(), point[0], point[1]), id, "{id} is covered or clipped");
    editor.click_position(point);
}

fn text_present(tree: &UiTree, expected: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text.contains(expected)))
}

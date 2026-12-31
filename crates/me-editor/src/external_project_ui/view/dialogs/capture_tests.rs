use super::*;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_project::StagingDir;
use std::fs;
use std::path::Path;

#[test]
#[ignore = "renders offscreen compositor PNGs to tmp/docs-artifacts/hub_32826711/production/gate/b56"]
fn capture_native_open_dialog_states() {
    let out_dir = Path::new(r"G:\work\github\MEgine\tmp\docs-artifacts\hub_32826711\production\gate\b56");
    fs::create_dir_all(out_dir).unwrap();
    let fixture = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = fixture.path();
    let sibling = root.join("godot-tps-demo");
    let missing = root.join("godot-tps-demo3");
    fs::create_dir(&sibling).unwrap();
    let manifest = format!(
        r#"(name: "TPS Demo", engine_version: {:?}, startup_scene: "assets/scenes/Main.mscene.ron")"#,
        me_project::ENGINE_VERSION,
    );
    fs::write(sibling.join(me_project::PROJECT_FILE), manifest).unwrap();
    let empty_dir = root.join("empty-folder");
    fs::create_dir(&empty_dir).unwrap();
    let creator_dir = root.join("creator-demo");
    fs::create_dir_all(creator_dir.join("assets")).unwrap();
    fs::write(creator_dir.join("package.json"), r#"{"name":"creator-demo","creator":{"version":"3.8.5"}}"#).unwrap();
    let file_path = root.join("readme.txt");
    fs::write(&file_path, "not a directory").unwrap();

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let theme = crate::theme_ext::build_ide_theme();
    let cases = [
        ("missing-hint", missing),
        ("no-manifest", empty_dir),
        ("creator", creator_dir),
        ("not-a-folder", file_path),
    ];
    for (name, path) in &cases {
        for [width, height] in [[360u32, 320u32], [1280u32, 720u32]] {
            let mut state = EditorState::for_project(root.to_owned(), root.join("assets"));
            state.external_projects = State::with_registry(Registry::memory());
            let mut app = crate::build_editor_shell_app(true);
            assert!(crate::external_project_ui::command(OPEN_NATIVE, &mut state, &mut app));
            let display = me_project::cache_paths::display(path);
            assert!(crate::external_project_ui::text(&mut state, &display));
            native::validate_selected(&mut state.external_projects, path);
            let tree = crate::workspace::build_editor_ui_tree(&theme, &mut app, &state, width as f32, height as f32);
            let target = OffscreenCaptureTarget::new(&gpu, width, height);
            let mut comp = crate::EditorCompositor::new(gpu.clone(), target.format);
            let paint = comp.collect_ui_paint(&tree);
            comp.render_frame(&[], Default::default(), false, &paint, &target.view, [width, height]);
            let pixels = target.readback_rgba8(&gpu).unwrap();
            let img = image::RgbaImage::from_raw(width, height, pixels).unwrap();
            let file = out_dir.join(format!("open-path-{name}-{width}x{height}.png"));
            img.save(&file).unwrap();
        }
    }
}

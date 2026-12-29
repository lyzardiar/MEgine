//! Bake the scene's local 3D reflection and diffuse lighting probe.

use std::{fs, path::Path};
use me_app::{App, CorePlugin};
use me_gpu::{GpuDevice, wgpu};
use me_project::{Project, Role};
use me_render::{ExtractedScene, RenderPlugin, SceneRenderer, reflection_probe::{ReflectionProbe, reflection_probe_paths, save_reflection_probe}};

pub fn run(args: &[String]) -> Result<(), String> {
    let [project, scene_flag, scene, position_flag, x, y, z, radius_flag, radius, rest @ ..] = args else { return Err(usage()); };
    if scene_flag != "--scene" || position_flag != "--position" || radius_flag != "--radius" { return Err(usage()); }
    let parse = |value: &str| value.parse::<f32>().map_err(|_| format!("invalid reflection probe number {value:?}"));
    let probe = ReflectionProbe { position: [parse(x)?, parse(y)?, parse(z)?], radius: parse(radius)? }.validate()?;
    let resolution = match rest {
        [] => 64,
        [flag, value] if flag == "--resolution" => value.parse().map_err(|_| usage())?,
        _ => return Err(usage()),
    };
    if !matches!(resolution, 32 | 64 | 128) { return Err(usage()); }

    let project = Project::open(Path::new(project)).map_err(|error| error.to_string())?;
    let scene = project.scene(Some(Path::new(scene)), Role::Editor, true).map_err(|error| error.to_string())?;
    let (snapshot, _) = crate::package_scenes::read_scene(&project.root, &scene.relative, &scene.absolute, &mut None)?;
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    me_scene::format::try_restore_scene_snapshot(&mut app.world, &snapshot).map_err(|error| error.to_string())?;

    let gpu = GpuDevice::new_headless(Default::default()).map_err(|error| error.to_string())?;
    let mut renderer = SceneRenderer::with_project_startup(gpu, wgpu::TextureFormat::Rgba16Float, None);
    me_scene::skinning_3d::preflight_skinning_3d(&mut app.world, &project.root, Some(&mut renderer)).map_err(|error| error.to_string())?;
    me_scene::mesh_textures::runtime::Bindings::default().sync_startup(&mut app.world, &mut renderer, &project.root)?;
    app.tick_edit_only();
    let mut extracted = app.world.resource_mut::<ExtractedScene>();
    if let Some(settings) = me_project::ProjectEnvironmentSettings::load(&project.root) {
        if settings.hdr_texture.as_deref().is_some_and(|value| !value.trim().is_empty()) {
            let hdr = settings.resolve_hdr_path(&project.root).ok_or("project HDR is missing or outside the project root")?;
            let bytes = fs::read(&hdr).map_err(|error| format!("{}: {error}", hdr.display()))?;
            let (width, height, rgba) = me_render::decode_radiance_hdr_rgba32f(&bytes).map_err(|error| format!("{}: {error}", hdr.display()))?;
            let blob = me_render::prepare_environment_hdr_f16(width, height, &rgba).ok_or("invalid project HDR")?;
            renderer.upload_environment_hdr_f16(&blob);
        }
        extracted.env = me_scene::project_scene_environment(&settings);
    }
    let radiance = renderer.capture_reflection_probe(&extracted, probe, resolution)?;
    let output_scene = project.root.join(scene.relative);
    let parent = output_scene.parent().ok_or("scene has no output directory")?;
    let _directory = me_project::pin_plain_directory(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    if !parent.canonicalize().map_err(|error| error.to_string())?.starts_with(&project.root) {
        return Err(format!("reflection probe output directory is outside the project: {}", parent.display()));
    }
    save_reflection_probe(&output_scene, probe, resolution, &radiance)?;
    for path in reflection_probe_paths(&output_scene) { println!("{}", path.display()); }
    Ok(())
}

pub const USAGE: &str = "me-cli bake-lighting <project> --scene <scene> --position <x> <y> <z> --radius <meters> [--resolution <32|64|128>]";
fn usage() -> String { format!("usage: {USAGE}") }

//! Bake the scene's local 3D reflection and diffuse lighting probe.

use me_render::reflection_probe::{ReflectionProbe, reflection_probe_paths};
use std::{path::Path, sync::atomic::AtomicBool};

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

    let project = me_project::Project::open(Path::new(project)).map_err(|error| error.to_string())?;
    let relative = me_project::relative_path(Path::new(scene)).map_err(|error| error.to_string())?;
    me_scene::probe_bake::bake(&project.root, &relative, None, probe, resolution, &AtomicBool::new(false))?;
    for path in reflection_probe_paths(&project.root.join(relative)) { println!("{}", path.display()); }
    Ok(())
}

pub const USAGE: &str = "me-cli bake-lighting <project> --scene <scene> --position <x> <y> <z> --radius <meters> [--resolution <32|64|128>]";
fn usage() -> String { format!("usage: {USAGE}") }

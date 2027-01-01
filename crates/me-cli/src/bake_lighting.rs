//! Bake local probes and optional per-receiver diffuse lightmaps.

use me_render::reflection_probe::{MAX_REFLECTION_PROBES, ReflectionProbe, reflection_probe_paths};
use std::{path::Path, sync::atomic::AtomicBool};

pub mod gi_lightmaps;
mod lightmap;

pub fn run(args: &[String]) -> Result<(), String> {
    if let [project, scene_flag, scene, mode, id, rest @ ..] = args
        && scene_flag == "--scene" && mode == "--lightmap" {
        let bind = match rest { [] => false, [flag] if flag == "--bind" => true, _ => return Err(usage()) };
        return lightmap::bake(Path::new(project), Path::new(scene), id.parse().map_err(|_| usage())?, bind);
    }
    let [project, scene_flag, scene, position_flag, x, y, z, radius_flag, radius, rest @ ..] = args else { return Err(usage()); };
    if scene_flag != "--scene" || position_flag != "--position" || radius_flag != "--radius" { return Err(usage()); }
    let parse = |value: &str| value.parse::<f32>().map_err(|_| format!("invalid reflection probe number {value:?}"));
    let probe = ReflectionProbe { position: [parse(x)?, parse(y)?, parse(z)?], radius: parse(radius)? }.validate()?;
    let (slot, resolution) = options(rest)?;

    let project = me_project::Project::open(Path::new(project)).map_err(|error| error.to_string())?;
    let relative = me_project::relative_path(Path::new(scene)).map_err(|error| error.to_string())?;
    me_scene::probe_bake::bake_slot(&project.root, &relative, None, slot, probe, resolution, &AtomicBool::new(false))?;
    for path in reflection_probe_paths(&project.root.join(relative)) { println!("{}", path.display()); }
    Ok(())
}

fn options(args: &[String]) -> Result<(usize, u32), String> {
    let (mut slot, mut resolution) = (None, None);
    for pair in args.chunks(2) {
        let [flag, value] = pair else { return Err(usage()); };
        match flag.as_str() {
            "--slot" if slot.is_none() => slot = Some(value.parse().map_err(|_| usage())?),
            "--resolution" if resolution.is_none() => resolution = Some(value.parse().map_err(|_| usage())?),
            _ => return Err(usage()),
        }
    }
    let (slot, resolution) = (slot.unwrap_or(0), resolution.unwrap_or(64));
    if slot >= MAX_REFLECTION_PROBES || !matches!(resolution, 32 | 64 | 128) { return Err(usage()); }
    Ok((slot, resolution))
}

pub const USAGE: &str = "me-cli bake-lighting <project> --scene <scene> --position <x> <y> <z> --radius <meters> [--resolution <32|64|128>] [--slot <0|1|2|3>]\n  me-cli bake-lighting <project> --scene <scene> --lightmap <static-plane-or-quad-stable-id> [--bind]\n    Uses saved probes and the empty emission slot. --bind saves the texture reference in the source .mscene.ron.";
fn usage() -> String { format!("usage: {USAGE}") }

#[cfg(test)]
mod probe_tests;

//! `me-cli new` project scaffolding and `me-cli build` standalone Player packaging.

use crate::cook::{cook_project, CookSummary};
use me_app::{App, CorePlugin};
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_physics::PhysicsPlugin;
use me_render::{Camera3D, DirectionalLight, MeshRenderer};
use me_scene::{capture_scene_snapshot, save_scene_ron, SceneName};
use me_script::generate_sdk_dts;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
struct ProjectManifest {
    name: String,
    engine_version: String,
    startup_scene: String,
    script_entry: String,
}

#[derive(Serialize)]
struct BuildManifest {
    project_name: String,
    target: String,
    player_binary: String,
    startup_scene: String,
    textures_cooked: usize,
    meshes_cooked: usize,
    total_triangles: u64,
}

/// Scaffold a clean MEngine v2 project with `meproject.ron`, `Main.mscene.ron`, QuickJS script,
/// and generated `@mengine/sdk/mengine.d.ts`.
pub fn new_project(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir.join("assets").join("scenes")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir.join("assets").join("textures")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir.join("assets").join("models")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir.join("scripts").join("sdk")).map_err(|e| e.to_string())?;

    let project_name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("MEngineProject")
        .to_string();

    let manifest = ProjectManifest {
        name: project_name.clone(),
        engine_version: "2.0.0-alpha.0".into(),
        startup_scene: "assets/scenes/Main.mscene.ron".into(),
        script_entry: "scripts/main.js".into(),
    };
    let manifest_ron = ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(dir.join("meproject.ron"), manifest_ron).map_err(|e| e.to_string())?;

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(PhysicsPlugin);
    app.world.spawn((
        SceneName("MainCamera".into()),
        Camera3D::default(),
        LocalTransform::from_translation(Vec3::new(0.0, 2.5, 6.0)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Sun".into()),
        DirectionalLight::default(),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Ground".into()),
        MeshRenderer {
            mesh_id: 2,
            base_color: [0.45, 0.48, 0.52, 1.0],
            metallic: 0.05,
            roughness: 0.8,
            ..Default::default()
        },
        LocalTransform::from_trs(Vec3::ZERO, me_base::Quat::IDENTITY, Vec3::new(12.0, 1.0, 12.0)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("HeroCube".into()),
        MeshRenderer {
            mesh_id: 1,
            base_color: [0.9, 0.32, 0.2, 1.0],
            metallic: 0.2,
            roughness: 0.3,
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(0.0, 1.0, 0.0)),
        WorldTransform::IDENTITY,
    ));

    let scene = capture_scene_snapshot(&mut app.world, format!("{project_name} Main"));
    save_scene_ron(
        &dir.join("assets").join("scenes").join("Main.mscene.ron"),
        &scene,
    )
    .map_err(|e| e.to_string())?;

    let dts = generate_sdk_dts(&app.world.resource::<me_app::AppTypeRegistry>().0);
    std::fs::write(dir.join("scripts").join("sdk").join("mengine.d.ts"), dts)
        .map_err(|e| e.to_string())?;

    let starter_js = r#"/// <reference path="./sdk/mengine.d.ts" />
globalThis.onBatchUpdate = function(dt, count, inBuf, cmdBuf) {
  const inU32 = new Uint32Array(inBuf);
  const inF32 = new Float32Array(inBuf);
  const outU32 = new Uint32Array(cmdBuf);
  const outF32 = new Float32Array(cmdBuf);
  let o = 0;
  for (let i = 0; i < count; i++) {
    const b = i * 14;
    outU32[o] = ME_OP_SET_LOCAL_TRANSFORM >>> 0;
    outU32[o + 1] = ME_CMD_TRANSFORM_PAYLOAD_BYTES >>> 0;
    outU32[o + 2] = inU32[b];
    outU32[o + 3] = inU32[b + 1];
    outF32[o + 4] = inF32[b + 2];
    outF32[o + 5] = inF32[b + 3];
    outF32[o + 6] = inF32[b + 4];
    outF32[o + 7] = 0;
    outF32[o + 8] = inF32[b + 6];
    outF32[o + 9] = inF32[b + 7];
    outF32[o + 10] = inF32[b + 8];
    outF32[o + 11] = inF32[b + 9];
    outF32[o + 12] = inF32[b + 10];
    outF32[o + 13] = inF32[b + 11];
    outF32[o + 14] = inF32[b + 12];
    outF32[o + 15] = 0;
    o += 16;
  }
  return o * 4;
};
"#;
    std::fs::write(dir.join("scripts").join("main.js"), starter_js).map_err(|e| e.to_string())?;
    Ok(())
}

/// Cook a project and assemble a standalone runnable Player directory.
pub fn build_project(project_dir: &Path, out_dir: &Path) -> Result<(CookSummary, PathBuf), String> {
    let summary = cook_project(project_dir, false)?;
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    let cache_src = project_dir.join(".mengine").join("cache");
    if cache_src.exists() {
        copy_dir_recursive(&cache_src, &out_dir.join(".mengine").join("cache"))?;
    }
    for sub in ["assets/scenes", "scripts"] {
        let src = project_dir.join(sub);
        if src.exists() {
            copy_dir_recursive(&src, &out_dir.join(sub))?;
        }
    }

    let player_name = if cfg!(windows) {
        "me-player.exe"
    } else {
        "me-player"
    };
    let mut copied_player = false;
    if let Ok(exe) = std::env::current_exe()
        && let Some(bin_dir) = exe.parent()
    {
        let candidate = bin_dir.join(player_name);
        if candidate.is_file() {
            std::fs::copy(&candidate, out_dir.join(player_name)).map_err(|e| e.to_string())?;
            copied_player = true;
        }
    }

    let project_name = project_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("MEngineApp")
        .to_string();
    let manifest = BuildManifest {
        project_name,
        target: std::env::consts::OS.to_string(),
        player_binary: if copied_player {
            player_name.into()
        } else {
            format!("(build `me-player` next to `me-cli` to bundle {player_name})")
        },
        startup_scene: "assets/scenes/Main.mscene.ron".into(),
        textures_cooked: summary.textures_cooked,
        meshes_cooked: summary.meshes_cooked,
        total_triangles: summary.total_triangles,
    };
    let manifest_path = out_dir.join("build-manifest.ron");
    let ron_str = ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(&manifest_path, ron_str).map_err(|e| e.to_string())?;
    Ok((summary, manifest_path))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if from.is_file() {
            std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

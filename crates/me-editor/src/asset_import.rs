//! Real disk GLB & AAA UE4 Sun Temple asset importing directly into the live `me-editor` World.

use me_app::App;
use me_asset::{cook_gltf_mesh, CookCache, CookKey};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SceneRenderer};
use me_scene::{SceneName, SceneTag};
use std::path::{Path, PathBuf};

pub struct ImportedSceneBounds {
    pub count: usize,
    pub total_tris: usize,
    pub center: Vec3,
    pub extent: f32,
}

/// Spawn default studio scene entities (Camera with alpha=0 sky gradient + Lights + PBR Props).
pub fn populate_default_scene(app: &mut App) {
    let cam_rot = me_base::Quat::from_rotation_y(0.18) * me_base::Quat::from_rotation_x(-0.26);
    app.world.spawn((
        SceneName("MainCamera".into()),
        Camera3D { clear_color: [0.0, 0.0, 0.0, 0.0], ..Default::default() },
        LocalTransform::from_trs(Vec3::new(0.6, 2.2, 5.2), cam_rot, Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Sun".into()),
        DirectionalLight::default(),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("WarmKeyLight".into()),
        PointLight { color: [1.0, 0.78, 0.45], intensity: 14.0, range: 14.0 },
        LocalTransform::from_translation(Vec3::new(2.5, 2.8, 2.2)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Ground".into()),
        MeshRenderer {
            mesh_id: 2,
            base_color: [0.055, 0.062, 0.082, 1.0],
            metallic: 0.15,
            roughness: 0.62,
            ..Default::default()
        },
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("HeroSphere".into()),
        MeshRenderer {
            mesh_id: 1,
            base_color: [0.92, 0.32, 0.42, 1.0],
            metallic: 0.78,
            roughness: 0.20,
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(0.4, 0.75, 0.0)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("AccentCube".into()),
        MeshRenderer {
            mesh_id: 0,
            base_color: [0.24, 0.58, 0.94, 1.0],
            metallic: 0.30,
            roughness: 0.32,
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(-1.5, 0.55, -0.4)),
        WorldTransform::IDENTITY,
    ));
    app.tick(0.0);
}

pub fn import_single_glb(
    project_root: &Path,
    path: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<(Entity, String, usize), String> {
    let cache = CookCache::new(project_root.join(".mengine/cache"), 4 * 1024 * 1024 * 1024)
        .map_err(|e| e.to_string())?;
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    let key = CookKey::compute(&raw, &[], b"gltf_mesh_v2");
    let mesh = cook_gltf_mesh(&cache, key, path).map_err(|e| e.to_string())?;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("ImportedMesh")
        .to_string();
    let rel = path.strip_prefix(project_root).unwrap_or(path).to_string_lossy().replace('\\', "/");
    let mesh_id = renderer
        .upload_named_mesh(name.clone(), Some(rel), &mesh)
        .ok_or_else(|| "MegaBuffer full".to_string())?;
    let tris = mesh.indices.len() / 3;
    let e = app
        .world
        .spawn((
            SceneName(name.clone()),
            SceneTag("ImportedGLB".into()),
            MeshRenderer {
                mesh_id,
                base_color: [0.85, 0.82, 0.78, 1.0],
                metallic: 0.1,
                roughness: 0.55,
                ..Default::default()
            },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ))
        .id();
    app.tick(0.0);
    Ok((e, name, tris))
}

pub fn load_suntemple_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<ImportedSceneBounds, String> {
    let base = project_root.join("samples-v2/orca-suntemple/assets");
    let models_dir = base.join("Models");
    let tex_dir = base.join("Textures");
    if !models_dir.is_dir() {
        return Err("samples-v2/orca-suntemple/assets/Models not found".into());
    }
    let cache = CookCache::new(
        project_root.join("samples-v2/orca-suntemple/.mengine/cache"),
        4 * 1024 * 1024 * 1024,
    )
    .map_err(|e| e.to_string())?;

    let mut glbs: Vec<PathBuf> = std::fs::read_dir(&models_dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("glb"))
        .collect();
    glbs.sort();

    let to_remove: Vec<Entity> = app
        .world
        .query_filtered::<Entity, me_ecs::With<MeshRenderer>>()
        .iter(&app.world)
        .collect();
    for e in to_remove {
        let _ = app.world.despawn(e);
    }

    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut total_tris = 0usize;
    let mut count = 0usize;

    for (idx, p) in glbs.iter().enumerate() {
        let Ok(raw) = std::fs::read(p) else { continue };
        let key = CookKey::compute(&raw, &[], b"gltf_mesh_v2");
        let Ok(mesh) = cook_gltf_mesh(&cache, key, p) else {
            continue;
        };
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_owned())
            .unwrap_or_else(|| format!("SunTemple_{idx:02}"));
        let rel = p.strip_prefix(project_root).unwrap_or(p).to_string_lossy().replace('\\', "/");
        let Some(mesh_id) = renderer.upload_named_mesh(stem, Some(rel), &mesh) else {
            continue;
        };
        for axis in 0..3 {
            min[axis] = min[axis].min(mesh.aabb_min[axis]);
            max[axis] = max[axis].max(mesh.aabb_max[axis]);
        }
        let albedo_tex = load_tex_variant(&tex_dir, idx, "base")
            .map(|(w, h, rgba)| renderer.upload_albedo_rgba(w, h, &rgba))
            .unwrap_or(0);
        let normal_tex = load_tex_variant(&tex_dir, idx, "norm")
            .map(|(w, h, rgba)| renderer.upload_normal_rgba(w, h, &rgba))
            .unwrap_or(0);
        total_tris += mesh.indices.len() / 3;
        count += 1;
        app.world.spawn((
            SceneName(format!("SunTemple_{idx:02}")),
            MeshRenderer {
                mesh_id,
                base_color: [1.0, 1.0, 1.0, 1.0],
                metallic: 0.08,
                roughness: 0.62,
                albedo_tex,
                normal_tex,
                ..Default::default()
            },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));
    }

    let center = (Vec3::from_array(min) + Vec3::from_array(max)) * 0.5;
    let extent = ((Vec3::from_array(max) - Vec3::from_array(min)) * 0.5)
        .length()
        .max(8.0);
    app.tick(0.0);
    Ok(ImportedSceneBounds {
        count,
        total_tris,
        center,
        extent,
    })
}

fn load_tex_variant(tex_dir: &Path, idx: usize, suffix: &str) -> Option<(u32, u32, Vec<u8>)> {
    for ext in ["jpg", "png", "jpeg"] {
        let candidate = tex_dir.join(format!("st_m{idx:02}_{suffix}.{ext}"));
        if candidate.is_file()
            && let Ok(img) = image::open(&candidate)
        {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            return Some((w, h, rgba.into_raw()));
        }
    }
    None
}

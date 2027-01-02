//! External zero-core-coupling glTF/GLB AAA Scene Importer plugin (`plugins/me-plugin-gltf-scene`).
//!
//! Demonstrates importing real multi-mesh glTF/GLB directories (such as Epic Games UE4 Sun Temple)
//! into `me-asset::CookCache`, uploading cooked meshes to `me-render::SceneRenderer`, spawning
//! `MeshRenderer` entities in ECS, and exposing `gltf.import_dir` / `gltf.scene_stats` via `me-agent`.

use me_agent::{AgentError, AgentHost, PermissionLevel, ToolProvider, ToolSpec};
use me_app::{App, Plugin};
use me_asset::{ModelSource, gltf_skin::{CookedGltfModel, cached_cook_gltf_model}};
use me_base::Vec3;
use me_render::{MeshRenderer, SceneRenderer};
use me_scene::{SceneOp, TransactionBatch, TransactionLog, skinning_3d};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use me_scene::skinning_3d::ImportedGltfMesh;

#[derive(Clone, Debug, Default)]
pub struct GltfImportReport {
    pub files_imported: usize,
    pub total_vertices: usize,
    pub total_triangles: usize,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
}

impl GltfImportReport {
    pub fn center(&self) -> Vec3 {
        (Vec3::from_array(self.aabb_min) + Vec3::from_array(self.aabb_max)) * 0.5
    }

    pub fn radius(&self) -> f32 {
        ((Vec3::from_array(self.aabb_max) - Vec3::from_array(self.aabb_min)) * 0.5)
            .length()
            .max(1.0)
    }
}

/// Discover, parallel-cook (with disk cache), upload to `SceneRenderer`, and spawn all `.glb`/`.gltf`
/// files inside `dir`.
pub fn import_gltf_directory(
    app: &mut App,
    mut renderer: Option<&mut SceneRenderer>,
    dir: &Path,
    cache_dir: &Path,
) -> Result<GltfImportReport, String> {
    me_jobs::init_task_pools(me_jobs::TaskPoolConfig::default());
    let dir = dir.canonicalize().map_err(|error| error.to_string())?;
    let project = skinning_3d::skinning_project(&app.world).map(Path::to_owned).unwrap_or_else(|| {
        dir.ancestors().find(|path| path.join("assets").is_dir() || path.join("scenes").is_dir()).unwrap_or(&dir).to_owned()
    });
    let mut glb_files: Vec<PathBuf> = Vec::new();
    let mut visited_dirs = HashSet::new();
    collect_gltf_files(&dir, &mut visited_dirs, &mut glb_files);
    glb_files.sort();
    if glb_files.is_empty() {
        return Err(format!("no .glb/.gltf files found under {}", dir.display()));
    }

    let cache = Arc::new(skinning_3d::gltf_cook_cache(cache_dir)?);
    let cooked = Arc::new(Mutex::new(Vec::<(String, ModelSource, Arc<CookedGltfModel>, bool)>::new()));
    let cook_errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let pool = me_jobs::compute_pool();
    pool.scope(|s| {
        for path in &glb_files {
            let cache = Arc::clone(&cache);
            let cooked = Arc::clone(&cooked);
            let cook_errors = Arc::clone(&cook_errors);
            let path = path.clone();
            let project = &project;
            let directory = &dir;
            s.spawn(async move {
                let source = ModelSource::from_file(project, &path).map(|source| (source, true))
                    .or_else(|_| ModelSource::from_file(directory, &path).map(|source| (source, false)));
                let (source, in_project) = match source {
                    Ok(resolved) => resolved,
                    Err(err) => {
                        tracing::warn!(path = %path.display(), error = %err, "failed to resolve glTF model source");
                        cook_errors.lock().unwrap().push(format!("{}: {err}", path.display()));
                        return;
                    }
                };
                match cached_cook_gltf_model(&cache, &path, 0) {
                    Ok(model) => {
                        let name = path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("mesh")
                            .to_string();
                        cooked.lock().unwrap().push((name, source, Arc::new(model), in_project));
                    }
                    Err(err) => {
                        tracing::warn!(path = %path.display(), error = %err, "failed to cook glTF model");
                        cook_errors.lock().unwrap().push(format!("{}: {err}", path.display()));
                    }
                }
            });
        }
    });

    let mut errors = Arc::try_unwrap(cook_errors)
        .map_err(|_| "cook error lock still held".to_string())?
        .into_inner()
        .unwrap();
    if !errors.is_empty() {
        errors.sort();
        return Err(format!("failed to cook {} glTF file(s):\n{}", errors.len(), errors.join("\n")));
    }

    let mut list = Arc::try_unwrap(cooked)
        .map_err(|_| "cook thread lock still held".to_string())?
        .into_inner()
        .unwrap();
    list.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.relative.cmp(&b.1.relative)));
    skinning_3d::sync_skinning_3d(&mut app.world, &project, renderer.as_deref_mut());

    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut total_vertices = 0usize;
    let mut total_triangles = 0usize;
    let mut ops = Vec::with_capacity(list.len());

    let index = if list.iter().any(|(_, _, model, in_project)| *in_project && model.skin.is_none()) {
        Some(me_asset::ModelAssetIndex::scan(&project).map_err(|error| error.to_string())?)
    } else { None };
    for (name, source, model, in_project) in list.iter() {
        let mesh = &model.mesh;
        let tris = mesh.indices.len() / 3;
        total_vertices += mesh.vertices.len();
        total_triangles += tris;
        for axis in 0..3 {
            min[axis] = min[axis].min(mesh.aabb_min[axis]);
            max[axis] = max[axis].max(mesh.aabb_max[axis]);
        }

        let skin = in_project.then(|| skinning_3d::imported_skin_binding(source, 0, model)).flatten();
        let mut static_binding = None;
        let mesh_id = if *in_project {
            if skin.is_none() {
                let resolved = index.as_ref().expect("project models indexed").resolve(source.guid, &source.relative)?;
                if resolved.relative != source.relative || resolved.guid != source.guid {
                    return Err(format!("model identity changed during import: {}", source.relative));
                }
                static_binding = Some(skinning_3d::StaticMesh3D::from(resolved));
            }
            skinning_3d::stage_gltf_import(&mut app.world, &project, source, 0, Arc::clone(model));
            skinning_3d::UNRESOLVED_MESH
        } else {
            tracing::warn!(model = %source.relative, "outside the active project, geometry is available only during this session");
            renderer.as_deref_mut().and_then(|r| r.upload_named_mesh(name, Some(source.relative.clone()), mesh))
                .unwrap_or(skinning_3d::UNRESOLVED_MESH)
        };
        let mut mesh = MeshRenderer::from_gltf_material(mesh_id, &model.material);
        if !*in_project && model.material.albedo.is_some() {
            // This legacy session-only mesh has no model binding to recover after a save.
            mesh.albedo_tex = 0;
            tracing::warn!(model = %source.relative, "Move the model into the project to use its base map; using its color factor");
        }
        ops.push(if let Some(binding) = static_binding {
            SceneOp::SpawnStaticGltfModel { name: name.clone(), mesh, binding, parent: None, triangle_count: tris, translation: [0.0; 3] }
        } else {
            SceneOp::SpawnGltfModel { name: name.clone(), mesh, skin: skin.map(Box::new), parent: None, triangle_count: tris, translation: [0.0; 3] }
        });
    }
    if !ops.is_empty() {
        let mut transactions = app.world.remove_resource::<TransactionLog>().unwrap_or_default();
        let result = transactions.apply(&mut app.world, TransactionBatch { label: "Import glTF Directory".into(), ops });
        app.world.insert_resource(transactions);
        result.map_err(|error| error.to_string())?;
    }
    skinning_3d::sync_skinning_3d(&mut app.world, &project, renderer);
    app.tick_edit_only();

    if !min[0].is_finite() {
        min = [0.0; 3];
        max = [1.0; 3];
    }

    Ok(GltfImportReport {
        files_imported: list.len(),
        total_vertices,
        total_triangles,
        aabb_min: min,
        aabb_max: max,
    })
}

fn is_symlink_or_reparse(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        metadata.file_type().is_symlink() || (metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn collect_gltf_files(dir: &Path, visited: &mut HashSet<PathBuf>, out: &mut Vec<PathBuf>) {
    let Ok(canonical) = dir.canonicalize() else {
        return;
    };
    if !visited.insert(canonical) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(metadata) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if is_symlink_or_reparse(&metadata) {
            continue;
        }
        if metadata.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !name.starts_with('.') {
                collect_gltf_files(&p, visited, out);
            }
        } else if metadata.is_file()
            && let Some(ext) = p.extension().and_then(|e| e.to_str())
            && (ext.eq_ignore_ascii_case("glb") || ext.eq_ignore_ascii_case("gltf"))
        {
            out.push(p);
        }
    }
}

pub struct GltfScenePlugin;

impl Plugin for GltfScenePlugin {
    fn name(&self) -> &'static str {
        "plugin.gltf_scene"
    }

    fn build(&self, _app: &mut App) {
        tracing::debug!("installed external plugin.gltf_scene");
    }
}

pub struct GltfImportToolProvider {
    pub cache_dir: PathBuf,
}

impl ToolProvider for GltfImportToolProvider {
    fn namespace(&self) -> &str {
        "gltf"
    }

    fn specs(&self) -> Vec<ToolSpec> {
        vec![
            ToolSpec {
                name: "gltf.import_dir".into(),
                description: "Parallel-cook and import all .glb/.gltf meshes from a directory into the active World".into(),
                permission: PermissionLevel::SceneMutate,
            },
            ToolSpec {
                name: "gltf.scene_stats".into(),
                description: "Report count and total triangles of ImportedGltfMesh entities".into(),
                permission: PermissionLevel::ReadOnly,
            },
        ]
    }

    fn invoke(
        &self,
        tool_name: &str,
        params: Value,
        host: &mut AgentHost<'_>,
    ) -> Result<Value, AgentError> {
        match tool_name {
            "gltf.import_dir" => {
                let dir_str = params
                    .get("dir")
                    .and_then(Value::as_str)
                    .ok_or_else(|| AgentError::InvalidParams("missing string `dir`".into()))?;
                let report = import_gltf_directory(
                    host.app,
                    host.renderer.as_deref_mut(),
                    Path::new(dir_str),
                    &self.cache_dir,
                )
                .map_err(AgentError::Execution)?;
                Ok(json!({
                    "filesImported": report.files_imported,
                    "totalVertices": report.total_vertices,
                    "totalTriangles": report.total_triangles,
                    "aabbMin": report.aabb_min,
                    "aabbMax": report.aabb_max
                }))
            }
            "gltf.scene_stats" => {
                let mut q = host.app.world.query::<&ImportedGltfMesh>();
                let mut count = 0usize;
                let mut tris = 0usize;
                for m in q.iter(&host.app.world) {
                    count += 1;
                    tris += m.triangle_count;
                }
                Ok(json!({ "meshEntities": count, "totalTriangles": tris }))
            }
            other => Err(AgentError::UnknownTool(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_agent::{AgentKernel, AgentSandboxConfig};
    use me_app::CorePlugin;

    #[test]
    fn external_gltf_plugin_imports_suntemple_models_via_mcp() {
        let models_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/orca-suntemple/Models");
        if !models_dir.exists() {
            return;
        }
        let cache_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts/M6/gltf-plugin-test-cache");

        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(GltfScenePlugin);

        let mut kernel = AgentKernel::new(AgentSandboxConfig::default());
        kernel.register_provider(Box::new(GltfImportToolProvider { cache_dir }));

        let res = {
            let mut host = AgentHost {
                app: &mut app,
                renderer: None,
            };
            kernel
                .dispatch(
                    "gltf.import_dir",
                    json!({ "dir": models_dir.display().to_string() }),
                    &mut host,
                )
                .expect("gltf.import_dir")
        };
        assert_eq!(res["filesImported"].as_u64(), Some(48));
        assert_eq!(res["totalTriangles"].as_u64(), Some(606_376));

        let stats = {
            let mut host = AgentHost {
                app: &mut app,
                renderer: None,
            };
            kernel
                .dispatch("gltf.scene_stats", json!({}), &mut host)
                .expect("gltf.scene_stats")
        };
        assert_eq!(stats["meshEntities"].as_u64(), Some(48));
        assert_eq!(stats["totalTriangles"].as_u64(), Some(606_376));
        let scene = me_scene::capture_scene_document(&mut app.world, "Models");
        let imported: Vec<_> = scene.entities.iter().filter(|row| row.tag == "ImportedGLB").collect();
        assert_eq!(imported.len(), 48);
        assert!(imported.iter().all(|row| {
            row.mesh.as_ref().unwrap().mesh_id == skinning_3d::UNRESOLVED_MESH
                && (row.static_mesh_3d.is_some() ^ row.skinned_mesh_3d.is_some())
        }));
    }
}

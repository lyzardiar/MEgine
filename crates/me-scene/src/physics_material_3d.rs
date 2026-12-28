//! Resolve shared surface data once per source on load or Play, never in a physics step.
use me_ecs::World;
use me_physics::{ColliderMaterial3D, PhysicsMaterial3D};
use std::{collections::HashMap, path::Path};

pub fn is_material_path(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".physmat.ron")
        && !path.contains(['\\', ':', '\0'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

pub fn load(project: &Path, path: &str) -> Result<PhysicsMaterial3D, String> {
    if !is_material_path(path) {
        return Err("Expected a project-relative .physmat.ron asset".into());
    }
    let root = project.canonicalize().map_err(|e| e.to_string())?;
    let source = root.join(path).canonicalize().map_err(|e| e.to_string())?;
    if !source.starts_with(&root) || !source.is_file() {
        return Err("Material must be a file inside the project".into());
    }
    #[cfg(feature = "ron-format")]
    {
        let text = std::fs::read_to_string(source).map_err(|e| e.to_string())?;
        let value: PhysicsMaterial3D = ron::from_str(&text).map_err(|e| e.to_string())?;
        if !value.is_valid() {
            return Err("Expected finite nonnegative friction and bounciness in 0..=1".into());
        }
        Ok(value)
    }
    #[cfg(not(feature = "ron-format"))]
    {
        let _ = source;
        Err("RON format disabled in this build".into())
    }
}

fn load_or_warn(project: &Path, path: &str) -> Result<PhysicsMaterial3D, String> {
    load(project, path).map_err(|error| {
        let warning = format!("{path}: {error}. Using inline Collider 3D values.");
        tracing::warn!("{warning}");
        warning
    })
}

pub(crate) fn resolve_binding(world: &World, binding: &ColliderMaterial3D) -> ColliderMaterial3D {
    let resolved = match world.get_resource::<crate::PrefabSourceRegistry>().and_then(|registry| registry.project_root()) {
        Some(project) => load_or_warn(project, &binding.path).ok(),
        None if is_material_path(&binding.path) => binding.resolved,
        None => None,
    };
    ColliderMaterial3D { path: binding.path.clone(), resolved }
}

#[derive(Default)]
struct Cache {
    entries: HashMap<String, Option<PhysicsMaterial3D>>,
    warnings: Vec<String>,
}

impl Cache {
    fn resolve(&mut self, root: &Path, binding: &mut ColliderMaterial3D) {
        binding.resolved = *self.entries.entry(binding.path.clone()).or_insert_with(|| {
            match load_or_warn(root, &binding.path) {
                Ok(value) => Some(value),
                Err(warning) => {
                    self.warnings.push(warning);
                    None
                }
            }
        });
    }
}

pub(crate) fn resolve_scene(path: &Path, scene: &mut crate::SceneAsset) {
    if !scene.entities.iter().any(|r| r.collider_material_3d.is_some()) { return; }
    let Some(root) = crate::render_texture_binding::project_root(path) else { return; };
    let mut cache = Cache::default();
    for binding in scene.entities.iter_mut().filter_map(|r| r.collider_material_3d.as_mut()) {
        cache.resolve(root, binding);
    }
}

pub fn refresh_world(world: &mut World, project: &Path) -> Vec<String> {
    let mut cache = Cache::default();
    for mut binding in world.query::<&mut ColliderMaterial3D>().iter_mut(world) {
        cache.resolve(project, &mut binding);
    }
    cache.warnings
}

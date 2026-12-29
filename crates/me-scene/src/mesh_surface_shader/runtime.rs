use super::MeshSurfaceShaderRef;
use me_asset::surface_shader::{Index, Program};
use me_ecs::World;
use me_render::{MeshRenderer, extract::{SurfaceShaderAssignments, apply_surface_shaders}};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Arc};

/// Runtime catalogs list the files actually mounted from an APK or Web payload.
pub struct MountedBindings {
    vfs: Arc<me_platform::Vfs>,
    paths: Vec<String>,
    bindings: Bindings,
}

impl MountedBindings {
    pub fn new(vfs: Arc<me_platform::Vfs>, paths: &[String]) -> Self {
        Self { vfs, paths: paths.iter().filter(|path| Self::is_file(path)).cloned().collect(), bindings: Bindings::default() }
    }

    fn is_file(path: &str) -> bool {
        me_asset::surface_shader::is_shader(path.strip_suffix(".meta").unwrap_or(path))
    }

    pub fn mounted_file(&mut self, path: &str) {
        if !Self::is_file(path) { return; }
        if !self.paths.iter().any(|file| file == path) { self.paths.push(path.to_owned()); }
        self.bindings.reset();
    }

    pub fn sync(&mut self, world: &mut World) {
        self.bindings.sync_mounted(world, || Index::from_vfs(&self.vfs, self.paths.iter()));
    }
}

/// Cache validated programs by reference and publish them to this world's snapshots.
#[derive(Default)]
pub struct Bindings {
    generation: u64,
    project: PathBuf,
    programs: HashMap<MeshSurfaceShaderRef, Option<Arc<Program>>>,
}

impl Bindings {
    pub fn sync(&mut self, world: &mut World, project: &Path, generation: u64) {
        if self.project != project || self.generation != generation {
            self.project = project.to_owned();
            self.generation = generation;
            self.programs.clear();
        }
        self.publish(world, || Index::scan(project));
    }

    pub fn reset(&mut self) {
        self.programs.clear();
    }

    pub fn sync_mounted(&mut self, world: &mut World, index: impl FnOnce() -> Result<Index, String>) {
        self.publish(world, index);
    }

    fn publish(&mut self, world: &mut World, build_index: impl FnOnce() -> Result<Index, String>) {
        let mut assignments = SurfaceShaderAssignments::new();
        let mut build_index = Some(build_index);
        let mut index = None;
        if let (Some(shader), Some(mesh)) = (world.component_id::<MeshSurfaceShaderRef>(), world.component_id::<MeshRenderer>()) {
            for archetype in world.archetypes().iter().filter(|row| row.contains(shader) && row.contains(mesh)) {
                for row in archetype.entities() {
                    let entity = row.id();
                    let Ok(live) = world.get_entity(entity) else { continue };
                    let Some(binding) = live.get::<MeshSurfaceShaderRef>() else { continue };
                    let program = if let Some(program) = self.programs.get(binding) {
                        program.clone()
                    } else {
                        let index = index.get_or_insert_with(|| build_index.take().unwrap()());
                        let program = match index.as_ref().map_err(Clone::clone).and_then(|index| index.resolve(binding.guid, &binding.path)) {
                            Ok(source) => Some(Arc::new(source.program)),
                            Err(error) => {
                                tracing::warn!(?entity, path = %binding.path, %error, "MeshRenderer surface shader unavailable");
                                None
                            }
                        };
                        self.programs.insert(binding.clone(), program.clone());
                        program
                    };
                    if let Some(program) = program { assignments.insert(entity, program); }
                }
            }
        }
        apply_surface_shaders(world, (!assignments.is_empty()).then(|| Arc::new(assignments)));
    }
}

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
        me_asset::surface_shader::is_surface_asset(path.strip_suffix(".meta").unwrap_or(path))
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

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::surface_shader::graph::{
        CustomPort, Graph, Kind, Link, MemorySubGraphResolver, Node, Port, SubGraphAsset, compile_graph_with,
    };
    use me_platform::{MemoryMount, Vfs};
    use me_render::extract::ExtractedScene;

    #[test]
    fn mounted_bindings_accepts_subgraphs_and_updates_program_key_on_change() {
        const SUB: &str = "assets/shaders/Tint.mgraph.ron";
        const SHADER: &str = "assets/shaders/Main.wgsl";

        let make_sub = |rgb: [f32; 3]| SubGraphAsset {
            schema_version: 1,
            name: "TintSub".into(),
            inputs: vec![CustomPort { name: "Factor".into(), port: Port::Float }],
            output: Port::Rgb,
            nodes: vec![
                Node { id: 1, at: [0.0, 0.0], kind: Kind::SubGraphInput(0) },
                Node { id: 2, at: [0.0, 80.0], kind: Kind::Color(rgb) },
                Node { id: 3, at: [160.0, 40.0], kind: Kind::Scale },
                Node { id: 4, at: [320.0, 40.0], kind: Kind::SubGraphOutput },
            ],
            links: vec![
                Link { from: 2, to: 3, input: 0 },
                Link { from: 1, to: 3, input: 1 },
                Link { from: 3, to: 4, input: 0 },
            ],
        };

        let sub_v1 = make_sub([0.2, 0.4, 0.8]);
        let sub_v2 = make_sub([0.9, 0.3, 0.1]);
        let mut resolver = MemorySubGraphResolver::new();
        resolver.insert(SUB, None, &sub_v1).unwrap();
        let graph = Graph {
            nodes: vec![
                Node { id: 1, at: [0.0, 0.0], kind: Kind::Float(0.75) },
                Node { id: 2, at: [180.0, 0.0], kind: Kind::SubGraph(sub_v1.reference(None, SUB, String::new())) },
                Node { id: 3, at: [360.0, 0.0], kind: Kind::Tint },
            ],
            links: vec![
                Link { from: 1, to: 2, input: 0 },
                Link { from: 2, to: 3, input: 0 },
            ],
            ..Default::default()
        };
        let compiled = compile_graph_with(&graph, Some(&resolver)).unwrap();

        assert!(MountedBindings::is_file(SHADER));
        assert!(MountedBindings::is_file(&format!("{SHADER}.meta")));
        assert!(MountedBindings::is_file(SUB));
        assert!(MountedBindings::is_file(&format!("{SUB}.meta")));
        assert!(!MountedBindings::is_file("assets/textures/albedo.png"));

        let mount = Arc::new(MemoryMount::new());
        mount.insert(SHADER, compiled.source.as_bytes().to_vec()).unwrap();
        mount.insert(SUB, sub_v1.to_ron().unwrap().into_bytes()).unwrap();
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        let mut mounted = MountedBindings::new(
            Arc::new(vfs),
            &[SHADER.into(), SUB.into(), "assets/ignored.txt".into()],
        );

        let mut world = World::new();
        world.insert_resource(ExtractedScene::default());
        let valid = world.spawn((
            MeshRenderer::default(),
            MeshSurfaceShaderRef { guid: None, path: SHADER.into() },
        )).id();
        let rejected = world.spawn((
            MeshRenderer::default(),
            MeshSurfaceShaderRef { guid: None, path: SUB.into() },
        )).id();

        mounted.sync(&mut world);
        let first_key = {
            let assignments = world.resource::<ExtractedScene>().surface_shaders.as_ref().expect("assigned");
            assert!(!assignments.contains_key(&rejected));
            assignments.get(&valid).expect("shader assigned").key()
        };
        assert_eq!(first_key, compiled.program.key());

        mount.insert(SUB, sub_v2.to_ron().unwrap().into_bytes()).unwrap();
        mounted.mounted_file(SUB);
        mounted.sync(&mut world);
        let second_key = world.resource::<ExtractedScene>().surface_shaders.as_ref()
            .and_then(|map| map.get(&valid))
            .expect("reloaded shader assigned")
            .key();
        assert_ne!(second_key, first_key);
    }
}

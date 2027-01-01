use super::MeshSurfaceShaderRef;
use me_asset::surface_shader::{Index, Program};
use me_ecs::{
    Entity, QueryState, World,
    bevy_ecs::{
        archetype::ArchetypeGeneration,
        change_detection::{DetectChanges, MAX_CHANGE_AGE, Tick},
        component::ComponentId,
        entity_disabling::DefaultQueryFilters,
        world::{Ref, WorldId},
    },
};
use me_render::{
    MeshRenderer,
    extract::{AuthoritativeScene, ExtractedScene, SurfaceShaderAssignments, apply_surface_shaders},
};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Arc};

type ShaderProbeQuery = QueryState<(Entity, Ref<'static, MeshSurfaceShaderRef>, Ref<'static, MeshRenderer>)>;

fn fold_entity_fingerprint(fp: &mut (u64, u64), entity: Entity) {
    let bits = entity.to_bits();
    fp.0 ^= bits;
    fp.1 = fp.1.wrapping_add(bits.wrapping_mul(0x9e37_79b9_7f4a_7c15));
}

fn opt_arc_ptr_eq<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}

fn query_matches_all(world: &World, shader: ComponentId, mesh: ComponentId) -> bool {
    let Some(filters) = world.get_resource::<DefaultQueryFilters>() else { return true; };
    !world.archetypes().iter().any(|arch| {
        arch.contains(shader)
            && arch.contains(mesh)
            && filters.disabling_ids().any(|id| arch.contains(id))
    })
}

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
    cached_assignments: Option<Arc<SurfaceShaderAssignments>>,
    cached_world: Option<WorldId>,
    cached_arch_gen: Option<ArchetypeGeneration>,
    cached_components: Option<(Option<ComponentId>, Option<ComponentId>)>,
    cached_change_tick: u32,
    cached_entity_count: usize,
    cached_entity_fingerprint: (u64, u64),
    probe_query: Option<ShaderProbeQuery>,
    dirty: bool,
    #[cfg(test)]
    publish_rebuilds: usize,
}

impl Bindings {
    pub fn sync(&mut self, world: &mut World, project: &Path, generation: u64) {
        if self.project != project || self.generation != generation {
            self.project = project.to_owned();
            self.generation = generation;
            self.reset();
        }
        self.publish(world, || Index::scan(project));
    }

    pub fn reset(&mut self) {
        self.programs.clear();
        self.cached_assignments = None;
        self.cached_world = None;
        self.cached_arch_gen = None;
        self.cached_components = None;
        self.cached_change_tick = 0;
        self.cached_entity_count = 0;
        self.cached_entity_fingerprint = (0, 0);
        self.probe_query = None;
        self.dirty = true;
    }

    pub fn sync_mounted(&mut self, world: &mut World, index: impl FnOnce() -> Result<Index, String>) {
        self.publish(world, index);
    }

    fn is_world_unchanged(&mut self, world: &mut World, ids: (Option<ComponentId>, Option<ComponentId>)) -> bool {
        if self.dirty
            || self.cached_world != Some(world.id())
            || self.cached_arch_gen != Some(world.archetypes().generation())
            || self.cached_components != Some(ids)
        {
            return false;
        }
        let (Some(shader), Some(mesh)) = ids else {
            return self.cached_entity_count == 0;
        };
        let this_tick = world.read_change_tick();
        if this_tick.get().wrapping_sub(self.cached_change_tick) >= MAX_CHANGE_AGE {
            return false;
        }
        let last_tick = Tick::new(self.cached_change_tick);
        let mut count = 0usize;
        let mut fp = (0u64, 0u64);
        if query_matches_all(world, shader, mesh) {
            let mut query = self.probe_query.take().unwrap_or_else(|| world.query());
            let mut unchanged = true;
            for (entity, shader_ref, mesh_ref) in query.iter(world) {
                count += 1;
                fold_entity_fingerprint(&mut fp, entity);
                if shader_ref.last_changed().is_newer_than(last_tick, this_tick)
                    || mesh_ref.added().is_newer_than(last_tick, this_tick)
                {
                    unchanged = false;
                    break;
                }
            }
            self.probe_query = Some(query);
            unchanged && count == self.cached_entity_count && fp == self.cached_entity_fingerprint
        } else {
            let mut unchanged = true;
            'outer: for archetype in world.archetypes().iter().filter(|row| row.contains(shader) && row.contains(mesh)) {
                for row in archetype.entities() {
                    count += 1;
                    fold_entity_fingerprint(&mut fp, row.id());
                    let Ok(live) = world.get_entity(row.id()) else { unchanged = false; break 'outer; };
                    let (Some(s_ticks), Some(m_ticks)) = (
                        live.get_change_ticks::<MeshSurfaceShaderRef>(),
                        live.get_change_ticks::<MeshRenderer>(),
                    ) else {
                        unchanged = false;
                        break 'outer;
                    };
                    if s_ticks.is_changed(last_tick, this_tick) || m_ticks.is_added(last_tick, this_tick) {
                        unchanged = false;
                        break 'outer;
                    }
                }
            }
            unchanged && count == self.cached_entity_count && fp == self.cached_entity_fingerprint
        }
    }

    fn sync_resources_fast(&self, world: &mut World) {
        let extracted_ok = world.get_resource::<ExtractedScene>()
            .is_none_or(|scene| opt_arc_ptr_eq(&scene.surface_shaders, &self.cached_assignments));
        let auth_ok = world.get_resource::<AuthoritativeScene>()
            .is_none_or(|_| opt_arc_ptr_eq(&AuthoritativeScene::get(world).surface_shaders, &self.cached_assignments));
        if !extracted_ok || !auth_ok {
            apply_surface_shaders(world, self.cached_assignments.clone());
        }
    }

    fn publish(&mut self, world: &mut World, build_index: impl FnOnce() -> Result<Index, String>) {
        let ids = (world.component_id::<MeshSurfaceShaderRef>(), world.component_id::<MeshRenderer>());
        if self.is_world_unchanged(world, ids) {
            self.sync_resources_fast(world);
            return;
        }
        #[cfg(test)]
        {
            self.publish_rebuilds += 1;
        }
        let mut assignments = SurfaceShaderAssignments::new();
        let mut build_index = Some(build_index);
        let mut index = None;
        let mut entity_count = 0usize;
        let mut entity_fingerprint = (0u64, 0u64);
        if let (Some(shader), Some(mesh)) = ids {
            for archetype in world.archetypes().iter().filter(|row| row.contains(shader) && row.contains(mesh)) {
                for row in archetype.entities() {
                    let entity = row.id();
                    let Ok(live) = world.get_entity(entity) else { continue };
                    let Some(binding) = live.get::<MeshSurfaceShaderRef>() else { continue };
                    entity_count += 1;
                    fold_entity_fingerprint(&mut entity_fingerprint, entity);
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
        let published = (!assignments.is_empty()).then(|| Arc::new(assignments));
        let prev_tick = if ids.0.is_some() && ids.1.is_some() {
            world.increment_change_tick().get()
        } else {
            world.read_change_tick().get()
        };
        let same_world = self.cached_world == Some(world.id())
            && self.cached_arch_gen == Some(world.archetypes().generation());
        if !same_world {
            self.probe_query = None;
        }
        self.cached_assignments = published.clone();
        self.cached_world = Some(world.id());
        self.cached_arch_gen = Some(world.archetypes().generation());
        self.cached_components = Some(ids);
        self.cached_change_tick = prev_tick;
        self.cached_entity_count = entity_count;
        self.cached_entity_fingerprint = entity_fingerprint;
        self.dirty = false;
        apply_surface_shaders(world, published);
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
    use std::time::Instant;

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

    #[test]
    fn bindings_sync_500_entities_steady_state_hits_cache_and_invalidates_on_change() {
        const SHADER_A: &str = "assets/shaders/A.wgsl";
        const SHADER_B: &str = "assets/shaders/B.wgsl";
        let make_src = |tint: [f32; 3]| {
            let graph = Graph {
                nodes: vec![
                    Node { id: 1, at: [0.0, 0.0], kind: Kind::Color(tint) },
                    Node { id: 2, at: [180.0, 0.0], kind: Kind::Tint },
                ],
                links: vec![Link { from: 1, to: 2, input: 0 }],
                ..Default::default()
            };
            compile_graph_with(&graph, None).unwrap()
        };
        let compiled_a = make_src([0.2, 0.5, 0.8]);
        let compiled_b = make_src([0.9, 0.2, 0.1]);

        let mount = Arc::new(MemoryMount::new());
        mount.insert(SHADER_A, compiled_a.source.as_bytes().to_vec()).unwrap();
        mount.insert(SHADER_B, compiled_b.source.as_bytes().to_vec()).unwrap();
        let mut vfs = Vfs::new();
        vfs.mount(0, mount);
        let mut mounted = MountedBindings::new(Arc::new(vfs), &[SHADER_A.into(), SHADER_B.into()]);

        let mut world = World::new();
        world.insert_resource(ExtractedScene::default());
        let mut entities = Vec::with_capacity(500);
        for _ in 0..500 {
            entities.push(world.spawn((
                MeshRenderer::default(),
                MeshSurfaceShaderRef { guid: None, path: SHADER_A.into() },
            )).id());
        }

        let cold_start = Instant::now();
        mounted.sync(&mut world);
        let cold_us = cold_start.elapsed().as_micros();
        assert_eq!(mounted.bindings.publish_rebuilds, 1);
        let baseline = Arc::clone(world.resource::<ExtractedScene>().surface_shaders.as_ref().expect("assigned"));
        assert_eq!(baseline.len(), 500);

        let steady_start = Instant::now();
        for _ in 0..100 {
            mounted.sync(&mut world);
            let current = world.resource::<ExtractedScene>().surface_shaders.as_ref().expect("assigned");
            assert!(Arc::ptr_eq(&baseline, current));
        }
        let steady_us = steady_start.elapsed().as_micros();
        assert_eq!(mounted.bindings.publish_rebuilds, 1);
        println!("Bindings::sync 500 entities: cold={cold_us}us, 100x steady={steady_us}us ({:.2}us/frame)", steady_us as f64 / 100.0);

        // External ExtractedScene replacement re-attaches cached Arc without rebuilding HashMap.
        world.insert_resource(ExtractedScene::default());
        mounted.sync(&mut world);
        assert_eq!(mounted.bindings.publish_rebuilds, 1);
        assert!(Arc::ptr_eq(&baseline, world.resource::<ExtractedScene>().surface_shaders.as_ref().unwrap()));

        // Mutating one entity's shader reference invalidates immediately even without incrementing change tick.
        let target = entities[250];
        world.get_mut::<MeshSurfaceShaderRef>(target).unwrap().path = SHADER_B.into();
        mounted.sync(&mut world);
        assert_eq!(mounted.bindings.publish_rebuilds, 2);
        let updated = world.resource::<ExtractedScene>().surface_shaders.as_ref().unwrap();
        assert!(!Arc::ptr_eq(&baseline, updated));
        assert_eq!(updated.get(&target).unwrap().key(), compiled_b.program.key());
        assert_eq!(updated.get(&entities[0]).unwrap().key(), compiled_a.program.key());

        // Subsequent frame returns to steady-state zero rebuild.
        let updated_arc = Arc::clone(updated);
        mounted.sync(&mut world);
        assert_eq!(mounted.bindings.publish_rebuilds, 2);
        assert!(Arc::ptr_eq(&updated_arc, world.resource::<ExtractedScene>().surface_shaders.as_ref().unwrap()));

        // Adding MeshRenderer to an existing entity with unchanged shader ref invalidates cleanly.
        let orphan = world.spawn(MeshSurfaceShaderRef { guid: None, path: SHADER_B.into() }).id();
        world.entity_mut(orphan).insert(MeshRenderer::default());
        mounted.sync(&mut world);
        assert_eq!(mounted.bindings.publish_rebuilds, 3);
        assert_eq!(world.resource::<ExtractedScene>().surface_shaders.as_ref().unwrap().len(), 501);

        // Despawning an entity invalidates cleanly.
        world.despawn(orphan);
        mounted.sync(&mut world);
        assert_eq!(mounted.bindings.publish_rebuilds, 4);
        assert_eq!(world.resource::<ExtractedScene>().surface_shaders.as_ref().unwrap().len(), 500);
    }

    #[test]
    fn bindings_sync_invalidates_when_disabled_swap_preserves_entity_count() {
        use me_ecs::bevy_ecs::entity_disabling::Disabled;
        const SHADER_A: &str = "assets/shaders/A.wgsl";
        const SHADER_B: &str = "assets/shaders/B.wgsl";
        let make_src = |tint: [f32; 3]| {
            let graph = Graph {
                nodes: vec![
                    Node { id: 1, at: [0.0, 0.0], kind: Kind::Color(tint) },
                    Node { id: 2, at: [180.0, 0.0], kind: Kind::Tint },
                ],
                links: vec![Link { from: 1, to: 2, input: 0 }],
                ..Default::default()
            };
            compile_graph_with(&graph, None).unwrap()
        };
        let compiled_a = make_src([0.2, 0.5, 0.8]);
        let compiled_b = make_src([0.9, 0.2, 0.1]);
        let mount = Arc::new(MemoryMount::new());
        mount.insert(SHADER_A, compiled_a.source.as_bytes().to_vec()).unwrap();
        mount.insert(SHADER_B, compiled_b.source.as_bytes().to_vec()).unwrap();
        let mut vfs = Vfs::new();
        vfs.mount(0, mount);
        let mut mounted = MountedBindings::new(Arc::new(vfs), &[SHADER_A.into(), SHADER_B.into()]);

        let mut world = World::new();
        world.insert_resource(ExtractedScene::default());
        let a = world.spawn((MeshRenderer::default(), MeshSurfaceShaderRef { guid: None, path: SHADER_A.into() })).id();
        let b = world.spawn((MeshRenderer::default(), MeshSurfaceShaderRef { guid: None, path: SHADER_B.into() }, Disabled)).id();
        mounted.sync(&mut world);
        assert_eq!(mounted.bindings.publish_rebuilds, 1);

        // Swap Disabled with unchanged count and unchanged archetype generation.
        world.entity_mut(a).insert(Disabled);
        world.entity_mut(b).remove::<Disabled>();
        // Directly invoke fingerprint check against a clean active-only probe as well.
        let mut fp_ab = (0u64, 0u64);
        fold_entity_fingerprint(&mut fp_ab, a);
        fold_entity_fingerprint(&mut fp_ab, b);
        let mut fp_ba = (0u64, 0u64);
        fold_entity_fingerprint(&mut fp_ba, b);
        fold_entity_fingerprint(&mut fp_ba, a);
        assert_eq!(fp_ab, fp_ba, "entity fingerprint must be order-independent");

        let mut fp_a = (0u64, 0u64);
        fold_entity_fingerprint(&mut fp_a, a);
        let mut fp_b = (0u64, 0u64);
        fold_entity_fingerprint(&mut fp_b, b);
        assert_ne!(fp_a, fp_b, "entity replacement must alter fingerprint");

        // Verify query_matches_all == true path detects entity swap when count is constant.
        let mut clean = World::new();
        clean.insert_resource(ExtractedScene::default());
        let c = clean.spawn((MeshRenderer::default(), MeshSurfaceShaderRef { guid: None, path: SHADER_A.into() })).id();
        let mut b_clean = MountedBindings::new(mounted.vfs.clone(), &[SHADER_A.into(), SHADER_B.into()]);
        b_clean.sync(&mut clean);
        assert_eq!(b_clean.bindings.publish_rebuilds, 1);
        let prev_fp = b_clean.bindings.cached_entity_fingerprint;
        clean.despawn(c);
        let d = clean.spawn((MeshRenderer::default(), MeshSurfaceShaderRef { guid: None, path: SHADER_B.into() })).id();
        // Force cached_change_tick ahead to prove fingerprint alone invalidates even without tick delta.
        b_clean.bindings.cached_change_tick = clean.read_change_tick().get();
        let ids = (clean.component_id::<MeshSurfaceShaderRef>(), clean.component_id::<MeshRenderer>());
        assert!(!b_clean.bindings.is_world_unchanged(&mut clean, ids), "fingerprint must reject swapped entity {d:?}");
        assert_ne!(prev_fp, { let mut fp = (0, 0); fold_entity_fingerprint(&mut fp, d); fp });

        // Bindings intentionally tracks Disabled entities via raw archetype iteration, so toggling Disabled
        // keeps the same {a, b} assignment map without requiring a rebuild.
        mounted.sync(&mut world);
        assert_eq!(mounted.bindings.publish_rebuilds, 1);

        // Replacing entity `a` while Disabled is present keeps count=2 and archetype generation identical,
        // and the fingerprint alone must invalidate `is_world_unchanged` even without a tick delta.
        let prev_disabled_fp = mounted.bindings.cached_entity_fingerprint;
        world.despawn(a);
        let replacement = world.spawn((MeshRenderer::default(), MeshSurfaceShaderRef { guid: None, path: SHADER_A.into() })).id();
        mounted.bindings.cached_change_tick = world.read_change_tick().get();
        let ids_disabled = (world.component_id::<MeshSurfaceShaderRef>(), world.component_id::<MeshRenderer>());
        assert!(!mounted.bindings.is_world_unchanged(&mut world, ids_disabled), "fingerprint must invalidate disabled-archetype swap");
        mounted.sync(&mut world);
        assert_eq!(mounted.bindings.publish_rebuilds, 2);
        assert_ne!(prev_disabled_fp, mounted.bindings.cached_entity_fingerprint);
        assert!(world.resource::<ExtractedScene>().surface_shaders.as_ref().unwrap().contains_key(&replacement));
    }
}

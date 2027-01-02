//! 3D particle preparation and zero-clone screen replanning for `Presentation`.

use super::{
    App, Arc, CanvasRuntime, CanvasScreenPresentation, ExtractedScene, ParticleDrawFrame3D,
    ParticleRuntime3D, ParticleSpritePolicy, PlayerScreenPlan, Presentation, SpriteAssets,
    SystemState, has_component,
};
#[cfg(any(test, feature = "qa-harness"))]
use super::ParticleReportCamera;

/// Reusable scratch state for per-frame 3D particle synchronization.
#[derive(Default)]
pub(super) struct Particle3DScratch {
    hierarchy: Option<SystemState<me_ecs::SceneHierarchy<'static, 'static>>>,
    inputs: Vec<(
        u64,
        u32,
        bool,
        me_vfx::ParticleSystem3D,
        Option<me_vfx::ParticleModules3D>,
        me_base::Mat4,
    )>,
}

impl Presentation {
    pub(super) fn prepare_particles_3d(&mut self, app: &mut App) -> Result<ParticleDrawFrame3D, String> {
        if !app.world.contains_resource::<ParticleRuntime3D>() {
            return Ok(ParticleDrawFrame3D::default());
        }
        if !has_component::<me_vfx::ParticleSystem3D>(&app.world) {
            if let Some(gpu_rt) = self.gpu_particles_3d.as_mut().filter(|rt| rt.has_active_emitters()) {
                gpu_rt.reset(0);
            }
            return Ok(ParticleDrawFrame3D::default());
        }
        let inputs = &mut self.particles_3d_scratch.inputs;
        inputs.clear();
        {
            let hierarchy_state = self
                .particles_3d_scratch
                .hierarchy
                .get_or_insert_with(|| SystemState::new(&mut app.world));
            let mut emitters = app.world.query::<(
                me_ecs::Entity,
                &me_vfx::ParticleSystem3D,
                Option<&me_vfx::ParticleModules3D>,
                Option<&me_ecs::HierarchyOrder>,
                Option<&me_ecs::WorldTransform>,
            )>();
            let hierarchy = hierarchy_state
                .get(&app.world)
                .expect("SceneHierarchy only reads optional components");
            inputs.extend(emitters.iter(&app.world).map(|(entity, config, modules, order, transform)| {
                (
                    entity.to_bits(),
                    order.map_or(u32::MAX, |o| o.0),
                    hierarchy.is_active(entity),
                    config.clone(),
                    modules.cloned(),
                    transform.map_or(me_base::Mat4::ZERO, me_ecs::WorldTransform::to_mat4),
                )
            }));
        }
        let gpu = &self.gpu;
        let gpu_rt = self.gpu_particles_3d.get_or_insert_with(|| {
            me_render::particle_3d_frame::GpuParticleRuntime3D::new(Arc::clone(gpu), 0, Default::default())
        });
        let renderer = &mut self.renderer;
        let assets = &mut self.assets;
        let project = &self.project;
        let owned_changed = app.world.resource_scope(
            |_, mut runtime: me_ecs::bevy_ecs::prelude::Mut<ParticleRuntime3D>| {
                let refs: Vec<_> = inputs
                    .iter()
                    .map(|(key, order, active, config, modules, world)| {
                        me_render::particle_3d_frame::EmitterSyncInput3D {
                            key: *key,
                            hierarchy_order: *order,
                            hierarchy_active: *active,
                            config,
                            modules: modules.as_ref(),
                            world_transform: *world,
                        }
                    })
                    .collect();
                gpu_rt.sync_and_step(gpu, &mut runtime, &refs, |reference| {
                    let assets = assets
                        .get_or_insert_with(|| SpriteAssets::open(project))
                        .as_mut()
                        .map_err(|error| error.clone())?;
                    assets.resolve(renderer, reference).map(|sprite| sprite.texture)
                })
            },
        )?;
        if owned_changed {
            me_vfx::sync_particle_simulation_3d(&mut app.world);
        }
        let simulation = app.world.resource::<ParticleRuntime3D>().simulation();
        let cpu_frame = if simulation.emitters().next().is_some() {
            ParticleDrawFrame3D::prepare_resolving(simulation, ParticleSpritePolicy::Player, |reference| {
                let assets = self
                    .assets
                    .get_or_insert_with(|| SpriteAssets::open(&self.project))
                    .as_mut()
                    .map_err(|error| error.clone())?;
                assets.resolve(&mut self.renderer, reference).map(|sprite| sprite.texture)
            })?
        } else {
            ParticleDrawFrame3D::default()
        };
        if gpu_rt.has_active_emitters() {
            let target_size = app
                .world
                .get_resource::<PlayerScreenPlan>()
                .and_then(|plan| plan.0.as_ref())
                .map(|screen| screen.plan.target().size)
                .or_else(|| {
                    app.world
                        .get_resource::<CanvasRuntime>()
                        .and_then(|c| c.frame().view())
                        .map(|v| [v.viewport.target_size[0].max(1), v.viewport.target_size[1].max(1)])
                })
                .unwrap_or([1280, 720]);
            let scene = app.world.resource::<ExtractedScene>();
            if let Some(cam) = self.renderer.frame_camera(scene, target_size) {
                let draws = gpu_rt.build_draws(gpu, cam.view, cam.view_proj);
                return Ok(cpu_frame.with_gpu_draws(draws));
            }
        }
        Ok(cpu_frame)
    }

    pub(super) fn replan_particle_screen(
        app: &mut App,
        frame: &mut ParticleDrawFrame3D,
    ) -> Option<Arc<CanvasScreenPresentation>> {
        // Canvas may already have built a 2D camera stack before the 3D draw frame was ready.
        let target = {
            let screen = app.world.get_resource::<PlayerScreenPlan>()?.0.as_ref()?;
            if frame.is_empty() || screen.plan.mode() != me_render::CameraStackMode2D::Stacked {
                return None;
            }
            screen.plan.target()
        };
        app.world.resource_scope(|world, mut scene: me_ecs::Mut<ExtractedScene>| {
            let previous = std::mem::replace(&mut scene.particle_draws_3d, std::mem::take(frame));
            let built = CanvasScreenPresentation::build(world, &scene, target);
            *frame = std::mem::replace(&mut scene.particle_draws_3d, previous);
            built
        })
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn particle_3d_cameras(
        &mut self,
        app: &mut App,
        target_size: [u32; 2],
    ) -> Result<Vec<ParticleReportCamera>, String> {
        let mut frame = self.prepare_particles_3d(app)?;
        let gpu_quads = self
            .gpu_particles_3d
            .as_mut()
            .filter(|rt| rt.has_active_emitters())
            .and_then(|rt| rt.read_stats_exact().ok())
            .map_or(0usize, |stats| stats.values().map(|c| c.quads as usize).sum());
        let replanned = Self::replan_particle_screen(app, &mut frame);
        let scene = app.world.resource::<ExtractedScene>();
        let camera_row = |entity: Option<me_ecs::Entity>, camera: me_render::ExtractedCamera| {
            let submitted_quads = if frame.is_empty() {
                0
            } else {
                let view = ExtractedScene {
                    camera,
                    active_camera: entity,
                    particle_draws_3d: frame.clone(),
                    ..scene.clone()
                };
                self.renderer
                    .frame_camera(&view, target_size)
                    .map_or(0, |camera| frame.submitted_quads_for_frame(&camera))
                    + gpu_quads
            };
            ParticleReportCamera {
                entity_id: entity.and_then(|entity| me_scene::scene_record_id(&app.world, entity)),
                submitted_quads,
            }
        };
        if let Some(screen) = replanned.as_deref().or_else(|| {
            app.world
                .get_resource::<PlayerScreenPlan>()
                .and_then(|plan| plan.0.as_deref())
        }) {
            return Ok(screen
                .plan
                .members()
                .iter()
                .map(|member| camera_row(member.entity(), member.extracted_camera()))
                .collect());
        }
        Ok(vec![camera_row(scene.active_camera, scene.camera)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::{LocalTransform, WorldTransform};
    use me_render::{Camera3D, CameraProjection, CameraStack2D, CameraStackOverlay2D, CameraStackTarget2D, RuntimeEntityBinding};

    #[test]
    fn replan_particle_screen_swaps_and_restores_frame_without_cloning() {
        let mut app = crate::new_player_app(true);
        let ortho = Camera3D {
            projection: CameraProjection::Orthographic,
            orthographic_size: 4.5,
            ..Default::default()
        };
        let base_cam = app
            .world
            .spawn((
                ortho,
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
            ))
            .id();
        let overlay_cam = app
            .world
            .spawn((
                ortho,
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
            ))
            .id();
        app.world.entity_mut(base_cam).insert(CameraStack2D {
            overlays: vec![CameraStackOverlay2D {
                camera: RuntimeEntityBinding::Entity { entity: overlay_cam, stable_id: 2 },
                layer_mask: u32::MAX,
            }],
            ..Default::default()
        });
        app.world.init_resource::<ExtractedScene>();
        app.world.resource_mut::<ExtractedScene>().active_camera = Some(base_cam);
        let target = CameraStackTarget2D {
            size: [320, 180],
            max_texture_side: 4096,
            has_depth: false,
        };
        let initial_plan = app
            .world
            .resource_scope(|world, scene: me_ecs::Mut<ExtractedScene>| {
                CanvasScreenPresentation::build(world, &scene, target)
            })
            .expect("stacked camera plan");
        app.world.insert_resource(PlayerScreenPlan(Some(initial_plan)));

        let mut frame = ParticleDrawFrame3D::default().with_pending_gpu_draws();
        assert!(!frame.is_empty());
        let replanned = Presentation::replan_particle_screen(&mut app, &mut frame);
        assert!(replanned.is_some());
        assert!(app.world.resource::<ExtractedScene>().particle_draws_3d.is_empty());
        assert!(!frame.is_empty(), "swapped 3D particle draw frame must be restored intact");
    }
}

//! Evidence from the live Player session and its prepared 3D draw frame.

use crate::presentation::HEADLESS_FORMAT;
use me_ecs::{Entity, World};
use me_gpu::GpuDevice;
use me_vfx::{ParticleDiagnostic3D, ParticleRuntime3D};
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
pub(crate) struct Report<'a> {
    schema_version: u32,
    host: &'static str,
    scene: Option<&'a Path>,
    fixed_dt: f64,
    adapter: String,
    backend: String,
    driver: String,
    driver_info: String,
    format: String,
    width: u32,
    height: u32,
    frames: Vec<Frame>,
}

#[derive(Serialize)]
struct Frame {
    frame: u64,
    emitters: Vec<Emitter>,
    cameras: Vec<Camera>,
}

#[derive(Serialize)]
struct Emitter {
    entity_id: u64,
    seed: Option<u32>,
    fixed_step: u64,
    requested: u64,
    spawned: u64,
    expired: u64,
    invalid: u64,
    dropped_capacity: u64,
    alive: usize,
    diagnostic: Option<Diagnostic>,
    particles: Vec<Particle>,
}

#[derive(Serialize)]
struct Diagnostic {
    code: &'static str,
    message: String,
}

#[derive(Serialize)]
struct Particle {
    ordinal: u64,
    center: [f32; 3],
    color: [f32; 4],
    size: f32,
    age_ticks: u64,
    life_ticks: u64,
}

#[derive(Serialize)]
pub(crate) struct Camera {
    pub entity_id: Option<u64>,
    pub submitted_quads: usize,
}

impl<'a> Report<'a> {
    pub(crate) fn new(world: &World, gpu: &GpuDevice, scene: Option<&'a Path>, [width, height]: [u32; 2]) -> Result<Self, String> {
        let fixed_dt = world.get_resource::<ParticleRuntime3D>().ok_or("missing Player ParticleRuntime3D")?.simulation().fixed_dt();
        let info = gpu.adapter.get_info();
        Ok(Self { schema_version: 1, host: "player", scene, fixed_dt, adapter: info.name, backend: format!("{:?}", info.backend),
            driver: info.driver, driver_info: info.driver_info, format: format!("{HEADLESS_FORMAT:?}"), width, height, frames: Vec::new() })
    }

    pub(crate) fn sample(&mut self, world: &World, expected_step: u64, cameras: Vec<Camera>) -> Result<(), String> {
        let simulation = world.get_resource::<ParticleRuntime3D>().ok_or("missing Player ParticleRuntime3D")?.simulation();
        let frame = simulation.fixed_step();
        if frame != expected_step { return Err(format!("--particles-3d-report expected fixed step F{expected_step}, got F{frame}")); }
        let mut emitters = Vec::new();
        for emitter in simulation.emitters() {
            let entity_id = Entity::try_from_bits(emitter.key).and_then(|entity| me_scene::scene_record_id(world, entity))
                .ok_or_else(|| format!("--particles-3d-report F{frame}: emitter {} has no persistent scene entity ID", emitter.key))?;
            let stats = emitter.stats;
            let diagnostic = emitter.diagnostic.map(|diagnostic| Diagnostic {
                code: match diagnostic {
                    ParticleDiagnostic3D::InvalidParameters(_) => "InvalidParameters",
                    ParticleDiagnostic3D::InvalidTransform => "InvalidTransform",
                    ParticleDiagnostic3D::NonFiniteState => "NonFiniteState",
                },
                message: diagnostic.to_string(),
            });
            let particles = emitter.particles().map(|particle| Particle { ordinal: particle.ordinal, center: particle.center.to_array(), color: particle.color,
                size: particle.size, age_ticks: particle.age_ticks, life_ticks: particle.life_ticks }).collect();
            emitters.push(Emitter { entity_id, seed: emitter.actual_seed, fixed_step: emitter.fixed_step,
                requested: stats.requested, spawned: stats.spawned, expired: stats.expired, invalid: stats.invalid,
                dropped_capacity: stats.dropped_capacity, alive: stats.alive, diagnostic, particles });
        }
        emitters.sort_unstable_by_key(|emitter| emitter.entity_id);
        self.frames.push(Frame { frame, emitters, cameras });
        Ok(())
    }

    pub(crate) fn write(&self, path: &Path) -> Result<(), String> {
        let file = std::fs::File::create(path).map_err(|error| format!("create --particles-3d-report {}: {error}", path.display()))?;
        let mut writer = std::io::BufWriter::new(file);
        serde_json::to_writer(&mut writer, self).map_err(|error| format!("write --particles-3d-report {}: {error}", path.display()))?;
        use std::io::Write;
        writer.flush().map_err(|error| format!("flush --particles-3d-report {}: {error}", path.display()))
    }
}

pub(crate) fn prepare_output(path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() => return Err(format!("--particles-3d-report expects a regular .json file: {}", path.display())),
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(format!("inspect --particles-3d-report {}: {error}", path.display())),
        _ => {}
    }
    crate::create_output_parent(path).map_err(|error| format!("--particles-3d-report: {error}"))
}

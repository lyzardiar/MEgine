use super::plan::{Archive, Frame, Manifest, Target};
use crate::{begin_player_session, canvas::PlayerCanvas, canvas_events::CanvasEvent, end_player_session, load_app, presentation::{HEADLESS_FORMAT, Presentation}};
use me_app::App;
use me_asset::{ModelSource, gltf_skin::CookedGltfModel};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, SceneRecordId, World};
use me_gpu::GpuDevice;
use me_project::{Project, Role};
use me_render::{Camera3D, CameraProjection, LodGroup, MeshRenderer, PointLight, RenderPipelineAsset, SceneRenderer, ShadowResolution};
use std::{collections::{HashMap, HashSet}, fs::File, io::Read, path::{Path, PathBuf}, sync::Arc};

const HISTORY: &str = "assets/static-mesh-lod-group-history";
const UNAVAILABLE_MESH: u32 = u32::MAX;

pub(super) struct Session {
    pub app: App,
    pub canvas: PlayerCanvas,
    pub presentation: Presentation,
    pub scene: PathBuf,
    group: Option<Entity>,
    camera: Entity,
    members: Vec<MeshBinding>,
    local_light: Option<Entity>,
}

struct MeshBinding {
    member: Entity,
    consumers: Vec<Entity>,
    name: String,
    path: String,
    model: Arc<CookedGltfModel>,
    resident: bool,
}

impl Session {
    pub fn open(project: &Path, manifest: &Manifest, archive: Archive, size: [u32; 2], gpu: &Arc<GpuDevice>) -> Result<Self, String> {
        let history = manifest.legacy_project.as_deref().unwrap_or(Path::new(HISTORY));
        let (root, scene) = match archive {
            Archive::Counting => (project, manifest.counting_scene.as_path()),
            Archive::ReopenedRon => (project, manifest.reopened_ron.as_deref().ok_or("project manifest lacks reopened RON")?),
            Archive::ReopenedBin => (project, manifest.reopened_bin.as_deref().ok_or("project manifest lacks reopened BIN")?),
            Archive::LegacyRon => (history, manifest.legacy_ron.as_deref().unwrap_or(Path::new("assets/scenes/Legacy41.mscene.ron"))),
            Archive::LegacyBin => (history, manifest.legacy_bin.as_deref().unwrap_or(Path::new("assets/scenes/Legacy41.mscene.bin"))),
        };
        let project = Project::open(root).map_err(|error| error.to_string())?;
        let relative = if scene.is_absolute() {
            scene.strip_prefix(&project.root).map_err(|_| format!("scene is outside project: {}", scene.display()))?
        } else { scene };
        let location = project.scene(Some(relative), Role::Player, true).map_err(|error| error.to_string())?;
        let scene = location.absolute;
        if let Some(expected) = manifest.archives.iter().find(|entry| entry.path == location.relative)
            && super::fingerprint(&scene)? != expected.blake3
        { return Err(format!("archive fingerprint differs from Editor manifest: {}", scene.display())); }
        if archive == Archive::LegacyBin {
            let mut magic = [0; 8];
            File::open(&scene).and_then(|mut file| file.read_exact(&mut magic)).map_err(|error| format!("read legacy header: {error}"))?;
            if &magic != b"MSCENE41" { return Err("the legacy BIN must be the MSCENE41 baseline".into()); }
        }
        let mut app = load_app(&project.root, Some(&scene), true)?;
        if !archive.legacy() { app.world.insert_resource(RenderPipelineAsset { additional_light_shadows: false,
            main_light_shadow_resolution: ShadowResolution::Res1024, ..Default::default() }); }
        let canvas = PlayerCanvas::new(&mut app, size[0], size[1], 1.0, gpu.device.limits().max_texture_dimension_2d)?;
        begin_player_session(&mut app, &project.root, Some(project.manifest.script_entry))?;
        let mut presentation = Presentation::new(&mut app, Arc::clone(gpu), HEADLESS_FORMAT, &project.root, None)?;
        me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut app.world);
        me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
        let camera = if let Some(id) = manifest.camera.filter(|_| !archive.legacy()) { entity(&mut app.world, id)? } else {
            app.world.query::<(Entity, &Camera3D)>().iter(&app.world).find_map(|(entity, camera)| camera.active.then_some(entity))
                .ok_or("LOD project has no active Camera3D")?
        };
        let group = if archive.legacy() {
            if app.world.query::<&LodGroup>().iter(&app.world).next().is_some() { return Err("legacy scene unexpectedly contains LODGroup".into()); }
            None
        } else { Some(entity(&mut app.world, manifest.group)?) };
        let members = if group.is_some() { load_meshes(&mut app.world, &project.root, manifest)? } else { Vec::new() };
        bind_meshes(&mut app.world, presentation.scene_renderer(), &members)?;
        canvas.refresh(&mut app);
        Ok(Self { app, canvas, presentation, scene, group, camera, members, local_light: None })
    }

    pub fn advance(&mut self, frame: &Frame) -> Result<(), String> {
        let translation = frame.changes.group_translation.or(frame.group_translation);
        let scale = frame.changes.scale.or(frame.scale);
        let rotation = frame.changes.rotation;
        if let Some(group) = self.group {
            let mut transform = self.app.world.get_mut::<LocalTransform>(group).ok_or("LOD group has no transform")?;
            if let Some(value) = translation { transform.translation = value; }
            if let Some(value) = scale { transform.scale = value; }
            if let Some(value) = rotation { transform.rotation = value; }
        } else if translation.is_some() || scale.is_some() || rotation.is_some() { return Err("LOD group changes require a grouped archive".into()); }
        let mut residency_changed = false;
        for change in &frame.changes.members {
            let mesh = self.members.get_mut(change.level).ok_or_else(|| format!("missing LOD member at level {}", change.level))?;
            if let Some(resident) = change.resident { residency_changed |= mesh.resident != resident; mesh.resident = resident; }
            let mut renderer = self.app.world.get_mut::<MeshRenderer>(mesh.member).ok_or("missing member MeshRenderer")?;
            if let Some(enabled) = change.enabled { renderer.enabled = enabled; }
            if let Some(mode) = change.cast_shadows { renderer.cast_shadows = mode.mode(); }
        }
        if residency_changed {
            let renderer = self.presentation.scene_renderer();
            renderer.clear_custom_assets();
            bind_meshes(&mut self.app.world, renderer, &self.members)?;
        }
        if let Some(active) = frame.changes.local_light { self.local_light(active)?; }
        if let Some(depth) = frame.depth.or_else(|| (frame.target == Target::Scene).then_some(8.0)) {
            let half_height = frame.half_height.or_else(|| (frame.target == Target::Scene).then_some(4.0));
            self.set_camera(frame.target, depth, half_height)?;
        }
        if self.canvas.target_size() != frame.viewport {
            self.canvas.apply_frame(&mut self.app, vec![CanvasEvent::Resize(frame.viewport[0], frame.viewport[1])], 0.0, &[], None)?;
        }
        self.canvas.tick_fixed_preparing_canvas(&mut self.app, |app| { self.presentation.sync_canvas_mask_assets(app); });
        Ok(())
    }

    pub fn camera(&self) -> Result<(Camera3D, LocalTransform), String> {
        let world = &self.app.world;
        Ok((*world.get::<Camera3D>(self.camera).ok_or("missing Camera3D")?, *world.get::<LocalTransform>(self.camera).ok_or("missing camera transform")?))
    }

    pub fn restore_camera(&mut self, (camera, transform): (Camera3D, LocalTransform)) {
        self.app.world.entity_mut(self.camera).insert((camera, transform));
        self.canvas.refresh(&mut self.app);
    }

    pub fn set_camera(&mut self, target: Target, depth: f64, half_height: Option<f64>) -> Result<(), String> {
        let (mut camera, mut transform) = self.camera()?;
        camera.projection = if target == Target::Scene || half_height.is_some() { CameraProjection::Orthographic } else { CameraProjection::Perspective };
        if let Some(half_height) = half_height { camera.orthographic_size = half_height as f32; }
        let origin_z = self.group.and_then(|group| self.app.world.get::<LocalTransform>(group)).map_or(0.0, |transform| transform.translation[2]);
        transform.translation = [0.0, 0.0, depth as f32 + origin_z];
        self.app.world.entity_mut(self.camera).insert((camera, transform));
        Ok(())
    }

    fn local_light(&mut self, active: bool) -> Result<(), String> {
        let light = if let Some(light) = self.local_light { light } else {
            let world = &mut self.app.world;
            let existing = world.query::<(Entity, &SceneRecordId)>().iter(world).find_map(|(entity, id)| (id.0 == 23).then_some(entity));
            let light = existing.unwrap_or_else(|| world.spawn((SceneRecordId(23), LocalTransform::from_translation(Vec3::new(0.0, 3.0, 0.0)))).id());
            if world.get::<LocalTransform>(light).is_none() { return Err("entity #23 has no fixture light transform".into()); }
            self.local_light = Some(light);
            light
        };
        if active { self.app.world.entity_mut(light).insert(PointLight { color: [1.0; 3], intensity: 8.0, range: 16.0 }); }
        else { self.app.world.entity_mut(light).remove::<PointLight>(); }
        self.app.world.resource_mut::<RenderPipelineAsset>().additional_light_shadows = active;
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) { end_player_session(&mut self.app); }
}

fn entity(world: &mut World, id: u64) -> Result<Entity, String> {
    world.query::<(Entity, &SceneRecordId)>().iter(world).find_map(|(entity, record)| (record.0 == id).then_some(entity))
        .ok_or_else(|| format!("scene has no entity #{id}"))
}

fn load_meshes(world: &mut World, project: &Path, manifest: &Manifest) -> Result<Vec<MeshBinding>, String> {
    let mut by_slot = HashMap::<u32, Vec<Entity>>::new();
    for (entity, renderer) in world.query::<(Entity, &MeshRenderer)>().iter(world) { by_slot.entry(renderer.mesh_id).or_default().push(entity); }
    let mut used = HashSet::new();
    let mut bindings = Vec::new();
    for entry in &manifest.members {
        let member = entity(world, entry.stable_id)?;
        let slot = world.get::<MeshRenderer>(member).ok_or_else(|| format!("entity #{} has no MeshRenderer", entry.stable_id))?.mesh_id;
        if entry.mesh_id.is_some_and(|mesh_id| mesh_id != slot) { return Err(format!("archived mesh slot for #{} disagrees with manifest", entry.stable_id)); }
        if !used.insert(slot) { return Err(format!("LOD assets share archived mesh slot {slot}")); }
        let source = ModelSource::from_file(project, &project.join(&entry.mesh))?;
        let model = me_scene::skinning_3d::load_gltf_import(world, project, &source, 0)?;
        if entry.index_count.is_some_and(|index_count| index_count != model.mesh.indices.len()) {
            return Err(format!("imported index count for #{} disagrees with manifest", entry.stable_id));
        }
        let name = entry.mesh.file_stem().and_then(|name| name.to_str()).ok_or("LOD mesh filename is invalid")?.to_owned();
        bindings.push(MeshBinding { member, consumers: by_slot.remove(&slot).unwrap_or_default(), name, path: source.relative, model, resident: true });
    }
    Ok(bindings)
}

fn bind_meshes(world: &mut World, renderer: &mut SceneRenderer, bindings: &[MeshBinding]) -> Result<(), String> {
    for mesh in bindings {
        let slot = if mesh.resident {
            renderer.upload_named_mesh(&mesh.name, Some(mesh.path.clone()), &mesh.model.mesh).ok_or_else(|| format!("upload {} failed", mesh.path))?
        } else { UNAVAILABLE_MESH };
        for &entity in &mesh.consumers {
            world.get_mut::<MeshRenderer>(entity).ok_or("mesh consumer lost its MeshRenderer")?.mesh_id = slot;
        }
    }
    Ok(())
}

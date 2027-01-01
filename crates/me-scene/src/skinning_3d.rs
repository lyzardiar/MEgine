//! Scene-owned glTF resolution, rig assembly and per-instance playback.

use bevy_ecs::{prelude::*, system::SystemState};
use me_anim::{AimConstraint3D, AnimationClip, AnimationLayers3D, AnimatorController, AnimatorStateMachine, CurveInterpMode, Joint, JointChannel, JointPose, JointTrack, RootMotion3D, Skeleton, SkinBindPose3D, SkinMatrices, SkinMatrixGpu, SkinPlayback3D, TwoBoneIk3D};
use me_asset::gltf_skin::{CookedAnimChannel, CookedAnimClip, CookedAnimInterpolation, CookedGltfModel, CookedSkin};
#[cfg(feature = "gltf-import")]
use me_asset::gltf_skin::{cached_cook_gltf_model, reimport_gltf_model};
use me_asset::{CookCache, ModelAssetIndex, ModelSource};
use me_base::{AssetGuid, Mat4, Quat, Vec3};
use me_ecs::SceneHierarchy;
use me_platform::Vfs;
use me_render::{MeshRenderer, SceneRenderer, SkinMeshKey, SkinnedMesh3D};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::Arc};

#[cfg(all(feature = "script", feature = "animation"))]
pub(crate) mod events;
#[cfg(all(feature = "physics-3d", feature = "animation"))]
pub(crate) mod foot_ik;
mod rig;
mod rig_compile;
mod sync;

pub use rig::{RigAim3D, RigBindingDiagnostic3D, RigChoices3D, RigClipChoice3D, RigJointChoice3D, RigPreview3D, RigPreviewCache3D, RigPreviewError3D, preview_rig_3d, rig_choices_3d, set_runtime_aim_3d, set_runtime_foot_ik_weight_3d, set_runtime_rig_constraint_weight_3d, validate_rig_bindings_3d};
pub(crate) use rig::{set_animator_controller_layer_weight, set_runtime_layer_weight, validate_rig_bindings_for_skin_3d};

pub const UNRESOLVED_MESH: u32 = u32::MAX;
const CACHE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// The glTF cooker produces one combined geometry for all static meshes and primitives.
/// The asset identifies that whole geometry. A renderer slot is only a residency detail.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct StaticMesh3D {
    #[serde(default)]
    pub model_guid: Option<AssetGuid>,
    pub model_path: String,
}

impl From<&ModelSource> for StaticMesh3D {
    fn from(source: &ModelSource) -> Self {
        Self { model_guid: source.guid, model_path: source.relative.clone() }
    }
}

#[derive(Component, Clone, Debug)]
pub struct ImportedGltfMesh {
    pub source_file: String,
    pub triangle_count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedSkinnedMesh3D {
    pub enabled: bool,
    pub model_guid: Option<AssetGuid>,
    pub model_path: String,
    pub skin_index: u32,
    pub clip_name: String,
    pub playing: bool,
    pub looping: bool,
    pub speed: f32,
    pub initial_time: f32,
}

impl Default for SerializedSkinnedMesh3D {
    fn default() -> Self { Self::from(&SkinnedMesh3D::default()) }
}

impl From<&SkinnedMesh3D> for SerializedSkinnedMesh3D {
    fn from(value: &SkinnedMesh3D) -> Self {
        Self { enabled: value.enabled, model_guid: value.model_guid, model_path: value.model_path.clone(),
            skin_index: value.skin_index, clip_name: value.clip_name.clone(), playing: value.playing,
            looping: value.looping, speed: value.speed, initial_time: value.initial_time }
    }
}

impl From<&SerializedSkinnedMesh3D> for SkinnedMesh3D {
    fn from(value: &SerializedSkinnedMesh3D) -> Self {
        Self { enabled: value.enabled, model_guid: value.model_guid, model_path: value.model_path.clone(),
            skin_index: value.skin_index, clip_name: value.clip_name.clone(), playing: value.playing,
            looping: value.looping, speed: value.speed, initial_time: value.initial_time }
    }
}

#[derive(Clone, Debug, thiserror::Error)]
#[error("{code}: entity {stable_id}, model {model_guid:?} ({path}): {detail}")]
pub struct SkinningIssue {
    pub stable_id: u64,
    pub model_guid: Option<AssetGuid>,
    pub path: String,
    pub code: String,
    pub detail: String,
    pub fatal: bool,
}

#[derive(Component)]
struct Assembly {
    static_model: bool,
    binding: SkinnedMesh3D,
    key: Option<SkinMeshKey>,
    issues: Vec<SkinningIssue>,
    controller_bound: bool,
}

struct Model {
    source: ModelSource,
    cooked: Result<Arc<CookedGltfModel>, String>,
    gpu: Option<(u32, bool)>,
    checked_static_pass: u64,
    deferred_static_pass: u64,
}

type IssueKey = (u64, Option<AssetGuid>, String);

struct MountedModels {
    vfs: Arc<Vfs>,
    index: ModelAssetIndex,
}

#[derive(Resource, Default)]
struct Assets {
    project: PathBuf,
    index: Option<Result<ModelAssetIndex, String>>,
    mounted: Option<MountedModels>,
    models: HashMap<SkinMeshKey, Model>,
    reported: HashSet<IssueKey>,
    pending: Vec<SkinningIssue>,
    clear_renderer: bool,
    static_pass: u64,
}

fn use_project(world: &mut World, project: &Path) {
    let mut assets = world.get_resource_or_init::<Assets>();
    if assets.mounted.is_none() && assets.project == project { return; }
    let clear_renderer = assets.clear_renderer || assets.models.values().any(|model| model.gpu.is_some());
    *assets = Assets { project: project.to_owned(), clear_renderer, ..Default::default() };
    invalidate_model_instances(world);
}

/// Call on document replacement. The next renderer sync releases the previous scene's uploads.
pub fn replace_skinning_document(world: &mut World, project: &Path) {
    let mut assets = world.get_resource_or_init::<Assets>();
    let clear_renderer = assets.clear_renderer || assets.models.values().any(|model| model.gpu.is_some());
    *assets = Assets { project: project.to_owned(), clear_renderer, ..Default::default() };
    invalidate_model_instances(world);
}

/// A legacy scene has already cleared and repopulated its renderer.
pub fn clear_skinning_document(world: &mut World) {
    world.remove_resource::<Assets>();
    invalidate_model_instances(world);
}

pub fn skinning_project(world: &World) -> Option<&Path> {
    world.get_resource::<Assets>().filter(|assets| assets.mounted.is_none()).map(|assets| assets.project.as_path())
}

pub fn gltf_cook_cache(path: &Path) -> Result<CookCache, String> {
    CookCache::new(path, CACHE_BYTES).map_err(|error| error.to_string())
}

#[cfg(feature = "gltf-import")]
fn cook(source: &ModelSource, project: &Path, skin_index: u32, force: bool) -> Result<Arc<CookedGltfModel>, String> {
    let cache = gltf_cook_cache(&project.join("Library/Cache"))?;
    let bake = if force { reimport_gltf_model } else { cached_cook_gltf_model };
    bake(&cache, &source.path, skin_index).map(Arc::new).map_err(|error| error.to_string())
}

#[cfg(not(feature = "gltf-import"))]
fn cook(_source: &ModelSource, _project: &Path, _skin_index: u32, _force: bool) -> Result<Arc<CookedGltfModel>, String> {
    Err("glTF import support is disabled in this build".into())
}

fn mesh_key(source: &ModelSource, skin_index: u32) -> SkinMeshKey {
    SkinMeshKey::new(source.guid, &source.relative, skin_index)
}

pub fn load_gltf_import(world: &mut World, project: &Path, source: &ModelSource, skin_index: u32) -> Result<Arc<CookedGltfModel>, String> {
    use_project(world, project);
    let assets = &mut *world.resource_mut::<Assets>();
    let key = mesh_key(source, skin_index);
    if let Some(model) = assets.models.get(&key).filter(|model| model.source.path == source.path && model.cooked.is_ok()) {
        return model.cooked.clone();
    }
    cook(source, project, skin_index, false)
}

/// Prime the same assembly path used when restoring scene archives.
pub fn stage_gltf_import(world: &mut World, project: &Path, source: &ModelSource, skin_index: u32, cooked: Arc<CookedGltfModel>) {
    use_project(world, project);
    let assets = &mut *world.resource_mut::<Assets>();
    let key = mesh_key(source, skin_index);
    if assets.models.get(&key).is_some_and(|entry| entry.source.path == source.path && entry.cooked.as_ref().is_ok_and(|model| Arc::ptr_eq(model, &cooked))) { return; }
    assets.index = None;
    assets.models.insert(key.clone(), Model { source: source.clone(), cooked: Ok(cooked), gpu: None, checked_static_pass: 0, deferred_static_pass: 0 });
    let affected: Vec<_> = world.query::<(Entity, &SkinnedMesh3D, &Assembly)>().iter(world)
        .filter(|(_, binding, assembly)| assembly.key.as_ref() == Some(&key) || binding.skin_index == skin_index
            && (source.guid.is_some_and(|guid| binding.model_guid == Some(guid)) || binding.model_path == source.relative))
        .map(|(entity, _, _)| entity).collect();
    for entity in affected { invalidate_skinning_instance(world, entity); }
}

pub fn imported_skin_binding(source: &ModelSource, skin_index: u32, model: &CookedGltfModel) -> Option<SerializedSkinnedMesh3D> {
    let skin = model.skin.as_ref()?;
    let clip_name = skin.as_ref().ok().and_then(|skin| skin.clips.first()).map_or_else(String::new, |clip| clip.name.clone());
    Some(SerializedSkinnedMesh3D { model_guid: source.guid, model_path: source.relative.clone(), skin_index, clip_name, ..Default::default() })
}

pub(crate) fn invalidate_static_mesh(entity: &mut EntityWorldMut<'_>) {
    if entity.get::<Assembly>().is_some_and(|assembly| assembly.static_model) {
        entity.remove::<Assembly>();
    }
}

/// CPU weights of the exact glTF mesh currently bound to this scene instance.
pub fn resident_pick_weights(world: &World, entity: Entity, mesh_id: u32) -> Option<&[me_asset::gltf_skin::SkinVertexData]> {
    let key = world.get::<Assembly>(entity)?.key.as_ref()?;
    let model = world.get_resource::<Assets>()?.models.get(key)?;
    if model.gpu != Some((mesh_id, false)) { return None; }
    Some(&model.cooked.as_ref().ok()?.skin.as_ref()?.as_ref().ok()?.vertices)
}

pub fn skinning_issues(world: &World, entity: Entity) -> &[SkinningIssue] {
    world.get::<Assembly>(entity).map_or(&[], |assembly| &assembly.issues)
}

pub fn take_skinning_issues(world: &mut World) -> Vec<SkinningIssue> {
    world.get_resource_mut::<Assets>().map_or_else(Vec::new, |mut assets| std::mem::take(&mut assets.pending))
}

/// After editing the optional controller graph, resample its authored state without ticking.
pub fn invalidate_skinning_instance(world: &mut World, entity: Entity) {
    if world.get::<AimConstraint3D>(entity).is_some() {
        world.entity_mut(entity).remove::<AimConstraint3D>();
        rig::resample_modifiers(world, entity);
    }
    if let Ok(mut entity) = world.get_entity_mut(entity) {
        entity.remove::<Assembly>();
        rig::clear_authored_rig(&mut entity);
    }
}

fn invalidate_model_instances(world: &mut World) {
    let entities: Vec<_> = world.query_filtered::<Entity, With<Assembly>>().iter(world).collect();
    for entity in entities { invalidate_skinning_instance(world, entity); }
}

pub fn restart_skinning_3d(world: &mut World, project: &Path) {
    invalidate_model_instances(world);
    sync_skinning_3d(world, project, None);
}

pub fn reimport_skinning_model(world: &mut World, project: &Path, renderer: &mut SceneRenderer, source: &ModelSource) -> Result<(), String> {
    use_project(world, project);
    let affected: Vec<_> = world.query::<(Entity, &SkinnedMesh3D, Option<&Assembly>)>().iter(world)
        .filter(|(_, binding, assembly)| {
            source.guid.is_some_and(|guid| binding.model_guid == Some(guid)) || binding.model_path == source.relative
                || assembly.and_then(|assembly| assembly.key.as_ref()).is_some_and(|key| *key == mesh_key(source, binding.skin_index))
        }).map(|(entity, binding, _)| (entity, binding.skin_index)).collect();
    let mut indices: Vec<_> = affected.iter().map(|(_, index)| *index).chain([0]).collect();
    indices.sort_unstable();
    indices.dedup();
    let models = indices.into_iter().map(|index| {
        cook(source, project, index, true).map(|cooked| (mesh_key(source, index), cooked))
    }).collect::<Result<Vec<_>, _>>()?;
    if world.resource::<Assets>().clear_renderer {
        sync_skinning_3d(world, project, Some(renderer));
    }
    let name = source.path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("Model");
    let meshes = renderer.reimport_model_geometry(&models, name, &source.relative)?;
    let models = models.into_iter().zip(meshes).map(|((key, cooked), id)| {
        (key, Model { source: source.clone(), cooked: Ok(cooked), gpu: Some((id, false)), checked_static_pass: 0, deferred_static_pass: 0 })
    });
    let mut assets = world.resource_mut::<Assets>();
    assets.index = None;
    assets.models.extend(models);
    for (entity, _) in affected { invalidate_skinning_instance(world, entity); }
    let static_instances: Vec<_> = world.query::<(Entity, &StaticMesh3D)>().iter(world)
        .filter(|(_, binding)| source.guid.is_some_and(|guid| binding.model_guid == Some(guid)) || binding.model_path == source.relative)
        .map(|(entity, _)| entity).collect();
    for entity in static_instances { invalidate_skinning_instance(world, entity); }
    sync_skinning_3d(world, project, Some(renderer));
    Ok(())
}

/// Prepare CPU rigs and optionally make the corresponding geometry resident. Returns whether ECS
/// presentation changed and needs re-extraction. An unchanged instance keeps its running clock.
pub fn sync_skinning_3d(world: &mut World, project: &Path, renderer: Option<&mut SceneRenderer>) -> bool {
    use_project(world, project);
    world.resource_scope(|world, mut assets: Mut<Assets>| assets.sync(world, renderer))
}

/// Initialize the packaged model source for a newly restored Web scene.
pub fn install_mounted_skinning_3d(world: &mut World, vfs: Arc<Vfs>, mounted_paths: &[String]) -> Result<(), String> {
    if world.contains_resource::<Assets>() { return Err("scene model sources already initialized".into()); }
    let has_models = mounted_paths.iter().any(|path| Path::new(path).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb")));
    if !has_models && world.query::<&SkinnedMesh3D>().iter(world).next().is_none() { return Ok(()); }
    let index = ModelAssetIndex::from_vfs(&vfs, mounted_paths).map_err(|error| error.to_string())?;
    world.insert_resource(Assets { mounted: Some(MountedModels { vfs, index }), ..Default::default() });
    Ok(())
}

pub fn sync_mounted_skinning_3d(world: &mut World, renderer: Option<&mut SceneRenderer>) -> bool {
    if !world.get_resource::<Assets>().is_some_and(|assets| assets.mounted.is_some()) { return false; }
    world.resource_scope(|world, mut assets: Mut<Assets>| assets.sync(world, renderer))
}

/// Prepare packaged skins and apply the same active-instance validation as the native Player.
pub fn preflight_mounted_skinning_3d(world: &mut World, renderer: Option<&mut SceneRenderer>) -> Result<bool, SkinningIssue> {
    let changed = sync_mounted_skinning_3d(world, renderer);
    validate_skinning(world)?;
    Ok(changed)
}

/// Validate effective activation before starting scripts or creating the Player's GPU.
pub fn preflight_skinning_3d(world: &mut World, project: &Path, renderer: Option<&mut SceneRenderer>) -> Result<(), SkinningIssue> {
    sync_skinning_3d(world, project, renderer);
    validate_skinning(world)
}

fn validate_skinning(world: &mut World) -> Result<(), SkinningIssue> {
    let mut hierarchy = SystemState::<SceneHierarchy>::new(world);
    let mut instances = world.query::<(Entity, &SkinnedMesh3D, &Assembly)>();
    let active = hierarchy.get(world).expect("scene hierarchy has no resource requirements");
    for (entity, binding, assembly) in instances.iter(world) {
        if binding.enabled && active.is_active(entity) && let Some(issue) = assembly.issues.iter().find(|issue| issue.fatal) {
            tracing::error!(entity_stable_id = issue.stable_id, model_guid = ?issue.model_guid, model_path = issue.path, fault_code = issue.code, detail = issue.detail, "3D skinning startup preflight failed");
            return Err(issue.clone());
        }
    }
    for issue in take_skinning_issues(world).into_iter().filter(|issue| !issue.fatal) {
        tracing::warn!(entity_stable_id = issue.stable_id, model_guid = ?issue.model_guid, model_path = issue.path, fault_code = issue.code, detail = issue.detail, "3D skinning diagnostic");
    }
    Ok(())
}

impl Assets {
    fn assemble_static(&mut self, world: &mut World, entity: Entity, binding: StaticMesh3D, prepared: impl FnOnce(&SkinMeshKey, &ModelSource) -> Option<CookedGltfModel>) {
        let stable_id = crate::record_keys::record_id(world, entity);
        let mut assembly = Assembly {
            static_model: true, key: None, controller_bound: false, issues: Vec::new(),
            binding: SkinnedMesh3D { model_guid: binding.model_guid, model_path: binding.model_path, ..Default::default() },
        };
        let mut id = UNRESOLVED_MESH;
        match self.resolve(&assembly.binding) {
            Ok(source) => {
                let key = mesh_key(&source, 0);
                let model = self.models.entry(key.clone()).or_insert_with(|| {
                    let cooked = prepared(&key, &source).map_or_else(|| cook(&source, &self.project, 0, false), |model| Ok(Arc::new(model)));
                    Model { source: source.clone(), cooked, gpu: None, checked_static_pass: 0, deferred_static_pass: 0 }
                });
                let resolved = StaticMesh3D { model_guid: source.guid.or(binding.model_guid), model_path: source.relative };
                assembly.binding.model_guid = resolved.model_guid;
                assembly.binding.model_path.clone_from(&resolved.model_path);
                world.entity_mut(entity).insert(resolved);
                match &model.cooked {
                    Ok(cooked) if cooked.skin.is_some() => assembly.issue(stable_id, "StaticMeshRequiresSkin", "model now requires a Skinned Mesh", false),
                    Ok(_) => {
                        assembly.key = Some(key);
                        if let Some((resident, false)) = model.gpu { id = resident; }
                    }
                    Err(error) => assembly.issue(stable_id, "StaticMeshInvalid", error.clone(), false),
                }
            }
            Err(error) => assembly.issue(stable_id, "StaticMeshMissing", error, false),
        }
        world.get_mut::<MeshRenderer>(entity).unwrap().mesh_id = id;
        world.entity_mut(entity).insert(assembly);
    }

    fn assemble(&mut self, world: &mut World, entity: Entity, mut binding: SkinnedMesh3D) {
        let source = self.resolve(&binding);
        let stable_id = crate::record_keys::record_id(world, entity);
        let controller_bound = world.get::<AnimatorController>(entity).is_some();
        let mut assembly = Assembly { static_model: false, binding: binding.clone(), key: None, issues: Vec::new(), controller_bound };
        let mut mesh = world.get::<MeshRenderer>(entity).copied().unwrap_or_default();
        mesh.mesh_id = UNRESOLVED_MESH;
        let mut runtime = None;
        let invalid_controller = world.get::<AnimatorController>(entity).and_then(AnimatorController::incompatible_3d_extension);
        if let Some(field) = invalid_controller { assembly.issue(stable_id, "InvalidAnimatorController", format!("{field} requires a 2D Animator"), true); }
        let mut morph_default: Option<me_anim::MorphTargets3D> = None;
        match source {
            Ok(source) => {
                let key = mesh_key(&source, binding.skin_index);
                let model = self.models.entry(key.clone()).or_insert_with(|| {
                    let cooked = if let Some(mounted) = &self.mounted {
                        let precompiled = format!("Library/Cache/web_skinned/{}.{}.mebin", source.relative, binding.skin_index);
                        if let Ok(bytes) = mounted.vfs.read_shared_bytes(&precompiled) {
                            me_asset::gltf_skin::PrecompiledGltfModel::decode_bin(&bytes).map(Arc::new).map_err(|error| error.to_string())
                        } else {
                            mounted.vfs.read_shared_bytes(&source.relative).map_err(|error| error.to_string()).and_then(|bytes| {
                                if bytes.starts_with(me_base::MEBIN_MAGIC) {
                                    me_asset::gltf_skin::PrecompiledGltfModel::decode_bin(&bytes).map(Arc::new).map_err(|error| error.to_string())
                                } else {
                                    #[cfg(feature = "gltf-import")]
                                    {
                                        me_asset::gltf_skin::cook_glb_model_bytes(&bytes, binding.skin_index).map(Arc::new).map_err(|error| error.to_string())
                                    }
                                    #[cfg(not(feature = "gltf-import"))]
                                    {
                                        Err(format!("missing precompiled Web skin {precompiled} (glTF import disabled)"))
                                    }
                                }
                            })
                        }
                    } else {
                        cook(&source, &self.project, binding.skin_index, false)
                    };
                    Model { source: source.clone(), cooked, gpu: None, checked_static_pass: 0, deferred_static_pass: 0 }
                });
                binding.model_guid = source.guid.or(binding.model_guid);
                binding.model_path = source.relative;
                assembly.binding = binding.clone();
                assembly.key = Some(key);
                if let Some((id, _)) = model.gpu { mesh.mesh_id = id; }
                match &model.cooked {
                    Ok(model) => {
                        for warning in &model.warnings {
                            assembly.issue(stable_id, format!("{:?}", warning.code), warning.to_string(), false);
                        }
                        if !model.morph_targets.is_empty() {
                            let names = model.morph_targets.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
                            let mut default_weights = model.morph_default_weights.clone();
                            default_weights.resize(names.len(), 0.0);
                            morph_default = Some(me_anim::MorphTargets3D {
                                names,
                                weights: default_weights.clone(),
                                default_weights,
                            }.sanitized());
                        }
                        match &model.skin {
                            Some(Ok(_)) if invalid_controller.is_some() => {}
                            Some(Ok(skin)) => {
                                let mut live = world.get_mut::<AnimatorController>(entity);
                                let missing = assembly.check_clips(stable_id, skin, live.as_deref());
                                runtime = Some(assemble_instance(skin, &binding, missing, live.as_deref_mut()));
                            }
                            Some(Err(error)) => assembly.issue(stable_id, format!("{:?}", error.code), error.to_string(), true),
                            None => assembly.issue(stable_id, "InvalidSkeleton", "model has no matching skin", true),
                        }
                    }
                    Err(error) => assembly.issue(stable_id, "ModelInvalid", error.clone(), true),
                }
            }
            Err(error) => assembly.issue(stable_id, "ModelMissing", error, true),
        }
        let mut row = world.entity_mut(entity);
        let keep_aim = runtime.as_ref().is_some_and(|(_, _, _, missing)| !missing)
            && row.get::<Assembly>().is_some_and(|previous| previous.key.is_some() && previous.key == assembly.key);
        if !keep_aim { row.remove::<AimConstraint3D>(); }
        row.insert((binding, mesh, assembly, SkinPlayback3D));
        row.remove::<(Skeleton, SkinMatrices, AnimatorStateMachine, SkinBindPose3D)>();
        rig::clear_authored_rig(&mut row);
        if let Some((skeleton, matrices, animator, missing)) = runtime {
            row.insert((skeleton, matrices, animator));
            if missing { row.insert(SkinBindPose3D); }
        }
        if let Some(morph) = morph_default && !row.contains::<me_anim::MorphTargets3D>() {
            row.insert(morph);
        }
        let legacy_modifiers = row.contains::<RootMotion3D>() || row.contains::<TwoBoneIk3D>() || row.contains::<AnimationLayers3D>() || row.contains::<AimConstraint3D>();
        if !self.sync_authored_rig(world, entity) && legacy_modifiers {
            rig::resample_modifiers(world, entity);
        }
    }

    fn resolve(&mut self, binding: &SkinnedMesh3D) -> Result<ModelSource, String> {
        self.resolve_model(binding.model_guid, &binding.model_path, binding.skin_index)
    }

    fn resolve_model(&mut self, guid: Option<AssetGuid>, hint: &str, skin_index: u32) -> Result<ModelSource, String> {
        if let Some(mounted) = &self.mounted { return mounted.index.resolve(guid, hint).cloned(); }
        // Fresh imports already know their exact source. Missing or relocated ones use the index.
        if let Some(model) = self.models.get(&SkinMeshKey::new(guid, hint, skin_index))
            && model.source.relative == hint && model.source.path.is_file() { return Ok(model.source.clone()); }
        self.index.get_or_insert_with(|| ModelAssetIndex::scan(&self.project).map_err(|error| error.to_string()))
            .as_ref().map_err(Clone::clone)?.resolve(guid, hint).cloned()
    }

    fn upload(&mut self, world: &mut World, entity: Entity, renderer: &mut SceneRenderer) -> bool {
        let Some(assembly) = world.get::<Assembly>(entity) else { return false; };
        let Some(key) = assembly.key.as_ref() else { return false; };
        let static_model = assembly.static_model;
        let Some(model) = self.models.get_mut(key) else { return false; };
        // The static and skinned paths can update the same model slot.
        model.checked_static_pass = 0;
        let Ok(cooked) = &model.cooked else { return false; };
        if model.gpu.is_some_and(|(id, failed)| {
            if id == UNRESOLVED_MESH { return false; }
            if static_model { return renderer.static_model_id(key) != Some(id); }
            if !failed && cooked.skin.as_ref().is_some_and(Result::is_ok) {
                return renderer.skinned_mesh_id(key) != Some(id);
            }
            renderer.mesh_metadata(id).is_none_or(|meta| meta.source_path.as_deref() != Some(model.source.relative.as_str()))
        }) {
            model.gpu = None;
        }
        let (id, failed) = *model.gpu.get_or_insert_with(|| {
            let name = model.source.path.file_stem().and_then(|name| name.to_str()).unwrap_or("Model");
            let path = model.source.relative.clone();
            if static_model {
                return renderer.upload_checked_static_model(key.clone(), name, path, &cooked.mesh).map_or((UNRESOLVED_MESH, true), |id| (id, false));
            }
            if let Some(Ok(_)) = &cooked.skin {
                if let Some(id) = renderer.upload_shared_skin_model(key.clone(), name, path.clone(), cooked) { return (id, false); }
                return (renderer.upload_named_mesh(name, Some(path), &cooked.mesh).unwrap_or(UNRESOLVED_MESH), true);
            }
            renderer.upload_named_mesh(name, Some(path), &cooked.mesh).map_or((UNRESOLVED_MESH, true), |id| (id, false))
        });
        let material_warning = if id == UNRESOLVED_MESH { None }
        else if !cooked.sections.is_empty() {
            renderer.bind_model_sections(id, cooked).err()
        } else if world.get::<MeshRenderer>(entity).is_some_and(|mesh| mesh.albedo_tex == me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO) {
            let result = renderer.bind_model_albedo(id, cooked.material.albedo.as_ref());
            result.err().or_else(|| cooked.material.albedo.is_none().then(|| {
                cooked.material.notes.first().map(String::as_str).unwrap_or("This model no longer supplies a base map. Using its color factor.")
            }))
        } else { None };
        if let Some(reason) = material_warning && !skinning_issues(world, entity).iter().any(|issue| issue.code == "ModelAlbedoUnavailable") {
            let stable_id = crate::record_keys::record_id(world, entity);
            world.get_mut::<Assembly>(entity).unwrap().issue(stable_id, "ModelAlbedoUnavailable", reason, false);
        }
        if failed && !skinning_issues(world, entity).iter().any(|issue| issue.code == "MeshUploadFailed") {
            let stable_id = crate::record_keys::record_id(world, entity);
            world.get_mut::<Assembly>(entity).unwrap().issue(stable_id, "MeshUploadFailed", "could not allocate GPU geometry for the model", !static_model);
        }
        let Some(mut mesh) = world.get_mut::<MeshRenderer>(entity) else { return false };
        if mesh.mesh_id == id { return false; }
        mesh.mesh_id = id;
        true
    }
}

impl Assembly {
    /// Only an unbound missing clip locks the instance to bind pose. A graph can transition out.
    fn check_clips(&mut self, stable_id: u64, skin: &CookedSkin, controller: Option<&AnimatorController>) -> bool {
        let missing = |name: &str| !name.is_empty() && !skin.clips.iter().any(|clip| clip.name == name);
        let Some(graph) = controller else {
            if !missing(&self.binding.clip_name) { return false; }
            self.issue(stable_id, "ClipMissing", format!("missing Clip '{}'; using bind pose", self.binding.clip_name), false);
            return true;
        };
        let active = graph.states.iter().find(|state| state.name == graph.current_state).or_else(|| graph.states.iter().find(|state| state.name == graph.default_state));
        for state in &graph.states {
            if let Some(tree) = &state.blend_tree_3d {
                let mut incomplete = false;
                for clip in tree.clips().filter(|clip| missing(clip)) {
                    incomplete = true;
                    self.issue(stable_id, "ClipMissing", format!("state '{}' missing blend clip '{clip}'; using Motion fallback", state.name), false);
                }
                if !incomplete { continue; }
            } else if active.is_none_or(|current| current.name != state.name) { continue; }
            if missing(&state.motion) { self.issue(stable_id, "ClipMissing", format!("missing Clip '{}'; using bind pose", state.motion), false); }
        }
        for (layer_idx, layer) in graph.layers_3d.iter().enumerate() {
            let layer_active = layer.states.iter().find(|state| state.name == layer.default_state);
            for state in &layer.states {
                if let Some(tree) = &state.blend_tree_3d {
                    let mut incomplete = false;
                    for clip in tree.clips().filter(|clip| missing(clip)) {
                        incomplete = true;
                        self.issue(stable_id, "ClipMissing", format!("layer {} '{}' state '{}' missing blend clip '{clip}'; using Motion fallback", layer_idx + 1, layer.name, state.name), false);
                    }
                    if !incomplete { continue; }
                } else if layer_active.is_none_or(|current| current.name != state.name) { continue; }
                if missing(&state.motion) {
                    self.issue(stable_id, "ClipMissing", format!("layer {} '{}' missing Clip '{}'; using bind pose", layer_idx + 1, layer.name, state.motion), false);
                }
            }
        }
        false
    }

    fn issue(&mut self, stable_id: u64, code: impl Into<String>, detail: impl Into<String>, fatal: bool) {
        self.issues.push(SkinningIssue { stable_id, model_guid: self.binding.model_guid, path: self.binding.model_path.clone(), code: code.into(), detail: detail.into(), fatal });
    }
}

fn same_binding(a: &SkinnedMesh3D, b: &SkinnedMesh3D) -> bool {
    a.enabled == b.enabled && a.model_guid == b.model_guid && a.model_path == b.model_path && a.skin_index == b.skin_index
        && a.clip_name == b.clip_name && a.playing == b.playing && a.looping == b.looping
        && a.speed.to_bits() == b.speed.to_bits() && a.initial_time.to_bits() == b.initial_time.to_bits()
}

/// Build the same rig and sampler used by scene instances for the standalone model preview.
pub fn prepare_skin_preview(skin: &CookedSkin) -> (Skeleton, SkinMatrices, AnimatorStateMachine) {
    let (skeleton, palette, sampler, _) = assemble_instance(skin, &SkinnedMesh3D::default(), false, None);
    (skeleton, palette, sampler)
}

/// glTF animation names are display labels and need not be unique. Importer-only
/// keys stay separate from the clip names in saved scenes and controllers.
pub fn preview_clip_key(clip: &CookedAnimClip) -> String {
    format!("animation#{}", clip.source_animation_index)
}

pub fn prepare_indexed_skin_preview(skin: &CookedSkin) -> (Skeleton, SkinMatrices, AnimatorStateMachine) {
    let (skeleton, palette, sampler, _) = assemble_with_clip_names(
        skin, &SkinnedMesh3D::default(), false, None, preview_clip_key,
    );
    (skeleton, palette, sampler)
}

fn assemble_instance(skin: &CookedSkin, binding: &SkinnedMesh3D, missing: bool, controller: Option<&mut AnimatorController>) -> (Skeleton, SkinMatrices, AnimatorStateMachine, bool) {
    assemble_with_clip_names(skin, binding, missing, controller, |clip| clip.name.clone())
}

fn assemble_with_clip_names(
    skin: &CookedSkin, binding: &SkinnedMesh3D, missing: bool, controller: Option<&mut AnimatorController>,
    clip_name: impl Fn(&CookedAnimClip) -> String,
) -> (Skeleton, SkinMatrices, AnimatorStateMachine, bool) {
    let skeleton = Skeleton { joints: skin.joints.iter().map(|joint| Joint {
        name: joint.name.clone(),
        parent: joint.parent,
        inverse_bind_matrix: Mat4::from_cols_array_2d(&joint.inverse_bind_matrix),
        rest_pose: JointPose { translation: Vec3::from_array(joint.rest_pose.translation), rotation: Quat::from_array(joint.rest_pose.rotation), scale: Vec3::from_array(joint.rest_pose.scale) },
    }).collect() };
    let mut animator = build_animator(skin, binding, missing, controller, clip_name);
    let mut matrices = SkinMatrices::default();
    animator.sample_skin(&skeleton, &mut matrices);
    if missing { matrices.palette.fill(SkinMatrixGpu::IDENTITY); }
    (skeleton, matrices, animator, missing)
}

fn build_animator(skin: &CookedSkin, binding: &SkinnedMesh3D, missing: bool, controller: Option<&mut AnimatorController>, clip_name: impl Fn(&CookedAnimClip) -> String) -> AnimatorStateMachine {
    let mut animator = AnimatorStateMachine::new(&binding.clip_name);
    for clip in &skin.clips {
        animator.add_clip(convert_clip(clip, clip_name(clip), binding.looping));
    }
    configure_animator(&mut animator, binding, missing, controller);
    animator
}

fn configure_animator(animator: &mut AnimatorStateMachine, binding: &SkinnedMesh3D, missing: bool, controller: Option<&mut AnimatorController>) {
    animator.configure_playback(&binding.clip_name, binding.playing && binding.enabled && !missing, binding.looping, binding.speed, binding.initial_time);
    if !missing && let Some(controller) = controller { animator.bind_controller(controller, binding.initial_time); }
}

fn convert_clip(clip: &CookedAnimClip, name: String, looping: bool) -> AnimationClip {
    let tracks = clip.tracks.iter().map(|track| JointTrack::from_trs_channels(track.joint_index,
        track.translation.as_ref().map(|channel| convert_channel(channel, Vec3::from_array)),
        track.rotation.as_ref().map(|channel| convert_channel(channel, Quat::from_array)),
        track.scale.as_ref().map(|channel| convert_channel(channel, Vec3::from_array)),
    )).collect();
    let morph_tracks = clip.morph_tracks.iter().map(|track| me_anim::MorphWeightTrack {
        target_index: track.target_index,
        channel: JointChannel {
            mode: match track.interpolation {
                CookedAnimInterpolation::Step => CurveInterpMode::Stepped,
                CookedAnimInterpolation::Linear => CurveInterpMode::Linear,
            },
            keys: track.times.iter().copied().zip(track.weights.iter().copied()).collect(),
        },
    }).collect();
    AnimationClip { name, duration: clip.duration, looping, tracks, morph_tracks }
}

fn convert_channel<T, const N: usize>(channel: &CookedAnimChannel<N>, value: impl Fn([f32; N]) -> T) -> JointChannel<T> {
    JointChannel {
        mode: match channel.interpolation { CookedAnimInterpolation::Step => CurveInterpMode::Stepped, CookedAnimInterpolation::Linear => CurveInterpMode::Linear },
        keys: channel.times.iter().copied().zip(channel.values.iter().copied().map(value)).collect(),
    }
}

#[cfg(test)]
mod tests;

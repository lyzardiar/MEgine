//! glTF mesh, skin and animation cooking in right-handed, Y-up bind space.

#[cfg(feature = "gltf-import")]
use crate::cooker::cook_gltf_geometry;
use crate::cooker::CookedMesh;
use crate::AssetError;
use bytemuck::{Pod, Zeroable};
#[cfg(feature = "gltf-import")]
use gltf::mesh::Semantic;
use rkyv::{Archive, Deserialize, Serialize};
#[cfg(feature = "gltf-import")]
use std::path::Path;

#[cfg(feature = "gltf-import")]
mod accessors;
#[cfg(feature = "gltf-import")]
mod animation;
#[cfg(feature = "gltf-import")]
mod cache;
mod material;
pub use material::{ModelAlbedo, ModelMaterial};
#[cfg(feature = "gltf-import")]
mod morph;
#[cfg(feature = "gltf-import")]
pub use morph::MAX_MORPH_TARGETS;
mod precompiled;
pub use precompiled::PrecompiledGltfModel;
#[cfg(feature = "gltf-import")]
mod skeleton;
#[cfg(all(test, feature = "gltf-import"))]
mod tests;

#[cfg(feature = "gltf-import")]
pub use cache::{cached_cook_gltf_model, reimport_gltf_model};
#[cfg(all(feature = "gltf-import", not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub use cache::cold::{PreparedStaticModel, StaticModelCache};

/// Read authoring material slots without decoding texture images or loading mesh buffers.
#[cfg(feature = "gltf-import")]
pub fn gltf_material_summaries(path: &Path) -> Result<Vec<GltfMaterialSummary>, AssetError> {
    if crate::cooker::is_obj_path(path) {
        return crate::obj_import::obj_material_summaries(path);
    }
    if crate::cooker::is_fbx_path(path) {
        return crate::fbx_import::fbx_material_summaries(path);
    }
    let source = gltf::Gltf::from_slice(&crate::obj_import::read_bounded_public(path, MAX_GLTF_FILE_BYTES)?)
        .map_err(|error| AssetError::Gltf(error.to_string()))?;
    Ok(source.document.materials().enumerate().map(|(index, material)| {
        let pbr = material.pbr_metallic_roughness();
        GltfMaterialSummary {
            name: material.name().map_or_else(|| format!("Material #{index}"), str::to_owned),
            base_color: pbr.base_color_factor(), metallic: pbr.metallic_factor(), roughness: pbr.roughness_factor(),
            emissive: material.emissive_factor(), double_sided: material.double_sided(),
            transparent: material.alpha_mode() == gltf::material::AlphaMode::Blend,
            alpha_cutoff: if material.alpha_mode() == gltf::material::AlphaMode::Mask { material.alpha_cutoff().unwrap_or(0.5) } else { 0.0 },
            normal_scale: material.normal_texture().map_or(1.0, |tex| tex.scale()),
            textures: ["Base Color", "Metallic/Roughness", "Normal", "Occlusion", "Emissive"].into_iter().zip([
                pbr.base_color_texture().map(|info| info.texture().index()), pbr.metallic_roughness_texture().map(|info| info.texture().index()),
                material.normal_texture().map(|info| info.texture().index()), material.occlusion_texture().map(|info| info.texture().index()),
                material.emissive_texture().map(|info| info.texture().index()),
            ]).filter_map(|(slot, index)| index.map(|index| (slot, index))).collect(),
        }
    }).collect())
}

pub struct GltfMaterialSummary {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub double_sided: bool,
    pub transparent: bool,
    pub alpha_cutoff: f32,
    pub normal_scale: f32,
    pub textures: Vec<(&'static str, usize)>,
}

pub const MAX_SKIN_JOINTS: usize = 256;
#[cfg(feature = "gltf-import")]
const MAX_GLTF_FILE_BYTES: u64 = 256 << 20;

/// Adjacent to the static stream, in identical vertex order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, Archive, Serialize, Deserialize)]
pub struct SkinVertexData {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

const _: () = assert!(size_of::<SkinVertexData>() == 24);

#[derive(Clone, Debug, Archive, Serialize, Deserialize)]
pub struct CookedMorphTarget {
    pub name: String,
    pub position_deltas: Vec<[f32; 3]>,
    pub normal_deltas: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, Archive, Serialize, Deserialize)]
pub struct CookedMorphTrack {
    pub target_index: usize,
    pub interpolation: CookedAnimInterpolation,
    pub times: Vec<f32>,
    pub weights: Vec<f32>,
}

#[derive(Clone, Debug, Archive, Serialize, Deserialize)]
pub struct CookedGltfModel {
    // Image files are independent of the geometry cook key. Resolve the current
    // material even on a warm geometry cache hit, without archiving its pixels.
    #[rkyv(with = rkyv::with::Skip)]
    pub material: ModelMaterial,
    #[rkyv(with = rkyv::with::Skip)]
    pub materials: Vec<ModelMaterial>,
    pub sections: Vec<GltfMaterialSection>,
    pub mesh: CookedMesh,
    pub skin: Option<Result<CookedSkin, SkinDiagnostic>>,
    pub warnings: Vec<SkinDiagnostic>,
    pub morph_targets: Vec<CookedMorphTarget>,
    pub morph_default_weights: Vec<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Archive, Serialize, Deserialize)]
pub struct GltfMaterialSection {
    pub first_index: u32,
    pub index_count: u32,
    pub material_slot: u32,
}

impl CookedGltfModel {
    pub fn valid_material_sections(&self) -> bool {
        if self.sections.is_empty() { return self.materials.is_empty(); }
        let mut end = 0;
        for section in &self.sections {
            if section.first_index != end || section.index_count == 0 || !section.index_count.is_multiple_of(3)
                || section.material_slot as usize >= self.materials.len() { return false; }
            let Some(next) = end.checked_add(section.index_count) else { return false; };
            end = next;
        }
        self.materials.len() > 1 && end as usize == self.mesh.indices.len()
    }

    #[cfg(feature = "gltf-import")]
    fn set_materials(&mut self, mut materials: Vec<ModelMaterial>) {
        if materials.len() <= 1 {
            self.material = materials.pop().unwrap_or_default();
        } else {
            self.material = materials[0].clone();
            self.materials = materials;
        }
    }

    #[cfg(feature = "gltf-import")]
    fn restore_materials(&mut self, source: &Source, skin_index: u32) -> bool {
        let (materials, slots) = source.material_slots(skin_index);
        if materials.len() > 1 && (self.sections.len() != slots.len()
            || self.sections.iter().zip(slots).any(|(section, slot)| section.material_slot != slot)) { return false; }
        self.set_materials(materials);
        self.valid_material_sections()
    }
}

#[derive(Clone, Debug, Archive, Serialize, Deserialize)]
pub struct CookedSkin {
    pub vertices: Vec<SkinVertexData>,
    pub joints: CookedSkeleton,
    pub clips: Vec<CookedAnimClip>,
}

/// Stable topological order. Every parent index precedes its children.
pub type CookedSkeleton = Vec<CookedJoint>;

#[derive(Clone, Debug, Archive, Serialize, Deserialize)]
pub struct CookedJoint {
    pub name: String,
    pub parent: Option<usize>,
    pub rest_pose: CookedJointPose,
    pub inverse_bind_matrix: [[f32; 4]; 4],
}

#[derive(Clone, Copy, Debug, Archive, Serialize, Deserialize)]
pub struct CookedJointPose {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Archive, Serialize, Deserialize)]
pub enum CookedAnimInterpolation {
    Step,
    Linear,
}

#[derive(Clone, Debug, Archive, Serialize, Deserialize)]
pub struct CookedAnimChannel<const N: usize> {
    pub times: Vec<f32>,
    pub values: Vec<[f32; N]>,
    pub interpolation: CookedAnimInterpolation,
}

#[derive(Clone, Debug, Default, Archive, Serialize, Deserialize)]
pub struct CookedJointTrack {
    pub joint_index: usize,
    pub translation: Option<CookedAnimChannel<3>>,
    pub rotation: Option<CookedAnimChannel<4>>,
    pub scale: Option<CookedAnimChannel<3>>,
}

#[derive(Clone, Debug, Archive, Serialize, Deserialize)]
pub struct CookedAnimClip {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<CookedJointTrack>,
    pub source_animation_index: usize,
    pub cubic_spline_downgraded: bool,
    pub morph_tracks: Vec<CookedMorphTrack>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Archive, Serialize, Deserialize)]
pub enum SkinDiagnosticCode {
    InvalidSkeleton,
    JointLimitExceeded,
    InvalidInverseBindMatrix,
    InvalidSkinAttributes,
    InvalidWeights,
    JointIndexOutOfRange,
    ZeroWeightSum,
    UnnormalizedWeights,
    InvalidAnimation,
    ExtraInfluencesTruncated,
    CubicSplineDowngraded,
}

/// Vertex indices refer to the merged static stream; joint indices in source
/// diagnostics refer to the original glTF skin.joints array.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Archive, Serialize, Deserialize)]
pub struct SkinDiagnosticLocation {
    pub skin_index: u32,
    pub mesh_index: Option<usize>,
    pub primitive_index: Option<usize>,
    pub vertex_index: Option<usize>,
    pub joint_index: Option<usize>,
    pub node_index: Option<usize>,
    pub animation_index: Option<usize>,
    pub channel_index: Option<usize>,
    pub influence_slot: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Archive, Serialize, Deserialize, thiserror::Error)]
#[error("{code:?}: {message} ({location:?})")]
pub struct SkinDiagnostic {
    pub code: SkinDiagnosticCode,
    pub location: SkinDiagnosticLocation,
    pub message: String,
}

impl SkinDiagnosticLocation {
    fn diagnostic(self, code: SkinDiagnosticCode, message: impl Into<String>) -> SkinDiagnostic {
        SkinDiagnostic { code, location: self, message: message.into() }
    }
}

/// Cook the given skin and its bound meshes. A static document uses skin index 0.
/// Invalid skins still return the available static geometry in mesh bind space.
#[cfg(feature = "gltf-import")]
pub fn cook_gltf_model(path: &Path, skin_index: u32) -> Result<CookedGltfModel, AssetError> {
    if crate::cooker::is_obj_path(path) {
        return crate::obj_import::cook_obj_model(path);
    }
    if crate::cooker::is_fbx_path(path) {
        return crate::fbx_import::cook_fbx_model(path);
    }
    Source::read(path)?.1.cook(skin_index)
}

/// Check the container and its dependency boundaries before packaging a browser model.
#[cfg(feature = "gltf-import")]
pub fn validate_glb_model_bytes(bytes: &[u8]) -> Result<(), AssetError> {
    standalone_glb(bytes).map(|_| ())
}

/// Cook a self-contained binary model from a mounted package.
#[cfg(feature = "gltf-import")]
pub fn cook_glb_model_bytes(bytes: &[u8], skin_index: u32) -> Result<CookedGltfModel, AssetError> {
    let mut source = Source::from_gltf(standalone_glb(bytes)?, None)?;
    source.morph_target_names = morph::extract_target_names(bytes);
    source.cook(skin_index)
}

#[cfg(feature = "gltf-import")]
fn parse_gltf(bytes: &[u8]) -> Result<gltf::Gltf, AssetError> {
    // Validate references where consumed so a malformed skin can still return a static mesh.
    gltf::Gltf::from_slice_without_validation(bytes).map_err(|error| AssetError::Gltf(error.to_string()))
}

#[cfg(feature = "gltf-import")]
fn standalone_glb(bytes: &[u8]) -> Result<gltf::Gltf, AssetError> {
    if !bytes.starts_with(b"glTF") { return Err(AssetError::Gltf("expected a self-contained binary .glb model".into())); }
    let gltf = parse_gltf(bytes)?;
    let document = gltf.document.as_json();
    let buffers = document.buffers.iter().filter_map(|buffer| buffer.uri.as_deref().map(|uri| ("buffer", uri)));
    let images = document.images.iter().filter_map(|image| image.uri.as_deref().map(|uri| ("image", uri)));
    if let Some((kind, uri)) = buffers.chain(images).find(|(_, uri)| !uri.starts_with("data:")) {
        return Err(AssetError::Gltf(format!("self-contained GLB required: external {kind} URI {uri:?}")));
    }
    Ok(gltf)
}

#[cfg(feature = "gltf-import")]
struct Source {
    directory: Option<std::path::PathBuf>,
    document: gltf::Document,
    buffers: Vec<gltf::buffer::Data>,
    morph_target_names: morph::MorphTargetNames,
}

#[cfg(feature = "gltf-import")]
pub(crate) fn static_albedo(document: gltf::Document, buffers: Vec<gltf::buffer::Data>) -> Option<Vec<u8>> {
    let source = Source { directory: None, document, buffers, morph_target_names: Default::default() };
    let (mut materials, _) = source.material_slots(0);
    if materials.len() != 1 { return None; }
    materials.pop()?.albedo?.into_validated_bytes()
}

#[cfg(feature = "gltf-import")]
pub(crate) fn cook_gltf_mesh_bytes_at(bytes: &[u8], directory: Option<&Path>) -> Result<CookedMesh, AssetError> {
    let source = Source::from_gltf(parse_gltf(bytes)?, directory)?;
    for mesh in source.document.meshes() {
        for primitive in mesh.primitives() {
            source.validate_geometry(mesh.index(), &primitive)?;
        }
    }
    Ok(cook_gltf_geometry(source.document.meshes(), &source.buffers, |_, _| {}))
}

#[cfg(feature = "gltf-import")]
pub(crate) fn cook_static_model(document: gltf::Document, buffers: Vec<gltf::buffer::Data>) -> Result<CookedGltfModel, AssetError> {
    Source { directory: None, document, buffers, morph_target_names: Default::default() }.cook(0)
}

#[cfg(feature = "gltf-import")]
impl Source {
    fn read(path: &Path) -> Result<(Vec<u8>, Self), AssetError> {
        let bytes = crate::obj_import::read_bounded_public(path, MAX_GLTF_FILE_BYTES)?;
        let directory = path.parent().unwrap_or_else(|| Path::new(""));
        let mut source = Self::from_gltf(parse_gltf(&bytes)?, Some(directory))?;
        source.morph_target_names = morph::extract_target_names(&bytes);
        Ok((bytes, source))
    }

    fn from_gltf(gltf::Gltf { document, mut blob }: gltf::Gltf, directory: Option<&Path>) -> Result<Self, AssetError> {
        let mut buffers = Vec::new();
        for buffer in document.buffers() {
            let source = buffer.source();
            let data = match source {
                gltf::buffer::Source::Uri(uri) if !uri.starts_with("data:") => {
                    let base = directory.ok_or_else(|| AssetError::Gltf(format!("external buffer URI: {uri}")))?;
                    let path = resolve_external_buffer_uri(base, uri)?;
                    gltf::buffer::Data(crate::obj_import::read_bounded_public(&path, MAX_GLTF_FILE_BYTES)?)
                }
                _ => gltf::buffer::Data::from_source_and_blob(source, directory, &mut blob)
                    .map_err(|error| AssetError::Gltf(error.to_string()))?,
            };
            if data.len() < buffer.length() {
                return Err(AssetError::Gltf(format!("buffer {} is shorter than byteLength {}", buffer.index(), buffer.length())));
            }
            buffers.push(data);
        }
        Ok(Self { directory: directory.map(Path::to_owned), document, buffers, morph_target_names: Default::default() })
    }

    fn bound_meshes(&self, skin_index: u32) -> (Vec<bool>, Option<usize>) {
        let json = self.document.as_json();
        let mut bound_meshes = vec![false; json.meshes.len()];
        let mut bad_binding = None;
        for (node_index, node) in json.nodes.iter().enumerate() {
            if node.skin.is_none_or(|skin| skin.value() != skin_index as usize) {
                continue;
            }
            if let Some(slot) = node.mesh.and_then(|mesh| bound_meshes.get_mut(mesh.value())) {
                *slot = true;
            } else if bad_binding.is_none() {
                bad_binding = Some(node_index);
            }
        }
        (bound_meshes, bad_binding)
    }

    fn cook(&self, skin_index: u32) -> Result<CookedGltfModel, AssetError> {
        use SkinDiagnosticCode::InvalidSkeleton;

        let location = SkinDiagnosticLocation { skin_index, ..Default::default() };
        let json = self.document.as_json();
        let selected_skin = json.skins.get(skin_index as usize);
        let static_model = skin_index == 0 && json.skins.is_empty() && json.nodes.iter().all(|node| node.skin.is_none());
        let (bound_meshes, bad_binding) = self.bound_meshes(skin_index);
        let has_bound_meshes = bound_meshes.iter().any(|bound| *bound);
        let meshes = || self.document.meshes().filter(|mesh| !has_bound_meshes || bound_meshes[mesh.index()]);
        let primitives: Vec<_> = meshes().flat_map(|mesh| {
                let mesh_index = mesh.index();
                mesh.primitives().map(move |primitive| (mesh_index, primitive))
            })
            .collect();
        for (mesh_index, primitive) in &primitives {
            self.validate_geometry(*mesh_index, primitive)?;
        }
        let mut spans = Vec::with_capacity(primitives.len());
        let mut index_spans = Vec::with_capacity(primitives.len());
        let mesh = cook_gltf_geometry(meshes(), &self.buffers, |vertices, indices| {
            spans.push((vertices.start, vertices.len()));
            index_spans.push(indices);
        });
        if !valid_mesh(&mesh) {
            return Err(AssetError::Gltf("invalid static glTF geometry or bounds".into()));
        }
        let (morph_targets, morph_default_weights, morph_layout) =
            morph::cook_morph_targets(meshes(), &self.buffers, &spans, mesh.vertices.len(), &self.morph_target_names);
        let mut warnings = Vec::new();
        let skin = if static_model {
            None
        } else if selected_skin.is_none() {
            Some(Err(location.diagnostic(InvalidSkeleton, "skin index does not exist")))
        } else if let Some(node_index) = bad_binding {
            let location = SkinDiagnosticLocation { node_index: Some(node_index), ..location };
            Some(Err(location.diagnostic(InvalidSkeleton, "skin node has no valid mesh binding")))
        } else if !has_bound_meshes || mesh.vertices.is_empty() {
            Some(Err(location.diagnostic(InvalidSkeleton, "skin has no bound mesh geometry")))
        } else {
            Some(self.cook_skin(location, &primitives, &spans, &morph_layout, &mut warnings))
        };
        let (materials, slots) = self.material_slots(skin_index);
        let mut sections = Vec::new();
        if materials.len() > 1 {
            if primitives.iter().any(|(mesh, primitive)| json.meshes[*mesh].primitives[primitive.index()].mode
                != gltf::json::validation::Checked::Valid(gltf::mesh::Mode::Triangles)) {
                return Err(AssetError::Gltf("glTF material sections must use triangle primitives".into()));
            }
            if mesh.indices.len() > u32::MAX as usize || slots.len() != index_spans.len() {
                return Err(AssetError::Gltf("invalid glTF material index ranges".into()));
            }
            sections.extend(index_spans.into_iter().zip(slots).map(|(indices, material_slot)| GltfMaterialSection {
                first_index: indices.start as u32, index_count: indices.len() as u32, material_slot,
            }));
        }
        let mut model = CookedGltfModel {
            material: ModelMaterial::default(),
            materials: Vec::new(),
            sections,
            mesh,
            skin,
            warnings,
            morph_targets,
            morph_default_weights,
        };
        model.set_materials(materials);
        if !model.valid_material_sections() { return Err(AssetError::Gltf("invalid glTF material index ranges".into())); }
        Ok(model)
    }

    fn cook_skin(
        &self,
        location: SkinDiagnosticLocation,
        primitives: &[(usize, gltf::Primitive<'_>)],
        spans: &[(usize, usize)],
        morph_layout: &morph::MorphLayout,
        warnings: &mut Vec<SkinDiagnostic>,
    ) -> Result<CookedSkin, SkinDiagnostic> {
        let rig = skeleton::cook(self, location)?;
        let mut vertices = Vec::new();
        for ((mesh_index, primitive), &(first, count)) in primitives.iter().zip(spans) {
            let location = SkinDiagnosticLocation { mesh_index: Some(*mesh_index), primitive_index: Some(primitive.index()), ..location };
            self.append_skin_vertices(primitive, (first, count), &rig.to_topo, location, &mut vertices, warnings)?;
        }
        let clips = animation::cook(self, &rig, morph_layout, location, warnings)?;
        Ok(CookedSkin { vertices, joints: rig.joints, clips })
    }

    fn append_skin_vertices(
        &self,
        primitive: &gltf::Primitive<'_>,
        (first, count): (usize, usize),
        to_topo: &[u16],
        location: SkinDiagnosticLocation,
        vertices: &mut Vec<SkinVertexData>,
        warnings: &mut Vec<SkinDiagnostic>,
    ) -> Result<(), SkinDiagnostic> {
        use gltf::accessor::{DataType::*, Dimensions::Vec4};
        use gltf::json::validation::Checked::Valid;
        use SkinDiagnosticCode::*;

        let mesh = &self.document.as_json().meshes[location.mesh_index.unwrap()];
        let attrs = &mesh.primitives[primitive.index()].attributes;
        if attrs.keys().any(|key| matches!(key, Valid(Semantic::Joints(set) | Semantic::Weights(set)) if *set > 0)) {
            warn_once(warnings, location.diagnostic(ExtraInfluencesTruncated, "joint influences beyond the first four were discarded"));
        }
        let has_extra_set = attrs.keys().any(|key| {
            matches!(key, Valid(Semantic::Weights(set)) if *set > 0 && attrs.contains_key(&Valid(Semantic::Joints(*set))))
        });
        let attribute_error = || location.diagnostic(InvalidSkinAttributes, "expected JOINTS_0 and WEIGHTS_0 for every POSITION");
        let joint_accessor = attrs.get(&Valid(Semantic::Joints(0))).and_then(|index| self.checked_accessor(*index, Vec4, &[U8, U16]));
        let weight_accessor = attrs.get(&Valid(Semantic::Weights(0))).and_then(|index| self.checked_accessor(*index, Vec4, &[F32, U8, U16]));
        let (Some(joint_accessor), Some(weight_accessor)) = (joint_accessor, weight_accessor) else {
            return Err(attribute_error());
        };
        if joint_accessor.count() != count || weight_accessor.count() != count || joint_accessor.normalized()
            || weight_accessor.normalized() != (weight_accessor.data_type() != F32)
        {
            return Err(attribute_error());
        }
        let reader = primitive.reader(|buffer| Some(&self.buffers[buffer.index()]));
        let joints = reader.read_joints(0).ok_or_else(attribute_error)?.into_u16();
        let weights = reader.read_weights(0).ok_or_else(attribute_error)?.into_f32();
        for (index, (mut joints, mut weights)) in joints.zip(weights).enumerate() {
            let location = SkinDiagnosticLocation { vertex_index: Some(first + index), ..location };
            for (slot, (joint, &weight)) in joints.iter_mut().zip(&weights).enumerate() {
                let slot_location = SkinDiagnosticLocation { influence_slot: Some(slot), ..location };
                if !weight.is_finite() || weight < 0.0 {
                    return Err(slot_location.diagnostic(InvalidWeights, format!("invalid weight {weight}")));
                }
                if weight == 0.0 {
                    *joint = 0;
                    continue;
                }
                let joint_index = usize::from(*joint);
                *joint = *to_topo.get(joint_index).ok_or_else(|| {
                    SkinDiagnosticLocation { joint_index: Some(joint_index), ..slot_location }
                        .diagnostic(JointIndexOutOfRange, format!("active joint {joint_index} exceeds {} joints", to_topo.len()))
                })?;
            }
            let sum = weights.iter().sum::<f32>();
            if sum <= 1e-4 {
                return Err(location.diagnostic(ZeroWeightSum, format!("weight sum {sum} is too small")));
            }
            // Discarding additional influences can lower the retained sum below 0.99.
            if sum > 1.01 || (sum < 0.99 && !has_extra_set) {
                return Err(location.diagnostic(UnnormalizedWeights, format!("weight sum {sum} is outside the tolerance")));
            }
            for weight in &mut weights {
                *weight /= sum;
            }
            vertices.push(SkinVertexData { joints, weights });
        }
        if vertices.len() != first + count {
            return Err(attribute_error());
        }
        Ok(())
    }
}

#[cfg(feature = "gltf-import")]
fn resolve_external_buffer_uri(base: &Path, uri: &str) -> Result<std::path::PathBuf, AssetError> {
    use std::path::Component;
    let reject = |reason: &str| AssetError::Gltf(format!("rejected external buffer URI `{uri}`: {reason}"));
    let base_dir = if base.as_os_str().is_empty() { Path::new(".") } else { base };
    let canon_base = base_dir.canonicalize().map_err(|e| AssetError::Gltf(format!("invalid glTF base directory: {e}")))?;
    let rel_buf: std::path::PathBuf = if let Some(after_scheme) = uri.strip_prefix("file://").or_else(|| uri.strip_prefix("file:")) {
        let rest = if uri.starts_with("file://") {
            if let Some(after_host) = after_scheme.strip_prefix("localhost") {
                after_host
            } else if after_scheme.starts_with('/') {
                after_scheme
            } else {
                return Err(reject("non-local file:// authority"));
            }
        } else {
            after_scheme
        };
        let decoded = urlencoding::decode(rest).map_err(|error| AssetError::Gltf(error.to_string()))?;
        #[cfg(windows)]
        let normalized_str = {
            let s = decoded.as_ref();
            if s.len() >= 3 && s.as_bytes()[0] == b'/' && s.as_bytes()[1].is_ascii_alphabetic() && s.as_bytes()[2] == b':' {
                s[1..].replace('/', "\\")
            } else {
                s.replace('/', "\\")
            }
        };
        #[cfg(not(windows))]
        let normalized_str = decoded.as_ref().to_owned();
        let candidate = Path::new(&normalized_str);
        let stripped_canon: Option<std::borrow::Cow<'_, str>> = canon_base.to_str().and_then(|s| {
            if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
                Some(std::borrow::Cow::Owned(format!(r"\\{unc}")))
            } else {
                s.strip_prefix(r"\\?\").map(std::borrow::Cow::Borrowed)
            }
        });
        if let Ok(rel) = candidate.strip_prefix(&canon_base) {
            rel.to_path_buf()
        } else if let Some(rel) = stripped_canon.as_deref().and_then(|b| candidate.strip_prefix(b).ok()) {
            rel.to_path_buf()
        } else if let Ok(rel) = candidate.strip_prefix(base_dir) {
            rel.to_path_buf()
        } else {
            return Err(reject("file:// target escapes base directory"));
        }
    } else {
        if uri.contains(':') || uri.contains('\0') {
            return Err(reject("unsupported scheme or character"));
        }
        let decoded = urlencoding::decode(uri).map_err(|error| AssetError::Gltf(error.to_string()))?;
        let cleaned = decoded.replace('\\', "/");
        if cleaned.contains('\0') || cleaned.contains(':') || cleaned.starts_with('/') {
            return Err(reject("absolute or invalid relative path"));
        }
        std::path::PathBuf::from(cleaned)
    };
    let mut current = canon_base.clone();
    let mut saw_component = false;
    for component in rel_buf.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => {
                saw_component = true;
                current.push(part);
                let meta = std::fs::symlink_metadata(&current)?;
                if crate::file::is_link(&meta) {
                    return Err(reject("symlink or reparse point is forbidden"));
                }
            }
            _ => return Err(reject("path traversal escapes base directory")),
        }
    }
    if !saw_component {
        return Err(reject("empty buffer path"));
    }
    let canon_target = current.canonicalize()?;
    if !canon_target.starts_with(&canon_base) || !canon_target.is_file() {
        return Err(reject("target escapes base directory or is not a regular file"));
    }
    Ok(canon_target)
}

#[cfg(feature = "gltf-import")]
fn warn_once(warnings: &mut Vec<SkinDiagnostic>, diagnostic: SkinDiagnostic) {
    if warnings.iter().all(|existing| existing.code != diagnostic.code) {
        warnings.push(diagnostic);
    }
}

pub(crate) fn valid_mesh(mesh: &CookedMesh) -> bool {
    mesh.vertices.len() <= u32::MAX as usize && mesh.indices.iter().all(|&index| (index as usize) < mesh.vertices.len())
        && bytemuck::cast_slice::<_, f32>(&mesh.vertices).iter().all(|value| value.is_finite())
        && mesh.aabb_min.iter().chain(&mesh.aabb_max).chain(&mesh.sphere_center).all(|value| value.is_finite())
        && mesh.sphere_radius.is_finite() && mesh.sphere_radius >= 0.0
        && mesh.aabb_min.iter().zip(&mesh.aabb_max).all(|(min, max)| min <= max)
}

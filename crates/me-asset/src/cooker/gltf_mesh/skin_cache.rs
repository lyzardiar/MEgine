use super::{CookedMeshHeader, cook_mesh_geometry};
use crate::cooker::{CookCache, CookKey, CookedMesh, CookedVertex, read_mcook_parts};
use crate::gltf_skin::{cook_clips, cook_primitive_weights, cook_skeleton, valid_clips, valid_skeleton, validate_cooked_weights};
use crate::{AssetError, CookedAnimClip, CookedGltfMesh, CookedSkeleton, CookedSkin, GltfSkinDiagnostic, GltfSkinDiagnosticCode as Code, SkinVertexData};
use gltf::json::validation::Validate;
use rkyv::{Archive, Deserialize, Serialize};
use std::path::Path;

const GLTF_MESH_TAG: &[u8] = b"gltf_mesh_v5";

#[derive(Archive, Serialize, Deserialize)]
struct SkinMeshHeader {
    key: [u8; 32],
    mesh: CookedMeshHeader,
    skin: Option<(CookedSkeleton, Vec<CookedAnimClip>)>,
    diagnostics: Vec<GltfSkinDiagnostic>,
}

struct GltfSource {
    document: gltf::Document,
    buffers: Vec<gltf::buffer::Data>,
    selected_meshes: Vec<bool>,
    skin_index: u32,
    skin_fault: Option<GltfSkinDiagnostic>,
    key: CookKey,
}

/// Cook a glTF/GLB into Slot 0 and, if valid for the requested skin, Slot 1, rig and clips.
/// Pass zero for the default skin. On a static model this returns Slot 0 alone.
/// Skeleton and weight faults return Slot 0 with a fatal diagnostic in the result.
pub fn cook_gltf_mesh_with_skin(cache: &CookCache, path: &Path, skin_index: u32) -> Result<CookedGltfMesh, AssetError> {
    let source = GltfSource::read(path, skin_index)?;
    if let Ok(cooked) = load_cached(cache, source.key, skin_index) { return Ok(cooked); }
    cook_and_cache(cache, source)
}

pub fn cook_gltf_mesh_with_skin_uncached(path: &Path, skin_index: u32) -> Result<CookedGltfMesh, AssetError> {
    Ok(GltfSource::read(path, skin_index)?.cook())
}

/// Current v5 key includes the source file, selected skin and ordered buffer contents.
pub fn gltf_mesh_cook_key(path: &Path, skin_index: u32) -> Result<CookKey, AssetError> {
    Ok(GltfSource::read(path, skin_index)?.key)
}

/// Invalidate just the current content and skin's cached artifact.
pub fn invalidate_gltf_mesh(cache: &CookCache, path: &Path, skin_index: u32) -> Result<bool, AssetError> {
    let key = gltf_mesh_cook_key(path, skin_index)?;
    match std::fs::remove_file(cache.path_for(key)) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Force validation and atomically replace only the selected content and skin's entry.
pub fn reimport_gltf_mesh_with_skin(cache: &CookCache, path: &Path, skin_index: u32) -> Result<CookedGltfMesh, AssetError> {
    cook_and_cache(cache, GltfSource::read(path, skin_index)?)
}

impl GltfSource {
    fn read(path: &Path, skin_index: u32) -> Result<Self, AssetError> {
        let raw = std::fs::read(path)?;
        let gltf::Gltf { document, blob } = gltf::Gltf::from_slice_without_validation(&raw).map_err(gltf_error)?;
        let root = document.as_json();
        let mut errors = Vec::new();
        root.validate(root, gltf::json::Path::new, &mut |path, error| errors.push((path(), error)));
        let mut selected_meshes = vec![false; root.meshes.len()];
        for node in &root.nodes {
            if node.skin.is_some_and(|skin| skin.value() == skin_index as usize)
                && let Some(mesh) = node.mesh.and_then(|mesh| selected_meshes.get_mut(mesh.value())) {
                *mesh = true;
            }
        }
        let (document, skin_fault) = validate_document(document, errors, skin_index)?;

        let buffers = gltf::import_buffers(&document, path.parent(), blob).map_err(gltf_error)?;
        // Hash the buffer ordinals as well as their contents because CookKey sorts dependencies.
        let mut inputs = blake3::Hasher::new();
        inputs.update(&skin_index.to_le_bytes());
        for buffer in &buffers { inputs.update(blake3::hash(&buffer.0).as_bytes()); }
        let key = CookKey::compute(&raw, &[*inputs.finalize().as_bytes()], GLTF_MESH_TAG);
        Ok(Self { document, buffers, selected_meshes, skin_index, skin_fault, key })
    }

    fn cook(self) -> CookedGltfMesh {
        let Self { document, buffers, selected_meshes, skin_index, skin_fault, .. } = self;
        let selected = selected_meshes.iter().any(|&selected| selected);
        let mut diagnostics = Vec::new();
        let mut fatal = skin_fault;
        let skeleton = if fatal.is_some() {
            None
        } else if let Some(skin) = document.skins().nth(skin_index as usize) {
            match cook_skeleton(&document, skin, &buffers) {
                Ok(skeleton) if selected => Some(skeleton),
                Ok(_) => {
                    fatal = Some(GltfSkinDiagnostic::new(Code::InvalidSkeleton, skin_index, "skin is not bound to a mesh node"));
                    None
                }
                Err(fault) => {
                    fatal = Some(fault);
                    None
                }
            }
        } else {
            if skin_index != 0 || document.skins().len() != 0 {
                fatal = Some(GltfSkinDiagnostic::new(Code::InvalidSkeleton, skin_index, "skin index out of range"));
            }
            None
        };

        let mut vertices = Vec::new();
        let mesh = cook_mesh_geometry(&document, &buffers, |index| !selected || selected_meshes[index], |mesh_index, primitive, base, count| {
            if let Some(skeleton) = &skeleton && fatal.is_none() {
                match cook_primitive_weights(primitive, &buffers, skeleton, mesh_index, base, count, &mut vertices) {
                    Ok(true) if !diagnostics.iter().any(|item: &GltfSkinDiagnostic| item.code == Code::ExtraInfluencesTruncated) => {
                        let mut diagnostic = GltfSkinDiagnostic::new(Code::ExtraInfluencesTruncated, skin_index, "extra influences truncated and retained weights renormalized");
                        diagnostic.mesh_index = Some(mesh_index as u32);
                        diagnostic.primitive_index = Some(primitive.index() as u32);
                        diagnostics.push(diagnostic);
                    }
                    Ok(_) => {}
                    Err(fault) => fatal = Some(fault),
                }
            }
        });
        let skin = skeleton.filter(|_| fatal.is_none()).and_then(|skeleton| {
            if vertices.is_empty() {
                fatal = Some(GltfSkinDiagnostic::new(Code::InvalidWeights, skin_index, "skin has no vertices"));
                return None;
            }
            match cook_clips(&document, &buffers, &skeleton, &mut diagnostics) {
                Ok(clips) => Some(CookedSkin { vertices, skeleton, clips }),
                Err(fault) => {
                    fatal = Some(fault);
                    None
                }
            }
        });
        diagnostics.extend(fatal);
        CookedGltfMesh { mesh, skin, diagnostics }
    }
}

fn validate_document(
    document: gltf::Document, errors: Vec<(gltf::json::Path, gltf::json::validation::Error)>, skin_index: u32,
) -> Result<(gltf::Document, Option<GltfSkinDiagnostic>), AssetError> {
    if errors.is_empty() { return Ok((document, None)); }
    let mut root = document.into_json();
    let mut fault = None;
    for (path, _) in &errors {
        if let Some((index, field)) = indexed_path(&path.0, "skins[") {
            if index == skin_index as usize && fault.is_none() {
                let code = if field == ".inverseBindMatrices" { Code::InvalidInverseBindMatrix } else { Code::InvalidSkeleton };
                let mut diagnostic = GltfSkinDiagnostic::new(code, skin_index, format!("invalid skin reference at {path}"));
                diagnostic.joint_index = indexed_path(field, ".joints[").map(|(index, _)| index as u32);
                fault = Some(diagnostic);
            }
            // Discard only the broken skin's references. Keep all other skin indices stable.
            let skin = &mut root.skins[index];
            skin.joints.clear();
            skin.inverse_bind_matrices = None;
            skin.skeleton = None;
        } else if let Some((index, ".skin")) = indexed_path(&path.0, "nodes[") {
            if root.nodes[index].skin.is_some_and(|skin| skin.value() == skin_index as usize) && fault.is_none() {
                fault = Some(GltfSkinDiagnostic::new(Code::InvalidSkeleton, skin_index, format!("invalid skin reference at {path}")));
            }
            root.nodes[index].skin = None;
        } else if let Some((mesh, field)) = indexed_path(&path.0, "meshes[")
            && let Some((primitive, field)) = indexed_path(field, ".primitives[")
            && let Some(attribute) = field.strip_prefix(".attributes[\"").and_then(|name| name.strip_suffix("\"]"))
            && (attribute.starts_with("JOINTS_") || attribute.starts_with("WEIGHTS_")) {
            // Let the skin reader diagnose the missing attribute with its primitive context.
            root.meshes[mesh].primitives[primitive].attributes.retain(|semantic, _| semantic.to_string() != attribute);
        } else {
            return Err(gltf_error(gltf::Error::Validation(errors)));
        }
    }
    Ok((gltf::Document::from_json(root).map_err(gltf_error)?, fault))
}

fn indexed_path<'a>(path: &'a str, prefix: &str) -> Option<(usize, &'a str)> {
    let (index, suffix) = path.strip_prefix(prefix)?.split_once(']')?;
    Some((index.parse().ok()?, suffix))
}

fn gltf_error(error: gltf::Error) -> AssetError { AssetError::Gltf(error.to_string()) }

fn cook_and_cache(cache: &CookCache, source: GltfSource) -> Result<CookedGltfMesh, AssetError> {
    let key = source.key;
    let cooked = source.cook();
    let CookedGltfMesh { mesh, skin, diagnostics } = &cooked;
    let header = SkinMeshHeader {
        key: key.0,
        mesh: CookedMeshHeader::from_mesh(mesh),
        skin: skin.as_ref().map(|skin| (skin.skeleton.clone(), skin.clips.clone())),
        diagnostics: diagnostics.clone(),
    };
    let header = rkyv::to_bytes::<rkyv::rancor::Error>(&header).map_err(|error| AssetError::CorruptCooked(error.to_string()))?;
    let skin_bytes = skin.as_ref().map_or(&[][..], |skin| bytemuck::cast_slice(&skin.vertices));
    let mut payload = mesh_bytes(mesh, skin_bytes.len());
    payload.extend_from_slice(skin_bytes);
    cache.write_mcook(key, &header, &payload)?;
    Ok(cooked)
}

fn load_cached(cache: &CookCache, key: CookKey, skin_index: u32) -> Result<CookedGltfMesh, AssetError> {
    let (header, payload) = read_mcook_parts(&cache.path_for(key))?;
    let header = rkyv::from_bytes::<SkinMeshHeader, rkyv::rancor::Error>(&header).map_err(|error| AssetError::CorruptCooked(error.to_string()))?;
    let invalid = || AssetError::CorruptCooked("invalid v5 mesh or skin data".into());
    if header.key != key.0 || header.diagnostics.iter().any(|diagnostic| diagnostic.skin_index != skin_index) { return Err(invalid()); }
    let skin_bytes = header.skin.as_ref().map_or(0, |_| header.mesh.vertex_count as usize * std::mem::size_of::<SkinVertexData>());
    let (mesh, tail) = header.mesh.read_payload(&payload, skin_bytes)?;
    let skin = if let Some((skeleton, clips)) = header.skin {
        let vertices: &[SkinVertexData] = bytemuck::try_cast_slice(tail).map_err(|_| invalid())?;
        if vertices.is_empty() || skeleton.skin_index != skin_index || !valid_skeleton(&skeleton) || !valid_clips(&clips, skeleton.joints.len())
            || !validate_cooked_weights(vertices, skeleton.joints.len()) || header.diagnostics.iter().any(|diagnostic| diagnostic.code.is_error()) {
            return Err(invalid());
        }
        Some(CookedSkin { vertices: vertices.to_vec(), skeleton, clips })
    } else {
        None
    };
    Ok(CookedGltfMesh { mesh, skin, diagnostics: header.diagnostics })
}

pub(super) fn mesh_bytes(mesh: &CookedMesh, extra_capacity: usize) -> Vec<u8> {
    let vertex_bytes = bytemuck::cast_slice(&mesh.vertices);
    let index_bytes = bytemuck::cast_slice(&mesh.indices);
    let mut payload = Vec::with_capacity(vertex_bytes.len() + index_bytes.len() + extra_capacity);
    payload.extend_from_slice(vertex_bytes);
    payload.extend_from_slice(index_bytes);
    payload
}

impl CookedMeshHeader {
    pub(super) fn from_mesh(mesh: &CookedMesh) -> Self {
        Self {
            vertex_count: mesh.vertices.len() as u32,
            index_count: mesh.indices.len() as u32,
            aabb_min: mesh.aabb_min,
            aabb_max: mesh.aabb_max,
            sphere_center: mesh.sphere_center,
            sphere_radius: mesh.sphere_radius,
        }
    }

    pub(super) fn read_payload<'a>(&self, payload: &'a [u8], tail_len: usize) -> Result<(CookedMesh, &'a [u8]), AssetError> {
        let vertices_len = self.vertex_count as usize * std::mem::size_of::<CookedVertex>();
        let indices_len = self.index_count as usize * std::mem::size_of::<u32>();
        let invalid = || AssetError::CorruptCooked("mesh payload byte count or alignment mismatch".into());
        if payload.len() != vertices_len + indices_len + tail_len { return Err(invalid()); }
        let (vertices, remaining) = payload.split_at(vertices_len);
        let (indices, tail) = remaining.split_at(indices_len);
        let mesh = CookedMesh {
            vertices: bytemuck::try_cast_slice(vertices).map_err(|_| invalid())?.to_vec(),
            indices: bytemuck::try_cast_slice(indices).map_err(|_| invalid())?.to_vec(),
            aabb_min: self.aabb_min,
            aabb_max: self.aabb_max,
            sphere_center: self.sphere_center,
            sphere_radius: self.sphere_radius,
        };
        Ok((mesh, tail))
    }
}

//! Read only the static triangle streams needed for a thumbnail. The full
//! asset cooker also handles textures, tangents, skins and animations.

use super::{Primitive, Vertex};
use glam::{Mat3, Mat4, Vec3};
use gltf::accessor::{DataType, Dimensions, util::ItemIter};
use gltf::json::{self, Index, validation::Checked::Valid};
use gltf::mesh::{Mode, Semantic};
use std::{fs, io::Read, path::{Path, PathBuf}};

const FILE_LIMIT: u64 = 16 * 1024 * 1024;
const JSON_LIMIT: usize = 2 * 1024 * 1024;
const MAX_JSON_ITEMS: usize = 32_768;

pub(super) fn load(
    path: &Path, external: impl FnMut(&Path, u64) -> Option<Vec<u8>>,
) -> Option<Vec<Primitive>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > FILE_LIMIT {
        return None;
    }
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("obj")) {
        return primitives_from_cooked(me_asset::obj_import::cook_obj_model(path).ok()?);
    }
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("fbx")) {
        return primitives_from_cooked(me_asset::fbx_import::cook_fbx_model(path).ok()?);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize + 1);
    fs::File::open(path)
        .ok()?
        .take(meta.len() + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 != meta.len() {
        return None;
    }
    parse_with_buffers(bytes, external)
}

#[cfg(test)]
pub(super) fn parse(bytes: Vec<u8>) -> Option<Vec<Primitive>> {
    parse_with_buffers(bytes, |_, _| None)
}

fn primitives_from_cooked(cooked: me_asset::gltf_skin::CookedGltfModel) -> Option<Vec<Primitive>> {
    let vertices: Vec<Vertex> = cooked
        .mesh
        .vertices
        .iter()
        .map(|v| Vertex {
            position: Vec3::from_array(v.position),
            normal: Vec3::from_array(v.normal),
        })
        .collect();
    if vertices.is_empty() || cooked.mesh.indices.is_empty() {
        return None;
    }
    let color_of = |slot: Option<usize>| -> Vec3 {
        let factor = slot
            .and_then(|i| cooked.materials.get(i))
            .map_or(cooked.material.base_color, |m| m.base_color);
        Vec3::new(factor[0], factor[1], factor[2])
            .clamp(Vec3::ZERO, Vec3::ONE)
            .sqrt()
    };
    if cooked.sections.is_empty() {
        return Some(vec![Primitive {
            vertices,
            indices: cooked.mesh.indices,
            color: color_of(None),
            surface: None,
        }]);
    }
    let mut primitives = Vec::with_capacity(cooked.sections.len());
    for section in &cooked.sections {
        let start = section.first_index as usize;
        let end = start.checked_add(section.index_count as usize)?;
        let indices = cooked.mesh.indices.get(start..end)?.to_vec();
        if indices.is_empty() || indices.len() % 3 != 0 {
            continue;
        }
        primitives.push(Primitive {
            vertices: vertices.clone(),
            indices,
            color: color_of(Some(section.material_slot as usize)),
            surface: None,
        });
    }
    (!primitives.is_empty()).then_some(primitives)
}

fn parse_with_buffers(
    bytes: Vec<u8>, mut external: impl FnMut(&Path, u64) -> Option<Vec<u8>>,
) -> Option<Vec<Primitive>> {
    // Check the GLB header before the library subtracts its size from length.
    let json = if bytes.starts_with(b"glTF") {
        let length = u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?);
        let json_len = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?);
        if length as usize != bytes.len() || json_len as usize > JSON_LIMIT {
            return None;
        }
        bytes.get(20..20 + json_len as usize)?
    } else {
        bytes.as_slice()
    };
    // A small JSON array of empty objects can expand into many large structs.
    // Bound the structure before allocating them; base64 payloads don't add items.
    if json.len() > JSON_LIMIT
        || json.len() > MAX_JSON_ITEMS
            && json
                .iter()
                .filter(|&&b| matches!(b, b'{' | b'[' | b','))
                .nth(MAX_JSON_ITEMS)
                .is_some()
    {
        return None;
    }
    // Validate only the references consumed below with checked indexing. The
    // general glTF validator itself indexes POSITION before checking its range.
    let gltf::Gltf { document, mut blob } = gltf::Gltf::from_slice_without_validation(&bytes).ok()?;
    drop(bytes);
    let root = document.as_json();
    if root.asset.version != "2.0" || root.buffers.len() > 64 || root.nodes.len() > 4096 {
        return None;
    }
    let mut bytes_left = FILE_LIMIT;
    let mut buffers = Vec::with_capacity(root.buffers.len());
    for buffer in document.buffers() {
        let declared = root.buffers.get(buffer.index())?.byte_length.0;
        if declared > bytes_left { return None; }
        let data = match buffer.source() {
            gltf::buffer::Source::Uri(uri) if !uri.starts_with("data:") => {
                gltf::buffer::Data(external(&relative_buffer_path(uri)?, bytes_left)?)
            }
            source => gltf::buffer::Data::from_source_and_blob(source, None, &mut blob).ok()?,
        };
        let len = u64::try_from(data.len()).ok()?;
        if len < declared { return None; }
        bytes_left = bytes_left.checked_sub(len)?;
        buffers.push(data);
    }
    let source = Source { root, buffers };
    let mut primitives = Vec::new();
    let mut vertices_left = 200_000usize;
    let mut indices_left = 3 * 250_000usize;
    let mut primitives_left = 2048usize;
    for (mesh, transform) in instances(&document)? {
        let mesh = root.meshes.get(mesh)?;
        primitives_left = primitives_left.checked_sub(mesh.primitives.len())?;
        for primitive in &mesh.primitives {
            if primitive.mode != Valid(Mode::Triangles) {
                continue;
            }
            let positions = *primitive.attributes.get(&Valid(Semantic::Positions))?;
            let count = usize::try_from(root.get(positions)?.count.0).ok()?;
            let indices = match primitive.indices {
                Some(index) => usize::try_from(root.get(index)?.count.0).ok()?,
                None => count,
            };
            vertices_left = vertices_left.checked_sub(count)?;
            indices_left = indices_left.checked_sub(indices)?;
            if indices == 0 || indices % 3 != 0 {
                return None;
            }
            primitives.push(source.primitive(primitive, positions, transform)?);
        }
    }
    Some(primitives)
}

// glTF buffer URIs use percent encoding. Validate the decoded path before
// joining it to the model directory, including encoded absolute and parent paths.
fn relative_buffer_path(uri: &str) -> Option<PathBuf> {
    if uri.len() > 1024 || uri.contains(['?', '#', '\\']) { return None; }
    let mut bytes = uri.as_bytes().iter().copied();
    let mut decoded = Vec::with_capacity(uri.len());
    while let Some(byte) = bytes.next() {
        let byte = if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            ((high << 4) | low) as u8
        } else {
            byte
        };
        if byte.is_ascii_control() || byte == b'\\' { return None; }
        decoded.push(byte);
    }
    let decoded = std::str::from_utf8(&decoded).ok()?;
    let path = me_project::relative_path(Path::new(decoded)).ok()?;
    (path.components().count() <= 16).then_some(path)
}

fn instances(document: &gltf::Document) -> Option<Vec<(usize, Mat4)>> {
    let root = document.as_json();
    let view = glam::camera::rh::view::look_to_mat4(Vec3::ZERO, -Vec3::ONE.normalize(), Vec3::Y);
    if root.scenes.is_empty() {
        return Some((0..root.meshes.len()).map(|i| (i, view)).collect());
    }
    let scene = root.scenes.get(root.scene.map_or(0, |s| s.value()))?;
    if scene.nodes.len() > root.nodes.len() {
        return None;
    }
    let mut pending = Vec::new();
    let mut seen = vec![false; root.nodes.len()];
    let mut result = Vec::new();
    for index in &scene.nodes {
        pending.push((index.value(), view));
    }
    while let Some((index, parent)) = pending.pop() {
        // glTF nodes form a forest; reject cycles or repeated parentage.
        if std::mem::replace(seen.get_mut(index)?, true) {
            return None;
        }
        let node = root.nodes.get(index)?;
        let transform = document.nodes().nth(index)?.transform().matrix();
        let model_view = parent * Mat4::from_cols_array_2d(&transform);
        if !model_view.is_finite() || model_view.row(3) != glam::Vec4::W {
            return None;
        }
        if let Some(mesh) = node.mesh {
            result.push((mesh.value(), model_view));
        }
        let children = node.children.as_deref().unwrap_or_default();
        if pending.len() + children.len() > root.nodes.len() {
            return None;
        }
        for child in children {
            pending.push((child.value(), model_view));
        }
    }
    Some(result)
}

type Accessor = Index<json::accessor::Accessor>;

struct Source<'a> {
    root: &'a json::Root,
    buffers: Vec<gltf::buffer::Data>,
}

impl Source<'_> {
    fn primitive(
        &self,
        primitive: &json::mesh::Primitive,
        positions: Accessor,
        transform: Mat4,
    ) -> Option<Primitive> {
        let normal_matrix = Mat3::from_mat4(transform).inverse_or_zero().transpose();
        let positions = self.vectors(positions)?;
        let mut normals = match primitive.attributes.get(&Valid(Semantic::Normals)) {
            Some(&index) => {
                let stream = self.vectors(index)?;
                if stream.len() != positions.len() {
                    return None;
                }
                Some(stream)
            }
            None => None,
        };
        let mut vertices = Vec::with_capacity(positions.len());
        for point in positions {
            let position = transform.transform_point3(Vec3::from_array(point));
            if !position.is_finite() {
                return None;
            }
            let normal = match &mut normals {
                Some(stream) => {
                    (normal_matrix * Vec3::from_array(stream.next()?)).normalize_or_zero()
                }
                None => Vec3::ZERO,
            };
            vertices.push(Vertex { position, normal });
        }
        let indices = match primitive.indices {
            Some(index) => {
                let (ty, bytes, stride) = self.stream(index, Dimensions::Scalar)?;
                match ty {
                    DataType::U8 => ItemIter::<u8>::new(bytes, stride).map(u32::from).collect(),
                    DataType::U16 => ItemIter::<u16>::new(bytes, stride).map(u32::from).collect(),
                    DataType::U32 => ItemIter::<u32>::new(bytes, stride).collect(),
                    _ => return None,
                }
            }
            None => (0..vertices.len() as u32).collect(),
        };
        let color = match primitive.material {
            Some(index) => {
                let factor = self
                    .root
                    .get(index)?
                    .pbr_metallic_roughness
                    .base_color_factor
                    .0;
                Vec3::new(factor[0], factor[1], factor[2])
                    .clamp(Vec3::ZERO, Vec3::ONE)
                    .sqrt()
            }
            None => Vec3::new(0.86, 0.91, 0.98),
        };
        Some(Primitive {
            vertices,
            indices,
            color,
            surface: None,
        })
    }

    fn vectors(&self, index: Accessor) -> Option<ItemIter<'_, [f32; 3]>> {
        let (ty, bytes, stride) = self.stream(index, Dimensions::Vec3)?;
        (ty == DataType::F32).then(|| ItemIter::new(bytes, stride))
    }

    fn stream(&self, index: Accessor, dimensions: Dimensions) -> Option<(DataType, &[u8], usize)> {
        let accessor = self.root.get(index)?;
        let Valid(component) = accessor.component_type else {
            return None;
        };
        if accessor.type_ != Valid(dimensions) || accessor.sparse.is_some() || accessor.normalized {
            return None;
        }
        let item = component.0.size() * dimensions.multiplicity();
        let view = self.root.get(accessor.buffer_view?)?;
        let stride = view.byte_stride.map_or(item, |s| s.0);
        if !(item..=json::buffer::MAX_BYTE_STRIDE).contains(&stride) {
            return None;
        }
        let start = view.byte_offset.unwrap_or_default().0;
        let end = start.checked_add(view.byte_length.0)?;
        if end > self.root.get(view.buffer)?.byte_length.0 {
            return None;
        }
        let buffer = self.buffers.get(view.buffer.value())?;
        let bytes = buffer.get(usize::try_from(start).ok()?..usize::try_from(end).ok()?)?;
        let offset = usize::try_from(accessor.byte_offset.unwrap_or_default().0).ok()?;
        let count = usize::try_from(accessor.count.0).ok()?;
        let len = stride
            .checked_mul(count.checked_sub(1)?)?
            .checked_add(item)?;
        Some((
            component.0,
            bytes.get(offset..offset.checked_add(len)?)?,
            stride,
        ))
    }
}

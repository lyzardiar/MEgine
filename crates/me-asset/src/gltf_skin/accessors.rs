//! Validate byte ranges and component types before constructing glTF readers.

use super::Source;
use crate::AssetError;
use gltf::accessor::{Accessor, DataType, Dimensions};
use gltf::json::{Index, accessor, buffer, validation::Checked::Valid};
use gltf::mesh::Semantic;

impl Source {
    pub(super) fn checked_accessor(
        &self, index: Index<accessor::Accessor>, dimensions: Dimensions, types: &[DataType],
    ) -> Option<Accessor<'_>> {
        let root = self.document.as_json();
        let raw = root.accessors.get(index.value())?;
        let Valid(component) = raw.component_type else { return None };
        if raw.type_ != Valid(dimensions) || !types.contains(&component.0) {
            return None;
        }
        let count = usize::try_from(raw.count.0).ok()?;
        if !(1..=u32::MAX as usize).contains(&count) {
            return None;
        }
        let item_size = dimensions.multiplicity() * component.0.size();
        if let Some(view) = raw.buffer_view {
            self.view_items(view, raw.byte_offset.map_or(0, |offset| offset.0), count, item_size)?;
        } else if raw.sparse.is_none() {
            return None;
        }
        if let Some(sparse) = &raw.sparse {
            let sparse_count = usize::try_from(sparse.count.0).ok()?;
            if !(1..=count).contains(&sparse_count) {
                return None;
            }
            let Valid(index_type) = sparse.indices.component_type else { return None };
            let size = index_type.0.size();
            let (indices, stride) = self.view_items(sparse.indices.buffer_view, sparse.indices.byte_offset.0, sparse_count, size)?;
            let mut previous = None;
            for bytes in indices.chunks(stride) {
                let mut value = [0u8; 4];
                value[..size].copy_from_slice(&bytes[..size]);
                let index = u32::from_le_bytes(value) as usize;
                if index >= count || previous.is_some_and(|previous| previous >= index) {
                    return None;
                }
                previous = Some(index);
            }
            self.view_items(sparse.values.buffer_view, sparse.values.byte_offset.0, sparse_count, item_size)?;
        }
        self.document.accessors().nth(index.value())
    }

    fn view_items(&self, view: Index<buffer::View>, offset: u64, count: usize, item_size: usize) -> Option<(&[u8], usize)> {
        let view = self.document.as_json().buffer_views.get(view.value())?;
        let buffer_index = view.buffer.value();
        let buffer = self.buffers.get(buffer_index)?;
        let start = usize::try_from(view.byte_offset.map_or(0, |offset| offset.0)).ok()?;
        let end = start.checked_add(usize::try_from(view.byte_length.0).ok()?)?;
        if end as u64 > self.document.as_json().buffers[buffer_index].byte_length.0 {
            return None;
        }
        let view_bytes = buffer.get(start..end)?;
        let stride = view.byte_stride.map_or(item_size, |stride| stride.0);
        if stride < item_size {
            return None;
        }
        let offset = usize::try_from(offset).ok()?;
        let end = offset.checked_add(stride.checked_mul(count - 1)?)?.checked_add(item_size)?;
        Some((view_bytes.get(offset..end)?, stride))
    }

    pub(super) fn validate_geometry(&self, mesh_index: usize, primitive: &gltf::Primitive<'_>) -> Result<(), AssetError> {
        use DataType::*;
        use Dimensions::*;

        let raw = &self.document.as_json().meshes[mesh_index].primitives[primitive.index()];
        let geometry_error = |attribute| AssetError::Gltf(format!("invalid {attribute} in mesh {mesh_index}, primitive {}", primitive.index()));
        let vertex_count = raw.attributes.get(&Valid(Semantic::Positions))
            .and_then(|index| self.checked_accessor(*index, Vec3, &[F32]))
            .ok_or_else(|| geometry_error("POSITION"))?.count();
        for (semantic, dimensions, types, label) in [
            (Semantic::Normals, Vec3, &[F32][..], "NORMAL"),
            (Semantic::Tangents, Vec4, &[F32][..], "TANGENT"),
            (Semantic::TexCoords(0), Vec2, &[F32, U8, U16][..], "TEXCOORD_0"),
        ] {
            if let Some(index) = raw.attributes.get(&Valid(semantic)) {
                self.checked_accessor(*index, dimensions, types).ok_or_else(|| geometry_error(label))?;
            }
        }
        if let Some(index) = raw.indices {
            self.checked_accessor(index, Scalar, &[U8, U16, U32]).ok_or_else(|| geometry_error("indices"))?;
            let reader = primitive.reader(|buffer| Some(&self.buffers[buffer.index()]));
            let mut indices = reader.read_indices().ok_or_else(|| geometry_error("indices"))?.into_u32();
            if indices.any(|index| index as usize >= vertex_count) {
                return Err(geometry_error("indices"));
            }
        }
        Ok(())
    }
}

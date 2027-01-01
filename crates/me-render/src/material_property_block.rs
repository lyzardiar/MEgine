//! Per-entity material property overrides packed into `GpuDrawObject.custom_params`
//! without allocating extra BindGroups or breaking GPU instancing batches.

use crate::ExtractedMeshDraw;
use me_ecs::Component;
use std::collections::HashMap;

/// Maximum number of `f32` custom parameter slots (`4 × vec4<f32>`).
pub const MAX_MATERIAL_CUSTOM_FLOATS: usize = 16;

/// Key convertible to a 64-bit FNV-1a property identifier matching `me_asset::surface_shader::PropertyId`.
pub trait IntoMaterialPropertyId: Copy {
    fn into_property_id(self) -> u64;
}

impl IntoMaterialPropertyId for u64 {
    #[inline]
    fn into_property_id(self) -> u64 {
        self
    }
}

impl IntoMaterialPropertyId for &str {
    #[inline]
    fn into_property_id(self) -> u64 {
        fnv1a_property_id(self)
    }
}

#[cfg(feature = "surface-shader")]
impl IntoMaterialPropertyId for me_asset::surface_shader::PropertyId {
    #[inline]
    fn into_property_id(self) -> u64 {
        self.0
    }
}

/// Computes the same 64-bit FNV-1a hash as `me_asset::surface_shader::PropertyId::from_name`.
pub const fn fnv1a_property_id(name: &str) -> u64 {
    let bytes = name.as_bytes();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    hash
}

/// Per-entity material override block supporting O(1) Blackboard property IDs,
/// direct `(vec_idx, comp)` slot overrides, and standard PBR base property overrides.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct MaterialPropertyBlock {
    base_color: Option<[f32; 4]>,
    metallic: Option<f32>,
    roughness: Option<f32>,
    emissive: Option<[f32; 3]>,
    alpha_cutoff: Option<f32>,
    uv_transform: Option<([f32; 2], [f32; 2])>,
    by_id: HashMap<u64, ([f32; 4], u8)>,
    slot_overrides: [Option<f32>; MAX_MATERIAL_CUSTOM_FLOATS],
}

impl MaterialPropertyBlock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_float(&mut self, id: impl IntoMaterialPropertyId, value: f32) -> &mut Self {
        self.by_id.insert(id.into_property_id(), ([value, 0.0, 0.0, 0.0], 1));
        self
    }

    pub fn set_vec2(&mut self, id: impl IntoMaterialPropertyId, value: [f32; 2]) -> &mut Self {
        self.by_id.insert(id.into_property_id(), ([value[0], value[1], 0.0, 0.0], 2));
        self
    }

    pub fn set_vec3(&mut self, id: impl IntoMaterialPropertyId, value: [f32; 3]) -> &mut Self {
        self.by_id.insert(id.into_property_id(), ([value[0], value[1], value[2], 0.0], 3));
        self
    }

    pub fn set_vec4(&mut self, id: impl IntoMaterialPropertyId, value: [f32; 4]) -> &mut Self {
        self.by_id.insert(id.into_property_id(), (value, 4));
        self
    }

    pub fn set_color(&mut self, id: impl IntoMaterialPropertyId, value: [f32; 4]) -> &mut Self {
        self.set_vec4(id, value)
    }

    pub fn set_slot_f32(&mut self, vec_idx: usize, comp: usize, value: f32) -> &mut Self {
        if vec_idx < 4 && comp < 4 {
            self.slot_overrides[vec_idx * 4 + comp] = Some(value);
        }
        self
    }

    pub fn set_slot_vec4(&mut self, vec_idx: usize, value: [f32; 4]) -> &mut Self {
        if vec_idx < 4 {
            let base = vec_idx * 4;
            for (comp, &v) in value.iter().enumerate() {
                self.slot_overrides[base + comp] = Some(v);
            }
        }
        self
    }

    pub fn set_base_color(&mut self, color: [f32; 4]) -> &mut Self {
        self.base_color = Some(color);
        self
    }

    pub fn set_metallic(&mut self, metallic: f32) -> &mut Self {
        self.metallic = Some(metallic);
        self
    }

    pub fn set_roughness(&mut self, roughness: f32) -> &mut Self {
        self.roughness = Some(roughness);
        self
    }

    pub fn set_emissive(&mut self, emissive: [f32; 3]) -> &mut Self {
        self.emissive = Some(emissive);
        self
    }

    pub fn set_alpha_cutoff(&mut self, cutoff: f32) -> &mut Self {
        self.alpha_cutoff = Some(cutoff);
        self
    }

    pub fn set_uv_transform(&mut self, tiling: [f32; 2], offset: [f32; 2]) -> &mut Self {
        self.uv_transform = Some((tiling, offset));
        self
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn is_empty(&self) -> bool {
        self.base_color.is_none()
            && self.metallic.is_none()
            && self.roughness.is_none()
            && self.emissive.is_none()
            && self.alpha_cutoff.is_none()
            && self.uv_transform.is_none()
            && !self.has_custom_overrides()
    }

    pub fn has_custom_overrides(&self) -> bool {
        !self.by_id.is_empty() || self.slot_overrides.iter().any(Option::is_some)
    }

    pub fn has_id_overrides(&self) -> bool {
        !self.by_id.is_empty()
    }

    /// Applies base material and direct slot overrides to an extracted draw.
    pub fn apply_to_draw(&self, draw: &mut ExtractedMeshDraw) {
        if let Some(color) = self.base_color {
            draw.base_color = color;
        }
        if let Some(metallic) = self.metallic {
            draw.metallic_roughness_model[0] = metallic.clamp(0.0, 1.0);
        }
        if let Some(roughness) = self.roughness {
            draw.metallic_roughness_model[1] = roughness.clamp(0.04, 1.0);
        }
        if let Some(emissive) = self.emissive {
            draw.emissive[0] = emissive[0];
            draw.emissive[1] = emissive[1];
            draw.emissive[2] = emissive[2];
        }
        if let Some(cutoff) = self.alpha_cutoff {
            draw.tex_extra[2] = cutoff;
        }
        if let Some((tiling, offset)) = self.uv_transform {
            draw.uv_scale_offset = [tiling[0], tiling[1], offset[0], offset[1]];
        }
        self.apply_slot_overrides(&mut draw.custom_params);
    }

    /// Applies explicit `(vec_idx, comp)` slot overrides on top of `params`.
    #[inline]
    pub fn apply_slot_overrides(&self, params: &mut [[f32; 4]; 4]) {
        for (idx, value) in self.slot_overrides.iter().enumerate() {
            if let Some(v) = *value {
                params[idx / 4][idx % 4] = v;
            }
        }
    }

    /// Packs `defaults` with property-ID overrides (using `layout`) and direct slot overrides.
    #[cfg(feature = "surface-shader")]
    pub fn pack_custom_params(
        &self,
        defaults: [[f32; 4]; 4],
        layout: Option<&me_asset::surface_shader::PropertyLayout>,
    ) -> [[f32; 4]; 4] {
        let mut out = defaults;
        if let Some(layout) = layout {
            for (&id, &(val, width)) in &self.by_id {
                if let Some(slot) = layout.slot_by_id(me_asset::surface_shader::PropertyId(id)) {
                    let row = &mut out[usize::from(slot.vec4_index)];
                    let start = usize::from(slot.component);
                    let len = usize::from(slot.width.min(width));
                    row[start..start + len].copy_from_slice(&val[..len]);
                }
            }
        }
        self.apply_slot_overrides(&mut out);
        out
    }

    /// Packs `defaults` with direct slot overrides when `surface-shader` is disabled.
    #[cfg(not(feature = "surface-shader"))]
    pub fn pack_custom_params(&self, defaults: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
        let mut out = defaults;
        self.apply_slot_overrides(&mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ExtractedScene;

    #[test]
    fn property_block_overrides_base_fields_and_slots() {
        let mut draw = ExtractedScene::material_preview(None, 1.0).draws[0].clone();
        draw.emissive[3] = 7.0; // normal texture layer must be preserved
        let mut mpb = MaterialPropertyBlock::new();
        assert!(mpb.is_empty());
        mpb.set_base_color([0.1, 0.2, 0.3, 0.4])
            .set_metallic(1.5)
            .set_roughness(0.0)
            .set_emissive([2.0, 3.0, 4.0])
            .set_alpha_cutoff(0.45)
            .set_uv_transform([2.0, 3.0], [0.25, -0.5])
            .set_slot_f32(1, 2, 9.5)
            .set_slot_vec4(3, [1.0, 2.0, 3.0, 4.0]);
        assert!(!mpb.is_empty());
        assert!(mpb.has_custom_overrides());
        mpb.apply_to_draw(&mut draw);

        assert_eq!(draw.base_color, [0.1, 0.2, 0.3, 0.4]);
        assert_eq!(draw.metallic_roughness_model[0], 1.0);
        assert_eq!(draw.metallic_roughness_model[1], 0.04);
        assert_eq!(draw.emissive, [2.0, 3.0, 4.0, 7.0]);
        assert_eq!(draw.tex_extra[2], 0.45);
        assert_eq!(draw.uv_scale_offset, [2.0, 3.0, 0.25, -0.5]);
        assert_eq!(draw.custom_params[1][2], 9.5);
        assert_eq!(draw.custom_params[3], [1.0, 2.0, 3.0, 4.0]);

        mpb.clear();
        assert!(mpb.is_empty());
    }

    #[cfg(feature = "surface-shader")]
    #[test]
    fn property_block_packs_property_ids_and_slot_precedence() {
        use me_asset::surface_shader::{GraphProperty, GraphPropertyKind, PropertyId, PropertyLayout};
        let prop = |name: &str, kind| GraphProperty {
            name: name.into(),
            display_name: name.into(),
            group: String::new(),
            tooltip: String::new(),
            exposed: true,
            kind,
        };
        let props = vec![
            prop("Tint", GraphPropertyKind::Color([0.2, 0.4, 0.6, 1.0])),
            prop("Offset", GraphPropertyKind::Vec2([1.0, 2.0])),
            prop("Rough", GraphPropertyKind::Float(0.5)),
            prop("Dir", GraphPropertyKind::Vec3([0.0, 1.0, 0.0])),
        ];
        let layout = PropertyLayout::build(&props).unwrap();
        let defaults = layout.pack_defaults();
        let mut mpb = MaterialPropertyBlock::new();
        assert_eq!(fnv1a_property_id("Tint"), PropertyId::from_name("Tint").0);
        mpb.set_color(PropertyId::from_name("Tint"), [0.9, 0.8, 0.7, 0.6])
            .set_vec2("Offset", [3.0, 4.0])
            .set_vec3(PropertyId::from_name("Dir").0, [1.0, 0.0, 0.0])
            .set_float("Rough", 0.15);
        let rough = layout.slot_by_name("Rough").unwrap();
        let packed = mpb.pack_custom_params(defaults, Some(&layout));
        assert_eq!(packed[0], [0.9, 0.8, 0.7, 0.6]);
        let dir = layout.slot_by_name("Dir").unwrap();
        assert_eq!(&packed[usize::from(dir.vec4_index)][usize::from(dir.component)..usize::from(dir.component + 3)], &[1.0, 0.0, 0.0]);
        let off = layout.slot_by_name("Offset").unwrap();
        assert_eq!(&packed[usize::from(off.vec4_index)][usize::from(off.component)..usize::from(off.component + 2)], &[3.0, 4.0]);
        assert_eq!(packed[usize::from(rough.vec4_index)][usize::from(rough.component)], 0.15);

        // Slot override takes precedence over property-ID override.
        mpb.set_slot_f32(usize::from(rough.vec4_index), usize::from(rough.component), 0.77);
        let packed2 = mpb.pack_custom_params(defaults, Some(&layout));
        assert_eq!(packed2[usize::from(rough.vec4_index)][usize::from(rough.component)], 0.77);
    }
}

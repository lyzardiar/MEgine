//! Single-pass MTSDF + outline + soft shadow glyph material packing.

use super::{OrderedQuad, QuadMaterial};

/// Parameters for single-pass MTSDF glyph shading (`QuadMaterial::SDF_GLYPH = 8`).
/// Colors `outline_color` and `shadow_color` are straight-alpha linear RGBA.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SdfGlyphParams {
    /// Full signed-distance range in atlas texels (`0.5 + sd / px_range`).
    pub px_range: f32,
    /// Optional SDF bias applied to the sharp median distance (`0.0` = neutral).
    pub dilation: f32,
    /// Extra screen-independent AA softening added to `0.5 / screen_px_range`.
    pub edge_softness: f32,
    /// Half-texel inset UV clamp `[u0, v0, u1, v1]` preventing atlas neighbor bleed.
    pub uv_clamp: [f32; 4],
    /// Linear RGBA outline color. Set `alpha == 0.0` or `outline_width_sdf <= 0.0` to disable.
    pub outline_color: [f32; 4],
    /// Outline thickness in normalized SDF units (`width_texels / px_range`).
    pub outline_width_sdf: f32,
    /// Linear RGBA drop shadow color. Set `alpha == 0.0` to disable.
    pub shadow_color: [f32; 4],
    /// Shadow edge softness in normalized SDF units.
    pub shadow_softness_sdf: f32,
    /// Shadow sample offset in atlas UV space `[du, dv]`.
    pub shadow_uv_offset: [f32; 2],
}

impl Default for SdfGlyphParams {
    fn default() -> Self {
        Self {
            px_range: 8.0,
            dilation: 0.0,
            edge_softness: 0.0,
            uv_clamp: [0.0, 0.0, 1.0, 1.0],
            outline_color: [0.0; 4],
            outline_width_sdf: 0.0,
            shadow_color: [0.0; 4],
            shadow_softness_sdf: 0.0,
            shadow_uv_offset: [0.0; 2],
        }
    }
}

impl SdfGlyphParams {
    /// Plain MTSDF glyph with half-texel clamp and no outline or shadow.
    pub fn plain(px_range: f32, uv_clamp: [f32; 4]) -> Self {
        Self { px_range, uv_clamp, ..Self::default() }
    }
}

impl QuadMaterial {
    /// Pack MTSDF glyph shading parameters into the unused glyph attribute slots
    /// without changing the 176-byte `QuadInstance` stride.
    pub(super) fn set_sdf_glyph(&mut self, params: SdfGlyphParams) {
        self.kind_texture_filter[0] = Self::SDF_GLYPH;
        self.rect_size_radius = [params.px_range, params.dilation, params.edge_softness];
        self.uv_clamp = params.uv_clamp;
        self.normal_uv_rect = params.outline_color;
        self.normal_uv_clamp = params.shadow_color;
        self.normal_params = [
            params.outline_width_sdf.to_bits(),
            params.shadow_softness_sdf.to_bits(),
            params.shadow_uv_offset[0].to_bits(),
            params.shadow_uv_offset[1].to_bits(),
        ];
    }

    /// Unpack MTSDF glyph shading parameters if this material is `SDF_GLYPH`.
    #[cfg(test)]
    pub(super) fn sdf_glyph_params(&self) -> Option<SdfGlyphParams> {
        if self.kind_texture_filter[0] != Self::SDF_GLYPH {
            return None;
        }
        Some(SdfGlyphParams {
            px_range: self.rect_size_radius[0],
            dilation: self.rect_size_radius[1],
            edge_softness: self.rect_size_radius[2],
            uv_clamp: self.uv_clamp,
            outline_color: self.normal_uv_rect,
            outline_width_sdf: f32::from_bits(self.normal_params[0]),
            shadow_color: self.normal_uv_clamp,
            shadow_softness_sdf: f32::from_bits(self.normal_params[1]),
            shadow_uv_offset: [
                f32::from_bits(self.normal_params[2]),
                f32::from_bits(self.normal_params[3]),
            ],
        })
    }
}

impl OrderedQuad {
    /// Single-pass MTSDF glyph quad with optional outline and soft drop shadow.
    /// `color` is straight-alpha sRGB face tint; `params` colors are linear RGBA.
    pub fn sdf_glyph(
        bounds: [f32; 4],
        uv_rect: [f32; 4],
        color: [f32; 4],
        clip: Option<[f32; 4]>,
        params: SdfGlyphParams,
    ) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.instance.material.uv_rect = uv_rect;
        quad.instance.material.set_sdf_glyph(params);
        quad
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::OrderedQuadKind;

    #[test]
    fn quad_instance_stride_remains_176_bytes_and_params_round_trip() {
        assert_eq!(std::mem::size_of::<super::super::QuadInstance>(), 176);

        let params = SdfGlyphParams {
            px_range: 8.0,
            dilation: 0.0625,
            edge_softness: 0.02,
            uv_clamp: [0.1, 0.2, 0.3, 0.4],
            outline_color: [0.05, 0.1, 0.2, 0.9],
            outline_width_sdf: 0.18,
            shadow_color: [0.0, 0.0, 0.0, 0.55],
            shadow_softness_sdf: 0.25,
            shadow_uv_offset: [0.002, 0.004],
        };
        let quad = OrderedQuad::sdf_glyph([10.0, 20.0, 32.0, 48.0], [0.09, 0.19, 0.31, 0.41], [1.0; 4], None, params);
        let mat = &quad.instance.material;
        assert_eq!(mat.kind_texture_filter[0], QuadMaterial::SDF_GLYPH);
        assert!(mat.is_glyph());
        assert_eq!(mat.kind(), OrderedQuadKind::Glyph);
        assert_eq!(mat.sdf_glyph_params(), Some(params));

        // Legacy bitmap glyph remains untouched and distinct.
        let legacy = OrderedQuad::glyph([0.0, 0.0, 8.0, 8.0], [0.0, 0.0, 1.0, 1.0], [1.0; 4], None);
        assert_eq!(legacy.instance.material.kind_texture_filter[0], QuadMaterial::GLYPH);
        assert!(legacy.instance.material.is_glyph());
        assert_eq!(legacy.instance.material.sdf_glyph_params(), None);
    }

    #[test]
    fn transparent_face_sdf_glyph_culling_respects_outline_and_shadow() {
        let clear = [1.0, 1.0, 1.0, 0.0];
        let uv = [0.0, 0.0, 1.0, 1.0];

        let with_outline = OrderedQuad::sdf_glyph([0.0, 0.0, 8.0, 8.0], uv, clear, None, SdfGlyphParams {
            outline_color: [0.0, 1.0, 1.0, 1.0],
            outline_width_sdf: 0.2,
            ..SdfGlyphParams::default()
        });
        assert!(!with_outline.canvas_vertices_transparent());

        let zero_width_outline = OrderedQuad::sdf_glyph([0.0, 0.0, 8.0, 8.0], uv, clear, None, SdfGlyphParams {
            outline_color: [0.0, 1.0, 1.0, 1.0],
            outline_width_sdf: 0.0,
            ..SdfGlyphParams::default()
        });
        assert!(zero_width_outline.canvas_vertices_transparent());

        let with_shadow = OrderedQuad::sdf_glyph([0.0, 0.0, 8.0, 8.0], uv, clear, None, SdfGlyphParams {
            shadow_color: [0.0, 0.0, 0.0, 0.5],
            ..SdfGlyphParams::default()
        });
        assert!(!with_shadow.canvas_vertices_transparent());

        let fully_transparent = OrderedQuad::sdf_glyph([0.0, 0.0, 8.0, 8.0], uv, clear, None, SdfGlyphParams::default());
        assert!(fully_transparent.canvas_vertices_transparent());
    }

    #[test]
    fn ordered_quad_wgsl_validates_with_sdf_glyph_path_for_all_stages() {
        use wgpu::naga::{
            ShaderStage,
            back::{glsl, pipeline_constants::process_overrides},
            front::wgsl,
            valid::{Capabilities, ValidationFlags, Validator},
        };

        let shader = super::super::gles_ordered_quad_shader(super::super::ORDERED_QUAD_WGSL);
        let module = wgsl::parse_str(&shader).expect("ordered quad WGSL parse");
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .expect("valid ordered quad shader");
        let options = glsl::Options::default();
        for (stage, entry) in [
            (ShaderStage::Vertex, "vs_main"),
            (ShaderStage::Vertex, "vs_projected"),
            (ShaderStage::Vertex, "vs_projected_soft"),
            (ShaderStage::Fragment, "fs_main"),
            (ShaderStage::Fragment, "fs_main_soft"),
        ] {
            let (module, info) = process_overrides(&module, &info, Some((stage, entry)), &Default::default())
                .expect("resolve pipeline constants");
            let pipeline = glsl::PipelineOptions {
                shader_stage: stage,
                entry_point: entry.into(),
                multiview: None,
            };
            glsl::Writer::new(String::new(), &module, &info, &options, &pipeline, Default::default())
                .unwrap()
                .write()
                .unwrap_or_else(|error| panic!("{entry}: {error}"));
        }
    }
}

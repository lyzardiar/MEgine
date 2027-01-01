//! Directional light inputs and the four-attachment render-pass layout.

use super::{LightMap2DPassInfo, LightMap2DPoint};
use me_base::Mat4;

pub(super) const DIRECTIONAL_STRIDE: u32 = 4;
pub(crate) const MAX_DIRECTIONAL_SLICES: usize = 5;
pub(crate) const DIRECTIONAL_BASIS_WGSL: &str = include_str!("basis.wgsl");

#[derive(Clone, Copy, Debug)]
pub struct LightMap2DDirectionalPoint<'a> {
    pub light: LightMap2DPoint<'a>,
    /// Positive height above the world XY plane. Scene authoring supplies a validated value.
    pub height: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct LightMap2DDirectionalSlice<'a> {
    pub global_linear_rgb: [f32; 3],
    pub points: &'a [LightMap2DDirectionalPoint<'a>],
}

#[derive(Clone, Copy, Debug)]
pub struct LightMap2DDirectionalFrame<'a> {
    pub size: [u32; 2],
    pub view_proj: Mat4,
    /// Up to five logical sorting-layer classes. Each class uses four physical layers.
    pub slices: &'a [LightMap2DDirectionalSlice<'a>],
}

pub(super) fn color_attachments_with_basis<'a>(
    info: &LightMap2DPassInfo<'a>,
) -> [Option<wgpu::RenderPassColorAttachment<'a>>; 4] {
    let attachment = |view, load| Some(wgpu::RenderPassColorAttachment {
        view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
    });
    let mut colors = [attachment(info.color, info.color_load), None, None, None];
    if let Some(directional) = info.directional_colors {
        let clear_pass = matches!(info.color_load, wgpu::LoadOp::Clear(_));
        for (i, (slot, view)) in colors[1..].iter_mut().zip(directional).enumerate() {
            let load = if clear_pass {
                let c = info.basis_clear.map_or([0.0; 3], |b| b[i]);
                wgpu::LoadOp::Clear(wgpu::Color { r: c[0], g: c[1], b: c[2], a: 1.0 })
            } else {
                info.color_load
            };
            *slot = attachment(view, load);
        }
    }
    colors
}

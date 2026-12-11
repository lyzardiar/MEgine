//! Convex clipping in the plane of a quad, with homogeneous output for rasterization.

use crate::ordered_quad::{OrderedQuad, QuadMaterial};
use crate::draw_truncate::OrderedQuadDebugSource;
use crate::OrderedQuadSource;
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Vec2, Vec3, Vec4};
use std::sync::Arc;

const FULL_UNIT_CORNERS: [Vec2; 4] = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];

/// One inward feather in common Canvas logical pixels, after hard-clip intersection.
#[derive(Clone, Copy, Debug)]
pub struct CanvasSoftClip {
    rows: [[f32; 4]; 2],
}

impl CanvasSoftClip {
    /// Return the effective fade for a non-empty rectangle with nonzero softness.
    pub fn new(min: [f32; 2], max: [f32; 2], authored: [u32; 2]) -> Option<Self> {
        let edges = [min[0], min[1], max[0], max[1]];
        if authored == [0, 0] || !valid_edges(edges) { return None; }
        let softness = |axis: usize| (authored[axis].min(1024) as f32).min((max[axis] - min[axis]) * 0.5);
        let [x, y] = [softness(0), softness(1)];
        (x > 0.0 || y > 0.0).then_some(Self { rows: [edges, [x, y, 0.0, 0.0]] })
    }

    /// Shader rows are `[min_x, min_y, max_x, max_y]` and `[s_x, s_y, 0, 0]`.
    pub fn shader_rows(&self) -> [[f32; 4]; 2] { self.rows }
}

/// A local XY rectangle `[x, y, width, height]` and the transform from the common plane into it.
/// Pass every inherited rectangle in the chain. An empty rectangle suppresses the whole primitive.
#[derive(Clone, Copy, Debug)]
pub struct OrientedClip {
    bounds: [f32; 4],
    plane_to_local: Mat4,
}

impl OrientedClip {
    pub fn new(bounds: [f32; 4], plane_to_local: Mat4) -> Self {
        Self { bounds, plane_to_local }
    }
}

#[derive(Clone, Debug)]
pub struct ProjectedQuad {
    pub(super) material: QuadMaterial,
    polygon: Vec<ProjectedCorner>,
    pub(super) source: Option<OrderedQuadDebugSource>,
    canvas_plane: [[f32; 2]; 3],
    canvas_soft_clips: Option<Arc<[CanvasSoftClip]>>,
}

impl ProjectedQuad {
    pub(super) fn uses_glyph_atlas(&self) -> bool { self.material.is_glyph() }
    /// Bounding rectangle of the surviving polygon in the uncut quad's unit space.
    pub fn unit_bounds(&self) -> [Vec2; 2] {
        let first = Vec2::from_array(self.polygon[0].corner);
        self.polygon.iter().skip(1).fold([first; 2], |[min, max], corner| {
            let point = Vec2::from_array(corner.corner);
            [min.min(point), max.max(point)]
        })
    }

    /// Attach inherited soft clips without altering the hard-clipped polygon or its material.
    pub fn with_canvas_soft_clips(mut self, clips: Arc<[CanvasSoftClip]>) -> Self {
        self.canvas_soft_clips = (!clips.is_empty()).then_some(clips);
        self
    }

    /// Canvas XY origin, X axis, and Y axis of the original unit quad, followed by the clip chain.
    /// Reconstruct positions after perspective-correct interpolation of the original unit corners.
    pub(crate) fn canvas_soft_clip_parameters(&self) -> Option<([[f32; 2]; 3], &[CanvasSoftClip])> {
        Some((self.canvas_plane, self.canvas_soft_clips.as_deref()?))
    }

    pub(super) fn with_effect_atlas(mut self, edges: [u32; 4], size: [u32; 2], outline: bool) -> Self {
        self.material.use_effect_atlas(edges, size, outline);
        self
    }
    /// Build from a local-pixel quad (solid, sprite, missing sprite or glyph).
    /// The quad's origin is the UV origin, and increasing local X/Y follow its UV axes.
    /// `local_to_plane` and the clip rectangles' transforms are affine. `plane_to_clip`
    /// maps the common plane to the final target's homogeneous WGPU clip coordinates.
    /// `target_clip` is an optional final target rectangle `[x, y, width, height]` in pixels.
    pub fn new(quad: OrderedQuad, local_to_plane: Mat4, plane_to_clip: Mat4, clips: &[OrientedClip], target_clip: Option<[f32; 4]>) -> Option<Self> {
        Self::from_unit_corners(quad, &FULL_UNIT_CORNERS, local_to_plane, plane_to_clip, clips, target_clip)
    }

    /// Project a convex polygon expressed in the quad's original unit coordinate system.
    /// Material sampling and corner-dependent effects stay anchored to the entire quad.
    pub fn from_unit_corners(quad: OrderedQuad, unit_corners: &[Vec2], local_to_plane: Mat4, plane_to_clip: Mat4, clips: &[OrientedClip], target_clip: Option<[f32; 4]>) -> Option<Self> {
        if unit_corners.len() < 3 || unit_corners.iter().any(|p| !p.is_finite() || !p.cmpge(Vec2::ZERO).all() || !p.cmple(Vec2::ONE).all()) { return None; }
        let instance = quad.instance;
        let corner_to_local = Mat4::from_cols(
            Vec3::from_array(instance.axis_x).extend(0.0), Vec3::from_array(instance.axis_y).extend(0.0),
            Vec4::Z, Vec3::from_array(instance.origin).extend(1.0),
        );

        let mut polygon = ClipPolygon { points: unit_corners.to_vec(), scratch: Vec::new() };
        let mut material = instance.material;
        if material.clip_edges != QuadMaterial::UNCLIPPED
            && !polygon.clip_rect(material.clip_edges, corner_to_local)
        {
            return None;
        }
        let corner_to_plane = local_to_plane * corner_to_local;
        for clip in clips {
            let edges = QuadMaterial::rect_edges(clip.bounds);
            if !polygon.clip_rect(edges, clip.plane_to_local * corner_to_plane) { return None; }
        }
        material.clip_edges = target_clip.map_or(QuadMaterial::UNCLIPPED, QuadMaterial::rect_edges);
        if target_clip.is_some() && !valid_edges(material.clip_edges) { return None; }

        let corner_to_clip = plane_to_clip * corner_to_plane;
        let clip_corner = |p| transform_corner(corner_to_clip, p);
        // Test before dividing by W, so edges crossing the eye or near plane remain valid.
        for plane in [
            Vec4::new(1.0, 0.0, 0.0, 1.0), Vec4::new(-1.0, 0.0, 0.0, 1.0),
            Vec4::new(0.0, 1.0, 0.0, 1.0), Vec4::new(0.0, -1.0, 0.0, 1.0),
            Vec4::Z, Vec4::new(0.0, 0.0, -1.0, 1.0),
        ] {
            if !polygon.clip(|p| plane.dot(clip_corner(p))) { return None; }
        }
        let polygon: Vec<_> = polygon.points.into_iter().map(|corner| ProjectedCorner {
            position: clip_corner(corner).to_array(),
            corner: corner.to_array(),
        }).collect();
        if polygon.iter().any(|p| p.position[3] <= 0.0 || !Vec4::from_array(p.position).is_finite()) { return None; }
        let anchor = polygon[0].ndc_xy();
        if !polygon[1..].windows(2).any(|edge| (edge[0].ndc_xy() - anchor).perp_dot(edge[1].ndc_xy() - anchor) != 0.0) { return None; }
        let canvas_plane = [corner_to_plane.w_axis, corner_to_plane.x_axis, corner_to_plane.y_axis]
            .map(|column| column.truncate().truncate().to_array());
        Some(Self { material, polygon, source: quad.source, canvas_plane, canvas_soft_clips: None })
    }

    pub(super) fn triangles(&self) -> impl Iterator<Item = ProjectedTriangleInstance> + '_ {
        self.polygon[1..].windows(2).map(|edge| ProjectedTriangleInstance {
            position_0: self.polygon[0].position, position_1: edge[0].position, position_2: edge[1].position,
            corner_0: self.polygon[0].corner, corner_1: edge[0].corner, corner_2: edge[1].corner,
            material: self.material,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct ProjectedCorner {
    position: [f32; 4],
    corner: [f32; 2],
}

impl ProjectedCorner {
    fn ndc_xy(self) -> Vec2 {
        let [x, y, _, w] = self.position;
        Vec2::new(x / w, y / w)
    }
}

/// An authored triangle with homogeneous clip positions and material-relative UVs.
#[derive(Clone, Copy, Debug)]
pub struct ProjectedTriangle {
    pub(super) instance: ProjectedTriangleInstance,
    pub(super) source: Option<OrderedQuadDebugSource>,
}

impl ProjectedTriangle {
    /// A straight-alpha linear-color triangle. The first UV coordinate selects the endpoint tint.
    pub fn world_trail(clip: [Vec4; 3], [start, end]: [[f32; 4]; 2], u: [f32; 3], source: OrderedQuadSource) -> Option<Self> {
        let quad = OrderedQuad::world_trail_material(start, end, false).with_debug_source(source);
        Self::new(quad, clip, u.map(|u| [u, 0.0]))
    }

    /// A solid straight-alpha linear-color triangle with independent world draw evidence.
    pub fn world_line(clip: [Vec4; 3], color: [f32; 4], source: OrderedQuadSource) -> Option<Self> {
        let quad = OrderedQuad::world_line_material(color).with_debug_source(source);
        Self::new(quad, clip, [[0.0; 2]; 3])
    }

    /// Use a quad's sampling and tint. The UV corners interpolate within its sampling rectangle.
    pub fn new(quad: OrderedQuad, [a, b, c]: [Vec4; 3], [uv_a, uv_b, uv_c]: [[f32; 2]; 3]) -> Option<Self> {
        let positions = [a, b, c];
        if positions.iter().any(|p| !p.is_finite()) || [uv_a, uv_b, uv_c].iter().flatten().any(|uv| !uv.is_finite()) { return None; }
        // Hardware clips edges that cross a plane. Discard triangles entirely outside one plane.
        if positions.iter().all(|p| p.x < -p.w) || positions.iter().all(|p| p.x > p.w)
            || positions.iter().all(|p| p.y < -p.w) || positions.iter().all(|p| p.y > p.w)
            || positions.iter().all(|p| p.z < 0.0) || positions.iter().all(|p| p.z > p.w)
        {
            return None;
        }
        Some(Self::from_positions(quad, [a, b, c], [uv_a, uv_b, uv_c]))
    }

    fn from_positions(quad: OrderedQuad, [a, b, c]: [Vec4; 3], [uv_a, uv_b, uv_c]: [[f32; 2]; 3]) -> Self {
        Self { instance: ProjectedTriangleInstance { position_0: a.to_array(), position_1: b.to_array(), position_2: c.to_array(),
            corner_0: uv_a, corner_1: uv_b, corner_2: uv_c, material: quad.instance.material }, source: quad.source }
    }
}

/// A triangle in the ordered world stream with an ordered quad material.
#[derive(Clone, Copy, Debug)]
pub struct WorldProjectedTriangle(pub(super) ProjectedTriangle);

impl WorldProjectedTriangle {
    /// Reuse the quad's material and debug source. Clip coordinates must have positive W.
    pub fn new(quad: OrderedQuad, clip: [Vec4; 3], corners: [[f32; 2]; 3]) -> Option<Self> {
        if clip.iter().any(|p| p.w <= 0.0) { return None; }
        ProjectedTriangle::new(quad, clip, corners).map(Self)
    }

    /// Unlit, linear RGBA with endpoints selected by `u`. The world pass projects and clips the vertices.
    pub fn particle_ribbon(world: [Vec3; 3], [start, end]: [[f32; 4]; 2], u: [f32; 3], source: OrderedQuadSource, ordinal: u64) -> Self {
        let quad = OrderedQuad::world_trail_material(start, end, true).with_particle_2d_debug_source(source, ordinal, None);
        Self(ProjectedTriangle::from_positions(quad, world.map(|point| point.extend(1.0)), u.map(|u| [u, 0.0])))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct ProjectedTriangleInstance {
    position_0: [f32; 4],
    position_1: [f32; 4],
    position_2: [f32; 4],
    corner_0: [f32; 2],
    corner_1: [f32; 2],
    corner_2: [f32; 2],
    pub(super) material: QuadMaterial,
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod world_tests;

struct ClipPolygon {
    points: Vec<Vec2>,
    scratch: Vec<Vec2>,
}

impl ClipPolygon {
    fn clip_rect(&mut self, [left, top, right, bottom]: [f32; 4], transform: Mat4) -> bool {
        let position = |p| transform_corner(transform, p);
        valid_edges([left, top, right, bottom])
            && self.clip(|p| position(p).x - left) && self.clip(|p| right - position(p).x)
            && self.clip(|p| position(p).y - top) && self.clip(|p| bottom - position(p).y)
    }

    fn clip(&mut self, distance: impl Fn(Vec2) -> f32) -> bool {
        self.scratch.clear();
        let mut previous = *self.points.last().unwrap();
        let mut previous_distance = distance(previous);
        for &point in &self.points {
            let current_distance = distance(point);
            if !current_distance.is_finite() || !previous_distance.is_finite() { return false; }
            if (current_distance > 0.0 && previous_distance < 0.0) || (current_distance < 0.0 && previous_distance > 0.0) {
                // Adjacent polygons traverse a shared edge in opposite directions. Use the same
                // interpolation order so their clipped endpoints are bit-identical.
                let (inside, outside, near, far) = if previous_distance > 0.0 {
                    (previous, point, previous_distance, current_distance)
                } else { (point, previous, current_distance, previous_distance) };
                self.scratch.push(inside.lerp(outside, near / (near - far)));
            }
            if current_distance >= 0.0 { self.scratch.push(point); }
            previous = point;
            previous_distance = current_distance;
        }
        std::mem::swap(&mut self.points, &mut self.scratch);
        self.points.len() >= 3
    }
}

fn transform_corner(transform: Mat4, p: Vec2) -> Vec4 {
    transform.x_axis * p.x + transform.y_axis * p.y + transform.w_axis
}

fn valid_edges([left, top, right, bottom]: [f32; 4]) -> bool {
    [left, top, right, bottom].into_iter().all(f32::is_finite) && left < right && top < bottom
}

#[cfg(test)]
mod canvas_soft_clip_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OrderedQuadSpace;

    #[test]
    fn image_fill_projection_keeps_units_under_local_and_inherited_clips() {
        let quad = OrderedQuad::missing_sprite([10.0, 20.0, 240.0, 80.0], Some([70.0, 20.0, 180.0, 80.0]));
        let clips = [
            OrientedClip::new([10.0, 40.0, 240.0, 60.0], Mat4::IDENTITY),
            OrientedClip::new([10.0, 20.0, 180.0, 80.0], Mat4::IDENTITY),
        ];
        let projected = ProjectedQuad::from_unit_corners(quad, &[Vec2::ZERO, Vec2::X, Vec2::ONE], Mat4::IDENTITY,
            OrderedQuadSpace::Screen([300, 150]).view_proj(), &clips, Some([0.0, 0.0, 300.0, 150.0])).unwrap();
        let corners: Vec<_> = projected.polygon.iter().map(|p| p.corner).collect();
        assert_eq!(corners.len(), 3);
        for corner in [[0.25, 0.25], [0.75, 0.25], [0.75, 0.75]] {
            assert!(corners.contains(&corner), "{corners:?}");
        }
        assert_eq!(projected.triangles().count(), 1);
    }

    #[test]
    fn image_fill_projection_clips_near_plane_and_keeps_shared_edge_bit_exact() {
        let quad = OrderedQuad::solid([-0.8, -0.8, 1.6, 1.6], [1.0; 4], 0.0, None);
        let left = [Vec2::ZERO, Vec2::X, Vec2::ONE];
        let right = [Vec2::ZERO, Vec2::ONE, Vec2::Y];
        // Homogeneous z crosses zero at an off-center point on the shared diagonal.
        let projection = Mat4::from_cols(Vec4::new(1.0, 0.0, 0.5, 0.0), Vec4::Y, Vec4::Z, Vec4::new(0.0, 0.0, 0.13, 1.0));
        let project = |corners| ProjectedQuad::from_unit_corners(quad, corners, Mat4::IDENTITY, projection, &[], None).unwrap();
        let cut = |polygon: ProjectedQuad| polygon.polygon.into_iter().find(|p| p.corner[0] == p.corner[1] && p.corner[0] < 1.0).unwrap();
        let a = cut(project(&left));
        let b = cut(project(&right));
        assert_eq!(a.corner.map(f32::to_bits), b.corner.map(f32::to_bits));
        assert_eq!(a.position.map(f32::to_bits), b.position.map(f32::to_bits));
        assert!(a.corner[0] > 0.0 && a.position[2].abs() < 1.0e-7);
    }

    #[test]
    fn image_fill_projection_rejects_invalid_and_degenerate_corners() {
        let quad = OrderedQuad::solid([0.0, 0.0, 1.0, 1.0], [1.0; 4], 0.0, None);
        let project = |corners: &[Vec2]| ProjectedQuad::from_unit_corners(quad, corners, Mat4::IDENTITY, Mat4::IDENTITY, &[], None);
        assert!(project(&[Vec2::ZERO, Vec2::X]).is_none());
        assert!(project(&[Vec2::ZERO, Vec2::X, Vec2::splat(f32::NAN)]).is_none());
        assert!(project(&[Vec2::ZERO, Vec2::X, Vec2::new(0.5, 0.0)]).is_none());
    }
}

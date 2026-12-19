use glam::{Mat4, Vec2, Vec3};
use std::{collections::HashSet, sync::Arc};

use super::{Prepared, PreviewCamera, Scene, frame_size, raster, within_canvas};

impl Prepared {
    /// Shift prepared geometry, not the saved scene, textures or pick data.
    /// Called once on release. Descendants inherit their parent's translation.
    pub(crate) fn moved_subtree(
        &self,
        scene: &Scene,
        owner: usize,
        delta: [f32; 2],
    ) -> Option<Self> {
        if scene.path != self.path {
            return None;
        }
        let parent = scene.node(scene.node(owner)?.parent?)?;
        let offset = parent
            .world
            .transform_vector3(Vec3::new(delta[0], delta[1], 0.));
        if !offset.is_finite() {
            return None;
        }
        let mut branch = HashSet::new();
        let mut todo = vec![owner];
        while let Some(index) = todo.pop() {
            if !branch.insert(index) {
                return None;
            }
            todo.extend_from_slice(&scene.node(index)?.children);
        }
        let mut shifted = self.clone();
        shifted.coverage = Arc::default();
        for (&node, sprite) in self.owners.iter().zip(Arc::make_mut(&mut shifted.sprites)) {
            if branch.contains(&node) {
                sprite.world.w_axis += offset.extend(0.);
                if !sprite.world.is_finite() {
                    return None;
                }
            }
        }
        Some(shifted)
    }

    /// Convert a drag measured in physical, top-left preview pixels into an XY
    /// translation in the owner's parent space. Pass the scene used to prepare
    /// this preview. Root framing and camera-driving nodes cannot be dragged.
    pub(crate) fn local_position_delta(
        &self,
        scene: &Scene,
        owner: usize,
        dimensions: [u32; 2],
        delta: [f32; 2],
    ) -> Option<[f32; 2]> {
        frame_size(dimensions[0], dimensions[1], 1.0).ok()?;
        let branch = self.branch?;
        if scene.path != self.path
            || owner == scene.root
            || owner == branch.root
            || !within_canvas(scene, owner, branch.root)
            || branch
                .camera_owner
                .is_some_and(|camera| within_canvas(scene, camera, owner))
        {
            return None;
        }
        let node = scene.node(owner)?;
        if !node.world.is_finite() {
            return None;
        }
        let parent = scene.node(node.parent?)?;
        // These components can drive the position during the next layout pass.
        let driven = |indices: &[usize], kind: &str| {
            indices.iter().any(|&i| {
                scene
                    .component(i)
                    .is_some_and(|component| component.enabled && component.raw_type == kind)
            })
        };
        if driven(&node.components, "cc.Widget") || driven(&parent.components, "cc.Layout") {
            return None;
        }
        let local = solve(self.camera.as_ref()?, parent.world, dimensions, delta)?;
        let position = Vec2::new(node.position[0], node.position[1]) + local;
        position.is_finite().then_some(local.to_array())
    }
}

fn solve(
    camera: &PreviewCamera,
    parent: Mat4,
    dimensions: [u32; 2],
    delta: [f32; 2],
) -> Option<Vec2> {
    let camera_from_parent = camera.view * parent;
    let world_det = parent.determinant();
    if !camera_from_parent.is_finite() || !world_det.is_finite() || world_det == 0.0 {
        return None;
    }
    // The rasterizer projects onto camera XY. Inverting these two projected
    // columns constrains motion to the local XY plane even for tilted parents.
    let scale = raster::pixel_scale(camera, dimensions).as_dvec2();
    let x = camera_from_parent.x_axis.truncate().truncate().as_dvec2() * scale;
    let y = camera_from_parent.y_axis.truncate().truncate().as_dvec2() * scale;
    let det = x.perp_dot(y);
    // Use a relative threshold so mirrored and uniformly scaled parents work,
    // but a nearly edge-on plane cannot amplify pixel noise into a large edit.
    let precision = 8.0 * f64::from(f32::EPSILON);
    if !det.is_finite() || det.abs() <= precision * (x.length_squared() + y.length_squared()) {
        return None;
    }
    let pixels = Vec2::from_array(delta).as_dvec2();
    let local = glam::DVec2::new(pixels.perp_dot(y), x.perp_dot(pixels)) / det;
    let local = local.as_vec2();
    local.is_finite().then_some(local)
}

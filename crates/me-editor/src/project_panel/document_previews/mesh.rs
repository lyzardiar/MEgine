//! Orthographic geometry thumbnails for a deliberately bounded subset of 3D documents.
use super::{Assets, Document, Node, Placement};
use crate::project_panel::model_previews::{BuiltinInstance, BuiltinSurface, render_builtins};
use glam::Vec3;
use image::RgbaImage;

const MAX_MESHES: usize = 16;

fn unsupported(node: &Node) -> bool {
    node.binary_unsupported_mesh || node.unsupported_components() || node.sprite.as_ref().is_some_and(|sprite| sprite.enabled)
        || node.rect_transform.is_some() || node.ui_canvas.is_some() || node.ui_image.is_some() || node.ui_button.is_some()
        || ((node.static_mesh_3d.is_some() || node.skinned_mesh_3d.is_some())
            && (node.mesh.is_none() || node.visible_mesh().is_some()))
        || node.lod_group.is_some()
        || node.animation_player_2d.is_some() || node.animator_controller.is_some() || node.timeline_player.is_some()
        || node.particle_system_2d.is_some() || node.particle_system_3d.is_some()
        || node.trail_renderer_2d.is_some() || node.line_renderer_2d.is_some()
        || node.sprite_ik_2d.is_some() || node.shared_sprite_skeleton_2d.is_some() || !node.scripts.is_empty()
}

pub(super) fn render(document: &Document, placed: &[Placement], order: &[usize], prefab: bool, edge: u32,
    assets: &mut Assets<'_>, cancelled: &impl Fn() -> bool) -> Option<RgbaImage>
{
    // Use authored screen-camera orientation for scenes, but fit the geometry instead of
    // simulating camera framing, effects or scene lighting in an asset preview.
    let mut look = (-Vec3::ONE.normalize(), Vec3::Y);
    if !prefab && let Some(&index) = order.iter().find(|&&index| {
        let node = &document.entities[index];
        placed[index].active && node.camera.is_some_and(|camera| camera.active) &&
            node.camera_target_texture.is_none() && node.virtual_camera_2d.is_none()
    }) {
        let pose = placed[index].world_from_local;
        look = ((-pose.z_axis.truncate()).try_normalize()?, pose.y_axis.truncate().try_normalize()?);
        if look.0.cross(look.1).length_squared() < 1e-6 { return None; }
    }
    let view = glam::camera::rh::view::look_to_mat4(Vec3::ZERO, look.0, look.1);
    let mut instances = Vec::new();
    for &index in order {
        if !placed[index].active { continue; }
        if cancelled() { return None; }
        let node = &document.entities[index];
        if unsupported(node) { return None; }
        let Some(mesh) = node.visible_mesh() else { continue };
        if mesh.mesh_id >= 6 || instances.len() == MAX_MESHES || mesh.transparent
            || mesh.shading_model != 0 || mesh.emissive != [0.0; 3]
            || !mesh.base_color.into_iter().all(|channel| (0.0..=1.0).contains(&channel))
            || [mesh.albedo_tex, mesh.normal_tex, mesh.orm_tex, mesh.emissive_tex].into_iter().any(|slot| slot != 0)
            || !mesh.alpha_cutoff.is_finite() { return None; }
        let [r, g, b, alpha] = mesh.base_color;
        let surface = if let Some(refs) = node.mesh_textures.as_ref().filter(|refs| !refs.is_empty()) {
            let maps = assets.surface_maps(refs, mesh.uv_tiling, mesh.uv_offset, mesh.normal_scale, cancelled)?;
            Some(BuiltinSurface { maps, alpha, cutoff: mesh.alpha_cutoff })
        } else { None };
        if mesh.alpha_cutoff > 0.001 && alpha < mesh.alpha_cutoff { continue; }
        instances.push(BuiltinInstance {
            mesh_id: mesh.mesh_id, model_view: view * placed[index].world_from_local,
            color: Vec3::new(r, g, b), double_sided: mesh.double_sided, surface,
        });
    }
    render_builtins(&instances, edge, cancelled)
}

use super::*;
#[cfg(feature = "editor-gizmos")]
use crate::lod_draw_evidence::{GeometryColorDecision, GeometrySourceEvidence};
use crate::pbr_resources::GpuDrawObject;

pub(super) struct UrpPacketParams<'a> {
    pub(super) scene: &'a ExtractedScene,
    pub(super) plan: Option<&'a LodViewPlan>,
    pub(super) draws: &'a [crate::extract::ExtractedMeshDraw],
    pub(super) camera_view: me_base::Mat4,
    pub(super) view_proj_mat: me_base::Mat4,
    pub(super) viewport_size: [u32; 2],
    pub(super) pipelines: &'a SharedPipelines,
    pub(super) msaa_4x: bool,
    #[cfg(feature = "surface-shader")]
    pub(super) transparent_msaa: bool,
    #[cfg(feature = "surface-shader")]
    pub(super) decal_receivers: bool,
    pub(super) depth_view: bool,
    pub(super) individual_draws: bool,
    pub(super) geometry_evidence: bool,
    pub(super) cascade_vps: &'a [[[f32; 4]; 4]],
    pub(super) local_shadow_matrices: &'a LocalShadowMatrices,
    pub(super) shadow_layers: [u32; MAX_LOCAL_SHADOWS],
    pub(super) sun_layers: u32,
    pub(super) hiz_eligible: bool,
    pub(super) cpu_occlusion_active: bool,
    #[cfg(feature = "surface-shader")]
    pub(super) required_surface: Option<[u8; 32]>,
}

pub(super) struct PreparedUrpPackets {
    pub(super) gpu_objs: Vec<GpuDrawObject>,
    pub(super) packets: Vec<DrawPacket>,
    pub(super) dynamic_mesh_obj_indices: Vec<Option<u32>>,
    pub(super) surface_pipelines: Vec<Arc<super::super::frame_debug_3d::DebugPipeline>>,
    pub(super) culled_meshes: usize,
    pub(super) occluded_meshes: usize,
    pub(super) culled_shadow_instances: usize,
    pub(super) shadow_views: u32,
}

fn shadow_views_for_layer(receiver: u32, sun: u32, local: [u32; MAX_LOCAL_SHADOWS]) -> u64 {
    let cascades = if receiver & sun != 0 { (1 << MAX_CSM_CASCADES) - 1 } else { 0 };
    local.iter().enumerate().filter(|(_, mask)| receiver & **mask != 0).fold(cascades, |views, (slot, _)| {
        views | (((1 << LOCAL_SHADOW_FACES) - 1) << (MAX_CSM_CASCADES + slot * LOCAL_SHADOW_FACES))
    })
}

#[test]
fn cpu_shadow_layers_filter_cascades_and_local_faces() {
    let mut local = [0; MAX_LOCAL_SHADOWS];
    local[0] = 1 << 3;
    local[2] = (1 << 31) | (1 << 3);
    assert_eq!(shadow_views_for_layer(1, 1, local), 0b1111);
    assert_eq!(shadow_views_for_layer(1 << 3, 1, local), (0b111111 << 4) | (0b111111 << 16));
    assert_eq!(shadow_views_for_layer(1 << 31, 1, local), 0b111111 << 16);
    assert_eq!(shadow_views_for_layer(1 << 6, 1, local), 0);
}

#[derive(Default)]
struct OpaqueSortScratch {
    order: Vec<usize>,
    sorted_packets: Vec<DrawPacket>,
    sorted_objs: Vec<GpuDrawObject>,
    sorted_hiz: Vec<Option<([f32; 3], [f32; 3], MeshAllocation)>>,
}

fn sort_opaque_packets_with_scratch(
    packets: &mut Vec<DrawPacket>,
    gpu_objs: &mut Vec<GpuDrawObject>,
    render_queues: &[i32],
    hiz_deferred: &mut Vec<Option<([f32; 3], [f32; 3], MeshAllocation)>>,
    scratch: &mut OpaqueSortScratch,
) {
    let len = packets.len();
    scratch.order.clear();
    scratch.order.extend(0..len);
    scratch.order.sort_by_key(|&idx| {
        let pkt = &packets[idx];
        let opaque_batchable = pkt.instanceable && pkt.color_visible && pkt.cast_shadows != 3 && !pkt.transparent;
        let group = u8::from(!opaque_batchable);
        let qdepth = if pkt.sort_depth.is_finite() {
            (pkt.sort_depth.max(0.0) * 2.0).min(u32::MAX as f32) as u32
        } else {
            u32::MAX
        };
        if group == 0 {
            (0u8, render_queues[idx], pkt.surface_pipeline, pkt.mesh_id, pkt.double_sided, pkt.alpha_cutout, pkt.dither_fade, qdepth, pkt.obj_idx)
        } else {
            (1u8, 0, None, 0, false, false, false, 0, pkt.obj_idx)
        }
    });
    scratch.sorted_packets.clear();
    scratch.sorted_packets.reserve(len);
    scratch.sorted_objs.clear();
    scratch.sorted_objs.reserve(len);
    let reorder_hiz = hiz_deferred.len() == len;
    scratch.sorted_hiz.clear();
    if reorder_hiz {
        scratch.sorted_hiz.reserve(len);
    }
    for (new_idx, &old_idx) in scratch.order.iter().enumerate() {
        let mut pkt = packets[old_idx];
        let obj = gpu_objs[pkt.obj_idx as usize];
        pkt.obj_idx = new_idx as u32;
        scratch.sorted_packets.push(pkt);
        scratch.sorted_objs.push(obj);
        if reorder_hiz {
            scratch.sorted_hiz.push(hiz_deferred[old_idx]);
        }
    }
    std::mem::swap(packets, &mut scratch.sorted_packets);
    std::mem::swap(gpu_objs, &mut scratch.sorted_objs);
    if reorder_hiz {
        std::mem::swap(hiz_deferred, &mut scratch.sorted_hiz);
    }
}

#[cfg(test)]
pub(super) fn sort_opaque_packets(
    packets: &mut Vec<DrawPacket>,
    gpu_objs: &mut Vec<GpuDrawObject>,
    render_queues: &[i32],
    hiz_deferred: &mut Vec<Option<([f32; 3], [f32; 3], MeshAllocation)>>,
) {
    let mut scratch = OpaqueSortScratch::default();
    sort_opaque_packets_with_scratch(packets, gpu_objs, render_queues, hiz_deferred, &mut scratch);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    #[test]
    fn opaque_bucket_sort_compresses_2000_interleaved_draws_into_8_runs() {
        let mesh_alloc = MeshAllocation { vertex_offset_bytes: 0, vertex_count: 3, index_offset_bytes: 0, index_count: 3 };
        let count = 2000usize;
        let mut packets = Vec::with_capacity(count);
        let mut gpu_objs = Vec::with_capacity(count);
        let mut queues = Vec::with_capacity(count);
        let mut hiz = Vec::with_capacity(count);
        for i in 0..count {
            let mesh_id = (i % 8) as u32;
            let mut obj = GpuDrawObject::zeroed();
            obj.base_color = [i as f32, mesh_id as f32, 0.0, 1.0];
            gpu_objs.push(obj);
            queues.push(2000);
            hiz.push(Some(([i as f32, 0.0, 0.0], [i as f32 + 1.0, 1.0, 1.0], mesh_alloc)));
            packets.push(DrawPacket {
                obj_idx: i as u32,
                entity: me_ecs::Entity::PLACEHOLDER,
                mesh_id,
                surface_pipeline: None,
                texture_layers: [0; 4],
                mesh: mesh_alloc,
                wire: mesh_alloc,
                skin_mesh: None,
                uv2_mesh: None,
                skin_info: [0; 4],
                morphed: false,
                cast_shadows: 1,
                shadow_mask: 0,
                double_sided: false,
                alpha_cutout: false,
                dither_fade: false,
                transparent: false,
                instanceable: true,
                color_visible: true,
                lod_source: None,
                hiz_arg_index: None,
                sort_depth: ((count - i) as f32) * 0.1,
                #[cfg(feature = "editor-gizmos")]
                geometry_source: None,
            });
        }
        let before_runs = crate::passes::mesh_runs(&packets, false, |p| crate::passes::opaque_forward_key(p, false)).count();
        assert_eq!(before_runs, 2000);

        sort_opaque_packets(&mut packets, &mut gpu_objs, &queues, &mut hiz);

        let runs: Vec<_> = crate::passes::mesh_runs(&packets, false, |p| crate::passes::opaque_forward_key(p, false)).collect();
        assert_eq!(runs.len(), 8, "expected 250x batch compression from 2000 to 8 runs");
        for (first, inst_count, _) in &runs {
            assert_eq!(*inst_count, 250);
            for offset in 0..*inst_count {
                let idx = (first.obj_idx + offset) as usize;
                assert_eq!(packets[idx].obj_idx, idx as u32);
                assert_eq!(packets[idx].mesh_id, first.mesh_id);
                assert_eq!(gpu_objs[idx].base_color[1], first.mesh_id as f32);
                let orig_i = gpu_objs[idx].base_color[0] as f32;
                assert_eq!(hiz[idx].unwrap().0[0], orig_i);
            }
        }
        // Verify front-to-back quantized ordering within mesh bucket 0.
        for pair in packets[..250].windows(2) {
            assert!((pair[0].sort_depth * 2.0) as u32 <= (pair[1].sort_depth * 2.0) as u32);
        }
    }
}

impl SceneRenderer {
    pub(super) fn prepare_urp_packets(&mut self, params: UrpPacketParams<'_>) -> Option<PreparedUrpPackets> {
        let UrpPacketParams {
            scene,
            plan,
            draws,
            camera_view,
            view_proj_mat,
            viewport_size: [width, height],
            pipelines,
            msaa_4x,
            #[cfg(feature = "surface-shader")]
            transparent_msaa,
            #[cfg(feature = "surface-shader")]
            decal_receivers,
            depth_view,
            individual_draws,
            geometry_evidence,
            cascade_vps,
            local_shadow_matrices,
            shadow_layers,
            sun_layers,
            hiz_eligible,
            cpu_occlusion_active,
            #[cfg(feature = "surface-shader")]
            required_surface,
        } = params;
        let env = &scene.env;
        let draw_count = draws.len();
        let unfiltered_debug = scene.debug_mode == crate::DebugViewMode::Overdraw || depth_view;
        #[cfg(feature = "surface-shader")]
        let mut surface_view = scene.surface_shaders.as_deref()
            .filter(|_| !unfiltered_debug && scene.debug_mode != crate::DebugViewMode::Wireframe)
            .map(|assignments| pipelines.forward.surfaces.view(assignments));
        #[cfg(not(feature = "surface-shader"))]
        let _ = unfiltered_debug;

        let mut gpu_objs = std::mem::take(&mut self.scratch_gpu_objs);
        gpu_objs.clear();
        gpu_objs.reserve(draw_count);
        let mut packets = std::mem::take(&mut self.scratch_packets);
        packets.clear();
        packets.reserve(draw_count);
        let mut render_queues = std::mem::take(&mut self.scratch_render_queues);
        render_queues.clear();
        render_queues.reserve(draw_count);
        let mut hiz_deferred = std::mem::take(&mut self.scratch_hiz_deferred);
        hiz_deferred.clear();
        if hiz_eligible {
            hiz_deferred.reserve(draw_count);
        }
        let mesh_slots = plan.map_or(&self.meshes[..], |plan| &self.meshes[..plan.resources.mesh_slots]);
        #[cfg(all(feature = "anim", feature = "assets"))]
        self.skin_palette.begin_view();
        #[cfg(all(feature = "anim", feature = "assets"))]
        let preview = self.skin_meshes.begin_view(draws);
        self.morph.begin_frame();
        let frustum = Frustum::camera(view_proj_mat, scene.debug_mode);
        let shadow_views = self.shadow_masks.begin_view(cascade_vps, local_shadow_matrices, draw_count);
        let shadow_layer_masks: [u64; 32] = std::array::from_fn(|layer| shadow_views_for_layer(1 << layer, sun_layers, shadow_layers));
        let (mut culled_meshes, mut cpu_occluded, mut culled_shadow_instances) = (0, 0, 0);
        // Truncated frame-debugger replays must also be able to inspect the geometry behind an occluder.
        let hidden = (cpu_occlusion_active && scene.debug_mode == crate::DebugViewMode::Lit && !individual_draws).then(|| {
            #[cfg(feature = "surface-shader")]
            let surface_shaders = scene.surface_shaders.as_deref();
            super::super::dynamic_occlusion::hidden_draws_with_surface_shaders(
                draws,
                &self.mesh_meta,
                &self.pick_meshes,
                plan,
                #[cfg(feature = "surface-shader")]
                surface_shaders,
                camera_view,
                view_proj_mat,
                [width, height],
            )
        });
        #[cfg(feature = "assets")]
        let (mut remaining_sections, texture_generation) = (MAX_DRAWS, self.project_texture_generation());
        for (draw_index, d) in draws.iter().enumerate() {
            #[cfg(feature = "assets")]
            if remaining_sections == 0 { break; }
            #[cfg(all(feature = "anim", feature = "assets"))]
            let (skin_info, skin_mesh) = self.skin_meshes.resolve(d, &scene.skin_matrices, &mut self.skin_palette);
            #[cfg(not(all(feature = "anim", feature = "assets")))]
            let (skin_info, skin_mesh): ([u32; 4], Option<me_gpu::resources::SkinMeshAllocation>) = ([0; 4], None);
            let Some(&mesh) = mesh_slots.get(d.mesh_id as usize) else { continue; };
            let (morph_info, morphed) = match self.morph.entry(d.mesh_id) {
                Some(entry) if !d.morph_weights.is_empty() && d.morph_weights.iter().take(entry.target_count as usize).any(|&w| w.is_finite() && w.abs() > 1e-5) => {
                    let (weight_offset, count) = self.morph.append_weights(&d.morph_weights, entry.target_count);
                    if count > 0 { ([entry.delta_base, entry.vertex_count, weight_offset, count], true) } else { ([0; 4], false) }
                }
                _ => ([0; 4], false),
            };
            let lod = plan.and_then(|plan| plan.draw_source(d.entity));
            #[cfg(all(feature = "anim", feature = "assets"))]
            let animated = d.skin.is_some() || skin_mesh.is_some() || morphed;
            #[cfg(not(all(feature = "anim", feature = "assets")))]
            let animated = skin_mesh.is_some() || morphed;
            let bounds = Bounds::for_draw(self.pick_meshes.get(d.mesh_id as usize), d.model, animated);
            let frustum_visible = lod.map_or_else(|| frustum.intersects(bounds), |(_, visible)| visible);
            let occ_hidden = frustum_visible && hidden.as_ref().is_some_and(|mask| mask.get(draw_index) == Some(&true));
            let color_visible = frustum_visible && !occ_hidden;
            let cast_shadows = d.render_flags[2].round() as u8;
            culled_meshes += usize::from(!color_visible && cast_shadows != 3);
            cpu_occluded += usize::from(occ_hidden && cast_shadows != 3);
            let wire = self.wire_meshes.get(d.mesh_id as usize).copied().unwrap_or(MeshAllocation {
                vertex_offset_bytes: 0, vertex_count: 0, index_offset_bytes: 0, index_count: 0,
            });
            let mut caster_mask = None;
            #[cfg(feature = "assets")]
            let sections = self.model_materials.draw_sections(d, texture_generation, scene.preview_model_sections.as_ref(), &mut remaining_sections);
            #[cfg(not(feature = "assets"))]
            let sections = std::iter::once(());
            for _section in sections {
                #[cfg(feature = "assets")]
                let (d, (mesh, wire)): (std::borrow::Cow<'_, crate::extract::ExtractedMeshDraw>, _) = _section
                    .map_or_else(|| (std::borrow::Cow::Borrowed(d), (mesh, wire)), |section| (std::borrow::Cow::Owned(section.draw(d.clone())), section.meshes(mesh, wire)));
                #[cfg(feature = "surface-shader")]
                let surface_program = surface_view.as_ref().and_then(|view| view.program(d.entity));
                #[cfg(feature = "surface-shader")]
                let surface_state = surface_program
                    .map(|program| program.render_state())
                    .filter(|state| !state.is_default());
                #[cfg(feature = "surface-shader")]
                let (mut render_flags, mut tex_extra) = (d.render_flags, d.tex_extra);
                #[cfg(not(feature = "surface-shader"))]
                let (render_flags, tex_extra) = (d.render_flags, d.tex_extra);
                #[cfg(feature = "surface-shader")]
                if let Some(ref state) = surface_state {
                    let is_transparent = state.blend != me_asset::surface_shader::BlendMode::Opaque;
                    render_flags[3] = if is_transparent { 1.0 } else { 0.0 };
                    tex_extra[3] = if state.cull == me_asset::surface_shader::CullMode::None { 1.0 } else { 0.0 };
                    tex_extra[2] = state.alpha_cutoff;
                }
                let transparent = render_flags[3] > 0.5;
                let double_sided = tex_extra[3] > 0.5;
                let alpha_cutout = tex_extra[2] > 0.001;
                #[cfg(feature = "surface-shader")]
                let graph_alpha_clip = surface_program
                    .and_then(|program| program.graph())
                    .is_some_and(|graph| graph.has_alpha_clip());
                #[cfg(feature = "surface-shader")]
                let graph_vertex_offset = surface_program
                    .and_then(|program| program.graph())
                    .is_some_and(|graph| graph.uses_vertex_offset());
                #[cfg(not(feature = "surface-shader"))]
                let graph_vertex_offset = false;
                #[cfg(feature = "surface-shader")]
                let render_queue = surface_state
                    .as_ref()
                    .map_or_else(
                        || if alpha_cutout { me_asset::surface_shader::QUEUE_ALPHA_TEST } else { me_asset::surface_shader::QUEUE_GEOMETRY },
                        |state| state.render_queue,
                    );
                #[cfg(not(feature = "surface-shader"))]
                let render_queue = if alpha_cutout { 2450 } else { 2000 };
                let shadow_mask = if cast_shadows == 0 || transparent || shadow_views == 0 { 0 } else { *caster_mask.get_or_insert_with(|| {
                    // Only the resolved GPU pose can bound a caster. Draw-by-draw captures retain all skin submissions.
                    #[cfg(all(feature = "anim", feature = "assets"))]
                    let shadow_bounds = if skin_mesh.is_some() && !individual_draws {
                        self.mesh_meta.get(d.mesh_id as usize).and_then(|meta| meta.skin_bounds.as_ref())
                            .zip(self.skin_palette.resolved_matrices(skin_info))
                            .and_then(|(skin, palette)| skin.shadow_bounds(d.model, palette)).map(Bounds::from_pose)
                    } else { bounds };
                    #[cfg(not(all(feature = "anim", feature = "assets")))]
                    let shadow_bounds = bounds;
                    let mask = self.shadow_masks.mask(draw_index, shadow_bounds) & shadow_layer_masks[scene.receiver_layer_3d(d.entity).trailing_zeros() as usize];
                    culled_shadow_instances += (shadow_views - mask.count_ones()) as usize;
                    mask
                }) };
                // Only captured draws need stable source slots. Keep off-camera casters in the shared buffer.
                if !individual_draws && shadow_mask == 0 && (!color_visible || cast_shadows == 3 || (depth_view && transparent)) {
                    continue;
                }
                let mut mr_model = d.metallic_roughness_model;
                #[cfg(feature = "assets")]
                { mr_model[3] = self.model_materials.resolve(d.mesh_id, mr_model[3]); }
                let fade_factor = lod.map_or(0.0, |(source, _)| source.fade_factor);
                let dither_fade = fade_factor != 0.0;
                let obj_idx = gpu_objs.len() as u32;
                let uv2_mesh = if skin_mesh.is_none() && !morphed {
                    self.uv2_meshes.get(d.mesh_id as usize).copied().flatten()
                } else {
                    None
                };
                let (lightmap_uv_st, lightmap_params) = scene
                    .lightmaps
                    .get(&d.entity)
                    .filter(|_| uv2_mesh.is_some() || self.lightmap_bank.slice_count() > 0)
                    .map_or(([1.0, 1.0, 0.0, 0.0], [0.0; 4]), |lm| {
                        (lm.gpu_uv_st(), lm.gpu_params(self.lightmap_bank.slice_count()))
                    });
                #[cfg(feature = "surface-shader")]
                let custom_params = {
                    let defaults = surface_program
                        .map_or(d.custom_params, |program| program.default_custom_params());
                    if let Some(mpb) = scene.property_blocks.get(&d.entity) {
                        mpb.pack_custom_params(defaults, surface_program.and_then(|program| program.property_layout()))
                    } else {
                        defaults
                    }
                };
                #[cfg(not(feature = "surface-shader"))]
                let custom_params = scene
                    .property_blocks
                    .get(&d.entity)
                    .map_or(d.custom_params, |mpb| mpb.pack_custom_params(d.custom_params));
                gpu_objs.push(GpuDrawObject {
                    model: d.model.to_cols_array_2d(),
                    base_color: d.base_color,
                    mr_model,
                    emissive: env.draw_emissive(d.emissive),
                    uv_st: d.uv_scale_offset,
                    flags: render_flags,
                    tex_extra,
                    skin_info: [skin_info[0], skin_info[1], if morphed { 0 } else { skin_info[2] }, scene.receiver_layer_3d(d.entity)],
                    lod_fade: [fade_factor, 0.0, 0.0, 0.0],
                    wind_sway: d.wind_sway,
                    clearcoat_aniso: d.clearcoat_aniso,
                    subsurface_color: d.subsurface_color,
                    subsurface_params: d.subsurface_params,
                    morph_info,
                    lightmap_uv_st,
                    lightmap_params,
                    custom_params,
                });
                #[cfg(feature = "editor-gizmos")]
                let geometry_source = geometry_evidence.then(|| GeometrySourceEvidence {
                    renderer_stable_id: lod.map(|(source, _)| source.member_stable_id).or(d.stable_id),
                    mesh_identity: lod.map_or_else(|| self.lod_mesh_identity(d.mesh_id), |(source, _)| source.mesh_identity).0,
                    index_sha256: {
                        let fingerprint = self.mesh_index_fingerprints[d.mesh_id as usize];
                        #[cfg(feature = "assets")]
                        let fingerprint = _section.map_or(fingerprint, |section| section.fingerprint);
                        fingerprint
                    },
                    color_decision: match (color_visible, cast_shadows, scene.debug_mode) {
                        (false, _, _) => GeometryColorDecision::OutsideFrustum,
                        (_, 3, _) => GeometryColorDecision::ShadowsOnly,
                        (_, _, crate::DebugViewMode::Wireframe) => GeometryColorDecision::WireframeOnly,
                        _ => GeometryColorDecision::Eligible,
                    },
                    cast_shadows,
                });
                #[cfg(not(feature = "editor-gizmos"))]
                let _ = geometry_evidence;
                let hiz_cand = if hiz_eligible
                    && color_visible
                    && cast_shadows != 3
                    && !transparent
                    && !animated
                    && !graph_vertex_offset
                    && !dither_fade
                    && uv2_mesh.is_none()
                    && (d.dynamic_occlusion || d.static_occlusion)
                    && let Some(b) = bounds
                {
                    let (lo, hi) = b.world_aabb();
                    Some((lo, hi, mesh))
                } else {
                    None
                };
                if hiz_eligible {
                    hiz_deferred.push(hiz_cand);
                }
                render_queues.push(render_queue);
                packets.push(DrawPacket {
                    obj_idx,
                    entity: d.entity,
                    mesh_id: d.mesh_id,
                    surface_pipeline: {
                        #[cfg(feature = "surface-shader")]
                        {
                            surface_view.as_mut().filter(|_| color_visible && cast_shadows != 3).and_then(|view| {
                                use crate::pbr_resources::ForwardMode;
                                let mode = if transparent {
                                    ForwardMode::Transparent
                                } else if dither_fade && !alpha_cutout {
                                    ForwardMode::dithered(double_sided)
                                } else {
                                    ForwardMode::opaque(double_sided, msaa_4x && (alpha_cutout || graph_alpha_clip))
                                };
                                let multisampled = if transparent { transparent_msaa } else { msaa_4x };
                                view.packet(&self.gpu, &pipelines.forward, d.entity, (multisampled, mode, skin_mesh.is_some(), decal_receivers && !transparent))
                            })
                        }
                        #[cfg(not(feature = "surface-shader"))]
                        { None }
                    },
                    texture_layers: if individual_draws {
                        [mr_model[3], d.emissive[3], d.tex_extra[0], d.tex_extra[1]].map(|layer| layer.round() as u32)
                    } else { [0; 4] },
                    mesh,
                    wire,
                    skin_mesh,
                    uv2_mesh,
                    skin_info,
                    morphed,
                    cast_shadows,
                    shadow_mask,
                    double_sided,
                    alpha_cutout,
                    dither_fade,
                    transparent,
                    instanceable: {
                        #[cfg(feature = "assets")]
                        let single_section = _section.is_none();
                        #[cfg(not(feature = "assets"))]
                        let single_section = true;
                        #[cfg(all(feature = "anim", feature = "assets"))]
                        { single_section && !individual_draws && d.skin.is_none() && skin_mesh.is_none() && uv2_mesh.is_none() && !morphed && !transparent }
                        #[cfg(not(all(feature = "anim", feature = "assets")))]
                        { single_section && !individual_draws && skin_mesh.is_none() && uv2_mesh.is_none() && !morphed && !transparent }
                    },
                    color_visible,
                    lod_source: lod.map(|(source, _)| source),
                    hiz_arg_index: None,
                    sort_depth: -(camera_view * d.model.w_axis).z,
                    #[cfg(feature = "editor-gizmos")]
                    geometry_source,
                });
            }
        }
        let wireframe_debug = matches!(scene.debug_mode, crate::DebugViewMode::Wireframe | crate::DebugViewMode::ShadedWireframe);
        if !individual_draws && !wireframe_debug && packets.len() > 1 {
            let mut sort_scratch = OpaqueSortScratch {
                order: std::mem::take(&mut self.scratch_sort_order),
                sorted_packets: std::mem::take(&mut self.scratch_sorted_packets),
                sorted_objs: std::mem::take(&mut self.scratch_sorted_objs),
                sorted_hiz: std::mem::take(&mut self.scratch_sorted_hiz),
            };
            sort_opaque_packets_with_scratch(&mut packets, &mut gpu_objs, &render_queues, &mut hiz_deferred, &mut sort_scratch);
            self.scratch_sort_order = sort_scratch.order;
            self.scratch_sorted_packets = sort_scratch.sorted_packets;
            self.scratch_sorted_objs = sort_scratch.sorted_objs;
            self.scratch_sorted_hiz = sort_scratch.sorted_hiz;
        }
        if hiz_eligible {
            for (pkt, cand) in packets.iter_mut().zip(hiz_deferred.iter().copied()) {
                if let Some((lo, hi, mesh)) = cand
                    && let Some(args) = crate::passes::prefix_indirect_args(&self.mega_buffer, mesh, false, pkt.obj_idx, 1)
                {
                    pkt.hiz_arg_index = Some(self.hiz_cull.push_candidate(lo, hi, args));
                }
            }
        }
        render_queues.clear();
        self.scratch_render_queues = render_queues;
        hiz_deferred.clear();
        self.scratch_hiz_deferred = hiz_deferred;
        let mut dynamic_mesh_obj_indices = Vec::with_capacity(scene.dynamic_meshes.len());
        for dm in &scene.dynamic_meshes {
            if gpu_objs.len() < MAX_DRAWS {
                let obj_idx = gpu_objs.len() as u32;
                let receiver_layer = scene.receiver_layer_3d(dm.entity);
                gpu_objs.push(crate::dynamic_mesh::pack_dynamic_mesh_draw_object(dm, receiver_layer));
                dynamic_mesh_obj_indices.push(Some(obj_idx));
            } else {
                dynamic_mesh_obj_indices.push(None);
            }
        }
        #[cfg(feature = "surface-shader")]
        let surface_pipelines = surface_view.map(|view| view.into_pipelines()).unwrap_or_default();
        #[cfg(not(feature = "surface-shader"))]
        let surface_pipelines = Vec::new();
        #[cfg(feature = "surface-shader")]
        if let Some(key) = required_surface
            && !super::super::surface_preview::uses_requested_surface(scene, &packets, surface_pipelines.len(), key)
        {
            self.scratch_gpu_objs = gpu_objs;
            packets.clear();
            self.scratch_packets = packets;
            return None;
        }
        #[cfg(all(feature = "anim", feature = "assets"))]
        self.skin_meshes.finish_view(preview);
        self.morph.upload_weights(&self.gpu.queue);
        Some(PreparedUrpPackets {
            gpu_objs,
            packets,
            dynamic_mesh_obj_indices,
            surface_pipelines,
            culled_meshes,
            occluded_meshes: cpu_occluded,
            culled_shadow_instances,
            shadow_views,
        })
    }
}

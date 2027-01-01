//! Material draws share the model's geometry, skin stream and scene entity.
use super::SceneRenderer;
use crate::{ExtractedMeshDraw, MeshRenderer};
use me_asset::gltf_skin::{CookedGltfModel, GltfMaterialSection};
use me_gpu::MeshAllocation;
use std::{ops::Range, sync::Arc};

pub(super) struct ResidentModelSections {
    sections: Vec<ResidentSection>,
    warning: Option<String>,
}

/// View-local material bindings for an imported mesh preview.
#[derive(Clone)]
pub struct PreviewModelSections {
    mesh: u32,
    generation: u64,
    resident: Arc<ResidentModelSections>,
}

impl PreviewModelSections {
    pub fn warning(&self) -> Option<&str> { self.resident.warning.as_deref() }
}

pub(super) struct ResidentSection {
    range: GltfMaterialSection,
    wire_start: u32,
    wire_count: u32,
    material: MeshRenderer,
    #[cfg(feature = "editor-gizmos")]
    pub(super) fingerprint: [u8; 32],
}

impl ResidentSection {
    pub(super) fn indices(&self) -> Range<usize> {
        self.range.first_index as usize..(self.range.first_index + self.range.index_count) as usize
    }

    pub(super) fn meshes(&self, mesh: MeshAllocation, wire: MeshAllocation) -> (MeshAllocation, MeshAllocation) {
        let mesh = section_allocation(mesh, self.range.first_index, self.range.index_count);
        let wire = section_allocation(wire, self.wire_start, self.wire_count);
        (mesh, wire)
    }

    pub(super) fn draw(&self, mut draw: ExtractedMeshDraw) -> ExtractedMeshDraw {
        let material = &self.material;
        draw.base_color = material.base_color;
        draw.metallic_roughness_model[0] = material.metallic.clamp(0.0, 1.0);
        draw.metallic_roughness_model[1] = material.roughness.clamp(0.04, 1.0);
        draw.metallic_roughness_model[3] = material.albedo_tex as f32;
        draw.emissive[..3].copy_from_slice(&material.emissive);
        draw.render_flags[3] = if material.transparent { 1.0 } else { 0.0 };
        draw.tex_extra[2] = material.alpha_cutoff;
        draw.tex_extra[3] = if material.double_sided { 1.0 } else { 0.0 };
        draw
    }
}

fn section_allocation(mut allocation: MeshAllocation, start: u32, count: u32) -> MeshAllocation {
    if start.checked_add(count).is_some_and(|end| end <= allocation.index_count) {
        allocation.index_offset_bytes += u64::from(start) * size_of::<u32>() as u64;
        allocation.index_count = count;
    } else {
        allocation.index_count = 0;
    }
    allocation
}

impl super::model_material::ModelTextures {
    pub(super) fn draw_sections<'a>(
        &'a self, draw: &ExtractedMeshDraw, generation: u64, preview: Option<&'a PreviewModelSections>, remaining: &mut usize,
    ) -> impl Iterator<Item = Option<&'a ResidentSection>> + use<'a> {
        // A project base map replaces the whole surface for this instance. The
        // same geometry can still use its glTF slots on another entity or in Project.
        let mesh = draw.mesh_id;
        let albedo = draw.metallic_roughness_model[3];
        let source = albedo == 0.0 || albedo == super::MODEL_SOURCE_ALBEDO as f32;
        let resident = preview.filter(|model| model.mesh == mesh && model.generation == generation)
            .map(|model| model.resident.as_ref()).or_else(|| if source { self.sections.get(&mesh) } else { None });
        let sections = resident.map_or(&[][..], |model| model.sections.as_slice());
        let count = sections.len().max(1).min(*remaining);
        *remaining -= count;
        sections.iter().map(Some).chain(sections.is_empty().then_some(None)).take(count)
    }
}

impl SceneRenderer {
    pub fn bind_model_sections(&mut self, mesh: u32, model: &CookedGltfModel) -> Result<(), &str> {
        if model.sections.is_empty() { return Ok(()); }
        if !self.model_materials.sections.contains_key(&mesh) {
            let resident = self.build_model_sections(mesh, model)?;
            self.mesh_meta[mesh as usize].submesh_count = resident.sections.len() as u32;
            self.model_materials.sections.insert(mesh, resident);
        }
        self.model_materials.sections[&mesh].warning.as_deref().map_or(Ok(()), Err)
    }

    pub fn preview_model_sections(&mut self, mesh: u32, model: &CookedGltfModel) -> Result<PreviewModelSections, &'static str> {
        let resident = if model.sections.is_empty() { ResidentModelSections { sections: Vec::new(), warning: None } }
            else { self.build_model_sections(mesh, model)? };
        let resident = Arc::new(resident);
        Ok(PreviewModelSections { mesh, generation: self.project_texture_generation(), resident })
    }

    fn build_model_sections(&mut self, mesh: u32, model: &CookedGltfModel) -> Result<ResidentModelSections, &'static str> {
        let Some(allocation) = self.meshes.get(mesh as usize) else { return Err("Model mesh is unavailable."); };
        if allocation.index_count as usize != model.mesh.indices.len() || !model.valid_material_sections() {
            return Err("Invalid model material index ranges.");
        }
        let wire_total = self.wire_meshes.get(mesh as usize).map_or(0, |wire| wire.index_count);
        let mut warning = None;
        let materials: Vec<_> = model.materials.iter().map(|material| {
            let mut surface = MeshRenderer::from_gltf_material(mesh, material);
            surface.albedo_tex = match material.albedo.as_ref().map(|image| self.model_albedo_layer(image)) {
                Some(Ok(layer)) => layer,
                Some(Err(error)) => { warning.get_or_insert(error); 0 }
                None => {
                    if let Some(note) = material.notes.iter().find(|note| note.starts_with("Base map unavailable:")) {
                        warning.get_or_insert_with(|| note.clone());
                    }
                    0
                }
            };
            surface
        }).collect();
        let mut wire_start = 0u32;
        let mut sections: Vec<_> = model.sections.iter().map(|&range| {
            let start = range.first_index as usize;
            let indices = &model.mesh.indices[start..start + range.index_count as usize];
            let wire_count = if wire_total > 0 { crate::extract_wireframe_indices(indices).len() as u32 } else { 0 };
            let section = ResidentSection { range, wire_start, wire_count, material: materials[range.material_slot as usize],
                #[cfg(feature = "editor-gizmos")]
                fingerprint: crate::lod_draw_evidence::index_fingerprint(indices),
            };
            wire_start = wire_start.saturating_add(wire_count);
            section
        }).collect();
        if wire_start != wire_total {
            for section in &mut sections { section.wire_count = 0; }
        }
        Ok(ResidentModelSections { sections, warning })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::model_material::ModelTextures;

    fn section(first_index: u32, material_slot: u32) -> ResidentSection {
        ResidentSection {
            range: GltfMaterialSection { first_index, index_count: 3, material_slot },
            wire_start: first_index * 2, wire_count: 6, material: MeshRenderer::default(),
            #[cfg(feature = "editor-gizmos")]
            fingerprint: [0; 32],
        }
    }

    #[test]
    fn section_ranges_share_vertex_allocations_and_offset_only_indices() {
        let section = section(3, 1);
        let geometry = MeshAllocation { vertex_offset_bytes: 64, vertex_count: 6, index_offset_bytes: 96, index_count: 6 };
        let wire = MeshAllocation { index_offset_bytes: 160, index_count: 12, ..geometry };
        let (geometry, wire) = section.meshes(geometry, wire);
        assert_eq!(section.indices(), 3..6);
        assert_eq!((geometry.vertex_offset_bytes, geometry.vertex_count, geometry.index_offset_bytes, geometry.index_count), (64, 6, 108, 3));
        assert_eq!((wire.vertex_offset_bytes, wire.vertex_count, wire.index_offset_bytes, wire.index_count), (64, 6, 184, 6));
    }

    #[test]
    fn project_base_map_keeps_entity_tint_and_one_draw_without_changing_shared_slots() {
        let mut textures = ModelTextures::default();
        let material = MeshRenderer { albedo_tex: 9, base_color: [1.0, 0.25, 0.09, 1.0], ..Default::default() };
        let mut draw = crate::ExtractedScene::material_preview(Some(material), 1.0).draws[0].clone();
        textures.sections.insert(draw.mesh_id, ResidentModelSections { sections: vec![section(0, 0), section(3, 1)], warning: None });
        let mut remaining = 3;
        let mut draws = textures.draw_sections(&draw, 1, None, &mut remaining).map(|slot| slot.map_or_else(|| draw.clone(), |slot| slot.draw(draw.clone())));
        let surface = draws.next().unwrap();
        assert_eq!(surface.base_color, material.base_color);
        assert_eq!(surface.metallic_roughness_model[3], 9.0);
        assert!(draws.next().is_none());
        assert_eq!(remaining, 2);
        draw.metallic_roughness_model[3] = super::super::MODEL_SOURCE_ALBEDO as f32;
        assert_eq!(textures.draw_sections(&draw, 1, None, &mut remaining).flatten().count(), 2);
        assert_eq!(remaining, 0);
    }

    #[test]
    fn model_section_counts_follow_resident_bindings_and_texture_resets() {
        use me_gpu::{GpuDevice, wgpu};

        let gpu = GpuDevice::new_headless(Default::default()).expect("GPU adapter");
        let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut model = CookedGltfModel {
            mesh: crate::primitives::create_quad_mesh(0.5), skin: None, material: Default::default(),
            materials: vec![Default::default(); 2],
            sections: vec![GltfMaterialSection { first_index: 0, index_count: 3, material_slot: 0 },
                           GltfMaterialSection { first_index: 3, index_count: 3, material_slot: 1 }],
            warnings: Vec::new(),
            morph_targets: Vec::new(),
            morph_default_weights: Vec::new(),
        };
        let builtin = 5;
        assert!(renderer.mesh_metadata(builtin).unwrap().is_builtin);
        renderer.bind_model_sections(builtin, &model).unwrap();
        assert_eq!(renderer.mesh_metadata(builtin).unwrap().submesh_count, 2);

        let builtin_model = model.clone();
        model.mesh.indices.extend_from_within(..3);
        model.sections[1].index_count = 6;
        let warning = "Base map unavailable: missing.png";
        model.materials[0].notes.push(warning.into());
        let mesh = renderer.upload_named_mesh("Parts", None, &model.mesh).expect("mesh upload");
        let count = |renderer: &SceneRenderer| renderer.mesh_metadata(mesh).unwrap().submesh_count;

        let mut preview_source = model.clone();
        preview_source.sections[1].index_count = 3;
        preview_source.sections.push(GltfMaterialSection { first_index: 6, index_count: 3, material_slot: 0 });
        let mut invalid = model.clone();
        invalid.sections[1].first_index = 4;
        assert_eq!(renderer.bind_model_sections(mesh, &invalid), Err("Invalid model material index ranges."));
        let preview = renderer.preview_model_sections(mesh, &preview_source).unwrap();
        assert_eq!(preview.resident.sections.len(), 3);
        assert_eq!(count(&renderer), 1);
        assert!(!renderer.model_materials.sections.contains_key(&mesh));

        assert_eq!(renderer.bind_model_sections(mesh, &model), Err(warning));
        assert_eq!(count(&renderer), 2);
        assert_eq!(renderer.preview_model_sections(mesh, &invalid).err(), Some("Invalid model material index ranges."));
        let preview = renderer.preview_model_sections(mesh, &preview_source).unwrap();
        assert_eq!(preview.resident.sections.len(), 3);
        assert_eq!(renderer.bind_model_sections(mesh, &preview_source), Err(warning));
        assert_eq!(count(&renderer), 2);

        renderer.configure_textures_for_scene([0; 4], (4, 8, 2, 1));
        assert_eq!(count(&renderer), 1);
        assert_eq!(renderer.mesh_metadata(builtin).unwrap().submesh_count, 1);
        assert!(renderer.model_materials.sections.is_empty());
        renderer.bind_model_sections(builtin, &builtin_model).unwrap();
        assert_eq!(renderer.bind_model_sections(mesh, &model), Err(warning));
        renderer.clear_custom_assets();
        assert!(renderer.mesh_metadata(mesh).is_none());
        assert_eq!(renderer.mesh_metadata(builtin).unwrap().submesh_count, 1);
        assert!(renderer.model_materials.sections.is_empty());
    }

    #[test]
    fn section_budget_truncates_in_order_and_preview_bindings_are_view_local() {
        let mut textures = ModelTextures::default();
        let resident = ResidentModelSections { sections: vec![section(0, 1), section(3, 0)], warning: None };
        textures.sections.insert(7, resident);
        let preview = PreviewModelSections { mesh: 7, generation: 1,
            resident: Arc::new(ResidentModelSections { sections: vec![section(0, 0), section(3, 1)], warning: None }),
        };
        let mut draw = crate::ExtractedScene::material_preview(None, 1.0).draws[0].clone();
        draw.mesh_id = 7;
        let slots = |generation, preview, remaining: &mut usize| textures.draw_sections(&draw, generation, preview, remaining)
            .map(|section| section.unwrap().range.material_slot).collect::<Vec<_>>();
        let mut remaining = 1;
        assert_eq!(slots(1, Some(&preview), &mut remaining), [0]);
        assert_eq!(remaining, 0);
        assert!(slots(1, None, &mut remaining).is_empty());
        assert_eq!(slots(1, None, &mut 2), [1, 0]);
        assert_eq!(slots(2, Some(&preview), &mut 2), [1, 0]);
    }
}

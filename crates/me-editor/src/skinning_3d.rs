use crate::state::EditorState;
use me_app::App;
use me_asset::ModelSource;
use me_ecs::Entity;
use me_render::{SceneRenderer, SkinnedMesh3D};
use me_scene::{SceneOp, SerializedSkinnedMesh3D, TransactionBatch, skinning_3d};
use std::path::Path;

pub(crate) fn drop_gltf_model(tree: &me_ui::UiTree, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>, [x, y]: [f32; 2], hit: &str, path: &Path) -> bool {
    let model = path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("glb") || ext.eq_ignore_ascii_case("gltf"));
    if !model || (hit != "scene_view" && crate::controls_ctx::region_at(tree, x, y, &["HierarchyBody", "HierarchySection"]).is_none()) { return false; }
    let Some(renderer) = renderer else { return false; };
    let parent = hit.strip_prefix("EntityRow_").and_then(|bits| bits.parse().ok()).and_then(Entity::try_from_bits);
    state.instantiate_model_3d(app, renderer, path, parent);
    true
}

impl EditorState {
    pub(crate) fn instantiate_model_3d(&mut self, app: &mut App, renderer: &mut SceneRenderer, path: &Path, parent: Option<Entity>) {
        match crate::asset_import::import_single_glb(self, path, app, renderer, parent) {
            Ok((entity, name, tris)) => {
                self.select_entity(Some(entity), app);
                self.focus_selected(app);
                self.log("INFO", format!("Imported '{name}' ({tris} tris) into scene"));
            }
            Err(error) => self.log("ERR", format!("GLB import failed: {error}")),
        }
    }

    pub(crate) fn sync_skinning_3d(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) -> bool {
        let changed = skinning_3d::sync_skinning_3d(&mut app.world, &self.project_root, renderer);
        for issue in skinning_3d::take_skinning_issues(&mut app.world) {
            self.log(if issue.fatal { "ERR" } else { "WARN" }, issue.to_string());
        }
        changed
    }

    /// The Inspector and Animator use this operation for one authored edit and immediate sampling.
    #[allow(dead_code, reason = "integration entry point for the Inspector and Animator panels")]
    pub fn edit_skinned_mesh_3d(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>, entity: Entity, binding: SerializedSkinnedMesh3D, label: &str) -> Result<(), String> {
        let current = app.world.get::<SkinnedMesh3D>(entity).ok_or("entity has no SkinnedMesh3D")?;
        if SerializedSkinnedMesh3D::from(current) == binding { return Ok(()); }
        let ops = vec![SceneOp::SetSkinnedMesh3D { entity_bits: entity.to_bits(), binding: Box::new(binding) }];
        self.commit_tx(app, TransactionBatch { label: label.into(), ops }).ok_or("skinning edit transaction failed")?;
        if self.sync_skinning_3d(app, renderer) { app.tick_edit_only(); }
        Ok(())
    }

    #[allow(dead_code, reason = "integration entry point for the Inspector model picker")]
    pub fn rebind_skinned_mesh_3d(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>, entity: Entity, path: &Path, skin_index: u32) -> Result<(), String> {
        let mut binding = app.world.get::<SkinnedMesh3D>(entity).map(SerializedSkinnedMesh3D::from).ok_or("entity has no SkinnedMesh3D")?;
        let source = ModelSource::from_file(&self.project_root, &self.absolute_scene_path(path))?;
        let cooked = skinning_3d::load_gltf_import(&mut app.world, &self.project_root, &source, skin_index)?;
        match &cooked.skin {
            Some(Ok(_)) => {}
            Some(Err(error)) => return Err(error.to_string()),
            None => return Err("model has no matching skin".into()),
        }
        binding.model_guid = source.guid;
        binding.model_path = source.relative.clone();
        binding.skin_index = skin_index;
        skinning_3d::stage_gltf_import(&mut app.world, &self.project_root, &source, skin_index, cooked);
        self.edit_skinned_mesh_3d(app, renderer, entity, binding, "Rebind Skinned Mesh 3D")
    }

    #[allow(dead_code, reason = "integration entry point for the Project Model Importer")]
    pub fn reimport_skinned_model_3d(&mut self, app: &mut App, renderer: &mut SceneRenderer, path: &Path) -> Result<(), String> {
        let source = ModelSource::from_file(&self.project_root, &self.absolute_scene_path(path))?;
        let result = skinning_3d::reimport_skinning_model(&mut app.world, &self.project_root, renderer, &source);
        self.sync_skinning_3d(app, None);
        app.tick_edit_only();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_anim::{AnimatorController, SkinMatrices};
    use me_asset::{CookedMesh, gltf_skin::{CookedAnimChannel, CookedAnimClip, CookedAnimInterpolation, CookedGltfModel, CookedJoint, CookedJointPose, CookedJointTrack, CookedSkin}};
    use me_base::Mat4;
    use me_render::MeshRenderer;
    use me_scene::{TransactionLog, scene_record_id};
    use std::sync::Arc;

    #[test]
    fn skinning_3d_play_pause_step_stop_restores_editor_authoring() {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        std::fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let project = stage.path();
        let assets = project.join("assets");
        std::fs::create_dir(&assets).unwrap();
        let file = assets.join("Arm.gltf");
        std::fs::write(&file, "{}").unwrap();
        let source = ModelSource::from_file(project, &file).unwrap();
        let joint = CookedJoint { name: "Root".into(), parent: None, inverse_bind_matrix: Mat4::IDENTITY.to_cols_array_2d(),
            rest_pose: CookedJointPose { translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] } };
        let track = CookedJointTrack { translation: Some(CookedAnimChannel { times: vec![0.0, 1.0], values: vec![[0.0; 3], [1.0, 0.0, 0.0]],
            interpolation: CookedAnimInterpolation::Linear }), ..Default::default() };
        let clip = CookedAnimClip { name: "Move".into(), duration: 1.0, tracks: vec![track], source_animation_index: 0, cubic_spline_downgraded: false };
        let model = CookedGltfModel {
            mesh: CookedMesh { vertices: Vec::new(), indices: Vec::new(), aabb_min: [0.0; 3], aabb_max: [0.0; 3], sphere_center: [0.0; 3], sphere_radius: 0.0 },
            skin: Some(Ok(CookedSkin { vertices: Vec::new(), joints: vec![joint], clips: vec![clip] })), warnings: Vec::new(),
        };
        let mut app = crate::build_editor_app(true);
        let mut edit = EditorState::default();
        edit.project_root = project.to_owned();
        edit.assets_root = assets.clone();
        edit.current_dir = assets;
        let mut binding = skinning_3d::imported_skin_binding(&source, 0, &model).unwrap();
        binding.initial_time = 0.25;
        skinning_3d::stage_gltf_import(&mut app.world, project, &source, 0, Arc::new(model));
        let ops = vec![SceneOp::SpawnGltfModel { name: "Arm".into(), mesh: MeshRenderer::default(), skin: Some(Box::new(binding.clone())), parent: None, triangle_count: 0 }];
        let entity = edit.commit_tx(&mut app, TransactionBatch { label: "Import".into(), ops }).unwrap()[0];
        let mut controller = AnimatorController::default();
        controller.states[0].motion = "Move".into();
        controller.current_state.clone_from(&controller.default_state);
        let controller_name = controller.controller_name.clone();
        app.world.entity_mut(entity).insert(controller);
        edit.select_entity(Some(entity), &app);
        edit.scene_dirty = false;
        let id = scene_record_id(&app.world, entity).unwrap();
        let palette = |app: &App, entity| app.world.get::<SkinMatrices>(entity).unwrap().palette[0].cols[3][0];

        edit.enter_play_mode(&mut app);
        assert_eq!(palette(&app, entity), 0.25);
        edit.toggle_pause();
        app.tick_edit_only();
        assert_eq!(palette(&app, entity), 0.25);
        edit.step_play_frame(&mut app);
        assert!((palette(&app, entity) - (0.25 + 1.0 / 60.0)).abs() < 1e-6);
        app.world.get_mut::<AnimatorController>(entity).unwrap().controller_name = "Runtime".into();
        edit.exit_play_mode(&mut app);

        let selected = edit.selected.unwrap();
        assert_eq!(scene_record_id(&app.world, selected), Some(id));
        assert_eq!(palette(&app, selected), 0.25);
        assert_eq!(SerializedSkinnedMesh3D::from(app.world.get::<SkinnedMesh3D>(selected).unwrap()), binding);
        assert_eq!(app.world.get::<AnimatorController>(selected).unwrap().controller_name, controller_name);
        assert!(!edit.scene_dirty);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
        assert_eq!(edit.undo(&mut app).as_deref(), Some("Import"));
        assert!(app.world.get_entity(selected).is_err());
    }
}

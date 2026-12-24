use super::reset_physics_worlds;
use crate::asset_import;
use crate::state::{EditorState, audio};
use me_app::App;
use me_base::Vec3;
use me_render::{SceneEnvironment, SceneRenderer};

impl EditorState {
    /// Mount a project's `assets/` folder as the Project browser root and expand `assets/scenes`.
    pub fn open_project_assets_dir(&mut self, assets_dir: std::path::PathBuf) {
        if !assets_dir.is_dir() {
            return;
        }
        self.assets_root = assets_dir.clone();
        self.expanded_dirs.clear();
        self.expanded_dirs.insert(assets_dir.clone());
        let scenes_dir = assets_dir.join("scenes");
        if scenes_dir.is_dir() {
            self.expanded_dirs.insert(scenes_dir.clone());
        }
        self.project_favorite = None;
        self.selected_asset = None;
        self.assets_scroll = 0.0;
        self.project_folders.scroll.set(0.0);
        self.project_folders.reveal_current();
        self.project_scroll = 0.0;
        self.current_dir = if scenes_dir.is_dir() { scenes_dir } else { assets_dir };
        self.refresh_assets();
        self.log("INFO", format!("Mounted project assets -> {}", self.assets_root.display()));
    }

    pub(crate) fn apply_loaded_orca_scene(&mut self, app: &mut App, loaded: asset_import::LoadedOrcaScene) {
        // ORCA replaced the renderer's texture layers. Old assignments no longer identify them.
        self.custom_textures.clear();
        self.warn_scene_replacement(app);
        reset_physics_worlds(app);
        self.reset_scene_editor_state(app);
        me_scene::skinning_3d::clear_skinning_document(&mut app.world);
        self.active_scene_name = loaded.title.clone();
        self.active_scene_path = None;
        self.scene_dirty = false;
        // Keep the root `assets` directory mounted whenever it already encloses the loaded scene;
        // only re-root if opening an external folder outside `assets/`.
        if !loaded.assets_dir.starts_with(&self.assets_root) {
            self.open_project_assets_dir(loaded.assets_dir.clone());
        } else {
            let scenes_dir = loaded.assets_dir.join("scenes");
            if scenes_dir.is_dir() {
                self.open_folder(scenes_dir);
            }
        }
        self.selected_asset = None;
        let [r, g, b, fog_alpha] = loaded.fog_color;
        crate::preview_lighting::set_scene_environment(self, SceneEnvironment {
            ambient_intensity: loaded.ambient_intensity,
            ibl_intensity: loaded.ibl_intensity,
            exposure_ev: loaded.exposure_ev,
            bloom_enabled: true,
            bloom_intensity: loaded.bloom_intensity,
            bloom_threshold: loaded.bloom_threshold,
            ssao_enabled: true,
            ssao_radius: loaded.ssao_radius,
            fog_enabled: loaded.fog_enabled,
            fog_color: [r, g, b],
            fog_density: loaded.fog_density,
        }, fog_alpha);
        self.scene_is_2d = false;
        self.set_rect_tool(false);
        self.scene_is_iso = false;
        self.scene_cam_fov = loaded.cam_fov;

        // Align Scene View camera 1:1 with the scene's Main Camera pose
        let forward = (loaded.cam_rot * Vec3::NEG_Z).normalize_or_zero();
        let orbit_dist = 6.0f32;
        self.cam_yaw = (-forward.x).atan2(-forward.z);
        self.cam_pitch = forward.y.clamp(-0.98, 0.98).asin();
        self.cam_distance = orbit_dist;
        self.cam_target = loaded.cam_pos + forward * orbit_dist;
        self.apply_camera_to_world(app);
        self.selected = None;
        if let Some(ref first) = loaded.first_mesh_name {
            self.select_by_name(app, first);
        }
        self.log(
            "INFO",
            format!(
                "Loaded '{}' in {:.0} ms ({} meshes, {} tris, {} point lights)",
                loaded.title, loaded.load_ms, loaded.count, loaded.total_tris, loaded.point_light_count
            ),
        );
    }

    pub fn load_suntemple_into_viewport(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if let Err(message) = crate::scene_leave::check_replacement(self, app) { self.log("WARN", message); return; }
        let Some(r) = renderer else { return };
        self.close_scene_audio(app);
        match asset_import::load_suntemple_scene(&self.project_root, app, r) {
            Ok(loaded) => self.apply_loaded_orca_scene(app, loaded),
            Err(err) => self.log("WARN", err),
        }
    }

    pub fn load_suntemple_exterior_into_viewport(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if let Err(message) = crate::scene_leave::check_replacement(self, app) { self.log("WARN", message); return; }
        let Some(r) = renderer else { return };
        self.close_scene_audio(app);
        match asset_import::load_suntemple_exterior_scene(&self.project_root, app, r) {
            Ok(loaded) => self.apply_loaded_orca_scene(app, loaded),
            Err(err) => self.log("WARN", err),
        }
    }

    pub fn load_bistro_day_into_viewport(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if let Err(message) = crate::scene_leave::check_replacement(self, app) { self.log("WARN", message); return; }
        let Some(r) = renderer else { return };
        self.close_scene_audio(app);
        match asset_import::load_bistro_day_scene(&self.project_root, app, r) {
            Ok(loaded) => self.apply_loaded_orca_scene(app, loaded),
            Err(err) => self.log("WARN", err),
        }
    }

    pub fn load_bistro_night_into_viewport(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if let Err(message) = crate::scene_leave::check_replacement(self, app) { self.log("WARN", message); return; }
        let Some(r) = renderer else { return };
        self.close_scene_audio(app);
        match asset_import::load_bistro_night_scene(&self.project_root, app, r) {
            Ok(loaded) => self.apply_loaded_orca_scene(app, loaded),
            Err(err) => self.log("WARN", err),
        }
    }

    pub fn load_mscene_path_into_viewport(&mut self, scene_path: &std::path::Path, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if let Err(err) = self.try_load_mscene_path_into_viewport(scene_path, app, renderer) {
            self.log("ERR", err);
        }
    }

    pub(crate) fn try_load_mscene_path_into_viewport(
        &mut self,
        scene_path: &std::path::Path,
        app: &mut App,
        mut renderer: Option<&mut SceneRenderer>,
    ) -> Result<(), String> {
        if audio::importer::guard(self, audio::importer::Deferred::Scene(scene_path.to_owned())) { return Ok(()); }
        if crate::scene_document::is_scene_document(scene_path) {
            self.open_scene_document(scene_path, app)?;
            let skin_changed = self.sync_skinning_3d(app, renderer.as_deref_mut());
            if renderer.is_some_and(|r| self.sync_project_textures(app, r)) || skin_changed { app.tick_edit_only(); }
            return Ok(());
        }
        crate::scene_leave::check_replacement(self, app)?;
        let r = renderer.ok_or_else(|| "legacy scene requires a renderer".to_owned())?;
        if self.is_playing {
            self.exit_play_mode(app);
        }
        let scene_path = self.absolute_scene_path(scene_path);
        self.close_scene_audio(app);
        let loaded = asset_import::load_mscene_file(&self.project_root, &scene_path, app, r)?;
        self.apply_loaded_orca_scene(app, loaded);
        Ok(())
    }

    pub fn load_sample_preset(&mut self, rel_scene: &str, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let p = self.project_root.join(rel_scene);
        self.load_mscene_path_into_viewport(&p, app, renderer);
    }
}

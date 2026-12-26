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
        crate::preview_lighting::set_scene_environment(self, loaded.environment, loaded.fog_alpha);
        if let Some(warning) = loaded.hdr_warning { self.log("WARN", warning); }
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

    pub(crate) fn apply_project_environment_for_scene(
        &mut self,
        scene_path: &std::path::Path,
        mut renderer: Option<&mut SceneRenderer>,
    ) {
        let abs_scene = if scene_path.is_absolute() {
            scene_path.to_path_buf()
        } else {
            self.absolute_scene_path(scene_path)
        };
        let env_root = resolve_environment_root(&self.project_root, &abs_scene);
        if let Some(cfg) = me_project::ProjectEnvironmentSettings::load(&env_root) {
            crate::preview_lighting::set_scene_environment(self, SceneEnvironment {
                ambient_intensity: cfg.ambient_intensity,
                ibl_intensity: cfg.ibl_intensity,
                exposure_ev: cfg.exposure_ev,
                bloom_enabled: cfg.bloom_enabled,
                bloom_intensity: cfg.bloom_intensity,
                bloom_threshold: cfg.bloom_threshold,
                ssao_enabled: cfg.ssao_enabled,
                ssao_radius: cfg.ssao_radius,
                fog_enabled: cfg.fog_enabled,
                fog_color: cfg.fog_color,
                fog_density: cfg.fog_density,
                ..Default::default()
            }, 1.0);
            if let Some(r) = renderer.as_deref_mut() {
                if let Some(hdr_path) = cfg.resolve_hdr_path(&env_root) {
                    let cache_root = self.project_root.join("Library/Cache");
                    if let Some(blob) = crate::asset_cache::load_or_prepare_hdr_f16(&cache_root, &hdr_path, "hdr_project_env", |_, _, _| {}) {
                        r.upload_environment_hdr_f16(&blob);
                    } else {
                        self.log("WARN", format!("Failed to decode project environment HDR '{}'", hdr_path.display()));
                        r.reset_default_environment();
                    }
                } else {
                    if let Some(raw) = cfg.hdr_texture.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        self.log("WARN", format!("Project environment HDR not found or outside project root: '{raw}'"));
                    }
                    r.reset_default_environment();
                }
            }
        } else if let Some(r) = renderer.as_deref_mut() {
            r.reset_default_environment();
        }
    }

    pub(crate) fn try_load_mscene_path_into_viewport(
        &mut self,
        scene_path: &std::path::Path,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) -> Result<(), String> {
        if audio::importer::guard(self, audio::importer::Deferred::Scene(scene_path.to_owned())) { return Ok(()); }
        if crate::scene_document::is_scene_document(scene_path) {
            self.open_scene_document(scene_path, app)?;
            self.sync_opened_scene_document(scene_path, app, renderer);
            return Ok(());
        }
        crate::scene_leave::check_replacement(self, app)?;
        let r = renderer.ok_or_else(|| "legacy scene requires a renderer".to_owned())?;
        self.replace_legacy_mscene(scene_path, app, |root, scene, app| asset_import::load_prepared_mscene(root, scene, app, r))
    }

    fn replace_legacy_mscene(&mut self, scene_path: &std::path::Path, app: &mut App, load: impl FnOnce(&std::path::Path, asset_import::PreparedOrcaScene, &mut App) -> asset_import::LoadedOrcaScene) -> Result<(), String> {
        let prepared = asset_import::prepare_mscene(&self.project_root, scene_path)?;
        if self.is_playing { self.exit_play_mode(app); }
        self.close_scene_audio(app);
        let loaded = load(&self.project_root, prepared, app);
        self.apply_loaded_orca_scene(app, loaded);
        Ok(())
    }

    pub(crate) fn sync_opened_scene_document(&mut self, scene_path: &std::path::Path, app: &mut App, mut renderer: Option<&mut SceneRenderer>) {
        let abs_scene = self.active_scene_path.clone().unwrap_or_else(|| self.absolute_scene_path(scene_path));
        self.apply_project_environment_for_scene(&abs_scene, renderer.as_deref_mut());
        let skin_changed = self.sync_skinning_3d(app, renderer.as_deref_mut());
        if renderer.is_some_and(|r| self.sync_project_textures(app, r)) || skin_changed { app.tick_edit_only(); }
    }

    pub fn load_sample_preset(&mut self, rel_scene: &str, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let p = self.project_root.join(rel_scene);
        self.load_mscene_path_into_viewport(&p, app, renderer);
    }
}

fn resolve_environment_root(project_root: &std::path::Path, scene_path: &std::path::Path) -> std::path::PathBuf {
    let canonical_root = std::fs::canonicalize(project_root).ok();
    let canonical_scene = std::fs::canonicalize(scene_path).ok();
    let (root, start) = match (canonical_root.as_deref(), canonical_scene.as_deref()) {
        (Some(r), Some(s)) if s.starts_with(r) => (r, s),
        _ => (project_root, scene_path),
    };
    if start.starts_with(root) {
        for dir in start.ancestors().skip(1) {
            if dir.join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH).is_file()
                || dir.join(me_project::PROJECT_FILE).is_file()
            {
                return dir.to_path_buf();
            }
            if dir == root {
                break;
            }
        }
    }
    project_root.to_path_buf()
}

#[cfg(test)]
#[test]
fn corrupt_mscene_preserves_play_session_and_mixer() {
    use me_project::audio_mixer::{MixerGroupId, SceneLoadMixerPolicy};
    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let assets = project.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    let relative = std::path::Path::new("assets").join("Corrupt.mscene");
    let path = project.path().join(&relative);
    std::fs::write(&path, b"{").unwrap();
    let mut state = EditorState::for_project(project.path().to_owned(), assets);
    let mut app = crate::build_editor_app(true);
    state.new_2d_scene(&mut app);
    state.enter_play_mode_with(&mut app, |_, _, _| Ok(()));
    assert!(state.is_playing);
    let play_entity = app.world.spawn((me_scene::SceneName("Play-only entity".into()),)).id();
    assert!(state.mixer.add_snapshot().unwrap());
    let snapshot = state.mixer.selected;
    assert_ne!(snapshot, state.mixer.asset.default_snapshot);
    state.mixer.asset.scene_load_policy = SceneLoadMixerPolicy::ResetToStartupSnapshot;
    state.mixer.solo.insert(MixerGroupId::MUSIC);

    let error = state.replace_legacy_mscene(&relative, &mut app, |_, _, _| panic!("invalid manifest reached scene loading")).unwrap_err();
    assert!(error.starts_with(&format!("Invalid scene JSON {}:", path.display())), "{error}");
    assert!(state.is_playing);
    assert!(app.world.get::<me_scene::SceneName>(play_entity).is_some());
    assert_eq!(state.mixer.selected, snapshot);
    assert!(state.mixer.solo.contains(&MixerGroupId::MUSIC));
}

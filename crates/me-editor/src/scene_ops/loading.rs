use super::reset_physics_worlds;
use crate::asset_import;
use crate::state::{EditorState, audio};
use me_app::App;
use me_base::Vec3;
use me_render::SceneRenderer;

#[derive(Clone, Default)]
pub(crate) enum EnvironmentHdr {
    #[default]
    Studio,
    Project { root: std::path::PathBuf, settings: me_project::ProjectEnvironmentSettings },
    Legacy { asset_root: std::path::PathBuf, environment: me_project::LegacyEnvironment },
}

impl EditorState {
    pub(crate) fn sync_reflection_probe(&mut self, app: &App, renderer: &mut SceneRenderer) {
        self.poll_reflection_probe_bake();
        let refresh = self.take_reflection_probe_refresh();
        let runtime = self.is_playing.then(|| app.world.get_resource::<me_script::SceneSwitchQueue>()).flatten()
            .filter(|queue| !queue.current.path.is_empty()).map(|queue| self.project_root.join(&queue.current.path));
        let scene = runtime.as_deref().or(self.active_scene_path.as_deref()).filter(|path| crate::scene_document::is_scene_document(path));
        if refresh {
            if let Err(error) = renderer.set_scene_reflection_probe(scene) { self.reflection_probe_refresh_failed(error); }
        } else if let Err(error) = renderer.sync_scene_reflection_probe(scene) { self.log("WARN", error); }
    }

    pub(crate) fn set_environment_hdr(&mut self, environment: EnvironmentHdr, renderer: Option<&mut SceneRenderer>) {
        self.scene_environment_hdr = environment;
        self.environment_hdr_pending = true;
        if let Some(renderer) = renderer { self.sync_environment_hdr(renderer); }
    }

    pub(crate) fn use_studio_environment_hdr(&mut self, renderer: Option<&mut SceneRenderer>) {
        self.set_environment_hdr(EnvironmentHdr::Studio, renderer);
    }

    pub(crate) fn queue_environment_hdr_refresh(&mut self) {
        let has_authored_hdr = match &self.scene_environment_hdr {
            EnvironmentHdr::Studio => false,
            EnvironmentHdr::Project { settings, .. } => settings.hdr_texture.as_deref().is_some_and(|path| !path.trim().is_empty()),
            EnvironmentHdr::Legacy { .. } => true,
        };
        self.environment_hdr_pending |= has_authored_hdr || crate::preview_lighting::hdr_override(self).is_some();
    }

    pub(crate) fn sync_environment_hdr(&mut self, renderer: &mut SceneRenderer) {
        if !std::mem::take(&mut self.environment_hdr_pending) { return; }
        let cache_root = self.project_root.join("Library/Cache");
        if let Some(path) = crate::preview_lighting::hdr_override(self) {
            if let Some(blob) = crate::asset_cache::load_or_prepare_hdr_f16(&cache_root, path, "hdr_user_env", |_, _, _| {}) {
                renderer.upload_environment_hdr_f16(&blob);
                return;
            }
            self.log("WARN", format!("Failed to decode preview environment HDR '{}'", path.display()));
            crate::preview_lighting::clear_hdr_override(self);
        }
        let hdr = match &self.scene_environment_hdr {
            EnvironmentHdr::Studio => Ok(None),
            EnvironmentHdr::Project { root, settings } => {
                if let Some(path) = settings.resolve_hdr_path(root) {
                    crate::asset_cache::load_or_prepare_hdr_f16(&cache_root, &path, "hdr_project_env", |_, _, _| {})
                        .map(Some).ok_or_else(|| format!("Failed to decode project environment HDR '{}'", path.display()))
                } else if let Some(raw) = settings.hdr_texture.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Err(format!("Project environment HDR not found or outside project root: '{raw}'"))
                } else { Ok(None) }
            }
            EnvironmentHdr::Legacy { asset_root, environment } => asset_import::prepare_legacy_environment_hdr(&cache_root, asset_root, environment)
                .map_err(|error| format!("Legacy environment HDR failed, using the studio environment ({error})")),
        };
        match hdr {
            Ok(Some(blob)) => renderer.upload_environment_hdr_f16(&blob),
            fallback => {
                if let Err(warning) = fallback { self.log("WARN", warning); }
                renderer.reset_default_environment();
            }
        }
    }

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
        self.scene_document.legacy_scene_source = Some(loaded.source_path);
        self.scene_environment_hdr = loaded.environment_hdr;
        self.environment_hdr_pending = false;
        me_scene::skinning_3d::clear_skinning_document(&mut app.world);
        self.active_scene_name = loaded.title.clone();
        self.active_scene_path = None;
        self.scene_dirty = false;
        crate::unified_history::restore_persistent_history_if_enabled(self, app);
        // Keep the root `assets` directory mounted whenever it already encloses the loaded scene;
        // only re-root if opening an external folder outside `assets/`.
        let browse_assets = self.project_root.canonicalize().ok()
            .and_then(|root| loaded.assets_dir.strip_prefix(root).ok().map(|path| self.project_root.join(path)))
            .unwrap_or(loaded.assets_dir);
        if !browse_assets.starts_with(&self.assets_root) {
            self.open_project_assets_dir(browse_assets);
        } else {
            let scenes_dir = browse_assets.join("scenes");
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
        crate::scene_recovery::warn_legacy_scene(self);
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
        let hdr = if let Some(settings) = me_project::ProjectEnvironmentSettings::load(&env_root) {
            crate::preview_lighting::set_scene_environment(self, me_scene::project_scene_environment(&settings), 1.0);
            EnvironmentHdr::Project { root: env_root, settings }
        } else {
            EnvironmentHdr::Studio
        };
        self.set_environment_hdr(hdr, renderer.as_deref_mut());
        if let Some(renderer) = renderer && let Err(error) = renderer.set_scene_reflection_probe(Some(&abs_scene)) { self.log("WARN", error); }
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn load_launch_scene(&mut self, path: &std::path::Path, standalone: bool, app: &mut App, renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        self.load_launch_scene_with_preparation(path, standalone, app, renderer, None)
    }

    pub(crate) fn load_launch_scene_with_preparation(&mut self, path: &std::path::Path, standalone: bool, app: &mut App, renderer: Option<&mut SceneRenderer>, preparation: Option<asset_import::LegacyStartupPreparation>) -> Result<(), String> {
        if standalone && !crate::scene_document::is_scene_document(path) {
            return self.load_standalone_legacy_scene(path, app, renderer);
        }
        self.load_scene_path(path, app, renderer, preparation)
    }

    pub(crate) fn try_load_mscene_path_into_viewport(
        &mut self,
        scene_path: &std::path::Path,
        app: &mut App,
        renderer: Option<&mut SceneRenderer>,
    ) -> Result<(), String> {
        self.load_scene_path(scene_path, app, renderer, None)
    }

    fn load_scene_path(&mut self, scene_path: &std::path::Path, app: &mut App, renderer: Option<&mut SceneRenderer>, preparation: Option<asset_import::LegacyStartupPreparation>) -> Result<(), String> {
        if audio::importer::guard(self, audio::importer::Deferred::Scene(scene_path.to_owned())) { return Ok(()); }
        if crate::scene_document::is_scene_document(scene_path) {
            self.open_scene_document(scene_path, app)?;
            self.sync_opened_scene_document(scene_path, app, renderer);
            return Ok(());
        }
        self.load_legacy_scene_with_preparation(scene_path, None, app, renderer, preparation)
    }

    pub(crate) fn load_legacy_scene(&mut self, path: &std::path::Path, checked_bytes: Option<&[u8]>, app: &mut App, renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        self.load_legacy_scene_with_preparation(path, checked_bytes, app, renderer, None)
    }

    fn load_legacy_scene_with_preparation(&mut self, path: &std::path::Path, checked_bytes: Option<&[u8]>, app: &mut App, renderer: Option<&mut SceneRenderer>, preparation: Option<asset_import::LegacyStartupPreparation>) -> Result<(), String> {
        crate::scene_leave::check_replacement(self, app)?;
        let prepared = match preparation.and_then(|preparation| preparation.into_scene(&self.project_root, path)) {
            Some(prepared) => prepared,
            None => asset_import::prepare_mscene(&self.project_root, path, checked_bytes)?,
        };
        self.apply_prepared_legacy_scene(prepared, app, renderer)
    }

    fn load_standalone_legacy_scene(&mut self, path: &std::path::Path, app: &mut App, renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        crate::scene_leave::check_replacement(self, app)?;
        let prepared = asset_import::prepare_standalone_mscene(path)?;
        self.apply_prepared_legacy_scene(prepared, app, renderer)
    }

    fn apply_prepared_legacy_scene(&mut self, prepared: asset_import::PreparedOrcaScene, app: &mut App, renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        let renderer = renderer.ok_or_else(|| "legacy scene requires a renderer".to_owned())?;
        if self.is_playing { self.exit_play_mode(app); }
        self.close_scene_audio(app);
        let loaded = asset_import::load_prepared_mscene(&self.project_root, prepared, app, renderer);
        self.apply_loaded_orca_scene(app, loaded);
        Ok(())
    }

    pub(crate) fn sync_opened_scene_document(&mut self, scene_path: &std::path::Path, app: &mut App, mut renderer: Option<&mut SceneRenderer>) {
        let mut timer = crate::project_startup::LoadTimer::start();
        let abs_scene = self.active_scene_path.clone().unwrap_or_else(|| self.absolute_scene_path(scene_path));
        me_scene::terrain_runtime::sync_terrain_colliders(&mut app.world);
        if let Some(mut registry) = app.world.get_resource_mut::<me_scene::BehaviorTreeRegistry3D>() {
            registry.clear();
            registry.set_project_root(self.project_root.clone());
        }
        if let Some(mut dlc) = app.world.get_resource_mut::<me_scene::DlcMountRegistry>() {
            dlc.set_project_root(self.project_root.clone());
        }
        self.git_vcs.request_refresh(self.project_root.clone());
        me_scene::sync_cloth_softbody_preview(&mut app.world);
        if abs_scene.starts_with(&self.project_root) {
            self.tools.lightmap_gi.queue_scene_load(abs_scene.clone());
        }
        self.apply_project_environment_for_scene(&abs_scene, renderer.as_deref_mut());
        timer.mark("project_environment");
        let skin_changed = self.sync_skinning_3d(app, renderer.as_deref_mut());
        timer.mark("project_models");
        let textures_changed = renderer.is_some_and(|r| self.sync_project_textures(app, r));
        timer.mark("project_textures");
        if textures_changed || skin_changed { app.tick_edit_only(); }
        timer.mark("project_extract");
    }

    #[cfg(any(test, feature = "qa-harness"))]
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
fn launch_scene_scopes_external_legacy_and_preserves_native_loading() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let project = stage.path().join("project");
    let assets = project.join("assets");
    let scenes = stage.path().join("pack/scenes");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::create_dir_all(&scenes).unwrap();
    let legacy = scenes.join("Legacy.mscene");
    std::fs::write(&legacy, r#"{"world":{"entities":[]}}"#).unwrap();
    let native = scenes.join("Native.mscene.ron");
    crate::scene_document::save_scene_document(&native, "assets/Native.mscene.ron", &crate::canvas_ops::new_2d_template()).unwrap();

    let mut state = EditorState::for_project(project, assets);
    let mut app = crate::build_editor_app(true);
    let scoped_error = state.load_launch_scene(&legacy, false, &mut app, None).unwrap_err();
    assert!(scoped_error.contains("outside the project"), "{scoped_error}");
    // An explicit external legacy file reaches renderer setup after successful pack validation.
    assert_eq!(state.load_launch_scene(&legacy, true, &mut app, None).unwrap_err(), "legacy scene requires a renderer");
    state.load_launch_scene(&native, true, &mut app, None).unwrap();
    assert_eq!(state.active_scene_path.as_deref(), Some(native.as_path()));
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

    let error = state.try_load_mscene_path_into_viewport(&relative, &mut app, None).unwrap_err();
    assert!(error.starts_with(&format!("Invalid scene JSON {}:", path.canonicalize().unwrap().display())), "{error}");
    assert!(state.is_playing);
    assert!(app.world.get::<me_scene::SceneName>(play_entity).is_some());
    assert_eq!(state.mixer.selected, snapshot);
    assert!(state.mixer.solo.contains(&MixerGroupId::MUSIC));
}

#[cfg(test)]
#[test]
fn deferred_scene_hdr_updates_once_and_yields_to_newer_uploads() {
    let artifacts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    std::fs::create_dir_all(&artifacts).unwrap();
    let project = me_project::StagingDir::new(&artifacts).unwrap();
    let root = project.path().canonicalize().unwrap();
    let assets = root.join("assets");
    let valid = assets.join("Valid.mscene.ron");
    let corrupt = assets.join("Corrupt.mscene.ron");
    let legacy = assets.join("Legacy.mscene");
    let hdr = assets.join("sky.hdr");
    let manual_hdr = assets.join("manual.hdr");
    let settings = root.join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(&settings, r#"(hdr_texture: Some("assets/sky.hdr"), ambient_intensity: 0.375)"#).unwrap();
    std::fs::write(&hdr, b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n\x80\x40\x20\x81").unwrap();
    std::fs::write(&manual_hdr, b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n\x20\x40\x80\x81").unwrap();
    std::fs::write(&corrupt, b"(").unwrap();
    std::fs::write(&legacy, r#"{"world":{"entities":[{"name":"Environment","components":{"EnvironmentLight":{"texture":"sky.hdr","hdr_tint":[0.5,0.75,1.0]}}}]}}"#).unwrap();
    crate::scene_document::save_scene_document(&valid, "assets/Valid.mscene.ron", &crate::canvas_ops::new_2d_template()).unwrap();

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root, assets);
    let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()).unwrap();
    let mut compositor = crate::compositor::EditorCompositor::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    let paint = me_ui::PaintOutput::default();
    let revision = |compositor: &crate::compositor::EditorCompositor| compositor.scene_renderer.static_preview_resources(0, [0.0; 4]).unwrap()[1];
    let start = revision(&compositor);

    state.try_load_mscene_path_into_viewport(&valid, &mut app, None).unwrap();
    assert_eq!(crate::preview_lighting::viewport_environment(&state).ambient_intensity, 0.375);
    assert_eq!(revision(&compositor), start);
    compositor.prepare_views(&mut app, &mut state, &paint);
    assert_eq!(revision(&compositor), start + 1);

    state.new_2d_scene(&mut app);
    assert!(state.try_load_mscene_path_into_viewport(&corrupt, &mut app, Some(&mut compositor.scene_renderer)).is_err());
    assert_eq!(revision(&compositor), start + 1);
    compositor.prepare_viewports(&mut app, &mut state, &paint);
    compositor.prepare_views(&mut app, &mut state, &paint);
    assert_eq!(revision(&compositor), start + 2);

    state.reset_default_scene_with_renderer(&mut app, None);
    state.try_load_mscene_path_into_viewport(&valid, &mut app, Some(&mut compositor.scene_renderer)).unwrap();
    compositor.prepare_views(&mut app, &mut state, &paint);
    assert_eq!(revision(&compositor), start + 3);

    state.reset_default_scene_with_renderer(&mut app, None);
    assert_eq!(revision(&compositor), start + 3);
    compositor.prepare_views(&mut app, &mut state, &paint);
    assert_eq!(revision(&compositor), start + 4);

    state.reset_default_scene_with_renderer(&mut app, None);
    state.open_asset(&hdr, &mut app, Some(&mut compositor.scene_renderer));
    compositor.prepare_views(&mut app, &mut state, &paint);
    assert_eq!(revision(&compositor), start + 5);

    state.reset_default_scene_with_renderer(&mut app, None);
    state.try_load_mscene_path_into_viewport(&legacy, &mut app, Some(&mut compositor.scene_renderer)).unwrap();
    compositor.prepare_views(&mut app, &mut state, &paint);
    assert_eq!(revision(&compositor), start + 6);

    use crate::preview_lighting::{command, hdr_override, viewport_environment};
    for scene in [&valid, &legacy] {
        state.try_load_mscene_path_into_viewport(scene, &mut app, Some(&mut compositor.scene_renderer)).unwrap();
        if scene == &legacy {
            assert!(matches!(&state.scene_environment_hdr, EnvironmentHdr::Legacy { environment, .. } if environment.tint() == [0.5, 0.75, 1.0]));
        } else {
            assert!(matches!(&state.scene_environment_hdr, EnvironmentHdr::Project { .. }));
        }
        let authored = viewport_environment(&state);
        let original = revision(&compositor);
        state.open_asset(&manual_hdr, &mut app, Some(&mut compositor.scene_renderer));
        assert_eq!(hdr_override(&state), Some(manual_hdr.as_path()));
        let mut tree = me_ui::UiTree::new();
        let root = crate::kit::row(&mut tree, "HdrHistoryTest", 24.0, 0.0, [0.0; 2]);
        crate::preview_lighting::build_controls(&mut tree, root, &state);
        assert!(tree.iter().any(|(_, node)| node.name == "UseSceneEnvironment"));
        assert!(command(&mut state, &mut app, "PreviewToneMappingToggle"));
        assert!(command(&mut state, &mut app, "UseSceneEnvironment"));
        assert!(hdr_override(&state).is_none());
        assert_eq!(viewport_environment(&state), authored);
        compositor.prepare_views(&mut app, &mut state, &paint);
        assert_eq!(revision(&compositor), original + 2);

        assert!(command(&mut state, &mut app, "RenderPreviewUndo"));
        assert_eq!(hdr_override(&state), Some(manual_hdr.as_path()));
        assert_ne!(viewport_environment(&state).tone_mapping, authored.tone_mapping);
        compositor.prepare_viewports(&mut app, &mut state, &paint);
        assert_eq!(revision(&compositor), original + 3);
        assert!(command(&mut state, &mut app, "RenderPreviewRedo"));
        assert!(hdr_override(&state).is_none());
        assert_eq!(viewport_environment(&state), authored);
        compositor.prepare_views(&mut app, &mut state, &paint);
        assert_eq!(revision(&compositor), original + 4);
    }

    assert!(command(&mut state, &mut app, "RenderPreviewUndo"));
    state.new_2d_scene(&mut app);
    assert!(command(&mut state, &mut app, "RenderPreviewRedo"));
    assert!(hdr_override(&state).is_none());
    assert!(viewport_environment(&state).tone_mapping);
    let before_sync = revision(&compositor);
    compositor.prepare_views(&mut app, &mut state, &paint);
    assert_eq!(revision(&compositor), before_sync + 1);
}

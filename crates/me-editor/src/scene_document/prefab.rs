//! Edit a native Prefab source using the regular scene world and Inspector.
use crate::{scene_ops::EnvironmentHdr, state::EditorState};
use me_app::App;
use me_asset::{PrefabAssetIndex, PrefabAssetLocation};
use me_ecs::{LocalTransform, ParentEntity};
use me_render::{SceneEnvironment, SceneRenderer};
use me_scene::{
    PrefabAsset, SceneAsset, SceneName, UiCanvas, capture_scene_document, upgrade_prefab,
};
use std::path::{Path, PathBuf};

pub(crate) struct Document {
    asset: PrefabAssetLocation,
    revision: (Vec<u8>, Vec<u8>),
    root: u64,
    preview: Option<u64>,
    name: String,
    host: Host,
    saved: Option<blake3::Hash>,
}

enum Host {
    File(PathBuf),
    Untitled {
        scene: SceneAsset,
        is_2d: bool,
        dirty: bool,
        environment: (SceneEnvironment, f32),
        hdr: Box<EnvironmentHdr>,
        legacy_source: Option<PathBuf>,
    },
}

impl Document {
    pub(super) fn at_savepoint(&self, world: &mut me_ecs::World) -> bool {
        self.saved.is_some()
            && me_scene::format::live_document_fingerprint(world, "") == self.saved
            && self
                .asset
                .read_revision()
                .is_ok_and(|revision| revision == self.revision)
    }
}

pub(crate) fn asset_mutation_reason(state: &EditorState, target: &Path) -> Option<&'static str> {
    state.scene_document.prefab_document.as_ref()
        .filter(|doc| doc.asset.path.ancestors().any(|path| me_project::same_absolute_path(path, target)))
        .map(|_| "Return to Scene before changing the open Prefab source or its folder")
}

pub(crate) fn selected(state: &EditorState) -> bool {
    !state.is_playing
        && state.project_sprite_slice == 0
        && state
            .selected_asset
            .as_deref()
            .is_some_and(crate::asset_db::is_prefab_asset)
}

fn scene(prefab: PrefabAsset) -> SceneAsset {
    SceneAsset {
        schema_version: prefab.schema_version,
        name: prefab.name,
        entities: prefab.entities,
        physics_2d: Default::default(),
        physics_3d: Default::default(),
        audio_startup_snapshot: None,
    }
}

fn check_plain(source: &PrefabAsset) -> Result<(), String> {
    if source
        .entities
        .iter()
        .any(|record| record.prefab_link.is_some())
    {
        return Err("Use the Prefab Overrides Inspector to edit a nested Prefab source.".into());
    }
    Ok(())
}

pub(crate) fn open(
    state: &mut EditorState,
    app: &mut App,
    path: &Path,
    expected_guid: Option<me_base::AssetGuid>,
    renderer: Option<&mut SceneRenderer>,
) -> Result<(), String> {
    crate::scene_leave::check_replacement(state, app)?;
    let parent = path.parent().ok_or("Expected a project Prefab")?;
    let _pins = crate::asset_db::creation::pin_folder(state, parent).map_err(|e| e.to_string())?;
    let index = PrefabAssetIndex::scan(&state.project_root).map_err(|e| e.to_string())?;
    let asset = index
        .resolve_strict(expected_guid, &state.rel_path(path))
        .map_err(|e| e.to_string())?
        .clone();
    if asset.path != path {
        return Err("Prefab path changed. Select the source again.".into());
    }
    let revision = asset.read_for_apply().map_err(|e| e.to_string())?;
    let text = std::str::from_utf8(&revision.0)
        .map_err(|e| e.to_string())?
        .trim_start_matches('\u{feff}');
    let authored: PrefabAsset = ron::from_str(text).map_err(|e| {
        if me_scene::prefab_variant::PrefabVariantDocument::from_ron(text).is_ok() {
            "Use the Variant Inspector to edit a Prefab Variant.".into()
        } else {
            format!("Invalid Prefab: {e}")
        }
    })?;
    check_plain(&authored)?;
    let document = scene(upgrade_prefab(authored).map_err(|e| e.to_string())?);
    me_scene::format::validate_scene_for_restore(&document).map_err(|e| e.to_string())?;
    let root = document.entities[0].stable_id;
    let needs_canvas = document.entities[0].ui_canvas.is_none()
        && document
            .entities
            .iter()
            .any(|record| record.rect_transform.is_some());
    if state.is_playing {
        state.exit_play_mode(app);
    }
    let host = state
        .scene_document.prefab_document
        .take()
        .map(|old| old.host)
        .unwrap_or_else(|| {
            if let Some(path) = state.active_scene_path.clone() {
                Host::File(path)
            } else {
                Host::Untitled {
                    scene: capture_scene_document(&mut app.world, state.active_scene_name.clone()),
                    is_2d: state.scene_is_2d,
                    dirty: state.scene_dirty,
                    environment: crate::preview_lighting::scene_environment(state),
                    hdr: Box::new(state.scene_environment_hdr.clone()),
                    legacy_source: state.scene_document.legacy_scene_source.clone(),
                }
            }
        });
    state.close_scene_audio(app);
    state.warn_scene_replacement(app);
    let scaler = ron::Options::default()
        .with_recursion_limit(16)
        .from_bytes::<me_asset::AssetMeta>(&revision.1)
        .ok()
        .and_then(|meta| meta.prefab_reference_resolution())
        .map(|reference_resolution| me_scene::CanvasScaler {
            scale_mode: me_scene::CanvasScaleMode::Expand,
            reference_resolution,
            ..Default::default()
        })
        .or_else(|| me_ui_bridge::first_active_overlay(&mut app.world)
            .and_then(|root| app.world.get::<me_scene::CanvasScaler>(root).copied()))
        .unwrap_or_default();
    let ids = me_scene::restore_scene_snapshot(&mut app.world, &document);
    let root_entity = ids[&root];
    let preview = needs_canvas.then(|| {
        // Allocate through the document allocator so the host cannot satisfy a missing binding.
        let canvas = app
            .world
            .spawn((
                SceneName("Prefab Preview Canvas".into()),
                UiCanvas::default(),
                scaler,
                LocalTransform::default(),
            ))
            .id();
        let id = me_scene::ensure_relative_joint_target_id(&mut app.world, canvas);
        app.world
            .entity_mut(root_entity)
            .insert(ParentEntity(canvas));
        id
    });
    state.reset_scene_editor_state(app);
    state.active_scene_name = format!("Prefab · {}", asset.relative);
    state.active_scene_path = None;
    state.scene_document.opened_scene_title = None;
    if needs_canvas || document.entities[0].ui_canvas.is_some() {
        state.frame_2d_scene();
        if state.canvas_project {
            state.frame_canvas_document(app);
        }
    }
    state.sync_skinning_3d(app, renderer);
    state.focus_panel = crate::state::FocusPanel::Hierarchy;
    state.select_entity(Some(root_entity), app);
    app.tick_edit_only();
    let saved = me_scene::format::document_fingerprint(&capture_scene_document(&mut app.world, ""));
    state.scene_document.prefab_document = Some(Document {
        asset,
        revision,
        root,
        preview,
        name: document.name,
        host,
        saved,
    });
    state.log(
        "INFO",
        format!("Editing Prefab source: {}", state.rel_path(path)),
    );
    Ok(())
}

fn publish(state: &mut EditorState, app: &mut App) -> Result<(), String> {
    if state.is_playing {
        return Err("Stop Play Mode before saving the Prefab source.".into());
    }
    let path = &state
        .scene_document.prefab_document
        .as_ref()
        .ok_or("No open Prefab")?
        .asset
        .path;
    let _pins =
        crate::asset_db::creation::pin_folder(state, path.parent().ok_or("Missing Prefab folder")?)
            .map_err(|e| e.to_string())?;
    let doc = state.scene_document.prefab_document.as_mut().unwrap();
    if doc.asset.read_for_apply().map_err(|e| e.to_string())? != doc.revision {
        return Err(
            "Prefab source or sidecar changed on disk. Reopen the source before saving.".into(),
        );
    }
    let snapshot = capture_scene_document(&mut app.world, "");
    let fingerprint = me_scene::format::document_fingerprint(&snapshot);
    if fingerprint.is_none() || fingerprint != doc.saved {
        let mut entities = snapshot.entities;
        if let Some(canvas) = doc.preview {
            entities.retain(|record| record.stable_id != canvas);
        }
        let root = entities
            .iter_mut()
            .find(|record| record.stable_id == doc.root)
            .ok_or("The original Prefab root is missing. Undo the root deletion before saving.")?;
        if root.parent_id == doc.preview {
            root.parent_id = None;
        }
        if root.parent_id.is_some() {
            return Err(
                "The original Prefab root must remain at the top of the source hierarchy.".into(),
            );
        }
        let asset = PrefabAsset {
            schema_version: snapshot.schema_version,
            name: doc.name.clone(),
            entities,
        };
        check_plain(&asset)?;
        let validated = upgrade_prefab(asset).map_err(|e| e.to_string())?;
        let text = ron::ser::to_string_pretty(&validated, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())?;
        doc.asset
            .replace_for_apply(&doc.revision, text.as_bytes())
            .map_err(|e| e.to_string())?;
        doc.revision.0 = text.into_bytes();
        doc.saved = fingerprint;
    }
    state.scene_dirty = false;
    state.refresh_assets();
    Ok(())
}

pub(crate) fn save(state: &mut EditorState, app: &mut App) -> bool {
    match publish(state, app) {
        Ok(()) => {
            state.log(
                "INFO",
                format!(
                    "Saved Prefab source: {}",
                    state.scene_document.prefab_document.as_ref().unwrap().asset.relative
                ),
            );
            true
        }
        Err(error) => {
            state.log("ERR", format!("Save Prefab failed: {error}"));
            false
        }
    }
}

pub(crate) fn close(
    state: &mut EditorState,
    app: &mut App,
    mut renderer: Option<&mut SceneRenderer>,
) -> Result<(), String> {
    crate::scene_leave::check_replacement(state, app)?;
    let Some(doc) = &state.scene_document.prefab_document else {
        return Ok(());
    };
    match &doc.host {
        Host::File(path) => {
            let path = path.clone();
            state.try_load_mscene_path_into_viewport(&path, app, renderer)?;
        }
        Host::Untitled {
            scene,
            is_2d,
            dirty,
            environment,
            hdr,
            legacy_source,
        } => {
            let (scene, is_2d, dirty) = (scene.clone(), *is_2d, *dirty);
            let (environment, fog_alpha) = *environment;
            let hdr = hdr.as_ref().clone();
            let legacy_source = legacy_source.clone();
            if state.is_playing {
                state.exit_play_mode(app);
            }
            state.close_scene_audio(app);
            me_scene::format::try_restore_scene_snapshot(&mut app.world, &scene)
                .map_err(|e| e.to_string())?;
            state.reset_scene_editor_state(app);
            crate::preview_lighting::set_scene_environment(state, environment, fog_alpha);
            state.set_environment_hdr(hdr, renderer.as_deref_mut());
            state.active_scene_name = scene.name;
            state.scene_document.legacy_scene_source = legacy_source;
            state.active_scene_path = None;
            state.scene_dirty = dirty;
            if is_2d {
                state.frame_2d_scene();
            }
            state.reload_prefab_sources(app);
            state.sync_skinning_3d(app, renderer);
            app.tick_edit_only();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_scene::{CanvasComponentEdit, SceneOp, TransactionBatch, UiText};
    use me_script::{ScriptAssetItem, ScriptComponents, ScriptEntityRef, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
    use std::fs;

    fn editor() -> (
        me_project::StagingDir,
        EditorState,
        App,
        PrefabAssetLocation,
    ) {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let root = stage.path().canonicalize().unwrap();
        let mut source = me_ecs::World::new();
        let panel = source.spawn((SceneName("Panel".into()), me_scene::RectTransform::default())).id();
        let mut scripts = ScriptComponents::default();
        scripts
            .add_slot(ScriptSlot {
                script_path: "assets/Scripts/Label.ts".into(),
                execution_priority: -3,
                fields: vec![
                    ScriptFieldEntry { name: "speed".into(), value: ScriptFieldValue::F32(1.5) },
                    ScriptFieldEntry { name: "targets".into(), value: ScriptFieldValue::EntityList(vec![ScriptEntityRef::bind(panel), ScriptEntityRef::Unassigned]) },
                    ScriptFieldEntry { name: "icons".into(), value: ScriptFieldValue::AssetList(vec![
                        ScriptAssetItem { guid: None, path: "assets/Icon.png".into() },
                        ScriptAssetItem { guid: None, path: String::new() },
                    ]) },
                ],
                ..Default::default()
            })
            .unwrap();
        source.spawn((
            SceneName("Caption".into()),
            ParentEntity(panel),
            UiText {
                text: "Original".into(),
                ..Default::default()
            },
            scripts,
        ));
        let original = capture_scene_document(&mut source, "Panel");
        let prefab = PrefabAsset {
            name: original.name,
            schema_version: original.schema_version,
            entities: original.entities,
        };
        let text = ron::to_string(&prefab).unwrap();
        let location =
            me_asset::create_prefab_asset(&root, "assets/Panel.prefab.ron", text.as_bytes())
                .unwrap();
        let mut state = EditorState::for_project(root.clone(), root.join("assets"));
        let mut app = crate::build_editor_app(true);
        state.new_2d_scene(&mut app);
        assert!(state.try_save_current_scene(&mut app));
        (stage, state, app, location)
    }

    #[test]
    fn prefab_mode_restores_legacy_provenance_without_hdr() {
        let (_folder, mut state, mut app, location) = editor();
        state.new_2d_scene(&mut app);
        let source = state.assets_root.join("LegacyHost.mscene");
        state.scene_document.legacy_scene_source = Some(source.clone());
        assert!(matches!(state.scene_environment_hdr, EnvironmentHdr::Studio));

        open(&mut state, &mut app, &location.path, None, None).unwrap();
        assert!(state.scene_document.legacy_scene_source.is_none());
        close(&mut state, &mut app, None).unwrap();
        assert_eq!(state.scene_document.legacy_scene_source.as_ref(), Some(&source));
        assert!(state.active_scene_path.is_none());
        assert!(matches!(state.scene_environment_hdr, EnvironmentHdr::Studio));
    }

    #[test]
    fn prefab_mode_restores_the_legacy_host_environment() {
        use crate::preview_lighting::{hdr_override, viewport_environment};

        let (_folder, mut state, mut app, location) = editor();
        let scene = state.assets_root.join("LegacyHost.mscene");
        let sky = state.assets_root.join("host.hdr");
        let manual = state.assets_root.join("manual.hdr");
        fs::write(&scene, r#"{"world":{"entities":[{"name":"Host Environment","components":{"EnvironmentLight":{"texture":"host.hdr","hdr_tint":[0.5,0.75,1.0],"background_intensity":0,"exposure":-0.625,"fog_color":[0.2,0.3,0.4,0.5]}}}]}}"#).unwrap();
        fs::write(&sky, b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n\x80\x40\x20\x81").unwrap();
        fs::write(&manual, b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n\x20\x40\x80\x81").unwrap();
        let gpu = me_gpu::GpuDevice::new_headless(Default::default()).unwrap();
        let format = me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut renderer = SceneRenderer::new(gpu.clone(), format);
        let revision = |renderer: &SceneRenderer| renderer.static_preview_resources(0, [0.0; 4]).unwrap()[1];

        state.try_load_mscene_path_into_viewport(&scene, &mut app, Some(&mut renderer)).unwrap();
        assert!(state.active_scene_path.is_none());
        let name = state.active_scene_name.clone();
        let authored = viewport_environment(&state);
        assert_eq!(authored.background_intensity, Some(0.0));
        assert_eq!(authored.exposure_ev, -0.625);
        state.open_asset(&manual, &mut app, Some(&mut renderer));
        assert_eq!(hdr_override(&state), Some(manual.as_path()));

        open(&mut state, &mut app, &location.path, None, Some(&mut renderer)).unwrap();
        assert!(matches!(&state.scene_environment_hdr, EnvironmentHdr::Studio));
        assert_eq!(hdr_override(&state), None);
        assert_eq!(viewport_environment(&state), SceneEnvironment::default());
        state.sync_environment_hdr(&mut renderer);
        let prefab_revision = revision(&renderer);

        close(&mut state, &mut app, Some(&mut renderer)).unwrap();
        assert!(state.scene_document.prefab_document.is_none());
        assert!(state.active_scene_path.is_none());
        assert_eq!(state.active_scene_name, name);
        assert!(matches!(&state.scene_environment_hdr, EnvironmentHdr::Legacy { environment, .. } if environment.texture == "host.hdr" && environment.tint() == [0.5, 0.75, 1.0]));
        assert_eq!(hdr_override(&state), None);
        assert_eq!(viewport_environment(&state), authored);
        assert_eq!(state.tools.fog_color[3], 0.5);
        assert_eq!(revision(&renderer), prefab_revision + 1);
        assert!(!state.console_logs.iter().any(|entry| entry.message.contains("Legacy environment HDR failed")));

        fs::remove_file(&sky).unwrap();
        drop(renderer);
        // The deferred texture stays at one pixel until a prepared HDR is uploaded.
        let mut renderer = SceneRenderer::with_project_startup(gpu, format, None);
        state.try_load_mscene_path_into_viewport(&scene, &mut app, Some(&mut renderer)).unwrap();
        let warning_count = |state: &EditorState| state.console_logs.iter().filter(|entry| entry.message.contains("Legacy environment HDR failed")).count();
        assert_eq!(warning_count(&state), 1);
        open(&mut state, &mut app, &location.path, None, Some(&mut renderer)).unwrap();
        state.sync_environment_hdr(&mut renderer);
        let prefab_revision = revision(&renderer);
        assert_eq!(renderer.environment_texture_size().0, 1);
        fs::write(&sky, b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n\x60\x44\x28\x81").unwrap();

        close(&mut state, &mut app, Some(&mut renderer)).unwrap();
        assert_eq!(revision(&renderer), prefab_revision + 1);
        assert_eq!(warning_count(&state), 1);
        assert!(renderer.environment_texture_size().0 > 1, "Prefab exit did not upload the repaired host HDR");
    }

    #[test]
    fn prefab_source_edit_saves_back_with_script_ids_and_returns_to_host() {
        let (_folder, mut state, mut app, location) = editor();
        let host = state.active_scene_path.clone().unwrap();
        let host_bytes = fs::read(&host).unwrap();
        let before = location.read_for_apply().unwrap();
        let authored: PrefabAsset = ron::de::from_bytes(&before.0).unwrap();
        let caption = authored
            .entities
            .iter()
            .find(|record| record.name == "Caption")
            .unwrap();
        open(&mut state, &mut app, &location.path, None, None).unwrap();
        assert!(state.active_scene_path.is_none());
        assert!(
            app.world
                .query::<&UiCanvas>()
                .iter(&app.world)
                .next()
                .is_some()
        );
        assert!(state.try_save_current_scene(&mut app));
        assert_eq!(location.read_for_apply().unwrap(), before);
        let (entity, mut value) = app
            .world
            .query::<(me_ecs::Entity, &UiText)>()
            .iter(&app.world)
            .map(|(entity, text)| (entity, text.clone()))
            .next()
            .unwrap();
        value.text = "Changed".into();
        state
            .commit_tx(
                &mut app,
                TransactionBatch {
                    label: "Edit source text".into(),
                    ops: vec![SceneOp::SetCanvasComponent {
                        entity_bits: entity.to_bits(),
                        component: Box::new(CanvasComponentEdit::Text(Some(value))),
                    }],
                },
            )
            .unwrap();
        assert!(state.scene_dirty);
        assert!(!super::super::save_as::available(&state));
        assert!(state.try_save_current_scene(&mut app));
        let after = location.read_for_apply().unwrap();
        assert_eq!(before.1, after.1);
        let saved: PrefabAsset = ron::de::from_bytes(&after.0).unwrap();
        assert_eq!(saved.entities.len(), 2);
        assert!(
            saved
                .entities
                .iter()
                .all(|record| record.ui_canvas.is_none() && record.prefab_link.is_none())
        );
        let edited = saved
            .entities
            .iter()
            .find(|record| record.stable_id == caption.stable_id)
            .unwrap();
        assert_eq!(edited.ui_text.as_ref().unwrap().text, "Changed");
        assert_eq!(edited.scripts, caption.scripts);
        assert_eq!(edited.parent_id, caption.parent_id);
        close(&mut state, &mut app, None).unwrap();
        assert_eq!(state.active_scene_path, Some(host.clone()));
        assert_eq!(fs::read(host).unwrap(), host_bytes);
        assert!(state.scene_document.prefab_document.is_none());
    }

    #[test]
    fn prefab_source_refuses_changed_revision_and_preserves_edit_world() {
        let (_folder, mut state, mut app, location) = editor();
        open(&mut state, &mut app, &location.path, None, None).unwrap();
        let (bytes, meta) = location.read_for_apply().unwrap();
        let newer = [
            b"// Another editor saved this\n".as_slice(),
            bytes.as_slice(),
        ]
        .concat();
        fs::write(&location.path, &newer).unwrap();
        assert!(!state.try_save_current_scene(&mut app));
        assert!(state.scene_document.prefab_document.is_some());
        assert_eq!(location.read_for_apply().unwrap(), (newer, meta));
    }
}

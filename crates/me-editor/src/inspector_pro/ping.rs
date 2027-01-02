//! Unity-style Project asset Ping (non-destructive reveal, expand, center-scroll & golden pulse)
//! plus universal slot-asset resolution and Asset Inspector header Locate bar command routing.

use crate::inspector_pro::state_ext::ProjectPing;
use crate::project_panel::rows::Cursor;
use crate::state::{AssetTypeFilter, EditorState, FocusPanel};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, ModelAssetIndex};
use me_base::AssetGuid;
use me_scene::animation_2d::{AnimationDriver2D, AnimationPlayer2D};
use me_scene::MaterialMap;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub(crate) const ASSET_LOCATE_BTN: &str = "InspAssetLocateBtn";
pub(crate) const ASSET_REVEAL_BTN: &str = "InspAssetRevealBtn";
pub(crate) const FIELD_CTX_LOCATE_ASSET: &str = "FieldMenu_LocateAsset";

/// Reconcile `raw` (including Windows `\\?\` verbatim prefixes or NTFS case differences)
/// back to the exact non-verbatim key inside `state.assets_root` / `state.asset_index`.
/// Rejects paths outside `state.assets_root`.
fn reconcile_project_asset_path(state: &EditorState, raw: &Path) -> Option<PathBuf> {
    let candidate = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        state.project_root.join(raw)
    };
    if !candidate.exists() {
        return None;
    }
    if let Some(entry) = state
        .asset_index
        .iter()
        .find(|e| me_project::same_absolute_path(&e.path, &candidate))
    {
        return Some(entry.path.clone());
    }
    let canon_cand = candidate.canonicalize().ok()?;
    let canon_assets = state.assets_root.canonicalize().ok()?;
    let rel = canon_cand.strip_prefix(&canon_assets).ok()?;
    Some(if rel.as_os_str().is_empty() {
        state.assets_root.clone()
    } else {
        state.assets_root.join(rel)
    })
}

/// Reveal `path` (and optional sub-sprite `slice_id`) inside the Project panel with a golden pulse.
/// When `select_in_inspector` is `false`, the current Inspector selection and panel focus remain untouched.
pub(crate) fn ping_project_asset(
    state: &mut EditorState,
    path: &Path,
    slice_id: Option<u32>,
    select_in_inspector: bool,
) -> bool {
    let Some(abs) = reconcile_project_asset_path(state, path) else {
        state.status_message = format!("Asset not found: {}", state.asset_rel(path));
        return false;
    };
    state.open_dock_panel("project", "Project", &["console", "profiler"]);
    state.project_search.clear();
    state.project_favorite = None;
    state.project_type_filter = AssetTypeFilter::All;

    let folder = if abs.is_dir() {
        abs.clone()
    } else {
        abs.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| state.assets_root.clone())
    };
    state.open_folder(folder);

    let slice = slice_id.filter(|&s| {
        s > 0
            && state
                .project_sprite_sources
                .get(&abs)
                .is_some_and(|src| src.slices.iter().any(|sl| sl.id == s))
    });
    let mut sheet_guid = None;
    if slice.is_some() {
        sheet_guid = state
            .project_sprite_sources
            .get(&abs)
            .map(|src| src.guid)
            .or_else(|| {
                AssetMeta::read(&abs, "", ImporterKind::Sprite)
                    .ok()
                    .map(|meta| meta.guid)
            })
            .filter(|guid| !guid.is_zero());
        if let Some(guid) = sheet_guid {
            state.expanded_project_sprites.insert(guid);
        }
    }

    state.inspector_pro.project_ping = Some(ProjectPing {
        path: abs.clone(),
        slice_id: slice,
        started_at: Instant::now(),
        pending_scroll: Cell::new(true),
    });

    if select_in_inspector {
        state.selected_asset = Some(abs.clone());
        state.project_sprite_slice = slice.unwrap_or(0);
        state.focus_panel = FocusPanel::Project;
        let cursor = match (slice, sheet_guid) {
            (Some(id), Some(guid)) => Cursor::Slice {
                path: abs.clone(),
                key: me_asset::SpriteKey { guid, slice_id: id },
            },
            _ => Cursor::Asset(abs.clone()),
        };
        crate::project_panel::selection::single(state, cursor.clone());
        state.project_keyboard_cursor = Some(cursor);
    }

    state.status_message = format!("Located '{}' in Project", state.asset_rel(&abs));
    true
}

/// Resolve the asset currently shown in the primary Inspector and ping it non-destructively.
pub(crate) fn ping_current_inspected_asset(state: &mut EditorState) -> bool {
    let Some(path) = resolve_inspected_asset_path(state, "inspector", state.inspector_locked) else {
        return false;
    };
    ping_project_asset(state, &path, None, false)
}

fn is_material_asset_path(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    lower.ends_with(".mmat.ron") || lower.ends_with(".mmat") || lower.ends_with(".mat.ron")
}

fn resolve_rel_path(state: &EditorState, raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = Path::new(trimmed);
    if direct.is_absolute() {
        return reconcile_project_asset_path(state, direct);
    }
    let normalized = trimmed.replace('\\', "/");
    if let Some(found) = reconcile_project_asset_path(state, Path::new(&normalized)) {
        return Some(found);
    }
    if let Some(rest) = normalized
        .strip_prefix("Assets/")
        .or_else(|| normalized.strip_prefix("assets/"))
    {
        let asset_candidate = state.assets_root.join(rest);
        return reconcile_project_asset_path(state, &asset_candidate);
    }
    None
}

fn resolve_surface_shader_ref(
    state: &EditorState,
    guid: Option<AssetGuid>,
    path: &str,
) -> Option<(PathBuf, Option<u32>)> {
    let trimmed = path.trim();
    let has_guid = guid.is_some_and(|g| !g.is_zero());
    if !has_guid && (trimmed.is_empty() || is_material_asset_path(trimmed)) {
        return None;
    }
    if let Ok(index) = me_asset::surface_shader::Index::scan(&state.project_root)
        && let Ok(source) = index.resolve(guid.filter(|g| !g.is_zero()), trimmed)
        && let Some(resolved) = resolve_rel_path(state, &source.path)
    {
        return Some((resolved, None));
    }
    (!trimmed.is_empty() && !is_material_asset_path(trimmed))
        .then(|| resolve_rel_path(state, trimmed).map(|p| (p, None)))
        .flatten()
}

fn resolve_model(state: &EditorState, guid: Option<AssetGuid>, path: &str) -> Option<(PathBuf, Option<u32>)> {
    if let Some(p) = resolve_rel_path(state, path) {
        return Some((p, None));
    }
    let guid = guid.filter(|g| !g.is_zero());
    if guid.is_some() || !path.trim().is_empty() {
        let index = ModelAssetIndex::scan(&state.project_root).ok()?;
        let source = index.resolve(guid, path).ok()?;
        return Some((source.path.clone(), None));
    }
    None
}

fn resolve_sprite(
    state: &EditorState,
    guid: Option<AssetGuid>,
    path: &str,
    slice_id: u32,
) -> Option<(PathBuf, Option<u32>)> {
    let resolved = crate::canvas_preview::resolve_sprite_source(state, guid, path)
        .or_else(|| resolve_rel_path(state, path))?;
    Some((resolved, (slice_id > 0).then_some(slice_id)))
}

fn resolve_material_map(
    state: &EditorState,
    app: &App,
    map: MaterialMap,
) -> Option<(PathBuf, Option<u32>)> {
    let maps = crate::asset_db::material_inspector::maps(state).or_else(|| {
        let entity = state.active_inspected_entity()?;
        app.world.get::<me_scene::MaterialMaps>(entity)
    })?;
    let raw_ref = maps.get_map(map)?;
    let resolved = state.project_textures.resolved(raw_ref);
    resolve_rel_path(state, &resolved.path).map(|p| (p, None))
}

fn resolve_motion_clip(
    state: &EditorState,
    guid: AssetGuid,
    path: &str,
    importer: ImporterKind,
) -> Option<(PathBuf, Option<u32>)> {
    crate::timeline_2d_actions::motion_path(state, guid, path, importer)
        .ok()
        .or_else(|| resolve_rel_path(state, path))
        .map(|p| (p, None))
}

fn sprite_swap_slot<'a>(
    world: &'a me_ecs::World,
    entity: me_ecs::Entity,
    kind_key: &str,
    index: usize,
) -> Option<&'a me_scene::CanvasSpriteRef> {
    fn slot_at(slots: &me_scene::CanvasSpriteSlots, i: usize) -> Option<&me_scene::CanvasSpriteRef> {
        match i {
            0 => slots.normal.as_ref(),
            1 => slots.hovered.as_ref(),
            2 => slots.focused.as_ref(),
            3 => slots.pressed.as_ref(),
            4 => slots.disabled.as_ref(),
            _ => None,
        }
    }
    match kind_key {
        "Button" => {
            let btn = world.get::<me_scene::UiButton>(entity)?;
            slot_at(&btn.sprites, index)
        }
        "Toggle" => {
            let toggle = world.get::<me_scene::UiToggle>(entity)?;
            if index < 5 {
                slot_at(&toggle.sprites, index)
            } else {
                slot_at(&toggle.on_sprites, index - 5)
            }
        }
        _ => None,
    }
}

fn resolve_audio_clip(state: &EditorState, clip: &me_audio::AudioClipRef) -> Option<(PathBuf, Option<u32>)> {
    let me_audio::AudioClipRef::Asset { guid, path } = clip else {
        return None;
    };
    if let Some(p) = resolve_rel_path(state, path) {
        return Some((p, None));
    }
    if !guid.is_zero() {
        for entry in &state.asset_index {
            if entry.is_dir || !crate::state::audio::is_audio(&entry.path) {
                continue;
            }
            if AssetMeta::read(&entry.path, "", ImporterKind::Audio)
                .is_ok_and(|meta| meta.guid == *guid)
            {
                return Some((entry.path.clone(), None));
            }
        }
    }
    None
}

/// Resolve the bound project asset path (and optional sub-sprite slice ID) for an Inspector slot or ping button ID.
pub(crate) fn resolve_slot_asset(
    state: &EditorState,
    app: &App,
    slot_id: &str,
) -> Option<(PathBuf, Option<u32>)> {
    if let Some(rest) = slot_id.strip_prefix("Particle3DFlipbookPing_") {
        let index: usize = rest.parse().ok()?;
        let entity = state.active_inspected_entity()?;
        let modules = app.world.get::<me_vfx::SerializedParticleModules3D>(entity)?;
        let frame = modules.flipbook.frames.get(index)?;
        return resolve_sprite(state, frame.sprite_guid, &frame.sprite_path, frame.sprite_slice_id);
    }
    if let Some(rest) = slot_id.strip_prefix("SpriteSwapPing_") {
        let (kind_key, idx_str) = rest.split_once('_')?;
        let index: usize = idx_str.parse().ok()?;
        let entity = state.inspected_entity()?;
        let slot = sprite_swap_slot(&app.world, entity, kind_key, index)?;
        return resolve_sprite(state, slot.guid, &slot.path, slot.slice_id);
    }
    match slot_id {
        "InspMeshField" | "MeshPingAssetBtn" => {
            let entity = state.active_inspected_entity()?;
            if let Some(static_mesh) = app.world.get::<me_scene::skinning_3d::StaticMesh3D>(entity) {
                return resolve_model(state, static_mesh.model_guid, &static_mesh.model_path);
            }
            if let Some(skinned) = app.world.get::<me_render::SkinnedMesh3D>(entity) {
                return resolve_model(state, skinned.model_guid, &skinned.model_path);
            }
            None
        }
        "Slot_Skin3dModel" => {
            let entity = state.inspected_entity()?;
            let skinned = app.world.get::<me_render::SkinnedMesh3D>(entity)?;
            resolve_model(state, skinned.model_guid, &skinned.model_path)
        }
        "MaterialPickBtn" | "MatPingAssetBtn" => {
            let entity = state.active_inspected_entity()?;
            let binding = app.world.get::<me_scene::MeshSurfaceShaderRef>(entity)?;
            is_material_asset_path(&binding.path)
                .then(|| resolve_rel_path(state, &binding.path).map(|p| (p, None)))
                .flatten()
        }
        "SurfaceShaderPickBtn" | "SurfaceShaderPingBtn" => {
            if let Some(shader) = crate::asset_db::material_inspector::surface_shader(state)
                && !shader.trim().is_empty()
                && !is_material_asset_path(shader)
            {
                return resolve_surface_shader_ref(state, None, shader);
            }
            let entity = state.active_inspected_entity()?;
            let binding = app.world.get::<me_scene::MeshSurfaceShaderRef>(entity)?;
            resolve_surface_shader_ref(state, binding.guid, &binding.path)
        }
        "AlbedoTexPickBtn" | "AlbedoTexPingBtn" => resolve_material_map(state, app, MaterialMap::Base),
        "NormalTexPickBtn" | "NormalTexPingBtn" => resolve_material_map(state, app, MaterialMap::Normal),
        "OrmTexPickBtn" | "OrmTexPingBtn" => resolve_material_map(state, app, MaterialMap::Orm),
        "EmissionTexPickBtn" | "EmissiveTexPickBtn" | "EmissionTexPingBtn" => {
            resolve_material_map(state, app, MaterialMap::Emission)
        }
        "DecalTexPingBtn" => {
            let decal = app.world.get::<me_render::DecalProjector>(state.active_inspected_entity()?)?;
            resolve_rel_path(state, &decal.albedo_path).map(|p| (p, None))
        }
        "DecalNormalTexPingBtn" => {
            let decal = app.world.get::<me_render::DecalProjector>(state.active_inspected_entity()?)?;
            resolve_rel_path(state, &decal.normal_path).map(|p| (p, None))
        }
        "DecalOrmTexPingBtn" => {
            let decal = app.world.get::<me_render::DecalProjector>(state.active_inspected_entity()?)?;
            resolve_rel_path(state, &decal.orm_path).map(|p| (p, None))
        }
        "Btn_Col3dMaterialPick" | "Btn_Col3dMaterialPing" => {
            let mat = app.world.get::<me_physics::ColliderMaterial3D>(state.active_inspected_entity()?)?;
            resolve_rel_path(state, &mat.path).map(|p| (p, None))
        }
        "Particle3DMesh" | "Particle3DLocateMesh" => {
            let modules = app.world.get::<me_vfx::SerializedParticleModules3D>(state.active_inspected_entity()?)?;
            resolve_model(state, modules.mesh_guid, &modules.mesh_path)
        }
        "Particle3DTexture" => {
            let ps = app.world.get::<me_vfx::ParticleSystem3D>(state.active_inspected_entity()?)?;
            resolve_sprite(state, ps.sprite_guid, &ps.sprite_path, ps.sprite_slice_id)
        }
        "Slot_Anim2dClip" | "Btn_Anim2dPingClip" => {
            let player = app.world.get::<AnimationPlayer2D>(state.inspected_entity()?)?;
            let AnimationDriver2D::Timeline(clip) = &player.driver else {
                return None;
            };
            resolve_motion_clip(state, clip.guid, &clip.path, ImporterKind::Animation2DClip)
        }
        "Slot_Anim2dController" | "Btn_Anim2dPingController" => {
            let player = app.world.get::<AnimationPlayer2D>(state.inspected_entity()?)?;
            let AnimationDriver2D::Animator(ctrl) = &player.driver else {
                return None;
            };
            resolve_motion_clip(state, ctrl.guid, &ctrl.path, ImporterKind::AnimatorController)
        }
        "Slot_AnimStateMotion2D" | "Btn_AnimStateMotion2DPing" => {
            let crate::tool_state::AnimatorSelection::State(si) = state.tools.anim_selected else {
                return None;
            };
            let ctrl = crate::inspector_anim2d::graph(state, app)?;
            let clip = ctrl.states.get(si)?.motion_2d.as_ref()?;
            resolve_motion_clip(state, clip.guid, &clip.path, ImporterKind::Animation2DClip)
        }
        "SpriteMaskPingBtn" | "SpriteMaskSourcePick" | "SpriteMask2D_Source" => {
            let mask = app.world.get::<me_render::SpriteMask2D>(state.inspected_entity()?)?;
            resolve_sprite(state, mask.sprite_guid, &mask.sprite_path, mask.sprite_slice_id)
        }
        "Btn_TimelinePingAsset" => {
            let dir = app.world.get::<me_scene::TimelineDirector>(state.inspected_entity()?)?;
            resolve_rel_path(state, &dir.asset_path).map(|p| (p, None))
        }
        "Btn_W12BtPingAsset" => {
            let agent = app.world.get::<me_scene::BehaviorTreeAgent3D>(state.inspected_entity()?)?;
            resolve_rel_path(state, &agent.asset_path).map(|p| (p, None))
        }
        "SpriteAssetPickBtn" => {
            let sprite = app.world.get::<me_render::SpriteRenderer>(state.inspected_entity()?)?;
            resolve_sprite(state, sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id)
        }
        "UiImgSpritePickBtn" => {
            let img = app.world.get::<me_scene::UiImage>(state.inspected_entity()?)?;
            resolve_sprite(state, img.sprite_guid, &img.sprite_path, img.sprite_slice_id)
        }
        "RawImageTexturePick" => {
            let raw = app.world.get::<me_scene::UiRawImage>(state.inspected_entity()?)?;
            me_asset::color_texture::ColorTextureIndex::scan(&state.project_root)
                .ok()
                .and_then(|index| {
                    let source = index.resolve(raw.texture.guid, &raw.texture.path).ok()?;
                    reconcile_project_asset_path(state, &source.path)
                })
                .or_else(|| resolve_rel_path(state, &raw.texture.path))
                .map(|p| (p, None))
        }
        "AudioClipPickBtn" => {
            let src = app.world.get::<me_audio::AudioSource>(state.inspected_entity()?)?;
            resolve_audio_clip(state, &src.clip)
        }
        "UiTextFontPickBtn" => {
            let txt = app.world.get::<me_scene::UiText>(state.inspected_entity()?)?;
            let font = txt.font.as_ref()?;
            crate::font_watcher::backend(app)
                .and_then(|bridge| bridge.resolve(app, font).ok())
                .and_then(|choice| resolve_rel_path(state, &choice.reference.path))
                .or_else(|| resolve_rel_path(state, &font.path))
                .map(|p| (p, None))
        }
        _ => None,
    }
}

/// Returns `true` for every Inspector locate/ping button ID handled by this module.
pub(crate) fn is_command(id: &str) -> bool {
    matches!(
        id,
        ASSET_LOCATE_BTN
            | ASSET_REVEAL_BTN
            | FIELD_CTX_LOCATE_ASSET
            | "MeshPingAssetBtn"
            | "MatPingAssetBtn"
            | "SurfaceShaderPingBtn"
            | "AlbedoTexPingBtn"
            | "NormalTexPingBtn"
            | "OrmTexPingBtn"
            | "EmissionTexPingBtn"
            | "DecalTexPingBtn"
            | "DecalNormalTexPingBtn"
            | "DecalOrmTexPingBtn"
            | "Btn_Col3dMaterialPing"
            | "Particle3DLocateMesh"
            | "Btn_Anim2dPingClip"
            | "Btn_Anim2dPingController"
            | "Btn_AnimStateMotion2DPing"
            | "SpriteMaskPingBtn"
            | "Btn_TimelinePingAsset"
            | "Btn_W12BtPingAsset"
    ) || id.starts_with("InspAssetLocateBtn_")
        || id.starts_with("InspAssetRevealBtn_")
        || id.starts_with("Particle3DFlipbookPing_")
        || id.starts_with("SpriteSwapPing_")
}

/// Dispatch an Inspector locate/ping button command.
pub(crate) fn command(id: &str, state: &mut EditorState, app: &App) -> bool {
    if !is_command(id) {
        return false;
    }
    if id == ASSET_LOCATE_BTN || id.starts_with("InspAssetLocateBtn_") {
        if id == ASSET_LOCATE_BTN {
            if !ping_current_inspected_asset(state) {
                state.status_message = "No project asset to locate".into();
            }
        } else if let Some(tab_id) = id.strip_prefix("InspAssetLocateBtn_") {
            let locked = state.inspector_pro.secondary_locked(tab_id);
            if let Some(path) = resolve_inspected_asset_path(state, tab_id, locked) {
                ping_project_asset(state, &path, None, false);
            } else {
                state.status_message = "No project asset to locate".into();
            }
        }
        return true;
    }
    if id == ASSET_REVEAL_BTN || id.starts_with("InspAssetRevealBtn_") {
        let (tab_id, locked) = if let Some(tab_id) = id.strip_prefix("InspAssetRevealBtn_") {
            (tab_id, state.inspector_pro.secondary_locked(tab_id))
        } else {
            ("inspector", state.inspector_locked)
        };
        if let Some(target) = resolve_inspected_asset_path(state, tab_id, locked) {
            let rel = state.rel_path(&target);
            if !target.exists() {
                state.log("WARN", format!("Missing asset: {rel}"));
            } else {
                match crate::asset_db::file_actions::reveal_in_file_manager(&target) {
                    Ok(()) => state.log("INFO", format!("Requested file manager for '{rel}'")),
                    Err(error) => state.log("WARN", format!("Could not open file manager: {error}")),
                }
            }
        }
        return true;
    }
    let slot_id = if id == FIELD_CTX_LOCATE_ASSET {
        state
            .inspector_pro
            .field_context_target
            .as_ref()
            .map(|t| t.node_id.clone())
    } else {
        Some(id.to_owned())
    };
    let Some(slot_id) = slot_id else {
        return true;
    };
    if let Some((path, slice_id)) = resolve_slot_asset(state, app, &slot_id) {
        ping_project_asset(state, &path, slice_id, false);
    } else {
        state.status_message = "No project asset bound to this slot".into();
    }
    true
}

pub(crate) const ASSET_LOCATE_BAR_H: f32 = 26.0;

pub(crate) fn resolve_inspected_asset_path(
    state: &EditorState,
    tab_id: &str,
    effective_locked: bool,
) -> Option<PathBuf> {
    let is_primary = tab_id == "inspector";
    if state.audio.deferred.is_some()
        && let Some(draft) = &state.audio.draft
    {
        return Some(draft.path.clone());
    }
    if !is_primary
        && effective_locked
        && let Some(path) = state.inspector_pro.secondary_locked_asset_path(tab_id)
    {
        return Some(path);
    }
    if is_primary
        && state.inspector_locked
        && let Some(asset) = &state.locked_asset
    {
        return Some(asset.path.clone());
    }
    if let Some(path) = crate::asset_db::material_inspector::path(state) {
        return Some(path.to_path_buf());
    }
    if let Some(path) = crate::inspector_panel::asset_lock::selected_preview(state) {
        return Some(path.to_path_buf());
    }
    state.selected_asset.clone()
}

pub(crate) fn wrap_asset_locate_bar(
    tree: &mut me_ui::UiTree,
    state: &EditorState,
    inner: me_ui::UiNodeId,
    asset_path: &Path,
    tab_id: &str,
    w: f32,
    h: f32,
) -> me_ui::UiNodeId {
    use crate::{kit, theme_ext::pk};
    use me_ui::icons::lucide as ic;
    use me_ui::{Align, FlexDir, FontKind, UiStyle, WidgetKind};

    let (locate_id, reveal_id) = if tab_id == "inspector" || tab_id.is_empty() {
        (ASSET_LOCATE_BTN.to_owned(), ASSET_REVEAL_BTN.to_owned())
    } else {
        (format!("{ASSET_LOCATE_BTN}_{tab_id}"), format!("{ASSET_REVEAL_BTN}_{tab_id}"))
    };

    let shell = tree.spawn(
        "InspAssetShell",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 0.0,
            corner_radius: 0.0,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let bar = tree.spawn(
        "InspAssetLocateBar",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(ASSET_LOCATE_BAR_H),
            gap: 4.0,
            pad: Some([8.0, 0.0, 6.0, 0.0]),
            align_items: Some(Align::Center),
            corner_radius: 0.0,
            fill_color: crate::theme_ext::hex(0x25272C),
            flex_shrink: 0.0,
            clip_children: true,
            ..Default::default()
        },
    );
    let rel = state.asset_rel(asset_path);
    let path_lbl = kit::text_grow(tree, "InspAssetLocateBar::path", &rel, 11.0, pk::MUTED, FontKind::Sans);
    tree.set_tooltip(path_lbl, rel);
    tree.add_child(bar, path_lbl);

    let locate_btn = kit::text_btn(
        tree,
        state,
        &locate_id,
        Some(ic::LOCATE_FIXED),
        "Locate",
        false,
        20.0,
        true,
        false,
        pk::TEXT,
    );
    tree.set_tooltip(locate_btn, "Locate asset in Project panel");
    tree.add_child(bar, locate_btn);

    let reveal_btn = kit::icon_btn(tree, state, &reveal_id, ic::FOLDER_OPEN, 20.0, 12.0, false, pk::MUTED);
    tree.set_tooltip(reveal_btn, "Show in Explorer");
    tree.add_child(bar, reveal_btn);

    let sep = tree.spawn(
        "InspAssetLocateBar::sep",
        WidgetKind::Panel,
        UiStyle {
            width: Some(w),
            height: Some(1.0),
            absolute_pos: Some([0.0, ASSET_LOCATE_BAR_H - 1.0]),
            fill_color: crate::theme_ext::hex(0x1A1C20),
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(bar, sep);

    tree.add_child(shell, bar);
    tree.add_child(shell, inner);
    shell
}

//! Retained `InspectorSubtreeCache` built on `UiTree::snapshot_subtree` / `UiTree::splice_subtree`.
//!
//! Caches up to 4 concurrent Inspector tab slots (`"inspector"`, `"inspector#2"`, `"inspector#3"`,
//! `"inspector#4"`). Uses an O(1) dirty key backed by `WorldId`, `ArchetypeGeneration`,
//! per-entity Bevy ECS component change ticks, and a lightweight target value fingerprint, with
//! strict bypass guards and local hover filtering so hovering Scene View / Hierarchy / Project /
//! Toolbar / Status Bar hits the cache 100%.

use crate::state::{CompKind, EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_ecs::bevy_ecs::archetype::{ArchetypeGeneration, ArchetypeId};
use me_ecs::bevy_ecs::change_detection::Tick;
use me_ecs::bevy_ecs::world::WorldId;
use me_ecs::{Entity, LocalTransform, SceneActive, SceneStatic};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use me_scene::{PrefabInstanceNode, SceneName, SceneStaticFlags, TransactionLog};
use me_base::FxHashSet;
use me_ui::{UiNodeId, UiSubtreeSnapshot, UiTree};
use std::cell::{Cell, RefCell};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

const MAX_SLOTS: usize = 4;

thread_local! {
    static CACHE_HITS: Cell<u64> = const { Cell::new(0) };
    static CACHE_MISSES: Cell<u64> = const { Cell::new(0) };
}

#[derive(Clone, Debug, PartialEq)]
struct CacheKey {
    world_id: WorldId,
    arch_gen: ArchetypeGeneration,
    built_tick: Option<Tick>,
    targets: Vec<u64>,
    target_archetypes: Vec<ArchetypeId>,
    related_entities: Vec<(Entity, ArchetypeId)>,
    target_fast_hash: u64,
    selected_asset: Option<PathBuf>,
    locked_asset: Option<PathBuf>,
    focus_panel_when_asset: Option<FocusPanel>,
    inspector_locked: bool,
    read_only_secondary: bool,
    locked_entities_hash: u64,
    width_bits: u32,
    height_bits: u32,
    hovered_in_inspector: Option<String>,
    pressed_in_inspector: Option<String>,
    focused_input: FocusedInput,
    open_menu: OpenMenu,
    context_comp: Option<CompKind>,
    debug_mode: bool,
    search_query: String,
    transform_world_space: bool,
    uniform_scale_lock: bool,
    fold_revision: u64,
    fold_state_hash: u64,
    cache_revision: u64,
    asset_index_revision: u64,
    tag_layers_hash: u64,
    add_comp_flashing: bool,
    label_split_bits: u32,
    preview_height_bits: Option<u32>,
    mesh_filter_details_open: bool,
    scene_dirty: bool,
    tx_undo_len: usize,
    tx_redo_len: usize,
    is_playing: bool,
    is_paused: bool,
    play_step_count: u64,
    preview_hash: u64,
    canvas_focus: Option<String>,
    particle_folds: u64,
    particle_3d_folds: u32,
    standard_dropdown_page: Option<(Entity, usize)>,
    canvas_control_order: Option<[crate::inspector_canvas_control_actions::Control; 3]>,
}

struct CachedSlot {
    key: CacheKey,
    snapshot: UiSubtreeSnapshot,
    node_names: FxHashSet<String>,
    search_match_count: Option<(usize, usize)>,
    prefab_owner: Option<Entity>,
    prefab_field_hits: Vec<(String, String)>,
    prefab_menu_hits: Vec<(String, String)>,
}

struct SlotCache {
    slots: [Option<CachedSlot>; MAX_SLOTS],
    last_slot: Option<usize>,
}

thread_local! {
    static SLOTS: RefCell<SlotCache> = const {
        RefCell::new(SlotCache { slots: [None, None, None, None], last_slot: None })
    };
}

fn slot_index(tab_id: &str) -> Option<usize> {
    match tab_id {
        "inspector" => Some(0),
        "inspector#2" => Some(1),
        "inspector#3" => Some(2),
        "inspector#4" => Some(3),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) fn cache_stats() -> (u64, u64) {
    (CACHE_HITS.with(Cell::get), CACHE_MISSES.with(Cell::get))
}

#[cfg(test)]
pub(crate) fn reset_stats() {
    CACHE_HITS.with(|c| c.set(0));
    CACHE_MISSES.with(|c| c.set(0));
    SLOTS.with(|s| {
        let mut cache = s.borrow_mut();
        cache.slots = [None, None, None, None];
        cache.last_slot = None;
    });
}

/// View parameters supplied when rendering primary or secondary Inspector tabs.
pub(crate) struct TabCacheView<'a> {
    pub tab_id: &'a str,
    pub targets: &'a [Entity],
    pub selected_asset: Option<PathBuf>,
    pub locked_asset: Option<PathBuf>,
    pub inspector_locked: bool,
    pub read_only_secondary: bool,
    pub scroll: f32,
    pub debug_mode: bool,
    pub search_query: &'a str,
}

fn should_bypass(state: &EditorState) -> bool {
    (state.is_playing && !state.is_paused)
        || state.focused_input != FocusedInput::None
        || state.open_menu != OpenMenu::None
        || state.audio.deferred.is_some()
        || state.prefab_ui.reveal_scroll.get().is_some()
        || state.script_ui.reveal_scroll.get().is_some()
        || state.rule_tile.variant.reveal_scroll.get().is_some()
        || state.color_target.is_some()
        || state.prefab_drag.is_some()
        || state.lighting_slider.is_some()
        || state.lighting_number.is_some()
        || state.script_ui.preview.is_some()
        || state.inspector_pro.value_scrub.is_some()
        || state.inspector_pro.comp_drag.is_some()
        || state.material_drag.is_some()
        || state.audio.drop_feedback.is_some()
        || state.canvas_picker.is_some()
        || state.mixer_group_picker.is_some()
        || state.canvas_controls.show_password.is_some()
        || state.numeric_field.is_some()
        || !state.numeric_draft.is_empty()
        || state.particle_inspector.is_active()
        || state.lod_inspector.is_active()
        || state.asset_preview.clip.borrow().is_active()
        || state.code.debugger.paused.is_some()
}

fn hash_locked_entities(state: &EditorState) -> u64 {
    if state.locked_entities.is_empty() {
        return 0;
    }
    let mut sum = 0u64;
    let mut xor = 0u64;
    for &bits in &state.locked_entities {
        sum = sum.wrapping_add(bits.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        xor ^= bits.rotate_left(17);
    }
    sum ^ xor
}

fn hash_fold_state(state: &EditorState) -> u64 {
    let mut bits = 0u64;
    for (i, flag) in [
        state.fold_transform,
        state.fold_mesh_filter,
        state.fold_mesh,
        state.fold_material,
        state.fold_light,
        state.fold_directional_light,
        state.fold_point_light,
        state.fold_camera,
        state.fold_rigidbody,
        state.fold_collider,
        state.fold_audio,
        state.audio.fold_listener,
        state.fold_timeline,
        state.fold_animator,
        state.skin_ui.folded,
        state.trail_inspector.collapsed,
        state.graphic_effects.collapsed[0],
        state.graphic_effects.collapsed[1],
    ]
    .into_iter()
    .enumerate()
    {
        if flag {
            bits |= 1u64 << i;
        }
    }
    let mut xor = 0u64;
    for &key in &state.canvas_fields_folded {
        // Static &'static str keys: fold content bytes via fast FNV-1a mix.
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for &b in key.as_bytes() {
            h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
        xor ^= h;
    }
    let mut slot_xor = 0u64;
    for &(entity, slot) in &state.script_ui.folded_slots {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        entity.to_bits().hash(&mut h);
        slot.hash(&mut h);
        slot_xor ^= h.finish();
    }
    let mut grp_xor = 0u64;
    for (entity, slot, group) in &state.script_ui.folded_groups {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        entity.to_bits().hash(&mut h);
        slot.hash(&mut h);
        group.hash(&mut h);
        grp_xor ^= h.finish();
    }
    bits ^ xor.rotate_left(19)
        ^ ((state.canvas_fields_folded.len() as u64) << 40)
        ^ slot_xor.rotate_left(7)
        ^ ((state.script_ui.folded_slots.len() as u64) << 48)
        ^ grp_xor.rotate_left(29)
        ^ ((state.script_ui.folded_groups.len() as u64) << 56)
}

fn hash_preview_state(state: &EditorState) -> u64 {
    (u64::from(state.show_material_preview))
        | ((state.preview_mode as u64) << 1)
        | ((state.preview_debug as u64) << 9)
        | ((state.preview_primitive as u64) << 17)
        | ((state.preview_light_preset as u64) << 25)
}

fn hash_targets_fast(world: &me_ecs::World, targets: &[Entity]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for &e in targets {
        e.to_bits().hash(&mut h);
        if let Some(tr) = world.get::<LocalTransform>(e) {
            for v in tr.translation { v.to_bits().hash(&mut h); }
            for v in tr.rotation { v.to_bits().hash(&mut h); }
            for v in tr.scale { v.to_bits().hash(&mut h); }
        }
        world.get::<SceneName>(e).map(|n| n.0.as_str()).hash(&mut h);
        world.get::<SceneActive>(e).map(|a| a.0).hash(&mut h);
        world.get::<SceneStatic>(e).map(|s| s.0).hash(&mut h);
        world.get::<SceneStaticFlags>(e).map(|s| s.0).hash(&mut h);
        if let Some(mr) = world.get::<MeshRenderer>(e) {
            (mr.mesh_id, mr.enabled, mr.metallic.to_bits(), mr.roughness.to_bits()).hash(&mut h);
            for v in mr.base_color { v.to_bits().hash(&mut h); }
        }
        if let Some(dl) = world.get::<DirectionalLight>(e) {
            (dl.intensity.to_bits(), dl.cast_shadows).hash(&mut h);
        }
        if let Some(pl) = world.get::<PointLight>(e) {
            (pl.intensity.to_bits(), pl.range.to_bits()).hash(&mut h);
        }
        if let Some(sl) = world.get::<SpotLight>(e) {
            (sl.enabled, sl.intensity.to_bits(), sl.range.to_bits()).hash(&mut h);
        }
        if let Some(cam) = world.get::<Camera3D>(e) {
            (cam.active, cam.fov_y_degrees.to_bits(), cam.near.to_bits(), cam.far.to_bits()).hash(&mut h);
        }
        if let Some(p) = world.get::<PrefabInstanceNode>(e) {
            p.overridden_fields.len().hash(&mut h);
        }
    }
    h.finish()
}

fn target_archetypes(world: &me_ecs::World, targets: &[Entity]) -> Vec<ArchetypeId> {
    targets
        .iter()
        .filter_map(|&e| world.get_entity(e).ok().map(|er| er.archetype().id()))
        .collect()
}

fn collect_related_entities(world: &me_ecs::World, targets: &[Entity]) -> Vec<(Entity, ArchetypeId)> {
    let mut related = Vec::new();
    let mut seen: FxHashSet<Entity> = targets.iter().copied().collect();
    let mut push = |e: Entity| {
        if seen.insert(e)
            && let Ok(er) = world.get_entity(e)
        {
            related.push((e, er.archetype().id()));
        }
    };
    for &t in targets {
        let mut cur = world.get::<me_ecs::ParentEntity>(t).map(|p| p.0);
        let mut depth = 0;
        while let Some(parent) = cur && depth < 64 {
            push(parent);
            cur = world.get::<me_ecs::ParentEntity>(parent).map(|p| p.0);
            depth += 1;
        }
        let push_binding = |binding: me_physics::RuntimeBodyBinding, push: &mut dyn FnMut(Entity)| {
            if let me_physics::RuntimeBodyBinding::Entity { entity, .. } = binding {
                push(entity);
            }
        };
        if let Some(j) = world.get::<me_physics::FixedJoint3D>(t) { push_binding(j.connected_body, &mut push); }
        if let Some(j) = world.get::<me_physics::HingeJoint3D>(t) { push_binding(j.connected_body, &mut push); }
        if let Some(j) = world.get::<me_physics::DistanceJoint3D>(t) { push_binding(j.connected_body, &mut push); }
        if let Some(j) = world.get::<me_physics::SpringJoint3D>(t) { push_binding(j.connected_body, &mut push); }
        if let Some(j) = world.get::<me_physics::PrismaticJoint3D>(t) { push_binding(j.connected_body, &mut push); }
        if let Some(j) = world.get::<me_physics::ConfigurableJoint3D>(t) { push_binding(j.connected_body, &mut push); }
        if let Some(sr) = world.get::<me_scene::ScrollRect>(t) {
            if let me_scene::RuntimeCanvasEntityBinding::Entity { entity, .. } = sr.viewport { push(entity); }
            if let me_scene::RuntimeCanvasEntityBinding::Entity { entity, .. } = sr.content { push(entity); }
        }
    }
    related
}

fn entity_ticks_clean(world: &me_ecs::World, targets: &[Entity], related: &[(Entity, ArchetypeId)], built_tick: Tick) -> bool {
    let this_tick = world.read_change_tick();
    if this_tick.get().wrapping_sub(built_tick.get()) >= me_ecs::bevy_ecs::change_detection::MAX_CHANGE_AGE {
        return false;
    }
    for &e in targets.iter().chain(related.iter().map(|(e, _)| e)) {
        let Ok(er) = world.get_entity(e) else { return false; };
        for comp_id in er.archetype().components() {
            if er.get_change_ticks_by_id(*comp_id).is_some_and(|t| t.is_changed(built_tick, this_tick)) {
                return false;
            }
        }
    }
    true
}

fn particle_3d_fold_bits(state: &EditorState) -> u32 {
    state.particle_3d_inspector.fold_bits()
}

fn hash_tag_layers(state: &EditorState) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for slot in 0u8..32 {
        if let Some(name) = state.tag_layers.layer(state, slot) {
            slot.hash(&mut h);
            name.hash(&mut h);
        }
    }
    h.finish()
}

fn key_matches(
    cached: &CacheKey,
    app: &App,
    state: &EditorState,
    view: &TabCacheView<'_>,
    w: f32,
    h: f32,
    local_hover: Option<&str>,
    local_pressed: Option<&str>,
) -> bool {
    if cached.world_id != app.world.id()
        || cached.arch_gen != app.world.archetypes().generation()
        || cached.width_bits != w.to_bits()
        || cached.height_bits != h.to_bits()
        || cached.inspector_locked != view.inspector_locked
        || cached.read_only_secondary != view.read_only_secondary
        || cached.debug_mode != view.debug_mode
        || cached.search_query != view.search_query
        || cached.focused_input != state.focused_input
        || cached.open_menu != state.open_menu
        || cached.context_comp != state.context_comp
        || cached.transform_world_space != state.inspector_pro.transform_world_space
        || cached.uniform_scale_lock != state.uniform_scale_lock
        || cached.fold_revision != state.inspector_pro.fold_revision
        || cached.cache_revision != state.inspector_pro.cache_revision
        || cached.asset_index_revision != state.asset_index_revision
        || cached.tag_layers_hash != hash_tag_layers(state)
        || cached.add_comp_flashing != state.script_ui.flashing("OpenAddCompBtn")
        || cached.label_split_bits != state.inspector_pro.effective_label_ratio().to_bits()
        || cached.preview_height_bits != state.inspector_pro.preview_height.map(f32::to_bits)
        || cached.mesh_filter_details_open != state.inspector_pro.mesh_filter_details_open
        || cached.scene_dirty != state.scene_dirty
        || cached.is_playing != state.is_playing
        || cached.is_paused != state.is_paused
        || cached.play_step_count != state.play_step_count
        || cached.hovered_in_inspector.as_deref() != local_hover
        || cached.pressed_in_inspector.as_deref() != local_pressed
        || cached.canvas_focus.as_deref() != state.canvas_controls.focus.as_deref()
        || cached.particle_folds != state.particle_inspector.fold_bits()
        || cached.particle_3d_folds != particle_3d_fold_bits(state)
        || cached.standard_dropdown_page != state.standard_dropdown_page
        || cached.canvas_control_order != view.targets.first().map(|&e| state.canvas_controls.order(e))
        || cached.selected_asset != view.selected_asset
        || cached.locked_asset != view.locked_asset
    {
        return false;
    }
    let focus_panel_when_asset = view.selected_asset.as_ref().map(|_| state.focus_panel);
    if cached.focus_panel_when_asset != focus_panel_when_asset {
        return false;
    }
    if cached.targets.len() != view.targets.len()
        || cached.targets.iter().zip(view.targets).any(|(&bits, e)| bits != e.to_bits())
    {
        return false;
    }
    let tx_log = app.world.get_resource::<TransactionLog>();
    if cached.tx_undo_len != tx_log.map_or(0, TransactionLog::undo_len)
        || cached.tx_redo_len != tx_log.map_or(0, TransactionLog::redo_len)
        || cached.locked_entities_hash != hash_locked_entities(state)
        || cached.fold_state_hash != hash_fold_state(state)
        || cached.preview_hash != hash_preview_state(state)
    {
        return false;
    }
    if cached.target_archetypes.len() != view.targets.len() {
        return false;
    }
    for (&arch_id, &e) in cached.target_archetypes.iter().zip(view.targets) {
        let Ok(er) = app.world.get_entity(e) else { return false; };
        if er.archetype().id() != arch_id {
            return false;
        }
    }
    for &(rel_e, rel_arch) in &cached.related_entities {
        let Ok(er) = app.world.get_entity(rel_e) else { return false; };
        if er.archetype().id() != rel_arch {
            return false;
        }
    }
    if let Some(built_tick) = cached.built_tick {
        return entity_ticks_clean(&app.world, view.targets, &cached.related_entities, built_tick);
    }
    if !cached.related_entities.is_empty()
        && cached.target_fast_hash != hash_targets_with_related(&app.world, view.targets, &cached.related_entities)
    {
        return false;
    }
    if !cached.related_entities.is_empty() {
        return true;
    }
    cached.target_fast_hash == hash_targets_fast(&app.world, view.targets)
}

fn hash_targets_with_related(world: &me_ecs::World, targets: &[Entity], related: &[(Entity, ArchetypeId)]) -> u64 {
    let base = hash_targets_fast(world, targets);
    if related.is_empty() {
        return base;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    base.hash(&mut h);
    for &(e, _) in related {
        e.to_bits().hash(&mut h);
        if let Some(tr) = world.get::<LocalTransform>(e) {
            for v in tr.translation { v.to_bits().hash(&mut h); }
            for v in tr.rotation { v.to_bits().hash(&mut h); }
            for v in tr.scale { v.to_bits().hash(&mut h); }
        }
        world.get::<me_physics::RigidBody3D>(e).map(|rb| rb.enabled).hash(&mut h);
        if let Some(rt) = world.get::<me_scene::RectTransform>(e) {
            for v in rt.size_delta { v.to_bits().hash(&mut h); }
            for v in rt.anchored_position { v.to_bits().hash(&mut h); }
            for v in rt.anchor_min { v.to_bits().hash(&mut h); }
            for v in rt.anchor_max { v.to_bits().hash(&mut h); }
        }
    }
    h.finish()
}

fn build_key(
    app: &App,
    state: &EditorState,
    view: &TabCacheView<'_>,
    w: f32,
    h: f32,
    hovered_in_inspector: Option<String>,
    pressed_in_inspector: Option<String>,
) -> CacheKey {
    let tx_log = app.world.get_resource::<TransactionLog>();
    let related_entities = collect_related_entities(&app.world, view.targets);
    let target_fast_hash = hash_targets_with_related(&app.world, view.targets, &related_entities);
    CacheKey {
        world_id: app.world.id(),
        arch_gen: app.world.archetypes().generation(),
        built_tick: None,
        targets: view.targets.iter().map(|e| e.to_bits()).collect(),
        target_archetypes: target_archetypes(&app.world, view.targets),
        related_entities,
        target_fast_hash,
        selected_asset: view.selected_asset.clone(),
        locked_asset: view.locked_asset.clone(),
        focus_panel_when_asset: view.selected_asset.as_ref().map(|_| state.focus_panel),
        inspector_locked: view.inspector_locked,
        read_only_secondary: view.read_only_secondary,
        locked_entities_hash: hash_locked_entities(state),
        width_bits: w.to_bits(),
        height_bits: h.to_bits(),
        hovered_in_inspector,
        pressed_in_inspector,
        focused_input: state.focused_input,
        open_menu: state.open_menu,
        context_comp: state.context_comp,
        debug_mode: view.debug_mode,
        search_query: view.search_query.to_owned(),
        transform_world_space: state.inspector_pro.transform_world_space,
        uniform_scale_lock: state.uniform_scale_lock,
        fold_revision: state.inspector_pro.fold_revision,
        fold_state_hash: hash_fold_state(state),
        cache_revision: state.inspector_pro.cache_revision,
        asset_index_revision: state.asset_index_revision,
        tag_layers_hash: hash_tag_layers(state),
        add_comp_flashing: state.script_ui.flashing("OpenAddCompBtn"),
        label_split_bits: state.inspector_pro.effective_label_ratio().to_bits(),
        preview_height_bits: state.inspector_pro.preview_height.map(f32::to_bits),
        mesh_filter_details_open: state.inspector_pro.mesh_filter_details_open,
        scene_dirty: state.scene_dirty,
        tx_undo_len: tx_log.map_or(0, TransactionLog::undo_len),
        tx_redo_len: tx_log.map_or(0, TransactionLog::redo_len),
        is_playing: state.is_playing,
        is_paused: state.is_paused,
        play_step_count: state.play_step_count,
        preview_hash: hash_preview_state(state),
        canvas_focus: state.canvas_controls.focus.clone(),
        particle_folds: state.particle_inspector.fold_bits(),
        particle_3d_folds: particle_3d_fold_bits(state),
        standard_dropdown_page: state.standard_dropdown_page,
        canvas_control_order: view.targets.first().map(|&e| state.canvas_controls.order(e)),
    }
}

/// Invalidate the primary-slot continuity gate so returning from an asset editor
/// or bypassed build always rebuilds and repopulates primary layout registries.
pub(crate) fn invalidate_last_slot() {
    SLOTS.with(|slots| {
        slots.borrow_mut().last_slot = None;
    });
}

/// Seal the cache entry for `tab_id` with a fresh ECS change tick so any subsequent
/// component mutation on any inspected entity immediately invalidates the cache.
pub(crate) fn seal_built_tick(app: &mut App, tab_id: &str) {
    let Some(idx) = slot_index(tab_id) else { return; };
    SLOTS.with(|slots| {
        let mut cache = slots.borrow_mut();
        if let Some(entry) = cache.slots[idx].as_mut()
            && entry.key.world_id == app.world.id()
            && entry.key.built_tick.is_none()
        {
            entry.key.built_tick = Some(app.world.increment_change_tick());
        }
    });
}

/// Attempt to splice a cached Inspector subtree into `tree`. Returns `Some(root)` on hit.
pub(crate) fn try_splice_cached(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    view: &TabCacheView<'_>,
    w: f32,
    h: f32,
) -> Option<UiNodeId> {
    let idx = slot_index(view.tab_id)?;
    if should_bypass(state) || view.selected_asset.is_some() || view.locked_asset.is_some() {
        if idx == 0 {
            invalidate_last_slot();
        }
        CACHE_MISSES.with(|c| c.set(c.get() + 1));
        return None;
    }
    let hit = SLOTS.with(|slots| {
        let mut cache = slots.borrow_mut();
        // Only primary slot 0 relies on primary layout registries cleared by asset editors.
        if idx == 0 && cache.last_slot != Some(0) {
            return None;
        }
        let entry = match cache.slots[idx].as_ref() {
            Some(entry) => entry,
            None => {
                if idx == 0 {
                    cache.last_slot = None;
                }
                return None;
            }
        };
        let local_hover = (!state.hovered.is_empty() && entry.node_names.contains(&state.hovered))
            .then_some(state.hovered.as_str());
        let local_pressed = state.inspector_pro.pressed_node.as_deref()
            .filter(|name| !name.is_empty() && entry.node_names.contains(*name));
        if !key_matches(&entry.key, app, state, view, w, h, local_hover, local_pressed) {
            if idx == 0 {
                cache.last_slot = None;
            }
            return None;
        }
        let root = tree.splice_subtree(&entry.snapshot)?;
        crate::panels::inspector_scroll::update_cached_scroll(tree, view.tab_id, view.scroll);
        if view.tab_id == "inspector" {
            state.inspector_pro.search_match_count.set(entry.search_match_count);
            state.prefab_ui.layout_owner.set(entry.prefab_owner);
            if !entry.prefab_field_hits.is_empty() {
                *state.prefab_ui.field_hits.borrow_mut() = entry.prefab_field_hits.clone();
            }
            if !entry.prefab_menu_hits.is_empty() {
                *state.prefab_ui.menu_hits.borrow_mut() = entry.prefab_menu_hits.clone();
            }
        } else {
            state.inspector_pro.set_secondary_search_match_count(view.tab_id, entry.search_match_count);
        }
        Some(root)
    });
    if hit.is_some() {
        CACHE_HITS.with(|c| c.set(c.get() + 1));
    } else {
        CACHE_MISSES.with(|c| c.set(c.get() + 1));
    }
    hit
}

/// Capture a freshly built Inspector subtree into the cache slot for `view.tab_id`.
pub(crate) fn store_built_subtree(
    tree: &UiTree,
    root: UiNodeId,
    app: &App,
    state: &EditorState,
    view: &TabCacheView<'_>,
    w: f32,
    h: f32,
) {
    if should_bypass(state) || view.selected_asset.is_some() || view.locked_asset.is_some() {
        return;
    }
    let Some(idx) = slot_index(view.tab_id) else {
        return;
    };
    let Some(snapshot) = tree.snapshot_subtree(root) else {
        return;
    };
    let node_names: FxHashSet<String> = snapshot.nodes().iter().map(|n| n.name.clone()).collect();
    let local_hover = (!state.hovered.is_empty() && node_names.contains(&state.hovered))
        .then(|| state.hovered.clone());
    let local_pressed = state.inspector_pro.pressed_node.as_deref()
        .filter(|name| !name.is_empty() && node_names.contains(*name))
        .map(str::to_owned);
    let key = build_key(app, state, view, w, h, local_hover, local_pressed);
    let search_match_count = if view.tab_id == "inspector" {
        state.inspector_pro.search_match_count.get()
    } else {
        state.inspector_pro.secondary_search_match_count(view.tab_id)
    };
    let entry = CachedSlot {
        key,
        snapshot,
        node_names,
        search_match_count,
        prefab_owner: state.prefab_ui.layout_owner.get(),
        prefab_field_hits: state.prefab_ui.field_hits.borrow().clone(),
        prefab_menu_hits: state.prefab_ui.menu_hits.borrow().clone(),
    };
    SLOTS.with(|slots| {
        let mut cache = slots.borrow_mut();
        cache.slots[idx] = Some(entry);
        if idx == 0 {
            cache.last_slot = Some(0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inspector_panel::build_inspector;
    use me_audio::AudioSource;
    use me_ecs::WorldTransform;
    use me_physics::{Collider3D, RigidBody3D};
    use std::collections::BTreeSet;
    use std::time::Instant;

    static CACHE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn bench_inspector_subtree_cache_100x() {
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_stats();
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();

        for i in 0..10_000 {
            app.world.spawn((
                SceneName(format!("BgEntity_{i}")),
                LocalTransform { translation: [i as f32 * 0.01, 0.0, 0.0], ..LocalTransform::IDENTITY },
                WorldTransform::IDENTITY,
                MeshRenderer::default(),
            ));
        }

        let hero = app
            .world
            .spawn((
                SceneName("HeroPrefab".into()),
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                MeshRenderer::default(),
                DirectionalLight::default(),
                Camera3D::default(),
                RigidBody3D::default(),
                Collider3D::default(),
                AudioSource::default(),
            ))
            .id();
        app.world.entity_mut(hero).insert(PrefabInstanceNode {
            source: me_scene::PrefabSourceRef { guid: None, path: "assets/Prefabs/Hero.prefab.ron".into() },
            instance_root_id: 999,
            instance_root: hero,
            source_entity_id: 1,
            overridden_fields: BTreeSet::new(),
            source_state: me_scene::PrefabSourceState::MissingAsset,
            audio_tracked: false,
        });
        state.select_entity(Some(hero), &app);
        state.hovered = "scene_view".into();

        // Cold build + layout (exact live Editor workspace path: UiTree::new_reusing_layout)
        let mut cold_tree = UiTree::new_reusing_layout();
        let t0 = Instant::now();
        let cold_root = build_inspector(&mut cold_tree, &app, &state, 320.0, 720.0);
        cold_tree.set_root(cold_root);
        cold_tree.compute_layout(320.0, 720.0);
        seal_built_tick(&mut app, "inspector");
        let cold_us = t0.elapsed().as_secs_f64() * 1_000_000.0;
        let cold_len = cold_tree.len();
        assert!(cold_tree.find_by_name("Fold_Transform").is_some());
        assert!(cold_tree.find_by_name("Fold_Camera").is_some());
        assert!(cold_tree.find_by_name("Fold_Audio").is_some());
        assert_eq!(cache_stats(), (0, 1));

        // 99 steady-state cached rebuilds + layout while hovering "scene_view"
        let mut hot_tree_last = UiTree::new_reusing_layout();
        let t_hot = Instant::now();
        for _ in 0..99 {
            let mut t = UiTree::new_reusing_layout();
            let root = build_inspector(&mut t, &app, &state, 320.0, 720.0);
            t.set_root(root);
            t.compute_layout(320.0, 720.0);
            hot_tree_last = t;
        }
        let hot_avg_us = (t_hot.elapsed().as_secs_f64() * 1_000_000.0) / 99.0;
        let speedup = cold_us / hot_avg_us.max(0.001);
        println!(
            "INSPECTOR_CACHE_BENCH cold_us={cold_us:.1} hot_avg_us={hot_avg_us:.2} speedup={speedup:.1}x nodes={cold_len}"
        );

        assert_eq!(cache_stats(), (99, 1), "hovering scene_view must hit cache 99/99");
        assert_eq!(hot_tree_last.len(), cold_len, "node count parity");
        assert!(hot_tree_last.find_by_name("Fold_Transform").is_some());
        assert!(hot_tree_last.find_by_name("Fold_Camera").is_some());
        assert!(hot_tree_last.find_by_name("Fold_Audio").is_some());

        // Mutating LocalTransform immediately invalidates cache.
        app.world.get_mut::<LocalTransform>(hero).unwrap().translation[0] = 42.0;
        let mut invalidated_tree = UiTree::new_reusing_layout();
        let root2 = build_inspector(&mut invalidated_tree, &app, &state, 320.0, 720.0);
        invalidated_tree.set_root(root2);
        invalidated_tree.compute_layout(320.0, 720.0);
        assert_eq!(cache_stats(), (99, 2), "component mutation must invalidate cache");
        assert_eq!(invalidated_tree.len(), cold_len);

        assert!(speedup >= 10.0, "expected >=10x speedup on cached rebuild+layout (got {speedup:.1}x)");
    }

    #[test]
    fn entity_asset_entity_roundtrip_repopulates_layout_registries() {
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_stats();
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let entity = app.world.spawn((
            SceneName("Cube".into()),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            PointLight::default(),
        )).id();
        state.select_entity(Some(entity), &app);

        // 1. Entity build populates cache + inspector_folds.
        let mut tree = UiTree::new_reusing_layout();
        let root = build_inspector(&mut tree, &app, &state, 320.0, 720.0);
        tree.set_root(root);
        tree.compute_layout(320.0, 720.0);
        seal_built_tick(&mut app, "inspector");
        assert_eq!(cache_stats(), (0, 1));

        // 2. Switch to an asset editor; clears layout registries and invalidates last_slot.
        let tmp_asset = std::env::temp_dir().join("me_cache_roundtrip_test.txt");
        let _ = std::fs::write(&tmp_asset, "hello");
        state.selected_asset = Some(tmp_asset.clone());
        state.focus_panel = FocusPanel::Project;
        let mut asset_tree = UiTree::new_reusing_layout();
        let a_root = build_inspector(&mut asset_tree, &app, &state, 320.0, 720.0);
        asset_tree.set_root(a_root);
        assert!(asset_tree.find_by_name("AssetInspHdr").is_some(), "expected asset inspector");
        let _ = std::fs::remove_file(&tmp_asset);

        // Confirm asset editor cleared primary fold registry.
        assert!(!crate::inspector_actions::folds::right_click(&mut state, &app, "Fold_PointLight"));

        // 3. Return to the entity; must miss cache (rebuilding & repopulating folds/order) instead of serving stale cached tree.
        state.selected_asset = None;
        state.focus_panel = FocusPanel::Inspector;
        state.select_entity(Some(entity), &app);
        let mut tree2 = UiTree::new_reusing_layout();
        let root2 = build_inspector(&mut tree2, &app, &state, 320.0, 720.0);
        tree2.set_root(root2);
        tree2.compute_layout(320.0, 720.0);
        assert_eq!(cache_stats(), (0, 2), "returning from asset editor must rebuild entity inspector");

        // Both inspector_folds and inspector_order must have been repopulated after returning from asset editor.
        assert!(crate::inspector_actions::folds::right_click(&mut state, &app, "Fold_PointLight"));
        assert_eq!(state.inspector_folds.menu_targets.as_deref(), Some(&[entity][..]));
        state.inspector_order.clear_layout();
    }

    #[test]
    fn two_simultaneous_inspector_tabs_both_hit_cache_without_thrashing() {
        let _guard = CACHE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_stats();
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let entity_a = app.world.spawn((
            SceneName("PrimaryEntity".into()),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            PointLight::default(),
        )).id();
        let entity_b = app.world.spawn((
            SceneName("SecondaryEntity".into()),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            Camera3D::default(),
        )).id();
        state.select_entity(Some(entity_a), &app);
        {
            let tab = state.inspector_pro.secondary_mut("inspector#2");
            tab.locked = true;
            tab.locked_entities = vec![entity_b];
        }

        // Cold build for both tabs.
        let mut t1 = UiTree::new_reusing_layout();
        let r1 = crate::inspector_panel::build_inspector_for_tab(&mut t1, &app, &state, "inspector", 320.0, 720.0);
        t1.set_root(r1);
        t1.compute_layout(320.0, 720.0);
        seal_built_tick(&mut app, "inspector");

        let mut t2 = UiTree::new_reusing_layout();
        let r2 = crate::inspector_panel::build_inspector_for_tab(&mut t2, &app, &state, "inspector#2", 320.0, 720.0);
        t2.set_root(r2);
        t2.compute_layout(320.0, 720.0);
        seal_built_tick(&mut app, "inspector#2");
        assert_eq!(cache_stats(), (0, 2));

        // Second frame: BOTH tabs must hit cache cleanly.
        let mut t1b = UiTree::new_reusing_layout();
        let r1b = crate::inspector_panel::build_inspector_for_tab(&mut t1b, &app, &state, "inspector", 320.0, 720.0);
        t1b.set_root(r1b);
        let mut t2b = UiTree::new_reusing_layout();
        let r2b = crate::inspector_panel::build_inspector_for_tab(&mut t2b, &app, &state, "inspector#2", 320.0, 720.0);
        t2b.set_root(r2b);
        assert_eq!(cache_stats(), (2, 2), "both visible Inspector tabs must hit cache");
    }
}

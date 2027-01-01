//! Tick-epoch dirty tracking for `CanvasFrame::rebuild` and shared `ComponentStamp` helpers.

use crate::canvas::{CanvasHierarchy, CanvasRoot, CanvasView};
use crate::canvas_font::CanvasFontAssets;
use crate::canvas_inline_sprites::CanvasInlineSpriteAssets;
use crate::canvas_input_field::CanvasInputFields;
use crate::canvas_localization::ResolvedCanvasTexts;
use crate::canvas_mask::CanvasMaskAssets;
#[cfg(feature = "ron-format")]
use crate::canvas_raw_image::CanvasRawImageAssets;
use crate::canvas_script_layout::CanvasLayoutMeasure;
use crate::canvas_sprite_swap::CanvasSpriteSwapAssets;
use bevy_ecs::archetype::ArchetypeGeneration;
use bevy_ecs::change_detection::{MAX_CHANGE_AGE, Tick};
use bevy_ecs::component::{ComponentId, StorageType};
use bevy_ecs::prelude::*;
use bevy_ecs::storage::TableId;
use me_ecs::transform::RuntimeDisplayTransforms;
use me_ecs::{LocalTransform, SceneActive, WorldTransform};
use me_render::{Camera3D, CameraTargetTexture, QuadVisualOverrides2D, RenderTextureFrameState};
use me_scene::{
    AspectRatioFitter, CanvasGroup, CanvasRendererSettings, CanvasScaler, ContentSizeFitter,
    LocalizedTextBinding, RectMask2D, RectTransform, RuntimeCanvasCameraBinding, SceneLayer,
    SceneName, ScrollRect, UiCanvas, UiDropdown, UiImage, UiInputField, UiLayoutElement,
    UiLayoutGroup, UiMask, UiOutline, UiProgressBar, UiRawImage, UiSafeArea, UiScrollbar, UiShadow,
    UiSlider, UiText, UiTextLinks, UiTextOverflow, UiToggle, UiToggleGroup, UiVirtualList,
    VirtualListRowInstance,
};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// Runtime layout performance counters exposed to overlays and benchmarks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanvasPerfMetrics {
    pub rebuild_count: u64,
    pub cache_hit_count: u64,
    pub last_layout_us: u32,
    pub node_count: u32,
    pub root_count: u32,
}

/// O(archetypes) check for whether any live entity currently owns component `T`.
#[inline]
pub(crate) fn has_component_entities<T: Component>(world: &World) -> bool {
    let Some(id) = world.component_id::<T>() else { return false; };
    world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id))
}

/// Cached storage metadata for a single ECS component, enabling O(tables) dirty checks.
pub(crate) struct ComponentStamp {
    pub id: ComponentId,
    pub count: usize,
    tables: Vec<TableId>,
    is_sparse: bool,
    check_added_only: bool,
}

impl ComponentStamp {
    pub(crate) fn capture(world: &World, id: ComponentId, check_added_only: bool) -> Self {
        let mut tables = Vec::new();
        let mut seen = HashSet::new();
        let (mut count, mut is_sparse) = (0usize, false);
        for arch in world.archetypes().iter().filter(|a| a.contains(id)) {
            count += arch.entities().len();
            match arch.get_storage_type(id) {
                Some(StorageType::SparseSet) => is_sparse = true,
                Some(StorageType::Table) | None if seen.insert(arch.table_id().as_usize()) => tables.push(arch.table_id()),
                _ => {}
            }
        }
        Self { id, count, tables, is_sparse, check_added_only }
    }

    pub(crate) fn is_clean(&self, world: &World, built_tick: Tick, this_tick: Tick) -> bool {
        if self.is_sparse {
            let Some(set) = world.storages().sparse_sets.get(self.id) else { return self.count == 0; };
            if set.len() != self.count { return false; }
            for arch in world.archetypes().iter().filter(|a| a.contains(self.id)) {
                for row in arch.entities() {
                    let Some(ticks) = set.get_ticks(row.id()) else { return false; };
                    let dirty = if self.check_added_only { ticks.is_added(built_tick, this_tick) } else { ticks.is_changed(built_tick, this_tick) };
                    if dirty { return false; }
                }
            }
            return true;
        }
        let mut total = 0usize;
        let storage_tables = &world.storages().tables;
        for &table_id in &self.tables {
            let Some(table) = storage_tables.get(table_id) else { return false; };
            let len = table.entity_count() as usize;
            total += len;
            if len == 0 { continue; }
            let slice = if self.check_added_only { table.get_added_ticks_slice_for(self.id) } else { table.get_changed_ticks_slice_for(self.id) };
            let Some(ticks) = slice else { return false; };
            for cell in ticks {
                // SAFETY: Shared `&World` reference; no mutable access exists.
                if (unsafe { *cell.get() }).is_newer_than(built_tick, this_tick) { return false; }
            }
        }
        total == self.count
    }
}

type ComponentIdProbe = fn(&World) -> Option<ComponentId>;

const UI_COMPONENT_PROBES: &[ComponentIdProbe] = &[
    |w| w.component_id::<UiCanvas>(), |w| w.component_id::<CanvasScaler>(), |w| w.component_id::<CanvasGroup>(),
    |w| w.component_id::<RectTransform>(), |w| w.component_id::<UiImage>(), |w| w.component_id::<UiRawImage>(),
    |w| w.component_id::<UiText>(), |w| w.component_id::<UiTextOverflow>(), |w| w.component_id::<UiTextLinks>(),
    |w| w.component_id::<UiLayoutGroup>(), |w| w.component_id::<UiLayoutElement>(), |w| w.component_id::<ContentSizeFitter>(),
    |w| w.component_id::<AspectRatioFitter>(), |w| w.component_id::<ScrollRect>(), |w| w.component_id::<UiScrollbar>(),
    |w| w.component_id::<UiSlider>(), |w| w.component_id::<UiToggle>(), |w| w.component_id::<UiToggleGroup>(),
    |w| w.component_id::<UiInputField>(), |w| w.component_id::<UiDropdown>(), |w| w.component_id::<UiSafeArea>(),
    |w| w.component_id::<UiVirtualList>(), |w| w.component_id::<UiProgressBar>(), |w| w.component_id::<RectMask2D>(),
    |w| w.component_id::<UiMask>(), |w| w.component_id::<UiShadow>(), |w| w.component_id::<UiOutline>(),
    |w| w.component_id::<CanvasRendererSettings>(), |w| w.component_id::<VirtualListRowInstance>(),
    |w| w.component_id::<LocalizedTextBinding>(), |w| w.component_id::<crate::canvas_virtual_list::VirtualRowInteractable>(),
    |w| w.component_id::<me_scene::UiButton>(),
];

const SHARED_COMPONENT_PROBES: [ComponentIdProbe; 7] = [
    |w| w.component_id::<LocalTransform>(), |w| w.component_id::<WorldTransform>(), |w| w.component_id::<SceneName>(),
    |w| w.component_id::<SceneActive>(), |w| w.component_id::<SceneLayer>(), |w| w.component_id::<Camera3D>(),
    |w| w.component_id::<CameraTargetTexture>(),
];

#[derive(Clone, Copy)]
struct ResourceStamp { id: Option<ComponentId>, present: bool }

impl ResourceStamp {
    fn capture<R: Resource>(world: &World) -> Self {
        Self { id: world.component_id::<R>(), present: world.contains_resource::<R>() }
    }
    fn is_clean<R: Resource>(self, world: &World, built_tick: Tick, this_tick: Tick) -> bool {
        let now_present = world.contains_resource::<R>();
        if now_present != self.present || world.component_id::<R>() != self.id { return false; }
        !now_present || world.get_resource_change_ticks::<R>().is_some_and(|t| !t.is_changed(built_tick, this_tick))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RebuildKey {
    pub view: CanvasView,
    pub hierarchy_epoch: u64,
    pub screen_plan_id: u64,
    pub fonts_identity: (u64, usize),
    pub scene_ghost_layout: bool,
    pub scrollbar_visual_subpass: bool,
    pub inputs_fingerprint: u64,
    pub virtual_contents_fingerprint: u64,
    pub fitted_scrolls_rev: u64,
    pub localization_rev: u64,
}

impl RebuildKey {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_frame(
        world: &World,
        view: CanvasView,
        hierarchy_epoch: u64,
        screen: Option<&std::sync::Arc<crate::canvas_screen::CanvasScreenPlan>>,
        fonts_identity: (u64, usize),
        scene_ghost_layout: bool,
        scrollbar_visual_subpass: bool,
        inputs: Option<&CanvasInputFields>,
        virtual_contents: &HashMap<Entity, (Entity, f32)>,
        fitted_scrolls_rev: u64,
    ) -> Self {
        Self {
            view,
            hierarchy_epoch,
            screen_plan_id: screen.map_or(0, |s| s.plan_id()),
            fonts_identity,
            scene_ghost_layout,
            scrollbar_visual_subpass,
            inputs_fingerprint: inputs.map_or(0, CanvasInputFields::layout_fingerprint),
            virtual_contents_fingerprint: fingerprint_virtual_contents(virtual_contents),
            fitted_scrolls_rev,
            localization_rev: world.get_resource::<ResolvedCanvasTexts>().map_or(0, ResolvedCanvasTexts::locale_publications),
        }
    }
}

pub(crate) fn fingerprint_virtual_contents(virtual_contents: &HashMap<Entity, (Entity, f32)>) -> u64 {
    if virtual_contents.is_empty() { return 0; }
    let mut entries: Vec<_> = virtual_contents.iter()
        .map(|(&content, &(owner, height))| (content.to_bits(), owner.to_bits(), height.to_bits()))
        .collect();
    entries.sort_unstable();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    entries.hash(&mut hasher);
    hasher.finish()
}

/// Snapshot of every ECS/frame input affecting `CanvasFrame::rebuild`.
pub(crate) struct CanvasDirtyGuard {
    key: RebuildKey,
    built_tick: Tick,
    archetype_gen: ArchetypeGeneration,
    ui_ids: Vec<Option<ComponentId>>,
    ui_stamps: Vec<ComponentStamp>,
    shared_ids: [Option<ComponentId>; 7],
    shared_entities: Vec<(Entity, u8)>,
    runtime_display_stamp: Option<ResourceStamp>,
    resolved_texts_stamp: ResourceStamp,
    layout_measure_stamp: ResourceStamp,
    mask_assets_stamp: ResourceStamp,
    inline_sprites_stamp: ResourceStamp,
    font_assets_stamp: ResourceStamp,
    visual_overrides_stamp: ResourceStamp,
    sprite_swap_stamp: ResourceStamp,
    render_texture_stamp: ResourceStamp,
    #[cfg(feature = "ron-format")]
    raw_image_assets_stamp: ResourceStamp,
}

impl CanvasDirtyGuard {
    pub(crate) fn capture(world: &mut World, key: RebuildKey, hierarchy: &CanvasHierarchy, roots: &[CanvasRoot]) -> Self {
        let mut ui_ids = Vec::with_capacity(UI_COMPONENT_PROBES.len());
        let mut ui_stamps = Vec::with_capacity(UI_COMPONENT_PROBES.len());
        for probe in UI_COMPONENT_PROBES {
            let id = probe(world);
            ui_ids.push(id);
            if let Some(id) = id { ui_stamps.push(ComponentStamp::capture(world, id, false)); }
        }
        let shared_ids: [Option<ComponentId>; 7] = std::array::from_fn(|i| SHARED_COMPONENT_PROBES[i](world));
        let mut tracked_set = HashSet::new();
        let mut tracked = Vec::with_capacity(hierarchy.canvas_subtree_preorder.len() + roots.len() + 2);
        for &e in &hierarchy.canvas_subtree_preorder { if tracked_set.insert(e) { tracked.push(e); } }
        for root in roots {
            if let crate::CanvasOwner::Camera(cam) = root.owner && tracked_set.insert(cam) { tracked.push(cam); }
        }
        if let Some(cam) = key.view.presented_camera && tracked_set.insert(cam) { tracked.push(cam); }
        for &canvas in &hierarchy.canvases {
            if let Some(c) = world.get::<UiCanvas>(canvas)
                && let RuntimeCanvasCameraBinding::Entity { entity, .. } = c.camera_binding
                && tracked_set.insert(entity)
            {
                tracked.push(entity);
            }
        }
        let mut shared_entities = Vec::with_capacity(tracked.len());
        for entity in tracked {
            let Ok(entity_ref) = world.get_entity(entity) else { continue; };
            let mut mask = 0u8;
            for (bit, id) in shared_ids.into_iter().enumerate() {
                if let Some(id) = id && entity_ref.contains_id(id) { mask |= 1u8 << bit; }
            }
            shared_entities.push((entity, mask));
        }
        let runtime_display_stamp = key.view.uses_runtime_display.then(|| ResourceStamp::capture::<RuntimeDisplayTransforms>(world));
        let resolved_texts_stamp = ResourceStamp::capture::<ResolvedCanvasTexts>(world);
        let layout_measure_stamp = ResourceStamp::capture::<CanvasLayoutMeasure>(world);
        let mask_assets_stamp = ResourceStamp::capture::<CanvasMaskAssets>(world);
        let inline_sprites_stamp = ResourceStamp::capture::<CanvasInlineSpriteAssets>(world);
        let font_assets_stamp = ResourceStamp::capture::<CanvasFontAssets>(world);
        let visual_overrides_stamp = ResourceStamp::capture::<QuadVisualOverrides2D>(world);
        let sprite_swap_stamp = ResourceStamp::capture::<CanvasSpriteSwapAssets>(world);
        let render_texture_stamp = ResourceStamp::capture::<RenderTextureFrameState>(world);
        #[cfg(feature = "ron-format")]
        let raw_image_assets_stamp = ResourceStamp::capture::<CanvasRawImageAssets>(world);
        let archetype_gen = world.archetypes().generation();
        // Bump tick strictly after rebuild writes (e.g. scrollbar size sync) so the next edit stamps newer.
        let built_tick = world.increment_change_tick();
        Self {
            key, built_tick, archetype_gen, ui_ids, ui_stamps, shared_ids, shared_entities,
            runtime_display_stamp, resolved_texts_stamp, layout_measure_stamp,
            mask_assets_stamp, inline_sprites_stamp, font_assets_stamp,
            visual_overrides_stamp, sprite_swap_stamp, render_texture_stamp,
            #[cfg(feature = "ron-format")]
            raw_image_assets_stamp,
        }
    }

    pub(crate) fn is_clean(&self, world: &World, key: RebuildKey) -> bool {
        let k = &self.key;
        if k.view != key.view || k.hierarchy_epoch != key.hierarchy_epoch || k.screen_plan_id != key.screen_plan_id
            || k.fonts_identity != key.fonts_identity || k.scene_ghost_layout != key.scene_ghost_layout
            || k.scrollbar_visual_subpass != key.scrollbar_visual_subpass
            || k.inputs_fingerprint != key.inputs_fingerprint
            || k.virtual_contents_fingerprint != key.virtual_contents_fingerprint
            || k.fitted_scrolls_rev != key.fitted_scrolls_rev || k.localization_rev != key.localization_rev
            || world.archetypes().generation() != self.archetype_gen
        {
            return false;
        }
        let this_tick = world.read_change_tick();
        if this_tick.get().wrapping_sub(self.built_tick.get()) >= MAX_CHANGE_AGE { return false; }
        if self.runtime_display_stamp.is_some_and(|s| !s.is_clean::<RuntimeDisplayTransforms>(world, self.built_tick, this_tick))
            || !self.resolved_texts_stamp.is_clean::<ResolvedCanvasTexts>(world, self.built_tick, this_tick)
            || !self.layout_measure_stamp.is_clean::<CanvasLayoutMeasure>(world, self.built_tick, this_tick)
            || !self.mask_assets_stamp.is_clean::<CanvasMaskAssets>(world, self.built_tick, this_tick)
            || !self.inline_sprites_stamp.is_clean::<CanvasInlineSpriteAssets>(world, self.built_tick, this_tick)
            || !self.font_assets_stamp.is_clean::<CanvasFontAssets>(world, self.built_tick, this_tick)
            || !self.visual_overrides_stamp.is_clean::<QuadVisualOverrides2D>(world, self.built_tick, this_tick)
            || !self.sprite_swap_stamp.is_clean::<CanvasSpriteSwapAssets>(world, self.built_tick, this_tick)
            || !self.render_texture_stamp.is_clean::<RenderTextureFrameState>(world, self.built_tick, this_tick)
        {
            return false;
        }
        #[cfg(feature = "ron-format")]
        if !self.raw_image_assets_stamp.is_clean::<CanvasRawImageAssets>(world, self.built_tick, this_tick) {
            return false;
        }
        if UI_COMPONENT_PROBES.iter().zip(&self.ui_ids).any(|(p, &c)| p(world) != c)
            || self.ui_stamps.iter().any(|s| !s.is_clean(world, self.built_tick, this_tick))
            || SHARED_COMPONENT_PROBES.iter().zip(&self.shared_ids).any(|(p, &c)| p(world) != c)
        {
            return false;
        }
        for &(entity, expected_mask) in &self.shared_entities {
            let Ok(entity_ref) = world.get_entity(entity) else { return false; };
            for (bit, id) in self.shared_ids.into_iter().enumerate() {
                let Some(id) = id else { continue; };
                let ticks = entity_ref.get_change_ticks_by_id(id);
                if ticks.is_some() != ((expected_mask & (1u8 << bit)) != 0)
                    || ticks.is_some_and(|t| t.is_changed(self.built_tick, this_tick))
                {
                    return false;
                }
            }
        }
        true
    }
}

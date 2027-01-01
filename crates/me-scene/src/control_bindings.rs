use crate::{CanvasGroup, HierarchyOrder, RectTransform, RuntimeCanvasEntityBinding, SceneActive, SceneName, ScrollMovementType, ScrollRect, ScrollbarAxis, UiButton, UiCanvas, UiDropdown, UiImage, UiInputField, UiNavigation, UiProgressBar, UiScrollbar, UiSlider, UiText, UiToggle, UiToggleGroup, DragSourceBindingData, DropZoneBindingData, UiDragSource, UiDropZone};
use bevy_ecs::prelude::*;
use crate::{TransientSceneEntity, UiVirtualList};
use me_ecs::ParentEntity;

/// Find the first live named group. Groups without an assigned hierarchy order follow ordered groups.
pub fn resolve_canvas_group_target(world: &World, target_name: &str) -> Option<Entity> {
    if target_name.is_empty() { return None; }
    world.try_query_filtered::<(Entity, &SceneName), With<CanvasGroup>>()?
        .iter(world)
        .filter(|(_, name)| name.0 == target_name)
        .map(|(entity, _)| entity)
        .min_by_key(|&entity| (world.get::<HierarchyOrder>(entity).map_or(u32::MAX, |order| order.0), entity.to_bits()))
}

/// Apply the supplied author values and return whether the group changed.
pub fn apply_canvas_group_overrides(world: &mut World, target_name: &str, alpha: Option<f32>, interactable: Option<bool>, blocks_raycasts: Option<bool>, ignore_parent_groups: Option<bool>) -> bool {
    let Some(entity) = resolve_canvas_group_target(world, target_name) else { return false };
    let Some(mut group) = world.get_mut::<CanvasGroup>(entity) else { return false };
    let updated = CanvasGroup {
        alpha: alpha.unwrap_or(group.alpha),
        interactable: interactable.unwrap_or(group.interactable),
        blocks_raycasts: blocks_raycasts.unwrap_or(group.blocks_raycasts),
        ignore_parent_groups: ignore_parent_groups.unwrap_or(group.ignore_parent_groups),
    }.normalized();
    if *group == updated && group.alpha.to_bits() == updated.alpha.to_bits() { return false; }
    *group = updated;
    true
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasBindingSlot {
    ScrollViewport,
    ScrollContent,
    InputText,
    InputPlaceholder,
    FirstSelected,
    SelectOnUp,
    SelectOnDown,
    SelectOnLeft,
    SelectOnRight,
    SliderFill,
    SliderHandle,
    SliderTargetGraphic,
    ProgressBarFillRect,
    ProgressBarLabelText,
    ScrollbarHandle,
    ScrollbarScrollRect,
    VirtualListScrollRect,
    VirtualListRowTemplate,
    ToggleGroup,
    ToggleGraphic,
    ToggleTargetGraphic,
    DropdownCaptionText,
    DropdownCaptionImage,
    DropdownTargetGraphic,
    DragSourcePreviewEntity,
    DragSourceEventTarget,
    DropZoneTargetGraphic,
    DropZoneEventTarget,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasBindingError {
    ComponentMissing,
    Unassigned,
    Missing(u64),
    InvalidTarget,
    CanvasMissing,
    DifferentCanvas,
    InactiveHierarchy(Entity),
    RectTransformMissing,
    ImageMissing,
    ScrollbarHandleNotDescendant,
    ScrollRectDisabled,
    ScrollRectAxisDisabled(ScrollbarAxis),
    ScrollRectUnrestricted,
    ScrollRectViewportInvalid,
    ScrollRectContentInvalid,
    ScrollbarInsideContent,
    TransientTarget,
    VirtualListSelfContainment,
    VirtualListTemplateTooLarge,
    VirtualListTemplateContainsList,
    VirtualListTemplateContainsCanvas,
    ContentLayoutConflict,
    NestingConflict,
}

/// A scrollbar's compatible ScrollRect and the entities that supply its layout.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScrollbarScrollTarget {
    pub scroll_rect: Entity,
    pub viewport: Entity,
    pub content: Entity,
}

/// Resolve an authored ScrollRect binding. Only an explicitly unassigned slot returns independent mode.
/// Resolve the handle separately with `CanvasBindingSlot::ScrollbarHandle`.
pub fn resolve_scrollbar_scroll_rect(world: &World, owner: Entity) -> Result<Option<ScrollbarScrollTarget>, CanvasBindingError> {
    match CanvasBindingSlot::ScrollbarScrollRect.resolve_binding(world, owner) {
        Ok(target) => validate_scrollbar_scroll_rect(world, owner, target).map(Some),
        Err(CanvasBindingError::Unassigned) => Ok(None),
        Err(error) => Err(error),
    }
}

impl CanvasBindingSlot {
    pub const ALL: [Self; 28] = [Self::ScrollViewport, Self::ScrollContent, Self::InputText, Self::InputPlaceholder,
        Self::FirstSelected, Self::SelectOnUp, Self::SelectOnDown, Self::SelectOnLeft, Self::SelectOnRight,
        Self::SliderFill, Self::SliderHandle, Self::SliderTargetGraphic,
        Self::ProgressBarFillRect, Self::ProgressBarLabelText,
        Self::ScrollbarHandle, Self::ScrollbarScrollRect, Self::VirtualListScrollRect, Self::VirtualListRowTemplate,
        Self::ToggleGroup, Self::ToggleGraphic, Self::ToggleTargetGraphic,
        Self::DropdownCaptionText, Self::DropdownCaptionImage, Self::DropdownTargetGraphic,
        Self::DragSourcePreviewEntity, Self::DragSourceEventTarget, Self::DropZoneTargetGraphic, Self::DropZoneEventTarget,
    ];

    pub fn binding(self, world: &World, owner: Entity) -> Option<RuntimeCanvasEntityBinding> {
        match self {
            Self::VirtualListScrollRect => Some(world.get::<UiVirtualList>(owner)?.scroll_rect),
            Self::VirtualListRowTemplate => Some(world.get::<UiVirtualList>(owner)?.row_template),
            Self::ScrollViewport => Some(world.get::<ScrollRect>(owner)?.viewport),
            Self::ScrollContent => Some(world.get::<ScrollRect>(owner)?.content),
            Self::InputText => Some(world.get::<UiInputField>(owner)?.text_entity),
            Self::InputPlaceholder => Some(world.get::<UiInputField>(owner)?.placeholder_entity),
            Self::FirstSelected => Some(world.get::<UiCanvas>(owner)?.first_selected),
            Self::SelectOnUp => Some(world.get::<UiNavigation>(owner)?.select_on_up),
            Self::SelectOnDown => Some(world.get::<UiNavigation>(owner)?.select_on_down),
            Self::SelectOnLeft => Some(world.get::<UiNavigation>(owner)?.select_on_left),
            Self::SelectOnRight => Some(world.get::<UiNavigation>(owner)?.select_on_right),
            Self::SliderFill => Some(world.get::<UiSlider>(owner)?.fill_rect),
            Self::SliderHandle => Some(world.get::<UiSlider>(owner)?.handle_rect),
            Self::SliderTargetGraphic => Some(world.get::<UiSlider>(owner)?.target_graphic),
            Self::ProgressBarFillRect => Some(world.get::<UiProgressBar>(owner)?.fill_rect),
            Self::ProgressBarLabelText => Some(world.get::<UiProgressBar>(owner)?.label_text),
            Self::ScrollbarHandle => Some(world.get::<UiScrollbar>(owner)?.handle_rect),
            Self::ScrollbarScrollRect => Some(world.get::<UiScrollbar>(owner)?.scroll_rect),
            Self::ToggleGroup => Some(world.get::<UiToggle>(owner)?.group),
            Self::ToggleGraphic => Some(world.get::<UiToggle>(owner)?.graphic),
            Self::ToggleTargetGraphic => Some(world.get::<UiToggle>(owner)?.target_graphic),
            Self::DropdownCaptionText => Some(world.get::<UiDropdown>(owner)?.caption_text),
            Self::DropdownCaptionImage => Some(world.get::<UiDropdown>(owner)?.caption_image),
            Self::DropdownTargetGraphic => Some(world.get::<UiDropdown>(owner)?.target_graphic),
            Self::DragSourcePreviewEntity => Some(world.get::<UiDragSource>(owner)?.preview_entity),
            Self::DragSourceEventTarget => world.get::<UiDragSource>(owner)?.on_drag_event.target().copied(),
            Self::DropZoneTargetGraphic => Some(world.get::<UiDropZone>(owner)?.target_graphic),
            Self::DropZoneEventTarget => world.get::<UiDropZone>(owner)?.on_drop_event.target().copied(),
        }
    }

    /// Resolve a live binding and check the current Canvas topology. An empty Viewport uses the host.
    pub fn resolve(self, world: &World, owner: Entity) -> Result<Entity, CanvasBindingError> {
        let target = self.resolve_binding(world, owner)?;
        self.validate_target(world, owner, target)?;
        Ok(target)
    }

    pub(crate) fn resolve_binding(self, world: &World, owner: Entity) -> Result<Entity, CanvasBindingError> {
        let binding = self.binding(world, owner).ok_or(CanvasBindingError::ComponentMissing)?;
        match binding {
            RuntimeCanvasEntityBinding::Unassigned if self == Self::ScrollViewport
                || self == Self::VirtualListScrollRect && world.get::<ScrollRect>(owner).is_some() => Ok(owner),
            RuntimeCanvasEntityBinding::Unassigned => Err(CanvasBindingError::Unassigned),
            RuntimeCanvasEntityBinding::Missing(id) => Err(CanvasBindingError::Missing(id)),
            RuntimeCanvasEntityBinding::Entity { entity, .. } if world.get_entity(entity).is_ok() => Ok(entity),
            RuntimeCanvasEntityBinding::Entity { stable_id, .. } => Err(CanvasBindingError::Missing(stable_id)),
        }
    }

    /// Use for an Inspector pick or drop. Invalid saved bindings remain available for repair.
    pub fn validate_target(self, world: &World, owner: Entity, target: Entity) -> Result<(), CanvasBindingError> {
        let check = |valid| if valid { Ok(()) } else { Err(CanvasBindingError::InvalidTarget) };
        match self {
            Self::VirtualListScrollRect => return crate::virtual_list_topology::validate_scroll(world, owner, target).map(|_| ()),
            Self::VirtualListRowTemplate => return crate::virtual_list_topology::validate_template(world, owner, target),
            Self::ScrollbarHandle => return validate_scrollbar_handle(world, owner, target),
            Self::ScrollbarScrollRect => return validate_scrollbar_scroll_rect(world, owner, target).map(|_| ()),
            Self::DropZoneTargetGraphic => return check(world.get::<UiImage>(target).is_some()),
            Self::DragSourceEventTarget => return check(world.get::<UiDragSource>(owner).is_some_and(|source| match source.on_drag_event {
                DragSourceBindingData::SetText { .. } => world.get::<UiText>(target).is_some(),
                DragSourceBindingData::SetCanvasGroupAlpha { .. } => world.get::<CanvasGroup>(target).is_some(),
                DragSourceBindingData::SetEntityActive { .. } | DragSourceBindingData::ScriptCallback { .. } => world.get_entity(target).is_ok(),
                DragSourceBindingData::None => false,
            })),
            Self::DropZoneEventTarget => return check(world.get::<UiDropZone>(owner).is_some_and(|zone| match zone.on_drop_event {
                DropZoneBindingData::SyncPayloadText { .. } => world.get::<UiText>(target).is_some(),
                DropZoneBindingData::ReparentSourceToZone { .. } | DropZoneBindingData::SetEntityActive { .. } | DropZoneBindingData::ScriptCallback { .. } => world.get_entity(target).is_ok(),
                DropZoneBindingData::None | DropZoneBindingData::SwapOrCopySprite { .. } => false,
            })),
            _ => {}
        }
        let canvas = canvas_root(world, owner).ok_or(CanvasBindingError::InvalidTarget)?;
        let target_canvas = canvas_root(world, target);
        let same_canvas = target_canvas == Some(canvas);
        let selectable = || world.get::<UiButton>(target).is_some() || world.get::<UiInputField>(target).is_some()
            || world.get::<UiSlider>(target).is_some() || world.get::<UiToggle>(target).is_some() || world.get::<UiDropdown>(target).is_some()
            || world.get::<UiScrollbar>(target).is_some();
        let descendant = || same_canvas && target != owner && in_subtree(world, target, owner);
        let valid = match self {
            Self::ScrollViewport if same_canvas => {
                let content = world.get::<ScrollRect>(owner).and_then(|scroll| scroll.content.target());
                world.get::<RectTransform>(target).is_some() && in_subtree(world, target, owner)
                    && (target == owner || !content.is_some_and(|content| content != target && in_subtree(world, target, content)))
            }
            Self::ScrollContent if same_canvas => {
                let viewport = Self::ScrollViewport.resolve(world, owner)?;
                target != viewport && world.get::<RectTransform>(target).is_some() && in_subtree(world, target, viewport)
            }
            Self::InputText | Self::InputPlaceholder => same_canvas && world.get::<UiText>(target).is_some() && in_subtree(world, target, owner),
            Self::FirstSelected => target != owner && same_canvas && selectable(),
            Self::SelectOnUp | Self::SelectOnDown | Self::SelectOnLeft | Self::SelectOnRight => target != owner && target_canvas.is_some() && selectable(),
            Self::SliderFill | Self::SliderHandle | Self::ProgressBarFillRect | Self::ToggleGraphic => descendant() && world.get::<RectTransform>(target).is_some(),
            Self::SliderTargetGraphic | Self::ToggleTargetGraphic | Self::DropdownCaptionImage => descendant() && world.get::<UiImage>(target).is_some(),
            Self::DropdownCaptionText | Self::ProgressBarLabelText => descendant() && world.get::<UiText>(target).is_some(),
            Self::DropdownTargetGraphic => (descendant() || target == owner) && world.get::<UiImage>(target).is_some(),
            Self::ToggleGroup => same_canvas && world.get::<UiToggleGroup>(target).is_some(),
            Self::DragSourcePreviewEntity => same_canvas && (world.get::<UiImage>(target).is_some() || world.get::<UiText>(target).is_some()),
            _ => false,
        };
        check(valid)
    }

    pub(crate) fn set(self, world: &mut World, owner: Entity, binding: RuntimeCanvasEntityBinding) {
        match self {
            Self::ScrollViewport | Self::ScrollContent => {
                if let Some(mut scroll) = world.get_mut::<ScrollRect>(owner) {
                    if self == Self::ScrollViewport { scroll.viewport = binding; } else { scroll.content = binding; }
                }
            }
            Self::InputText | Self::InputPlaceholder => {
                if let Some(mut input) = world.get_mut::<UiInputField>(owner) {
                    if self == Self::InputText { input.text_entity = binding; } else { input.placeholder_entity = binding; }
                }
            }
            Self::FirstSelected => {
                if let Some(mut canvas) = world.get_mut::<UiCanvas>(owner) { canvas.first_selected = binding; }
            }
            Self::DropdownCaptionText => { if let Some(mut component) = world.get_mut::<UiDropdown>(owner) { component.caption_text = binding; } }
            Self::DropdownCaptionImage => { if let Some(mut component) = world.get_mut::<UiDropdown>(owner) { component.caption_image = binding; } }
            Self::DragSourcePreviewEntity => { if let Some(mut source) = world.get_mut::<UiDragSource>(owner) { source.preview_entity = binding; } }
            Self::DragSourceEventTarget => {
                if let Some(mut source) = world.get_mut::<UiDragSource>(owner)
                    && let Some(target) = source.on_drag_event.target_mut() { *target = binding; }
            }
            Self::DropZoneTargetGraphic => { if let Some(mut zone) = world.get_mut::<UiDropZone>(owner) { zone.target_graphic = binding; } }
            Self::DropZoneEventTarget => {
                if let Some(mut zone) = world.get_mut::<UiDropZone>(owner)
                    && let Some(target) = zone.on_drop_event.target_mut() { *target = binding; }
            }
            Self::DropdownTargetGraphic => { if let Some(mut component) = world.get_mut::<UiDropdown>(owner) { component.target_graphic = binding; } }
            Self::ToggleGroup => { if let Some(mut component) = world.get_mut::<UiToggle>(owner) { component.group = binding; } }
            Self::ToggleGraphic => { if let Some(mut component) = world.get_mut::<UiToggle>(owner) { component.graphic = binding; } }
            Self::ToggleTargetGraphic => { if let Some(mut component) = world.get_mut::<UiToggle>(owner) { component.target_graphic = binding; } }
            Self::SliderFill => { if let Some(mut component) = world.get_mut::<UiSlider>(owner) { component.fill_rect = binding; } }
            Self::SliderHandle => { if let Some(mut component) = world.get_mut::<UiSlider>(owner) { component.handle_rect = binding; } }
            Self::SliderTargetGraphic => { if let Some(mut component) = world.get_mut::<UiSlider>(owner) { component.target_graphic = binding; } }
            Self::ProgressBarFillRect => { if let Some(mut component) = world.get_mut::<UiProgressBar>(owner) { component.fill_rect = binding; } }
            Self::ProgressBarLabelText => { if let Some(mut component) = world.get_mut::<UiProgressBar>(owner) { component.label_text = binding; } }
            Self::ScrollbarHandle => { if let Some(mut component) = world.get_mut::<UiScrollbar>(owner) { component.handle_rect = binding; } }
            Self::VirtualListScrollRect => { if let Some(mut component) = world.get_mut::<UiVirtualList>(owner) { component.scroll_rect = binding; } }
            Self::VirtualListRowTemplate => { if let Some(mut component) = world.get_mut::<UiVirtualList>(owner) { component.row_template = binding; } }
            Self::ScrollbarScrollRect => { if let Some(mut component) = world.get_mut::<UiScrollbar>(owner) { component.scroll_rect = binding; } }
            Self::SelectOnUp | Self::SelectOnDown | Self::SelectOnLeft | Self::SelectOnRight => {
                if let Some(mut navigation) = world.get_mut::<UiNavigation>(owner) { *self.navigation_binding(&mut navigation) = binding; }
            }
        }
    }

    fn navigation_binding(self, navigation: &mut UiNavigation) -> &mut RuntimeCanvasEntityBinding {
        match self {
            Self::SelectOnUp => &mut navigation.select_on_up,
            Self::SelectOnDown => &mut navigation.select_on_down,
            Self::SelectOnLeft => &mut navigation.select_on_left,
            Self::SelectOnRight => &mut navigation.select_on_right,
            _ => unreachable!("not a navigation direction"),
        }
    }

    pub(crate) fn matching(self, world: &mut World, target: Entity) -> Vec<(Entity, u64)> {
        match self {
            Self::VirtualListScrollRect | Self::VirtualListRowTemplate => world.query_filtered::<Entity, (With<UiVirtualList>, Without<TransientSceneEntity>)>().iter(world)
                .filter_map(|owner| matching(owner, self.binding(world, owner)?, target)).collect(),
            Self::ScrollViewport | Self::ScrollContent => {
                world.query_filtered::<(Entity, &ScrollRect), Without<TransientSceneEntity>>().iter(world).filter_map(|(owner, scroll)| {
                    matching(owner, if self == Self::ScrollViewport { scroll.viewport } else { scroll.content }, target)
                }).collect()
            }
            Self::InputText | Self::InputPlaceholder => {
                world.query_filtered::<(Entity, &UiInputField), Without<TransientSceneEntity>>().iter(world).filter_map(|(owner, input)| {
                    matching(owner, if self == Self::InputText { input.text_entity } else { input.placeholder_entity }, target)
                }).collect()
            }
            Self::FirstSelected => world.query_filtered::<(Entity, &UiCanvas), Without<TransientSceneEntity>>().iter(world)
                .filter_map(|(owner, canvas)| matching(owner, canvas.first_selected, target)).collect(),
            Self::DragSourcePreviewEntity | Self::DragSourceEventTarget => world.query_filtered::<Entity, (With<UiDragSource>, Without<TransientSceneEntity>)>().iter(world)
                .filter_map(|owner| matching(owner, self.binding(world, owner)?, target)).collect(),
            Self::DropZoneTargetGraphic | Self::DropZoneEventTarget => world.query_filtered::<Entity, (With<UiDropZone>, Without<TransientSceneEntity>)>().iter(world)
                .filter_map(|owner| matching(owner, self.binding(world, owner)?, target)).collect(),
            Self::DropdownCaptionText | Self::DropdownCaptionImage | Self::DropdownTargetGraphic => world.query_filtered::<Entity, (With<UiDropdown>, Without<TransientSceneEntity>)>().iter(world)
                .filter_map(|owner| matching(owner, self.binding(world, owner)?, target)).collect(),
            Self::ToggleGroup | Self::ToggleGraphic | Self::ToggleTargetGraphic => world.query_filtered::<Entity, (With<UiToggle>, Without<TransientSceneEntity>)>().iter(world)
                .filter_map(|owner| matching(owner, self.binding(world, owner)?, target)).collect(),
            Self::SliderFill | Self::SliderHandle | Self::SliderTargetGraphic => world.query_filtered::<Entity, (With<UiSlider>, Without<TransientSceneEntity>)>().iter(world)
                .filter_map(|owner| matching(owner, self.binding(world, owner)?, target)).collect(),
            Self::ProgressBarFillRect | Self::ProgressBarLabelText => world.query_filtered::<Entity, (With<UiProgressBar>, Without<TransientSceneEntity>)>().iter(world)
                .filter_map(|owner| matching(owner, self.binding(world, owner)?, target)).collect(),
            Self::ScrollbarHandle | Self::ScrollbarScrollRect => world.query_filtered::<Entity, (With<UiScrollbar>, Without<TransientSceneEntity>)>().iter(world)
                .filter_map(|owner| matching(owner, self.binding(world, owner)?, target)).collect(),
            Self::SelectOnUp | Self::SelectOnDown | Self::SelectOnLeft | Self::SelectOnRight => world.query_filtered::<Entity, (With<UiNavigation>, Without<TransientSceneEntity>)>().iter(world)
                .filter_map(|owner| matching(owner, self.binding(world, owner)?, target)).collect(),
        }
    }
}

fn validate_scrollbar_pair(world: &World, owner: Entity, target: Entity) -> Result<(), CanvasBindingError> {
    let canvas = canvas_root(world, owner).ok_or(CanvasBindingError::CanvasMissing)?;
    if canvas_root(world, target) != Some(canvas) { return Err(CanvasBindingError::DifferentCanvas); }
    if world.get::<RectTransform>(owner).is_none() || world.get::<RectTransform>(target).is_none() { return Err(CanvasBindingError::RectTransformMissing); }
    validate_active(world, owner)?;
    validate_active(world, target)
}

fn validate_scrollbar_handle(world: &World, owner: Entity, target: Entity) -> Result<(), CanvasBindingError> {
    if world.get::<UiScrollbar>(owner).is_none() { return Err(CanvasBindingError::ComponentMissing); }
    validate_scrollbar_pair(world, owner, target)?;
    if target == owner || !in_subtree(world, target, owner) { return Err(CanvasBindingError::ScrollbarHandleNotDescendant); }
    if world.get::<UiImage>(target).is_none() { return Err(CanvasBindingError::ImageMissing); }
    Ok(())
}

fn validate_scrollbar_scroll_rect(world: &World, owner: Entity, target: Entity) -> Result<ScrollbarScrollTarget, CanvasBindingError> {
    let scrollbar = world.get::<UiScrollbar>(owner).ok_or(CanvasBindingError::ComponentMissing)?;
    let scroll = world.get::<ScrollRect>(target).ok_or(CanvasBindingError::ComponentMissing)?;
    validate_scrollbar_pair(world, owner, target)?;
    if !scroll.enabled { return Err(CanvasBindingError::ScrollRectDisabled); }
    if scroll.movement_type == ScrollMovementType::Unrestricted { return Err(CanvasBindingError::ScrollRectUnrestricted); }
    let axis_enabled = match scrollbar.axis { ScrollbarAxis::Horizontal => scroll.horizontal, ScrollbarAxis::Vertical => scroll.vertical };
    if !axis_enabled { return Err(CanvasBindingError::ScrollRectAxisDisabled(scrollbar.axis)); }
    let viewport = CanvasBindingSlot::ScrollViewport.resolve(world, target).map_err(|_| CanvasBindingError::ScrollRectViewportInvalid)?;
    let content = CanvasBindingSlot::ScrollContent.resolve(world, target).map_err(|_| CanvasBindingError::ScrollRectContentInvalid)?;
    validate_active(world, viewport)?;
    validate_active(world, content)?;
    if in_subtree(world, owner, content) { return Err(CanvasBindingError::ScrollbarInsideContent); }
    Ok(ScrollbarScrollTarget { scroll_rect: target, viewport, content })
}

fn validate_active(world: &World, mut entity: Entity) -> Result<(), CanvasBindingError> {
    let start = entity;
    for _ in 0..world.entities().len() {
        if world.get::<SceneActive>(entity).is_some_and(|active| !active.0) { return Err(CanvasBindingError::InactiveHierarchy(entity)); }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return Ok(()); };
        entity = parent.0;
        if world.get_entity(entity).is_err() { return Ok(()); }
    }
    Err(CanvasBindingError::InactiveHierarchy(start))
}

fn matching(owner: Entity, binding: RuntimeCanvasEntityBinding, target: Entity) -> Option<(Entity, u64)> {
    match binding {
        RuntimeCanvasEntityBinding::Entity { entity, stable_id } if owner != target && entity == target => Some((owner, stable_id)),
        _ => None,
    }
}

fn find_ancestor(world: &World, mut entity: Entity, predicate: impl Fn(Entity) -> bool) -> Option<Entity> {
    for _ in 0..world.entities().len() {
        if predicate(entity) { return Some(entity); }
        entity = world.get::<ParentEntity>(entity)?.0;
    }
    None
}

pub(crate) fn canvas_root(world: &World, entity: Entity) -> Option<Entity> {
    find_ancestor(world, entity, |entity| world.get::<UiCanvas>(entity).is_some())
}

pub(crate) fn in_subtree(world: &World, entity: Entity, root: Entity) -> bool {
    find_ancestor(world, entity, |entity| entity == root).is_some()
}

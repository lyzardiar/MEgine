//! CanvasGroup diagnostics shared by Inspector and Scene overlays.

use me_ecs::{Entity, ParentEntity, SceneActive, World};
use me_scene::{CanvasGroup, NavigationMode, RectTransform, UiButton, UiCanvas, UiDropdown, UiImage, UiInputField, UiNavigation, UiSlider, UiText, UiToggle};
use me_ui::{EffectiveCanvasGroup, normalize_group_alpha, resolve_effective_group};

pub(crate) const IDENTITY: EffectiveCanvasGroup = EffectiveCanvasGroup::IDENTITY;

pub(crate) struct Feedback {
    pub local: Option<CanvasGroup>,
    pub canvas: Option<Entity>,
    pub effective: EffectiveCanvasGroup,
    pub ancestors: Vec<(Entity, CanvasGroup)>,
    pub ignored: Option<Entity>,
}

pub(crate) fn feedback(world: &World, entity: Entity) -> Feedback {
    let local = world.get::<CanvasGroup>(entity).copied().map(CanvasGroup::normalized);
    let mut canvas = None;
    let mut ancestors = Vec::new();
    let mut current = Some(entity);
    let exempt = local.is_some_and(|group| group.ignore_parent_groups);
    let mut anchored = false;
    let mut ignored = None;
    for _ in 0..world.entities().len() {
        let Some(e) = current else { break; };
        if world.get::<SceneActive>(e).is_some_and(|active| !active.0) { canvas = None; break; }
        if canvas.is_none() && world.get::<UiCanvas>(e).is_some() { canvas = Some(e); }
        if e != entity && !anchored && let Some(group) = world.get::<CanvasGroup>(e).copied().map(CanvasGroup::normalized) {
            if exempt {
                ignored.get_or_insert(e);
            } else {
                ancestors.push((e, group));
            }
            anchored = group.ignore_parent_groups;
        }
        current = world.get::<ParentEntity>(e).map(|p| p.0);
    }
    let mut effective = IDENTITY;
    if canvas.is_some() {
        for group in ancestors.iter().rev().map(|(_, group)| *group).chain(local) {
            effective = resolve_effective_group(effective, Some(group.into()));
        }
    } else {
        ancestors.clear();
        ignored = None;
    }
    Feedback { local, canvas, effective, ancestors, ignored }
}

impl Feedback {
    pub fn constrained(&self) -> bool { self.ancestors.iter().any(|(_, group)| reduced(*group)) }
    pub fn anchor(&self) -> Option<Entity> { self.source(|group| group.ignore_parent_groups) }
    pub fn ping(&self) -> Option<Entity> { self.source(reduced).or(self.ignored).or_else(|| self.anchor()) }
    pub fn source(&self, predicate: impl Fn(CanvasGroup) -> bool) -> Option<Entity> {
        self.ancestors.iter().find(|(_, group)| predicate(*group)).map(|(e, _)| *e)
    }
}

pub(super) fn reduced(group: CanvasGroup) -> bool {
    normalize_group_alpha(group.alpha) < 1.0 || !group.interactable || !group.blocks_raycasts
}

pub(super) fn own_interactable(world: &World, e: Entity) -> Option<bool> {
    world.get::<UiInputField>(e).map(|v| v.interactable)
        .or_else(|| world.get::<UiButton>(e).map(|v| v.interactable))
        .or_else(|| world.get::<UiSlider>(e).map(|v| v.interactable))
        .or_else(|| world.get::<UiToggle>(e).map(|v| v.interactable))
        .or_else(|| world.get::<UiDropdown>(e).map(|v| v.interactable))
}

fn raycast_target(world: &World, e: Entity) -> bool {
    world.get::<RectTransform>(e).is_some() && (world.get::<UiInputField>(e).is_some() || world.get::<UiSlider>(e).is_some()
        || world.get::<UiToggle>(e).is_some() || world.get::<UiDropdown>(e).is_some()
        || world.get::<UiImage>(e).is_some_and(|image| image.raycast_target)
        || world.get::<UiText>(e).is_some_and(|text| text.raycast_target))
}

fn raycast_eligible(world: &World, e: Entity) -> bool {
    if !raycast_target(world, e) { return false; }
    let frame = world.get_resource::<me_ui_bridge::CanvasRuntime>().map(|runtime| runtime.frame());
    frame.is_none_or(|frame| frame.node(e).is_none() || frame.raycast_eligible(e))
}

fn subtree_blocks(world: &World, owner: Entity) -> bool {
    if raycast_eligible(world, owner) { return true; }
    world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id()).any(|mut e| {
        if !raycast_eligible(world, e) { return false; }
        for _ in 0..world.entities().len() {
            if e == owner { return true; }
            if world.get::<SceneActive>(e).is_some_and(|active| !active.0)
                || world.get::<CanvasGroup>(e).is_some_and(|group| group.ignore_parent_groups || !group.blocks_raycasts) { return false; }
            let Some(parent) = world.get::<ParentEntity>(e) else { break; };
            e = parent.0;
        }
        false
    })
}

pub(super) struct Conditions {
    pub clickable: bool,
    pub blocks: bool,
    pub focusable: bool,
    pub own_off: bool,
    pub ray_off: bool,
    pub pointer_clipped: bool,
    pub nav_muted: bool,
}

pub(super) fn conditions(world: &World, entity: Entity, group: &Feedback) -> Conditions {
    let effective = group.effective;
    let local = own_interactable(world, entity);
    let own_off = local == Some(false);
    let blocks = effective.effective_blocks_raycasts && subtree_blocks(world, entity);
    let concrete = local.is_some() || world.get::<UiImage>(entity).is_some() || world.get::<UiText>(entity).is_some();
    let pointer_on = !concrete || raycast_eligible(world, entity);
    let ray_off = concrete && !raycast_target(world, entity);
    let pointer_clipped = effective.effective_blocks_raycasts && concrete && !ray_off && !pointer_on;
    let nav_muted = group.canvas.and_then(|e| world.get::<UiCanvas>(e)).is_some_and(|canvas| !canvas.send_navigation_events)
        || world.get::<UiNavigation>(entity).is_some_and(|nav| nav.mode == NavigationMode::None);
    let frame = world.get_resource::<me_ui_bridge::CanvasRuntime>().map(|runtime| runtime.frame()).filter(|frame| frame.node(entity).is_some());
    let focusable = effective.effective_interactable && !own_off && !nav_muted && if local.is_some() {
        frame.is_none_or(|frame| frame.focusable(world, entity))
    } else { !concrete };
    Conditions {
        clickable: effective.effective_interactable && effective.effective_blocks_raycasts && !own_off && pointer_on,
        blocks, focusable,
        own_off, ray_off, pointer_clipped, nav_muted,
    }
}

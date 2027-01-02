//! Shared SpriteSwap target and same-state fallback for Canvas painting and Inspector previews.

use crate::{CanvasFrame, CanvasSprite, canvas_toggle::visual_target};
use bevy_ecs::prelude::*;
use me_render::{SceneRenderer, sprite_assets::{CanvasSwapAssetIssue, LoadedSprite, SpriteAssets, SpriteReference}};
#[cfg(any(test, feature = "devtools-probes"))]
use me_render::sprite_assets::SpriteAtlasBinding;
use me_scene::{CanvasSpriteRef, CanvasSpriteSlots, UiButton, UiImage, UiToggle};
use me_ui::SelectableVisualState;
use std::{collections::{BTreeSet, HashMap}, path::{Path, PathBuf}, time::Duration};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpriteSwapSource { On, Shared, Authored }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpriteSwapIssue { Empty, Unavailable }

#[derive(Clone, Copy, Debug)]
pub struct SpriteSwapSlot<'a> {
    pub source: SpriteSwapSource,
    pub reference: Option<&'a CanvasSpriteRef>,
}

pub struct SpriteSwapResolution<T> {
    pub selected: Option<(SpriteSwapSource, SpriteReference, T)>,
    pub failed: Vec<(SpriteSwapSource, SpriteSwapIssue)>,
}

#[derive(Clone, Copy)]
pub struct CanvasSpriteSwap<'a> {
    pub target: Entity,
    pub image: &'a UiImage,
    on: Option<&'a CanvasSpriteSlots>,
    shared: &'a CanvasSpriteSlots,
}

impl<'a> CanvasSpriteSwap<'a> {
    pub fn for_button(world: &'a World, owner: Entity, button: &'a UiButton) -> Option<Self> {
        Some(Self { target: owner, image: world.get::<UiImage>(owner)?, on: None, shared: &button.sprites })
    }

    pub fn for_toggle(world: &'a World, frame: &CanvasFrame, owner: Entity, toggle: &'a UiToggle, is_on: bool) -> Option<Self> {
        let canvas = frame.node(owner)?.canvas;
        let target = visual_target(world, frame, owner, canvas, toggle.target_graphic)?;
        Self::with_toggle_target(world, target, toggle, is_on)
    }

    /// Resolve the authored target without requiring a running Canvas view.
    pub fn for_toggle_binding(world: &'a World, owner: Entity, toggle: &'a UiToggle, is_on: bool) -> Option<Self> {
        let target = me_scene::CanvasBindingSlot::ToggleTargetGraphic.resolve(world, owner).ok()?;
        Self::with_toggle_target(world, target, toggle, is_on)
    }

    fn with_toggle_target(world: &'a World, target: Entity, toggle: &'a UiToggle, is_on: bool) -> Option<Self> {
        Some(Self { target, image: world.get::<UiImage>(target)?, on: is_on.then_some(&toggle.on_sprites), shared: &toggle.sprites })
    }

    pub fn slots(self, state: SelectableVisualState) -> impl Iterator<Item = SpriteSwapSlot<'a>> {
        let slot = move |slots: &'a CanvasSpriteSlots| match state {
            SelectableVisualState::Normal => slots.normal.as_ref(),
            SelectableVisualState::Hovered => slots.hovered.as_ref(),
            SelectableVisualState::Focused => slots.focused.as_ref(),
            SelectableVisualState::Pressed => slots.pressed.as_ref(),
            SelectableVisualState::Disabled => slots.disabled.as_ref(),
        };
        self.on.into_iter().map(move |on| SpriteSwapSlot { source: SpriteSwapSource::On, reference: slot(on) })
            .chain(std::iter::once(SpriteSwapSlot { source: SpriteSwapSource::Shared, reference: slot(self.shared) }))
    }

    pub fn authored_reference(self) -> SpriteReference {
        SpriteReference { guid: self.image.sprite_guid, path: self.image.sprite_path.clone(), slice_id: self.image.sprite_slice_id }
    }

    /// Resolve an arbitrary preview combination using the same slot order as draw extraction.
    pub fn resolve<T>(self, state: SelectableVisualState, mut sample: impl FnMut(SpriteSwapSource, &SpriteReference) -> Option<T>) -> SpriteSwapResolution<T> {
        let mut result = SpriteSwapResolution { selected: None, failed: Vec::new() };
        let slots = self.slots(state).map(|slot| (slot.source, slot.reference.map(SpriteReference::from)));
        for (source, reference) in slots.chain(std::iter::once((SpriteSwapSource::Authored, Some(self.authored_reference())))) {
            let Some(reference) = reference.filter(|reference| !reference.is_empty()) else {
                result.failed.push((source, SpriteSwapIssue::Empty));
                continue;
            };
            if let Some(sprite) = sample(source, &reference) {
                result.selected = Some((source, reference, sprite));
                break;
            }
            result.failed.push((source, SpriteSwapIssue::Unavailable));
        }
        result
    }

    pub(crate) fn replacement(self, state: SelectableVisualState, mut sample: impl FnMut(&CanvasSpriteRef) -> Option<CanvasSprite>) -> Option<(&'a CanvasSpriteRef, CanvasSprite)> {
        self.slots(state).filter_map(|slot| slot.reference)
            .filter(|reference| reference.guid.is_some() || !reference.path.is_empty() || reference.slice_id != 0)
            .find_map(|reference| sample(reference).map(|sprite| (reference, sprite)))
    }
}

/// Shape and Alpha Hit continue to resolve the authored image through their existing caches.
#[derive(Default, Resource)]
pub struct CanvasSpriteSwapAssets {
    samples: HashMap<SpriteReference, Result<LoadedSprite, CanvasSwapAssetIssue>>,
    native: Option<NativePublication>,
}

struct NativePublication {
    #[cfg(any(test, feature = "devtools-probes"))]
    bindings: HashMap<SpriteReference, SpriteAtlasBinding>,
    project: PathBuf,
    host_epoch: Option<u64>,
    refresh_generation: Option<u64>,
    last_scan: Instant,
}

impl CanvasSpriteSwapAssets {
    pub fn references(world: &mut World) -> BTreeSet<SpriteReference> {
        let mut references = BTreeSet::new();
        for button in world.query::<&UiButton>().iter(world) {
            references.extend(button.sprites.references().map(SpriteReference::from));
        }
        for toggle in world.query::<&UiToggle>().iter(world) {
            references.extend(toggle.sprites.references().chain(toggle.on_sprites.references()).map(SpriteReference::from));
        }
        references.retain(|reference| !reference.is_empty());
        references
    }

    pub fn sync(world: &mut World, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path, host_epoch: Option<u64>) {
        let references = Self::references(world);
        if references.is_empty() { world.remove_resource::<Self>(); return; }
        let now = Instant::now();
        let refresh_generation = assets.as_ref().and_then(|assets| assets.as_ref().ok()).map(SpriteAssets::refresh_generation);
        let current = world.get_resource::<Self>();
        let same_inputs = current.and_then(|current| current.native.as_ref().map(|native| (current, native)))
            .is_some_and(|(current, native)| native.project == project && native.host_epoch == host_epoch
                && native.refresh_generation == refresh_generation
                && current.samples.len() == references.len() && references.iter().all(|reference| current.samples.contains_key(reference)));
        let time_to_scan = current.and_then(|current| current.native.as_ref())
            .is_some_and(|native| now.duration_since(native.last_scan) >= Duration::from_secs(1));
        let changed = host_epoch.is_none() && time_to_scan
            && (assets.as_ref().and_then(|assets| assets.as_ref().ok()).is_some_and(SpriteAssets::inline_sprite_sources_changed)
                || current.is_some_and(|current| current.samples.values().any(Result::is_err)));
        if same_inputs && !changed {
            if time_to_scan && host_epoch.is_none() && let Some(mut current) = world.get_resource_mut::<Self>()
                && let Some(native) = &mut current.native { native.last_scan = now; }
            return;
        }
        if changed && !assets.as_mut().and_then(|assets| assets.as_mut().ok()).is_some_and(|assets| assets.refresh().is_ok()) {
            *assets = None;
        }
        let assets = assets.get_or_insert_with(|| SpriteAssets::open(project));
        #[cfg(any(test, feature = "devtools-probes"))]
        let mut bindings = HashMap::new();
        let samples = Self::load_samples(references, |reference| {
            let (sprite, binding) = assets.as_mut().map_err(|_| CanvasSwapAssetIssue::NotReady)?.resolve_canvas_swap_with_binding(renderer, reference)?;
            #[cfg(any(test, feature = "devtools-probes"))]
            if let Some(binding) = binding { bindings.insert(reference.clone(), binding); }
            #[cfg(not(any(test, feature = "devtools-probes")))]
            let _ = binding;
            renderer.bind_sprite_asset(sprite);
            Ok(sprite)
        });
        let refresh_generation = assets.as_ref().ok().map(SpriteAssets::refresh_generation);
        world.insert_resource(Self { samples, native: Some(NativePublication {
            #[cfg(any(test, feature = "devtools-probes"))]
            bindings,
            project: project.into(), host_epoch, refresh_generation, last_scan: now
        }) });
    }

    pub fn sync_with(world: &mut World, mut resolve: impl FnMut(&SpriteReference) -> Result<LoadedSprite, String>) {
        let samples = Self::load_samples(Self::references(world), |reference| resolve(reference).map_err(|_| CanvasSwapAssetIssue::NotReady));
        world.insert_resource(Self { samples, native: None });
    }

    fn load_samples(references: BTreeSet<SpriteReference>, mut resolve: impl FnMut(&SpriteReference) -> Result<LoadedSprite, CanvasSwapAssetIssue>) -> HashMap<SpriteReference, Result<LoadedSprite, CanvasSwapAssetIssue>> {
        references.into_iter().map(|reference| {
            let sample = resolve(&reference);
            (reference, sample)
        }).collect()
    }

    pub fn sample(&self, reference: &SpriteReference) -> Option<Result<LoadedSprite, CanvasSwapAssetIssue>> {
        self.samples.get(reference).copied()
    }

    #[cfg(any(test, feature = "devtools-probes"))]
    pub(crate) fn binding(&self, reference: &SpriteReference) -> Option<&SpriteAtlasBinding> {
        self.native.as_ref()?.bindings.get(reference)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CanvasPrimitive, CanvasRuntime, CanvasViewport};
    use me_ecs::ParentEntity;
    use me_scene::{RuntimeCanvasEntityBinding, SelectableTransition, UiCanvas};
    use me_ui::SelectableVisualState::{Disabled, Focused, Hovered, Normal, Pressed};

    fn slot(id: u32) -> Option<CanvasSpriteRef> {
        Some(CanvasSpriteRef { path: "atlas.png".into(), slice_id: id, ..Default::default() })
    }

    fn slots(base: u32) -> CanvasSpriteSlots {
        CanvasSpriteSlots { normal: slot(base), hovered: slot(base + 1), focused: slot(base + 2), pressed: slot(base + 3), disabled: slot(base + 4) }
    }

    fn draw<'a>(runtime: &'a CanvasRuntime, world: &'a World, atlas: CanvasSprite) -> Vec<crate::CanvasDrawCommand<'a>> {
        runtime.draw_commands(world, |_, path, slice| (path == "author.png" || [1, 5, 15].contains(&slice)).then_some(atlas))
    }

    #[test]
    fn canvas_sprite_swap_replays_publication_recovery_without_recreating_controls() {
        let mut world = World::new();
        let canvas = world.spawn(UiCanvas::default()).id();
        let owner = world.spawn((ParentEntity(canvas), UiToggle::default())).id();
        let author = UiImage { sprite_path: "author.png".into(), sprite_slice_id: 77, ..Default::default() };
        let target = world.spawn((ParentEntity(owner), author.clone())).id();
        world.entity_mut(owner).insert(UiToggle {
            transition: SelectableTransition::SpriteSwap, is_on: true, target_graphic: RuntimeCanvasEntityBinding::bind(target),
            sprites: slots(6), on_sprites: slots(11), ..Default::default()
        });
        let mut runtime = CanvasRuntime::default();
        runtime.layout_frame(&mut world, CanvasViewport::from_target(640, 360, 1.0));
        let atlas = CanvasSprite { texture_size: [32, 16], rect_px: [16, 0, 16, 16], ..Default::default() };
        for (publication, expected) in [(None, 77), (Some(6), 6), (Some(11), 11)] {
            CanvasSpriteSwapAssets::sync_with(&mut world, |reference| {
                if Some(reference.slice_id) != publication { return Err("slice not ready".into()); }
                Ok(LoadedSprite { key: me_asset::SpriteKey { guid: Default::default(), slice_id: reference.slice_id }, texture: atlas })
            });
            let commands = draw(&runtime, &world, atlas);
            let command = commands.iter().find(|command| command.entity == target).unwrap();
            assert_eq!(command.debug_source().sprite_slice_id, expected);
            assert!(matches!(command.primitive, CanvasPrimitive::Sprite(sprite) if sprite.uv_rect() == atlas.uv_rect()));
            assert_eq!(world.get::<UiImage>(target), Some(&author));
            assert_eq!(world.get::<UiToggle>(owner).unwrap().on_sprites.normal, slot(11));
        }
    }

    #[test]
    fn canvas_sprite_swap_draws_confirmed_toggle_after_group_arbitration() {
        use crate::CanvasNavInput;
        use me_platform::{GamepadButton, GamepadId, GamepadState, KeyCode};
        use me_scene::{RectTransform, UiToggleGroup};

        let mut world = World::new();
        let canvas = world.spawn(UiCanvas::default()).id();
        let group = world.spawn((ParentEntity(canvas), UiToggleGroup::default())).id();
        let add = |world: &mut World, is_on| {
            let owner = world.spawn((ParentEntity(canvas), RectTransform::default())).id();
            let target = world.spawn((ParentEntity(owner), RectTransform::default(), UiImage::default())).id();
            world.entity_mut(owner).insert(UiToggle {
                transition: SelectableTransition::SpriteSwap, is_on, group: RuntimeCanvasEntityBinding::bind(group),
                target_graphic: RuntimeCanvasEntityBinding::bind(target), sprites: slots(1), on_sprites: slots(11), ..Default::default()
            });
            (owner, target)
        };
        let (first, first_image) = add(&mut world, true);
        let (second, second_image) = add(&mut world, false);
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        runtime.layout_frame(&mut world, CanvasViewport::from_target(640, 360, 1.0));
        let drawn = |runtime: &CanvasRuntime, world: &World, target| runtime.draw_commands(world, |_, _, _| Some(CanvasSprite::default()))
            .iter().find(|cmd| cmd.entity == target).unwrap().debug_source().sprite_slice_id;

        runtime.select_focus(&mut world, second, false);
        runtime.route_nav_input(&mut world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::Enter], ..Default::default() });
        assert_eq!(drawn(&runtime, &world, first_image), 1);
        assert_eq!(drawn(&runtime, &world, second_image), 14);
        runtime.route_nav_input(&mut world, &CanvasNavInput::default());
        assert_eq!(drawn(&runtime, &world, second_image), 13);

        runtime.select_focus(&mut world, first, false);
        let south = GamepadState { connected: true, pressed: [GamepadButton::South].into_iter().collect(), just_pressed: [GamepadButton::South].into_iter().collect(), ..Default::default() };
        runtime.route_nav_input(&mut world, &CanvasNavInput { gamepads: vec![(GamepadId(0), south)], ..Default::default() });
        assert_eq!(drawn(&runtime, &world, first_image), 14);
        assert_eq!(drawn(&runtime, &world, second_image), 1);
    }

    #[test]
    fn canvas_sprite_swap_state_fallback_and_frame_draw() {
        let mut world = World::new();
        let canvas = world.spawn(UiCanvas::default()).id();
        let color = [0.25, 0.5, 0.75, 0.8];
        let image = UiImage { sprite_path: "author.png".into(), color, ..Default::default() };
        let button = world.spawn((ParentEntity(canvas), image.clone(), UiButton {
            transition: SelectableTransition::SpriteSwap, sprites: slots(1), normal_color: [0.3; 4], ..Default::default()
        })).id();
        let owner = world.spawn((ParentEntity(canvas), UiToggle::default())).id();
        let target = world.spawn((ParentEntity(owner), image.clone())).id();
        let mark = world.spawn((ParentEntity(owner), UiImage { color, ..Default::default() })).id();
        let binding = RuntimeCanvasEntityBinding::bind(target);
        world.entity_mut(owner).insert(UiToggle { transition: SelectableTransition::SpriteSwap,
            graphic: RuntimeCanvasEntityBinding::bind(mark), target_graphic: binding, sprites: slots(1), on_sprites: slots(11), ..Default::default()
        });
        let mut runtime = CanvasRuntime::default();
        runtime.layout_frame(&mut world, CanvasViewport::from_target(640, 360, 1.0));
        {
            let b = CanvasSpriteSwap::for_button(&world, button, world.get::<UiButton>(button).unwrap()).unwrap();
            let toggle = world.get::<UiToggle>(owner).unwrap();
            let off = CanvasSpriteSwap::for_toggle(&world, runtime.frame(), owner, toggle, false).unwrap();
            let on = CanvasSpriteSwap::for_toggle(&world, runtime.frame(), owner, toggle, true).unwrap();
            for (index, state) in [Normal, Hovered, Focused, Pressed, Disabled].into_iter().enumerate() {
                let shared = 1 + index as u32;
                for swap in [b, off] {
                    assert_eq!(swap.resolve(state, |_, r| Some(r.slice_id)).selected.unwrap().2, shared);
                }
                assert_eq!(on.resolve(state, |_, r| Some(r.slice_id)).selected.unwrap().2, shared + 10);
                let resolved = on.resolve(state, |source, r| (source != SpriteSwapSource::On).then_some(r.slice_id));
                assert_eq!(resolved.selected.unwrap().2, shared);
                assert_eq!(resolved.failed, [(SpriteSwapSource::On, SpriteSwapIssue::Unavailable)]);
            }
            let fallback = on.resolve(Hovered, |_, r| (r.slice_id == 1 || r.path == "author.png").then_some(r.slice_id));
            assert_eq!(fallback.selected.unwrap().0, SpriteSwapSource::Authored);
            assert_eq!(fallback.failed.len(), 2);
        }
        let atlas_sprite = CanvasSprite { texture_size: [16, 8], rect_px: [8, 2, 3, 2], ..Default::default() };
        let commands = draw(&runtime, &world, atlas_sprite);
        let command = commands.iter().find(|cmd| cmd.entity == button).unwrap();
        assert_eq!(command.color, color);
        assert_eq!(command.debug_source().sprite_slice_id, 1);
        assert!(matches!(command.primitive, CanvasPrimitive::Sprite(sprite) if sprite.uv_rect() == atlas_sprite.uv_rect()));
        assert!(!commands.iter().any(|cmd| cmd.entity == mark));
        let mut toggle = world.get_mut::<UiToggle>(owner).unwrap();
        toggle.interactable = false;
        toggle.is_on = true;
        let commands = draw(&runtime, &world, atlas_sprite);
        let command = commands.iter().find(|cmd| cmd.entity == target).unwrap();
        assert_eq!(command.debug_source().sprite_slice_id, 15);
        assert_eq!(command.color, color);
        assert_eq!(commands.iter().find(|cmd| cmd.entity == mark).unwrap().color, std::array::from_fn(|i| color[i] * [0.55, 0.55, 0.58, 0.65][i]));
        world.get_mut::<UiToggle>(owner).unwrap().graphic = binding;
        assert_eq!(draw(&runtime, &world, atlas_sprite).iter().find(|cmd| cmd.entity == target).unwrap().color, color);
        world.get_mut::<UiToggle>(owner).unwrap().is_on = false;
        assert!(!draw(&runtime, &world, atlas_sprite).iter().any(|cmd| cmd.entity == target));
        assert_eq!(world.get::<UiImage>(target), Some(&image));

        world.get_mut::<UiToggle>(owner).unwrap().target_graphic = RuntimeCanvasEntityBinding::bind(button);
        let toggle = world.get::<UiToggle>(owner).unwrap();
        assert!(CanvasSpriteSwap::for_toggle(&world, runtime.frame(), owner, toggle, false).is_none());

        let mut control = world.get_mut::<UiButton>(button).unwrap();
        control.sprites.hovered = None;
        let preview = CanvasSpriteSwap::for_button(&world, button, world.get::<UiButton>(button).unwrap()).unwrap();
        let result = preview.resolve(Hovered, |_, reference| (reference.path == "author.png").then_some(atlas_sprite));
        assert_eq!(result.failed, [(SpriteSwapSource::Shared, SpriteSwapIssue::Empty)]);

        CanvasSpriteSwapAssets::sync_with(&mut world, |_| Err("atlas not ready".into()));
        assert_eq!(draw(&runtime, &world, atlas_sprite).iter().find(|cmd| cmd.entity == button).unwrap().debug_source().sprite_slice_id, 0);
        CanvasSpriteSwapAssets::sync_with(&mut world, |reference| Ok(LoadedSprite {
            key: me_asset::SpriteKey { guid: Default::default(), slice_id: reference.slice_id }, texture: atlas_sprite,
        }));
        assert_eq!(draw(&runtime, &world, atlas_sprite).iter().find(|cmd| cmd.entity == button).unwrap().debug_source().sprite_slice_id, 1);
    }
}

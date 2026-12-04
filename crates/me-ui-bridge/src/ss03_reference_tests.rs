//! SS-03 deterministic reference-resolution replay, independent from rendering capture.
use crate::{canvas_sprite_swap::{CanvasSpriteSwap, SpriteSwapIssue, SpriteSwapSource}, CanvasRuntime, CanvasViewport};
use bevy_ecs::prelude::*;
use me_ecs::ParentEntity;
use me_scene::{CanvasSpriteRef, CanvasSpriteSlots, RuntimeCanvasEntityBinding, UiCanvas, UiImage, UiToggle};
use me_ui::SelectableVisualState::{Normal, Hovered, Focused, Pressed, Disabled};

fn reference(id: u32) -> Option<CanvasSpriteRef> {
    Some(CanvasSpriteRef { path: "assets/canvas-sprite-swap/states.png".into(), slice_id: id, ..Default::default() })
}

#[test]
fn ss03_same_state_replay_empty_unavailable_and_recovery() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let owner = world.spawn((ParentEntity(canvas), UiToggle::default())).id();
    let target = world.spawn((ParentEntity(owner), UiImage { sprite_path: "author.png".into(), sprite_slice_id: 77, ..Default::default() })).id();
    world.entity_mut(owner).insert(UiToggle {
        target_graphic: RuntimeCanvasEntityBinding::bind(target),
        sprites: CanvasSpriteSlots { normal: reference(6), hovered: reference(7), focused: reference(8), pressed: reference(9), disabled: reference(10) },
        on_sprites: CanvasSpriteSlots { normal: reference(11), ..Default::default() }, ..Default::default()
    });
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(640, 360, 1.0));
    let toggle = world.get::<UiToggle>(owner).unwrap();
    let swap = CanvasSpriteSwap::for_toggle(&world, runtime.frame(), owner, toggle, true).unwrap();
    for (state, shared) in [(Hovered, 7), (Focused, 8), (Pressed, 9), (Disabled, 10)] {
        let result = swap.resolve(state, |_, r| Some(r.slice_id));
        assert_eq!(result.selected.unwrap().2, shared);
        assert_eq!(result.failed, [(SpriteSwapSource::On, SpriteSwapIssue::Empty)]);
        let result = swap.resolve(state, |_, r| (r.path == "author.png" || r.slice_id == 6 || r.slice_id == 11).then_some(r.slice_id));
        assert_eq!(result.selected.unwrap().2, 77, "must not use either normal slot");
        assert_eq!(result.failed, [(SpriteSwapSource::On, SpriteSwapIssue::Empty), (SpriteSwapSource::Shared, SpriteSwapIssue::Unavailable)]);
    }
    let not_ready = swap.resolve(Normal, |source, r| (source != SpriteSwapSource::On).then_some(r.slice_id));
    assert_eq!(not_ready.selected.unwrap().2, 6);
    assert_eq!(not_ready.failed, [(SpriteSwapSource::On, SpriteSwapIssue::Unavailable)]);
    assert_eq!(swap.resolve(Normal, |_, r| Some(r.slice_id)).selected.unwrap().2, 11);
    assert_eq!(toggle.on_sprites.normal.as_ref().unwrap().slice_id, 11);
}

#[test]
fn ss03_missing_target_is_not_a_swap_target() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let owner = world.spawn((ParentEntity(canvas), UiToggle::default())).id();
    let other = world.spawn((ParentEntity(canvas), UiImage::default())).id();
    world.get_mut::<UiToggle>(owner).unwrap().target_graphic = RuntimeCanvasEntityBinding::bind(other);
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(640, 360, 1.0));
    assert!(CanvasSpriteSwap::for_toggle(&world, runtime.frame(), owner, world.get::<UiToggle>(owner).unwrap(), true).is_none());
}

use super::*;
use me_ecs::SiblingIndex;
use me_scene::{UiCanvas, UiToggleGroup};
use crate::{CanvasViewport, layout_frame};
use me_ecs::{HierarchyOrder, LocalTransform, SceneActive};
use me_scene::{RectTransform, UiImage, UiText};

fn group(world: &mut World, canvas: Entity) -> Entity {
    world.spawn((ParentEntity(canvas), LocalTransform::default(), UiToggleGroup::default())).id()
}

fn toggle(world: &mut World, parent: Entity, group: Entity, order: u32, is_on: bool) -> Entity {
    world.spawn((ParentEntity(parent), SiblingIndex(order), UiToggle { group: RuntimeCanvasEntityBinding::bind(group), is_on, ..Default::default() })).id()
}

fn on(world: &World, entity: Entity) -> bool { world.get::<UiToggle>(entity).unwrap().is_on }

fn change(entity: Entity, is_on: bool) -> ToggleChange { ToggleChange { entity, is_on } }

#[test]
fn toggle_plan_and_atomic_notifications_use_live_preorder() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let group = group(&mut world, canvas);
    let later = toggle(&mut world, canvas, group, 2, true);
    let branch = world.spawn((ParentEntity(canvas), SiblingIndex(1))).id();
    let earlier = toggle(&mut world, branch, group, 90, true);
    let next = toggle(&mut world, canvas, group, 0, false);
    world.entity_mut(later).insert(HierarchyOrder(0));
    world.entity_mut(earlier).insert(HierarchyOrder(90));
    let expected = vec![change(earlier, false), change(later, false), change(next, true)];

    assert_eq!(toggle_group_members(&mut world, group).iter().map(|member| member.entity).collect::<Vec<_>>(), [next, earlier, later]);
    assert_eq!(plan_toggle_value(&mut world, next, true), ToggleValuePlan::Changes(expected.clone()));
    assert!(on(&world, earlier) && on(&world, later) && !on(&world, next));
    let events = activate_toggle(&mut world, next, ToggleActivation::PointerRelease);
    assert_eq!(events, expected);
    for _ in events {
        let selected: Vec<_> = toggle_group_members(&mut world, group).into_iter().filter(|member| member.is_on).map(|member| member.entity).collect();
        assert_eq!(selected, [next]);
    }
    assert_eq!(plan_toggle_value(&mut world, next, false), ToggleValuePlan::RequiresSelection);
    assert!(activate_toggle(&mut world, next, ToggleActivation::PointerRelease).is_empty());
    assert!(set_toggle_on(&mut world, next, true, true).is_empty());
    world.get_mut::<UiToggleGroup>(group).unwrap().allow_switch_off = true;
    assert_eq!(set_toggle_on(&mut world, next, false, true), [change(next, false)]);
    assert!(!reconcile_toggle_groups(&mut world));
    assert_eq!(plan_toggle_group_reconcile(&mut world, group, UiToggleGroup::default()), [change(next, true)]);
    assert!(!on(&world, next));
}

#[test]
fn toggle_reconciles_disabled_groups_after_reenable_and_member_loss() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let group = group(&mut world, canvas);
    let first = toggle(&mut world, canvas, group, 1, false);
    let second_parent = world.spawn((ParentEntity(canvas), SiblingIndex(2), SceneActive(true))).id();
    let second = toggle(&mut world, second_parent, group, 0, false);
    assert!(reconcile_toggle_groups(&mut world));
    assert!(on(&world, first));

    world.get_mut::<UiToggleGroup>(group).unwrap().enabled = false;
    assert_eq!(activate_toggle(&mut world, second, ToggleActivation::PointerRelease), [change(second, true)]);
    assert!(on(&world, first) && on(&world, second));
    assert!(!reconcile_toggle_groups(&mut world));
    world.get_mut::<UiToggleGroup>(group).unwrap().enabled = true;
    assert!(reconcile_toggle_groups(&mut world));
    assert!(on(&world, first) && !on(&world, second));

    world.entity_mut(group).insert(SceneActive(false));
    assert_eq!(resolve_toggle_group(&world, first), Ok(Some(group)));
    assert_eq!(set_toggle_on(&mut world, first, false, true), [change(first, false)]);
    assert!(!reconcile_toggle_groups(&mut world));
    assert!(ToggleGroupDiagnostics::default().refresh(&mut world).is_empty());
    world.entity_mut(group).insert(SceneActive(true));
    assert!(reconcile_toggle_groups(&mut world));

    world.entity_mut(first).insert(SceneActive(false));
    assert!(reconcile_toggle_groups(&mut world));
    assert_eq!(toggle_group_members(&mut world, group), [
        ToggleGroupMember { entity: first, is_on: true, active: false },
        ToggleGroupMember { entity: second, is_on: true, active: true },
    ]);
    world.entity_mut(first).insert(SceneActive(true));
    assert!(reconcile_toggle_groups(&mut world));
    assert!(on(&world, first) && !on(&world, second));
    world.get_mut::<UiToggle>(second).unwrap().interactable = false;
    world.despawn(first);
    assert!(reconcile_toggle_groups(&mut world));
    assert!(on(&world, second));
    world.get_mut::<SceneActive>(second_parent).unwrap().0 = false;
    assert!(!reconcile_toggle_groups(&mut world));
    assert!(!toggle_group_members(&mut world, group)[0].active);
}

#[test]
fn toggle_diagnostics_dedupe_by_owner_and_raw_token_until_repaired() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let other_canvas = world.spawn(UiCanvas::default()).id();
    let invalid = world.spawn((ParentEntity(canvas), LocalTransform::default())).id();
    let cross_canvas = group(&mut world, other_canvas);
    let a = toggle(&mut world, canvas, invalid, 0, false);
    let b = toggle(&mut world, canvas, invalid, 1, false);
    let mut diagnostics = ToggleGroupDiagnostics::default();
    let missing_component = InvalidToggleGroup { toggle: a, token: invalid.to_bits(), reason: ToggleGroupError::MissingComponent };
    let both_owners = |issue| {
        let mut expected = [issue, InvalidToggleGroup { toggle: b, ..issue }];
        expected.sort_unstable_by_key(|issue| issue.toggle.to_bits());
        expected
    };
    assert_eq!(diagnostics.refresh(&mut world), both_owners(missing_component));
    assert!(diagnostics.refresh(&mut world).is_empty());
    assert_eq!(set_toggle_on(&mut world, a, true, true), [change(a, true)]);
    assert_eq!(set_toggle_on(&mut world, b, true, true), [change(b, true)]);

    let foreign = RuntimeCanvasEntityBinding::bind(cross_canvas);
    world.get_mut::<UiToggle>(a).unwrap().group = foreign;
    assert_eq!(diagnostics.refresh(&mut world), [InvalidToggleGroup { toggle: a, token: cross_canvas.to_bits(), reason: ToggleGroupError::DifferentCanvas }]);
    world.get_mut::<UiToggle>(a).unwrap().group = RuntimeCanvasEntityBinding::bind(invalid);
    assert!(diagnostics.refresh(&mut world).is_empty());
    world.entity_mut(invalid).insert(UiToggleGroup::default());
    assert!(diagnostics.refresh(&mut world).is_empty());
    assert_eq!(resolve_toggle_group(&world, a), Ok(Some(invalid)));
    world.despawn(invalid);
    let missing = InvalidToggleGroup { reason: ToggleGroupError::Missing, ..missing_component };
    assert_eq!(diagnostics.refresh(&mut world), both_owners(missing));
    world.get_mut::<UiToggle>(a).unwrap().group = RuntimeCanvasEntityBinding::Missing(invalid.to_bits());
    assert!(diagnostics.refresh(&mut world).is_empty());
    world.get_mut::<UiToggle>(a).unwrap().group = RuntimeCanvasEntityBinding::Unassigned;
    assert!(diagnostics.refresh(&mut world).is_empty());
    world.get_mut::<UiToggle>(a).unwrap().group = RuntimeCanvasEntityBinding::Missing(invalid.to_bits());
    assert_eq!(diagnostics.refresh(&mut world), [missing]);
}

#[test]
fn toggle_only_flips_on_routed_click_or_submit_edge() {
    let mut world = World::new();
    let entity = world.spawn(UiToggle::default()).id();
    let edge = ToggleActivation::Confirm { just_pressed: true };
    let held_or_released = ToggleActivation::Confirm { just_pressed: false };
    assert_eq!(activate_toggle(&mut world, entity, ToggleActivation::PointerRelease), [change(entity, true)]);
    assert_eq!(activate_toggle(&mut world, entity, edge), [change(entity, false)]);
    for _ in 0..3 { assert!(activate_toggle(&mut world, entity, held_or_released).is_empty()); }
    assert!(!on(&world, entity));
    assert_eq!(activate_toggle(&mut world, entity, edge), [change(entity, true)]);
    world.get_mut::<UiToggle>(entity).unwrap().interactable = false;
    assert!(activate_toggle(&mut world, entity, edge).is_empty());
    assert!(activate_toggle(&mut world, entity, ToggleActivation::PointerRelease).is_empty());
    assert!(on(&world, entity));
    assert!(set_toggle_on(&mut world, entity, false, false).is_empty());
    assert!(!on(&world, entity));
    world.get_mut::<UiToggle>(entity).unwrap().interactable = true;
    world.entity_mut(entity).insert(SceneActive(false));
    assert!(activate_toggle(&mut world, entity, edge).is_empty());
}

#[test]
fn toggle_tints_use_shared_priority_and_normalize_bad_components() {
    let mut toggle = UiToggle::default();
    for (flags, expected) in [
        ((true, false, false, false), [1.0; 4]),
        ((true, false, false, true), [0.92, 0.95, 1.0, 1.0]),
        ((true, false, true, true), [0.88, 0.94, 1.0, 1.0]),
        ((true, true, true, true), [0.76, 0.80, 0.88, 1.0]),
        ((false, true, true, true), [0.55, 0.55, 0.58, 0.65]),
    ] {
        assert_eq!(toggle_state_tint(&toggle, SelectableVisualState::resolve(flags.0, flags.1, flags.2, flags.3)), expected);
    }
    toggle.focused_color = [f32::NAN, f32::INFINITY, 1.4, -0.1];
    assert_eq!(toggle_state_tint(&toggle, SelectableVisualState::Focused), [0.88, 0.94, 1.0, 0.0]);
}

#[test]
fn toggle_checkmark_and_color_are_frame_overrides() {
    let mut world = World::new();
    let canvas = world.spawn(UiCanvas::default()).id();
    let ancestor = world.spawn((ParentEntity(canvas), RectTransform::default(), UiImage::default())).id();
    let control = world.spawn((ParentEntity(ancestor), UiToggle::default())).id();
    let authored = [0.25, 0.5, 0.75, 0.8];
    let mark = world.spawn((ParentEntity(control), RectTransform::default(), SceneActive(true), UiImage { color: authored, ..Default::default() })).id();
    let background = world.spawn((ParentEntity(control), RectTransform::default(), UiImage { color: authored, ..Default::default() })).id();
    world.entity_mut(control).insert(UiToggle { graphic: RuntimeCanvasEntityBinding::bind(mark), target_graphic: RuntimeCanvasEntityBinding::bind(background), ..Default::default() });
    let frame = layout_frame(&mut world, CanvasViewport::from_target(640, 360, 1.0).into());
    assert!(frame.node(mark).is_some());
    let unchecked = ToggleVisuals::collect(&world, &frame, |_| SelectableVisualState::Focused);
    assert!(unchecked.is_suppressed(mark));
    assert!(!unchecked.is_suppressed(background));
    assert_eq!(unchecked.color_multiplier(background), [0.88, 0.94, 1.0, 1.0]);
    assert_eq!(unchecked.color_multiplier(mark), [1.0; 4]);
    assert_eq!(world.get::<SceneActive>(mark), Some(&SceneActive(true)));

    set_toggle_on(&mut world, control, true, false);
    world.get_mut::<UiToggle>(control).unwrap().interactable = false;
    let disabled = ToggleVisuals::collect(&world, &frame, |_| SelectableVisualState::Focused);
    assert!(!disabled.is_suppressed(mark));
    assert_eq!(disabled.color_multiplier(mark), [0.55, 0.55, 0.58, 0.65]);
    assert_eq!(disabled.color_multiplier(background), [0.55, 0.55, 0.58, 0.65]);
    assert_eq!(world.get::<UiImage>(mark).unwrap().color, authored);
    assert_eq!(world.get::<UiImage>(background).unwrap().color, authored);

    let label = world.spawn((ParentEntity(control), RectTransform::default(), UiText::default())).id();
    let foreign_canvas = world.spawn(UiCanvas::default()).id();
    let foreign_image = world.spawn((ParentEntity(foreign_canvas), RectTransform::default(), UiImage::default())).id();
    world.entity_mut(control).insert(UiToggle { graphic: RuntimeCanvasEntityBinding::bind(ancestor), target_graphic: RuntimeCanvasEntityBinding::bind(foreign_image), ..Default::default() });
    let frame = layout_frame(&mut world, CanvasViewport::from_target(640, 360, 1.0).into());
    let visuals = ToggleVisuals::collect(&world, &frame, |_| SelectableVisualState::Pressed);
    assert!(frame.node(ancestor).is_some());
    assert!(!visuals.is_suppressed(ancestor));
    assert!(!visuals.is_suppressed(label));
    assert_eq!(visuals.color_multiplier(foreign_image), [1.0; 4]);
}

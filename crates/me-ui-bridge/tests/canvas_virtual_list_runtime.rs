use bevy_ecs::prelude::*;
use me_ecs::{ParentEntity, SceneActive, SceneRecordId};
use me_platform::{GamepadButton, GamepadId, GamepadState, KeyCode, MouseButton::Left};
use me_scene::{DropdownOption, NavigationMode, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, SceneName, ScrollRect, TransientSceneEntity, UiButton, UiCanvas, UiDropdown, UiImage, UiInputField, UiNavigation, UiVirtualList, VirtualListRuntimeData, VirtualRowKey, VirtualRowRecord};
use me_ui_bridge::{CanvasCancelReason, CanvasImeEvent, CanvasNavInput, CanvasPointerEvent, CanvasPointerSample, CanvasRuntime, CanvasView, CanvasViewport, CanvasVirtualListScroll, MOUSE_POINTER_ID, PointerAction};

struct Fixture {
    world: World,
    runtime: CanvasRuntime,
    view: CanvasView,
    list: Entity,
    content: Entity,
    template: Entity,
}

impl Fixture {
    fn new(count: u32) -> Self { Self::with_template(count, |_, _| {}).0 }

    fn with_template<T>(count: u32, author: impl FnOnce(&mut World, Entity) -> T) -> (Self, T) {
        let mut world = World::new();
        let canvas = world.spawn(UiCanvas::default()).id();
        let list = world.spawn((ParentEntity(canvas), RectTransform::default())).id();
        let viewport = world.spawn((ParentEntity(list), RectTransform { size_delta: [180.0, 100.0], ..Default::default() }, RectMask2D::default())).id();
        let content = world.spawn((ParentEntity(viewport), RectTransform { anchor_min: [0.0, 1.0], anchor_max: [1.0, 1.0], size_delta: [0.0, 75.0], ..Default::default() })).id();
        let template = world.spawn((ParentEntity(canvas), RectTransform::default(), UiImage::default(), UiButton { interactable: true, ..Default::default() }, SceneActive(false))).id();
        world.entity_mut(list).insert((
            ScrollRect { viewport: Binding::bind(viewport), content: Binding::bind(content), ..Default::default() },
            UiVirtualList { row_template: Binding::bind(template), item_count: count, row_height: 25.0, max_pool_extra: 2, ..Default::default() },
        ));
        let view = CanvasView::new(1, CanvasViewport::from_target(400, 300, 1.0), None);
        let authored = author(&mut world, template);
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        let mut fixture = Self { world, runtime, view, list, content, template };
        fixture.layout();
        (fixture, authored)
    }

    fn layout(&mut self) { self.runtime.layout_frame(&mut self.world, self.view); }

    fn set_keys(&mut self, keys: &[&str]) {
        let items: Vec<_> = keys.iter().map(|key| VirtualRowRecord { key: VirtualRowKey((*key).into()), interactable: true, fields: Default::default() }).collect();
        let key_to_index = items.iter().enumerate().map(|(index, row)| (row.key.clone(), index)).collect();
        self.world.entity_mut(self.list).insert(VirtualListRuntimeData { items, key_to_index, ..Default::default() });
        self.layout();
    }

    fn row(&self, key: &str) -> me_ui_bridge::CanvasVirtualRowIdentity {
        self.runtime.frame().nodes.iter().find_map(|node| {
            self.runtime.frame().virtual_row_identity(&self.world, node.entity).filter(|row| row.key.0 == key)
        }).unwrap()
    }

    fn center(&self, entity: Entity) -> [f32; 2] {
        let rect = self.runtime.frame().clipped_screen_rect(entity).unwrap();
        [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0]
    }

    fn pointer(&mut self, action: PointerAction, position: [f32; 2]) -> CanvasPointerEvent {
        self.runtime.route_pointer(&mut self.world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position: Some(position), time: 1 })
    }

    fn focus_button(&mut self, entity: Entity) {
        let position = self.center(entity);
        self.pointer(PointerAction::Press(Left), position);
        self.pointer(PointerAction::Release(Left), position);
        assert_eq!(self.runtime.focused_entity(), Some(entity));
    }

    fn arrow(&mut self, key: KeyCode) -> Option<Entity> {
        self.runtime.route_nav_input(&mut self.world, &CanvasNavInput {
            keys_just_pressed: vec![key], keys_just_released: vec![key], ..Default::default()
        }).focused_entity
    }

    fn button(&self, key: &str, name: &str) -> Entity {
        let row = self.row(key).row_entity;
        self.runtime.frame().nodes.iter().map(|node| node.entity).find(|&entity| {
            self.world.get::<ParentEntity>(entity).is_some_and(|parent| parent.0 == row)
                && self.world.get::<SceneName>(entity).is_some_and(|candidate| candidate.0 == name)
        }).unwrap()
    }

    fn scroll_offset(&self) -> f32 { self.runtime.virtual_list_state(self.list).unwrap().scroll_offset_y }

    fn input_child(&self, row: Entity, source: Entity) -> Entity {
        let field = self.world.get::<UiNavigation>(row).unwrap().select_on_right.resolve(&self.world).expect("row navigation resolves to its mapped input");
        assert_ne!(field, source, "navigation still targets the authored input");
        assert_eq!(self.world.get::<ParentEntity>(field).map(|parent| parent.0), Some(row));
        assert_eq!(self.world.get::<SceneName>(field).map(|name| name.0.as_str()), Some("Input"));
        assert!(self.world.get::<RectTransform>(field).is_some());
        assert!(self.world.get::<SceneActive>(field).is_none_or(|active| active.0));
        assert!(self.runtime.frame().node(field).is_some(), "cloned input is absent from the Canvas frame");
        field
    }
}

#[test]
fn clamps_and_reconciles_shrinking_list_in_the_same_frame() {
    let mut test = Fixture::new(10_000);
    let authored = *test.world.get::<RectTransform>(test.content).unwrap();
    test.runtime.request_virtual_list_scroll(test.list, CanvasVirtualListScroll::Offset(1_000_000.0));
    test.layout();
    let bottom = test.runtime.virtual_list_state(test.list).unwrap();
    assert_eq!(bottom.scroll_offset_y, 249_900.0);
    assert_eq!(bottom.core_visible, 9996..10_000);
    test.world.get_mut::<UiVirtualList>(test.list).unwrap().item_count = 3;
    test.layout();
    let short = test.runtime.virtual_list_state(test.list).unwrap();
    assert_eq!((short.content_height, short.scroll_offset_y, short.normalized_y), (75.0, 0.0, 1.0));
    assert_eq!(short.core_visible, 0..3);
    assert_eq!(short.active_count, 3);
    assert!(short.pooled_inactive_count <= 2);
    assert_eq!(test.world.get::<RectTransform>(test.content), Some(&authored));
    test.runtime.reset_virtual_lists(&mut test.world);
    assert_eq!(test.world.query::<&TransientSceneEntity>().iter(&test.world).count(), 0);
}

#[test]
fn format_child_text_requires_a_unique_text_name_in_the_row() {
    use me_scene::{UiText, VirtualListRowBinding};

    for (second_name, expected_first) in [("Label", "First"), ("Other", "Row 1 (a)")] {
        let (mut test, authored) = Fixture::with_template(0, |world, template| {
            [("Label", "First"), (second_name, "Second")].map(|(name, text)| {
                world.spawn((ParentEntity(template), SceneName(name.into()), RectTransform::default(),
                    UiText { text: text.into(), ..Default::default() })).id()
            })
        });
        test.world.get_mut::<UiVirtualList>(test.list).unwrap().on_bind_row = VirtualListRowBinding::FormatChildText {
            child_name: "Label".into(), template: "Row {number} ({key})".into(),
        };
        test.set_keys(&["a"]);
        let row = test.row("a").row_entity;
        let mut texts: Vec<_> = test.world.query::<(&ParentEntity, &UiText)>().iter(&test.world)
            .filter(|(parent, _)| parent.0 == row).map(|(_, text)| text.text.as_str()).collect();
        texts.sort_unstable();
        assert_eq!(texts, [expected_first, "Second"]);
        assert_eq!(test.world.get::<UiText>(authored[0]).unwrap().text, "First");
        assert_eq!(test.world.get::<UiText>(authored[1]).unwrap().text, "Second");
    }
}

#[test]
fn stable_key_reorder_keeps_capture_and_releases_only_over_the_original_control() {
    let mut test = Fixture::new(0);
    test.set_keys(&["a", "b", "c"]);
    let a = test.row("a");
    let row = test.runtime.frame().clipped_screen_rect(a.row_entity).unwrap();
    let before = [row.x + row.width / 2.0, row.y + row.height - 1.0];
    test.pointer(PointerAction::Press(Left), before);
    test.set_keys(&["b", "a", "c"]);
    let moved = test.row("a");
    assert_eq!((moved.row_entity, moved.generation, moved.index), (a.row_entity, a.generation, 1));
    let row = test.runtime.frame().clipped_screen_rect(a.row_entity).unwrap();
    let after = [row.x + row.width / 2.0, row.y + 1.0];
    assert!((after[1] - before[1]).abs() < 6.0);
    assert_eq!(test.pointer(PointerAction::Release(Left), after).click.unwrap().button, a.row_entity);
    assert!(test.runtime.take_pointer_cancels().is_empty());

    test.pointer(PointerAction::Press(Left), after);
    test.set_keys(&["a", "b", "c"]);
    assert!(test.pointer(PointerAction::Release(Left), after).click.is_none());
    assert!(test.runtime.take_pointer_cancels().is_empty());
    assert_eq!(test.runtime.virtual_list_state(test.list).unwrap().click_count, 1);
}

#[test]
fn hot_rebind_cancels_once_and_suppresses_the_paired_release() {
    let mut test = Fixture::new(0);
    test.set_keys(&["a", "b", "c"]);
    let a = test.row("a");
    let position = test.center(a.row_entity);
    test.pointer(PointerAction::Press(Left), position);
    test.set_keys(&["new", "b", "c"]);
    let reused = test.row("new");
    assert_eq!((reused.row_entity, reused.generation), (a.row_entity, a.generation + 1));
    let cancels = test.runtime.take_pointer_cancels();
    assert_eq!(cancels.len(), 1);
    assert_eq!(cancels[0].cancel_reason, Some(CanvasCancelReason::RowIdentityStale));
    assert!(test.pointer(PointerAction::Release(Left), position).click.is_none());
    assert_eq!(test.runtime.virtual_list_state(test.list).unwrap().cancel_count, 1);
}

#[test]
fn rebind_restores_committed_text_and_remaps_template_links() {
    let (mut test, input) = Fixture::with_template(0, |world, template| {
        let input = world.spawn((ParentEntity(template), SceneName("Input".into()), RectTransform { size_delta: [100.0, 20.0], ..Default::default() },
            UiInputField { text: "Authored".into(), ..Default::default() })).id();
        world.entity_mut(template).insert(UiNavigation { select_on_right: Binding::bind(input), ..Default::default() });
        input
    });
    test.set_keys(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]);
    let row = test.row("a").row_entity;
    let field = test.input_child(row, input);
    assert!(test.world.get::<TransientSceneEntity>(field).is_some());
    assert!(test.world.get::<SceneRecordId>(field).is_none());
    test.world.get_mut::<UiInputField>(field).unwrap().text = "Committed".into();
    assert!(test.runtime.set_input_focus(&mut test.world, Some(field)));
    test.runtime.route_ime(&mut test.world, CanvasImeEvent::Preedit("temporary", None), 2);
    assert!(test.runtime.input_is_composing());
    test.runtime.request_virtual_list_scroll(test.list, CanvasVirtualListScroll::Offset(150.0));
    test.layout();
    assert!(test.runtime.focused_input().is_none());
    assert!(!test.runtime.input_is_composing() && !test.runtime.nav_ime_request(&test.world).allowed);
    test.runtime.request_virtual_list_scroll(test.list, CanvasVirtualListScroll::Offset(0.0));
    test.layout();
    let field = test.input_child(test.row("a").row_entity, input);
    assert_eq!(test.world.get::<UiInputField>(field).unwrap().text, "Committed");
    assert_eq!(test.world.get::<UiInputField>(input).unwrap().text, "Authored");
}

#[test]
fn cross_row_navigation_preserves_the_control_slot() {
    let (mut test, input) = Fixture::with_template(0, |world, template| {
        let input = world.spawn((ParentEntity(template), SceneName("Input".into()), RectTransform { size_delta: [100.0, 20.0], ..Default::default() },
            UiInputField { text: "Authored".into(), ..Default::default() })).id();
        world.entity_mut(template).insert(UiNavigation { select_on_right: Binding::bind(input), ..Default::default() });
        input
    });
    test.set_keys(&["a", "b", "c", "d", "e", "f"]);
    let field = test.input_child(test.row("d").row_entity, input);
    assert!(test.runtime.set_input_focus(&mut test.world, Some(field)));
    assert!(!test.runtime.input_is_composing());
    let output = test.runtime.route_nav_input(&mut test.world, &CanvasNavInput {
        keys_just_pressed: vec![KeyCode::ArrowDown], keys_just_released: vec![KeyCode::ArrowDown], ..Default::default()
    });
    let expected = test.input_child(test.row("e").row_entity, input);
    let actual = output.focused_entity.unwrap();
    let actual_row = test.runtime.frame().virtual_row_identity(&test.world, actual).unwrap();
    assert_eq!((actual_row.key.0.as_str(), actual), ("e", expected), "source={field:?}, row root={:?}", test.row("e").row_entity);
    assert_eq!(test.runtime.virtual_list_state(test.list).unwrap().scroll_offset_y, 25.0);
}

#[test]
fn keyboard_and_gamepad_cross_rows_and_cancel_stale_submit() {
    let mut test = Fixture::new(0);
    test.set_keys(&["a", "b", "c", "d", "e", "f"]);
    let d = test.row("d").row_entity;
    let position = test.center(d);
    test.pointer(PointerAction::Press(Left), position);
    test.pointer(PointerAction::Release(Left), position);
    let output = test.runtime.route_nav_input(&mut test.world, &CanvasNavInput {
        keys_just_pressed: vec![KeyCode::ArrowDown], keys_just_released: vec![KeyCode::ArrowDown], ..Default::default()
    });
    assert_eq!(output.focused_entity, Some(test.row("e").row_entity));
    assert_eq!(test.runtime.virtual_list_state(test.list).unwrap().scroll_offset_y, 25.0);

    let pad = GamepadId(1);
    let mut dpad = GamepadState::default();
    dpad.update([GamepadButton::DPadDown].into_iter().collect(), Default::default());
    dpad.update(Default::default(), Default::default());
    let output = test.runtime.route_nav_input(&mut test.world, &CanvasNavInput { gamepads: vec![(pad, dpad)], ..Default::default() });
    assert_eq!(output.focused_entity, Some(test.row("f").row_entity));
    assert_eq!(test.runtime.virtual_list_state(test.list).unwrap().scroll_offset_y, 50.0);
    assert!(output.consumption.consumes_gamepad_button(pad, GamepadButton::DPadDown));

    test.runtime.route_nav_input(&mut test.world, &CanvasNavInput { keys_down: vec![KeyCode::Enter], keys_just_pressed: vec![KeyCode::Enter], ..Default::default() });
    test.set_keys(&["a", "b", "c", "d", "e", "replacement"]);
    let output = test.runtime.route_nav_input(&mut test.world, &CanvasNavInput { keys_just_released: vec![KeyCode::Enter], ..Default::default() });
    assert!(output.clicks.is_empty());
    let cancels = test.runtime.take_pointer_cancels();
    assert_eq!(cancels.len(), 1);
    assert_eq!(cancels[0].cancel_reason, Some(CanvasCancelReason::RowIdentityStale));
}

#[test]
fn virtual_list_navigation_moves_within_row_before_wrapping_at_logical_ends() {
    let (mut test, ()) = Fixture::with_template(0, |world, template| {
        world.entity_mut(template).remove::<UiButton>();
        for (name, y) in [("Upper", 6.0), ("Lower", -6.0)] {
            world.spawn((ParentEntity(template), SceneName(name.into()), RectTransform { size_delta: [80.0, 8.0], anchored_position: [0.0, y], ..Default::default() },
                UiImage::default(), UiButton { interactable: true, ..Default::default() }, UiNavigation { mode: NavigationMode::Vertical, wrap_around: true, ..Default::default() }));
        }
    });
    test.set_keys(&["a", "b", "c", "d", "e", "f"]);
    test.focus_button(test.button("d", "Upper"));
    assert_eq!(test.arrow(KeyCode::ArrowDown), Some(test.button("d", "Lower")));
    assert_eq!(test.scroll_offset(), 0.0);

    let pad = GamepadId(1);
    let mut dpad = GamepadState::default();
    dpad.update([GamepadButton::DPadDown].into_iter().collect(), Default::default());
    dpad.update(Default::default(), Default::default());
    let output = test.runtime.route_nav_input(&mut test.world, &CanvasNavInput { gamepads: vec![(pad, dpad)], ..Default::default() });
    assert!(output.consumption.consumes_gamepad_button(pad, GamepadButton::DPadDown));
    assert_eq!(output.focused_entity, Some(test.button("e", "Lower")));
    assert_eq!(test.scroll_offset(), 25.0);
    assert_eq!(test.arrow(KeyCode::ArrowDown), Some(test.button("f", "Lower")));
    assert_eq!(test.scroll_offset(), 50.0);
    assert_eq!(test.arrow(KeyCode::ArrowDown), Some(test.button("a", "Lower")));
    assert_eq!(test.scroll_offset(), 0.0);
    assert_eq!(test.arrow(KeyCode::ArrowUp), Some(test.button("a", "Upper")));
    assert_eq!(test.arrow(KeyCode::ArrowUp), Some(test.button("f", "Upper")));
    assert_eq!(test.scroll_offset(), 50.0);
}

#[test]
fn virtual_list_navigation_automatic_ignores_retained_wrap_setting() {
    let (mut test, ()) = Fixture::with_template(0, |world, template| {
        world.entity_mut(template).insert(UiNavigation { mode: NavigationMode::Automatic, wrap_around: true, ..Default::default() });
    });
    test.set_keys(&["a", "b", "c", "d", "e"]);
    test.runtime.request_virtual_list_scroll(test.list, CanvasVirtualListScroll::Offset(25.0));
    test.layout();
    let e = test.row("e").row_entity;
    test.focus_button(e);
    assert_eq!(test.arrow(KeyCode::ArrowDown), Some(e));
    assert_eq!(test.scroll_offset(), 25.0);
}

#[test]
fn virtual_list_navigation_wraps_from_the_capped_last_row() {
    let limit = me_ui::virtual_list_math::MAX_VIRTUAL_LIST_ITEMS;
    let (mut test, ()) = Fixture::with_template((limit + 1) as u32, |world, template| {
        world.entity_mut(template).insert(UiNavigation { mode: NavigationMode::Vertical, wrap_around: true, ..Default::default() });
    });
    test.runtime.request_virtual_list_scroll(test.list, CanvasVirtualListScroll::Offset(1_000_000_000.0));
    test.layout();
    assert_eq!(test.runtime.virtual_list_state(test.list).unwrap().core_visible.end, limit);
    test.focus_button(test.row(&VirtualRowKey::for_index(limit - 1).0).row_entity);
    assert_eq!(test.arrow(KeyCode::ArrowDown), Some(test.row(&VirtualRowKey::for_index(0).0).row_entity));
    assert_eq!(test.scroll_offset(), 0.0);
}

#[test]
fn virtual_list_navigation_wrap_skips_ineligible_instantiated_controls() {
    let (mut test, ()) = Fixture::with_template(0, |world, template| {
        world.entity_mut(template).insert(UiNavigation { mode: NavigationMode::Vertical, wrap_around: true, ..Default::default() });
    });
    test.set_keys(&["a", "b", "c", "d", "e"]);
    test.runtime.request_virtual_list_scroll(test.list, CanvasVirtualListScroll::Offset(25.0));
    test.layout();
    let (a, b, c, d, e) = (test.row("a").row_entity, test.row("b").row_entity, test.row("c").row_entity, test.row("d").row_entity, test.row("e").row_entity);
    assert!(test.runtime.frame().clipped_screen_rect(a).is_none());
    test.world.get_mut::<UiButton>(a).unwrap().interactable = false;
    test.focus_button(e);
    assert_eq!(test.arrow(KeyCode::ArrowDown), Some(b));
    assert_eq!(test.scroll_offset(), 25.0);
    for target in [b, c, d] { test.world.get_mut::<UiButton>(target).unwrap().interactable = false; }
    test.focus_button(e);
    assert_eq!(test.arrow(KeyCode::ArrowDown), Some(e));
    assert_eq!(test.scroll_offset(), 25.0);
}

#[test]
fn virtual_list_navigation_restores_scroll_and_logical_focus_when_reveal_fails() {
    let (mut test, ()) = Fixture::with_template(0, |world, template| {
        // The button extends into the next row. Keep its background from intercepting the initial click.
        world.entity_mut(template).remove::<(UiButton, UiImage)>();
        world.spawn((ParentEntity(template), SceneName("Below".into()), RectTransform { size_delta: [80.0, 8.0], anchored_position: [0.0, -20.0], ..Default::default() },
            UiImage::default(), UiButton { interactable: true, ..Default::default() }, UiNavigation { mode: NavigationMode::Vertical, wrap_around: true, ..Default::default() }));
    });
    test.set_keys(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]);
    assert!(!test.runtime.virtual_list_state(test.list).unwrap().instantiated.contains(&9));
    test.focus_button(test.button("a", "Below"));
    assert_eq!(test.arrow(KeyCode::ArrowUp), Some(test.button("a", "Below")));
    assert_eq!(test.scroll_offset(), 0.0);
}

#[test]
fn scrolling_out_closes_a_dropdown_before_rebinding_the_row() {
    let mut test = Fixture::new(0);
    test.world.entity_mut(test.template).remove::<UiButton>().insert(UiDropdown {
        options: vec![DropdownOption { text: "A".into(), ..Default::default() }, DropdownOption { text: "B".into(), ..Default::default() }],
        ..Default::default()
    });
    test.set_keys(&["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]);
    let row = test.row("a").row_entity;
    let position = test.center(row);
    test.pointer(PointerAction::Press(Left), position);
    test.pointer(PointerAction::Release(Left), position);
    assert_eq!(test.runtime.open_dropdown().unwrap().host.entity, row);

    test.runtime.request_virtual_list_scroll(test.list, CanvasVirtualListScroll::Offset(150.0));
    test.layout();
    assert!(test.runtime.open_dropdown().is_none());
    assert!(test.runtime.focused_entity().is_none());
}

#[test]
fn edit_preview_creates_only_transient_rows_and_preserves_the_authored_template() {
    let mut test = Fixture::new(0);
    test.runtime = CanvasRuntime::default();
    test.world.get_mut::<UiVirtualList>(test.list).unwrap().item_count = 3;
    test.world.entity_mut(test.template).insert(SceneActive(true));
    test.layout();
    assert_eq!(test.runtime.virtual_list_state(test.list).unwrap().active_count, 3);
    assert_eq!(test.world.query::<&TransientSceneEntity>().iter(&test.world).count(), 3);
    test.runtime.reset_virtual_lists(&mut test.world);
    assert_eq!(test.world.query::<&TransientSceneEntity>().iter(&test.world).count(), 0);
    assert!(test.world.get::<SceneActive>(test.template).unwrap().0);
}

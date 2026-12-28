use super::*;
use crate::{CanvasView, CanvasViewport, layout_frame};
use me_ecs::SceneActive;
use me_platform::MouseButton::Left;
use me_scene::{CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, UiButton, UiCanvas, UiText};

fn view(width: u32, height: u32) -> CanvasView {
    CanvasView::new(7, CanvasViewport::from_target(width, height, 1.0), None)
}

fn overlay(world: &mut World) -> Entity {
    world.spawn((UiCanvas::default(), CanvasScaler {
        scale_mode: CanvasScaleMode::ScaleWithScreenSize, reference_resolution: [1280.0, 720.0], ..Default::default()
    })).id()
}

fn anchored(x: f32, y: f32, width: f32, height: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0],
        size_delta: [width, height], anchored_position: [x, -y], ..Default::default() }
}

fn dropdown(world: &mut World, parent: Entity, rect: RectTransform, items: &[&str]) -> Entity {
    let options = items.iter().map(|text| DropdownOption { text: (*text).into(), ..Default::default() }).collect();
    world.spawn((ParentEntity(parent), rect, UiImage::default(), UiDropdown { options, max_visible_items: 4, ..Default::default() })).id()
}

fn pointer(state: &mut CanvasDropdown, frame: &CanvasFrame, world: &mut World, position: [f32; 2], action: PointerAction) -> DropdownResult {
    state.pointer(frame, world, CanvasPointerSample { pointer_id: 0, position: Some(position), action, time: 0 })
}

fn click(state: &mut CanvasDropdown, frame: &CanvasFrame, world: &mut World, position: [f32; 2]) -> DropdownResult {
    let press = pointer(state, frame, world, position, PointerAction::Press(Left));
    assert!(press.consumed && press.events.is_empty());
    pointer(state, frame, world, position, PointerAction::Release(Left))
}

fn wheel(state: &mut CanvasDropdown, frame: &CanvasFrame, world: &World, position: [f32; 2], dy: f32) -> DropdownResult {
    state.wheel(frame, world, CanvasWheelSample {
        pointer_id: 0, position, delta: CanvasWheelDelta::Lines([0.0, dy]), shift: false, time: 0,
    })
}

#[test]
fn dropdown_escapes_mask_skips_disabled_and_orders_confirmation() {
    for (size, scale) in [([1280, 720], 1.0), ([960, 540], 0.75)] {
        let mut world = World::new();
        let canvas = overlay(&mut world);
        let mask = world.spawn((ParentEntity(canvas), anchored(600.0, 104.0, 260.0, 48.0), RectMask2D::default())).id();
        let host = dropdown(&mut world, mask, anchored(0.0, 0.0, 260.0, 40.0), &["Sword", "Bow", "Staff (Locked)", "Dagger"]);
        world.get_mut::<UiDropdown>(host).unwrap().options[2].interactable = false;
        let frame = layout_frame(&mut world, view(size[0], size[1]));
        let mut state = CanvasDropdown::default();
        let count = world.entities().len();
        let target = |x: f32, y: f32| [x * scale, y * scale];
        assert_eq!(frame.clips().chain(frame.node(host).unwrap().clip_chain).count(), 1);
        assert_eq!(state.open(&frame, &world, host).events, [DropdownEvent::Open { entity: host, placement: PopupPlacement::Below, visible_items: 4, scroll: 0.0 }]);
        assert!(!frame.window_to_local(host, target(730.0, 260.0)).unwrap().in_clip);

        let mut draws = Vec::new();
        state.draw_popup(&frame, canvas, &world, |_, _, _| None, |draw| draws.push(draw));
        let opened = state.opened().unwrap();
        let list_clip = opened.layout.viewport.top_down();
        assert_eq!(draws[0].rect, opened.layout.popup.top_down());
        assert_eq!(draws[0].color, BORDER);
        assert!(matches!(draws[0].primitive, CanvasPrimitive::Solid { corner_radius: 6.0 }));
        assert_eq!(draws[1].color, [0.11, 0.13, 0.18, 0.98]);
        assert!(draws[2..].iter().all(|draw| draw.clip == list_clip));
        let label = draws.iter().find(|draw| matches!(draw.primitive, CanvasPrimitive::Text { text: "Staff (Locked)", .. })).unwrap();
        assert_eq!(label.color, DISABLED_TEXT);
        let [x, y, w, h] = [draws[0].rect.x, draws[0].rect.y, draws[0].rect.width, draws[0].rect.height];
        let mut projected = false;
        let root = frame.root(canvas).unwrap();
        project_popup_quad(root, OrderedQuad::solid([x, y, w, h], BORDER, 6.0, Some([x, y, w, h])), None, &[popup_root_clip(root)], |_| projected = true);
        assert!(projected);
        drop(draws);

        let disabled = click(&mut state, &frame, &mut world, target(730.0, 228.0));
        assert!(disabled.consumed && disabled.events.is_empty());
        assert_eq!(state.opened().unwrap().highlighted_index, Some(0));
        let selected = click(&mut state, &frame, &mut world, target(730.0, 260.0));
        assert_eq!(selected.events, [DropdownEvent::ValueChanged { entity: host, value: 3 }, DropdownEvent::Closed { entity: host }]);
        assert_eq!(selected.focus, Some(host));
        assert_eq!(world.get::<UiDropdown>(host).unwrap().value, 3);
        assert!(state.opened().is_none());
        state.open(&frame, &world, host);
        assert!(state.navigate(&frame, &mut world, DropdownNav::Move(NavMove::Up)).events.is_empty());
        assert_eq!(state.opened().unwrap().highlighted_index, Some(1));
        assert_eq!(world.entities().len(), count);
    }
}

#[test]
fn dropdown_blocker_owns_press_move_and_release_below_other_widgets() {
    let mut world = World::new();
    let canvas = overlay(&mut world);
    let host = dropdown(&mut world, canvas, anchored(600.0, 104.0, 260.0, 40.0), &["Sword", "Bow"]);
    let under = world.spawn((ParentEntity(canvas), anchored(895.0, 200.0, 48.0, 40.0), UiImage::default(), UiButton::default())).id();
    let frame = layout_frame(&mut world, view(1280, 720));
    let mut state = CanvasDropdown::default();
    let outside = [910.0, 220.0];
    assert_eq!(frame.hit_test(outside).unwrap().button, Some(under));
    state.open(&frame, &world, host);
    assert!(wheel(&mut state, &frame, &world, outside, -1.0).consumed);
    let press = pointer(&mut state, &frame, &mut world, outside, PointerAction::Press(Left));
    assert!(press.consumed);
    assert_eq!(press.focus, Some(host));
    assert_eq!(press.events, [DropdownEvent::Closed { entity: host }]);
    assert!(pointer(&mut state, &frame, &mut world, outside, PointerAction::Move).consumed);
    assert!(pointer(&mut state, &frame, &mut world, outside, PointerAction::Press(Left)).consumed);
    let release = pointer(&mut state, &frame, &mut world, outside, PointerAction::Release(Left));
    assert!(release.consumed && release.events.is_empty());
    assert!(!pointer(&mut state, &frame, &mut world, outside, PointerAction::Press(Left)).consumed);
}

#[test]
fn dropdown_flips_scrolls_and_keeps_key_selection_on_screen() {
    let mut world = World::new();
    let canvas = overlay(&mut world);
    let host = dropdown(&mut world, canvas, anchored(600.0, 640.0, 260.0, 40.0),
        &["Res_0", "Res_1", "Res_2", "Res_3", "Res_4", "Res_5", "Res_6", "Res_7", "Res_8", "Res_9"]);
    let frame = layout_frame(&mut world, view(1280, 720));
    let mut state = CanvasDropdown::default();
    let status = |scroll| DropdownEvent::Open { entity: host, placement: PopupPlacement::Above, visible_items: 4, scroll };
    assert_eq!(state.open(&frame, &world, host).events, [status(0.0)]);
    let layout = state.opened().unwrap().layout;
    assert_eq!(layout.popup, CanvasRect { min: [600.0, 80.0], max: [860.0, 216.0] });
    assert_eq!(layout.max_scroll, 192.0);
    assert_eq!(layout.scrollbar.unwrap().size().x, 8.0);
    assert_eq!(layout.scroll_thumb(0.0).unwrap().max[1], layout.scrollbar.unwrap().max[1]);
    assert_eq!(layout.scroll_thumb(192.0).unwrap().min[1], layout.scrollbar.unwrap().min[1]);
    assert_eq!(wheel(&mut state, &frame, &world, [730.0, 572.0], -10.0).events, [status(192.0)]);
    assert_eq!(state.opened().unwrap().layout.visible_items(192.0), 6..10);
    let mut track_parts = 0;
    state.draw_popup(&frame, canvas, &world, |_, _, _| None, |draw| {
        if draw.clip == layout.scrollbar.unwrap().top_down() {
            assert!(matches!(draw.primitive, CanvasPrimitive::Solid { corner_radius: 0.0 }));
            track_parts += 1;
        }
    });
    assert_eq!(track_parts, 2);
    assert_eq!(wheel(&mut state, &frame, &world, [730.0, 572.0], 10.0).events, [status(0.0)]);
    let cancel = state.navigate(&frame, &mut world, DropdownNav::Cancel);
    assert!(cancel.consumed && cancel.cancel_consumed);
    assert_eq!(cancel.events, [DropdownEvent::Closed { entity: host }]);
    assert_eq!(cancel.focus, Some(host));
    assert_eq!(state.open(&frame, &world, host).events, [status(0.0)]);
    for (index, scroll) in [0.0, 0.0, 0.0, 32.0, 64.0, 96.0, 128.0].into_iter().enumerate() {
        let moved = state.navigate(&frame, &mut world, DropdownNav::Move(NavMove::Down));
        assert!(moved.consumed);
        assert_eq!(state.opened().unwrap().highlighted_index, Some(index + 1));
        assert_eq!(state.opened().unwrap().scroll_offset, scroll);
        if scroll > 0.0 { assert_eq!(moved.events, [status(scroll)]); } else { assert!(moved.events.is_empty()); }
    }
    let confirmed = state.navigate(&frame, &mut world, DropdownNav::Confirm);
    assert_eq!(confirmed.events, [DropdownEvent::ValueChanged { entity: host, value: 7 }, DropdownEvent::Closed { entity: host }]);
}

#[test]
fn dropdown_same_selection_tab_and_all_disabled_are_consumed_as_specified() {
    let mut world = World::new();
    let canvas = overlay(&mut world);
    let host = dropdown(&mut world, canvas, anchored(80.0, 100.0, 120.0, 40.0), &["A", "Locked", "C"]);
    world.get_mut::<UiDropdown>(host).unwrap().options[1].interactable = false;
    let frame = layout_frame(&mut world, view(1280, 720));
    let mut state = CanvasDropdown::default();
    state.open(&frame, &world, host);
    let same = state.navigate(&frame, &mut world, DropdownNav::Confirm);
    assert_eq!(same.events, [DropdownEvent::Closed { entity: host }]);
    assert!(same.consumed);
    world.get_mut::<UiDropdown>(host).unwrap().value = 1;
    state.open(&frame, &world, host);
    assert_eq!(state.opened().unwrap().highlighted_index, Some(2));
    assert!(state.navigate(&frame, &mut world, DropdownNav::Move(NavMove::Right)).consumed);
    assert!(state.navigate(&frame, &mut world, DropdownNav::Move(NavMove::Down)).consumed);
    assert_eq!(state.opened().unwrap().highlighted_index, Some(2));
    state.navigate(&frame, &mut world, DropdownNav::Home);
    assert_eq!(state.opened().unwrap().highlighted_index, Some(0));
    state.navigate(&frame, &mut world, DropdownNav::End);
    assert_eq!(state.opened().unwrap().highlighted_index, Some(2));
    for move_by_tab in [NavMove::Next, NavMove::Prev] {
        state.open(&frame, &world, host);
        let tab = state.navigate(&frame, &mut world, DropdownNav::Move(move_by_tab));
        assert!(!tab.consumed && !tab.cancel_consumed);
        assert_eq!(tab.focus, Some(host));
        assert_eq!(tab.events, [DropdownEvent::Closed { entity: host }]);
    }
    world.get_mut::<UiDropdown>(host).unwrap().options.iter_mut().for_each(|option| option.interactable = false);
    state.open(&frame, &world, host);
    assert_eq!(state.opened().unwrap().highlighted_index, None);
    let no_choice = state.navigate(&frame, &mut world, DropdownNav::Confirm);
    assert!(no_choice.consumed && no_choice.events.is_empty());
    assert!(state.opened().is_some());
    assert_eq!(world.get::<UiDropdown>(host).unwrap().value, 1);
}

#[test]
fn dropdown_reconciles_resize_full_clip_inactive_empty_and_removed_hosts() {
    let mut world = World::new();
    let canvas = overlay(&mut world);
    let parent = world.spawn((ParentEntity(canvas), anchored(20.0, 20.0, 240.0, 68.0), RectMask2D::default(), SceneActive(true))).id();
    let host = dropdown(&mut world, parent, anchored(0.0, 0.0, 160.0, 40.0), &["A", "B"]);
    let original = layout_frame(&mut world, view(1280, 720));
    let mut state = CanvasDropdown::default();
    state.open(&original, &world, host);
    let before = *state.opened().unwrap();
    world.get_mut::<RectTransform>(parent).unwrap().anchored_position[0] += 8.0;
    let resized = layout_frame(&mut world, view(960, 540));
    assert!(state.reconcile(&resized, &world).events.is_empty());
    let after = state.opened().unwrap().layout.popup;
    assert_eq!(after.min[0], before.layout.popup.min[0] + 8.0);
    let zero = layout_frame(&mut world, view(0, 0));
    let closed = [DropdownEvent::Closed { entity: host }];
    let invalidated = state.reconcile(&zero, &world);
    assert_eq!(invalidated.events, closed);
    assert!(invalidated.focus.is_none() && !invalidated.consumed);
    assert!(!pointer(&mut state, &resized, &mut world, [300.0, 300.0], PointerAction::Press(Left)).consumed);

    state.open(&resized, &world, host);
    world.get_mut::<RectTransform>(host).unwrap().anchored_position[1] = -80.0;
    let clipped = layout_frame(&mut world, view(960, 540));
    assert!(clipped.clipped_screen_rect(host).is_none());
    assert_eq!(state.reconcile(&clipped, &world).events, closed);
    world.get_mut::<RectTransform>(host).unwrap().anchored_position[1] = 0.0;

    state.open(&resized, &world, host);
    world.get_mut::<SceneActive>(parent).unwrap().0 = false;
    assert_eq!(state.reconcile(&resized, &world).events, closed);
    world.get_mut::<SceneActive>(parent).unwrap().0 = true;
    state.open(&resized, &world, host);
    world.get_mut::<UiDropdown>(host).unwrap().interactable = false;
    assert_eq!(state.reconcile(&resized, &world).events, closed);
    world.get_mut::<UiDropdown>(host).unwrap().interactable = true;
    state.open(&resized, &world, host);
    world.get_mut::<UiDropdown>(host).unwrap().options.clear();
    assert_eq!(state.reconcile(&resized, &world).events, closed);
    world.get_mut::<UiDropdown>(host).unwrap().options.push(DropdownOption::default());
    state.open(&resized, &world, host);
    world.entity_mut(host).remove::<UiDropdown>();
    assert_eq!(state.reconcile(&resized, &world).events, closed);
}

#[test]
fn dropdown_caption_and_arrow_are_non_destructive_and_empty_consumes_confirm() {
    let mut world = World::new();
    let canvas = overlay(&mut world);
    let host = dropdown(&mut world, canvas, anchored(80.0, 100.0, 200.0, 40.0), &[]);
    let caption = world.spawn((ParentEntity(host), UiText { text: "authored".into(), ..Default::default() })).id();
    let image = world.spawn((ParentEntity(host), SceneActive(true), UiImage { sprite_path: "authored.png".into(), ..Default::default() })).id();
    let arrow = world.spawn((ParentEntity(host), SceneName("Arrow".into()), UiImage::default())).id();
    {
        let mut control = world.get_mut::<UiDropdown>(host).unwrap();
        control.placeholder_text = "No Saves".into();
        control.caption_text = Binding::bind(caption);
        control.caption_image = Binding::bind(image);
        control.target_graphic = Binding::bind(host);
    }
    let mut state = CanvasDropdown::default();
    let frame = layout_frame(&mut world, view(1280, 720));
    let empty = state.open(&frame, &world, host);
    assert!(empty.consumed && empty.events.is_empty());
    let visuals = state.visual_overrides(&frame, &world, |_| SelectableVisualState::Focused);
    assert_eq!(visuals[&caption].text, Some("No Saves"));
    assert!(matches!(visuals[&image].image, Some(DropdownCaptionImage::Hidden)));
    assert_eq!(visuals[&arrow].arrow, Some("▼"));
    assert_eq!(visuals[&host].tint, Some(world.get::<UiDropdown>(host).unwrap().focused_color));

    world.get_mut::<UiDropdown>(host).unwrap().options.push(DropdownOption { text: "Selected".into(), sprite_path: "icons.png".into(), sprite_slice_id: 42, ..Default::default() });
    state.open(&frame, &world, host);
    let visuals = state.visual_overrides(&frame, &world, |_| SelectableVisualState::Focused);
    assert_eq!(visuals[&caption].text, Some("Selected"));
    assert!(matches!(visuals[&image].image, Some(DropdownCaptionImage::Sprite(option)) if option.sprite_slice_id == 42));
    assert_eq!(visuals[&arrow].arrow, Some("▲"));
    assert_eq!(visuals[&host].tint, Some(world.get::<UiDropdown>(host).unwrap().pressed_color));
    let mut slice = None;
    state.draw_popup(&frame, canvas, &world, |_, path, id| { assert_eq!(path, "icons.png"); slice = Some(id); None }, |_| {});
    assert_eq!(slice, Some(42));
    assert_eq!(world.get::<UiText>(caption).unwrap().text, "authored");
    assert_eq!(world.get::<UiImage>(image).unwrap().sprite_path, "authored.png");
    assert!(world.get::<SceneActive>(image).unwrap().0);
    assert_eq!(world.get::<UiImage>(host).unwrap().color, [1.0; 4]);
}

#[test]
fn dropdown_pause_preserves_popup_and_focus_loss_or_stop_resets_it() {
    let mut world = World::new();
    let canvas = overlay(&mut world);
    let host = dropdown(&mut world, canvas, anchored(40.0, 30.0, 180.0, 40.0), &["A", "B"]);
    let frame = layout_frame(&mut world, view(1280, 720));
    let mut state = CanvasDropdown::default();
    state.open(&frame, &world, host);
    state.set_paused(true);
    assert!(state.navigate(&frame, &mut world, DropdownNav::Cancel).events.is_empty());
    assert!(pointer(&mut state, &frame, &mut world, [300.0, 300.0], PointerAction::Press(Left)).consumed);
    assert!(state.reconcile(&frame, &world).events.is_empty());
    assert_eq!(state.opened().unwrap().highlighted_index, Some(0));
    assert_eq!(state.reset().events, [DropdownEvent::Closed { entity: host }]);
    assert!(state.opened().is_none());
    assert!(!pointer(&mut state, &frame, &mut world, [300.0, 300.0], PointerAction::Release(Left)).consumed);
    assert!(state.open(&frame, &world, host).focus.is_some());
}

#[test]
fn dropdown_geometry_clamps_narrow_and_short_roots_and_clips_partial_rows() {
    let bounds = CanvasRect { min: [-10.0, -20.0], max: [40.0, 42.0] };
    let host = CanvasRect { min: [33.0, 0.0], max: [53.0, 22.0] };
    let layout = DropdownLayout::solve(bounds, host, 8, 4, 32.0).unwrap();
    assert_eq!(layout.placement, PopupPlacement::Below);
    assert_eq!(layout.popup, CanvasRect { min: [-10.0, -20.0], max: [40.0, 20.0] });
    assert_eq!(layout.visible_items(16.0), 0..2);
    assert!(layout.hit_item(Vec2::new(0.0, 17.0), 16.0).is_none());
    assert_eq!(layout.hit_item(Vec2::new(0.0, 15.0), 16.0), Some(0));
    assert_eq!(layout.hit_item(Vec2::new(0.0, -14.0), 16.0), Some(1));
    assert!(layout.hit_item(Vec2::new(33.0, 0.0), 16.0).is_none());
    assert!(DropdownLayout::solve(bounds, host, 0, 4, 32.0).is_none());
}

#[test]
fn dropdown_image_fill_draw_and_hit_use_the_same_plane_in_all_render_modes() {
    use me_app::{App, CorePlugin};
    use me_base::{ImageFillConfig, ImageFillMethod};
    use me_render::{ExtractedScene, RenderPlugin};
    use me_scene::{CanvasRenderMode, restore_scene_snapshot};
    use me_scene_importer::load_scene_ron;
    use std::path::Path;

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-render-modes/scenes/Main.mscene.ron");
    let entities = restore_scene_snapshot(&mut app.world, &load_scene_ron(&path).unwrap());
    app.tick(0.0);
    for (id, mode) in [(23, CanvasRenderMode::WorldSpace), (41, CanvasRenderMode::ScreenSpaceCamera), (51, CanvasRenderMode::ScreenSpaceOverlay)] {
        let host = entities[&id];
        let viewport = CanvasViewport::from_target(1280, 720, 1.0);
        let view = CanvasView::from_extracted(2, viewport, app.world.resource::<ExtractedScene>(), 4096);
        let caption = app.world.spawn((ParentEntity(host), UiImage {
            draw_mode: SpriteDrawMode::Filled, preserve_aspect: true,
            fill: ImageFillConfig { method: ImageFillMethod::Radial90, origin: 1, amount: 0.5, clockwise: true }, ..Default::default()
        })).id();
        app.world.entity_mut(host).insert(UiDropdown {
            caption_image: Binding::bind(caption),
            options: vec![DropdownOption::default(), DropdownOption { sprite_path: "icons.png".into(), sprite_slice_id: 42, ..Default::default() }],
            ..Default::default()
        });
        let frame = layout_frame(&mut app.world, view);
        let mut state = CanvasDropdown::default();
        assert!(state.open(&frame, &app.world, host).focus.is_some(), "{mode:?}");
        assert!(state.navigate(&frame, &mut app.world, DropdownNav::Move(NavMove::Down)).consumed);
        let opened = state.opened().unwrap();
        let root = frame.root(opened.host.canvas).unwrap();
        assert_eq!(root.mode, mode);
        let row = opened.layout.row(1, opened.scroll_offset);
        let point = Vec2::from_array(row.min) + row.size() * 0.5;
        let position = viewport.target_to_window(frame.project_plane(root.entity, point.to_array()).unwrap()).unwrap();
        let rect = row.top_down();
        let list = opened.layout.viewport.top_down();
        let quad = OrderedQuad::solid([rect.x, rect.y, rect.width, rect.height], HIGHLIGHT, 0.0, Some([list.x, list.y, list.width, list.height]));
        let mut projected = false;
        project_popup_quad(root, quad, None, &[popup_root_clip(root)], |_| projected = true);
        assert!(projected, "{mode:?}");
        let mut icons = 0;
        state.draw_popup(&frame, root.entity, &app.world, |_, path, id| {
            assert_eq!((path, id), ("icons.png", 42));
            None
        }, |draw| {
            if draw.sprite_slice_id != 42 { return; }
            assert!(matches!(draw.primitive, CanvasPrimitive::MissingSprite));
            let r = draw.rect;
            let clip = draw.clip;
            let quad = OrderedQuad::missing_sprite([r.x, r.y, r.width, r.height], Some([clip.x, clip.y, clip.width, clip.height]));
            let sectors = draw.sectors.as_ref().unwrap();
            assert_eq!(sectors.iter().next().unwrap().as_slice(), [Vec2::ZERO, Vec2::X, Vec2::ONE]);
            project_popup_quad(root, quad, Some(sectors), &[popup_root_clip(root)], |_| icons += 1);
        });
        assert_eq!(icons, 1, "{mode:?}");
        app.world.get_mut::<UiImage>(caption).unwrap().fill.amount = 0.0;
        state.draw_popup(&frame, root.entity, &app.world, |_, _, _| None, |draw| assert_eq!(draw.sprite_slice_id, 0));
        let selected = click(&mut state, &frame, &mut app.world, position);
        assert_eq!(selected.events, [DropdownEvent::ValueChanged { entity: host, value: 1 }, DropdownEvent::Closed { entity: host }], "{mode:?}");
    }
}

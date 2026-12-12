//! Visible controls for the CMT-U replay cases.

use super::*;
use me_scene::{FloatValueBinding, RectMask2D, RuntimeCanvasEntityBinding as Binding, UiScrollbar, UiText, UiTextAlignH};

const TRACK: [f32; 4] = [0.16, 0.22, 0.31, 1.0];
const FILL: [f32; 4] = [0.17, 0.56, 0.77, 1.0];
const HANDLE: [f32; 4] = [0.86, 0.93, 1.0, 1.0];

pub(super) struct SliderGraphics { fill: Entity, handle: Entity, readout: Entity }

impl SliderGraphics {
    pub(super) fn readout<'a>(&self, world: &'a World) -> Option<&'a str> { world.get::<UiText>(self.readout).map(|text| text.text.as_str()) }
}

pub(super) fn spawn(world: &mut World, root: Entity, layout: Layout, nodes: &mut BTreeMap<&'static str, Entity>) -> BTreeMap<&'static str, SliderGraphics> {
    for (index, (name, x)) in [("A", 80.0), ("B", 480.0)].into_iter().enumerate() {
        nodes.insert(name, button(world, root, index as u32, name, [x, 40.0, 128.0, 64.0]));
    }
    let left_content = scroll(world, root, 4, 60.0, ("S", "X", "SBar"), nodes);
    scroll(world, root, 5, 460.0, ("T", "Y", "TBar"), nodes);
    let (left_parent, left_rect) = if layout == Layout::UeNestedSlider { (left_content, [22.0, 276.0, 160.0, 24.0]) }
        else { (root, [80.0, 132.0, 160.0, 24.0]) };
    [("L", "L readout", left_parent, left_rect), ("M", "M readout", root, [480.0, 132.0, 160.0, 24.0])].into_iter().enumerate()
        .map(|(index, (name, readout_name, parent, rect))| {
            let (entity, graphics) = slider(world, parent, index as u32 + 2, name, readout_name, rect);
            nodes.insert(name, entity);
            (name, graphics)
        }).collect()
}

fn button(world: &mut World, parent: Entity, index: u32, name: &str, rect: [f32; 4]) -> Entity {
    let button = world.spawn((ParentEntity(parent), SiblingIndex(index), rect_transform(rect), SceneName(name.into()), UiButton::default(),
        UiImage { color: [0.18, 0.41, 0.68, 1.0], corner_radius: 7.0, ..Default::default() })).id();
    world.spawn((ParentEntity(button), rect_transform([0.0, 0.0, rect[2], rect[3]]), label(name.into(), 24.0)));
    button
}

fn label(text: String, font_size: f32) -> UiText {
    UiText { text, font_size, h_align: UiTextAlignH::Center, wrap: false, ..Default::default() }
}

fn slider(world: &mut World, parent: Entity, index: u32, name: &str, readout_name: &str, rect: [f32; 4]) -> (Entity, SliderGraphics) {
    let owner = world.spawn((ParentEntity(parent), SiblingIndex(index), rect_transform(rect), SceneName(name.into()), UiImage { color: TRACK, ..Default::default() })).id();
    let fill = world.spawn((ParentEntity(owner), SiblingIndex(0), RectTransform { size_delta: [0.0, -12.0], ..Default::default() },
        UiImage { color: FILL, raycast_target: false, ..Default::default() })).id();
    let handle = world.spawn((ParentEntity(owner), SiblingIndex(1), RectTransform { size_delta: [18.0, -4.0], ..Default::default() },
        UiImage { color: HANDLE, raycast_target: false, ..Default::default() })).id();
    let prefix = format!("{name}  ");
    let readout = world.spawn((ParentEntity(owner), SiblingIndex(2), rect_transform([0.0, -23.0, rect[2], 22.0]),
        SceneName(readout_name.into()), label(format!("{prefix}0.500"), 17.0))).id();
    world.entity_mut(owner).insert(UiSlider { value: 0.5, fill_rect: Binding::bind(fill), handle_rect: Binding::bind(handle), target_graphic: Binding::bind(handle),
        on_value_changed: FloatValueBinding::SyncText { target_name: readout_name.into(), prefix, decimals: 3 }, ..Default::default() });
    (owner, SliderGraphics { fill, handle, readout })
}

fn scroll(world: &mut World, root: Entity, index: u32, x: f32, (name, child, bar_name): (&'static str, &'static str, &'static str),
    nodes: &mut BTreeMap<&'static str, Entity>) -> Entity {
    let view = world.spawn((ParentEntity(root), SiblingIndex(index), rect_transform([x, 205.0, 280.0, 220.0]), RectMask2D::default(),
        SceneName(name.into()), UiImage { color: TRACK, ..Default::default() })).id();
    let content = world.spawn((ParentEntity(view), SiblingIndex(0), rect_transform([0.0, 0.0, 280.0, 440.0]))).id();
    for (index, text) in ["01", "02", "03", "04", "05", "06", "07", "08"].into_iter().enumerate() {
        world.spawn((ParentEntity(content), rect_transform([220.0, 10.0 + 55.0 * index as f32, 34.0, 34.0]), label(text.into(), 14.0)));
    }
    let button = button(world, content, 0, child, [22.0, 150.0, 190.0, 110.0]);
    world.spawn((ParentEntity(root), rect_transform([x, 179.0, 280.0, 24.0]), label(name.into(), 17.0)));
    let bar = world.spawn((ParentEntity(view), SiblingIndex(1), rect_transform([261.0, 0.0, 19.0, 220.0]), SceneName(bar_name.into()),
        UiImage { color: [0.10, 0.14, 0.21, 1.0], ..Default::default() })).id();
    let handle = world.spawn((ParentEntity(bar), rect_transform([2.0, 0.0, 15.0, 220.0]), UiImage { color: HANDLE, ..Default::default() })).id();
    world.entity_mut(view).insert(ScrollRect { content: Binding::bind(content), normalized_position: [0.0, 0.5], ..Default::default() });
    world.entity_mut(bar).insert(UiScrollbar { handle_rect: Binding::bind(handle), scroll_rect: Binding::bind(view), ..Default::default() });
    nodes.extend([(name, view), (child, button), (bar_name, bar)]);
    content
}

pub(super) fn observe(replay: &Replay) -> Value {
    let runtime = &replay.runtime;
    let world = &replay.world;
    let frame = runtime.frame();
    let rect = |entity| frame.clipped_screen_rect(entity).map(|r| [r.x, r.y, r.width, r.height]);
    let visuals = replay.nodes.iter().filter(|(_, entity)| world.get::<ScrollRect>(**entity).is_none())
        .map(|(&name, &entity)| (name, format!("{:?}", runtime.selectable_visual_state(world, entity)))).collect::<BTreeMap<_, _>>();
    let clicks = replay.nodes.iter().filter(|(_, entity)| world.get::<UiButton>(**entity).is_some())
        .map(|(&name, &entity)| (name, runtime.click_count(entity))).collect::<BTreeMap<_, _>>();
    let sliders = replay.sliders.iter().map(|(&name, parts)| (name, json!({
        "value": world.get::<UiSlider>(replay.nodes[name]).map(|slider| slider.value), "readout": parts.readout(world),
        "handleRect": rect(parts.handle), "fillRect": rect(parts.fill), "writer": runtime.slider_writer(replay.nodes[name]).and_then(|id| replay.pointer(id)),
    }))).collect::<BTreeMap<_, _>>();
    let scrolls = [ ("S", "SBar"), ("T", "TBar") ].into_iter().map(|(name, bar)| {
        let entity = replay.nodes[name];
        let writer = replay.ids.keys().copied().chain([MOUSE_POINTER_ID]).find(|&id| runtime.active_scroll_drag(id).is_some_and(|receiver| receiver.entity == entity));
        (name, json!({"offset": runtime.scroll_status(world, entity).map(|status| status.offset), "writer": writer.and_then(|id| replay.pointer(id)),
            "scrollbarProgress": frame.scrollbar_status(replay.nodes[bar]).map(|status| status.progress)}))
    }).collect::<BTreeMap<_, _>>();
    let captures = replay.ids.keys().copied().chain([MOUSE_POINTER_ID]).filter_map(|id|
        Some((replay.pointer(id)?, replay.name(runtime.pointer_capture(id)?.entity)?))).collect::<BTreeMap<_, _>>();
    json!({"visuals": visuals, "captures": captures, "clicks": clicks, "sliders": sliders, "scrolls": scrolls,
        "sliderChanges": runtime.standard.slider_and_toggle_counts().0, "submit": runtime.nav.submit.and_then(|submit| replay.name(submit.entity))})
}

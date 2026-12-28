//! Per-view Dropdown modal input and root-plane draw extraction.

use crate::canvas_draw::project_quad;
use crate::canvas_image_fill::filled_image;
use crate::canvas_projection::bounds;
use crate::{CanvasFrame, CanvasPointerSample, CanvasPrimitive, CanvasReceiver, CanvasRoot, CanvasSprite, CanvasWheelDelta, CanvasWheelSample};
use bevy_ecs::prelude::*;
use me_base::{AssetGuid, Mat4, SpriteDrawMode, UnitPolygonList, Vec2, Vec3};
use me_ecs::ParentEntity;
use me_gpu::{OrderedQuad, OrientedClip, ProjectedQuad};
use me_platform::{MouseButton, NavMove};
use me_scene::{DROPDOWN_MAX_OPTIONS, DropdownOption, SceneName, UiCanvas, UiDropdown, UiImage, normalize_state_color};
use me_ui::dropdown_layout::{DropdownLayout, PopupPlacement};
use me_ui::pointer::{PointerAction, SelectableVisualState};
use me_ui::rect_layout::{CanvasRect, contains_pixel, contain_aspect, intersect_rect};
use me_ui::{CanvasTextLayout, TextAlign, TextAlignV, UiRect};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DropdownEvent {
    /// The runtime value already changed. Dispatch value bindings and script callbacks in this order.
    ValueChanged { entity: Entity, value: i32 },
    Open { entity: Entity, placement: PopupPlacement, visible_items: usize, scroll: f64 },
    Closed { entity: Entity },
}

#[derive(Debug, Default)]
pub struct DropdownResult {
    pub consumed: bool,
    pub cancel_consumed: bool,
    /// Focus to keep or restore before dispatching events. Invalidations defer to shared focus recovery.
    pub focus: Option<Entity>,
    pub events: Vec<DropdownEvent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropdownNav {
    Move(NavMove),
    Home,
    End,
    /// Confirm and Cancel are physical press edges. Shared input owns repeats and release filtering.
    Confirm,
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub struct OpenDropdownState {
    pub host: CanvasReceiver,
    pub layout: DropdownLayout,
    pub highlighted_index: Option<usize>,
    pub scroll_offset: f64,
    view_id: u64,
}

impl OpenDropdownState {
    fn ensure_highlight_visible(&mut self) {
        if let Some(index) = self.highlighted_index {
            self.scroll_offset = self.layout.ensure_item_visible(self.scroll_offset, index);
        }
    }

    fn status(self) -> DropdownEvent {
        DropdownEvent::Open { entity: self.host.entity, placement: self.layout.placement,
            visible_items: self.layout.visible_items(self.scroll_offset).len(), scroll: self.scroll_offset }
    }
}

#[derive(Default)]
pub struct CanvasDropdown {
    open_dropdown: Option<OpenDropdownState>,
    /// A modal press owns its matching release even when it closes the popup.
    presses: HashMap<(u64, MouseButton), Option<usize>>,
    paused: bool,
}

impl CanvasDropdown {
    pub fn opened(&self) -> Option<&OpenDropdownState> { self.open_dropdown.as_ref() }

    pub(crate) fn capture_press(&self, id: u64) -> Option<CanvasReceiver> {
        let state = self.open_dropdown?;
        self.presses.contains_key(&(id, MouseButton::Left)).then_some(state.host)
    }

    pub(crate) fn cancel_pointer(&mut self, id: u64) { self.presses.retain(|&(pointer, _), _| pointer != id); }

    /// Called for the focused control's Confirm edge or a completed host click after normal hit routing.
    pub fn open(&mut self, frame: &CanvasFrame, world: &World, entity: Entity) -> DropdownResult {
        let Some(control) = world.get::<UiDropdown>(entity).filter(|control| control.interactable) else { return DropdownResult::default(); };
        let mut result = DropdownResult { consumed: true, ..Default::default() };
        if self.paused || self.open_dropdown.is_some() { return result; }
        let Some(node) = frame.node(entity) else { return result; };
        let host = CanvasReceiver { entity, canvas: node.canvas };
        let Some(layout) = popup_layout(frame, world, host, control) else { return result; };
        let Some(view) = frame.view() else { return result; };
        let mut state = OpenDropdownState {
            host, layout, highlighted_index: initial_highlight(control), scroll_offset: 0.0, view_id: view.id,
        };
        state.ensure_highlight_visible();
        result.focus = Some(entity);
        result.events.push(state.status());
        self.open_dropdown = Some(state);
        result
    }

    /// Run on the final layout each frame, before shared focus recovery and modal input.
    pub fn reconcile(&mut self, frame: &CanvasFrame, world: &World) -> DropdownResult {
        let Some(state) = self.open_dropdown.as_mut() else { return DropdownResult::default(); };
        let host = state.host;
        let control = world.get::<UiDropdown>(host.entity);
        let layout = control.and_then(|control| popup_layout(frame, world, host, control));
        let (Some(control), Some(layout)) = (control, layout) else { return self.close(false, DropdownResult::default()); };
        if frame.view().is_none_or(|view| view.id != state.view_id) {
            return self.close(false, DropdownResult::default());
        }
        let previous = state.status();
        state.layout = layout;
        state.scroll_offset = layout.clamp_scroll(state.scroll_offset);
        let options = options(control);
        if state.highlighted_index.is_none_or(|index| !enabled(options, index)) {
            state.highlighted_index = initial_highlight(control);
            state.ensure_highlight_visible();
        }
        let current = state.status();
        let mut result = DropdownResult::default();
        if current != previous { result.events.push(current); }
        result
    }

    /// Return modal left presses whose host lost either pointer gate. The runtime owns suppression through release.
    pub(crate) fn take_invalid_presses(&mut self, frame: &CanvasFrame, changed_owners: &std::collections::HashSet<Entity>) -> Vec<(u64, CanvasReceiver)> {
        if !self.open_dropdown.is_some_and(|state| !frame.group_accepts_pointer(state.host.entity)
            || frame.clipped_screen_rect(state.host.entity).is_none() || changed_owners.contains(&state.host.canvas)) { return Vec::new(); }
        self.take_capture_presses()
    }

    pub(crate) fn take_capture_presses(&mut self) -> Vec<(u64, CanvasReceiver)> {
        let Some(state) = self.open_dropdown else { return Vec::new(); };
        let mut cancelled = Vec::new();
        self.presses.retain(|&(id, button), choice| {
            *choice = None;
            if button != MouseButton::Left { return true; }
            cancelled.push((id, state.host));
            false
        });
        me_base::sort::sort_unstable_by_key(&mut cancelled, |&(id, _)| id);
        cancelled
    }

    /// Window focus loss, Stop, or view replacement releases transient state and physical gestures.
    pub fn reset(&mut self) -> DropdownResult {
        self.presses.clear();
        self.paused = false;
        self.close(false, DropdownResult::default())
    }

    pub fn set_paused(&mut self, paused: bool) {
        if paused { self.presses.values_mut().for_each(|index| *index = None); }
        self.paused = paused;
    }

    /// Route before normal hit/drag handling. Pointer Cancel releases ownership for that pointer.
    pub fn pointer(&mut self, frame: &CanvasFrame, world: &mut World, sample: CanvasPointerSample) -> DropdownResult {
        let mut result = self.reconcile(frame, world);
        let state = self.open_dropdown.filter(|state| frame.group_accepts_pointer(state.host.entity));
        let point = state.and_then(|state| sample.position.and_then(|p| popup_point(frame, state, p)));
        let row = state.zip(point).and_then(|(state, point)| state.layout.hit_item(point, state.scroll_offset));
        let hit = state.zip(row).and_then(|(state, index)| {
            enabled(options(world.get::<UiDropdown>(state.host.entity)?), index).then_some(index)
        });
        result.consumed = state.is_some();
        let id = sample.pointer_id;
        match sample.action {
            PointerAction::Press(button) if self.presses.contains_key(&(id, button)) => {
                result.consumed = true;
            }
            PointerAction::Press(button) if state.is_some() => {
                if button == MouseButton::Left && self.presses.keys().any(|&(_, held)| held == MouseButton::Left) { return result; }
                let choice = (!self.paused && button == MouseButton::Left).then_some(hit).flatten();
                self.presses.insert((id, button), choice);
                if !self.paused && button == MouseButton::Left && point.is_none() { return self.close(true, result); }
            }
            PointerAction::Release(button) => {
                if let Some(choice) = self.presses.remove(&(id, button)) {
                    result.consumed = true;
                    if !self.paused && let Some(index) = choice && hit == Some(index) {
                        return self.confirm(world, index, result);
                    }
                }
            }
            PointerAction::Move => {
                for (&(pointer, _), choice) in &mut self.presses {
                    if pointer == id {
                        result.consumed = true;
                        if *choice != hit { *choice = None; }
                    }
                }
                if !self.paused && let Some(state) = self.open_dropdown.as_mut() && hit.is_some()
                    && (self.presses.contains_key(&(id, MouseButton::Left))
                        || id == crate::MOUSE_POINTER_ID && !self.presses.keys().any(|&(_, held)| held == MouseButton::Left))
                {
                    state.highlighted_index = hit;
                }
            }
            PointerAction::Cancel => {
                let count = self.presses.len();
                self.cancel_pointer(id);
                result.consumed |= count != self.presses.len();
            }
            _ => {}
        }
        result
    }

    /// Wheel is modal throughout the view, and scrolls only over the popup.
    pub fn wheel(&mut self, frame: &CanvasFrame, world: &World, sample: CanvasWheelSample) -> DropdownResult {
        let mut result = self.reconcile(frame, world);
        let Some(state) = self.open_dropdown.as_mut().filter(|state| frame.group_accepts_pointer(state.host.entity)) else { return result; };
        result.consumed = true;
        if self.paused || popup_point(frame, *state, sample.position).is_none() { return result; }
        let dpi = frame.view().map_or(1.0, |view| view.viewport.dpi_scale);
        let lines = match sample.delta {
            CanvasWheelDelta::Lines([_, y]) => y,
            CanvasWheelDelta::PhysicalPixels([_, y]) if dpi > 0.0 => y / (24.0 * dpi),
            CanvasWheelDelta::PhysicalPixels(_) => return result,
        };
        if lines.is_finite() {
            let offset = state.layout.clamp_scroll(state.scroll_offset - f64::from(lines) * state.layout.item_height);
            if offset != state.scroll_offset {
                state.scroll_offset = offset;
                result.events.push(state.status());
            }
        }
        result
    }

    /// Call below text/IME and above ScrollRect and general focus navigation.
    pub fn navigate(&mut self, frame: &CanvasFrame, world: &mut World, input: DropdownNav) -> DropdownResult {
        let mut result = self.reconcile(frame, world);
        let Some(state) = self.open_dropdown.as_mut() else { return result; };
        result.consumed = true;
        if self.paused { return result; }
        match input {
            DropdownNav::Cancel => {
                result.cancel_consumed = true;
                return self.close(true, result);
            }
            DropdownNav::Confirm => {
                if let Some(index) = state.highlighted_index { return self.confirm(world, index, result); }
                return result;
            }
            DropdownNav::Move(NavMove::Next | NavMove::Prev) => {
                result.consumed = false; // Shared Tab routing advances once after closing.
                return self.close(true, result);
            }
            DropdownNav::Move(NavMove::Left | NavMove::Right) => return result,
            _ => {}
        }

        let Some(control) = world.get::<UiDropdown>(state.host.entity) else { return result; };
        let options = options(control);
        let current = state.highlighted_index;
        let next = match input {
            DropdownNav::Home => (0..options.len()).find(|&i| enabled(options, i)),
            DropdownNav::End => (0..options.len()).rfind(|&i| enabled(options, i)),
            DropdownNav::Move(NavMove::Down) => (current.map_or(0, |i| i + 1)..options.len()).find(|&i| enabled(options, i)),
            DropdownNav::Move(NavMove::Up) => (0..current.unwrap_or(options.len())).rfind(|&i| enabled(options, i)),
            _ => unreachable!("handled modal commands before cursor movement"),
        };
        if let Some(index) = next { state.highlighted_index = Some(index); }
        let previous = state.scroll_offset;
        state.ensure_highlight_visible();
        if state.scroll_offset != previous { result.events.push(state.status()); }
        result
    }

    fn confirm(&mut self, world: &mut World, index: usize, mut result: DropdownResult) -> DropdownResult {
        let Some(state) = self.open_dropdown else { return result; };
        let entity = state.host.entity;
        let Some(mut control) = world.get_mut::<UiDropdown>(entity) else { return self.close(false, result); };
        if !enabled(options(&control), index) { return result; }
        let value = index as i32;
        if value != control.effective_value() {
            control.value = value;
            result.events.push(DropdownEvent::ValueChanged { entity, value });
        }
        self.close(true, result)
    }

    pub(crate) fn close(&mut self, restore_focus: bool, mut result: DropdownResult) -> DropdownResult {
        if let Some(state) = self.open_dropdown.take() {
            self.presses.values_mut().for_each(|index| *index = None);
            if restore_focus { result.focus = Some(state.host.entity); }
            result.events.push(DropdownEvent::Closed { entity: state.host.entity });
        }
        result
    }
}

fn options(control: &UiDropdown) -> &[DropdownOption] { &control.options[..control.options.len().min(DROPDOWN_MAX_OPTIONS)] }

fn enabled(options: &[DropdownOption], index: usize) -> bool { options.get(index).is_some_and(|option| option.interactable) }

fn initial_highlight(control: &UiDropdown) -> Option<usize> {
    let selected = usize::try_from(control.effective_value()).ok()?;
    let options = options(control);
    (selected..options.len()).chain((0..selected).rev()).find(|&i| enabled(options, i))
}

fn popup_layout(frame: &CanvasFrame, world: &World, host: CanvasReceiver, control: &UiDropdown) -> Option<DropdownLayout> {
    if !control.interactable || !frame.group_interactable(host.entity) || !frame.view()?.viewport.is_valid() || !frame.active_in_world(world, host.entity, host.canvas) { return None; }
    frame.clipped_screen_rect(host.entity)?;
    let node = frame.node(host.entity)?;
    let root = frame.root(host.canvas)?;
    let rect = bounds(node.local_rect, |p| Some(node.paint_to_plane.transform_point2(p)).filter(|p| p.is_finite()))?;
    let host_rect = CanvasRect { min: [rect.x, rect.y], max: [rect.x + rect.width, rect.y + rect.height] };
    DropdownLayout::solve(root.local_rect, host_rect, options(control).len(), control.effective_max_visible_items(), control.effective_item_height())
}

fn popup_point(frame: &CanvasFrame, state: OpenDropdownState, position: [f32; 2]) -> Option<Vec2> {
    let root = frame.root(state.host.canvas)?;
    let target = frame.view()?.viewport.window_to_target_unbounded(position)?;
    if !contains_pixel(root.projection.visible, target) { return None; }
    let (plane, in_frustum) = root.projection.unproject(target.into())?;
    (in_frustum && state.layout.popup.contains(plane)).then_some(plane)
}

#[derive(Clone, Copy, Debug)]
pub enum DropdownCaptionImage<'a> { Hidden, Sprite(&'a DropdownOption) }

#[derive(Clone, Copy, Debug, Default)]
pub struct DropdownVisualOverride<'a> {
    pub text: Option<&'a str>,
    pub image: Option<DropdownCaptionImage<'a>>,
    pub tint: Option<[f32; 4]>,
    /// Replace the template Arrow image with this centered glyph, retaining its authored color.
    pub arrow: Option<&'static str>,
}

impl CanvasDropdown {
    /// Derive preview and runtime appearance without mutating any authored visual components.
    pub fn visual_overrides<'a>(&self, frame: &CanvasFrame, world: &'a World, mut visual_state: impl FnMut(Entity) -> SelectableVisualState) -> HashMap<Entity, DropdownVisualOverride<'a>> {
        let mut result = HashMap::<Entity, DropdownVisualOverride<'a>>::new();
        for node in &frame.nodes {
            let entity = node.entity;
            let Some(control) = world.get::<UiDropdown>(entity) else { continue; };
            let option = options(control).get(control.effective_value() as usize);
            let is_open = self.open_dropdown.is_some_and(|state| state.host.entity == entity);
            let binding = |target: Entity, allow_self| valid_part(frame, world, node.canvas, entity, target, allow_self);
            if let Some(target) = caption_text_entity(world, entity).filter(|&target| binding(target, false)) {
                result.entry(target).or_default().text = Some(caption_text(world, entity, control));
            }
            if let Some(target) = control.caption_image.target().filter(|&target| world.get::<UiImage>(target).is_some() && binding(target, false)) {
                let image = option.filter(|option| has_icon(option)).map_or(DropdownCaptionImage::Hidden, DropdownCaptionImage::Sprite);
                result.entry(target).or_default().image = Some(image);
            }
            if let Some(target) = control.target_graphic.target().filter(|&target| world.get::<UiImage>(target).is_some() && binding(target, true)) {
                let state = if !control.interactable || !node.effective_group.effective_interactable { SelectableVisualState::Disabled }
                    else if is_open { SelectableVisualState::Pressed } else { visual_state(entity) };
                let (authored, fallback) = match state {
                    SelectableVisualState::Normal => (control.normal_color, [1.0; 4]),
                    SelectableVisualState::Hovered => (control.hovered_color, [0.92, 0.95, 1.0, 1.0]),
                    SelectableVisualState::Pressed => (control.pressed_color, [0.76, 0.80, 0.88, 1.0]),
                    SelectableVisualState::Focused => (control.focused_color, [0.88, 0.94, 1.0, 1.0]),
                    SelectableVisualState::Disabled => (control.disabled_color, [0.55, 0.55, 0.58, 0.65]),
                };
                result.entry(target).or_default().tint = Some(normalize_state_color(authored, fallback));
            }
        }
        for node in &frame.nodes {
            let Some(parent) = world.get::<ParentEntity>(node.entity).map(|parent| parent.0) else { continue; };
            if world.get::<SceneName>(node.entity).is_some_and(|name| name.0 == "Arrow" || name.0.ends_with("::Arrow"))
                && frame.node(parent).is_some_and(|owner| owner.canvas == node.canvas)
                && world.get::<UiDropdown>(parent).is_some()
            {
                let is_open = self.open_dropdown.is_some_and(|state| state.host.entity == parent);
                result.entry(node.entity).or_default().arrow = Some(if is_open { "▲" } else { "▼" });
            }
        }
        result
    }
}

pub(crate) fn caption_text_entity(world: &World, owner: Entity) -> Option<Entity> {
    me_scene::CanvasBindingSlot::DropdownCaptionText.resolve(world, owner).ok()
}

pub(crate) fn caption_text<'a>(world: &'a World, owner: Entity, control: &'a UiDropdown) -> &'a str {
    let index = control.effective_value() as usize;
    options(control).get(index).map_or(control.placeholder_text.as_str(), |option| crate::canvas_localization::option_text(world, owner, index, &option.text))
}

fn valid_part(frame: &CanvasFrame, world: &World, canvas: Entity, owner: Entity, mut target: Entity, allow_self: bool) -> bool {
    if frame.owners.get(&target) != Some(&canvas) { return false; }
    if target == owner { return allow_self; }
    for _ in 0..world.entities().len() {
        let Some(parent) = world.get::<ParentEntity>(target) else { return false; };
        target = parent.0;
        if target == owner { return true; }
        if target == canvas { return false; }
    }
    false
}

fn has_icon(option: &DropdownOption) -> bool { option.sprite_guid.is_some() || !option.sprite_path.is_empty() || option.sprite_slice_id != 0 }

#[derive(Clone, Copy, Debug)]
pub struct DropdownDraw<'a> {
    pub rect: UiRect,
    pub clip: UiRect,
    pub color: [f32; 4],
    pub primitive: CanvasPrimitive<'a>,
    pub sectors: Option<UnitPolygonList>,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_slice_id: u32,
}

const BORDER: [f32; 4] = [62.0 / 255.0, 70.0 / 255.0, 86.0 / 255.0, 1.0];
const TEXT: [f32; 4] = [0.92, 0.95, 0.98, 1.0];
const DISABLED_TEXT: [f32; 4] = [0.55, 0.58, 0.64, 0.50];
const HIGHLIGHT: [f32; 4] = [0.22, 0.52, 0.96, 0.32];
const CHECK: [f32; 4] = [0.46, 0.94, 1.0, 1.0];

impl CanvasDropdown {
    /// Emit after this root's normal subtree. Rect and clip are root-plane top-down.
    #[inline(always)]
    pub fn draw_popup<'a>(&self, frame: &CanvasFrame, root: Entity, world: &'a World, mut resolve_sprite: impl FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, mut emit: impl FnMut(DropdownDraw<'a>)) {
        self.draw_popup_dyn(frame, root, world, &mut resolve_sprite, &mut emit);
    }

    #[inline(never)]
    fn draw_popup_dyn<'a>(&self, frame: &CanvasFrame, root: Entity, world: &'a World, resolve_sprite: &mut dyn FnMut(Option<AssetGuid>, &str, u32) -> Option<CanvasSprite>, emit: &mut dyn FnMut(DropdownDraw<'a>)) {
        let Some(state) = self.open_dropdown.filter(|state| state.host.canvas == root) else { return; };
        let Some(control) = world.get::<UiDropdown>(state.host.entity).filter(|control| control.interactable && !control.options.is_empty()) else { return; };
        let layout = state.layout;
        let popup = layout.popup.top_down();
        let list = layout.viewport.top_down();
        // Generated option icons use the bound Filled caption as their image style.
        let fill_style = filled_caption(frame, world, root, state.host.entity);
        let pixel_perfect = world.get::<UiCanvas>(root).is_some_and(|canvas| canvas.pixel_perfect);
        let mut draw = |rect, clip, color, primitive, sprite_guid, sprite_slice_id, sectors| {
            if intersect_rect(rect, clip).is_some() { emit(DropdownDraw { rect, clip, color, primitive, sprite_guid, sprite_slice_id, sectors }); }
        };
        draw(popup, popup, BORDER, CanvasPrimitive::Solid { corner_radius: 6.0 }, None, 0, None);
        draw(UiRect { x: popup.x + 1.0, y: popup.y + 1.0, width: popup.width - 2.0, height: popup.height - 2.0 },
            popup, [0.11, 0.13, 0.18, 0.98], CanvasPrimitive::Solid { corner_radius: 5.0 }, None, 0, None);
        let options = options(control);
        let selected = control.effective_value() as usize;
        for index in layout.visible_items(state.scroll_offset) {
            let Some(option) = options.get(index) else { break; };
            let row = layout.row(index, state.scroll_offset).top_down();
            if option.interactable && state.highlighted_index == Some(index) {
                draw(row, list, HIGHLIGHT, CanvasPrimitive::Solid { corner_radius: 0.0 }, None, 0, None);
            }
            if index + 1 < options.len() {
                draw(UiRect { y: row.y + row.height - 1.0, height: 1.0, ..row }, list, BORDER, CanvasPrimitive::Solid { corner_radius: 0.0 }, None, 0, None);
            }
            let font = row.height.min(32.0) * 0.5;
            let text = |text, horizontal| CanvasPrimitive::Text { text, font_size: font, horizontal,
                layout: CanvasTextLayout { line_height_scale: 1.0, vertical: TextAlignV::Middle, wrap: false, pixel_perfect: false }, rich: None };
            if index == selected {
                let mark = UiRect { x: row.x + 4.0, width: font, ..row };
                draw(mark, list, CHECK, text("✓", TextAlign::Center), None, 0, None);
            }
            let tint = if option.interactable { TEXT } else { DISABLED_TEXT };
            let mut text_x = row.x + font + 8.0;
            if has_icon(option) {
                let icon = UiRect { x: text_x, y: row.y + (row.height - font) * 0.5, width: font, height: font };
                let sprite = resolve_sprite(option.sprite_guid, &option.sprite_path, option.sprite_slice_id);
                let icon_tint = if option.interactable { [1.0; 4] } else { DISABLED_TEXT };
                if let Some(image) = fill_style {
                    if let Some(fill) = filled_image(image, sprite, true, icon, list, pixel_perfect) {
                        let color = std::array::from_fn(|i| image.color[i] * icon_tint[i]);
                        draw(fill.rect, fill.clip, color, fill.primitive, option.sprite_guid, option.sprite_slice_id, fill.sectors);
                    }
                } else if let Some(sprite) = sprite {
                    draw(contain_aspect(icon, sprite.size()), list, icon_tint, CanvasPrimitive::Sprite(sprite), option.sprite_guid, option.sprite_slice_id, None);
                }
                text_x += font + 6.0;
            }
            let label = UiRect { x: text_x, width: row.x + row.width - text_x - 4.0, ..row };
            draw(label, list, tint, text(crate::canvas_localization::option_text(world, state.host.entity, index, &option.text), TextAlign::Left), None, 0, None);
        }
        if let Some(track) = layout.scrollbar {
            let track = track.top_down();
            draw(track, track, [0.15, 0.17, 0.22, 1.0], CanvasPrimitive::Solid { corner_radius: 0.0 }, None, 0, None);
            if let Some(thumb) = layout.scroll_thumb(state.scroll_offset) {
                draw(thumb.top_down(), track, [0.36, 0.43, 0.54, 1.0], CanvasPrimitive::Solid { corner_radius: 0.0 }, None, 0, None);
            }
        }
    }
}

pub(crate) fn filled_caption<'a>(frame: &CanvasFrame, world: &'a World, root: Entity, host: Entity) -> Option<&'a UiImage> {
    let entity = world.get::<UiDropdown>(host)?.caption_image.target()?;
    if !valid_part(frame, world, root, host, entity, false) { return None; }
    world.get::<UiImage>(entity).filter(|image| image.draw_mode == SpriteDrawMode::Filled)
}

pub(crate) fn popup_root_clip(root: &CanvasRoot) -> OrientedClip {
    let [width, height] = root.local_rect.size().to_array();
    OrientedClip::new([root.local_rect.min[0], root.local_rect.min[1], width, height], Mat4::IDENTITY)
}

/// The emitted quad already has the row viewport's local clip. Project it with the popup's root and inherited clips.
pub(crate) fn project_popup_quad(root: &CanvasRoot, quad: OrderedQuad, sectors: Option<&UnitPolygonList>, clips: &[OrientedClip], emit: impl FnMut(ProjectedQuad)) {
    let clip = root.projection.visible;
    project_quad(quad, sectors, Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0)), root.projection.plane_to_clip,
        clips, Some([clip.x, clip.y, clip.width, clip.height]), emit);
}

#[cfg(test)]
mod tests;

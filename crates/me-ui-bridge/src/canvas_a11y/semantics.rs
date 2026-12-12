use super::*;
use crate::{CanvasFrame, CanvasNode};
use me_ecs::{ParentEntity, SiblingIndex, SiblingOrdinal, sibling_sort_key};
use me_scene::{
    BoolValueBinding, ButtonClickBinding, CanvasRenderMode, FloatValueBinding, InputContentType, InputLineType,
    InputTextBinding, IntValueBinding, SceneName, ScrollbarAxis, UiButton, UiCanvas, UiDropdown, UiInputField, UiScrollbar, UiSlider, UiText, UiToggle,
};
use me_ui::{UiRect, focus_nav::{FocusCandidate, tab_order}};
use accesskit::{Orientation, Rect, Role, Toggled};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Control {
    Button, Toggle, Slider,
    Scrollbar { axis: ScrollbarAxis, target: Option<Entity> },
    Text { line: InputLineType, content: InputContentType, read_only: bool },
}

impl Control {
    fn of(frame: &CanvasFrame, world: &World, entity: Entity) -> Option<Self> {
        if let Some(field) = world.get::<UiInputField>(entity) {
            return Some(Self::Text { line: field.line_type, content: field.content_type, read_only: field.read_only });
        }
        if world.get::<UiButton>(entity).is_some() { return Some(Self::Button); }
        if world.get::<UiToggle>(entity).is_some() { return Some(Self::Toggle); }
        if world.get::<UiSlider>(entity).is_some() { return Some(Self::Slider); }
        if world.get::<UiDropdown>(entity).is_some() { return None; }
        let bar = world.get::<UiScrollbar>(entity)?;
        let status = frame.scrollbar_status(entity);
        let target = status.filter(|status| status.issue.is_none())
            .and_then(|status| status.target).map(|target| target.scroll_rect).filter(|&target| target != entity);
        Some(Self::Scrollbar { axis: status.map_or(bar.axis, |status| status.axis), target })
    }

    fn role(self) -> Role {
        match self {
            Self::Button => Role::Button,
            Self::Toggle => Role::CheckBox,
            Self::Slider => Role::Slider,
            Self::Scrollbar { .. } => Role::ScrollBar,
            Self::Text { content: InputContentType::Password, .. } => Role::PasswordInput,
            Self::Text { line: InputLineType::SingleLine, .. } => Role::TextInput,
            Self::Text { .. } => Role::MultilineTextInput,
        }
    }

    fn fallback(self) -> &'static str {
        match self {
            Self::Button => "按钮",
            Self::Toggle => "复选框",
            Self::Slider => "滑条",
            Self::Scrollbar { .. } => "滚动条",
            Self::Text { content: InputContentType::Password, .. } => "密码",
            Self::Text { .. } => "输入框",
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Target {
    pub receiver: CanvasReceiver,
    pub control: Control,
    enabled: bool,
    navigable: bool,
    edit_blocked: bool,
}

impl Target {
    pub fn same_admission(self, other: Self) -> bool {
        self.receiver == other.receiver && self.control == other.control && self.navigable == other.navigable
    }

    pub fn controlled_entity(self) -> Option<Entity> {
        match self.control { Control::Scrollbar { target, .. } => target, _ => None }
    }
}

pub(super) const ACTIONS: [Action; 5] = [Action::Focus, Action::Click, Action::Increment, Action::Decrement, Action::SetValue];

pub(super) fn action_supported(target: Target, action: Action) -> bool {
    if !target.navigable { return false; }
    match (action, target.control) {
        (Action::Focus, _) | (Action::Click, Control::Button | Control::Toggle) => true,
        (Action::Click, Control::Text { read_only: false, .. }) => true,
        (Action::SetValue, Control::Text { read_only: false, content, .. }) => content != InputContentType::Password,
        (Action::SetValue | Action::Increment | Action::Decrement, Control::Slider | Control::Scrollbar { .. }) => true,
        _ => false,
    }
}

pub(super) fn action_allowed(target: Target, action: Action) -> bool {
    action_supported(target, action) && !(target.edit_blocked && matches!(action, Action::Click | Action::SetValue))
}

fn visible(frame: &CanvasFrame, world: &World, node: &CanvasNode) -> bool {
    node.effective_group.effective_alpha > 0.0 && frame.active_in_world(world, node.entity, node.canvas)
}

pub(super) fn live_target(runtime: &CanvasRuntime, world: &World, panel: Option<Entity>, node: &CanvasNode) -> Option<(Target, UiRect)> {
    let frame = runtime.frame();
    let entity = node.entity;
    let control = Control::of(frame, world, entity)?;
    if runtime.open_dropdown().is_some()
        || panel.is_some_and(|panel| !crate::canvas_focus::within_panel(world, entity, panel))
        || frame.is_scrollbar_part(world, entity)
        || world.get::<UiCanvas>(node.canvas)?.render_mode != CanvasRenderMode::ScreenSpaceOverlay
        || frame.roots[node.root_index].mode != CanvasRenderMode::ScreenSpaceOverlay
        || !visible(frame, world, node)
    { return None; }
    let clipped = frame.clipped_node_rect(node)?;
    if !frame.mask_visible(node, clipped) { return None; }
    let enabled = node.effective_group.effective_interactable && frame.control_interactable(world, entity);
    let navigable = enabled && frame.focusable(world, entity);
    Some((Target { receiver: CanvasReceiver { entity, canvas: node.canvas }, control, enabled, navigable,
        edit_blocked: matches!(control, Control::Text { .. }) && runtime.inputs.semantic_edit_blocked(runtime.nav.time) }, clipped))
}

pub(super) fn collect(runtime: &CanvasRuntime, world: &World) -> Vec<(Target, Node)> {
    let frame = runtime.frame();
    let panel = crate::canvas_focus::modal_panel(frame, world);
    let mut entries = Vec::new();
    let mut order = Vec::new();
    for (hierarchy_order, node) in frame.nodes.iter().enumerate() {
        let Some((target, clipped)) = live_target(runtime, world, panel, node) else { continue; };
        let Some(bounds) = frame.mask_screen_bounds(node, clipped) else { continue; };
        // Pixel-perfect Overlay geometry was snapped on the render target. Publish its
        // clipped edges on the client pixel grid, preserving any positive subpixel extent.
        let bounds = if node.pixel_perfect { client_pixel_bounds(bounds) } else { bounds };
        order.push(FocusCandidate { id: entries.len(), rect: clipped, canvas_priority: node.root_index, hierarchy_order, stable_id: node.entity.to_bits() });
        entries.push((target, bounds));
    }
    if entries.is_empty() { return Vec::new(); }
    let labels = Labels::new(world, frame);
    tab_order(&order).into_iter().map(|index| {
        let (target, bounds) = entries[index];
        let node = make_node(frame, world, target, bounds, labels.name(world, frame, target));
        (target, node)
    }).collect()
}

fn client_pixel_bounds(bounds: UiRect) -> UiRect {
    let snapped = me_ui::rect_layout::snap_rect(bounds);
    let (x, width) = if snapped.width > 0.0 { (snapped.x, snapped.width) } else { (bounds.x, bounds.width) };
    let (y, height) = if snapped.height > 0.0 { (snapped.y, snapped.height) } else { (bounds.y, bounds.height) };
    UiRect { x, y, width, height }
}

fn make_node(frame: &CanvasFrame, world: &World, target: Target, bounds: UiRect, label: &str) -> Node {
    let entity = target.receiver.entity;
    let mut node = Node::new(target.control.role());
    node.set_label(label);
    let (x, y) = (f64::from(bounds.x), f64::from(bounds.y));
    node.set_bounds(Rect::new(x, y, x + f64::from(bounds.width), y + f64::from(bounds.height)));
    if !target.enabled { node.set_disabled(); }
    match target.control {
        Control::Button => {}
        Control::Toggle => node.set_toggled(if world.get::<UiToggle>(entity).unwrap().is_on { Toggled::True } else { Toggled::False }),
        Control::Slider => {
            let values = world.get::<UiSlider>(entity).unwrap().effective_values();
            node.set_numeric_value(f64::from(values.effective_value));
            node.set_min_numeric_value(f64::from(values.effective_min));
            node.set_max_numeric_value(f64::from(values.effective_max));
            node.set_numeric_value_step(f64::from(values.effective_step));
            if !action_supported(target, Action::SetValue) { node.set_read_only(); }
        }
        Control::Scrollbar { axis, .. } => {
            let percent = f64::from(frame.scrollbar_status(entity).map_or(0.0, |status| status.progress) * 100.0);
            node.set_orientation(match axis { ScrollbarAxis::Horizontal => Orientation::Horizontal, ScrollbarAxis::Vertical => Orientation::Vertical });
            node.set_min_numeric_value(0.0);
            node.set_max_numeric_value(100.0);
            node.set_numeric_value(percent);
            node.set_numeric_value_step(10.0);
            node.set_value(format!("{}%", (percent * 100.0).round() / 100.0));
            if !action_supported(target, Action::SetValue) { node.set_read_only(); }
        }
        Control::Text { content, read_only, .. } => {
            let password = content == InputContentType::Password;
            if read_only || (!password && !action_supported(target, Action::SetValue)) { node.set_read_only(); }
            if !password { node.set_value(world.get::<UiInputField>(entity).unwrap().text.as_str()); }
        }
    }
    for action in ACTIONS.into_iter().filter(|&action| action_supported(target, action)) { node.add_action(action); }
    node
}

#[derive(Default)]
struct Labels<'a> {
    dynamic_entities: HashSet<Entity>,
    dynamic_names: HashSet<&'a str>,
    children: HashMap<Entity, Vec<Entity>>,
}

impl<'a> Labels<'a> {
    fn new(world: &'a World, frame: &CanvasFrame) -> Self {
        let mut labels = Self::default();
        if let Some(mut query) = world.try_query::<&UiInputField>() {
            for field in query.iter(world) {
                labels.dynamic_entities.extend([field.text_entity.target(), field.placeholder_entity.target()].into_iter().flatten());
                for binding in [&field.on_value_changed, &field.on_submit, &field.on_end_edit] {
                    if let InputTextBinding::SyncText { target_name, .. } = binding { labels.dynamic_names.insert(target_name); }
                }
            }
        }
        if let Some(mut query) = world.try_query::<&UiButton>() {
            for button in query.iter(world) {
                if let ButtonClickBinding::SetText { target_name, .. } | ButtonClickBinding::DemoCounterAndSwapSpriteOrder { counter_text_name: target_name, .. } = &button.on_click {
                    labels.dynamic_names.insert(target_name);
                }
            }
        }
        if let Some(mut query) = world.try_query::<&UiSlider>() {
            for slider in query.iter(world) {
                if let FloatValueBinding::SyncText { target_name, .. } = &slider.on_value_changed { labels.dynamic_names.insert(target_name); }
            }
        }
        if let Some(mut query) = world.try_query::<&UiToggle>() {
            for toggle in query.iter(world) {
                if let BoolValueBinding::SyncText { target_name, .. } = &toggle.on_value_changed { labels.dynamic_names.insert(target_name); }
            }
        }
        if let Some(mut query) = world.try_query::<&UiDropdown>() {
            for dropdown in query.iter(world) {
                labels.dynamic_entities.extend(dropdown.caption_text.target());
                if let IntValueBinding::SyncText { target_name, .. } = &dropdown.on_value_changed { labels.dynamic_names.insert(target_name); }
            }
        }
        for node in &frame.nodes {
            if let Some(parent) = world.get::<ParentEntity>(node.entity) && world.get::<UiText>(node.entity).is_some() {
                labels.children.entry(parent.0).or_default().push(node.entity);
            }
        }
        labels
    }

    fn name<'b>(&self, world: &'b World, frame: &'b CanvasFrame, target: Target) -> &'b str {
        let entity = target.receiver.entity;
        let static_name = |entity| {
            let node = frame.node(entity)?;
            let text = world.get::<UiText>(entity)?;
            if node.canvas != target.receiver.canvas || text.color[3] <= 0.0 || !text.color[3].is_finite()
                || self.dynamic_entities.contains(&entity) || !visible(frame, world, node)
                || world.get::<SceneName>(entity).is_some_and(|name| self.dynamic_names.contains(name.0.as_str()))
                || !frame.text_label_visible(entity)
            { return None; }
            let label = frame.text_semantics(entity).unwrap_or_else(|| crate::canvas_localization::effective_ui_text(world, entity).unwrap_or(&text.text).trim());
            (!label.trim().is_empty()).then_some(label)
        };
        static_name(entity)
            .or_else(|| self.children.get(&entity)?.iter().copied().filter_map(|child| {
                let rank = sibling_sort_key(child, world.get::<SiblingIndex>(child), world.get::<SiblingOrdinal>(child));
                Some((rank, static_name(child)?))
            }).min_by_key(|(rank, _)| *rank).map(|(_, label)| label))
            .or_else(|| {
                if matches!(target.control, Control::Text { content: InputContentType::Password, .. }) { return None; }
                let name = world.get::<SceneName>(entity)?.0.trim();
                (!name.is_empty()).then_some(name)
            })
            .unwrap_or_else(|| target.control.fallback())
    }
}

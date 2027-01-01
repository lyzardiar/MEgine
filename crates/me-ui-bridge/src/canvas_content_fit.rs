//! Deterministic per-axis measurement and placement for one Canvas boundary.

use crate::canvas::{CanvasHierarchy, CanvasRoot, rect_is_finite, rect_spec};
use crate::canvas_font::{CanvasFrameFonts, LayoutTextInputs};
use crate::canvas_layout::{LayoutDiagnostic, LayoutDriver, LayoutElementFallback, LayoutGroupInfo, authored_preferred_size, enabled_group, group_flex, layout_config, layout_overrides};
use bevy_ecs::prelude::*;
use me_scene::{AspectRatioFitter, CanvasRenderMode, ContentFitMode, ContentSizeFitter, RectTransform, UiLayoutElement, UiText};
use me_ui::auto_layout::{self as math, GridConstraint, GridStartAxis, LayoutConfig, LayoutItem, LayoutKind, LayoutMeasure};
use me_ui::rect_layout::CanvasRect;
use me_ui::{CanvasTextLayout, TextAlignV};
use std::collections::{HashMap, HashSet};

mod aspect;
mod aspect_math;
use aspect::{AspectSolve, PreparedHeight};
pub use aspect::{CanvasAspectFitIssue, CanvasAspectFitStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub enum CanvasLayoutAxisSource { ScreenCanvasRoot, ParentGroup, SelfFitter, AuthoredRect, AspectRatioFitter }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasLayoutAxis {
    pub source: CanvasLayoutAxisSource,
    pub min_size: f32,
    pub preferred_size: f32,
    /// Weight applied by a parent linear layout that controls this axis.
    pub flexible_weight: Option<f32>,
    pub final_size: f32,
    /// Direct parent inside this Canvas boundary, when present.
    pub parent: Option<Entity>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanvasTextIntrinsic {
    pub preferred_width: f32,
    pub preferred_height: f32,
    pub line_count: usize,
    pub line_height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContentFitIssueKind { LayoutAxisConflict, LayoutCycleDetected, UnsupportedCanvasRootFitter }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContentFitIssue {
    pub canvas: Entity,
    pub entity: Entity,
    pub kind: ContentFitIssueKind,
    /// 0 for X, 1 for Y.
    pub axis: usize,
    pub parent: Option<Entity>,
}

#[derive(Default)]
pub(crate) struct CanvasAutoLayout {
    pub slots: HashMap<Entity, (CanvasRect, LayoutDriver)>,
    pub groups: HashMap<Entity, LayoutGroupInfo>,
    pub fallbacks: HashMap<Entity, LayoutElementFallback>,
    pub diagnostics: Vec<LayoutDiagnostic>,
    pub axes: HashMap<Entity, [CanvasLayoutAxis; 2]>,
    pub placements: HashMap<Entity, CanvasRect>,
    pub aspect: HashMap<Entity, CanvasAspectFitStatus>,
    pub cycle_fallbacks: HashSet<Entity>,
    pub text: HashMap<Entity, CanvasTextIntrinsic>,
    pub issues: Vec<ContentFitIssue>,
}

impl CanvasAutoLayout {
    pub fn clear(&mut self) {
        self.slots.clear();
        self.groups.clear();
        self.fallbacks.clear();
        self.diagnostics.clear();
        self.axes.clear();
        self.placements.clear();
        self.aspect.clear();
        self.cycle_fallbacks.clear();
        self.text.clear();
        self.issues.clear();
    }

    pub fn solve_root(&mut self, world: &World, hierarchy: &CanvasHierarchy, root: &mut CanvasRoot, view_id: u64, fonts: &CanvasFrameFonts, text_inputs: &LayoutTextInputs, slider_rects: &HashMap<Entity, RectTransform>, preview: bool) -> Result<(), ()> {
        let mut nodes = self.collect(world, hierarchy, *root, view_id, slider_rects);
        for axis in 0..2 {
            for index in (0..nodes.len()).rev() {
                let node = &nodes[index];
                if node.rect.is_none() && index != 0 { continue; }
                let fallback = self.measure_node(world, &nodes, index, axis, fonts, text_inputs, preview)?;
                let node = &mut nodes[index];
                node.fallback.min[axis] = fallback[0];
                node.fallback.preferred[axis] = fallback[1];
                // When layout_priority <= 0 without explicit overrides, defer to intrinsic content size.
                let defer = node.layout_priority <= 0 && node.overrides.min[axis].is_none() && node.overrides.preferred[axis].is_none();
                node.item.measure.min[axis] = if defer { fallback[0] } else { node.overrides.min[axis].unwrap_or(fallback[0]) };
                node.item.measure.preferred[axis] = if defer { fallback[1] } else { node.overrides.preferred[axis].unwrap_or(fallback[1]) };
            }
            for index in 0..nodes.len() {
                arrange_node(&mut nodes, index, axis, *root);
            }
        }
        if root.mode == CanvasRenderMode::WorldSpace {
            root.local_rect = nodes[0].local;
            for axis in 0..2 {
                if nodes[0].source[axis] == CanvasLayoutAxisSource::AspectRatioFitter { root.layout.logical_size[axis] = nodes[0].local.size()[axis]; }
                else if let Some(size) = nodes[0].fitted(axis) { root.layout.logical_size[axis] = size; }
            }
        }
        for node in nodes {
            if node.rect.is_none() && node.entity != root.entity { continue; }
            self.placements.insert(node.entity, node.placed);
            if let Some(aspect) = &node.aspect { self.aspect.insert(node.entity, aspect.status(root.entity, &node)); }
            if node.cycles.contains(&true) { self.cycle_fallbacks.insert(node.entity); }
            self.axes.insert(node.entity, std::array::from_fn(|axis| CanvasLayoutAxis {
                source: node.source[axis], min_size: node.item.measure.min[axis], preferred_size: node.item.measure.preferred[axis],
                flexible_weight: node.flexible_weight(axis), final_size: node.local.size()[axis], parent: node.parent_entity,
            }));
            if let Some(driver) = node.driver { self.slots.insert(node.entity, (node.placed, driver)); }
            if node.entity != root.entity && (node.group.is_some() || node.parent_group.is_some()) {
                self.fallbacks.insert(node.entity, LayoutElementFallback {
                    min: node.fallback.min, preferred: node.fallback.preferred,
                    flexible: node.parent_group.as_ref().map_or([0.0; 2], group_flex), measured: node.group.is_some(),
                });
            }
            if let Some(info) = node.group.and_then(|group| group.info) { self.groups.insert(node.entity, info); }
        }
        Ok(())
    }

    fn collect(&mut self, world: &World, hierarchy: &CanvasHierarchy, root: CanvasRoot, view_id: u64, slider_rects: &HashMap<Entity, RectTransform>) -> Vec<SolveNode> {
        let mut nodes: Vec<SolveNode> = Vec::new();
        let mut pending = vec![(root.entity, None::<usize>)];
        while let Some((entity, parent)) = pending.pop() {
            let rect = slider_rects.get(&entity).or_else(|| world.get::<RectTransform>(entity)).copied();
            if parent.is_some() && (!hierarchy.in_canvas(world, entity) || rect.as_ref().is_some_and(|rect| !rect_is_finite(rect))) { continue; }
            let element = world.get::<UiLayoutElement>(entity).copied().unwrap_or_default();
            let mode = world.get::<ContentSizeFitter>(entity).map_or([ContentFitMode::Unconstrained; 2], |fitter| fitter.modes());
            let authored = rect.as_ref().map_or([0.0; 2], authored_preferred_size);
            let screen_root = parent.is_none() && root.mode != CanvasRenderMode::WorldSpace;
            let parent_entity = parent.map(|index| nodes[index].entity);
            let parent_group = parent_entity.and_then(|entity| enabled_group(world, entity)).copied();
            let controls = if element.ignore_layout { [false; 2] } else { parent_group.map_or([false; 2], |group| group.kind.control_axes()) };
            let source = std::array::from_fn(|axis| {
                if screen_root { CanvasLayoutAxisSource::ScreenCanvasRoot }
                else if controls[axis] { CanvasLayoutAxisSource::ParentGroup }
                else if mode[axis] != ContentFitMode::Unconstrained { CanvasLayoutAxisSource::SelfFitter }
                else { CanvasLayoutAxisSource::AuthoredRect }
            });
            let explicit_pref = [element.preferred_width, element.preferred_height];
            let cycles = std::array::from_fn(|axis| {
                !element.ignore_layout && explicit_pref[axis].is_none()
                    && rect.is_some_and(|rect| rect.anchor_min[axis] != rect.anchor_max[axis])
                    && parent.is_some_and(|parent| nodes[parent].source[axis] == CanvasLayoutAxisSource::SelfFitter)
            });
            for axis in 0..2 {
                let mut report = |kind| self.issues.push(ContentFitIssue { canvas: root.entity, entity, kind, axis, parent: parent_entity });
                if mode[axis] != ContentFitMode::Unconstrained {
                    match source[axis] {
                        CanvasLayoutAxisSource::ScreenCanvasRoot => report(ContentFitIssueKind::UnsupportedCanvasRootFitter),
                        CanvasLayoutAxisSource::ParentGroup => report(ContentFitIssueKind::LayoutAxisConflict),
                        _ => {}
                    }
                }
                if cycles[axis] { report(ContentFitIssueKind::LayoutCycleDetected); }
            }

            let index = nodes.len();
            let children = hierarchy.children_of(entity);
            let mut warn = |field, clamped_to| self.diagnostics.push(LayoutDiagnostic { view_id, canvas: root.entity, entity, field, clamped_to });
            let group = enabled_group(world, entity).map(|group| {
                let config = layout_config(group, &mut warn);
                let inactive = hierarchy.children_of(entity).filter(|&child| !hierarchy.is_active(child)).count();
                let ignored = hierarchy.children_of(entity).filter(|&child| hierarchy.in_canvas(world, child)
                    && world.get::<UiLayoutElement>(child).is_some_and(|element| element.ignore_layout)).count();
                SolveGroup { config, children: Vec::new(), total: children.len(), inactive, ignored, info: None }
            });
            let overrides = layout_overrides(element, &mut warn);
            let mut node = SolveNode {
                entity, parent, parent_entity, rect, authored, mode, source, cycles, overrides, layout_priority: element.layout_priority, parent_group, group,
                children: Vec::new(), item: LayoutItem { flexible: overrides.flexible, authored_size: authored, ..Default::default() },
                fallback: LayoutMeasure::default(), driver: None, slot: None, placed: empty_rect(), local: empty_rect(),
                height: PreparedHeight::Known(0.0), aspect: None,
                safe_area: world.get::<me_scene::UiSafeArea>(entity).copied().filter(|value| value.enabled),
                aligned: parent.is_none_or(|index| nodes[index].aligned) && rect.is_none_or(|rect| rect.rotation_degrees % 360.0 == 0.0),
                origin: [0.0; 2], plane_scale: [1.0; 2], local_scale: crate::canvas::rect_local_scale(world, entity).to_array(),
            };
            let parent_node = parent.map(|parent| &nodes[parent]);
            node.height = aspect::baseline_height(&node, parent_node, root);
            if let Some(&fitter) = world.get::<AspectRatioFitter>(entity) {
                let grouped = rect.is_some() && !element.ignore_layout && parent_group.is_some();
                let aspect = AspectSolve::prepare(fitter, &node, parent_node, grouped, root);
                if aspect.drives_pending_height() { node.height = PreparedHeight::Deferred { entity, source: CanvasLayoutAxisSource::AspectRatioFitter }; }
                node.aspect = Some(aspect);
            }
            nodes.push(node);
            if let Some(parent) = parent {
                nodes[parent].children.push(index);
                if rect.is_some() && !element.ignore_layout && let Some(group) = &mut nodes[parent].group { group.children.push(index); }
            }
            pending.extend(children.rev().map(|child| (child, Some(index))));
        }
        nodes
    }

    fn measure_node(&mut self, world: &World, nodes: &[SolveNode], index: usize, axis: usize,
        fonts: &CanvasFrameFonts, text_inputs: &LayoutTextInputs, preview: bool,
    ) -> Result<[f32; 2], ()> {
        let node = &nodes[index];
        // Decorative child images must not replace the label's own text
        // measurement. An explicit layout group still measures its children.
        let fits_label = node.group.is_none() && node.source.contains(&CanvasLayoutAxisSource::SelfFitter);
        if let Some(label) = world.get::<UiText>(node.entity).filter(|_| node.children.is_empty() || fits_label) {
            let intrinsic = self.text.entry(node.entity).or_default();
            let (display, layout, edit) = text_inputs.overrides.get(&node.entity).map_or_else(|| (text_inputs.displays.get(&node.entity).map_or("", |text| text.as_ref()), canvas_text_layout(label, false), false), |value| value.parts());
            let width = (axis == 1 && layout.wrap).then(|| node.local.size().x.max(1.0));
            let measured = world.get_resource::<crate::canvas_script_layout::CanvasLayoutMeasure>().map_or(Ok(None), |measure| measure.text(node.entity, display, width));
            let measured = if preview { measured? } else { measured.unwrap_or(None) };
            let metrics = measured.unwrap_or_else(|| if let Some(parsed) = text_inputs.markup.get(&node.entity) {
                fonts.measure_rich(node.entity, label, parsed, layout, width)
            } else { fonts.shape(Some(node.entity), display, crate::canvas_font::intrinsic_size(label, edit), layout, width, edit).metrics() });
            if axis == 0 { intrinsic.preferred_width = metrics.width.ceil(); }
            else {
                intrinsic.line_count = metrics.line_count;
                intrinsic.line_height = metrics.line_height;
                intrinsic.preferred_height = metrics.height;
            }
        }
        if node.cycles[axis] { return Ok([0.0, node.authored[axis]]); }
        if let Some(group) = &node.group {
            let items: Vec<_> = group.children.iter().map(|&child| {
                let child = &nodes[child];
                let mut item = child.item;
                if let Some(size) = child.fitted(axis) { item.authored_size[axis] = size; }
                item
            }).collect();
            let cross_extent = match group.config.kind {
                LayoutKind::Grid(grid) if grid.constraint == GridConstraint::Flexible => match (grid.start_axis, axis) {
                    (GridStartAxis::Horizontal, 1) => Some(node.local.size().x),
                    (GridStartAxis::Vertical, 0) => Some(node.authored[1]),
                    _ => None,
                },
                _ => None,
            };
            return Ok(math::measure_axis(group.config, &items, axis, cross_extent));
        }
        if let Some(text) = self.text.get(&node.entity) {
            return Ok([0.0, [text.preferred_width, text.preferred_height][axis]]);
        }
        if node.source[axis] == CanvasLayoutAxisSource::SelfFitter {
            let children = node.children.iter().map(|&child| &nodes[child])
                .filter(|child| child.rect.is_some() && !world.get::<UiLayoutElement>(child.entity).is_some_and(|element| element.ignore_layout));
            if let Some(size) = children.map(|child| [child.item.measure.min[axis], child.item.measure.preferred[axis]])
                .reduce(|sizes, child| [sizes[0].max(child[0]), sizes[1].max(child[1])]) { return Ok(size); }
        }
        Ok([0.0, node.authored[axis]])
    }
}

pub(crate) fn canvas_text_layout(text: &UiText, pixel_perfect: bool) -> CanvasTextLayout {
    let vertical = match text.v_align {
        me_scene::UiTextAlignV::Top => TextAlignV::Top,
        me_scene::UiTextAlignV::Middle => TextAlignV::Middle,
        me_scene::UiTextAlignV::Bottom => TextAlignV::Bottom,
    };
    CanvasTextLayout { line_height_scale: text.line_height_scale, vertical, wrap: text.wrap, pixel_perfect }
}

struct SolveNode {
    entity: Entity,
    parent: Option<usize>,
    parent_entity: Option<Entity>,
    rect: Option<RectTransform>,
    authored: [f32; 2],
    mode: [ContentFitMode; 2],
    source: [CanvasLayoutAxisSource; 2],
    cycles: [bool; 2],
    overrides: crate::canvas_layout::LayoutOverrides,
    layout_priority: i32,
    item: LayoutItem,
    fallback: LayoutMeasure,
    parent_group: Option<me_scene::UiLayoutGroup>,
    group: Option<SolveGroup>,
    children: Vec<usize>,
    driver: Option<LayoutDriver>,
    slot: Option<CanvasRect>,
    placed: CanvasRect,
    local: CanvasRect,
    height: PreparedHeight,
    aspect: Option<AspectSolve>,
    safe_area: Option<me_scene::UiSafeArea>,
    aligned: bool,
    origin: [f32; 2],
    plane_scale: [f32; 2],
    local_scale: [f32; 2],
}

impl SolveNode {
    fn flexible_weight(&self, axis: usize) -> Option<f32> {
        let parent = self.parent_group.as_ref()?;
        if self.source[axis] != CanvasLayoutAxisSource::ParentGroup || matches!(parent.kind, me_scene::LayoutGroupKind::Grid(_)) {
            return None;
        }
        Some(self.item.flexible[axis].unwrap_or_else(|| group_flex(parent)[axis]))
    }

    fn fitted(&self, axis: usize) -> Option<f32> {
        (self.source[axis] == CanvasLayoutAxisSource::SelfFitter).then(|| math::fitted_size(
            self.mode[axis] == ContentFitMode::PreferredSize, self.item.measure.min[axis], self.item.measure.preferred[axis],
        ))
    }

    fn authored_axis(&self, parent: CanvasRect, axis: usize) -> [f32; 2] {
        let rect = self.rect.as_ref().unwrap();
        let authored = rect_spec(rect).solve(parent);
        let [min, max] = range(authored, axis);
        let size = self.fitted(axis).or_else(|| self.cycles[axis].then_some(self.authored[axis]));
        size.map_or([min, max], |size| {
            let pivot = min + (max - min) * rect.pivot[axis];
            around_pivot(pivot, size, rect.pivot[axis])
        })
    }

    fn arrange_aspect(&mut self, parent: CanvasRect, axis: usize, baseline: [f32; 2], grouped: bool) -> Option<[f32; 2]> {
        let aspect = self.aspect.as_mut()?;
        let pivot = self.rect?.pivot;
        let interval = aspect.arrange(axis, baseline, parent, self.local.size().x, pivot, grouped)?;
        self.source[axis] = CanvasLayoutAxisSource::AspectRatioFitter;
        Some(interval)
    }
}

struct SolveGroup {
    config: LayoutConfig,
    children: Vec<usize>,
    total: usize,
    inactive: usize,
    ignored: usize,
    info: Option<LayoutGroupInfo>,
}

fn arrange_node(nodes: &mut [SolveNode], index: usize, axis: usize, root: CanvasRoot) {
    let parent_node = nodes[index].parent.map(|parent| &nodes[parent]);
    let mut parent = parent_node.map_or(root.local_rect, |parent| parent.local);
    let [origin, scale] = parent_node.map_or([0.0, 1.0], |parent| [parent.origin[axis], parent.plane_scale[axis]]);
    if let Some(settings) = nodes[index].safe_area && let Some(safe) = root.safe_area
        && parent_node.is_some_and(|parent| parent.aligned) {
        let interval = crate::canvas_safe_area::safe_parent_axis(range(parent, axis), safe, settings, axis, origin, scale);
        set_range(&mut parent, axis, interval);
    }
    let node = &mut nodes[index];
    let interval = if index == 0 {
        if let Some(size) = node.fitted(axis) {
            around_pivot(0.0, size, node.rect.unwrap().pivot[axis])
        } else { range(root.local_rect, axis) }
    } else if node.rect.is_none() {
        range(parent, axis)
    } else {
        node.slot.map_or_else(|| node.authored_axis(parent, axis), |slot| range(slot, axis))
    };
    let interval = if node.slot.is_some() { interval } else {
        let baseline = if index == 0 { [0.0; 2] } else { interval };
        node.arrange_aspect(parent, axis, baseline, false).unwrap_or(interval)
    };
    set_range(&mut node.placed, axis, interval);
    let local = if index == 0 || node.rect.is_none() { interval } else {
        around_pivot(0.0, interval[1] - interval[0], node.rect.unwrap().pivot[axis])
    };
    set_range(&mut node.local, axis, local);
    if index != 0 {
        node.origin[axis] = node.rect.map_or(origin, |_| origin + scale * (interval[0] - local[0]));
        node.plane_scale[axis] = scale * node.rect.map_or(1.0, |_| node.local_scale[axis]);
    }
    if let Some(group) = nodes[index].group.take() {
        nodes[index].group = Some(arrange_group(nodes, index, group, axis));
    }
}

fn arrange_group(nodes: &mut [SolveNode], index: usize, mut group: SolveGroup, axis: usize) -> SolveGroup {
    let entity = nodes[index].entity;
    let local = nodes[index].local;
    let control_axes = enabled_axes(group.config.kind);
    if let LayoutKind::Grid(grid) = group.config.kind {
        let parent = if axis == 0 {
            let mut estimated = local;
            let height = nodes[index].authored[1];
            let pivot = nodes[index].rect.map_or(0.0, |rect| rect.pivot[1]);
            set_range(&mut estimated, 1, around_pivot(0.0, height, pivot));
            estimated
        } else { local };
        let items = vec![LayoutItem::default(); group.children.len()];
        let placed = math::arrange(group.config, parent, &items);
        for (&child, slot) in group.children.iter().zip(placed.slots.iter().copied()) {
            // The vertical fill count is only known after Y. Cell widths from X stay fixed.
            nodes[child].slot = Some(slot);
            if axis == 1 && grid.start_axis == GridStartAxis::Vertical { set_range(&mut nodes[child].placed, 0, range(slot, 0)); }
        }
        if axis == 1 { group.info = Some(group_info(&group, placed.inner, placed.content, placed.grid)); }
    } else {
        let items: Vec<_> = group.children.iter().map(|&child| {
            let child = &mut nodes[child];
            let mut item = child.item;
            if !control_axes[axis] {
                let baseline = child.authored_axis(local, axis);
                let [min, max] = child.arrange_aspect(local, axis, baseline, true).unwrap_or(baseline);
                item.authored_size[axis] = max - min;
            }
            item
        }).collect();
        for (&child, slot) in group.children.iter().zip(math::arrange_linear_axis(group.config, range(local, axis), &items, axis)) {
            set_range(nodes[child].slot.get_or_insert_with(empty_rect), axis, slot);
        }
        if axis == 1 {
            let inner = math::inner_rect(group.config, local);
            let content = group.children.iter().filter_map(|&child| nodes[child].slot).reduce(|mut bounds, slot| {
                for axis in 0..2 {
                    bounds.min[axis] = bounds.min[axis].min(slot.min[axis]);
                    bounds.max[axis] = bounds.max[axis].max(slot.max[axis]);
                }
                bounds
            }).unwrap_or(CanvasRect { min: [inner.min[0], inner.max[1]], max: [inner.min[0], inner.max[1]] });
            group.info = Some(group_info(&group, inner, content, None));
        }
    }
    if axis == 1 {
        for (slot_index, &child) in group.children.iter().enumerate() {
            nodes[child].driver = Some(LayoutDriver { parent: entity, control_axes, slot_index, slot_count: group.children.len() });
        }
    }
    group
}

fn enabled_axes(kind: LayoutKind) -> [bool; 2] {
    match kind {
        LayoutKind::Horizontal(linear) | LayoutKind::Vertical(linear) => [linear.child_control_width, linear.child_control_height],
        LayoutKind::Grid(_) => [true; 2],
    }
}

fn group_info(group: &SolveGroup, inner: CanvasRect, content: CanvasRect, grid: Option<[usize; 2]>) -> LayoutGroupInfo {
    LayoutGroupInfo {
        inner, content, grid, participating: group.children.len(), skipped: group.total - group.children.len(),
        inactive: group.inactive, ignored: group.ignored, clipped: false,
        overflow: (0..2).any(|axis| content.min[axis] < inner.min[axis] || content.max[axis] > inner.max[axis]),
    }
}

fn empty_rect() -> CanvasRect { CanvasRect { min: [0.0; 2], max: [0.0; 2] } }
fn range(rect: CanvasRect, axis: usize) -> [f32; 2] { [rect.min[axis], rect.max[axis]] }
fn set_range(rect: &mut CanvasRect, axis: usize, [min, max]: [f32; 2]) { rect.min[axis] = min; rect.max[axis] = max; }
fn around_pivot(pivot: f32, size: f32, fraction: f32) -> [f32; 2] {
    let left = fraction * size;
    [pivot - left, pivot + (size - left)]
}

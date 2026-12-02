use super::{CanvasLayoutAxisSource as Source, SolveNode, around_pivot, range};
use crate::canvas::CanvasRoot;
use bevy_ecs::prelude::Entity;
use me_scene::{AspectRatioFitMode as Mode, AspectRatioFitter};
use me_ui::rect_layout::CanvasRect;

#[path = "aspect_math.rs"]
mod aspect_math;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CanvasAspectFitIssue {
    InvalidAspectRatio,
    /// Source of each occupied output axis, in X/Y order.
    AspectAxisConflict { sources: [Option<Source>; 2] },
    AspectParentPlacementConflict,
    /// First upstream height that cannot be evaluated during width arrangement.
    AspectHeightDependency { entity: Entity, source: Source },
    AspectParentBoundsUnavailable,
    AspectSizeOutOfRange { axes: [bool; 2] },
    UnsupportedScreenCanvasRoot,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasAspectFitStatus {
    pub canvas: Entity,
    pub entity: Entity,
    pub mode: Mode,
    pub size_sources: [Source; 2],
    /// Field ownership for anchored position, in X/Y order.
    pub position_sources: [Source; 2],
    pub parent: Option<Entity>,
    /// Unrotated rectangle in the direct parent's space, before scrolling.
    pub unscrolled_rect: CanvasRect,
    pub issue: Option<CanvasAspectFitIssue>,
}

#[derive(Clone, Copy)]
pub(super) enum PreparedHeight {
    Known(f32),
    Deferred { entity: Entity, source: Source },
}

impl PreparedHeight {
    fn read(self) -> Result<f32, CanvasAspectFitIssue> {
        match self {
            Self::Known(height) => Ok(height),
            Self::Deferred { entity, source } => Err(CanvasAspectFitIssue::AspectHeightDependency { entity, source }),
        }
    }
}

pub(super) fn baseline_height(node: &SolveNode, parent: Option<&SolveNode>, root: CanvasRoot) -> PreparedHeight {
    if let Some(parent) = parent && node.rect.is_none() { return parent.height; }
    let source = node.source[1];
    if source == Source::ScreenCanvasRoot { return PreparedHeight::Known(root.local_rect.size().y); }
    if source != Source::AuthoredRect { return PreparedHeight::Deferred { entity: node.entity, source }; }
    let Some(parent) = parent else { return PreparedHeight::Known(root.local_rect.size().y); };
    let rect = node.rect.unwrap();
    let stretch = rect.anchor_max[1].max(rect.anchor_min[1]) - rect.anchor_min[1];
    if stretch == 0.0 { return PreparedHeight::Known(rect.size_delta[1].max(0.0)); }
    match parent.height {
        PreparedHeight::Known(height) => PreparedHeight::Known((stretch * height + rect.size_delta[1]).max(0.0)),
        deferred => deferred,
    }
}

#[derive(Clone, Copy)]
enum AspectPlan {
    WidthControlsHeight(f64),
    HeightControlsWidth { ratio: f64, height: f32 },
    Parent { ratio: f64, height: f32, bounds_y: [f32; 2] },
    ParentY { size: f32, prepared: [f32; 2] },
}

pub(super) struct AspectSolve {
    mode: Mode,
    plan: Result<Option<AspectPlan>, CanvasAspectFitIssue>,
}

impl AspectSolve {
    pub(super) fn prepare(fitter: AspectRatioFitter, node: &SolveNode, parent: Option<&SolveNode>, grouped: bool, root: CanvasRoot) -> Self {
        Self { mode: fitter.mode, plan: Self::plan(fitter, node, parent, grouped, root) }
    }

    fn plan(fitter: AspectRatioFitter, node: &SolveNode, parent: Option<&SolveNode>, grouped: bool, root: CanvasRoot) -> Result<Option<AspectPlan>, CanvasAspectFitIssue> {
        use CanvasAspectFitIssue::*;
        let ratio = fitter.validated_ratio().ok_or(InvalidAspectRatio)?;
        let outputs = match fitter.mode {
            Mode::None => return Ok(None),
            Mode::WidthControlsHeight => [false, true],
            Mode::HeightControlsWidth => [true, false],
            Mode::FitInParent | Mode::EnvelopeParent => [true; 2],
        };
        if node.source[0] == Source::ScreenCanvasRoot { return Err(UnsupportedScreenCanvasRoot); }
        if outputs == [true; 2] && grouped { return Err(AspectParentPlacementConflict); }
        let sources = [0, 1].map(|axis| {
            let source = node.source[axis];
            (outputs[axis] && source != Source::AuthoredRect).then_some(source)
        });
        if sources.iter().any(Option::is_some) { return Err(AspectAxisConflict { sources }); }
        Ok(Some(match fitter.mode {
            Mode::WidthControlsHeight => AspectPlan::WidthControlsHeight(ratio),
            Mode::HeightControlsWidth => AspectPlan::HeightControlsWidth { ratio, height: node.height.read()? },
            Mode::FitInParent | Mode::EnvelopeParent => {
                let parent = parent.ok_or(AspectParentBoundsUnavailable)?;
                if parent.parent.is_some() && parent.rect.is_none() { return Err(AspectParentBoundsUnavailable); }
                let height = parent.height.read()?;
                let bounds_y = if parent.parent.is_none() { range(root.local_rect, 1) }
                    else { around_pivot(0.0, height, parent.rect.unwrap().pivot[1]) };
                if !height.is_finite() || !bounds_y.into_iter().all(f32::is_finite) { return Err(AspectParentBoundsUnavailable); }
                AspectPlan::Parent { ratio, height, bounds_y }
            }
            Mode::None => unreachable!(),
        }))
    }

    pub(super) fn drives_pending_height(&self) -> bool {
        matches!(self.plan, Ok(Some(AspectPlan::WidthControlsHeight(_) | AspectPlan::Parent { .. })))
    }

    pub(super) fn arrange(&mut self, axis: usize, baseline: [f32; 2], parent: CanvasRect, width: f32, pivot: [f32; 2], grouped: bool) -> Option<[f32; 2]> {
        let output = match (self.plan, axis) {
            (Ok(Some(AspectPlan::HeightControlsWidth { ratio, height })), 0) => aspect_math::width_from_height(height, ratio),
            (Ok(Some(AspectPlan::WidthControlsHeight(ratio))), 1) => aspect_math::height_from_width(width, ratio),
            (Ok(Some(AspectPlan::Parent { ratio, height, bounds_y })), 0) => {
                let width = parent.size().x;
                if !width.is_finite() {
                    self.plan = Err(CanvasAspectFitIssue::AspectParentBoundsUnavailable);
                    return None;
                }
                let rect = self.parent_ranges(range(parent, 0), ratio, [width, height], bounds_y, pivot);
                if rect.is_none() { self.plan = Err(CanvasAspectFitIssue::AspectSizeOutOfRange { axes: [true; 2] }); }
                return rect;
            }
            (Ok(Some(AspectPlan::ParentY { size, prepared })), 1) => {
                return Some(aspect_math::anchored_to(range(parent, 1), size, 0.5).unwrap_or(prepared));
            }
            _ => return None,
        };
        let interval = output.and_then(|size| {
            aspect_math::around_anchor(0.0, size, pivot[axis])?;
            if grouped { Some([0.0, size]) } else { aspect_math::anchored_to(baseline, size, pivot[axis]) }
        });
        if interval.is_none() { self.plan = Err(CanvasAspectFitIssue::AspectSizeOutOfRange { axes: [axis == 0, axis == 1] }); }
        interval
    }

    fn parent_ranges(&mut self, bounds_x: [f32; 2], ratio: f64, size: [f32; 2], bounds_y: [f32; 2], pivot: [f32; 2]) -> Option<[f32; 2]> {
        let [width, height] = aspect_math::fit_parent(size, ratio, self.mode == Mode::EnvelopeParent)?;
        aspect_math::around_anchor(0.0, width, pivot[0])?;
        aspect_math::around_anchor(0.0, height, pivot[1])?;
        let x = aspect_math::anchored_to(bounds_x, width, 0.5)?;
        // Validate the whole proposal before publishing X. Y placement can use the final parent center.
        self.plan = Ok(Some(AspectPlan::ParentY { size: height, prepared: aspect_math::anchored_to(bounds_y, height, 0.5)? }));
        Some(x)
    }

    pub(super) fn status(&self, canvas: Entity, node: &SolveNode) -> CanvasAspectFitStatus {
        let position = if node.source[0] == Source::ScreenCanvasRoot { Source::ScreenCanvasRoot }
            else if node.driver.is_some() { Source::ParentGroup }
            else if matches!(self.mode, Mode::FitInParent | Mode::EnvelopeParent) && node.source == [Source::AspectRatioFitter; 2] { Source::AspectRatioFitter }
            else { Source::AuthoredRect };
        CanvasAspectFitStatus {
            canvas, entity: node.entity, mode: self.mode, size_sources: node.source, position_sources: [position; 2],
            parent: node.parent_entity, unscrolled_rect: node.placed, issue: self.plan.err(),
        }
    }
}

use super::{AspectRatioProbeFrame, FixtureNames};
use crate::{CanvasAspectFitIssue, CanvasFrame, CanvasLayoutAxisSource as Source, CanvasRuntime, CanvasViewport};
use bevy_ecs::prelude::{Entity, World};
use me_scene::{AspectRatioFitMode, AspectRatioFitter, RectTransform, SceneName, ScrollRect, scene_record_id};
use me_ui::{UiRect, rect_layout::CanvasRect};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct AspectRatioProbeReport {
    pub id: String,
    pub target_size: [u32; 2],
    pub dpi_scale: f32,
    pub nodes: Vec<ProbeNode>,
    pub points: Vec<ProbePointSample>,
    pub scroll: Vec<ProbeScroll>,
    pub capture: bool,
}

/// Document record ID when available, with the authored name for fixture lookup.
/// Unique names identify entities in fixtures built directly in memory.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ProbeNodeId {
    pub record_id: Option<u64>,
    pub name: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ProbeNode {
    pub node: ProbeNodeId,
    pub authored_rect: Option<RectTransform>,
    pub aspect_mode: Option<AspectRatioFitMode>,
    /// Preserves NaN, infinities and subnormal ratios in JSON.
    pub aspect_ratio_bits: Option<u32>,
    pub size_sources: Option<[Source; 2]>,
    pub position_sources: Option<[Source; 2]>,
    pub issue: Option<AspectRatioProbeIssue>,
    /// Parent-local [min_x, min_y, width, height] in Y-up layout units.
    pub unscrolled_rect: Option<[f32; 4]>,
    /// Same space as unscrolled_rect, after ScrollRect placement.
    pub effective_rect: Option<[f32; 4]>,
    pub layout_slot: Option<[f32; 4]>,
    /// [x, y, width, height] in top-left-origin render-target pixels.
    pub target_rect: Option<[f32; 4]>,
    /// Projected corners in local bottom-left, bottom-right, top-right, top-left order.
    pub target_quad: Option<[[f32; 2]; 4]>,
    /// Inherited axis-aligned clip or the coarse viewport clip for oriented nodes.
    pub target_clip: Option<[f32; 4]>,
    /// Final visible bounds in target pixels, with the host's window slot removed.
    pub clipped_target_rect: Option<[f32; 4]>,
    pub text_line_count: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind")]
pub enum AspectRatioProbeIssue {
    InvalidAspectRatio,
    AspectAxisConflict { sources: [Option<Source>; 2] },
    AspectParentPlacementConflict,
    AspectHeightDependency { node: ProbeNodeId, source: Source },
    AspectParentBoundsUnavailable,
    AspectSizeOutOfRange { axes: [bool; 2] },
    UnsupportedScreenCanvasRoot,
}

#[derive(Debug, Serialize)]
pub struct ProbePointSample {
    pub id: String,
    pub target: [f32; 2],
    pub hit: Option<ProbeHit>,
}

#[derive(Debug, Serialize)]
pub struct ProbeHit {
    pub node: ProbeNodeId,
    pub canvas: ProbeNodeId,
    pub interactable: bool,
}

#[derive(Debug, Serialize)]
pub struct ProbeScroll {
    pub node: ProbeNodeId,
    pub state: Option<ProbeScrollState>,
}

#[derive(Debug, Serialize)]
pub struct ProbeScrollState {
    pub viewport: ProbeNodeId,
    pub content: ProbeNodeId,
    pub normalized_position: [f32; 2],
    pub overflow: [f32; 2],
    pub offset: [f32; 2],
    pub viewport_size: [f32; 2],
    pub content_size: [f32; 2],
    pub fitted: bool,
}

impl AspectRatioProbeFrame {
    /// Observe the completed runtime frame through the same hit and clip paths
    /// as the host. Probe points also name the pixels for the host's capture.
    pub fn sample(&self, world: &World, runtime: &CanvasRuntime) -> Result<AspectRatioProbeReport, String> {
        self.sample_frame(world, runtime).map_err(|err| format!("AspectRatioProbe frame {:?}: {err}", self.id))
    }

    fn sample_frame(&self, world: &World, runtime: &CanvasRuntime) -> Result<AspectRatioProbeReport, String> {
        let frame = runtime.frame();
        let viewport = frame.view().map(|view| view.viewport).filter(|viewport| viewport.is_valid()).ok_or("missing completed Canvas viewport")?;
        let names = FixtureNames::new(world);
        let identify = |entity| {
            let record_id = scene_record_id(world, entity);
            let name = world.get::<SceneName>(entity).filter(|name| !name.0.trim().is_empty());
            if record_id.is_none() && !name.is_some_and(|name| names.resolve(&name.0).ok() == Some(entity)) {
                return Err("sampled entity needs a scene record ID or unique SceneName".to_owned());
            }
            Ok(ProbeNodeId { record_id, name: name.map(|name| name.0.clone()) })
        };
        let nodes = self.nodes.iter().map(|name| {
            let entity = names.resolve(name)?;
            sample_node(world, frame, viewport, entity, &identify)
        }).collect::<Result<_, _>>()?;
        let points = self.points.iter().map(|point| {
            let window = viewport.target_to_window(point.target).ok_or_else(|| format!("invalid probe point {:?}", point.id))?;
            let hit = frame.hit_test_detail(window).map(|hit| -> Result<_, String> {
                Ok(ProbeHit { node: identify(hit.entity)?, canvas: identify(hit.canvas)?, interactable: hit.interactable })
            }).transpose()?;
            Ok(ProbePointSample { id: point.id.clone(), target: point.target, hit })
        }).collect::<Result<_, String>>()?;
        let scroll = self.scroll.iter().map(|name| {
            let entity = names.resolve(name)?;
            if world.get::<ScrollRect>(entity).is_none() { return Err(format!("fixture node {name:?} requires ScrollRect")); }
            let state = runtime.scroll_status(world, entity).map(|scroll| -> Result<_, String> {
                Ok(ProbeScrollState {
                    viewport: identify(scroll.viewport)?, content: identify(scroll.content)?, normalized_position: scroll.normalized_position,
                    overflow: scroll.overflow, offset: scroll.offset, viewport_size: scroll.viewport_size, content_size: scroll.content_size, fitted: scroll.fitted,
                })
            }).transpose()?;
            Ok(ProbeScroll { node: identify(entity)?, state })
        }).collect::<Result<_, _>>()?;
        Ok(AspectRatioProbeReport { id: self.id.clone(), target_size: viewport.target_size, dpi_scale: viewport.dpi_scale, nodes, points, scroll, capture: self.capture })
    }
}

fn sample_node(world: &World, frame: &CanvasFrame, viewport: CanvasViewport, entity: Entity,
    identify: &impl Fn(Entity) -> Result<ProbeNodeId, String>,
) -> Result<ProbeNode, String> {
    let node = frame.node(entity);
    let aspect = frame.aspect_fit_status(entity);
    let size_sources = frame.layout_axis(entity, 0).zip(frame.layout_axis(entity, 1)).map(|(x, y)| [x.source, y.source]);
    let position_sources = aspect.map(|status| status.position_sources).or_else(|| size_sources.map(|sources| {
        let source = if sources[0] == Source::ScreenCanvasRoot { Source::ScreenCanvasRoot }
            else if frame.layout_driver(entity).is_some() { Source::ParentGroup }
            else { Source::AuthoredRect };
        [source; 2]
    }));
    let issue = aspect.and_then(|status| status.issue).map(|issue| -> Result<_, String> {
        use AspectRatioProbeIssue as Report;
        Ok(match issue {
            CanvasAspectFitIssue::InvalidAspectRatio => Report::InvalidAspectRatio,
            CanvasAspectFitIssue::AspectAxisConflict { sources } => Report::AspectAxisConflict { sources },
            CanvasAspectFitIssue::AspectParentPlacementConflict => Report::AspectParentPlacementConflict,
            CanvasAspectFitIssue::AspectHeightDependency { entity, source } => Report::AspectHeightDependency { node: identify(entity)?, source },
            CanvasAspectFitIssue::AspectParentBoundsUnavailable => Report::AspectParentBoundsUnavailable,
            CanvasAspectFitIssue::AspectSizeOutOfRange { axes } => Report::AspectSizeOutOfRange { axes },
            CanvasAspectFitIssue::UnsupportedScreenCanvasRoot => Report::UnsupportedScreenCanvasRoot,
        })
    }).transpose()?;
    let target_quad = node.and_then(|node| {
        let [left, bottom] = node.local_rect.min;
        let [right, top] = node.local_rect.max;
        let [a, b, c, d] = [[left, bottom], [right, bottom], [right, top], [left, top]].map(|point| frame.project_local(entity, point));
        Some([a?, b?, c?, d?])
    });
    let clipped_target_rect = frame.clipped_screen_rect(entity).and_then(|rect| {
        let [x, y] = viewport.window_to_target_unbounded([rect.x, rect.y])?;
        let [right, bottom] = viewport.window_to_target_unbounded([rect.x + rect.width, rect.y + rect.height])?;
        Some([x, y, right - x, bottom - y])
    });
    Ok(ProbeNode {
        node: identify(entity)?,
        authored_rect: world.get::<RectTransform>(entity).copied(),
        aspect_mode: aspect.map(|status| status.mode),
        aspect_ratio_bits: world.get::<AspectRatioFitter>(entity).map(|fitter| fitter.aspect_ratio.to_bits()),
        size_sources, position_sources, issue,
        unscrolled_rect: frame.unscrolled_layout_rect(entity).map(layout_rect),
        effective_rect: frame.effective_layout_rect(entity).map(layout_rect),
        layout_slot: frame.layout_slot(entity).map(layout_rect),
        target_rect: node.map(|node| pixel_rect(node.target_rect)),
        target_quad,
        target_clip: node.and_then(|node| node.clip).map(pixel_rect),
        clipped_target_rect,
        text_line_count: frame.text_intrinsic(entity).map(|text| text.line_count),
    })
}

fn layout_rect(rect: CanvasRect) -> [f32; 4] {
    let size = rect.size();
    [rect.min[0], rect.min[1], size.x, size.y]
}

fn pixel_rect(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

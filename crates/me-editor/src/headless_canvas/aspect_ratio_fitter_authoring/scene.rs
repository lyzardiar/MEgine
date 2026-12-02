//! Scene evidence from the real workspace tree, frame projection and Rect Tool picker.

use super::{CHILD, GAME, Mode, PARENT, RATIO, Value, Verification, VerifyResult, json, sync};
use crate::headless_canvas::auto_layout::center;
use crate::rect_tool::{self, RectDrag, RectHandle};
use crate::rect_tool_projection::{node_point, rect_point, scene_camera_plane};
use me_scene::{AspectRatioFitter, ContentFitMode, ContentSizeFitter, LayoutGroupKind, LinearLayout, RectTransform, UiLayoutElement, UiLayoutGroup};
use me_ui::{UiRect, WidgetKind, rect_layout::contains_pixel};
use me_ui_bridge::{CanvasAspectFitIssue as Issue, CanvasLayoutAxisSource as Source};
use std::path::Path;

const LOCK: &str = "scene_view::aspect_locked";
const RESIZE: &str = "scene_view::rect_resize";
const PARENT_GUIDE: &str = "scene_view::aspect_parent_stroke";
const RECOVER: &str = "scene_view::rect_recover";
const ASPECT: Source = Source::AspectRatioFitter;
const AUTHORED: Source = Source::AuthoredRect;
const GROUP: Source = Source::ParentGroup;
const FITTER: Source = Source::SelfFitter;

pub(super) fn enable(editor: &mut Verification) {
    editor.state.scene_is_2d = true;
    editor.state.show_gizmos = true;
    editor.state.rect_tool = true;
    sync(editor, GAME);
    assert!(rect_tool::focus(&mut editor.state, &mut editor.app), "focus the authoring fixture in Scene");
    editor.state.cam_distance *= 1.55;
}

#[derive(Clone, Copy)]
pub(super) struct Expected {
    pub size: [f32; 2],
    pub source: [Source; 2],
    pub position: Source,
    pub issue: Option<Issue>,
    pub locks: usize,
    pub resize: usize,
    pub recovery: Option<[bool; 2]>,
}

impl Expected {
    pub(super) fn parent(size: [f32; 2]) -> Self { Self { size, source: [ASPECT; 2], position: ASPECT, issue: None, locks: 4, resize: 0, recovery: None } }
    pub(super) fn ordinary(size: [f32; 2]) -> Self { Self { size, source: [AUTHORED; 2], position: AUTHORED, issue: None, locks: 0, resize: 8, recovery: None } }
    fn single(axis: usize, size: [f32; 2]) -> Self {
        let mut source = [ASPECT; 2];
        source[axis] = AUTHORED;
        Self { source, locks: 2, resize: 2, ..Self::ordinary(size) }
    }
}

fn handle(editor: &mut Verification, vp: UiRect, point: [f32; 2]) -> Option<RectHandle> {
    match rect_tool::begin(&mut editor.app, &editor.state, point, vp) {
        Some(RectDrag::Ui { handle, .. }) => Some(handle),
        _ => None,
    }
}

pub(super) fn record(editor: &mut Verification, output: &Path, checks: &mut Vec<Value>, step: &str, expected: Expected) -> VerifyResult {
    sync(editor, GAME);
    if expected.issue.is_some() { super::input::reveal(editor, "AspectFitter::Issue_0"); }
    let tree = editor.tree();
    let vp = crate::workspace::find_rect(&tree, "scene_view").expect("Scene viewport");
    let entity = editor.state.selected.expect("Scene selection");
    let frame = rect_tool::viewport_frame(&mut editor.app, vp, &editor.state);
    let status = frame.aspect_fit_status(entity).expect("Scene Aspect status");
    let node = frame.node(entity).expect("Scene Aspect node");
    let plane = scene_camera_plane(&editor.app.world, &frame, node.canvas, editor.state.scene_is_2d);
    let project = |x, y| node_point(&frame, entity, rect_point(node.local_rect, x, y), plane).unwrap().to_array();
    let size = status.unscrolled_rect.size().to_array();
    let markers = |name| tree.iter().filter(|(_, n)| n.name == name).map(|(_, n)| center(n.computed_rect)).collect::<Vec<_>>();
    let locks = markers(LOCK);
    let resize = markers(RESIZE);
    let recovery = markers(RECOVER);
    let parent = markers(PARENT_GUIDE);
    let label = |name| tree.iter().filter(|(_, n)| n.name.starts_with(name)).filter_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } => Some(text.clone()), _ => None,
    }).collect::<Vec<_>>();
    let hint = label("scene_view::aspect_hint::text");
    let inspector = label("AspectFitter::Issue_");
    let clip = crate::workspace::find_rect(&tree, "InspectorBody");
    let png = format!("{step}.png");
    let mut probes = Vec::new();
    let mut probe = |kind, point| {
        assert!(contains_pixel(vp, point), "{step} {kind} outside Scene: {point:?}, {vp:?}");
        let hit = handle(editor, vp, point);
        probes.push(json!({"kind":kind, "point":point, "handle":hit.map(|hit| format!("{hit:?}"))}));
        hit
    };
    for &point in &locks { assert_eq!(probe("locked marker", point), None, "{step} lock is transparent"); }
    let writable = status.size_sources.map(|source| source == AUTHORED);
    for &point in &resize {
        let Some(RectHandle::Resize(x, y)) = probe("resize marker", point) else { panic!("{step} resize marker is not draggable at {point:?}"); };
        assert!((x == 0 || writable[0]) && (y == 0 || writable[1]), "{step} writes a locked axis");
    }
    for &point in &recovery { assert_eq!(probe("zero-size recovery", point), expected.recovery.map(RectHandle::Recover)); }
    if expected.locks == 2 && expected.resize == 2 {
        for (x, y) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            assert!(!matches!(probe("hidden corner", project(x, y)), Some(RectHandle::Resize(..))), "{step} hidden corner can resize");
        }
    }
    if expected.size.into_iter().all(|size| size > 0.0) {
        let movable = expected.position == AUTHORED && entity != node.canvas;
        assert_eq!(probe("interior move", project(0, 0)), movable.then_some(RectHandle::Move), "{step} move permission");
    }
    checks.push(json!({"step":step, "scene_frame":true, "png":png, "viewport":[vp.x,vp.y,vp.width,vp.height], "camera_distance":editor.state.cam_distance,
        "mode":format!("{:?}", status.mode), "size":size, "rect_min":status.unscrolled_rect.min, "rect_max":status.unscrolled_rect.max,
        "size_sources":status.size_sources.map(|source| format!("{source:?}")), "position_sources":status.position_sources.map(|source| format!("{source:?}")),
        "issue":status.issue.map(|issue| format!("{issue:?}")), "locks":locks, "resize":resize, "recovery":recovery, "parent_guides":parent.len(),
        "scene_hint":hint, "inspector_diagnostic":inspector, "inspector_clip":clip.map(|r| [r.x,r.y,r.width,r.height]), "probes":probes}));
    assert!(size.into_iter().zip(expected.size).all(|(a, e)| (a-e).abs() <= 0.001), "{step} Scene size {size:?}, expected {:?}", expected.size);
    assert_eq!((status.size_sources, status.position_sources, status.issue), (expected.source, [expected.position; 2], expected.issue), "{step} Scene ownership");
    assert_eq!((locks.len(), resize.len(), recovery.len()), (expected.locks, expected.resize, usize::from(expected.recovery.is_some())), "{step} Scene markers");
    if expected.position == ASPECT {
        let relation = if status.mode == Mode::FitInParent { "Fits inside parent" } else { "Covers parent" };
        assert!(parent.len() > 4 && hint.iter().any(|text| text == relation), "{step} parent outline or relationship missing");
    } else { assert!(parent.is_empty(), "{step} parent guide survived fallback"); }
    if let Some(issue) = expected.issue {
        let reason = match issue {
            Issue::InvalidAspectRatio => "Ratio must be finite and greater than 0.",
            Issue::AspectAxisConflict { sources: [None, Some(GROUP)] } => "Height driven by Layout Group",
            Issue::AspectAxisConflict { sources: [None, Some(FITTER)] } => "Height driven by Content Size Fitter",
            Issue::AspectParentPlacementConflict => "Position driven by parent Layout Group",
            Issue::AspectHeightDependency { .. } => "Height is unavailable during width layout",
            Issue::AspectSizeOutOfRange { .. } => "Size is outside the supported range",
            Issue::AspectParentBoundsUnavailable => "Parent bounds unavailable",
            Issue::UnsupportedScreenCanvasRoot => "Root size driven by Viewport",
            _ => panic!("{step} missing expected conflict wording"),
        };
        assert!(hint.iter().any(|text| text == "Aspect inactive"), "{step} missing Scene fallback feedback");
        assert!(hint.join(" ").contains(reason) && inspector.join(" ").contains(reason), "{step} fallback reason {reason:?}");
    }
    editor.capture_tree(&tree, None, &output.join(png))?;
    Ok(())
}

pub(super) fn matrix(editor: &mut Verification, output: &Path, checks: &mut Vec<Value>) -> VerifyResult {
    super::select(editor, CHILD);
    enable(editor);
    let child = editor.entity(CHILD);
    let parent = editor.entity(PARENT);
    let set_mode = |editor: &mut Verification, mode| { editor.app.world.entity_mut(child).insert(AspectRatioFitter { mode, aspect_ratio: RATIO }); };
    let author = *editor.app.world.get::<RectTransform>(child).unwrap();
    let distance = editor.state.cam_distance;
    for (axis, mode, tag) in [(0, Mode::WidthControlsHeight, "width"), (1, Mode::HeightControlsWidth, "height")] {
        set_mode(editor, mode);
        editor.app.world.get_mut::<RectTransform>(child).unwrap().size_delta = if axis == 0 { [320.0, 90.0] } else { [160.0, 180.0] };
        for (suffix, zoom) in [("normal", 1.0), ("zoom-out", 1.55)] {
            editor.state.cam_distance = distance * zoom;
            record(editor, output, checks, &format!("ar-ue-02-{tag}-{suffix}"), Expected::single(axis, [320.0, 180.0]))?;
        }
    }
    editor.state.cam_distance = distance;
    editor.app.world.entity_mut(child).insert((author, UiLayoutElement { preferred_width: Some(320.0), preferred_height: Some(96.0), ..Default::default() }));
    let group = |x, y| UiLayoutGroup { kind: LayoutGroupKind::Horizontal(LinearLayout { child_control_width: x, child_control_height: y, ..Default::default() }), ..Default::default() };
    let fit_y = ContentSizeFitter { enabled: true, vertical_fit: ContentFitMode::PreferredSize, ..Default::default() };
    set_mode(editor, Mode::WidthControlsHeight);
    editor.app.world.entity_mut(parent).insert(group(true, true));
    let group_conflict = Expected { size: [320.0, 96.0], source: [GROUP; 2], position: GROUP, issue: Some(Issue::AspectAxisConflict { sources: [None, Some(GROUP)] }), locks: 0, resize: 0, recovery: None };
    for suffix in ["first", "steady"] { record(editor, output, checks, &format!("ar-ue-03-group-{suffix}"), group_conflict)?; }
    editor.app.world.entity_mut(parent).insert(group(true, false));
    record(editor, output, checks, "ar-ue-03-group-recovered", Expected { size: [320.0, 180.0], source: [GROUP, ASPECT], issue: None, locks: 2, ..group_conflict })?;
    editor.app.world.entity_mut(parent).remove::<UiLayoutGroup>();

    editor.app.world.get_mut::<UiLayoutElement>(child).unwrap().preferred_height = Some(72.0);
    editor.app.world.entity_mut(child).insert(fit_y);
    let fitter_conflict = Expected { source: [AUTHORED, FITTER], issue: Some(Issue::AspectAxisConflict { sources: [None, Some(FITTER)] }), resize: 2, ..Expected::ordinary([320.0, 72.0]) };
    for suffix in ["first", "steady"] { record(editor, output, checks, &format!("ar-ue-03-fitter-{suffix}"), fitter_conflict)?; }
    editor.app.world.entity_mut(child).remove::<ContentSizeFitter>();
    record(editor, output, checks, "ar-ue-03-fitter-recovered", Expected::single(0, [320.0, 180.0]))?;

    set_mode(editor, Mode::FitInParent);
    editor.app.world.entity_mut(parent).insert(group(false, false));
    let placement = Expected { position: GROUP, issue: Some(Issue::AspectParentPlacementConflict), ..Expected::ordinary(author.size_delta) };
    for suffix in ["first", "steady"] { record(editor, output, checks, &format!("ar-ue-03-placement-{suffix}"), placement)?; }
    editor.app.world.entity_mut(parent).remove::<UiLayoutGroup>();
    record(editor, output, checks, "ar-ue-03-placement-recovered", Expected::parent(super::FIT_SIZE))?;

    let old_name = editor.app.world.get::<me_scene::SceneName>(parent).unwrap().clone();
    editor.app.world.entity_mut(parent).insert((fit_y, UiLayoutElement { preferred_height: Some(300.0), ..Default::default() },
        me_scene::SceneName("ParentWithAnIntentionallyLongUnbrokenNameForNarrowInspectorHeightDependency".into())));
    let height = Expected { issue: Some(Issue::AspectHeightDependency { entity: parent, source: FITTER }), ..Expected::ordinary(author.size_delta) };
    for suffix in ["first", "steady"] { record(editor, output, checks, &format!("ar-ue-03-height-{suffix}"), height)?; }
    super::input::wrapped_conflict_focus(editor, output, checks)?;
    editor.app.world.entity_mut(parent).remove::<(ContentSizeFitter, UiLayoutElement)>();
    editor.app.world.entity_mut(parent).insert(old_name);
    record(editor, output, checks, "ar-ue-03-height-recovered", Expected::parent(super::FIT_SIZE))?;
    Ok(())
}

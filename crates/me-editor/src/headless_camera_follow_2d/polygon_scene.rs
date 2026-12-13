//! Headless Scene proof from the laid-out guide strokes and labels.

use super::*;
use crate::camera_follow_gizmos::{POLYGON_BOUNDS_STROKE, POLYGON_DRAFT_STROKE, POLYGON_PREVIEW_STROKE, POLYGON_VIEW_STROKE};
use me_base::Vec2;
use me_ui::WidgetKind;

fn labels(tree: &UiTree) -> Vec<&str> {
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == "scene_view::cam_follow_tag::lbl" => Some(text.as_str()),
        _ => None,
    }).collect()
}

fn ring(tree: &UiTree, state: &EditorState, name: &str, world: &[[f32; 2]], dashed: bool) -> Result<Value> {
    let strokes: Vec<_> = tree.iter().filter(|(_, node)| node.name == name).map(|(_, node)| node.computed_rect).collect();
    if world.is_empty() {
        require(strokes.is_empty(), format!("{name} should be hidden"))?;
        return Ok(Value::Null);
    }
    let viewport = rect(tree, "scene_view")?;
    let screen: Vec<_> = world.iter().map(|point| crate::rect_tool::screen_at(state, Vec2::from_array(*point).extend(0.0), viewport)).collect();
    let edges: Vec<_> = screen.iter().zip(screen.iter().cycle().skip(1)).map(|(&a, &b)| (a, b)).collect();
    let mut spans = vec![(f32::INFINITY, f32::NEG_INFINITY); edges.len()];
    for stroke in &strokes {
        let point = Vec2::from_array(center(*stroke));
        let (edge, distance, t) = edges.iter().enumerate().map(|(i, &(a, b))| {
            let delta = b - a;
            let t = ((point - a).dot(delta) / delta.length_squared()).clamp(0.0, 1.0);
            (i, point.distance(a + delta * t), t)
        }).min_by(|a, b| a.1.total_cmp(&b.1)).ok_or("missing guide edges")?;
        require(distance <= 0.25, format!("{name} stroke is {distance:.2}px away from the expected edge"))?;
        let (a, b) = edges[edge];
        let delta = b - a;
        let half = if delta.x.abs() >= delta.y.abs() { stroke.width / delta.x.abs() } else { stroke.height / delta.y.abs() } * 0.5;
        let span = &mut spans[edge];
        span.0 = span.0.min(t - half);
        span.1 = span.1.max(t + half);
    }
    for (i, ((a, b), (start, end))) in edges.into_iter().zip(spans).enumerate() {
        let tolerance = if dashed { 6.25 } else { 0.25 };
        let length = a.distance(b);
        require(start * length <= tolerance && (1.0 - end) * length <= tolerance, format!("{name} edge {} is incomplete", i + 1))?;
    }
    Ok(json!({"world": world, "scene_pixels": screen.iter().map(|point| point.to_array()).collect::<Vec<_>>(), "strokes": strokes.len()}))
}

impl Editor {
    pub(super) fn polygon_scene_evidence(&mut self, sample: &Value) -> Value {
        let result = (|| -> Result<Value> {
            let polygon_on = sample["shape"] == "ConvexPolygon";
            let vertices: Vec<[f32; 2]> = if polygon_on { serde_json::from_value(sample["vertices"].clone())? } else { Vec::new() };
            let corners: Vec<[f32; 2]> = if polygon_on && sample["virtual_view"] != true && !sample["corners"].is_null() {
                serde_json::from_value(sample["corners"].clone())?
            } else { Vec::new() };
            let tree = self.tree();
            let text = labels(&tree);
            let bounds = ring(&tree, &self.state, POLYGON_BOUNDS_STROKE, &vertices, false)?;
            let view = ring(&tree, &self.state, POLYGON_VIEW_STROKE, &corners, false)?;
            require(text.contains(&"Resolved View") == !corners.is_empty(), "Resolved View label does not match the presented corners")?;
            let status = if !polygon_on { None }
                else if sample["virtual_view"] == true { Some("Virtual view active".to_owned()) }
                else if corners.is_empty() { Some("Game view unavailable".to_owned()) }
                else if sample["status"] == "ViewportTooLarge" {
                    let overflow = sample["max_overflow"].as_f64().ok_or("missing overflow")?;
                    Some(format!("Viewport too large · Max overflow {overflow:.6} u"))
                } else { None };
            let observed = text.iter().copied().find(|label| label.starts_with("Viewport too large") || matches!(*label, "Virtual view active" | "Game view unavailable"));
            require(status.as_deref() == observed, format!("Scene diagnostic {observed:?}, expected {status:?}"))?;
            let suspended = tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Pixel Perfect suspended by Convex Polygon"));
            require(suspended == (sample["pixel_perfect_suspended"] == true), "Inspector pixel suspension summary did not match Game")?;
            Ok(json!({"passed": true, "bounds": bounds, "resolved_view": view, "diagnostic": observed, "pixel_perfect_suspended": suspended}))
        })();
        result.unwrap_or_else(|error| json!({"passed": false, "error": error.to_string()}))
    }

    pub(super) fn polygon_draft_preview(&mut self) -> Result<Value> {
        use crate::inspector_camera_follow_2d::polygon;
        self.open("CPC01-oblique")?;
        self.scene_2d(30.0);
        self.state.game_show_gizmos = true;
        let camera = self.camera()?;
        let bounds = [[-6.0, -6.0], [6.0, -6.0], [6.0, 6.0], [-6.0, 6.0]];
        self.app.world.get_mut::<CameraFollow2D>(camera).unwrap().bounds_vertices = bounds.to_vec();
        self.app.world.get_mut::<LocalTransform>(camera).unwrap().translation[0] = 8.0;
        let size = [320, 320];
        let baseline = self.render_game_slot(size)?;
        let history = self.app.world.resource::<TransactionLog>().undo_labels();
        if rect(&self.tree(), "CamFollow2DPolygonVertex:0:X").is_err() { self.click("Fold_CamFollow2DBounds")?; }
        let draft_bounds = bounds.map(|[x, y]| [x + 2.0, y]);
        for (i, [x, _]) in draft_bounds.into_iter().enumerate() {
            self.number(&format!("CamFollow2DPolygonVertex:{i}:X"), &x.to_string())?;
        }
        require(self.render_game_slot(size)? == baseline, "Game pixels changed before Apply with Game Gizmos on")?;
        let present = polygon::presentation(&self.app, camera);
        let candidate = self.app.world.resource::<crate::game_input::GameCameraFrame>().candidate_center;
        require(candidate == Some([8.0, 0.0]), format!("Expected a pre-constraint center of (8, 0), got {candidate:?}"))?;
        let draft = self.state.camera_follow.polygon.as_ref().ok_or("missing expanded polygon draft")?;
        let (preview, overflow) = polygon::preview(draft, &self.state, present).ok_or("missing draft preview")?;
        let game = present.frame.ok_or("missing committed Game frame")?.position.truncate();
        let preview_center = preview.iter().map(|point| Vec2::from_array(*point)).sum::<Vec2>() / 4.0;
        require(game.distance(Vec2::new(5.0, 0.0)) <= 1e-5 && preview_center.distance(Vec2::new(7.0, 0.0)) <= 1e-5,
            format!("Game center {game:?}, Preview center {preview_center:?}"))?;
        require(self.follow(camera)?.bounds_vertices == bounds && self.app.world.resource::<TransactionLog>().undo_labels() == history
            && !self.state.scene_dirty, "Draft changed the committed bounds, history or dirty state")?;
        let tree = self.tree();
        let text = labels(&tree);
        require(text.contains(&"Preview"), format!("Scene Preview label missing, overflow {overflow}, labels {text:?}"))?;
        let draft = ring(&tree, &self.state, POLYGON_DRAFT_STROKE, &draft_bounds, true)?;
        let guides = ring(&tree, &self.state, POLYGON_PREVIEW_STROKE, &[[6.0, -1.0], [8.0, -1.0], [8.0, 1.0], [6.0, 1.0]], true)?;
        let resolved = ring(&tree, &self.state, POLYGON_VIEW_STROKE, &[[4.0, -1.0], [6.0, -1.0], [6.0, 1.0], [4.0, 1.0]], false)?;
        self.state.open_dock_panel("game_view", "Game", &["scene_view"]);
        let tree = self.tree();
        require(rect(&tree, "game_view").is_ok() && !tree.iter().any(|(_, node)| node.name.starts_with("scene_view::cam_follow_")),
            "Game Gizmos showed Scene camera authoring overlays")?;
        // The preview is still a live draft. Finish the edit through its own
        // control so the next fixture cannot bypass the scene leave guard.
        self.click("CamFollow2DPolygonCancel")?;
        require(self.state.camera_follow.polygon.is_none() && self.follow(camera)?.bounds_vertices == bounds
            && self.app.world.resource::<TransactionLog>().undo_labels() == history && !self.state.scene_dirty,
            "Cancelling the preview changed the saved polygon or its history")?;
        Ok(json!({"candidate_center": candidate, "preview_center": preview_center.to_array(), "game_center_before_apply": game.to_array(),
            "game_pixels_unchanged": true, "game_authoring_overlays": 0, "draft": draft, "preview": guides, "resolved_view": resolved}))
    }
}

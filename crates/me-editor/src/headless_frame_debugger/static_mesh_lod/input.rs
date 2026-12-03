use super::{CTRL, INSPECTOR, Probe, Result, WINDOW, require};
use crate::{controls::hover_name, theme_ext::pk};
use me_ui::{UiNode, UiRect, UiTree, WidgetKind, rect_layout::intersect_rect};
use serde::Serialize;
use serde_json::json;
use winit::{dpi::PhysicalPosition, event::MouseScrollDelta, keyboard::{KeyCode, ModifiersState}};

pub(super) const PREVIEW: &str = "LodGroup_ScenePreview";
pub(super) const ADD: &str = "LodGroup_AddLevel";
pub(super) const BOUNDS: &str = "LodGroup_RecalculateBounds";
pub(super) const DIAMETER: &str = "LodGroup_Diameter";
pub(super) const BAR: &str = "LodGroup_Bar::track";
pub(super) const THRESHOLD: &str = "LodGroup_Threshold_0";

pub(super) fn bounds(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn node<'a>(tree: &'a UiTree, id: &str) -> Result<&'a UiNode> {
    tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).ok_or_else(|| format!("missing Editor UI node {id}").into())
}

pub(super) fn clip(tree: &UiTree, target: &UiNode) -> Option<UiRect> {
    let mut output = UiRect { x: 0.0, y: 0.0, width: WINDOW[0] as f32, height: WINDOW[1] as f32 };
    let mut parent = target.parent;
    while let Some(ancestor) = parent.and_then(|id| tree.get(id)) {
        if ancestor.style.clip_children { output = intersect_rect(output, ancestor.computed_rect)?; }
        parent = ancestor.parent;
    }
    Some(output)
}

pub(super) fn fits(inner: UiRect, outer: UiRect) -> bool {
    outer.contains(inner.x + 0.01, inner.y + 0.01) && outer.contains(inner.x + inner.width - 0.01, inner.y + inner.height - 0.01)
}

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct Bar { width: f32, edges: Vec<f32> }

impl Probe<'_> {
    pub(super) fn separate_rows<const N: usize>(&mut self, ids: [&str; N]) -> Result {
        let tree = self.editor.tree();
        let rects = ids.into_iter().map(|id| node(&tree, id).map(|node| (id, bounds(node.computed_rect)))).collect::<Result<Vec<_>>>()?;
        self.steps.push(json!({"step": "independent-operation-rows", "rows": rects}));
        require(rects.iter().all(|(_, r)| r[3] >= 24.0) && rects.windows(2).all(|pair| pair[0].1[1] + pair[0].1[3] <= pair[1].1[1] + 0.01),
            "LOD author controls do not occupy separate 24px rows in focus order")
    }

    pub(super) fn scroll(&mut self, distance: f32) -> Result {
        let tree = self.editor.tree();
        let [x, y] = center(node(&tree, "InspectorBody")?.computed_rect);
        let before = self.editor.state.insp_scroll;
        self.editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.editor.state, &mut self.editor.app);
        self.editor.controls.handle_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -f64::from(distance))), Some(&tree), &mut self.editor.state, &mut self.editor.app);
        self.steps.push(json!({"wheel": distance, "point": [x,y], "before": before, "after": self.editor.state.insp_scroll}));
        Ok(())
    }

    pub(super) fn reveal(&mut self, id: &str) -> Result {
        for _ in 0..4 {
            let tree = self.editor.tree();
            let field = node(&tree, id)?;
            let screen = clip(&tree, field).ok_or("Inspector clip is empty")?;
            if fits(field.computed_rect, screen) { return Ok(()); }
            let before = self.editor.state.insp_scroll;
            let delta = center(field.computed_rect)[1] - center(screen)[1];
            self.scroll(delta)?;
            if before == self.editor.state.insp_scroll { break; }
        }
        Err(format!("could not reveal {id} via Inspector wheel").into())
    }

    fn point(&mut self, id: &str, kind: &str, expected: Option<&str>) -> Result<[f32; 2]> {
        self.reveal(id)?;
        let tree = self.editor.tree();
        let field = node(&tree, id)?;
        let rect = field.computed_rect;
        let cut = clip(&tree, field).ok_or("Inspector clip is empty")?;
        let pane = node(&tree, "InspectorBody")?.computed_rect;
        let section = node(&tree, "LodGroup_Fields").ok().map(|node| node.computed_rect);
        let [x, y] = center(rect);
        let point = if kind == "outside" { [rect.x - 1.0, y] } else { [x, y] };
        let raw = tree.hit_test(point[0], point[1]).and_then(|node| tree.get(node)).map(|node| node.name.as_str());
        let hit = hover_name(&tree, point[0], point[1]);
        self.steps.push(json!({"input": kind, "id": id, "rect": bounds(rect), "clip": bounds(cut), "hit_rect": intersect_rect(rect, cut).map(bounds),
            "inspector_body": bounds(pane), "lod_fields": section.map(bounds), "scroll": self.editor.state.insp_scroll, "point": point, "hit": hit,
            "raw_hit": raw, "expected": expected}));
        require((pane.width - INSPECTOR).abs() <= 1.0, format!("InspectorBody measured {:.1}px", pane.width))?;
        if id.starts_with("LodGroup_") && (!id.contains("::") || id.ends_with("::disabled")) {
            require(rect.height >= 24.0 && rect.width >= 24.0 && fits(rect, cut), format!("{id} has no complete 24px operation row in the viewport"))?;
            if let Some(section) = section {
                require((rect.x - section.x - 8.0).abs() <= 0.5 && (rect.width - section.width + 16.0).abs() <= 0.5,
                    format!("{id} does not fill the usable LOD Inspector row"))?;
            }
        }
        let valid = expected.map_or_else(|| !hit.starts_with("LodGroup_") || hit == "LodGroup_Fields", |expected| hit == expected);
        require(valid, format!("{id} {kind} hit {hit:?}, expected {expected:?}"))?;
        Ok(point)
    }

    pub(super) fn click(&mut self, id: &str) -> Result {
        let point = self.point(id, "center", Some(id))?;
        self.editor.click_at(point);
        Ok(())
    }

    pub(super) fn click_child(&mut self, id: &str, suffix: &str) -> Result {
        let point = self.point(&format!("{id}::{suffix}"), suffix, Some(id))?;
        self.editor.click_at(point);
        Ok(())
    }

    pub(super) fn passive_click(&mut self, id: &str, kind: &str) -> Result {
        let before = self.record(&format!("{kind}-{id}-before"))?;
        let point = self.point(id, kind, None)?;
        self.editor.click_at(point);
        let after = self.record(&format!("{kind}-{id}-after"))?;
        require(before == after, format!("{id} {kind} unexpectedly wrote an author transaction"))
    }

    pub(super) fn labels(&mut self, prefix: &str) -> String {
        let tree = self.editor.tree();
        tree.iter().filter_map(|(_, node)| {
            let WidgetKind::Label { text, .. } = &node.kind else { return None; };
            node.name.starts_with(prefix).then_some(text.as_str())
        }).collect::<Vec<_>>().join(" ")
    }

    pub(super) fn expect_label(&mut self, prefix: &str, expected: &str) -> Result {
        let label = self.labels(prefix);
        self.steps.push(json!({"id": prefix, "label": label, "expects": expected}));
        require(label.contains(expected), format!("{prefix} reads {label:?}, expected {expected:?}"))
    }

    pub(super) fn type_text(&mut self, text: &str) {
        self.editor.key(KeyCode::KeyA, CTRL);
        self.editor.controls.handle_ime_commit(text, &mut self.editor.state);
    }

    pub(super) fn edit(&mut self, id: &str, text: &str, end: KeyCode) -> Result {
        self.click(id)?;
        self.type_text(text);
        let tree = self.editor.tree();
        let draft = node(&tree, id)?;
        self.steps.push(json!({"id": id, "ime_commit": text, "terminal_key": format!("{end:?}")}));
        require(matches!(&draft.kind, WidgetKind::TextInput { value, focused: true, .. } if value == text), format!("{id}: routed text did not reach the focused draft"))?;
        self.tap(end);
        Ok(())
    }

    pub(super) fn tab_expect(&mut self, reverse: bool, expected: &str) -> Result {
        let old_scroll = self.editor.state.insp_scroll;
        self.editor.key(KeyCode::Tab, if reverse { ModifiersState::SHIFT } else { ModifiersState::empty() });
        let tree = self.editor.tree();
        let selection: Vec<_> = tree.iter().filter_map(|(_, node)| (node.name.starts_with("LodGroup_") && !node.name.contains("::")
            && node.style.border_color == pk::PINK).then_some(node.name.as_str())).collect();
        let target = node(&tree, expected)?;
        let visible = clip(&tree, target).is_some_and(|clip| fits(target.computed_rect, clip));
        self.steps.push(json!({"key": if reverse { "Shift+Tab" } else { "Tab" }, "focused": selection, "expected": expected,
            "visible": visible, "rect": bounds(target.computed_rect), "old_scroll": old_scroll, "scroll": self.editor.state.insp_scroll}));
        require(selection == [expected] && visible, format!("Tab expected visible {expected}, got focus {selection:?} (visible={visible})"))
    }

    pub(super) fn bar(&mut self, name: &str, thresholds: &[f32]) -> Result<Bar> {
        let tree = self.editor.tree();
        let track_node = node(&tree, BAR)?;
        let track = track_node.computed_rect;
        let visible = clip(&tree, track_node).and_then(|clip| intersect_rect(track, clip));
        let mut edges = Vec::new();
        let rects: Vec<_> = (0..thresholds.len()).map(|index| node(&tree, &format!("LodGroup_Bar::edge{index}")).map(|node| node.computed_rect)).collect::<Result<_>>()?;
        let edge_count = tree.iter().filter(|(_, node)| node.name.starts_with("LodGroup_Bar::edge")).count();
        for (rect, threshold) in rects.iter().zip(thresholds) {
            let offset = rect.x - track.x;
            let expected = ((1.0 - threshold) * track.width).min(track.width - 1.0);
            require((offset - expected).abs() < 1.1, format!("{name}: rendered bar edge {offset:.2} differs from {expected:.2}"))?;
            edges.push(offset);
        }
        let bar = Bar { width: track.width, edges };
        self.steps.push(json!({"step": name, "threshold_bar": bar, "track": bounds(track), "visible_track": visible.map(bounds),
            "inspector_body": bounds(node(&tree, "InspectorBody")?.computed_rect), "edge_rects": rects.into_iter().map(bounds).collect::<Vec<_>>() }));
        require(edge_count == thresholds.len(), format!("{name}: bar has {edge_count} boundaries for {} levels", thresholds.len()))?;
        Ok(bar)
    }
}

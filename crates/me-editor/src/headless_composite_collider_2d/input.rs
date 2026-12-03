use super::{INSPECTOR_WIDTH, SIZE, Editor, Result, require};
use crate::{controls_ctx::hover_name, dock_host::DOCK_SPLIT_PX, state::OpenMenu};
use me_base::{Vec2, Vec3};
use me_ecs::Entity;
use me_physics::{CompositeMember2D, QueryFilter2D, RuntimeBodyBinding, sample_physics_2d};
use me_scene::{TransactionLog, scene_record_id};
use me_ui::{DockNode, DockTab, SplitAxis, UiNodeId, UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::path::Path;
use winit::{event::ElementState, keyboard::{KeyCode, ModifiersState}};

pub(super) struct Probe {
    pub editor: Editor,
    pub steps: Vec<Value>,
    capture: bool,
}

pub(super) const CTRL: ModifiersState = ModifiersState::CONTROL;

impl Probe {
    pub fn new(editor: Editor, capture: bool) -> Self { Self::with_layout(editor, capture, SIZE[0], INSPECTOR_WIDTH) }

    pub fn with_layout(mut editor: Editor, capture: bool, width: u32, inspector: f32) -> Self {
        let tabs = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
        let left = 172.0;
        let width = width as f32;
        let right = width - left - 2.0 * DOCK_SPLIT_PX;
        editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (left + 0.25) / (width - DOCK_SPLIT_PX), first: tabs("hierarchy", "Hierarchy"),
            second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (right - inspector + 0.25) / right, first: tabs("scene_view", "Scene"), second: tabs("inspector", "Inspector") }) };
        Self { editor, steps: Vec::new(), capture }
    }

    pub fn open(&mut self, path: &Path) -> Result {
        self.editor.open_path(path)?;
        self.editor.state.frame_2d_scene();
        self.editor.state.rect_tool = false;
        self.editor.state.cam_target = Vec3::new(2.0, 0.0, 0.0);
        self.editor.state.cam_distance = 9.0;
        self.steps.push(json!({"input": "open", "scene": path}));
        Ok(())
    }

    pub fn entity(&mut self, id: u64) -> Result<Entity> { self.editor.entity(id) }
    pub fn stable(&self, entity: Entity) -> Option<u64> { scene_record_id(&self.editor.app.world, entity) }
    pub fn selected(&self) -> Option<u64> { self.editor.state.selected.and_then(|e| self.stable(e)) }

    pub fn history(&self) -> [usize; 2] {
        let log = self.editor.app.world.resource::<TransactionLog>();
        [log.undo_len(), log.redo_len()]
    }

    pub fn expect_history(&self, expected: [usize; 2]) -> Result {
        require(self.history() == expected, || format!("expected history {expected:?}, got {:?}", self.history()))
    }

    pub fn binding(&mut self, id: u64) -> Result<RuntimeBodyBinding> {
        let entity = self.entity(id)?;
        Ok(self.editor.app.world.get::<CompositeMember2D>(entity).map_or(RuntimeBodyBinding::Unassigned, |member| member.group))
    }

    pub fn select(&mut self, id: u64) -> Result {
        let entity = self.entity(id)?;
        self.click(&format!("EntityRow_{}", entity.to_bits()))?;
        require(self.selected() == Some(id), || format!("Hierarchy did not select stable ID {id}"))
    }

    pub fn key(&mut self, key: KeyCode, mods: ModifiersState) {
        let before = self.history();
        self.editor.key(key, mods);
        self.steps.push(json!({"input": "key", "key": format!("{key:?}"), "modifiers": format!("{mods:?}"), "selected": self.selected(),
            "history_before": before, "history_after": self.history(), "focus_panel": format!("{:?}", self.editor.state.focus_panel),
            "focus": format!("{:?}", self.editor.state.focused_input)}));
    }

    pub fn hover(&mut self, id: &str) -> Result {
        let tree = self.editor.tree();
        let point = midpoint(node_rect(&tree, id)?);
        let hit = hover_name(&tree, point[0], point[1]);
        self.steps.push(json!({"input": "hover", "control": id, "point": point, "hit": hit}));
        require(hit == id, || format!("{id}: hover hit {hit:?}"))?;
        self.editor.move_to(point);
        Ok(())
    }

    pub fn click(&mut self, id: &str) -> Result {
        let tree = self.editor.tree();
        let rect = node_rect(&tree, id)?;
        let point = midpoint(rect);
        let hit = hover_name(&tree, point[0], point[1]);
        if hit != id { self.steps.push(json!({"input": "miss", "target": id, "point": point, "hit": hit, "rect": rect_json(rect)})); }
        require(hit == id, || format!("{id}: center {point:?} hit {hit:?}, rect {rect:?}"))?;
        self.click_at(id, point);
        Ok(())
    }

    fn click_at(&mut self, label: &str, point: [f32; 2]) {
        let tree = self.editor.tree();
        let hit = hover_name(&tree, point[0], point[1]);
        let before = self.history();
        self.editor.move_to(point);
        for edge in [ElementState::Pressed, ElementState::Released] { self.editor.edge(edge); }
        self.steps.push(json!({"input": "pointer", "control": label, "point": point, "hit": hit, "selected": self.selected(),
            "history_before": before, "history_after": self.history(), "menu": format!("{:?}", self.editor.state.open_menu), "feedback": self.editor.state.status_message}));
    }

    pub fn reveal(&mut self, id: &str) -> Result<UiTree> {
        for _ in 0..5 {
            let tree = self.editor.tree();
            let rect = node_rect(&tree, id)?;
            let body = node_rect(&tree, "InspectorBody")?;
            let p = midpoint(rect);
            if body.contains(p[0], p[1]) { return Ok(tree); }
            let before = self.editor.state.insp_scroll;
            let lines = (midpoint(body)[1] - p[1]) / 66.0;
            self.editor.move_to(midpoint(body));
            self.editor.wheel(lines);
            let after = self.editor.state.insp_scroll;
            self.steps.push(json!({"input": "wheel", "target": id, "lines": lines, "offset_before": before, "offset_after": after}));
            require(before != after, || format!("could not reveal {id}, scroll stayed {before}"))?;
        }
        Err(format!("scroll did not reveal {id}"))
    }

    pub fn control(&mut self, id: &str) -> Result<[f32; 2]> {
        let tree = self.reveal(id)?;
        let (node, rect) = node(&tree, id)?;
        let visible = clipped_rect(&tree, node);
        let center = midpoint(rect);
        let side = [rect.x - 1.0, center[1]];
        let center_hit = hover_name(&tree, center[0], center[1]);
        let side_hit = hover_name(&tree, side[0], side[1]);
        let icon = tree.iter().find(|(_, child)| child.name.starts_with(&format!("{id}::")) && matches!(child.kind, WidgetKind::Icon { .. }))
            .map(|(_, child)| midpoint(child.computed_rect));
        let icon_hit = icon.map(|p| hover_name(&tree, p[0], p[1]));
        self.steps.push(json!({"probe": "inspector-hit", "control": id, "rect": rect_json(rect), "clip": visible.map(rect_json),
            "center": center, "center_hit": center_hit, "icon": icon, "icon_hit": icon_hit, "outside": side, "outside_hit": side_hit}));
        require(rect.height >= 24.0 && visible.is_some_and(|r| r.contains(center[0], center[1])) && center_hit == id && side_hit != id
            && icon_hit.as_ref().is_none_or(|hit| hit == id), || format!("{id}: control hit or clipping mismatch (center {center_hit:?}, icon {icon_hit:?}, outside {side_hit:?})"))?;
        let before = (self.selected(), self.history());
        self.click_at(&format!("{id}.outside"), side);
        require(before == (self.selected(), self.history()) && self.editor.state.open_menu == OpenMenu::None, || format!("{id}: outside click performed an action"))?;
        self.click_at(id, center);
        Ok(center)
    }

    pub fn blocked(&mut self, id: &str, edit_center: [f32; 2]) -> Result {
        let tree = self.reveal(id).unwrap_or_else(|_| self.editor.tree());
        let row = tree.iter().find(|(_, n)| n.name == id || n.name.starts_with(&format!("{id}::")) && matches!(n.kind, WidgetKind::Button { .. }));
        let point = row.map_or(edit_center, |(_, n)| midpoint(n.computed_rect));
        let hit = hover_name(&tree, point[0], point[1]);
        self.steps.push(json!({"probe": "read-only-center", "control": id, "point": point, "hit": hit}));
        require(hit != id, || format!("read-only {id} remains hittable at {point:?}"))?;
        let before = self.history();
        self.click_at(&format!("{id}.readonly"), point);
        require(self.history() == before && self.editor.state.open_menu == OpenMenu::None, || format!("read-only {id} accepted an input"))
    }

    pub fn text_contains(&mut self, prefix: &str, expected: &str) -> Result {
        let tree = self.editor.tree();
        let mut lines: Vec<_> = tree.iter().filter_map(|(_, n)| match &n.kind {
            WidgetKind::Label { text, .. } if n.name.starts_with(prefix) => Some((n.computed_rect.y, text.as_str())),
            _ => None,
        }).collect();
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        let text = lines.into_iter().map(|(_, text)| text).collect::<Vec<_>>().join(" ");
        require(text.contains(expected), || format!("{prefix}: expected {expected:?}, got {text:?}"))
    }

    pub fn expect_wrap(&mut self, label: &str) -> Result {
        let id = format!("{label}::display");
        let tree = self.reveal(&id)?;
        let (node, _) = node(&tree, &id)?;
        let block = tree.get(node).unwrap();
        let items: Vec<_> = block.children.iter().filter_map(|&child| tree.get(child).map(|line| (line.name.as_str(), line.computed_rect, clipped_rect(&tree, child)))).collect();
        let body = node_rect(&tree, "InspectorBody")?;
        self.steps.push(json!({"probe": "wrapped-label", "control": label,
            "lines": items.iter().map(|(id, r, clip)| json!({"id": id, "rect": rect_json(*r), "clip": clip.map(rect_json)})).collect::<Vec<_>>() }));
        require(block.style.hit_test_transparent && items.len() >= 2 && items.iter().all(|(_, r, _)| r.x >= body.x && r.x + r.width <= body.x + body.width + 0.01),
            || format!("{label} did not wrap into inert lines inside the {INSPECTOR_WIDTH}px Inspector"))
    }

    pub fn check_read_only_tab_order(&mut self, locate: &str, excluded: &[&str]) -> Result {
        self.key(KeyCode::Digit3, CTRL);
        require(self.editor.state.focus_panel == crate::state::FocusPanel::Inspector, || "Ctrl+3 did not focus the Inspector for Tab traversal".into())?;
        let mut targets = Vec::new();
        for _ in 0..64 {
            self.editor.tree();
            self.editor.key(KeyCode::Tab, ModifiersState::empty());
            let Some(target) = self.editor.state.physics_ui.keyboard_target.clone() else { break };
            if targets.contains(&target) { break; }
            targets.push(target);
        }
        self.steps.push(json!({"input": "tab-traversal", "targets": targets}));
        require(targets.iter().any(|target| target == locate) && targets.iter().all(|target| !excluded.contains(&target.as_str())),
            || format!("read-only focus traversal did not keep only the applicable Composite actions: {targets:?}"))
    }

    pub fn rejected_option(&mut self, id: &str) -> Result {
        let tree = self.editor.tree();
        let rect = node_rect(&tree, id)?;
        let before = (self.history(), self.editor.state.open_menu);
        self.click_at(&format!("{id}.rejected"), midpoint(rect));
        let after = (self.history(), self.editor.state.open_menu);
        require(after == before && self.steps.last().is_some_and(|step| step["hit"] != id), || format!("disabled option {id} accepted an input"))
    }

    pub fn checkpoint(&mut self, label: &str, groups: &[u64], members: &[u64]) -> Result {
        let tree = self.editor.tree();
        let body = node_rect(&tree, "InspectorBody")?;
        require((body.width - INSPECTOR_WIDTH).abs() < 0.01, || format!("expected {INSPECTOR_WIDTH}px Inspector, got {}px", body.width))?;
        let groups: Vec<_> = groups.iter().map(|&id| (id, self.entity(id).ok())).collect();
        let members: Vec<_> = members.iter().map(|&id| (id, self.entity(id).ok())).collect();
        let frame = crate::composite_scene::frame(&self.editor.app, &self.editor.state);
        let groups: Vec<_> = groups.into_iter().map(|(id, entity)| {
            let publication = entity.and_then(|e| frame.as_ref()?.composite_snapshot(e));
            let issue = entity.and_then(|e| frame.as_ref()?.composite_group_issue(e));
            json!({"stable_id": id, "exists": entity.is_some(), "issue": issue.map(|i| format!("{i:?}")), "publication": publication.map(|p| json!({
                "generation": p.generation, "area": p.area, "rings": p.rings.iter().map(|r| json!({"hole": r.is_hole, "island": r.island, "vertices": r.vertices})).collect::<Vec<_>>()
            }))})
        }).collect();
        let members: Vec<_> = members.into_iter().map(|(id, entity)| {
            let authored = entity.and_then(|e| self.editor.app.world.get::<CompositeMember2D>(e).map(|m| m.group));
            let status = entity.and_then(|e| frame.as_ref()?.composite_member_status(e));
            let owner = match status {
                Some(me_physics::CompositeMemberStatus2D::Consumed { group }) => self.stable(group),
                Some(me_physics::CompositeMemberStatus2D::Fallback { group: Some(group), .. }) => self.stable(group),
                _ => None,
            };
            json!({"stable_id": id, "binding": authored, "status": status.map(|s| format!("{s:?}")), "published_group": owner})
        }).collect();
        drop(frame);
        let nodes: Vec<_> = tree.iter().filter(|(_, n)| n.name.contains("Composite") || n.name.starts_with("InspectorPlayNotice") || n.name.starts_with("scene_view::composite_")
            && !n.name.starts_with(crate::composite_scene::STROKE_PREFIX)).map(|(id, n)| {
            let text = match &n.kind { WidgetKind::Label { text, .. } => Some(text.as_str()), WidgetKind::Button { label, .. } => Some(label.as_str()), _ => None };
            let point = midpoint(n.computed_rect);
            json!({"id": n.name, "text": text, "rect": rect_json(n.computed_rect), "clip": clipped_rect(&tree, id).map(rect_json), "hit": hover_name(&tree, point[0], point[1])})
        }).collect();
        self.steps.push(json!({"checkpoint": label, "frame_sequence": self.steps.len(), "inspector": rect_json(body), "scroll": self.editor.state.insp_scroll,
            "groups": groups, "members": members, "nodes": nodes, "scene_strokes": scene_strokes(&tree), "selected": self.selected(), "history": self.history(),
            "playing": self.editor.state.is_playing, "paused": self.editor.state.is_paused, "fixed_step": self.fixed_step(),
            "editor_play_steps": self.editor.state.play_step_count}));
        if self.capture {
            let name = format!("{label}.png");
            self.editor.capture_tree(&tree, &name)?;
            self.steps.last_mut().unwrap()["frame"] = json!(name);
        }
        Ok(())
    }

    pub fn preview_owners(&mut self, point: [f32; 2]) -> Vec<u64> {
        self.editor.tree();
        let owners: Vec<_> = crate::composite_scene::frame(&self.editor.app, &self.editor.state).into_iter()
            .flat_map(|frame| frame.intersect_point(Vec2::from_array(point), QueryFilter2D::default())).filter_map(|entity| self.stable(entity)).collect();
        self.steps.push(json!({"probe": "point", "point": point, "owners": owners, "fixed_step": self.fixed_step()}));
        owners
    }

    pub fn fixed_step(&self) -> u64 {
        if self.editor.state.is_playing { sample_physics_2d(&self.editor.app.world, &[], &[], &[]).fixed_step } else { 0 }
    }

    pub fn generation(&mut self, group: u64) -> Result<u64> {
        let entity = self.entity(group)?;
        crate::composite_scene::frame(&self.editor.app, &self.editor.state).and_then(|frame| frame.composite_snapshot(entity).map(|snapshot| snapshot.generation))
            .ok_or_else(|| format!("group #{group} has no published generation"))
    }

    pub fn expect_scene_strokes(&mut self, present: &[&str], absent: &[&str]) -> Result {
        let strokes = scene_strokes(&self.editor.tree());
        require(present.iter().all(|k| strokes.contains_key(*k)) && absent.iter().all(|k| !strokes.contains_key(*k)),
            || format!("Scene strokes differ from the selected source's publication: {strokes:?}"))
    }
}

pub(super) fn scene_strokes(tree: &UiTree) -> std::collections::BTreeMap<String, usize> {
    let mut counts = std::collections::BTreeMap::new();
    for kind in tree.iter().filter_map(|(_, n)| n.name.strip_prefix(crate::composite_scene::STROKE_PREFIX))
        .filter(|kind| matches!(*kind, "Outer" | "Hole" | "Authored" | "Fallback")) {
        *counts.entry(kind.to_owned()).or_default() += 1;
    }
    counts
}

pub(super) fn node_rect(tree: &UiTree, name: &str) -> Result<UiRect> { node(tree, name).map(|(_, rect)| rect) }

fn node(tree: &UiTree, name: &str) -> Result<(UiNodeId, UiRect)> {
    tree.iter().find(|(_, node)| node.name == name).map(|(id, node)| (id, node.computed_rect)).ok_or_else(|| format!("missing control {name}"))
}

pub(super) fn clipped_rect(tree: &UiTree, id: UiNodeId) -> Option<UiRect> {
    let node = tree.get(id)?;
    let mut rect = node.computed_rect;
    let mut parent = node.parent;
    while let Some(id) = parent {
        let node = tree.get(id)?;
        parent = node.parent;
        if !node.style.clip_children && parent.is_some() { continue; }
        let clip = node.computed_rect;
        let x = rect.x.max(clip.x);
        let y = rect.y.max(clip.y);
        rect = UiRect { x, y, width: (rect.x + rect.width).min(clip.x + clip.width) - x, height: (rect.y + rect.height).min(clip.y + clip.height) - y };
        if rect.width <= 0.0 || rect.height <= 0.0 { return None; }
    }
    (rect.width > 0.0 && rect.height > 0.0).then_some(rect)
}

fn midpoint(r: UiRect) -> [f32; 2] { [r.x + r.width * 0.5, r.y + r.height * 0.5] }
pub(super) fn rect_json(r: UiRect) -> [f32; 4] { [r.x, r.y, r.width, r.height] }

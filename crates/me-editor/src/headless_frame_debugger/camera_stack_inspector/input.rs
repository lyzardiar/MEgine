use super::{Probe, Result, require};
use crate::controls::hover_name;
use me_gpu::OffscreenCaptureTarget;
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, WidgetKind};
use serde::Serialize;
use winit::{dpi::PhysicalPosition, event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

#[derive(Serialize)]
pub(super) struct Hit { name: String, rect: [f32; 4], center: [f32; 2], hit: String, workspace: [u32; 2] }

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

impl Probe<'_> {
    pub(super) fn workspace(&mut self, [width, height]: [u32; 2], inspector: f32) {
        self.editor.target = OffscreenCaptureTarget::new(&self.editor.gpu, width, height);
        let tabs = |id: &str, title: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
        let split = crate::workspace::SPLIT;
        let hierarchy = 160.0;
        let remaining = width as f32 - hierarchy - 2.0 * split;
        self.editor.state.show_activity_bar = false;
        self.editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: hierarchy / (width as f32 - split), first: tabs("hierarchy", "Hierarchy"),
            second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (remaining - inspector) / remaining,
                first: tabs("game_view", "Game"), second: tabs("inspector", "Inspector") }) };
        self.editor.state.dock.maximized = None;
    }

    pub(super) fn locate<const N: usize>(&mut self, names: [&str; N], require_hit: bool) -> Result<[[f32; 2]; N]> {
        let mut latest = Vec::new();
        for _ in 0..8 {
            let tree = self.editor.tree();
            let mut points = [[0.0; 2]; N];
            latest.clear();
            for (index, name) in names.into_iter().enumerate() {
                let rect = crate::workspace::find_rect(&tree, name).ok_or_else(|| format!("missing Inspector node {name}"))?;
                let at = center(rect);
                points[index] = at;
                latest.push(Hit { name: name.into(), rect: [rect.x, rect.y, rect.width, rect.height], center: at, hit: hover_name(&tree, at[0], at[1]),
                    workspace: [self.editor.target.width, self.editor.target.height] });
            }
            let pane = crate::workspace::find_rect(&tree, "InspectorBody").ok_or("InspectorBody is absent")?;
            let visible = |hit: &Hit| (0.0..self.editor.target.width as f32).contains(&hit.center[0])
                && (0.0..self.editor.target.height as f32).contains(&hit.center[1]) && hit.rect[2] > 0.0 && hit.rect[3] > 0.0;
            if latest.iter().all(|hit| visible(hit) && (hit.hit == hit.name || !require_hit && pane.contains(hit.center[0], hit.center[1]))) {
                self.report.hits.extend(latest);
                return Ok(points);
            }
            let [x, y] = center(pane);
            let average = points.iter().map(|p| p[1]).sum::<f32>() / N as f32;
            let out_of_pane = points.iter().any(|p| !pane.contains(p[0], p[1]));
            if !out_of_pane { break; }
            let scroll = self.editor.state.insp_scroll;
            self.editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.editor.state, &mut self.editor.app);
            self.editor.controls.handle_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, f64::from(y - average) * 1.5)),
                Some(&tree), &mut self.editor.state, &mut self.editor.app);
            if scroll == self.editor.state.insp_scroll { break; }
        }
        let reason = latest.iter().map(|hit| format!("{} at {:?} hit {:?}", hit.name, hit.center, hit.hit)).collect::<Vec<_>>().join(", ");
        self.report.hits.extend(latest);
        Err(format!("Inspector center hit mismatch: {reason}").into())
    }

    pub(super) fn click(&mut self, id: &str) -> Result {
        let [point] = self.locate([id], true)?;
        self.editor.click_at(point);
        Ok(())
    }

    pub(super) fn click_if_visible(&mut self, id: &str) -> Result {
        if crate::workspace::find_rect(&self.editor.tree(), id).is_some() {
            let [point] = self.locate([id], false)?;
            self.editor.click_at(point);
        }
        Ok(())
    }

    pub(super) fn click_mask_layer(&mut self, layer: usize) -> Result {
        let name = format!("CameraStack2D_MaskLayer_{layer}");
        for _ in 0..=16 {
            let tree = self.editor.tree();
            if crate::workspace::find_rect(&tree, &name).is_some() { return self.click(&name); }
            let popup = crate::workspace::find_rect(&tree, "CameraStack2D_Popup").ok_or("mask popup is absent")?;
            let [x, y] = center(popup);
            self.editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.editor.state, &mut self.editor.app);
            self.editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -1.0), Some(&tree), &mut self.editor.state, &mut self.editor.app);
        }
        Err(format!("mask popup never exposed {name}").into())
    }

    pub(super) fn require_no_mask_popup(&mut self) -> Result {
        require(crate::workspace::find_rect(&self.editor.tree(), "CameraStack2D_MaskCancel").is_none(), "read-only Inspector opened the mask popup")
    }

    pub(super) fn require_read_only(&mut self, mode: &str) -> Result {
        let tree = self.editor.tree();
        require(tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains("Read only") && text.contains(mode))),
            format!("Inspector missing read-only {mode} status"))
    }

    pub(super) fn require_drag_preview(&mut self, visible: bool) -> Result {
        let present = crate::workspace::find_rect(&self.editor.tree(), "CameraStack2D_InsertLine").is_some();
        require(present == visible, format!("drag insertion line visibility {present}, expected {visible}"))
    }

    pub(super) fn verify_narrow_controls(&mut self) -> Result {
        self.locate(["CameraStack2D_Down_0", "CameraStack2D_Up_1"], true)?;
        require(self.report.hits.iter().rev().take(2).all(|hit| hit.rect[2] >= 24.0 && hit.rect[3] >= 24.0), "200 px Inspector has a reordering target smaller than 24×24 px")
    }

    pub(super) fn focus_action_with_tab(&mut self, row: usize) -> Result {
        self.click(&format!("CameraStack2D_Mask_{row}"))?;
        self.click("CameraStack2D_MaskCancel")?;
        let action = if row == 0 { "CameraStack2D_Down_0" } else { "CameraStack2D_Up_1" };
        self.locate([action], true)?;
        self.editor.key(KeyCode::Tab, ModifiersState::empty());
        Ok(())
    }

    pub(super) fn begin_drag(&mut self, from: usize, to: usize) -> Result<[f32; 2]> {
        let same = from == to;
        let from = format!("CameraStack2D_Drag_{from}");
        let to = format!("CameraStack2D_Drag_{to}");
        let [start, mut end] = self.locate([from.as_str(), to.as_str()], true)?;
        if same { end[0] += 5.0; }
        self.edge(start, ElementState::Pressed);
        let tree = self.editor.tree();
        self.editor.controls.handle_cursor_moved(end[0], end[1], Some(&tree), &mut self.editor.state, &mut self.editor.app);
        Ok(end)
    }

    pub(super) fn edge(&mut self, [x, y]: [f32; 2], edge: ElementState) {
        let tree = self.editor.tree();
        self.editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.editor.state, &mut self.editor.app);
        let tree = self.editor.tree();
        self.editor.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.editor.state, &mut self.editor.app, Some(&mut self.editor.compositor.scene_renderer));
        self.editor.state.flush_game_input(&mut self.editor.app);
        self.editor.app.tick_edit_only();
    }
}

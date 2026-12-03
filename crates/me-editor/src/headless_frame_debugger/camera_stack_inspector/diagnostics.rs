//! CS-04 narrow Inspector replay using the frozen candidate's saved Missing fixture.

use super::{CTRL, Editor, Probe, Report, Result, fixture, require};
use crate::{controls::hover_name, workspace::find_rect};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::{RenderPipelineAsset, SceneEntityBinding};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::keyboard::KeyCode;

const LOSER: u64 = 105;
const REPLACEMENT: u64 = 104;
const SCENE: &str = "assets/scenes/cs04-review.mscene.ron";

pub(super) fn run(output: &Path, report: &mut Report, no_timestamps: bool, source: &Path) -> Result {
    let project = output.join("project");
    let mut scene = me_scene::load_scene_ron(source)?;
    let base = scene.entities.iter().find(|node| node.stable_id == fixture::BASE).ok_or("missing fixture Base")?;
    let mut loser = base.clone();
    loser.stable_id = LOSER;
    loser.name = "Competing Base".into();
    loser.sibling_index = 7;
    loser.camera_stack_2d.as_mut().ok_or("fixture Base has no stack")?.overlays.clear();
    let mut replacement = scene.entities.iter().find(|node| node.stable_id == 103).ok_or("missing fixture B")?.clone();
    replacement.stable_id = REPLACEMENT;
    replacement.name = "A".into();
    replacement.sibling_index = 6;
    scene.entities.extend([replacement, loser]);
    let path = project.join(SCENE);
    crate::scene_document::save_scene_document(&path, SCENE, &scene)?;
    report.diagnostics.push(json!({
        "source": std::path::absolute(source)?, "source_blake3": blake3::hash(&fs::read(source)?).to_hex().as_str(),
        "scene": path, "scene_blake3": blake3::hash(&fs::read(&path)?).to_hex().as_str(),
    }));
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: no_timestamps, enable_validation: true, ..Default::default() })?;
    report.adapter = gpu.caps.adapter_name.clone();
    report.backend = format!("{:?}", gpu.caps.backend);
    let mut editor = Editor::new(gpu, project);
    editor.load(SCENE)?;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    let mut probe = Probe { editor, output, report };
    probe.workspace([880, 640], 200.0);
    probe.select(fixture::BASE)?;
    probe.verify_missing_replacement()?;
    probe.verify_winner_location()
}

fn rect_json(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

fn sample(tree: &UiTree, name: &str, bounds: UiRect) -> Result<Value> {
    let (_, node) = tree.iter().find(|(_, node)| node.name == name).ok_or_else(|| format!("missing {name}"))?;
    let rect = node.computed_rect;
    let visible = rect.width > 0.0 && rect.height > 0.0 && rect.x >= bounds.x - 0.01 && rect.y >= bounds.y - 0.01
        && rect.x + rect.width <= bounds.x + bounds.width + 0.01 && rect.y + rect.height <= bounds.y + bounds.height + 0.01;
    require(visible, format!("{name} rectangle {rect:?} clipped by {bounds:?}"))?;
    let center = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    let label = match &node.kind { WidgetKind::Label { text, .. } => Some(text.as_str()), _ => None };
    Ok(json!({ "name": name, "rect": rect_json(rect), "center": center, "hit": hover_name(tree, center[0], center[1]), "label": label,
        "button": matches!(node.kind, WidgetKind::Button { .. }), "border_width": node.style.border_width }))
}

impl Probe<'_> {
    fn missing_labels(&mut self, frame: &str) -> Result {
        self.locate(["CameraStack2D_Replace_1", "CameraStack2D_RowStatus_1::status"], false)?;
        self.capture_workspace(frame)?;
        let tree = self.editor.tree();
        let body = find_rect(&tree, "InspectorBody").ok_or("missing Inspector body")?;
        require((body.width - 200.0).abs() < 0.01, format!("Inspector body width is {}", body.width))?;
        let names = ["CameraStack2D_Ref_1::name", "CameraStack2D_Ref_1::stable", "CameraStack2D_RowStatus_1::status", "CameraStack2D_Locate_1"];
        let samples = names.into_iter().map(|name| sample(&tree, name, body)).collect::<Result<Vec<_>>>()?;
        let diagnostic = tree.iter().filter_map(|(_, node)| {
            if !node.name.starts_with("CameraStack2D_RowStatus_1::label") { return None; }
            if let WidgetKind::Label { text, .. } = &node.kind { Some(text.as_str()) } else { None }
        }).collect::<Vec<_>>().join(" ");
        require(samples[0]["label"] == "Missing" && samples[1]["label"] == "#102" && diagnostic.contains("Target deleted")
            && samples[3]["button"] == false, "Missing row labels or disabled Locate differ")?;
        self.report.diagnostics.push(json!({ "frame": frame, "inspector": rect_json(body), "diagnostic": diagnostic, "nodes": samples }));
        Ok(())
    }

    fn verify_missing_replacement(&mut self) -> Result {
        let before = self.record("cs04-missing-start")?;
        require(before.stack.rows == [super::Row { camera: SceneEntityBinding::Entity(103), mask: 0x80000004 },
            super::Row { camera: SceneEntityBinding::Missing(102), mask: 2 }], "unexpected Missing fixture author rows")?;
        self.missing_labels("cs04-missing-visible")?;
        self.click_if_visible("CameraStack2D_Locate_1")?;
        self.expect("cs04-disabled-locate-click", &before)?;
        require(self.editor.state.script_ui.hierarchy_flash.is_none(), "disabled Locate highlighted an entity")?;
        self.click("CameraStack2D_Replace_1")?;
        self.expect("cs04-replace-open", &before)?;
        self.capture_workspace("cs04-replace-picker")?;
        let tree = self.editor.tree();
        let popup = find_rect(&tree, "CameraStack2D_Popup").ok_or("Replace did not open the picker")?;
        let mut candidates = Vec::new();
        for (id, enabled, reason) in [(REPLACEMENT, true, None), (101, false, Some("Self reference")),
            (103, false, Some("Duplicate")), (LOSER, false, Some("Is a Base"))] {
            let entity = self.entity(id)?;
            let name = format!("CameraStack2D_Pick_{}_{id}", entity.to_bits());
            let mut row = sample(&tree, &name, popup)?;
            require(row["button"] == enabled, format!("candidate {id} has the wrong enabled state"))?;
            if let Some(reason) = reason {
                let label = sample(&tree, &format!("{name}::reason"), popup)?;
                require(label["label"].as_str().is_some_and(|text| text.contains(reason)), format!("candidate {id} reason differs: {label}"))?;
                row["reason"] = label["label"].clone();
            }
            row["id"] = json!(id);
            candidates.push(row);
        }
        self.report.diagnostics.push(json!({ "frame": "cs04-replace-picker", "popup": rect_json(popup), "candidates": candidates }));
        let disabled = &candidates[2]["center"];
        let [x, y]: [f32; 2] = serde_json::from_value(disabled.clone())?;
        self.editor.click_at([x, y]);
        self.expect("cs04-disabled-candidate-click", &before)?;
        let available = candidates[0]["name"].as_str().ok_or("missing available candidate ID")?;
        self.click(available)?;
        let mut replaced = before.committed();
        replaced.stack.rows[1].camera = SceneEntityBinding::Entity(REPLACEMENT);
        self.expect("cs04-replace-committed", &replaced)?;
        self.capture_workspace("cs04-replaced")?;
        self.editor.key(KeyCode::KeyZ, CTRL);
        self.expect("cs04-replace-undo", &super::State { redo: 1, dirty: true, ..before })?;
        self.missing_labels("cs04-undo-missing")
    }

    fn verify_winner_location(&mut self) -> Result {
        self.select(LOSER)?;
        let before = self.record_base("cs04-loser-before-locate", LOSER)?;
        let winner = self.entity(fixture::BASE)?;
        let loser = self.entity(LOSER)?;
        self.editor.state.collapsed_nodes.insert(crate::panels::SCENE_ROOT_KEY);
        self.editor.frame()?;
        self.locate(["CameraStack2D_LocateWinner"], true)?;
        self.capture_workspace("cs04-winner-before-locate")?;
        let tree = self.editor.tree();
        let body = find_rect(&tree, "InspectorBody").ok_or("missing Inspector body")?;
        let winner_label = sample(&tree, "CameraStack2D_Winner::label", body)?;
        let loser_status = sample(&tree, "CameraStack2D_BaseStatus::label", body)?;
        require(winner_label["label"] == "Winner · Base (#101)" && loser_status["label"] == "Skipped · Base conflict", "competition labels differ")?;
        self.click("CameraStack2D_LocateWinner")?;
        require(self.editor.state.inspected_entity() == Some(loser) && self.editor.state.selected == Some(loser), "Locate changed the selected Inspector")?;
        require(self.editor.state.script_ui.hierarchy_flash.is_some_and(|(entity, _)| entity == winner), "Locate did not highlight the winner")?;
        require(!self.editor.state.collapsed_nodes.contains(&crate::panels::SCENE_ROOT_KEY), "Locate did not expand the Hierarchy root")?;
        require(self.record_base("cs04-loser-after-locate", LOSER)? == before, "Locate changed the stack or transaction history")?;
        self.capture_workspace("cs04-winner-located")?;
        let tree = self.editor.tree();
        let hierarchy = find_rect(&tree, "HierarchyBody").ok_or("missing Hierarchy body")?;
        let highlighted = sample(&tree, &format!("EntityRow_{}", winner.to_bits()), hierarchy)?;
        require(highlighted["border_width"] == 1.5, "winner row is visible without its highlight")?;
        self.report.diagnostics.push(json!({ "frame": "cs04-winner-located", "inspected": LOSER,
            "winner": fixture::BASE, "winner_label": winner_label, "loser_status": loser_status,
            "hierarchy": rect_json(hierarchy), "highlighted": highlighted, "history_delta": 0 }));
        Ok(())
    }
}

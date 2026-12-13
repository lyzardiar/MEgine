//! Production UI input and layout checks against the lighting fixture.

use super::{Editor, PACK, PREVIEW, Result, checked_hit, pixel, rect, require};
use super::pixels::{GRAY, WHITE};
use crate::controls_ctx::resolve_hit;
use me_ui::{UiRect, UiTree, WidgetKind};
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

impl Editor {
    pub(super) fn menu_undo(&mut self) -> Result {
        self.open("Main")?;
        for (submenu, label, component) in [
            ("Light", "Global Light 2D", "kind:Global"), ("Light", "Point Light 2D", "kind:Point"), ("2D Object", "Shadow Caster 2D", "shadow_caster_2d:Some")
        ] {
            let before = self.snapshot();
            self.click("Menu_GameObject")?;
            let [x, y] = menu_label(&self.tree(), submenu)?.1;
            let tree = self.tree();
            self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
            let (_, at) = menu_label(&self.tree(), label)?;
            self.click_at(at);
            let edited = self.snapshot();
            require(edited.entities.len() == before.entities.len() + 1
                && edited.entities.iter().find(|record| !before.entities.iter().any(|prior| prior.stable_id == record.stable_id))
                    .is_some_and(|record| ron::to_string(record).is_ok_and(|value| value.contains(component))), format!("{label}: menu creation did not add its component"))?;
            self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
            require(self.snapshot() == before, format!("{label}: creation Undo failed"))?;
            self.key(KeyCode::KeyY, ModifiersState::CONTROL);
            require(self.snapshot() == edited, format!("{label}: creation Redo failed"))?;
        }
        self.open("Main")?;
        self.select("WallCaster")?;
        let before = self.snapshot();
        self.key(KeyCode::Delete, ModifiersState::empty());
        require(self.entity("WallCaster").is_err(), "WallCaster deletion failed")?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        let restored = self.entity("WallCaster")?;
        require(self.snapshot() == before && self.state.selected == Some(restored), "deletion Undo lost caster data or selection")
    }

    pub(super) fn diagnostics(&mut self) -> Result {
        self.open("Main")?;
        self.select("TorchPoint")?;
        let before = self.snapshot();
        self.number("Input_Light2dInnerRadius", "8")?;
        let current = ron::to_string(&self.snapshot())?;
        require(current.contains("inner_radius:8.0") && current.contains("outer_radius:8.0") && self.history() == (1, 0), "linked radius clamp did not commit one transaction")?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        require(self.snapshot() == before, "Undo failed to recover both radii")?;
        let invalid = self.state.project_root.join("DiagnosticPolygon.mscene.ron");
        let scene = fs::read_to_string(Path::new(PACK).join("scenes/Main.mscene.ron"))?;
        let polygon = "shape: Polygon(vertices: [(-0.5, -1.0), (0.5, 1.0), (0.5, -1.0), (-0.5, 1.0)])";
        let scene = scene.replacen("shape: Rect(size: (1.0, 2.0), offset: (0.0, 0.0))", polygon, 1);
        require(scene.contains(polygon), "fixture is missing its authored Rect caster")?;
        fs::write(&invalid, scene)?;
        self.state.open_scene_document(&invalid, &mut self.app)?;
        self.select("WallCaster")?;
        let before = self.snapshot();
        pixel(&self.game()?, [160, 90], WHITE)?;
        self.click("Btn_Shadow2dResetBox")?;
        let after = self.snapshot();
        require(after != before && self.history() == (1, 0), "polygon repair did not create one transaction")?;
        pixel(&self.game()?, [160, 90], GRAY)?;
        self.key(KeyCode::KeyZ, ModifiersState::CONTROL);
        require(self.snapshot() == before, "Undo failed to restore invalid polygon")
    }

    pub(super) fn verify_layout(&mut self, size: [u32; 2], width: f32, output: &Path) -> Result {
        self.layout(size, width);
        self.open("Main")?;
        self.select("TorchPoint")?;
        let tree = self.tree();
        let body = rect(&tree, "InspectorBody")?;
        require((body.width - width).abs() < 1.1, format!("Inspector was {:.1} px, expected {width}", body.width))?;
        let scene = rect(&tree, "ScenePane")?;
        inside(rect(&tree, PREVIEW)?, scene, PREVIEW)?;
        let enabled = self.reveal_control("Chk_Light2dEnabled")?;
        verify_controls(&enabled, body, &["Chk_Light2dEnabled"])?;
        let tree = self.reveal_control("Input_Light2dOuterRadius")?;
        verify_controls(&tree, body, &["Input_Light2dInnerRadius", "Input_Light2dOuterRadius"])?;
        if width < 230.0 {
            let inner = rect(&tree, "Input_Light2dInnerRadius")?;
            let outer = rect(&tree, "Input_Light2dOuterRadius")?;
            require(scene.width < 580.0 && (inner.y - outer.y).abs() < 1.0 && inner.x + inner.width <= outer.x + 0.5, "narrow Scene or dual radius columns out of bounds")?;
        }
        if width < 230.0 {
            let owner = label_owner(&tree, |text| text.starts_with("Layers ("))?.0;
            let tree = self.reveal_control(&owner)?;
            let (_, at) = label_hit(&tree, |text| text.starts_with("Layers ("))?;
            inside(rect(&tree, &owner)?, body, &owner)?;
            self.click_at(at);
            let popup = self.tree();
            for index in 0..5 {
                let id = format!("Chk_Light2dLayer_{index}");
                checked_hit(&popup, &id, &id)?;
            }
            self.key(KeyCode::Escape, ModifiersState::empty());
        } else {
            let tree = self.reveal_control("Chk_Light2dLayer_Inline_0")?;
            verify_controls(&tree, body, &["Btn_Light2dLayersAll", "Btn_Light2dLayersNone", "Chk_Light2dLayer_Inline_0"])?;
        }
        let tree = self.reveal_control("Input_Light2dOuterRadius")?;
        checked_hit(&tree, PREVIEW, PREVIEW)?;
        self.render(&tree, size)?.save(output.join("ui").join(format!("{}x{}.png", size[0], size[1])))?;
        self.select("WallCaster")?;
        for id in ["Drop_Shadow2dShape", "Chk_Shadow2dSelfShadows"] {
            let tree = self.reveal_control(id)?;
            verify_controls(&tree, rect(&tree, "InspectorBody")?, &[id])?;
        }
        Ok(())
    }

}

fn menu_label(tree: &UiTree, label: &str) -> Result<(String, [f32; 2])> {
    label_hit(tree, |text| text == label).map_err(|err| format!("menu label {label}: {err}").into())
}

fn label_hit(tree: &UiTree, matches_label: impl Fn(&str) -> bool) -> Result<(String, [f32; 2])> {
    let (owner, name) = label_owner(tree, matches_label)?;
    let at = checked_hit(tree, name, &owner)?;
    Ok((owner, at))
}

fn label_owner(tree: &UiTree, matches_label: impl Fn(&str) -> bool) -> Result<(String, &str)> {
    let (id, node) = tree.iter().find(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if matches_label(text)))
        .ok_or("missing label")?;
    let (owner, _) = resolve_hit(tree, id).ok_or("label has no hit owner")?;
    require(node.name.contains("::"), format!("{} does not bubble", node.name))?;
    Ok((owner, &node.name))
}

fn inside(control: UiRect, body: UiRect, id: &str) -> Result {
    require(control.x >= body.x - 0.5 && control.y >= body.y - 0.5 && control.x + control.width <= body.x + body.width + 0.5
        && control.y + control.height <= body.y + body.height + 0.5, format!("{id} is outside its panel"))
}

fn verify_controls(tree: &UiTree, body: UiRect, ids: &[&str]) -> Result {
    for &id in ids {
        inside(rect(tree, id)?, body, id)?;
        checked_hit(tree, id, id)?;
        if let Some((_, label)) = tree.iter().find(|(_, node)| node.name.starts_with(&format!("{id}::")) && matches!(&node.kind, WidgetKind::Label { .. })) {
            checked_hit(tree, &label.name, id)?;
        }
    }
    Ok(())
}

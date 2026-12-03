use super::*;
use crate::state::OpenMenu;
use me_vfx::ParticleSystem2D;
use winit::event::MouseScrollDelta;

impl Probe {
    pub(super) fn layers(&mut self) -> Result<Value> {
        const GROUP: &str = "Particle2DFoldCollision";
        const MASK: &str = "Particle2DCollisionMask";
        const POPUP: &str = "Particle2DLayerPopup";
        const LAYER: &str = "P2ColPopupLayer_31";
        const CANCEL: &str = "P2ColPopupCancel";
        const APPLY: &str = "P2ColPopupApply";
        const FIELD: &str = "Particle2DField_collision.radius_scale";
        const SLIDER: &str = "Particle2DSlider_collision.radius_scale";

        let emitter = self.setup(COLLISION, "SweepAndFilter", "T1_Emitter", None)?;
        let before = self.editor.app.world.get::<ParticleSystem2D>(emitter).ok_or("missing T1 emitter")?.collision;
        let history = self.editor.history();
        let tree = self.scroll_to(GROUP, 8.0)?;
        self.click(&tree, GROUP)?;
        let tree = self.scroll_to(MASK, 8.0)?;
        self.shot(&tree, "collision-rows")?;
        let body = rect(&tree, "InspectorBody")?;
        let label = rect(&tree, &format!("{FIELD}::label"))?;
        let field = rect(&tree, FIELD)?;
        let slider = rect(&tree, SLIDER)?;
        require((body.width - WIDTH).abs() < EPS && field.width >= 168.0 && (field.width - slider.width).abs() < EPS
            && (field.x - slider.x).abs() < EPS && label.y + label.height <= slider.y && slider.y + slider.height <= field.y,
            "Collision Radius Scale label, slide and value did not stack at full width")?;
        let row_hits = hotspots(&tree, body, &[MASK, SLIDER, FIELD])?;

        // Put the offset as low as the scroll range allows, so the placement path sees the lower anchor.
        let tree = self.scroll_to(MASK, body.height - 44.0)?;
        let anchor = rect(&tree, MASK)?;
        self.click(&tree, MASK)?;
        let tree = self.tree();
        self.shot(&tree, "layer-popup")?;
        let panel = rect(&tree, POPUP)?;
        visible(&tree, node(&tree, POPUP)?, self.window())?;
        require((panel.width - 242.0).abs() < EPS, format!("LayerPopup width is {}", panel.width))?;
        let flipped = panel.y + panel.height <= anchor.y + EPS;
        if anchor.y + anchor.height + panel.height + 4.0 > self.size[1] as f32 {
            require(flipped, format!("LayerPopup did not flip above anchor {anchor:?} (popup {panel:?})"))?;
        }
        hotspots(&tree, panel, &[CANCEL, APPLY])?;
        self.move_to(&tree, center(rect(&tree, "P2ColLayerList")?));
        self.input.handle_wheel(MouseScrollDelta::LineDelta(0.0, -40.0), Some(&tree), &mut self.editor.state, &mut self.editor.app);
        let tree = self.tree();
        let layer_hit = hotspots(&tree, panel, &[LAYER, CANCEL, APPLY])?;
        self.click(&tree, LAYER)?;
        let mut tab = Vec::new();
        for (shift, expected) in [(false, "P2ColPopupAll"), (false, "P2ColPopupNothing"), (false, CANCEL), (false, APPLY), (true, CANCEL),
            (true, "P2ColPopupNothing"), (true, "P2ColPopupAll"), (true, LAYER)] {
            self.key(KeyCode::Tab, shift, None);
            let tree = self.tree();
            require(node(&tree, expected)?.style.fill_color == pk::PRESSED, format!("LayerPopup Tab missed {expected}"))?;
            hit(&tree, expected)?;
            tab.push(expected);
        }
        let tree = self.tree();
        self.shot(&tree, "layer-popup-layer31")?;
        self.key(KeyCode::Escape, false, None);
        let tree = self.tree();
        self.shot(&tree, "layer-popup-escape")?;
        require(self.editor.state.open_menu == OpenMenu::None && focused(&tree, MASK)? == MASK
            && self.editor.app.world.get::<ParticleSystem2D>(emitter).is_some_and(|v| v.collision == before)
            && self.editor.history() == history && !self.editor.state.scene_dirty, "Escape lost mask focus or committed its Layer 31 draft")?;
        hotspots(&tree, body, &[MASK])?;
        Ok(json!({ "inspector": bounds(body), "label": bounds(label), "slider": bounds(slider), "value": bounds(field),
            "row_hits": row_hits, "anchor": bounds(anchor), "popup": bounds(panel), "flipped": flipped, "layer_31_and_footer_hits": layer_hit,
            "tab_shift_tab": tab, "escape_restored_focus": MASK }))
    }
}

pub(super) fn hotspots(tree: &UiTree, scope: UiRect, names: &[&str]) -> Result<Vec<Value>> {
    let mut controls = Vec::<UiRect>::new();
    let mut observations = Vec::new();
    for &name in names {
        let n = node(tree, name)?;
        let r = n.computed_rect;
        visible(tree, n, scope)?;
        require(r.width + EPS >= 20.0 && r.height + EPS >= 20.0, format!("{name} hit area below 20×20: {r:?}"))?;
        require(controls.iter().all(|other| {
            me_ui::rect_layout::intersect_rect(*other, r).is_none_or(|overlap| overlap.width <= EPS || overlap.height <= EPS)
        }), format!("{name} overlaps another control in {names:?}"))?;
        observations.push(json!({ "name": name, "rect": bounds(r), "center": hit(tree, name)? }));
        controls.push(r);
    }
    Ok(observations)
}

use super::*;
use me_render::sprite_ik::SpriteIkReadout2D;
use serde_json::{Value, json};

pub(super) struct Evidence { dir: std::path::PathBuf }

impl Evidence {
    pub(super) fn new(root: &Path, id: &str, index: usize, [w, h]: [u32; 2]) -> Result<Self, Box<dyn std::error::Error>> {
        let dir = root.join("authoring").join(format!("{id}-{index:02}-{w}x{h}"));
        fs::create_dir_all(&dir)?;
        fs::File::create(dir.join("trace.jsonl"))?;
        Ok(Self { dir })
    }

    pub(super) fn write(&self, label: &str, value: Value) -> VerifyResult {
        let mut file = fs::OpenOptions::new().append(true).open(self.dir.join("trace.jsonl"))?;
        serde_json::to_writer(&mut file, &json!({"checkpoint": label, "data": value}))?;
        writeln!(file)?;
        Ok(())
    }

    pub(super) fn click(&self, ed: &mut Verification, id: &str) -> VerifyResult {
        reveal(ed, id)?;
        self.click_visible(ed, id)
    }

    pub(super) fn click_visible(&self, ed: &mut Verification, id: &str) -> VerifyResult {
        let tree = ed.tree();
        self.write("click", named_node(&tree, id)?)?;
        click(ed, id)
    }

    pub(super) fn undo(&self, ed: &mut Verification) -> VerifyResult {
        self.write("key", json!("Ctrl+Z"))?;
        key(ed, KeyCode::KeyZ, CTRL);
        Ok(())
    }

    pub(super) fn state(&self, ed: &mut Verification, host: Entity, label: &str) -> VerifyResult {
        ed.tree();
        let readout = ed.app.world.get::<SpriteIkReadout2D>(host);
        let diagnostics = readout.into_iter().flat_map(|r| &r.diagnostics).map(|d| format!("{d:?}")).collect::<Vec<_>>();
        let warnings = ed.state.console_logs.iter().filter(|l| l.level == "WARN" && l.message.contains("Sprite IK 2D"))
            .map(|l| l.message.as_str()).collect::<Vec<_>>();
        let pose = readout.and_then(|r| r.pose()).map(|p| p.overrides.iter().map(|(id, j)| (*id, j.rotation_deg)).collect::<std::collections::BTreeMap<_, _>>());
        let local = |entity| ed.app.world.get::<LocalTransform>(entity).map(|t| json!({"translation": t.translation, "rotation": t.rotation, "scale": t.scale}));
        let target = ik(ed, host).solvers.first().and_then(|c| c.target.resolve_target(&ed.app.world));
        self.write(label, json!({"binding": super::super::capture_binding(ed, host), "pose_angles": pose,
            "history": history(ed), "scene_dirty": ed.state.scene_dirty, "diagnostic_count": diagnostics.len(),
            "diagnostics": diagnostics, "console_warning_count": warnings.len(), "console_warnings": warnings,
            "host_entity": host.to_bits(), "host_transform": local(host), "selected": ed.state.selected.map(Entity::to_bits),
            "target_entity": target.map(Entity::to_bits), "target_transform": target.and_then(local)}))
    }

    pub(super) fn frame(&self, ed: &mut Verification, label: &str, region: &str) -> VerifyResult {
        let tree = ed.tree();
        let bounds = rect(&tree, region)?;
        let nodes: Vec<_> = tree.iter().filter(|(_, n)| match region {
            "scene_view" => n.name.starts_with("scene_view::ik"),
            _ => n.name.contains("_Ik") || n.name.ends_with("_SpriteIk2D"),
        }).map(|(_, n)| node(&tree, n)).collect();
        let frame = format!("{label}-frame.png");
        let source = self.dir.join(&frame);
        let rgba = ed.capture_tree(&tree, None, &source)?;
        let x = bounds.x.ceil().max(0.0) as u32;
        let y = bounds.y.ceil().max(0.0) as u32;
        let right = ((bounds.x + bounds.width).floor() as u32).min(rgba.width());
        let bottom = ((bounds.y + bounds.height).floor() as u32).min(rgba.height());
        ensure(right > x && bottom > y, "capture region has no pixels")?;
        let crop = format!("{label}-crop.png");
        image::imageops::crop_imm(&rgba, x, y, right - x, bottom - y).to_image().save(self.dir.join(&crop))?;
        let paint = me_ui::UiPainter::collect(&tree);
        let scene_camera = if region == "scene_view" {
            let paint_path = self.dir.join(format!("{label}-paint.json"));
            let instances = paint.overlay_sdf_rects.iter().filter(|i| bounds.contains(i.bounds[0] + i.bounds[2] * 0.5, i.bounds[1] + i.bounds[3] * 0.5))
                .map(|i| json!({"rect": i.bounds, "clip": i.clip_rect, "fill_rgba": i.fill_color, "border_rgba": i.border_color, "border_width": i.border_width})).collect::<Vec<_>>();
            fs::write(paint_path, serde_json::to_vec(&instances)?)?;
            Some(json!({"target": ed.state.cam_target.to_array(), "distance": ed.state.cam_distance}))
        } else { None };
        self.write(label, json!({"region": region, "frame": frame, "crop": crop,
            "window": [rgba.width(), rgba.height()], "crop_rect": [x, y, right - x, bottom - y],
            "nodes": nodes, "scene_camera": scene_camera, "viewports": paint.viewports.iter().map(|v| (v.view_id, xywh(v.rect))).collect::<Vec<_>>() }))
    }
}

pub(super) fn named_node(tree: &UiTree, id: &str) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(node(tree, tree.iter().find_map(|(_, n)| (n.name == id).then_some(n)).ok_or_else(|| format!("missing UI node {id}"))?))
}

fn xywh(r: UiRect) -> [f32; 4] { [r.x, r.y, r.width, r.height] }

fn node(tree: &UiTree, n: &me_ui::UiNode) -> Value {
    let r = n.computed_rect;
    let p = center(r);
    let text = match &n.kind {
        WidgetKind::Label { text, .. } => Some(text),
        WidgetKind::Button { label, .. } | WidgetKind::Toggle { label, .. } | WidgetKind::Slider { label, .. } => Some(label),
        WidgetKind::TextInput { value, .. } => Some(value),
        _ => None,
    };
    let mut parent = n.parent;
    let mut clipped = xywh(r);
    while let Some(a) = parent.and_then(|id| tree.get(id)) {
        if a.style.clip_children {
            let a = a.computed_rect;
            let x = a.x.max(clipped[0]);
            let y = a.y.max(clipped[1]);
            clipped = [x, y, ((a.x + a.width).min(clipped[0] + clipped[2]) - x).max(0.0),
                ((a.y + a.height).min(clipped[1] + clipped[3]) - y).max(0.0)];
        }
        parent = a.parent;
    }
    let hit = (!n.style.hit_test_transparent).then(|| hover_name(tree, p[0], p[1]));
    let value = match n.kind {
        WidgetKind::Slider { value, .. } => json!(value),
        WidgetKind::Toggle { checked, .. } => json!(checked),
        _ => Value::Null,
    };
    json!({"id": n.name, "rect": xywh(r), "visible_rect": clipped, "center": p, "center_hit": hit,
        "text": text, "value": value, "rgba": n.style.fill_color, "text_rgba": n.style.text_color, "border_rgba": n.style.border_color, "corner_radius": n.style.corner_radius})
}

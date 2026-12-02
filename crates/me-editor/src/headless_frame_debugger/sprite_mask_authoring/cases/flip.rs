//! Narrow Inspector input and Scene preview regression for the mirror controls.

use super::*;

#[test]
fn sprite_mask_flip_centers_update_scene_and_undo() {
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| run().map_err(|error| error.to_string())).unwrap().join().unwrap().unwrap();
}

fn run() -> Result {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    let evidence = root.join(EVIDENCE).join("task_b41334c7/flip-centers");
    let output = evidence.join(format!("run-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()));
    let project = output.join("project");
    fs::create_dir_all(&project)?;
    crate::headless_canvas::copy_fixture(&root.join(PACK), &project)?;
    let sheet = project.join(SHEET);
    let mut image = image::open(&sheet)?.to_rgba8();
    let meta = AssetMeta::read(&sheet, SHEET, ImporterKind::Sprite)?;
    let [left, top, width, height] = meta.sprite.slices.iter().find(|slice| slice.id == 3).ok_or("missing LeftHalf fixture slice")?.rect_px;
    for y in top + height / 2..top + height {
        for x in left..left + width { image.get_pixel_mut(x, y).0[3] = 0; }
    }
    image.save(&sheet)?;

    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, enable_validation: true, ..Default::default() })?;
    let mut probe = Probe { editor: Editor::new(gpu, project), steps: Vec::new() };
    probe.open("Mirror")?;
    probe.select(MASK)?;
    probe.editor.state.gizmo_mode = me_render::GizmoMode::View;

    let points = [[40.0, 40.0], [56.0, 40.0], [40.0, 56.0], [56.0, 56.0]].map(|point| scene_point(&mut probe, point));
    let [tl, tr, bl, br] = points;
    let points = [tl?, tr?, bl?, br?];
    for (name, control, flags, active, history) in [
        ("initial", None, [false, false], 0, [0, 0]),
        ("flip-x", Some("SpriteMask2D_FlipX"), [true, false], 1, [1, 0]),
        ("flip-y", Some("SpriteMask2D_FlipY"), [true, true], 3, [2, 0]),
        ("undo", None, [true, false], 1, [1, 1]),
    ] {
        if let Some(id) = control {
            let at = probe.center(id)?;
            let tree = probe.editor.tree();
            let bounds = rect(&tree, id)?;
            let body = rect(&tree, "InspectorBody")?;
            require(bounds.x >= body.x && bounds.x + bounds.width <= body.x + body.width, format!("{id} extends beyond the Inspector"))?;
            probe.editor.click_at(at);
        } else if name == "undo" {
            probe.editor.key(KeyCode::KeyZ, CTRL);
        }

        let author = probe.author()?;
        require([author.mask.flip_x, author.mask.flip_y] == flags && probe.history() == history, format!("{name}: unexpected fields or undo history"))?;
        let (tree, frame) = probe.frame()?;
        let coverage = points.map(|point| tree.iter().any(|(_, node)| node.name == "scene_view::sprite_mask_aperture" && node.computed_rect.contains(point[0], point[1])));
        let png = format!("{name}.png");
        frame.save(output.join(&png))?;
        probe.steps.push(json!({"name": name, "flip": flags, "scene_overlay_coverage": coverage, "history": history, "png": png}));
        require(coverage == std::array::from_fn(|i| i == active), format!("{name}: unexpected Scene quadrant coverage {coverage:?}"))?;
    }
    let report = output.join("flip-centers-report.json");
    fs::write(&report, serde_json::to_vec_pretty(&json!({"scene_points": points, "steps": probe.steps}))?)?;
    println!("Sprite Mask flip center evidence: {}", report.display());
    Ok(())
}

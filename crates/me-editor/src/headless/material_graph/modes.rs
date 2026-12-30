use super::*;

const UV: &str = "GraphPreviewUv";
const LIT: &str = "GraphPreviewLit";
const POINTS: [[f32; 2]; 13] = [
    [0.50, 0.50], [0.27, 0.50], [0.73, 0.50], [0.50, 0.27], [0.50, 0.73],
    [0.34, 0.34], [0.66, 0.34], [0.34, 0.66], [0.66, 0.66],
    [0.08, 0.08], [0.92, 0.08], [0.08, 0.92], [0.92, 0.92],
];
const INNER: usize = 9;

pub(super) type Key = [u8; 32];

#[derive(Clone, Copy)]
pub(super) enum Program {
    Any,
    Same(Key),
    Changed(Key),
}

pub(super) struct Frame {
    pub(super) key: Key,
    samples: [[u8; 3]; POINTS.len()],
    crop: image::RgbaImage,
}

pub(super) fn drawn_key(editor: &Editor, mode: &str) -> Result<Key> {
    crate::surface_preview::graph::preview_state(&editor.state)
        .filter(|(drawn, _)| *drawn == mode).map(|(_, key)| key).ok_or_else(|| format!("Expected the {mode} Program after rendering").into())
}

pub(super) fn click(editor: &mut Editor, mode: &str) -> Result {
    editor.click(match mode {
        "uv" => UV,
        "lit" => LIT,
        _ => return Err(format!("Unknown Graph Preview mode {mode:?}").into()),
    })
}

pub(super) fn frame(capture: &mut Capture<'_>, editor: &mut Editor, phase: &str, mode: &str, program: Program, invalid: bool) -> Result<Frame> {
    let (state, diagnostic) = if invalid { ("Last valid preview", Some("Connect RGB on Tint node 2.")) } else { ("Preview ready", None) };
    capture_frame(capture, editor, phase, mode, program, (state, diagnostic), |tree, size| layout(tree, size, invalid))
}

pub(super) fn capture_frame(capture: &mut Capture<'_>, editor: &mut Editor, phase: &str, mode: &str, program: Program,
    (expected_state, expected_diagnostic): (&str, Option<&str>), measure: impl FnOnce(&UiTree, [u32; 2]) -> Result<Value>) -> Result<Frame> {
    let start = Instant::now();
    loop {
        let tree = editor.tree();
        let rect = preview_rect(&tree)?;
        let image = editor.render(&tree, capture.size)?;
        let state = label(&tree, "GraphPreviewState").or_else(|| label(&tree, "GraphStatus"));
        let diagnostic = label(&tree, "GraphStatus");
        let drawn = crate::surface_preview::graph::preview_state(&editor.state);
        let selected_key = drawn.and_then(|(drawn, key)| (drawn == mode && match program {
            Program::Any => true,
            Program::Same(expected) => key == expected,
            Program::Changed(previous) => key != previous,
        }).then_some(key));
        let ready = state == Some(expected_state) && expected_diagnostic.is_none_or(|message| diagnostic == Some(message));
        if selected_key.is_some() && ready || start.elapsed() >= Duration::from_secs(4) {
            let png = format!("{phase}.png");
            image.save(capture.output.join(&png))?;
            let mut samples = [[0; 3]; POINTS.len()];
            for (index, [x, y]) in POINTS.into_iter().enumerate() {
                samples[index] = rgb(&image, UiRect { x: rect.x + rect.width * x - 5.0, y: rect.y + rect.height * y - 5.0, width: 10.0, height: 10.0 })?;
            }
            let left = (rect.x + 2.0).ceil() as u32;
            let top = (rect.y + 2.0).ceil() as u32;
            let right = (rect.x + rect.width - 2.0).floor() as u32;
            let bottom = (rect.y + rect.height - 2.0).floor() as u32;
            require(right > left && bottom > top && right <= image.width() && bottom <= image.height(), format!("{phase}: invalid preview crop"))?;
            let crop = image::imageops::crop_imm(&image, left, top, right - left, bottom - top).to_image();
            let (inner_span, contrast) = shades(&samples);
            capture.report["mode_previews"].as_array_mut().unwrap().push(json!({
                "phase": phase, "file": png, "requested_mode": mode, "rendered_mode": drawn.map(|v| v.0), "program_key": drawn.map(|v| v.1),
                "state": state, "status": diagnostic, "rect": bounds(rect), "sample_uv": POINTS, "samples": samples, "inner_luma_span": inner_span,
                "max_inner_to_corner_luma_difference": contrast, "crop_blake3": blake3::hash(crop.as_raw()).to_hex().to_string()
            }));
            require(ready, format!("{phase}: expected {expected_state:?}, got {state:?} ({diagnostic:?})"))?;
            let key = selected_key.ok_or_else(|| format!("{phase}: {mode} did not render the expected Program, got {drawn:?}"))?;
            let measured = measure(&tree, capture.size)?;
            capture.report["mode_previews"].as_array_mut().unwrap().last_mut().unwrap()["controls"] = measured;
            return Ok(Frame { key, samples, crop });
        }
        thread::sleep(Duration::from_millis(30));
    }
}

pub(super) fn sphere_colors(red: &Frame, green: &Frame, report: &mut Value) -> Result {
    let red_points = red.samples[..INNER].iter().filter(|&&rgb| dominant(rgb, 0)).count();
    let greener = red.samples[..INNER].iter().zip(&green.samples[..INNER]).filter(|&(old, new)| {
        old[0].saturating_sub(new[0]) >= 12 && new[1].saturating_sub(new[0]) >= 6
    }).count();
    let corner_change = sample_difference(&red.samples[INNER..], &green.samples[INNER..]);
    let (red_span, red_contrast) = shades(&red.samples);
    let (green_span, green_contrast) = shades(&green.samples);
    report["lit_color_change"] = json!({"red_points": red_points, "greener_points": greener, "corner_max_delta": corner_change,
        "inner_luma_spans": [red_span, green_span], "inner_to_corner_luma_differences": [red_contrast, green_contrast]});
    require(red_points >= 5 && greener >= 5, "Lit sphere did not change from red to green at most inner points")?;
    require(corner_change <= 2 && [red_span, red_contrast, green_span, green_contrast].into_iter().all(|delta| delta >= 12),
        "Lit sphere needs stable corner background, a visible silhouette and varied inner lighting")
}

pub(super) fn flat_uv(frame: &Frame, center: [u8; 3]) -> Result {
    require(frame.samples.into_iter().all(|sample| near(sample, center)), "UV no longer fills the viewport with the draft Color")
}

pub(super) fn same_frame(report: &mut Value, name: &str, previous: &Frame, current: &Frame) -> Result {
    let sample_max = sample_difference(&previous.samples, &current.samples);
    let crop_delta = crop_difference(previous, current).map(|(max, changed, count)| {
        json!({"max_rgb_delta": max, "different_pixels": changed, "pixel_count": count})
    });
    report["mode_comparisons"].as_array_mut().unwrap().push(json!({"phase": name, "sample_max_rgb_delta": sample_max, "crop_diff": crop_delta}));
    require(previous.key == current.key && sample_max <= 2, format!("{name}: the last successful Program or preview pixels changed"))
}

pub(super) fn crop_difference(a: &Frame, b: &Frame) -> Option<(u8, u32, u32)> {
    (a.crop.dimensions() == b.crop.dimensions()).then(|| {
        let mut max = 0;
        let mut changed = 0;
        for (a, b) in a.crop.pixels().zip(b.crop.pixels()) {
            let delta = a.0[..3].iter().zip(&b.0[..3]).map(|(&a, &b)| a.abs_diff(b)).max().unwrap_or(0);
            max = max.max(delta);
            if delta != 0 { changed += 1; }
        }
        (max, changed, a.crop.width() * a.crop.height())
    })
}

fn sample_difference(a: &[[u8; 3]], b: &[[u8; 3]]) -> u8 {
    a.iter().zip(b).flat_map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b))).max().unwrap_or(0)
}

fn shades(samples: &[[u8; 3]; POINTS.len()]) -> (u8, u8) {
    let luma = samples.map(|[r, g, b]| ((54 * r as u32 + 183 * g as u32 + 19 * b as u32) / 256) as u8);
    let inner = &luma[..INNER];
    let (low, high) = (*inner.iter().min().unwrap(), *inner.iter().max().unwrap());
    let contrast = luma[INNER..].iter().map(|&corner| high.abs_diff(corner).max(low.abs_diff(corner))).max().unwrap();
    (high - low, contrast)
}

pub(super) fn label<'a>(tree: &'a UiTree, name: &str) -> Option<&'a str> {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == name => Some(text.as_str()),
        _ => None,
    })
}

pub(super) fn bounds(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

pub(super) fn contains(outer: UiRect, inner: UiRect) -> bool {
    let tolerance = 0.5;
    inner.width > 0.0 && inner.height > 0.0 && inner.x >= outer.x - tolerance && inner.y >= outer.y - tolerance
        && inner.x + inner.width <= outer.x + outer.width + tolerance && inner.y + inner.height <= outer.y + outer.height + tolerance
}

fn layout(tree: &UiTree, [width, height]: [u32; 2], invalid: bool) -> Result<Value> {
    let named = |name: &str| find_named_rect(tree, name).ok_or_else(|| format!("Missing or clipped Graph control {name}"));
    let window = UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
    let sidebar = named("GraphSidebar")?;
    let preview = named("GraphPreviewFrame")?;
    require(contains(window, sidebar) && contains(preview, preview_rect(tree)?), "Graph sidebar or preview slot extends past its parent")?;
    let mut measured = serde_json::Map::new();
    let mut groups = vec![vec![UV, LIT], vec!["GraphPreviewFrame"]];
    let state_name = if label(tree, "GraphPreviewState").is_some() { "GraphPreviewState" } else { "GraphStatus" };
    groups.push(vec![state_name]);
    if invalid || state_name != "GraphStatus" && label(tree, "GraphStatus").is_some() { groups.push(vec!["GraphStatus"]); }
    groups.extend([vec!["GraphSelection"], vec!["GraphValue_0", "GraphValue_1", "GraphValue_2"], vec!["GraphValueHelp"]]);
    let mut previous_bottom = sidebar.y;
    for group in groups {
        let mut right = sidebar.x;
        let mut bottom = previous_bottom;
        for name in group {
            let rect = named(name)?;
            require(contains(sidebar, rect) && rect.y >= previous_bottom - 0.5 && rect.x >= right - 0.5,
                format!("{name} is clipped or overlaps another Graph sidebar control"))?;
            if matches!(name, UV | LIT) || name.starts_with("GraphValue_") {
                let hit = hover_name(tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
                require(hit == name, format!("Expected input target {name}, got {hit:?}"))?;
            }
            measured.insert(name.into(), json!(bounds(rect)));
            right = rect.x + rect.width;
            bottom = bottom.max(rect.y + rect.height);
        }
        previous_bottom = bottom;
    }
    Ok(Value::Object(measured))
}

pub(super) fn asset_stamp(path: &Path, sidecar: &Path) -> Result<([std::time::SystemTime; 2], Vec<OsString>)> {
    let times = [fs::metadata(path)?.modified()?, fs::metadata(sidecar)?.modified()?];
    let mut entries = fs::read_dir(path.parent().ok_or("Expected the graph inside assets")?)?.map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort();
    Ok((times, entries))
}

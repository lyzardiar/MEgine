//! Native v2 Material Graph replay with reference maps and transient preview time.

use super::*;
use me_asset::surface_shader::graph::{Channel, Node, Slot, compile_graph};
use std::io::Write;

const TIME: &str = "GraphNode_1";
const SAMPLE: &str = "GraphNode_4";
const PBR: &str = "GraphNode_11";
const SECONDS: &str = "GraphValue_0";
const PLAY: &str = "GraphPreviewPlay";

#[derive(Clone, Copy)]
enum Selection { Slots, Time, Pbr }

pub(super) fn replay(output: &Path, size: [u32; 2], gpu: Arc<GpuDevice>, report: &mut Value) -> Result {
    fs::create_dir(output)?;
    let _output = me_project::pin_plain_directory(output)?;
    let project = StagingDir::new(output)?;
    let root = project.path();
    let mut editor = create_editor(root, size, gpu)?;
    let path = create_graph_asset(&mut editor, &root.join("assets"))?;
    let sidecar = AssetMeta::sidecar_path(&path);
    let meta = fs::read(&sidecar)?;
    let mut expected = graph();
    let seed = compile_graph(&expected)?.source.into_bytes();
    me_project::atomic_bytes_checked(&path, root, &seed, true, || Ok(()))?;
    let draft_stamp = modes::asset_stamp(&path, &sidecar)?;
    open(&mut editor)?;
    editor.click("GraphFit")?;
    editor.click(PBR)?;
    let mut capture = Capture { output, size, report };
    let pbr = frame(&mut capture, &mut editor, "01-pbr-inputs", "uv", modes::Program::Any, Selection::Pbr)?;
    wire(&mut editor, "GraphOut_7", "GraphIn_11_4")?;
    expected.connect(Link { from: 7, to: 11, input: 4 })?;
    let linked = frame(&mut capture, &mut editor, "02-pbr-wired", "uv", modes::Program::Changed(pbr.key), Selection::Pbr)?;

    editor.click("GraphOutput")?;
    require(graph_status(&mut editor)?.contains("Disconnect"), "Switching PBR to Tint did not protect the extra PBR links")?;
    editor.click(SAMPLE)?;
    let mut prior = linked.key;
    for (index, slot) in [(1, Slot::Normal), (2, Slot::Orm), (3, Slot::Emissive), (0, Slot::Albedo)] {
        editor.click(&format!("GraphSlot_{index}"))?;
        let name = Kind::Sample(slot).label();
        check_label(&editor.tree(), "GraphSelection", name)?;
        let shot = frame(&mut capture, &mut editor, &format!("03-slot-{index}-{}", slot.name()), "uv", modes::Program::Changed(prior), Selection::Slots)?;
        prior = shot.key;
    }
    require(prior == linked.key, "Restoring Albedo did not restore the original Program")?;
    let key = modes::Program::Same(prior);

    editor.click(TIME)?;
    let zero = frame(&mut capture, &mut editor, "04-time-zero-uv", "uv", key, Selection::Time)?;
    check_label(&editor.tree(), "GraphNumber", "0.000")?;
    number(&mut editor, SECONDS, "0.05")?;
    let uv_start = frame(&mut capture, &mut editor, "05-uv-005", "uv", key, Selection::Time)?;
    scrub(&mut editor, 15.0, "0.200")?;
    let uv_end = frame(&mut capture, &mut editor, "06-uv-020", "uv", key, Selection::Time)?;
    scrub(&mut editor, -15.0, "0.050")?;
    let uv_return = frame(&mut capture, &mut editor, "07-uv-restored", "uv", key, Selection::Time)?;
    pixels(capture.report, "uv_scrub", &uv_start, &uv_end, false)?;
    pixels(capture.report, "uv_return", &uv_start, &uv_return, true)?;

    modes::click(&mut editor, "lit")?;
    let lit_start = frame(&mut capture, &mut editor, "08-lit-005", "lit", key, Selection::Time)?;
    scrub(&mut editor, 15.0, "0.200")?;
    let lit_end = frame(&mut capture, &mut editor, "09-lit-020", "lit", key, Selection::Time)?;
    scrub(&mut editor, -15.0, "0.050")?;
    let lit_return = frame(&mut capture, &mut editor, "10-lit-restored", "lit", key, Selection::Time)?;
    pixels(capture.report, "uv_to_lit", &uv_start, &lit_start, false)?;
    pixels(capture.report, "lit_scrub", &lit_start, &lit_end, false)?;
    pixels(capture.report, "lit_return", &lit_start, &lit_return, true)?;

    editor.click(PLAY)?;
    check_button(&editor.tree(), PLAY, "Pause")?;
    let start = Instant::now();
    let played = loop {
        let tree = editor.tree();
        let value = modes::label(&tree, "GraphNumber").ok_or("Missing Time seconds during playback")?.parse::<f32>()?;
        if value > 0.05 { break value; }
        require(start.elapsed() < Duration::from_secs(4), "Play did not advance Time")?;
        editor.render(&tree, size)?;
        thread::sleep(Duration::from_millis(30));
    };
    frame(&mut capture, &mut editor, "11-playing-lit", "lit", key, Selection::Time)?;
    editor.click(PLAY)?;
    check_button(&editor.tree(), PLAY, "Play")?;
    let paused_tree = editor.tree();
    let paused = modes::label(&paused_tree, "GraphNumber").ok_or("Missing Time seconds after pause")?;
    thread::sleep(Duration::from_millis(40));
    frame(&mut capture, &mut editor, "12-paused-lit", "lit", key, Selection::Time)?;
    check_label(&editor.tree(), "GraphNumber", paused)?;
    capture.report["playback"] = json!({"seconds_after_play": played, "seconds_after_pause": paused});

    require(fs::read(&path)? == seed && fs::read(&sidecar)? == meta && modes::asset_stamp(&path, &sidecar)? == draft_stamp,
        "Draft v2 replay changed source bytes, metadata, timestamps or the asset listing")?;
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    let saved = fs::read(&path)?;
    require(saved != seed, "Saving v2 did not update the shader")?;
    // The writer emits links in destination-port order, even when the last wire targets an earlier port.
    expected.links.sort_unstable_by_key(|link| (link.to, link.input));
    let actual = asset_graph(&saved)?;
    require(actual == expected, format!("Saved v2 graph mismatch: expected {expected:?}, got {actual:?}"))?;
    require(fs::read(&sidecar)? == meta, "Saving v2 changed the Shader metadata")?;
    editor.click("GraphClose")?;
    open(&mut editor)?;
    editor.click("GraphFit")?;
    editor.click(TIME)?;
    check_label(&editor.tree(), "GraphNumber", "0.000")?;
    let reopened = frame(&mut capture, &mut editor, "13-reopened-zero-uv", "uv", key, Selection::Time)?;
    pixels(capture.report, "reopened_zero_uv", &zero, &reopened, true)?;
    require(fs::read(&path)? == saved && fs::read(&sidecar)? == meta, "Reopening v2 changed the saved asset")?;
    // Keep the exact pair for a package replay after the temporary project is removed.
    let assets = StagingDir::new(output)?;
    let shader = assets.path().join(path.file_name().ok_or("Missing graph filename")?);
    fs::File::create_new(&shader)?.write_all(&saved)?;
    fs::File::create_new(AssetMeta::sidecar_path(&shader))?.write_all(&meta)?;
    let relative = editor.state.rel_path(&path);
    let asset = AssetMeta::read(&shader, &relative, ImporterKind::Shader)?;
    require(asset.importer == ImporterKind::Shader && !asset.guid.is_zero(), "Saved v2 graph needs Shader metadata and a GUID")?;
    assets.publish(&output.join("assets"))?;
    capture.report["asset"] = json!({"path": relative, "guid": asset.guid.to_string()});
    capture.report["checks"] = json!({"slots": 4, "pbr_inputs": 6, "pointer_wire": true, "pbr_link_protection": true, "reference_maps": true,
        "time_drag": true, "play_pause": true, "preview_modes": ["uv", "lit"], "draft_files_unchanged": true, "save_reopen": true});
    Ok(())
}

fn graph() -> Graph {
    let nodes = [
        (Kind::Time, [0.0, 62.0]), (Kind::Float(0.5), [0.0, 130.0]), (Kind::Vec2, [186.0, 73.0]),
        (Kind::Sample(Slot::Albedo), [372.0, 0.0]), (Kind::Sample(Slot::Normal), [372.0, 64.0]),
        (Kind::Sample(Slot::Orm), [372.0, 192.0]), (Kind::Sample(Slot::Emissive), [372.0, 128.0]),
        (Kind::Channel(Channel::R), [558.0, 144.0]), (Kind::Channel(Channel::G), [558.0, 208.0]),
        (Kind::Channel(Channel::B), [558.0, 272.0]), (Kind::Pbr, [744.0, 62.0]),
    ].into_iter().enumerate().map(|(index, (kind, at))| Node { id: index as u32 + 1, at, kind }).collect();
    let links = [
        (1, 3, 0), (2, 3, 1), (3, 4, 0), (3, 5, 0), (3, 6, 0), (3, 7, 0), (6, 8, 0), (6, 9, 0), (6, 10, 0),
        (4, 11, 0), (10, 11, 1), (9, 11, 2), (5, 11, 3), (8, 11, 5),
    ].into_iter().map(|(from, to, input)| Link { from, to, input }).collect();
    Graph { nodes, links, ..Default::default() }
}

fn scrub(editor: &mut Editor, dx: f32, expected: &str) -> Result {
    pointer(editor, SECONDS, MouseButton::Left, ElementState::Pressed)?;
    let tree = editor.tree();
    let rect = find_named_rect(&tree, SECONDS).ok_or("Missing Time seconds field")?;
    let [x, y] = [rect.x + rect.width * 0.5 + dx, rect.y + rect.height * 0.5];
    require(rect.contains(x, y) && hover_name(&tree, x, y) == SECONDS, "Time scrub endpoint misses the seconds field")?;
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    let tree = editor.tree();
    editor.controls.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.app.tick_edit_only();
    check_label(&editor.tree(), "GraphNumber", expected)
}

fn check_label(tree: &UiTree, name: &str, expected: &str) -> Result {
    let actual = modes::label(tree, name);
    require(actual == Some(expected), format!("{name}: expected {expected:?}, got {actual:?}"))
}

fn check_button(tree: &UiTree, name: &str, expected: &str) -> Result {
    let actual = tree.iter().find_map(|(_, node)| (node.name == name).then_some(node.accessible_label.as_deref()).flatten());
    require(actual == Some(expected), format!("{name}: expected {expected:?}, got {actual:?}"))
}

fn frame(capture: &mut Capture<'_>, editor: &mut Editor, phase: &str, mode: &str, program: modes::Program, selection: Selection) -> Result<modes::Frame> {
    modes::capture_frame(capture, editor, phase, mode, program, ("Reference maps", None), |tree, size| layout(tree, size, selection))
}

fn pixels(report: &mut Value, phase: &str, a: &modes::Frame, b: &modes::Frame, same: bool) -> Result {
    let (max, changed, count) = modes::crop_difference(a, b).ok_or_else(|| format!("{phase}: preview crop dimensions changed"))?;
    report["mode_comparisons"].as_array_mut().unwrap().push(json!({"phase": phase, "max_rgb_delta": max, "different_pixels": changed, "pixel_count": count}));
    require(if same { max <= 2 } else { max >= 12 && changed >= count / 20 }, format!("{phase}: unexpected pixel difference ({max}, {changed}/{count})"))
}

fn layout(tree: &UiTree, size: [u32; 2], selection: Selection) -> Result<Value> {
    let named = |name: &str| find_named_rect(tree, name).ok_or_else(|| format!("Missing v2 Graph control {name}"));
    let window = UiRect { x: 0.0, y: 0.0, width: size[0] as f32, height: size[1] as f32 };
    let sidebar = named("GraphSidebar")?;
    let canvas = named("GraphCanvas")?;
    let preview = named("GraphPreviewFrame")?;
    require(modes::contains(window, canvas) && modes::contains(window, sidebar) && modes::contains(preview, preview_rect(tree)?),
        "Graph canvas, sidebar or preview slot extends past its parent")?;
    let hint = if modes::label(tree, "GraphPreviewState").is_some() { "GraphPreviewState" } else { "GraphStatus" };
    let mut controls = serde_json::Map::new();
    let mut add = |name: &str, parent: UiRect, test_hit: bool| -> Result {
        let rect = named(name)?;
        require(modes::contains(parent, rect), format!("{name} extends past its parent"))?;
        if test_hit {
            let hit = hover_name(tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
            require(hit == name, format!("{name} center hits {hit:?}"))?;
        }
        controls.insert(name.into(), json!(modes::bounds(rect)));
        Ok(())
    };
    for name in [PLAY, "GraphPreviewUv", "GraphPreviewLit"] { add(name, sidebar, true)?; }
    for name in ["GraphPreviewFrame", "GraphSelection", hint] { add(name, sidebar, false)?; }
    let ports = named(PBR)?;
    add(PBR, canvas, true)?;
    for index in 0..Kind::Pbr.inputs().len() { add(&format!("GraphIn_11_{index}"), ports, true)?; }
    match selection {
        Selection::Slots => {
            for (index, label) in ["Albedo", "Normal", "ORM", "Emissive"].into_iter().enumerate() {
                let name = format!("GraphSlot_{index}");
                check_button(tree, &name, label)?;
                add(&name, sidebar, true)?;
            }
            add("GraphSlotHelp", sidebar, false)?;
        }
        Selection::Time => {
            add(SECONDS, sidebar, true)?;
            add("GraphValueHelp", sidebar, false)?;
        }
        Selection::Pbr => add("GraphSelectionHelp", sidebar, false)?,
    }
    Ok(Value::Object(controls))
}

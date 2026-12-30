//! Sorting Group render, layout and legacy-scene probes.

use super::*;
use me_render::frame_debugger::{EventSourceSummary, FrameCaptureReport};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect};
use winit::event::MouseButton;

fn debug_capture(editor: &mut Verification, size: [u32; 2]) -> Result<FrameCaptureReport> {
    use crate::tool_state::frame_debugger_actions::Status;
    key(editor, KeyCode::Digit8, ModifiersState::CONTROL);
    editor.click("Btn_FdToggleEnable");
    let tree = game_tree(size);
    let target = OffscreenCaptureTarget::new(&editor.gpu, size[0], size[1]);
    let paint = editor.compositor.collect_ui_paint(&tree);
    let (_, _, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let (game, w, h) = game.ok_or("Frame Debugger Game view unavailable")?;
    require([w, h] == size, format!("Frame Debugger Game capture resolved to {w}x{h}"))?;
    let overlay = crate::overlay_cfg(&editor.app, &editor.state);
    editor.compositor.render_frame_with_debugger(&[(2, &game, w, h)], overlay, &mut editor.state, &paint, &target.view, size);
    let fd = &editor.state.tools.frame_dbg;
    require(fd.status == Status::Frozen, fd.error.as_deref().unwrap_or("Game Frame Debugger failed to freeze"))?;
    let report = fd.session.as_ref().and_then(|session| session.shared_report()).cloned().ok_or("shared Frame Debugger data missing")?;
    editor.state.close_frame_debugger(None);
    Ok(report)
}

fn world_draws(report: &FrameCaptureReport) -> impl Iterator<Item = (&me_render::frame_debugger::FrameDebugEvent, usize, u32)> {
    report.events.iter().filter_map(|event| match &event.source {
        EventSourceSummary::QuadBatch { space, texture_page, instance_count, .. } if space.starts_with("World") => Some((event, *texture_page, *instance_count)),
        _ => None,
    })
}

pub(super) fn probe_debug(editor: &mut Verification, out: &Path, label: &str, expected: &[(&str, u32, u32)], pages: Option<&[usize]>) -> Result {
    for size in SIZES {
        let report = debug_capture(editor, size)?;
        let batches: Vec<_> = world_draws(&report).collect();
        require(report.bindless_slots_per_page == 128, format!("contract requires 128 bindless slots, resolved {}", report.bindless_slots_per_page))?;
        let names: Vec<_> = expected.iter().map(|(name, _, _)| (editor.entity(name).to_bits(), name)).collect();
        let leaves: Vec<_> = batches.iter().flat_map(|(event, _, _)| &event.quad_sources).collect();
        let actual: Vec<_> = leaves.iter().map(|span| (names.iter().find(|(bits, _)| *bits == span.entity_bits).map_or("<unexpected entity>", |(_, name)| *name),
            span.sprite_slice_id, span.instances.1 - span.instances.0)).collect();
        let actual_pages: Vec<_> = batches.iter().map(|(_, page, _)| *page).collect();
        let [w, h] = size;
        fs::write(out.join(format!("{label}-{w}x{h}-debug.json")), serde_json::to_vec_pretty(&json!({
            "slots": report.bindless_slots_per_page, "pages": actual_pages, "events": batches.iter().map(|(event, page, count)| json!({
                "page": page, "instances": count, "leaves": event.quad_sources, })).collect::<Vec<_>>(), "named_leaves": actual,
        }))?)?;
        require(actual == expected, format!("{label} {w}x{h} leaf sources {actual:?}, expected {expected:?}"))?;
        require(pages.is_none_or(|pages| actual_pages == pages), format!("{label} {w}x{h} binding pages {actual_pages:?}, expected {pages:?}"))?;
    }
    Ok(())
}

pub(super) fn wt05_sliced(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene("WT05_Sliced"))?;
    probe_debug(editor, out, "WT05-sliced-f0", &[("PanelGroup", 5, 9), ("Icon", 1, 1), ("Ribbon", 4, 4)], Some(&[0]))?;
    select(editor, "PanelGroup");
    // Move the sliced renderer within its group, leaving the group's external key unchanged.
    let y = center(editor, "CanvasEdit_OrderInLayer")[1];
    let body = find_named_rect(&editor.tree(), "InspectorBody").expect("Inspector body");
    editor.state.insp_scroll = (editor.state.insp_scroll + y - body.y - 40.0).max(0.0);
    editor.click("CanvasEdit_OrderInLayer");
    key(editor, KeyCode::KeyA, ModifiersState::CONTROL);
    editor.controls.handle_ime_commit("5", &mut editor.state);
    key(editor, KeyCode::Enter, ModifiersState::empty());
    probe_debug(editor, out, "WT05-sliced-order5", &[("Icon", 1, 1), ("Ribbon", 4, 4), ("PanelGroup", 5, 9)], Some(&[0]))
}

pub(super) fn wt05_kinds(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene("WT05_Kinds"))?;
    editor.click("PlayButton");
    editor.click("PauseButton");
    editor.click("StepButton");
    capture(editor, out, "WT05_Kinds", &[], None)?;
    let result = probe_debug(editor, out, "WT05_Kinds", &[("ZEarlier", 3, 1), ("ZTied", 4, 1),
        ("MixedLeaf", 6, 1), ("MixedLeaf", 1, 1), ("MixedLeaf", 0, 1)], None);
    editor.click("PlayButton");
    result
}

pub(super) fn fixture_guid(id: u8) -> me_base::AssetGuid {
    me_base::AssetGuid([83, 71, 50, 68, 174, 91, 74, 129, 150, 42, 199, 18, 88, 204, 0, id])
}

fn atlas_route(editor: &mut Verification, fallback: bool) -> Result {
    use me_render::sprite_assets::{SpriteAssets, SpriteReference, SpriteSampling};
    let project = editor.state.project_root.clone();
    let mut assets = SpriteAssets::open(&project)?;
    for slice_id in [1, 3, 4] {
        let refer = SpriteReference { guid: Some(fixture_guid(1)), path: format!("{PACK}/Textures/Atlas/AtlasSprites.png"), slice_id };
        let (_, route) = assets.resolve_with_sampling(&mut editor.compositor.scene_renderer, &refer)?;
        let correct = match &route {
            SpriteSampling::Atlas(sample) => !fallback && sample.guid == fixture_guid(3) && sample.page == 0,
            SpriteSampling::SourceFallback { atlas, reason, .. } => fallback && atlas.guid == fixture_guid(3) && atlas.page == 0 && reason.contains("missing"),
            SpriteSampling::Source { .. } => false,
        };
        require(correct, format!("slice {slice_id} sampling: {route:?}"))?;
    }
    Ok(())
}

pub(super) fn interleave(editor: &mut Verification, out: &Path, fallback: bool) -> Result {
    open(editor, &scene(S3A))?;
    capture(editor, out, S3A, INTERLEAVE, Some([5, 1, 0, 0]))?;
    probe_debug(editor, out, S3A, &[("AlphaAtlasBlue", 3, 1), ("AlphaRawCyan", 0, 1), ("AlphaAtlasRed", 1, 1), ("RawGreen", 0, 1),
        ("BetaAtlasYellow", 4, 1)], Some(&[0]))?;
    // Resolve independently after capturing so diagnostic residency cannot alter the captured page order.
    atlas_route(editor, fallback)
}

pub(super) fn stream(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene(S3B))?;
    capture(editor, out, S3B, STREAM, Some([6, 3, 4, 1]))?;
    let (_, steady) = frame(editor, SIZES[0], &out.join("S3B-steady.png"))?;
    select(editor, "SquadAlphaGroup");
    set_order(editor, 5);
    let (_, edited) = frame(editor, SIZES[0], &out.join("S3B-group-order.png"))?;
    require(steady.tilemap.uploaded_chunks == 0 && edited.tilemap.uploaded_chunks == 0 && edited.world.batches == 3, format!("steady/order-change uploads {}/{}", steady.tilemap.uploaded_chunks, edited.tilemap.uploaded_chunks))?;
    probe_debug(editor, out, S3B, &[("AlphaBackRaw", 0, 1), ("ArenaTilemap", 6, 4), ("AlphaFrontAtlas", 1, 1)], Some(&[0, 0, 0]))
}

pub(super) fn cross_page_fixture(project: &Path) -> Result {
    // Orphan UiImages preload unique source textures on both hosts without emitting any Canvas/world quads.
    let output = project.join(PACK);
    let textures = output.join("Textures/Bindless");
    fs::create_dir(&textures)?;
    let mut authored = fs::read_to_string(project.join(scene(S1)))?;
    authored.truncate(authored.find("        (\n            stable_id: 2,").ok_or("S1 camera record boundary")?);
    for id in (64..194).chain(std::iter::once(250)) {
        let name = format!("Slot{id}");
        let guid = format!("((83, 71, 50, 68, 174, 91, 74, 129, 150, 42, 199, 18, 88, 204, 0, {id}))");
        let relative = format!("{PACK}/Textures/Bindless/{name}.png");
        let path = project.join(&relative);
        image::RgbaImage::from_pixel(1, 1, image::Rgba(RED)).save(&path)?;
        fs::write(me_asset::AssetMeta::sidecar_path(&path), format!("(schema_version: 2, guid: {guid}, importer: Sprite, sprite: (pixels_per_unit: 16.0, filter_mode: Nearest, srgb: true, mode: Single))\n"))?;
        if id != 250 {
            authored.push_str(&format!("(stable_id: {id}, name: \"{name}\", tag: \"Untagged\", rotation: (0.0, 0.0, 0.0, 1.0), translation: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0), sibling_index: {id}, ui_image: Some((sprite_guid: Some({guid}), sprite_path: \"{relative}\"))),\n"));
        }
    }
    authored.push_str(&format!(r#"
        (stable_id: 2, name: "PageGroup", tag: "Untagged", rotation: (0.0, 0.0, 0.0, 1.0), translation: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0), sibling_index: 1, sorting_group: Some((enabled: true, sorting_layer: "Gameplay", order_in_layer: 0, sort_at_root: false))),
        (stable_id: 3, name: "Page0Back", parent_id: Some(2), tag: "Untagged", rotation: (0.0, 0.0, 0.0, 1.0), translation: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0), sibling_index: 0, sprite: Some((sprite_guid: Some(((83,71,50,68,174,91,74,129,150,42,199,18,88,204,0,1))), sprite_path: "{PACK}/Textures/Atlas/AtlasSprites.png", sprite_slice_id: 3, order_in_layer: 0))),
        (stable_id: 4, name: "Page1Middle", parent_id: Some(2), tag: "Untagged", rotation: (0.0, 0.0, 0.0, 1.0), translation: (0.0, 0.0, 0.0), sibling_index: 1, scale: (32.0, 32.0, 1.0), sprite: Some((sprite_guid: Some(((83,71,50,68,174,91,74,129,150,42,199,18,88,204,0,250))), sprite_path: "{PACK}/Textures/Bindless/Slot250.png", order_in_layer: 1))),
        (stable_id: 5, name: "Page0Front", parent_id: Some(2), tag: "Untagged", rotation: (0.0, 0.0, 0.0, 1.0), translation: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0), sibling_index: 2, sprite: Some((sprite_guid: Some(((83,71,50,68,174,91,74,129,150,42,199,18,88,204,0,1))), sprite_path: "{PACK}/Textures/Atlas/AtlasSprites.png", sprite_slice_id: 1, order_in_layer: 2))),
    ],
)
"#));
    let path = project.join(scene("WT06_CrossPage"));
    fs::write(&path, authored.replace("\"S1_CrossLayer\"", "\"WT06_CrossPage\""))?;
    fs::write(me_asset::AssetMeta::sidecar_path(&path), "(schema_version: 2, guid: ((83,71,50,68,174,91,74,129,150,42,199,18,88,204,0,25)), importer: Scene)\n")?;
    Ok(())
}

pub(super) fn cross_page(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene("WT06_CrossPage"))?;
    capture(editor, out, "WT06_CrossPage", &[(0., 0., RED)], Some([3, 3, 0, 0]))?;
    probe_debug(editor, out, "WT06_CrossPage", &[("Page0Back", 3, 1), ("Page1Middle", 0, 1), ("Page0Front", 1, 1)], Some(&[0, 1, 0]))
}

pub(super) fn narrow(editor: &mut Verification, out: &Path) -> Result {
    open(editor, &scene("WT07_ThreeLevels"))?;
    let tabs = |id: &str, title: &str| DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 };
    let split = |axis, ratio, first, second| DockNode::Split { axis, ratio, first: Box::new(first), second: Box::new(second) };
    // Leave enough height for the Inspector while giving Scene and Game independent slots.
    editor.dimensions = [850, 900];
    editor.state.dock.main = split(SplitAxis::Horizontal, 160.0 / 844.0, tabs("hierarchy", "Hierarchy"),
        split(SplitAxis::Horizontal, 1.0 - 220.0 / 678.0,
            split(SplitAxis::Vertical, 0.5, tabs("scene_view", "Scene"), tabs("game_view", "Game")),
            tabs("inspector", "Inspector")));
    let gem = select(editor, "Gem");
    let banner = "SgRendererScopeBanner";
    let tree = editor.tree();
    let panel = |name: &str| find_named_rect(&tree, name).ok_or_else(|| format!("missing {name}"));
    let inspector = panel("InspectorOuter")?;
    let hierarchy = panel("GameSidebar")?;
    let scene = panel("scene_view")?;
    let game = panel("game_view")?;
    require((inspector.width - 220.0).abs() <= 2.0 && (hierarchy.width - 160.0).abs() <= 2.0 && scene.width < 480.0,
        format!("narrow fixture got Inspector {}, Hierarchy {}, Scene {}", inspector.width, hierarchy.width, scene.width))?;
    let within = |outer: UiRect, node: UiRect| node.x >= outer.x - 0.5 && node.x + node.width <= outer.x + outer.width + 0.5;
    require(within(inspector, panel(banner)?) && within(scene, panel("SortingStackPill")?), "narrow Inspector or Scene overlay overflow")?;
    select(editor, "AccessoryGroup");
    let group = editor.tree();
    for id in ["Chk_SortingGroupEnabled", "SortingGroupLayerPickBtn", "SortingGroupOrderScrub", "CanvasEdit_SortingGroupOrder", "Chk_SortingGroupSortAtRoot"] {
        let rect = find_named_rect(&group, id).ok_or_else(|| format!("narrow Inspector missing {id}"))?;
        require(within(inspector, rect), format!("{id} overflows the 220px Inspector"))?;
    }
    select(editor, "Gem");
    for name in ["HeroGroup", "WeaponGroup", "AccessoryGroup"] {
        let bits = editor.entity(name).to_bits();
        let badge = panel(&format!("EntityRow_{bits}::sg_badge"))?;
        require(within(hierarchy, badge), format!("{name} badge overflows Hierarchy"))?;
    }
    let bits = gem.to_bits();
    let row = panel(&format!("EntityRow_{bits}"))?;
    let name = panel(&format!("EntityRow_{bits}::lbl"))?;
    require(within(hierarchy, row) && row.height >= 22.0 && name.width >= 70.0, "narrow leaf row overflows or loses name width/hit height")?;
    for (_, node) in tree.iter().filter(|(_, node)| node.name.starts_with("SortingGroupBounds_") || node.name.starts_with("SortingStack")) {
        let rect = node.computed_rect;
        require(!(rect.x >= game.x && rect.x < game.x + game.width && rect.y >= game.y && rect.y < game.y + game.height),
            format!("{} leaks into Game", node.name))?;
    }
    let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, game)?;
    select(editor, "HeroGroup");
    let changed = editor.compositor.capture_game(&mut editor.app, &mut editor.state, game)?;
    require(image == changed, "Scene selection overlay changed Game RGBA")?;
    fs::write(out.join("WT07-geometry.json"), serde_json::to_vec_pretty(&json!({"inspector":inspector.width,"hierarchy":hierarchy.width,"scene":scene.width,"row_height":row.height,"name_width":name.width,"game_max_abs_diff":0}))?)?;
    Ok(())
}

pub(super) fn readonly_regression(editor: &mut Verification, out: &Path, label: &str, relative: &str) -> Result {
    let path = editor.state.project_root.join(relative);
    let before = fs::read(&path)?;
    open(editor, relative)?;
    let doc = me_scene::capture_scene_document(&mut editor.app.world, "S7 readonly");
    require(groups(&doc)?.entities.iter().all(|e| e.sorting_group.is_none()) && !editor.state.scene_dirty, "read-only load added a group or marked the scene dirty")?;
    let expected = (label == "reg-atlas-pages").then_some([11, 1, 0, 0]);
    capture(editor, out, label, &[], expected)?;
    if label == "reg-tilemap" {
        let (_, stats) = frame(editor, SIZES[0], &out.join("reg-tilemap-steady.png"))?;
        require(stats.world.batches == 6 && stats.tilemap.uploaded_chunks == 0,
            format!("Tilemap regression: {} world batches, {} uploads", stats.world.batches, stats.tilemap.uploaded_chunks))?;
    }
    require(!editor.state.scene_dirty && before == fs::read(path)?, "read-only capture modified source or dirty flag")
}

pub(super) fn canvas_click(editor: &mut Verification, output: &Path) -> Result {
    editor.state.apply_layout(crate::state::EditorLayout::TwoByThree);
    for size in SIZES {
        open(editor, REGRESSIONS[3].1)?;
        let original = editor.counter();
        let button = editor.entity(super::super::BUTTON);
        let [w, h] = size;
        let tree = game_tree(size);
        let rect = UiRect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 };
        let point = |editor: &mut Verification| -> Result<[f32; 2]> {
            let view = crate::game_input::sync_game_view(&mut editor.app, &editor.state, rect).1;
            let frame = me_ui_bridge::layout_frame(&mut editor.app.world, view);
            let button = frame.node(button).ok_or("Canvas button layout unavailable")?.target_rect;
            frame.view().ok_or("Canvas view missing")?.viewport.target_to_window([button.x + button.width * 0.5, button.y + button.height * 0.5])
                .ok_or_else(|| "Canvas click outside viewport".into())
        };
        let click = |editor: &mut Verification, [x, y]: [f32; 2]| {
            for action in [ElementState::Pressed, ElementState::Released] {
                editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
                editor.controls.handle_mouse_button(MouseButton::Left, action, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
                editor.state.flush_game_input(&mut editor.app);
            }
            editor.app.tick_edit_only();
        };
        let before = point(editor)?;
        click(editor, before);
        require(editor.counter() == original, "Edit view intercepted the Canvas click")?;
        editor.click("PlayButton");
        let pixel = point(editor)?;
        click(editor, pixel);
        require(editor.counter() == "Clicks: 1 | Crate Order: 10 (Front)" && editor.sprite_order() == 10, "Canvas click did not update text and world order in Play")?;
        let stem = output.join(format!("reg-canvas-click-{w}x{h}"));
        frame(editor, size, &stem.with_extension("png"))?;
        fs::write(stem.with_extension("json"), serde_json::to_vec_pretty(&json!({"click":pixel,"samples":[]}))?)?;
        editor.click("PlayButton");
        require(editor.counter() == original && !editor.state.scene_dirty, "Canvas Stop did not restore the edit scene")?;
    }
    Ok(())
}

pub(super) fn legacy(root: &Path, out: &Path) -> Result {
    use std::collections::BTreeSet;
    const RON_HISTORY: &[&str] = &[
        "assets/canvas-2d-mvp/scenes/Main.mscene.ron",
        "assets/sprite-canvas-animation/scenes/Animator.mscene.ron",
        "assets/canvas-mask-scroll-input/scenes/Main.mscene.ron",
        "assets/lighting-2d-mvp/scenes/DarkCanvas.mscene.ron",
        "assets/canvas-focus-navigation/scenes/Main.mscene.ron",
        "assets/particles-2d/scenes/Blend.mscene.ron",
        "assets/canvas-standard-controls/scenes/Main.mscene.ron",
    ];
    let original = root.join(PACK).join("legacy/OriginalWriterV18");
    let bin = original.with_extension("mscene.bin");
    let ron = original.with_extension("mscene.ron");
    require(fs::read(&bin)?.starts_with(b"MSCENE18"), "original writer binary signature changed")?;
    require(me_scene::load_scene_bin(&bin)? == me_scene::load_scene_ron(&ron)?, "original writer RON/binary decode differently")?;
    let mut files = vec![bin, ron];
    files.extend(RON_HISTORY.iter().map(|path| root.join(path)));
    for folder in ["crates/me-scene/tests/fixtures", "crates/me-scene/src/format/fixtures"] {
        for entry in fs::read_dir(root.join(folder))? { let path = entry?.path(); if path.is_file() { files.push(path); } }
    }
    files.sort();
    let mut reads = Vec::new();
    let mut binary_versions = BTreeSet::new();
    let mut ron_versions = BTreeSet::new();
    for path in files {
        let bytes = fs::read(&path)?;
        let (version, document) = match path.extension().and_then(|ext| ext.to_str()) {
            Some("bin") if bytes.starts_with(me_scene::format::SCENE_BIN_MAGIC) => {
                binary_versions.insert(me_scene::SCENE_SCHEMA_VERSION);
                (me_scene::SCENE_SCHEMA_VERSION, me_scene::load_scene_bin(&path))
            }
            Some("bin") if bytes.starts_with(b"MSCENE") => {
                let version = std::str::from_utf8(bytes.get(6..8).ok_or("truncated MSCENE header")?)?.parse::<u32>()?;
                binary_versions.insert(version);
                (version, me_scene::load_scene_bin(&path))
            }
            Some("ron") => {
                let (_, field) = std::str::from_utf8(&bytes)?.split_once("schema_version:").ok_or("archived RON lacks schema_version")?;
                let version = field.trim_start().split(|c: char| !c.is_ascii_digit()).next().unwrap_or_default().parse::<u32>()?;
                ron_versions.insert(version);
                (version, me_scene::load_scene_ron(&path))
            }
            // The v2 glTF binary is from the older ORCA import format and has no MSCENE signature.
            _ => continue,
        };
        let document = document.map_err(|error| format!("{}: {error}", path.display()))?;
        if version <= 19 { require(groups(&document)?.entities.iter().all(|e| e.sorting_group.is_none()), format!("{} acquired SortingGroup", path.display()))?; }
        require(bytes == fs::read(&path)?, "read-only archive changed its source bytes")?;
        reads.push(json!({"path":path.strip_prefix(root)?,"version":version,"entities":document.entities.len()}));
    }
    let missing_bin: Vec<_> = (3..=18).filter(|v| !binary_versions.contains(v)).collect();
    let missing_ron: Vec<_> = (2..=18).filter(|v| !ron_versions.contains(v)).collect();
    fs::write(out.join("WT07-archives.json"), serde_json::to_vec_pretty(&json!({
        "files":reads,"binary_versions":binary_versions,"ron_versions":ron_versions,"missing_bin":missing_bin,"missing_ron":missing_ron,
    }))?)?;
    Ok(())
}

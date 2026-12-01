use super::*;

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    crate::workspace::find_rect(tree, id).ok_or_else(|| format!("RGI layout missing {id}").into())
}

pub(super) fn pbr_target(editor: &mut Editor, [width, height]: [u32; 2]) -> Result {
    let window = [1600, 1440];
    editor.set_workspace(window, None);
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    for _ in 0..10 {
        let slot = editor.slot("game_view")?;
        let [w, h] = crate::game_input::viewport_dimensions(&editor.app.world, [slot.width, slot.height]);
        if [w, h] == [width, height] { return Ok(()); }
        let DockNode::Split { ratio, first, .. } = &mut editor.state.dock.main else { return Err("RGI expected vertical split".into()); };
        *ratio += (height as f32 - h as f32) / window[1] as f32;
        let DockNode::Split { ratio, .. } = first.as_mut() else { return Err("RGI expected viewport split".into()); };
        *ratio -= (width as f32 - w as f32) / window[0] as f32;
    }
    Err("RGI could not lay out an exact 1280×720 Game target".into())
}

fn inside(container: UiRect, item: UiRect) -> bool {
    let eps = 0.51;
    item.x >= container.x - eps && item.y >= container.y - eps
        && item.x + item.width <= container.x + container.width + eps
        && item.y + item.height <= container.y + container.height + eps
}

pub(super) fn controls(tree: &UiTree) -> Result<usize> {
    let pane = rect(tree, "FdGraphPane")?;
    let mut count = 0;
    let mut thin = 0;
    let mut handoffs = 0;
    let lanes = rect(tree, "FdRgLifetimeScroll::Rows")?;
    for (_, node) in tree.iter() {
        let id = node.name.as_str();
        if id.starts_with("FdRg") && (id.contains("::Grid_") || id.ends_with("::Cursor")
            || id.ends_with("::Lifetime") || id.ends_with("::GpuBar") || id.starts_with("FdRgAliasTick_") || id.contains("::Dash"))
        {
            require(node.style.corner_radius == 0.0, format!("RGI-01 {id} must have square corners"))?;
            thin += 1;
            if id.starts_with("FdRgAliasTick_") {
                let tick = intersection(node.computed_rect, intersection(lanes, pane));
                if tick.width >= 0.5 && tick.height >= 1.0 {
                    require(hover_name(tree, tick.x + tick.width * 0.5, tick.y + tick.height * 0.5) == id, format!("RGI-01 {id} lost its hover target"))?;
                    handoffs += 1;
                }
            }
        }
        let Some(owner) = id.strip_suffix("::Label").or_else(|| id.strip_suffix("::SpanLabel")) else { continue; };
        if !(owner.starts_with("Btn_FdRg") || owner.starts_with("Chip_FdRg") || owner.starts_with("Drop_FdRg")
            || owner.starts_with("FdRgNodeRow_") || owner.starts_with("FdRgSubPass_") || owner.starts_with("FdRgExpand_")
            || owner.starts_with("FdRgSlotRow_") || owner.starts_with("FdRgResourceRow_") || owner.starts_with("FdRgOcc_"))
            || owner.contains("::") { continue; }
        let mut item = intersection(node.computed_rect, pane);
        let mut parent = node.parent;
        while let Some(ancestor) = parent.and_then(|id| tree.get(id)) {
            if ancestor.style.clip_children { item = intersection(item, ancestor.computed_rect); }
            parent = ancestor.parent;
        }
        if item.width < 3.0 || item.height < 3.0 { continue; }
        let y = item.y + item.height / 2.0;
        for x in [item.x + 1.0, item.x + item.width * 0.5, item.x + item.width - 1.0] {
            let hit = hover_name(tree, x, y);
            require(hit == owner, format!("RGI-01 {id} has a dead zone at ({x:.1}, {y:.1}): {hit:?}"))?;
        }
        count += 1;
    }
    require(count >= 8 && thin > 0 && handoffs > 0, "RGI-01 insufficient graph hit targets, thin geometry or alias handoffs")?;
    Ok(count)
}

fn intersection(a: UiRect, b: UiRect) -> UiRect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    UiRect { x, y, width: ((a.x + a.width).min(b.x + b.width) - x).max(0.0),
        height: ((a.y + a.height).min(b.y + b.height) - y).max(0.0) }
}

pub(super) fn sizes(editor: &mut Editor) -> Result {
    editor.set_workspace(FULL, None);
    editor.click("Tab_FdViewSplit")?;
    editor.frame()?;
    let tree = editor.tree();
    let graph = rect(&tree, "FdGraphPane")?;
    let preview = rect(&tree, "FdPreviewPane")?;
    require(preview.y + preview.height <= graph.y + 0.51 && inside(rect(&tree, "FrameDebuggerBody")?, graph),
        "RGI-06 Split must stack Preview and Graph inside the panel")?;
    editor.click("Tab_FdViewGraph")?;
    editor.key(KeyCode::Home, KEYS);
    editor.tree();
    editor.click("Btn_FdRgFollowStep")?;
    for (button, expected) in [("Btn_FdRgZoomCompact", 28.0), ("Btn_FdRgZoomStd", 56.0), ("Btn_FdRgZoomWide", 92.0)] {
        editor.click(button)?;
        let tree = editor.tree();
        let col = rect(&tree, "FdRgLifetimeScroll::S0")?;
        require((col.width - expected).abs() < 0.51, format!("RGI-06 {button} drew a {:.1}px column instead of {expected}px", col.width))?;
    }
    // New captures clear the explicit zoom so the narrow layout can choose Compact.
    capture(editor)?;
    let frozen_size = shared(editor)?.target_size;
    for (size, width) in [([1024, 720], 690.0), ([880, 640], 380.0), ([880, 640], 300.0)] {
        editor.set_workspace(size, Some(width));
        editor.click("Tab_FdGraph")?;
        editor.frame()?;
        let tree = editor.tree();
        let body = rect(&tree, "FrameDebuggerBody")?;
        let pane = rect(&tree, "FdGraphPane")?;
        require(shared(editor)?.target_size == frozen_size, "RGI-06 resizing mutated frozen dimensions")?;
        require(inside(body, pane) && pane.width > 0.0 && [ "Tab_FdPreview", "Tab_FdGraph", "Tab_FdState" ].iter()
            .all(|id| crate::workspace::find_rect(&tree, id).is_some_and(|r| inside(body, r) && r.width > 0.0)),
            format!("RGI-06 {size:?}/{width}px panel overflows or lost a tab"))?;
        let toolbar = rect(&tree, "FdRgFilterBar")?;
        let search = rect(&tree, "Input_FdRgSearch")?;
        let filter = rect(&tree, if width < 560.0 { "Drop_FdRgFilter" } else { "Chip_FdRgAll" })?;
        require(inside(toolbar, search) && inside(toolbar, filter) && search.x + search.width <= filter.x + 0.51,
            format!("RGI-06 {size:?}/{width}px filter overlaps or overflows"))?;
        if width < 560.0 {
            let transport = rect(&tree, "FdToolbar::Transport")?;
            let title = rect(&tree, "FdToolbar")?;
            require(title.y + title.height <= transport.y + 0.51 && !has(&tree, "Chip_FdRgAll")
                && has(&tree, "Btn_FdRgNodes") && has(&tree, "Btn_FdRgSlots"),
                "RGI-06 narrow Dock did not compact toolbar, filters and section switch")?;
            editor.click("Drop_FdRgFilter")?;
            let tree = editor.tree();
            require(has(&tree, "Chip_FdRgCulled"), "RGI-06 compact filter dropdown did not open")?;
            editor.key(KeyCode::Escape, KEYS);
            require(!has(&editor.tree(), "Chip_FdRgCulled"), "RGI-06 Escape left compact filter popup open")?;
            editor.click("Btn_FdRgSlots")?;
            let tree = editor.tree();
            let names = rect(&tree, "FdRgLifetimeNames")?;
            let lanes = rect(&tree, "FdRgLifetimeScroll")?;
            require(!has(&tree, "FdRgNodeSection") && inside(pane, names) && inside(pane, lanes) && (names.width - 112.0).abs() < 0.51
                && names.x + names.width <= lanes.x + 0.51 && (rect(&tree, "FdRgLifetimeScroll::S0")?.width - 28.0).abs() < 0.51,
                "RGI-06 compact slots did not isolate timeline overflow with a fixed name column")?;
            editor.click("Btn_FdRgNodes")?;
        }
    }
    let live_size = fd(editor).live_size();
    require(live_size != frozen_size, "RGI-06 resize witness did not change the live viewport dimensions")?;
    editor.click("Btn_FdResizeCapture")?;
    editor.frozen()?;
    require(shared(editor)?.target_size == live_size, "RGI-06 resize recapture did not capture the new dimensions")?;
    Ok(())
}

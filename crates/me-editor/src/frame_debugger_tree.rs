use super::*;

const ROW: f32 = 22.0;
const CUT: f32 = 16.0;

enum TreeRow { Submit(usize, usize), Pass(usize), Event(usize), Cut }

fn tree_rows(fd: &FrameDebuggerUiState, report: &Report) -> Vec<TreeRow> {
    let search = fd.search.to_lowercase();
    let mut out = Vec::new();
    for submit in 0..report.submits.len() {
        let insert_at = out.len();
        let mut count = 0;
        for (pi, pass) in report.passes.iter().enumerate().filter(|(_, p)| p.submit == submit) {
            let pixel_reveal = fd.pixel_history.reveal_pass == Some(pi);
            let pass_match = pass.label.to_lowercase().contains(&search) || pass.graph.as_ref().is_some_and(|g| g.to_lowercase().contains(&search));
            let events: Vec<_> = pass.range.clone().filter(|&id| report.events.get(id).is_some_and(|event| {
                let stage = event.stage.as_str();
                let matches_stage = match fd.stage {
                    Stage::All => true,
                    Stage::Geometry => stage.starts_with("pbr_") || matches!(stage, "shadow_caster" | "wireframe") || pass.label.starts_with("shadow_") || pass.label.starts_with("forward_"),
                    Stage::Post => stage == "post_fullscreen",
                    Stage::TwoD => matches!(stage, "world_sprite_batch" | "pixel_perfect_blit" | "canvas_quad_batch") || pass.label.starts_with("clear_2d") || pass.label.starts_with("clear_pixel") || pass.label.starts_with("canvas_"),
                };
                fd.graph.jumped_event == Some(id) || fd.pixel_history.reveal_event == Some(id)
                    || matches_stage && (pass_match || [&event.pipeline, &event.stage, &event.source_name, &event.short_name].iter().any(|s| s.to_lowercase().contains(&search)))
            })).collect();
            if events.is_empty() && !pixel_reveal { continue; }
            count += events.len();
            if !search.is_empty() || !fd.collapsed_submits.contains(&submit) {
                out.push(TreeRow::Pass(pi));
                if !search.is_empty() || !fd.collapsed.contains(&pi) {
                    for id in events {
                        out.push(TreeRow::Event(id));
                        if id == fd.selected { out.push(TreeRow::Cut); }
                    }
                }
            }
        }
        if count > 0 || out.len() > insert_at { out.insert(insert_at, TreeRow::Submit(submit, count)); }
    }
    out
}

pub(super) fn pass_label(pass: &Pass, id: usize) -> String {
    let graph = pass.graph.as_deref().filter(|node| *node != pass.label).map_or(String::new(), |node| format!(" ({node})"));
    format!("Pass {id} · {}{graph}", pass.label)
}

pub(super) fn event_tree(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, report: &Report, w: f32, h: f32) {
    let fd = &state.tools.frame_dbg;
    let pane = node(tree, parent, "FdTreePane", UiStyle { width: Some(w), height: Some(h), gap: 0.0, clip_children: true, ..Default::default() });
    let filter = bar(tree, pane, "FdTreePane::Filter", 28.0, pk::ZEBRA);
    let search = kit::search_box(tree, "Input_FdSearch", &fd.search, "Filter pass / mesh / pipeline…", state.focused_input == FocusedInput::FrameDebugSearch, &state.ime_preedit);
    tree.add_child(filter, search);
    for (id, stage, label, width) in [("Chip_FdStageAll", Stage::All, "All", 25.0), ("Chip_FdStage3D", Stage::Geometry, "3D", 24.0),
        ("Chip_FdStagePost", Stage::Post, "Post", 31.0), ("Chip_FdStage2D", Stage::TwoD, "2D", 24.0)] { button(tree, filter, id, label, width, active(fd.stage == stage), state); }
    let pool_full = matches!(report.timing, Timing::Hardware { .. }) && report.passes.len() > 128;
    if pool_full {
        let r = bar(tree, pane, "FdTimestampPoolFull", 20.0, AMBER);
        caption(tree, r, "FdTimestampPoolFull::Label", "Timestamp pool full after 128 passes", pk::WARN, None, FontKind::Sans);
    }
    let view_h = (h - 52.0 - if pool_full { 20.0 } else { 0.0 }).max(0.0);
    let viewport = node(tree, pane, "FdTreeScroll", UiStyle { height: Some(view_h), gap: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() });
    let rows = tree_rows(fd, report);
    let height = |row: &TreeRow| if matches!(row, TreeRow::Cut) { CUT } else { ROW };
    let total = rows.iter().map(height).sum::<f32>();
    let max = (total - view_h).max(0.0);
    fd.tree_max.set(max);
    let mut scroll = fd.tree_scroll.get().clamp(0.0, max);
    if fd.reveal.replace(false) {
        let mut y = 0.0;
        for row in &rows {
            let selected = matches!(row, TreeRow::Event(id) if *id == fd.selected)
                && (fd.pixel_history.reveal_pass.is_none() || fd.pixel_history.reveal_event.is_some());
            let no_event = matches!(row, TreeRow::Pass(id) if fd.pixel_history.reveal_pass == Some(*id) && fd.pixel_history.reveal_event.is_none());
            if selected || no_event {
                let end = y + ROW + if selected { CUT } else { 0.0 };
                scroll = if y < scroll { y } else if end > scroll + view_h { end - view_h } else { scroll };
                break;
            }
            y += height(row);
        }
    }
    scroll = scroll.clamp(0.0, max);
    fd.tree_scroll.set(scroll);
    let peak = report.passes.iter().filter_map(|p| p.gpu_ms).fold(0.0_f64, f64::max);
    let mut y = -scroll;
    for row in &rows {
        if y >= view_h { break; }
        let rh = height(row);
        if y + rh > 0.0 && y < view_h { draw_row(tree, viewport, state, report, row, [w, y, rh], peak); }
        y += rh;
    }
    let footer = bar(tree, pane, "FdTreePane::Summary", 24.0, pk::ZEBRA);
    let summary = graph_actions::graph_for_view(fd).map_or_else(|| format!("Culled Graph Passes: {} · Bindless Slots/Page: {}", report.culled, report.slots_per_page),
        |g| format!("{} Culled · {} Slots · Saved {:.2} MiB", g.culled_node_count, g.physical_slot_count, g.saved_transient_bytes as f64 / 1_048_576.0));
    caption(tree, footer, "FdTreePane::Summary::Label", &summary, pk::MUTED, None, FontKind::Sans);
    if fd.graph.focus == RgFocus::Tree && fd.graph.view != RgView::Preview { graph_panel::line(tree, pane, "FdTreePane::Focus", [0.0, 0.0], [w, 1.0], pk::PINK); }
}

fn draw_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, report: &Report, row: &TreeRow, [w, y, h]: [f32; 3], peak: f64) {
    let fd = &state.tools.frame_dbg;
    let (id, indent, fg, bg) = match *row {
        TreeRow::Submit(i, _) => {
            let skipped = report.passes.iter().find(|pass| pass.submit == i).is_some_and(|pass| pass.range.start > fd.selected);
            (format!("FdSubmitRow_{i}"), 7.0, if skipped { pk::DIM } else { pk::HI }, CARD)
        }
        TreeRow::Pass(i) => (format!("FdPassRow_{i}"), 12.0, if fd.pixel_history.reveal_pass == Some(i) { pk::INFO }
            else if report.passes[i].range.start > fd.selected { pk::DIM } else { pk::TEXT },
            if fd.pixel_history.reveal_pass == Some(i) { BLUE } else { pk::ZEBRA }),
        TreeRow::Event(i) => (format!("FdEventRow_{i}"), 27.0, if i > fd.selected { pk::DIM } else { pk::TEXT }, if i == fd.selected { pk::SEL } else { pk::EDITOR }),
        TreeRow::Cut => ("FdTruncateCursor".into(), 27.0, pk::PINK, pk::EDITOR),
    };
    let r = node(tree, parent, &id, UiStyle { width: Some(w), height: Some(h), absolute_pos: Some([0.0, y]), direction: FlexDir::Row, gap: 3.0,
        fill_color: if state.hovered == id { pk::HOVER } else { bg }, pad: Some([indent, 0.0, 6.0, 0.0]), align_items: Some(Align::Center), corner_radius: 0.0, ..Default::default() });
    match *row {
        TreeRow::Submit(i, count) => {
            let arrow = if fd.collapsed_submits.contains(&i) && fd.search.is_empty() { "▶" } else { "▼" };
            caption(tree, r, format!("{id}::Label"), &format!("{arrow} Submit #{i} · {}", report.submits[i]), fg, None, FontKind::SansSemibold);
            caption(tree, r, format!("{id}::Count"), &format!("{count} events"), if fg == pk::DIM { pk::DIM } else { pk::MUTED }, Some(58.0), FontKind::Mono);
        }
        TreeRow::Pass(i) => {
            let p = &report.passes[i];
            let arrow = if fd.collapsed.contains(&i) && fd.search.is_empty() { "▶" } else { "▼" };
            button(tree, r, &format!("FdFoldPass_{i}"), arrow, 17.0, Button::Normal, state);
            let label = pass_label(p, i);
            let label = if fd.pixel_history.reveal_pass == Some(i) { format!("↳ {label}") } else { label };
            caption(tree, r, format!("{id}::Label"), &label, fg, None, FontKind::SansSemibold);
            if let Some(shared) = graph_actions::shared(fd).filter(|r| r.schema_version >= 2) && let Some(pass) = shared.passes.get(i) {
                let (tag, color) = pass.graph_exec_step.map_or_else(|| ("[Direct]".into(), pk::DIM), |s| (format!("[S{s}]"), pk::IC_CANVAS));
                caption(tree, r, format!("{id}::GraphStep"), &tag, color, Some(if pass.graph_exec_step.is_some() { 35.0 } else { 55.0 }), FontKind::Mono);
            }
            let draws = report.events[p.range.clone()].iter().filter(|e| !e.kind.starts_with("ClearPass")).count();
            caption(tree, r, format!("{id}::Draws"), &format!("{} draws", draws), fg, Some(45.0), FontKind::Sans);
            if let Some(ms) = p.gpu_ms {
                let available = if w >= 260.0 { 48.0 } else { 18.0 };
                let track = node(tree, r, format!("{id}::TimingTrack"), UiStyle { width: Some(available), height: Some(6.0), flex_shrink: 0.0, direction: FlexDir::Row, gap: 0.0, corner_radius: 0.0, ..Default::default() });
                node(tree, track, format!("{id}::TimingFill"), UiStyle { width: Some(((ms / peak.max(f64::EPSILON)).clamp(0.0, 1.0) as f32) * available),
                    height: Some(6.0), fill_color: if fg == pk::DIM { pk::DIM } else if p.range.contains(&fd.selected) { pk::PINK } else { pk::OK }, corner_radius: 0.0, ..Default::default() });
                caption(tree, r, format!("{id}::Timing"), &format!("{ms:.2} ms"), fg, Some(53.0), FontKind::Mono);
            } else {
                let pool = i >= 128 && matches!(report.timing, Timing::Hardware { .. });
                caption(tree, r, format!("{id}::Timing"), if pool { "N/A (Pool Full)" } else { "N/A" }, fg, Some(if pool { 96.0 } else { 28.0 }), FontKind::Mono);
            }
        }
        TreeRow::Event(i) => {
            let e = &report.events[i];
            node(tree, r, format!("{id}::Indent"), UiStyle { absolute_pos: Some([18.0, 0.0]), width: Some(1.0), height: Some(h), fill_color: pk::LINE, corner_radius: 0.0, ..Default::default() });
            if i == fd.selected {
                node(tree, r, format!("{id}::Accent"), UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(2.0), height: Some(h), fill_color: pk::PINK, corner_radius: 0.0, ..Default::default() });
            }
            caption(tree, r, format!("{id}::Label"), &format!("#{i} {}", e.short_name), fg, None, FontKind::Sans);
            if w >= 280.0 { caption(tree, r, format!("{id}::Stage"), &e.stage, if i == fd.selected { pk::PINK } else { fg }, Some(82.0), FontKind::Sans); }
        }
        TreeRow::Cut => {
            node(tree, r, format!("{id}::Line"), UiStyle { absolute_pos: Some([8.0, 0.0]), width: Some((w - 16.0).max(0.0)), height: Some(1.0), fill_color: pk::PINK, corner_radius: 0.0, ..Default::default() });
            caption(tree, r, format!("{id}::Label"), &format!("▲ Truncated after #{}", fd.selected), pk::PINK, None, FontKind::Sans);
        }
    }
}

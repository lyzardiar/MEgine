//! RGI acceptance through the ordinary capture, compositor, pointer and key paths.

mod layout;
mod run;
mod witnesses;
pub(super) use run::verify;

use super::*;
use crate::state::FocusedInput;
use crate::tool_state::{
    frame_debugger_actions::{FrameDebuggerUiState, Target},
    frame_debugger_graph_actions::{RgFilter, RgFocus, RgGrouping, RgSelection, RgView},
};
use me_gpu::RenderGraph;
use me_render::frame_debugger::{CompiledGraphReport, FrameCaptureReport, GraphNodeReplayState, GraphResourceKind, NoGraphReason, RenderGraphCaptureState};
use me_ui::WidgetKind;

const KEYS: ModifiersState = ModifiersState::empty();
const SIZE: [u32; 2] = [1280, 720];

fn fd(editor: &Editor) -> &FrameDebuggerUiState { &editor.state.tools.frame_dbg }

fn shared(editor: &Editor) -> Result<&FrameCaptureReport> {
    fd(editor).session.as_ref().and_then(|session| session.shared_report()).ok_or_else(|| "missing shared frozen report".into())
}

fn graph(editor: &Editor) -> Result<&CompiledGraphReport> {
    shared(editor)?.graph_for_submit(0).ok_or_else(|| "missing compiled graph for Submit #0".into())
}

fn has(tree: &UiTree, id: &str) -> bool { crate::workspace::find_rect(tree, id).is_some() }

fn label<'a>(tree: &'a UiTree, id: &str) -> &'a str {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == id => Some(text.as_str()),
        _ => None,
    }).unwrap_or("")
}

fn detail(tree: &UiTree) -> String {
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with("FdRgDetailCard::Row") => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

fn search(editor: &mut Editor, term: &str) -> Result {
    if !fd(editor).graph.search.is_empty() { search_clear(editor)?; }
    editor.click("Input_FdRgSearch")?;
    require(editor.state.focused_input == FocusedInput::FrameDebugGraphSearch, "RGI-02 search did not acquire text focus")?;
    type_text(editor, term);
    editor.key(KeyCode::Enter, KEYS);
    require(fd(editor).graph.search == term, format!("RGI-02 search input did not retain {term:?}"))
}

fn type_text(editor: &mut Editor, text: &str) {
    editor.controls.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) },
        &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
}

fn pass_step(report: &FrameCaptureReport, name: &str) -> Result<(u32, usize)> {
    report.passes.iter().find(|pass| pass.pass_label == name && pass.event_range.0 < pass.event_range.1)
        .map(|pass| (pass.pass_index, pass.event_range.1 as usize - 1)).ok_or_else(|| format!("missing nonempty {name} Pass").into())
}

fn immutable(editor: &Editor, snapshot: &RenderGraphCaptureState, inspections: u64) -> Result {
    require(shared(editor)?.render_graph == *snapshot, "RGI-04 truncated replay mutated its frozen graph")?;
    require(RenderGraph::<()>::inspection_count() == inspections, "RGI-04 truncated replay inspected a graph")
}

fn capture(editor: &mut Editor) -> Result {
    editor.key(KeyCode::Digit8, ModifiersState::CONTROL);
    editor.key(KeyCode::F5, KEYS);
    editor.frozen()
}

pub(super) fn canvas(editor: &mut Editor) -> Result {
    require(shared(editor)?.render_graph == RenderGraphCaptureState::NotApplicable { reason: NoGraphReason::PureOrtho2DBypass },
        "RGI-07 Canvas must report PureOrtho2DBypass")?;
    editor.click("Tab_FdViewGraph")?;
    let tree = editor.tree();
    require(has(&tree, "Card_FdRgNotApplicable") && !has(&tree, "FdRgNodeSection") && !has(&tree, "FdRgLifetimeSection"),
        "RGI-07 pure 2D graph card exposed graph rows or lanes")?;
    let selected = fd(editor).selected;
    editor.click("Btn_FdRgFocusTree")?;
    let report = shared(editor)?;
    require(fd(editor).graph.focus == RgFocus::Tree && fd(editor).selected == selected && report.events[selected].submit_index == 0
        && report.submits == ["me-render-2d-frame"], "RGI-07 pure 2D card did not focus its existing Pass tree")?;
    editor.click("Btn_FdRgBackToPreview")?;
    println!("RGI-07 pure 2D graph bypass and Pass tree focus PASS");
    Ok(())
}

fn expected_pool(editor: &Editor) -> (u32, u32) {
    let caps = &editor.gpu.caps;
    let anti_aliasing = editor.app.world.resource::<me_render::RenderPipelineAsset>().anti_aliasing;
    if anti_aliasing == me_render::AntiAliasingMode::Msaa4x && caps.supports_msaa_4x && !caps.is_software { (7, 4) } else { (5, 2) }
}

fn audit_slots(editor: &mut Editor, full: bool) -> Result {
    let (pool_slots, reuse) = expected_pool(editor);
    let (submit, depth, output, raw, handoff, forward, bloom) = {
        let report = shared(editor)?;
        let graph = graph(editor)?;
        let resource = |name| graph.resources.iter().find(|r| r.label == name).ok_or_else(|| format!("RGI-03 resource {name} missing"));
        let raw = resource("ssao_raw")?;
        let tail = resource(if full { "tonemapped_color" } else { "bloom_mip0" })?;
        let hdr = resource("hdr_color")?;
        let depth = resource("main_depth")?;
        let output = resource("viewport_color")?;
        let bytes = if full { 7_372_800 } else { 1_843_200 };
        require(report.target_size == SIZE && graph.physical_slot_count == pool_slots && graph.transient_slots.len() == pool_slots as usize
            && graph.saved_transient_bytes == bytes && graph.unaliased_transient_bytes.checked_sub(graph.aliased_pool_bytes) == Some(bytes),
            format!("RGI-03 expected {pool_slots} slots and {bytes} saved bytes, got {} slots and {} saved bytes",
                graph.physical_slot_count, graph.saved_transient_bytes))?;
        if pool_slots == 7 {
            for (index, name, format, bytes) in [(2, "hdr_color_msaa", "Rgba16Float", 29_491_200), (3, "main_depth_msaa", "Depth32Float", 14_745_600)] {
                let msaa = resource(name)?;
                let slot = &graph.transient_slots[index as usize];
                require(msaa.kind == GraphResourceKind::Transient && msaa.physical_slot == Some(index) && msaa.live_lifetime == Some((1, 1))
                    && [msaa.desc.width, msaa.desc.height] == SIZE && msaa.desc.format == format && msaa.desc.sample_count == 4 && msaa.desc.estimated_bytes == bytes
                    && !slot.reused && slot.occupants.iter().map(|span| span.resource_id).eq([msaa.resource_id]),
                    format!("RGI-03 {name} must occupy its exact non-shared 4× MSAA slot #{index}"))?;
            }
        }
        let slot = &graph.transient_slots[reuse as usize];
        require(graph.transient_slots.iter().filter(|s| s.reused).map(|s| s.slot_index).eq([reuse])
            && slot.desc.estimated_bytes == bytes && slot.occupants.iter().map(|span| (span.resource_id, span.first_step, span.last_step))
                .eq([(raw.resource_id, 2, 3), (tail.resource_id, if full { 5 } else { 4 }, if full { 6 } else { 5 })]),
            format!("RGI-03 Slot #{reuse} must be the only shared slot and contain the two exact disjoint spans"))?;
        require(graph.transient_slots.iter().all(|s| s.occupants.windows(2).all(|pair| pair[0].last_step < pair[1].first_step)
            && s.occupants.iter().all(|span| graph.resources.get(span.resource_id as usize)
                .is_some_and(|r| r.physical_slot == Some(s.slot_index) && r.desc == s.desc && r.live_lifetime == Some((span.first_step, span.last_step)))))
            && raw.physical_slot == Some(reuse) && tail.physical_slot == Some(reuse) && hdr.physical_slot != resource("tonemapped_color")?.physical_slot,
            "RGI-03 transient slots overlap or split the expected alias")?;
        require([depth, output].iter().all(|r| r.kind == GraphResourceKind::External && r.physical_slot.is_none()) && output.is_terminal_output,
            "RGI-03 main_depth / viewport_color must remain external and unpooled")?;
        (graph.submit_index, depth.resource_id, output.resource_id, raw.label.clone(), tail.label.clone(),
            pass_step(report, "ssao_half_pass")?.1, pass_step(report, if full { "tonemap_agx_pass" } else { "bloom_down2" })?.1)
    };
    let tree = editor.tree();
    let badge = label(&tree, "Badge_FdRgPoolSaved::Label");
    require(badge.contains(&format!("{pool_slots} Slots")) && badge.contains(if full { "7.03" } else { "1.76" }), format!("RGI-03 unexpected pool badge {badge:?}"))?;
    editor.click_child("FdRgNodeRow_4::Label", "FdRgNodeRow_4")?;
    let text = detail(&editor.tree());
    require(text.contains("Reads:") && text.contains("Writes:") && text.contains("RAW") && text.contains("hdr_color") && text.contains("bloom_mip0"),
        "RGI-03 Bloom detail lacks access metadata or RAW edges")?;
    for (step, resident) in [(forward, raw), (bloom, handoff)] {
        editor.state.tools.frame_dbg.set_step(step);
        editor.click(&format!("FdRgSlotRow_{reuse}"))?;
        let text = detail(&editor.tree());
        require(fd(editor).graph.selection == Some(RgSelection::Slot(submit, reuse))
            && text.contains(&format!("Resident @ Step #{step} · {resident}")), format!("RGI-04 Slot #{reuse} resident did not change with the truncated step"))?;
    }
    editor.click("Btn_FdRgGroupResources")?;
    require(fd(editor).graph.grouping == RgGrouping::Resources, "RGI-03 By Resource ID did not apply")?;
    for (id, name) in [(depth, "main_depth"), (output, "viewport_color")] {
        search(editor, name)?;
        let row = format!("FdRgResourceRow_{id}");
        let row_label = format!("{row}::Label");
        editor.click_child(&row_label, &row)?;
        let tree = editor.tree();
        require(fd(editor).graph.selection == Some(RgSelection::Resource(submit, id))
            && label(&tree, &row_label).starts_with("[Ext") && detail(&tree).contains("Slot: None"),
            format!("RGI-03 {name} did not show external ownership and no pool slot"))?;
    }
    search_clear(editor)?;
    editor.click("Btn_FdRgGroupSlots")?;
    require(fd(editor).graph.grouping == RgGrouping::Slots, "RGI-03 By Pool Slot did not apply")
}

fn locate(editor: &mut Editor) -> Result {
    let (shadow, down2, resolve) = {
        let report = shared(editor)?;
        let shadow = graph(editor)?.nodes[0].event_span.ok_or("RGI-04 shadow node has no events")?.1 as usize - 1;
        (shadow, pass_step(report, "bloom_down2")?, pass_step(report, "resolve_cas_fxaa_pass")?.1)
    };
    editor.key(KeyCode::Home, KEYS);
    double_click(editor, "FdRgNodeRow_0")?;
    editor.frozen()?;
    require(fd(editor).selected == shadow && fd(editor).options.attachment == Attachment::Depth, "RGI-04 shadow double-click did not seek to depth output")?;
    let compiled = graph(editor)?;
    require(compiled.nodes[0].replay_state_at(shadow as u32) == GraphNodeReplayState::ActiveAtStep
        && compiled.nodes[4].replay_state_at(shadow as u32) == GraphNodeReplayState::PendingAfterStep,
        "RGI-04 ActiveAtStep/PendingAfterStep mismatch on shadow")?;
    search(editor, "bloom_down2")?;
    editor.click(&format!("FdRgSubPass_{}", down2.0))?;
    editor.frozen()?;
    require(fd(editor).selected == down2.1 && fd(editor).options.attachment == Attachment::Color
        && graph(editor)?.nodes[0].replay_state_at(down2.1 as u32) == GraphNodeReplayState::CompletedBeforeStep,
        "RGI-04 Bloom sub-Pass did not seek to its exact color event")?;
    search_clear(editor)?;
    search(editor, "resolve_cas_fxaa")?;
    double_click(editor, "FdRgNodeRow_6")?;
    editor.frozen()?;
    require(fd(editor).selected == resolve, "RGI-04 Resolve double-click did not seek to output")?;
    search_clear(editor)
}

fn double_click(editor: &mut Editor, id: &str) -> Result {
    editor.state.last_click = None;
    editor.click_child(&format!("{id}::Label"), id)?;
    editor.click_child(&format!("{id}::Label"), id)
}

fn search_clear(editor: &mut Editor) -> Result {
    editor.click("Input_FdRgSearch")?;
    editor.key(KeyCode::Escape, KEYS);
    require(fd(editor).graph.search.is_empty() && editor.state.focused_input == FocusedInput::None, "RGI graph search did not clear")
}

fn keyboard(editor: &mut Editor) -> Result {
    editor.key(KeyCode::Digit8, ModifiersState::CONTROL);
    editor.key(KeyCode::KeyG, KEYS);
    require(fd(editor).graph.view == RgView::Preview, "RGI-05 G did not return to Preview")?;
    editor.key(KeyCode::KeyG, KEYS);
    require(fd(editor).graph.view == RgView::Graph && fd(editor).graph.focus == RgFocus::Graph, "RGI-05 G did not reopen Graph")?;
    editor.key(KeyCode::Tab, ModifiersState::SHIFT);
    require(fd(editor).graph.focus == RgFocus::Tree, "RGI-05 Shift+Tab did not return to the tree")?;
    editor.key(KeyCode::Tab, KEYS);
    require(fd(editor).graph.focus == RgFocus::Graph, "RGI-05 Tab did not focus Graph")?;
    let last = fd(editor).last();
    for (key, expected) in [(KeyCode::Home, 0), (KeyCode::BracketRight, 1), (KeyCode::BracketLeft, 0), (KeyCode::End, last)] {
        editor.key(key, KEYS);
        require(fd(editor).selected == expected, format!("RGI-05 {key:?} did not seek to {expected}"))?;
    }
    let page_steps = {
        let report = shared(editor)?;
        let resolve = &report.passes[report.events[last].pass_index as usize];
        let prev = report.passes[..resolve.pass_index as usize].iter().rev().find(|p| p.event_range.0 < p.event_range.1).ok_or("RGI-05 Resolve without previous Pass")?;
        (prev.event_range.1 as usize - 1, resolve.event_range.1 as usize - 1)
    };
    for (key, next) in [(KeyCode::PageUp, page_steps.0), (KeyCode::PageDown, page_steps.1)] {
        editor.key(key, KEYS);
        require(fd(editor).selected == next, format!("RGI-05 {key:?} did not cross a Pass boundary"))?;
    }
    for _ in 0..2 { editor.key(KeyCode::ArrowUp, KEYS); }
    require(fd(editor).graph.selection == Some(RgSelection::Node(0, 4)) && fd(editor).selected == last,
        "RGI-05 graph arrows did not select Bloom independently of replay")?;
    editor.key(KeyCode::ArrowDown, KEYS);
    require(fd(editor).graph.selection == Some(RgSelection::Node(0, 5)) && fd(editor).selected == last, "RGI-05 Down did not select Tonemap")?;
    editor.key(KeyCode::ArrowUp, KEYS);
    editor.key(KeyCode::Space, KEYS);
    require(fd(editor).graph.expanded.contains(&(0, 4)), "RGI-05 Space did not expand Bloom")?;
    let bloom_end = graph(editor)?.nodes[4].event_span.ok_or("Bloom missing events")?.1 as usize - 1;
    editor.key(KeyCode::Enter, KEYS);
    require(fd(editor).selected == bloom_end, "RGI-05 Enter did not seek to Bloom output")?;
    editor.key(KeyCode::Space, KEYS);
    editor.key(KeyCode::Slash, KEYS);
    require(editor.state.focused_input == FocusedInput::FrameDebugGraphSearch, "RGI-05 slash did not focus graph search")?;
    type_text(editor, "retain capture");
    require(fd(editor).graph.search == "retain capture", "RGI-05 keyboard text did not reach graph search")?;
    editor.key(KeyCode::Escape, KEYS);
    require(fd(editor).graph.search.is_empty() && editor.state.focused_input == FocusedInput::None, "RGI-05 first Escape did not clear search")?;
    let entity = editor.state.selected.ok_or("RGI-05 deletion protection requires a selected scene entity")?;
    let entities = editor.app.world.entities().len();
    editor.key(KeyCode::Escape, KEYS);
    editor.key(KeyCode::Delete, KEYS);
    require(fd(editor).status == Status::Frozen && fd(editor).selected == bloom_end && editor.state.selected == Some(entity)
        && editor.app.world.get_entity(entity).is_ok() && editor.app.world.entities().len() == entities, "RGI-05 Escape/Delete changed the capture or scene")?;
    editor.frozen()
}

fn timing(editor: &mut Editor) -> Result {
    editor.set_workspace([1600, 1200], None);
    search(editor, "shadow_csm")?;
    let tree = editor.tree();
    let timed = editor.gpu.caps.supports_timestamp_query;
    let graph = graph(editor)?;
    require(graph.nodes.iter().all(|node| node.gpu_time_ms.is_some() == timed && node.cpu_encode_us.is_finite())
        && !graph.edges.is_empty() && graph.saved_transient_bytes > 0, "RGI-07 timing mode altered live graph data")?;
    let gpu = label(&tree, "FdRgNodeRow_0::Gpu");
    require(if timed { gpu.ends_with(" ms") } else { gpu == "N/A" && !has(&tree, "FdRgNodeRow_0::GpuBar") },
        format!("RGI-07 node GPU column did not honor adapter timing ({gpu:?})"))?;
    search_clear(editor)
}

fn mixed(editor: &mut Editor, out: &Path) -> Result {
    editor.load(PBR)?;
    layout::pbr_target(editor, SIZE)?;
    let pbr_only = editor.live_game()?;
    editor.app.world.spawn((me_render::SpriteRenderer::default(), me_ecs::LocalTransform::default()));
    editor.app.tick_edit_only();
    let live = editor.live_game()?;
    let (sprite_pixels, _) = pixel_delta(&pbr_only, &live)?;
    let background = pbr_only.get_pixel(0, 0);
    let retained_pbr_pixels = pbr_only.pixels().zip(live.pixels()).filter(|(pbr, mixed)| pbr == mixed && *pbr != background).count();
    require(sprite_pixels > 0 && retained_pbr_pixels > 0, "RGI-04 mixed GameView did not show both the 3D scene and the 2D sprite")?;
    live.save(out.join("rgi-mixed-live.png"))?;
    capture(editor)?;
    run::open_graph(editor)?;
    write_ron(&out.join("rgi-mixed.ron"), shared(editor)?)?;
    let (pass, forward, overlay, last_step, snapshot) = {
        let report = shared(editor)?;
        require(report.submits == ["me-render-frame-encoder", "me-render-2d-frame"], format!("RGI-04 mixed submit order: {:?}", report.submits))?;
        require(report.target_size == SIZE && [live.width(), live.height()] == report.target_size, "RGI-04 mixed capture changed GameView dimensions")?;
        require(report.passes.iter().all(|pass| match pass.submit_index {
            0 => pass.graph_submit_index == Some(0) && matches!(pass.graph_node_id, Some(0..=6)) && pass.graph_node.is_some(),
            1 => pass.graph_submit_index.is_none() && pass.graph_node_id.is_none() && pass.graph_node.is_none(),
            _ => false,
        }), "RGI-04 mixed Pass crossed the graph submission boundary")?;
        let (pass, forward) = pass_step(report, "forward_pbr_pass")?;
        let (_, overlay) = pass_step(report, "world_sprites_2d")?;
        require(report.graph_node_for_event(overlay as u32).is_none(), "RGI-04 overlay event mapped into the 3D graph")?;
        (pass, forward, overlay, report.events.len() - 1, report.render_graph.clone())
    };
    let inspections = RenderGraph::<()>::inspection_count();
    tree_search(editor, "forward_pbr_pass")?;
    let row = format!("FdPassRow_{pass}");
    editor.click_child(&format!("{row}::Label"), &row)?;
    require(fd(editor).selected == forward && fd(editor).graph.selection == Some(RgSelection::Node(0, 1)),
        "RGI-04 Forward Pass row did not synchronize to its last event and N1")?;
    tree_search(editor, "world_sprites_2d")?;
    require(has(&editor.tree(), "FdSubmitRow_1"), "RGI-04 missing 2D Submit in the Pass tree")?;
    let row = format!("FdEventRow_{overlay}");
    editor.click_child(&format!("{row}::Label"), &row)?;
    let tree = editor.tree();
    require(fd(editor).selected == overlay && has(&tree, "Badge_FdRgOutsideGraph") && has(&tree, "FdGraphPane"),
        "RGI-04 clicking Submit #1 did not preserve and annotate the 3D graph")?;
    editor.frozen()?;
    let last = editor.replay(last_step, Attachment::Color, &out.join("rgi-mixed-last.png"))?;
    let (changed_pixels, max_channel_delta) = pixel_delta(&live, &last)?;
    println!("RGI-04 mixed GameView {}×{} RGBA8 last_step={last_step} sprite_pixels={sprite_pixels} retained_pbr_pixels={retained_pbr_pixels} changed_pixels={changed_pixels} max_channel_delta={max_channel_delta}", live.width(), live.height());
    require(changed_pixels == 0 && max_channel_delta == 0, format!("RGI-04 mixed final replay differs from live output at {changed_pixels} pixels (max channel delta {max_channel_delta})"))?;
    immutable(editor, &snapshot, inspections)
}

fn tree_search(editor: &mut Editor, term: &str) -> Result {
    editor.click("Input_FdSearch")?;
    editor.key(KeyCode::Escape, KEYS);
    editor.click("Input_FdSearch")?;
    type_text(editor, term);
    editor.key(KeyCode::Enter, KEYS);
    require(fd(editor).search == term, format!("RGI-04 Pass tree search did not retain {term}"))
}

fn lifecycle(editor: &mut Editor) -> Result {
    editor.load(PBR)?;
    layout::pbr_target(editor, SIZE)?;
    capture(editor)?;
    run::open_graph(editor)?;
    editor.click("FdRgExpand_4")?;
    let (_, reuse) = expected_pool(editor);
    editor.click(&format!("FdRgSlotRow_{reuse}"))?;
    require(fd(editor).graph.selection == Some(RgSelection::Slot(0, reuse)), "RGI-08 shared slot precondition failed")?;
    editor.click("Btn_FrozenResumeLive")?;
    released(editor, "Resume Live")?;
    capture(editor)?;
    editor.load(CANVAS)?;
    released(editor, "scene load")?;
    editor.load(PBR)?;
    capture(editor)?;
    editor.click("PlayButton")?;
    released(editor, "Play")?;
    capture(editor)?;
    editor.click("PlayButton")?;
    released(editor, "Stop")?;
    capture(editor)?;
    editor.compositor.scene_renderer.clear_custom_assets();
    editor.frame()?;
    released(editor, "render resource generation change")?;
    require(label(&editor.tree(), "Banner_FdInvalidated::Label").contains("resource"), "RGI-08 missing actual resource invalidation reason")?;
    let inspections = RenderGraph::<()>::inspection_count();
    editor.click("Btn_FdCaptureAgain")?;
    editor.frozen()?;
    require(!graph(editor)?.nodes.is_empty() && RenderGraph::<()>::inspection_count() == inspections.wrapping_add(1),
        "RGI-08 Capture Again did not inspect a fresh graph")?;
    editor.key(KeyCode::Digit8, ModifiersState::CONTROL);
    editor.key(KeyCode::F5, KEYS);
    editor.frozen()?;
    require(!graph(editor)?.nodes.is_empty() && RenderGraph::<()>::inspection_count() == inspections.wrapping_add(2)
        && !has(&editor.tree(), "Banner_FdInvalidated"), "RGI-08 F5 did not create a fresh graph")
}

fn released(editor: &mut Editor, action: &str) -> Result {
    let fd = fd(editor);
    require(fd.status == Status::Disabled && fd.session.is_none() && fd.preview.is_none() && fd.graph.selection.is_none()
        && fd.graph.expanded.is_empty() && !fd.frozen(2), format!("RGI-08 {action} retained stale capture or selection"))?;
    require(!has(&editor.tree(), "Banner_FrozenViewport"), format!("RGI-08 {action} did not restore the live viewport"))
}

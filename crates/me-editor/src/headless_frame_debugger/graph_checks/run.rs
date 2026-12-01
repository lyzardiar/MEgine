use super::*;

pub(in super::super) fn verify(editor: &mut Editor, out: &Path) -> Result {
    let mut errors = Vec::new();
    editor.load(PBR)?;
    editor.state.tools.frame_dbg.target = Target::Game;
    layout::pbr_target(editor, SIZE)?;
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().ssao_full_resolution = false;
    let before = RenderGraph::<()>::inspection_count();
    editor.frame()?;
    editor.frame()?;
    let live_count = RenderGraph::<()>::inspection_count().wrapping_sub(before);
    require(fd(editor).report().is_none(), "RGI-01 rendered live frames with a frozen session")?;
    capture(editor)?;
    let capture_count = RenderGraph::<()>::inspection_count().wrapping_sub(before).wrapping_sub(live_count);
    println!("RGI-01 live_inspections={live_count} capture_inspections={capture_count}");
    record(&mut errors, "RGI-01 graph collection", require(live_count == 0 && capture_count == 1, "expected 0 live and 1 capture inspection"));
    require(shared(editor)?.target_size == SIZE, "RGI-03 expected a 1280×720 real capture")?;
    write_ron(&out.join("rgi-pbr-half.ron"), shared(editor)?)?;
    open_graph(editor)?;
    let hit_result = layout::controls(&editor.tree()).map(|count| println!("RGI-01 controls={count}"));
    record(&mut errors, "RGI-01 widget hit and geometry", hit_result);

    if !record(&mut errors, "RGI-03 half-res pool and grouping", audit_slots(editor, false)) { reset(editor)?; }
    if !record(&mut errors, "RGI-04 graph-to-event jumps and invariance", replay_check(editor, locate)) { reset(editor)?; }
    if !record(&mut errors, "RGI-05 keyboard and scene isolation", replay_check(editor, keyboard)) { reset(editor)?; }
    witnesses::verify(editor, &mut errors)?;
    reset(editor)?;
    record(&mut errors, "RGI-06 responsive sizes and resize capture", layout::sizes(editor));

    layout::pbr_target(editor, SIZE)?;
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().ssao_full_resolution = true;
    reset(editor)?;
    let software = editor.gpu.caps.is_software;
    write_ron(&out.join("rgi-pbr-full-request.ron"), shared(editor)?)?;
    println!("RGI-03 full_ssao_effective={}", !software);
    record(&mut errors, "RGI-03 full-res request pool and grouping", audit_slots(editor, !software));
    record(&mut errors, "RGI-07 adapter GPU timing", timing(editor));
    record(&mut errors, "RGI-07 no-graph and v1 recapture", witnesses::legacy_recapture(editor));
    record(&mut errors, "RGI-04 mixed event-to-graph and invariance", mixed(editor, out));
    record(&mut errors, "RGI-08 lifecycle and recapture", lifecycle(editor));

    require(errors.is_empty(), format!("RGI failures ({}) — {}", errors.len(), errors.join(" | ")))
}

fn replay_check(editor: &mut Editor, check: fn(&mut Editor) -> Result) -> Result {
    let snapshot = shared(editor)?.render_graph.clone();
    let inspections = RenderGraph::<()>::inspection_count();
    check(editor)?;
    immutable(editor, &snapshot, inspections)
}

fn reset(editor: &mut Editor) -> Result {
    capture(editor)?;
    open_graph(editor)
}

pub(super) fn open_graph(editor: &mut Editor) -> Result {
    let tab = if has(&editor.tree(), "Tab_FdViewGraph") { "Tab_FdViewGraph" } else { "Tab_FdGraph" };
    editor.click(tab)
}

pub(super) fn record(errors: &mut Vec<String>, label: &str, result: Result) -> bool {
    match result {
        Ok(()) => { println!("{label} PASS"); true }
        Err(error) => {
            let message = format!("{label} FAIL ({error})");
            eprintln!("{message}");
            errors.push(message);
            false
        }
    }
}

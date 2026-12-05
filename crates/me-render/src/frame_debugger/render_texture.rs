use super::{FrameCaptureReport, RenderGraphCaptureState};
use crate::render_texture::AuxiliaryFrame;

pub(super) fn prepend(main: &mut FrameCaptureReport, auxiliary: &mut FrameCaptureReport, frame: &AuxiliaryFrame) {
    let label = format!("RT:{}", frame.name);
    let edge = format!("{label} [slot #{}]", frame.slot);
    let depth = format!("{label}:Depth");
    let submit_label = format!("me-render-offscreen-rt:{}", frame.name);
    for submit in &mut auxiliary.submits { *submit = submit_label.clone(); }
    for pass in &mut auxiliary.passes {
        pass.pass_label = format!("AuxCameraPass:{} / {}", frame.name, pass.pass_label);
        if let Some(color) = &mut pass.color_target
            && color.size == frame.size && color.format == "Rgba8UnormSrgb" {
            color.name = label.clone();
            pass.writes.push(edge.clone());
        }
        if let Some(target) = &mut pass.depth_target && target.size == frame.size && target.format == "Depth32Float" { target.name = depth.clone(); }
    }
    let event_offset = auxiliary.events.len() as u32;
    let pass_offset = auxiliary.passes.len() as u32;
    let submit_offset = auxiliary.submits.len() as u32;
    for event in &mut main.events {
        event.event_id += event_offset;
        event.pass_index += pass_offset;
        event.submit_index += submit_offset;
        if event.quad_sources.iter().any(|source| source.sprite_guid == Some(frame.guid)) {
            event.state.bindings.push(edge.clone());
            let pass = &mut main.passes[(event.pass_index - pass_offset) as usize];
            if !pass.reads.contains(&edge) { pass.reads.push(edge.clone()); }
        }
    }
    for pass in &mut main.passes {
        pass.pass_index += pass_offset;
        pass.submit_index += submit_offset;
        pass.graph_submit_index = pass.graph_submit_index.map(|index| index + submit_offset);
        pass.event_range.0 += event_offset;
        pass.event_range.1 += event_offset;
    }
    for particle in &mut main.particle_2d_order { particle.event_id += event_offset; }
    if let Some(lod) = &mut main.lod_view {
        for pass in &mut lod.pass_triangles { pass.pass_index += pass_offset; }
    }
    for pass in &mut main.unmapped_pass_indices { *pass += pass_offset; }
    let mut graphs = auxiliary.render_graph.graphs().to_vec();
    for graph in &mut graphs { graph.encoder_label = submit_label.clone(); }
    graphs.extend(main.render_graph.graphs().iter().cloned().map(|mut graph| {
        graph.submit_index += submit_offset;
        for node in &mut graph.nodes {
            for pass in &mut node.pass_indices { *pass += pass_offset; }
            if let Some((start, end)) = &mut node.event_span { *start += event_offset; *end += event_offset; }
        }
        graph
    }));
    if !graphs.is_empty() { main.render_graph = RenderGraphCaptureState::Captured { graphs }; }
    main.submits.splice(..0, auxiliary.submits.iter().cloned());
    main.passes.splice(..0, auxiliary.passes.iter().cloned());
    main.events.splice(..0, auxiliary.events.iter().cloned());
    main.unmapped_pass_indices.splice(..0, auxiliary.unmapped_pass_indices.iter().copied());
    main.particle_2d_order.splice(..0, auxiliary.particle_2d_order.iter().copied());
    main.total_cpu_encode_us += auxiliary.total_cpu_encode_us;
    main.total_gpu_time_ms = main.total_gpu_time_ms.zip(auxiliary.total_gpu_time_ms).map(|(a, b)| a + b);
    main.culled_graph_passes += auxiliary.culled_graph_passes;
    main.timestamp_pool_exhausted |= auxiliary.timestamp_pool_exhausted;
}

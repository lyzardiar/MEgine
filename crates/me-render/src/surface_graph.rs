//! Bind the asset compiler's validated graph to the forward pass or the preview mesh.
use me_asset::surface_shader::graph::{GraphOutput, GraphProgram, Slot};

#[cfg(test)]
mod tests;

fn sample(slot: Slot, uv: &str) -> String {
    let field = match slot {
        Slot::Albedo => "mr_model.w", Slot::Normal => "emissive.w", Slot::Orm => "tex_extra.x", Slot::Emissive => "tex_extra.y",
    };
    let array = slot.name();
    format!("textureSampleGrad({array}_array, mat_sampler, {uv}, i32(me_obj.{field} + 0.5), dpdx({uv}) * exp2(globals.urp_params.x), dpdy({uv}) * exp2(globals.urp_params.x)).rgb")
}

pub(crate) fn forward_hook(graph: &GraphProgram, preview: bool) -> String {
    let body = graph.body_with_normal_dot_view("uv", "globals.surface_time", "normal_dot_view", |slot, uv| if preview { slot.reference(uv) } else { sample(slot, uv) });
    let output = match graph.output() {
        GraphOutput::Tint(color) => format!("tint_channels({color})"),
        GraphOutput::Pbr { base, metallic, roughness, normal, emission, occlusion, clearcoat, clearcoat_roughness, anisotropy, subsurface } => {
            let vector = "vec3<f32>(-1.0)";
            format!("SurfaceChannels({base}, true, {}, {}, {}, {}, {}, {}, {}, {}, {})",
                metallic.unwrap_or("-1.0"), roughness.unwrap_or("-1.0"),
                normal.unwrap_or(vector), emission.unwrap_or(vector), occlusion.unwrap_or("-1.0"),
                clearcoat.unwrap_or("-1.0"), clearcoat_roughness.unwrap_or("-1.0"),
                anisotropy.unwrap_or("-2.0"), subsurface.unwrap_or("-1.0"))
        }
    };
    format!("fn me_surface_graph(uv: vec2<f32>, me_obj: GpuDrawObject, normal_dot_view: f32) -> SurfaceChannels {{\n{body}    return {output};\n}}\n")
}

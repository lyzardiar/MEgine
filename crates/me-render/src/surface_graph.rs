//! Bind the asset compiler's validated graph to the forward pass or the preview mesh.
use me_asset::surface_shader::graph::{GraphContext, GraphOutput, GraphProgram, Slot};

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
    let ctx = GraphContext {
        uv: "uv",
        time: "globals.surface_time",
        normal_dot_view: "normal_dot_view",
        world_pos: "world_pos",
        world_normal: "world_normal",
        view_dir: "view_dir",
        camera_pos: "globals.camera_pos.xyz",
        screen_pos: "screen_pos",
        front_facing: "front_facing",
        obj: "me_obj",
    };
    let body = graph.body_with_context(&ctx, |slot, uv| {
        if preview { slot.reference(uv) } else { sample(slot, uv) }
    });
    let vector = "vec3<f32>(-1.0)";
    let output = match graph.output() {
        GraphOutput::Tint(color) => format!("tint_channels({color})"),
        GraphOutput::Pbr {
            base, metallic, roughness, normal, emission, occlusion,
            clearcoat, clearcoat_roughness, anisotropy, subsurface,
            alpha, alpha_clip, specular: _, anisotropy_rotation, subsurface_color,
        } => {
            format!(
                "SurfaceChannels({base}, true, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, false, {}, {})",
                metallic.unwrap_or("-1.0"),
                roughness.unwrap_or("-1.0"),
                normal.unwrap_or(vector),
                emission.unwrap_or(vector),
                occlusion.unwrap_or("-1.0"),
                clearcoat.unwrap_or("-1.0"),
                clearcoat_roughness.unwrap_or("-1.0"),
                anisotropy.unwrap_or("-2.0"),
                subsurface.unwrap_or("-1.0"),
                alpha.unwrap_or("-1.0"),
                alpha_clip.unwrap_or("-1.0"),
                anisotropy_rotation.unwrap_or("-20.0"),
                subsurface_color.unwrap_or(vector),
            )
        }
        GraphOutput::Unlit { color, alpha, alpha_clip } => {
            format!(
                "SurfaceChannels({color}, true, -1.0, -1.0, {vector}, {vector}, -1.0, -1.0, -1.0, -2.0, -1.0, {}, {}, true, -20.0, {vector})",
                alpha.unwrap_or("-1.0"),
                alpha_clip.unwrap_or("-1.0"),
            )
        }
    };
    let vertex_hook = if graph.uses_vertex_offset() {
        let vbody = graph
            .vertex_body("local_pos", "local_normal", "uv", "globals.surface_time", "me_obj")
            .unwrap_or_default();
        format!(
            "fn me_surface_vertex_offset(local_pos: vec3<f32>, local_normal: vec3<f32>, uv: vec2<f32>, me_obj: GpuDrawObject) -> vec3<f32> {{\n{vbody}    return me_vertex_offset;\n}}\n"
        )
    } else {
        "fn me_surface_vertex_offset(local_pos: vec3<f32>, local_normal: vec3<f32>, uv: vec2<f32>, me_obj: GpuDrawObject) -> vec3<f32> { return vec3<f32>(0.0); }\n".into()
    };
    format!(
        "{vertex_hook}fn me_surface_graph(uv: vec2<f32>, me_obj: GpuDrawObject, normal_dot_view: f32, world_pos: vec3<f32>, world_normal: vec3<f32>, view_dir: vec3<f32>, screen_pos: vec2<f32>, front_facing: bool) -> SurfaceChannels {{\n{body}    return {output};\n}}\n"
    )
}

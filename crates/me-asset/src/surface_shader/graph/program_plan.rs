//! Runtime graph plan, context, output bindings, and preview/vertex WGSL emission.
use super::{CompileStats, PropertyLayout, Slot};
use std::fmt::Write;

pub(super) enum Step {
    Time { prefix: String, id: u32, scope: String },
    SinTime { prefix: String, id: u32, scope: String },
    CosTime { prefix: String, id: u32, scope: String },
    Sample { prefix: String, id: u32, scope: String, slot: Slot },
    Triplanar { prefix: String, id: u32, scope: String, slot: Slot },
    Property { prefix: String, id: u32, scope: String, name: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphOutput {
    Tint(&'static str),
    Pbr {
        base: &'static str,
        metallic: Option<&'static str>,
        roughness: Option<&'static str>,
        normal: Option<&'static str>,
        emission: Option<&'static str>,
        occlusion: Option<&'static str>,
        clearcoat: Option<&'static str>,
        clearcoat_roughness: Option<&'static str>,
        anisotropy: Option<&'static str>,
        subsurface: Option<&'static str>,
        alpha: Option<&'static str>,
        alpha_clip: Option<&'static str>,
        specular: Option<&'static str>,
        anisotropy_rotation: Option<&'static str>,
        subsurface_color: Option<&'static str>,
    },
    Unlit {
        color: &'static str,
        alpha: Option<&'static str>,
        alpha_clip: Option<&'static str>,
    },
}

impl GraphOutput {
    pub(super) fn write_tint_or_pbr(code: &mut String, is_pbr: bool, inputs: [&str; 16]) -> Self {
        let base = if is_pbr { "me_base" } else { "me_tint" };
        let names = [
            base, "me_metallic", "me_roughness", "me_normal", "me_emission", "me_occlusion",
            "me_clearcoat", "me_clearcoat_roughness", "me_anisotropy", "me_subsurface",
            "me_alpha", "me_alpha_clip", "me_specular", "me_anisotropy_rotation",
            "me_vertex_offset_unused", "me_subsurface_color",
        ];
        let mut outputs = [None; 16];
        for (index, value) in inputs.into_iter().enumerate().filter(|(i, v)| *i != 14 && !v.is_empty()) {
            let (lo, hi) = match index {
                0 | 3 | 15 => ("vec3<f32>(0.0)", "vec3<f32>(1.0)"),
                4 => ("vec3<f32>(0.0)", "vec3<f32>(65504.0)"),
                7 => ("0.04", "1.0"),
                8 => ("-1.0", "1.0"),
                13 => ("-6.2831853", "6.2831853"),
                _ => ("0.0", "1.0"),
            };
            let name = names[index];
            writeln!(code, "    let {name} = clamp({value}, {lo}, {hi});").unwrap();
            outputs[index] = Some(name);
        }
        if !is_pbr {
            return Self::Tint(base);
        }
        Self::Pbr {
            base,
            metallic: outputs[1],
            roughness: outputs[2],
            normal: outputs[3],
            emission: outputs[4],
            occlusion: outputs[5],
            clearcoat: outputs[6],
            clearcoat_roughness: outputs[7],
            anisotropy: outputs[8],
            subsurface: outputs[9],
            alpha: outputs[10],
            alpha_clip: outputs[11],
            specular: outputs[12],
            anisotropy_rotation: outputs[13],
            subsurface_color: outputs[15],
        }
    }

    pub(super) fn write_unlit(code: &mut String, color_val: &str, alpha_val: &str, clip_val: &str) -> Self {
        writeln!(code, "    let me_unlit_color = clamp({color_val}, vec3<f32>(0.0), vec3<f32>(65504.0));").unwrap();
        let alpha = (!alpha_val.is_empty()).then(|| {
            writeln!(code, "    let me_alpha = clamp({alpha_val}, 0.0, 1.0);").unwrap();
            "me_alpha"
        });
        let alpha_clip = (!clip_val.is_empty()).then(|| {
            writeln!(code, "    let me_alpha_clip = clamp({clip_val}, 0.0, 1.0);").unwrap();
            "me_alpha_clip"
        });
        Self::Unlit { color: "me_unlit_color", alpha, alpha_clip }
    }

    pub(super) fn preview_color(self) -> &'static str {
        match self {
            Self::Tint(c) | Self::Pbr { base: c, .. } | Self::Unlit { color: c, .. } => c,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GraphContext<'a> {
    pub uv: &'a str,
    pub time: &'a str,
    pub normal_dot_view: &'a str,
    pub world_pos: &'a str,
    pub world_normal: &'a str,
    pub view_dir: &'a str,
    pub camera_pos: &'a str,
    pub screen_pos: &'a str,
    pub front_facing: &'a str,
    pub obj: &'a str,
}

impl<'a> GraphContext<'a> {
    pub fn new(uv: &'a str, time: &'a str, normal_dot_view: &'a str) -> Self {
        Self {
            uv,
            time,
            normal_dot_view,
            world_pos: "vec3<f32>(me_uv, 0.0)",
            world_normal: "vec3<f32>(0.0, 0.0, 1.0)",
            view_dir: "vec3<f32>(0.0, 0.0, 1.0)",
            camera_pos: "vec3<f32>(0.0, 0.0, 2.0)",
            screen_pos: "me_uv",
            front_facing: "true",
            obj: "me_obj",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ContextFlags {
    pub fresnel: bool,
    pub world_pos: bool,
    pub world_normal: bool,
    pub view_dir: bool,
    pub camera_pos: bool,
    pub screen_pos: bool,
    pub front_facing: bool,
}

pub struct GraphProgram {
    pub(super) steps: Vec<Step>,
    pub(super) code: String,
    pub(super) output: GraphOutput,
    pub(super) flags: ContextFlags,
    pub(super) vertex_steps: Vec<Step>,
    pub(super) vertex_offset_code: Option<String>,
    pub(super) property_layout: PropertyLayout,
    pub(super) stats: CompileStats,
    pub(super) pipeline_hash: [u8; 32],
}

impl GraphProgram {
    pub fn output(&self) -> GraphOutput { self.output }
    pub fn property_layout(&self) -> &PropertyLayout { &self.property_layout }
    pub fn stats(&self) -> CompileStats { self.stats }
    pub fn uses_vertex_offset(&self) -> bool { self.vertex_offset_code.is_some() }
    pub fn has_alpha_clip(&self) -> bool {
        matches!(
            self.output,
            GraphOutput::Pbr { alpha_clip: Some(_), .. }
                | GraphOutput::Unlit { alpha_clip: Some(_), .. }
        )
    }
    pub fn has_properties(&self) -> bool { !self.property_layout.is_empty() }
    pub(crate) fn pipeline_hash(&self) -> [u8; 32] { self.pipeline_hash }

    pub fn body(&self, uv: &str, time: &str, sample: impl Fn(Slot, &str) -> String) -> String {
        let reference_angle = "sqrt(max(1.0 - dot(me_uv * 2.0 - vec2<f32>(1.0), me_uv * 2.0 - vec2<f32>(1.0)), 0.0))";
        self.body_with_normal_dot_view(uv, time, reference_angle, sample)
    }

    pub fn body_with_normal_dot_view(
        &self,
        uv: &str,
        time: &str,
        normal_dot_view: &str,
        sample: impl Fn(Slot, &str) -> String,
    ) -> String {
        let ctx = GraphContext::new(uv, time, normal_dot_view);
        self.body_with_context(&ctx, sample)
    }

    pub fn body_with_context(&self, ctx: &GraphContext<'_>, sample: impl Fn(Slot, &str) -> String) -> String {
        let mut body = format!("    let me_uv = {} + vec2<f32>(0.0);\n", ctx.uv);
        if self.flags.fresnel {
            writeln!(body, "    let me_normal_dot_view = {};", ctx.normal_dot_view).unwrap();
        }
        if self.flags.world_pos {
            writeln!(body, "    let me_world_pos = {};", ctx.world_pos).unwrap();
        }
        if self.flags.world_normal {
            writeln!(body, "    let me_world_normal = {};", ctx.world_normal).unwrap();
        }
        if self.flags.view_dir {
            writeln!(body, "    let me_view_dir = {};", ctx.view_dir).unwrap();
        }
        if self.flags.camera_pos {
            writeln!(body, "    let me_camera_pos = {};", ctx.camera_pos).unwrap();
        }
        if self.flags.screen_pos {
            writeln!(body, "    let me_screen_pos = {};", ctx.screen_pos).unwrap();
        }
        if self.flags.front_facing {
            writeln!(body, "    let me_front_facing = {};", ctx.front_facing).unwrap();
        }
        for step in &self.steps {
            match step {
                Step::Time { prefix, id, scope } => {
                    writeln!(body, "{prefix}    let {scope}mg{id}_seconds = {};", ctx.time).unwrap();
                }
                Step::SinTime { prefix, id, scope } => {
                    writeln!(body, "{prefix}    let {scope}mg{id}_sintime = sin({});", ctx.time).unwrap();
                }
                Step::CosTime { prefix, id, scope } => {
                    writeln!(body, "{prefix}    let {scope}mg{id}_costime = cos({});", ctx.time).unwrap();
                }
                Step::Sample { prefix, id, scope, slot } => {
                    let expr = sample(*slot, &format!("{scope}mg{id}_coords"));
                    writeln!(body, "{prefix}    let {scope}mg{id}_{} = {expr};", slot.name()).unwrap();
                }
                Step::Triplanar { prefix, id, scope, slot } => {
                    let sx = sample(*slot, &format!("{scope}mg{id}_uvx"));
                    let sy = sample(*slot, &format!("{scope}mg{id}_uvy"));
                    let sz = sample(*slot, &format!("{scope}mg{id}_uvz"));
                    writeln!(body, "{prefix}    let {scope}mg{id}_tx = {sx};").unwrap();
                    writeln!(body, "    let {scope}mg{id}_ty = {sy};").unwrap();
                    writeln!(body, "    let {scope}mg{id}_tz = {sz};").unwrap();
                    writeln!(
                        body,
                        "    let {scope}mg{id}_{} = {scope}mg{id}_tx * {scope}mg{id}_w.x + {scope}mg{id}_ty * {scope}mg{id}_w.y + {scope}mg{id}_tz * {scope}mg{id}_w.z;",
                        slot.name()
                    ).unwrap();
                }
                Step::Property { prefix, id, scope, name } => {
                    let expr = self.property_layout.wgsl_expr(ctx.obj, name)
                        .unwrap_or_else(|| "0.0f".into());
                    writeln!(body, "{prefix}    let {scope}mg{id}_prop = {expr};").unwrap();
                }
            }
        }
        body.push_str(&self.code);
        body
    }

    pub fn vertex_body(&self, pos: &str, normal: &str, uv: &str, time: &str, obj: &str) -> Option<String> {
        let code = self.vertex_offset_code.as_ref()?;
        let mut body = format!("    let me_uv = {uv} + vec2<f32>(0.0);\n");
        writeln!(body, "    let me_world_pos = {pos};").unwrap();
        writeln!(body, "    let me_world_normal = {normal};").unwrap();
        for step in &self.vertex_steps {
            match step {
                Step::Time { prefix, id, scope } => {
                    writeln!(body, "{prefix}    let {scope}mg{id}_seconds = {time};").unwrap();
                }
                Step::SinTime { prefix, id, scope } => {
                    writeln!(body, "{prefix}    let {scope}mg{id}_sintime = sin({time});").unwrap();
                }
                Step::CosTime { prefix, id, scope } => {
                    writeln!(body, "{prefix}    let {scope}mg{id}_costime = cos({time});").unwrap();
                }
                Step::Property { prefix, id, scope, name } => {
                    let expr = self.property_layout.wgsl_expr(obj, name)
                        .unwrap_or_else(|| "0.0f".into());
                    writeln!(body, "{prefix}    let {scope}mg{id}_prop = {expr};").unwrap();
                }
                _ => {}
            }
        }
        body.push_str(code);
        Some(body)
    }

    pub(super) fn preview(&self, time: &str) -> String {
        let reference_angle = "sqrt(max(1.0 - dot(me_uv * 2.0 - vec2<f32>(1.0), me_uv * 2.0 - vec2<f32>(1.0)), 0.0))";
        let mut body = format!("    let me_uv = {} + vec2<f32>(0.0);\n", super::codegen::UV);
        if self.flags.fresnel {
            writeln!(body, "    let me_normal_dot_view = {reference_angle};").unwrap();
        }
        if self.flags.world_pos {
            writeln!(body, "    let me_world_pos = vec3<f32>(me_uv, 0.0);").unwrap();
        }
        if self.flags.world_normal {
            writeln!(body, "    let me_world_normal = vec3<f32>(0.0, 0.0, 1.0);").unwrap();
        }
        if self.flags.view_dir {
            writeln!(body, "    let me_view_dir = vec3<f32>(0.0, 0.0, 1.0);").unwrap();
        }
        if self.flags.camera_pos {
            writeln!(body, "    let me_camera_pos = vec3<f32>(0.0, 0.0, 2.0);").unwrap();
        }
        if self.flags.screen_pos {
            writeln!(body, "    let me_screen_pos = me_uv;").unwrap();
        }
        if self.flags.front_facing {
            writeln!(body, "    let me_front_facing = true;").unwrap();
        }
        for step in &self.steps {
            match step {
                Step::Time { prefix, id, scope } => {
                    writeln!(body, "{prefix}    let {scope}mg{id}_seconds = {time};").unwrap();
                }
                Step::SinTime { prefix, id, scope } => {
                    writeln!(body, "{prefix}    let {scope}mg{id}_sintime = sin({time});").unwrap();
                }
                Step::CosTime { prefix, id, scope } => {
                    writeln!(body, "{prefix}    let {scope}mg{id}_costime = cos({time});").unwrap();
                }
                Step::Sample { prefix, id, scope, slot } => {
                    let expr = slot.reference(&format!("{scope}mg{id}_coords"));
                    writeln!(body, "{prefix}    let {scope}mg{id}_{} = {expr};", slot.name()).unwrap();
                }
                Step::Triplanar { prefix, id, scope, slot } => {
                    let sx = slot.reference(&format!("{scope}mg{id}_uvx"));
                    let sy = slot.reference(&format!("{scope}mg{id}_uvy"));
                    let sz = slot.reference(&format!("{scope}mg{id}_uvz"));
                    writeln!(body, "{prefix}    let {scope}mg{id}_tx = {sx};").unwrap();
                    writeln!(body, "    let {scope}mg{id}_ty = {sy};").unwrap();
                    writeln!(body, "    let {scope}mg{id}_tz = {sz};").unwrap();
                    writeln!(
                        body,
                        "    let {scope}mg{id}_{} = {scope}mg{id}_tx * {scope}mg{id}_w.x + {scope}mg{id}_ty * {scope}mg{id}_w.y + {scope}mg{id}_tz * {scope}mg{id}_w.z;",
                        slot.name()
                    ).unwrap();
                }
                Step::Property { prefix, id, scope, name } => {
                    let lit = property_preview_literal(&self.property_layout, name);
                    writeln!(body, "{prefix}    let {scope}mg{id}_prop = {lit};").unwrap();
                }
            }
        }
        body.push_str(&self.code);
        super::codegen::fragment(super::codegen::UV, &body, self.output.preview_color())
    }

    pub fn timed_uv_preview(&self) -> Option<String> {
        let has_time = self.steps.iter().any(|step| {
            matches!(step, Step::Time { .. } | Step::SinTime { .. } | Step::CosTime { .. })
        });
        has_time.then(|| {
            format!(
                "@group(0) @binding(0) var<uniform> me_preview_clock: vec4<f32>;\n{}",
                self.preview("me_preview_clock.x")
            )
        })
    }

    pub(super) fn compute_pipeline_hash(&self) -> [u8; 32] {
        let ctx = GraphContext::new("me_pipe_uv", "me_pipe_time", "me_pipe_ndv");
        let symbolic = self.body_with_context(&ctx, |slot, uv| {
            format!("me_sample_{}({uv})", slot.name())
        });
        let mut hasher = blake3::Hasher::new_derive_key("MEgine surface pipeline v4");
        hasher.update(symbolic.as_bytes());
        if self.uses_vertex_offset()
            && let Some(vbody) = self.vertex_body(
                "me_pipe_vpos",
                "me_pipe_vnrm",
                "me_pipe_vuv",
                "me_pipe_vtime",
                "me_pipe_obj",
            )
        {
            hasher.update(b"\0VTX\0");
            hasher.update(vbody.as_bytes());
        }
        *hasher.finalize().as_bytes()
    }
}

fn property_preview_literal(layout: &PropertyLayout, name: &str) -> String {
    let Some(slot) = layout.slot_by_name(name) else {
        return "0.0f".into();
    };
    let v = slot.default_value;
    let f = |x: f32| format!("{x:e}f");
    if slot.is_bool {
        if v[0] > 0.5 { "true".into() } else { "false".into() }
    } else {
        match slot.width {
            1 => f(v[0]),
            2 => format!("vec2<f32>({}, {})", f(v[0]), f(v[1])),
            3 => format!("vec3<f32>({}, {}, {})", f(v[0]), f(v[1]), f(v[2])),
            _ => format!("vec4<f32>({}, {}, {}, {})", f(v[0]), f(v[1]), f(v[2]), f(v[3])),
        }
    }
}

//! Topology validation, subgraph expansion and WGSL emission for surface graphs.
use super::{
    Channel, CustomPort, Graph, Kind, Link, MAX_NODES, Node, Port, RenderState, Slot,
    custom_fn,
    subgraph::{self, ExpandCtx, SubGraphAsset},
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[cfg(test)]
pub(super) const UV: &str = "me_graph_v2_uv";
#[cfg(not(test))]
const UV: &str = "me_graph_v2_uv";

pub(in crate::surface_shader) struct Generated {
    pub body: String,
    pub plan: Option<GraphProgram>,
    pub render_state: RenderState,
    pub rebuilt: bool,
}

pub(super) struct Topology {
    nodes: BTreeMap<u32, Node>,
    inputs: BTreeMap<(u32, u8), u32>,
    reachable: Vec<u32>,
}

impl Topology {
    pub(super) fn nodes(&self) -> &BTreeMap<u32, Node> { &self.nodes }
    pub(super) fn inputs(&self) -> &BTreeMap<(u32, u8), u32> { &self.inputs }
    pub(super) fn reachable(&self) -> &[u32] { &self.reachable }

    pub(super) fn new(graph: &Graph) -> Result<Self, String> {
        Self::build(&graph.nodes, &graph.links, None)
    }

    pub(super) fn new_for_subgraph(asset: &SubGraphAsset) -> Result<Self, String> {
        Self::build(&asset.nodes, &asset.links, Some((&asset.inputs, asset.output)))
    }

    fn build(nodes: &[Node], links: &[Link], sg: Option<(&[CustomPort], Port)>) -> Result<Self, String> {
        if nodes.len() > MAX_NODES {
            return Err(format!("Surface graphs permit at most {MAX_NODES} nodes."));
        }
        let mut topology = Self { nodes: BTreeMap::new(), inputs: BTreeMap::new(), reachable: Vec::new() };
        let (sg_inputs, sg_output) = sg.map_or((&[][..], None), |(ins, out)| (ins, Some(out)));
        let mut root = None;
        for node in nodes {
            if node.id == 0 || topology.nodes.insert(node.id, node.clone()).is_some() {
                return Err(format!("Invalid or duplicate surface graph node ID {}.", node.id));
            }
            if node.at.iter().any(|value| !value.is_finite() || value.abs() > 100000.0) {
                return Err(format!("Invalid position on node {}.", node.id));
            }
            match &node.kind {
                Kind::Float(value) if !value.is_finite() => {
                    return Err(format!("Expected finite values on node {}.", node.id));
                }
                Kind::Color(values) if !values.iter().all(|value| value.is_finite()) => {
                    return Err(format!("Expected finite values on node {}.", node.id));
                }
                Kind::Custom(spec) => custom_fn::validate_spec(spec, node.id)?,
                Kind::SubGraph(r) => subgraph::validate_ref(r, node.id)?,
                Kind::SubGraphInput(idx) => {
                    if sg.is_none() {
                        return Err(format!("SubGraphInput node {} is only allowed inside a SubGraph asset.", node.id));
                    }
                    if usize::from(*idx) >= sg_inputs.len() {
                        return Err(format!("SubGraphInput index {idx} on node {} is out of range.", node.id));
                    }
                }
                Kind::SubGraphOutput => {
                    if sg.is_none() {
                        return Err(format!("SubGraphOutput node {} is only allowed inside a SubGraph asset.", node.id));
                    }
                    if root.replace(node.id).is_some() {
                        return Err("SubGraph requires exactly one SubGraphOutput node.".into());
                    }
                }
                Kind::Tint | Kind::Pbr => {
                    if sg.is_some() {
                        return Err("SubGraph cannot contain Tint or PBR output nodes.".into());
                    }
                    if root.replace(node.id).is_some() {
                        return Err("Expected exactly one Tint or PBR output.".into());
                    }
                }
                _ => {}
            }
        }
        let root = root.ok_or_else(|| {
            if sg.is_some() { "SubGraph requires exactly one SubGraphOutput node." }
            else { "Expected exactly one Tint or PBR output." }
        })?;
        for &Link { from, to, input } in links {
            let output = topology.nodes.get(&from).ok_or_else(|| format!("Missing source node {from}."))?.kind.output_port(sg_inputs);
            let destination = topology.nodes.get(&to).ok_or_else(|| format!("Missing destination node {to}."))?;
            let specs = destination.kind.input_specs(sg_output);
            let (name, expected) = specs.get(usize::from(input)).ok_or_else(|| format!("Unknown input {input} on node {to}."))?;
            if output != Some(*expected) {
                return Err(format!("Node {from} cannot feed {name} on node {to}. Expected {expected:?}, got {output:?}."));
            }
            if topology.inputs.insert((to, input), from).is_some() {
                return Err(format!("Multiple links to {name} on node {to}."));
            }
        }
        let (mut active, mut finished, mut order) = (BTreeSet::new(), BTreeSet::new(), Vec::new());
        topology.visit(root, &mut active, &mut finished, &mut order)?;
        topology.reachable = std::mem::take(&mut order);
        for &id in topology.nodes.keys() {
            topology.visit(id, &mut active, &mut finished, &mut order)?;
        }
        Ok(topology)
    }

    fn visit(&self, id: u32, active: &mut BTreeSet<u32>, finished: &mut BTreeSet<u32>, order: &mut Vec<u32>) -> Result<(), String> {
        if finished.contains(&id) { return Ok(()); }
        if !active.insert(id) { return Err(format!("Surface graph cycle at node {id}.")); }
        for (_, &from) in self.inputs.range((id, 0)..=(id, u8::MAX)) {
            self.visit(from, active, finished, order)?;
        }
        active.remove(&id);
        finished.insert(id);
        order.push(id);
        Ok(())
    }

    pub(super) fn has_reachable_subgraph(&self) -> bool {
        self.reachable.iter().any(|id| matches!(self.nodes[id].kind, Kind::SubGraph(_)))
    }

    pub(super) fn generate(&self, expand: Option<&mut ExpandCtx<'_>>) -> Result<Generated, String> {
        // Unused v2/v3 nodes upgrade the header only. Keep the original Tint shader and key.
        self.emit(!self.reachable.iter().any(|id| self.nodes[id].kind.uses_v2_runtime()), expand)
    }

    pub(super) fn matches_tagged_fragment(&self, body: &str) -> Result<bool, String> {
        let Some((tag, _)) = body.strip_prefix("@fragment fn fs_custom(@location(2) me_graph_v2_").and_then(|rest| rest.split_once("_uv:")) else { return Ok(false); };
        if tag.len() != 16 || !tag.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) { return Ok(false); }
        Ok(body == self.emit(false, None)?.body.replace(UV, &format!("me_graph_v2_{tag}_uv")))
    }

    fn emit(&self, legacy: bool, expand: Option<&mut ExpandCtx<'_>>) -> Result<Generated, String> {
        let (mut code, mut steps, mut uses_fresnel, mut my_children) = (String::new(), Vec::new(), false, Vec::new());
        let (_, output) = self.emit_nodes(legacy, "", 0, &[], None, &mut code, &mut steps, &mut uses_fresnel, expand, &mut my_children)?;
        let output = output.ok_or("Missing surface graph output.")?;
        if legacy {
            return Ok(Generated { body: fragment("uv", &code, &output.0), plan: None, render_state: RenderState::default(), rebuilt: false });
        }
        let plan = GraphProgram { steps, code, output: output.1.unwrap(), uses_fresnel };
        Ok(Generated { body: plan.preview("me_uv.x * 0.0"), plan: Some(plan), render_state: RenderState::default(), rebuilt: false })
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_nodes(
        &self,
        legacy: bool,
        scope: &str,
        depth: usize,
        bound_inputs: &[&str],
        sg_asset: Option<&SubGraphAsset>,
        code: &mut String,
        steps: &mut Vec<Step>,
        uses_fresnel: &mut bool,
        mut expand: Option<&mut ExpandCtx<'_>>,
        child_digests: &mut Vec<(String, String)>,
    ) -> Result<(Option<String>, Option<(String, Option<GraphOutput>)>), String> {
        let mut names = BTreeMap::<u32, String>::new();
        let sg_output = sg_asset.map(|a| a.output);
        for &id in &self.reachable {
            if let Some(ctx) = expand.as_deref_mut() { ctx.record_node()?; }
            let kind = &self.nodes[&id].kind;
            let specs = kind.input_specs(sg_output);
            let mut inputs = Vec::with_capacity(specs.len());
            for (index, (name, _)) in specs.iter().enumerate() {
                if let Some(from) = self.inputs.get(&(id, index as u8)) { inputs.push(names[from].as_str()); }
                else if kind.required(index) { return Err(format!("Connect {name} on {} node {id}.", kind.label())); }
                else { inputs.push(""); }
            }
            let get = |i: usize| inputs.get(i).copied().unwrap_or("");
            let (a, b, c) = (get(0), get(1), get(2));
            let name = if legacy { format!("n{id}") } else { format!("{scope}n{id}v") };
            let expression = match kind {
                Kind::Uv if !legacy => { names.insert(id, "me_uv".into()); continue; }
                Kind::Uv => "uv".into(),
                Kind::SubGraphInput(idx) => { names.insert(id, bound_inputs[usize::from(*idx)].to_owned()); continue; }
                Kind::SubGraphOutput => return Ok((Some(a.to_owned()), None)),
                Kind::U => format!("{a}.x"),
                Kind::V => format!("{a}.y"),
                Kind::Float(value) => format!("{value:e}f"),
                Kind::Color([r, g, b]) => format!("vec3<f32>({r:e}f, {g:e}f, {b:e}f)"),
                Kind::Rgb => format!("vec3<f32>({a}, {b}, {c})"),
                Kind::Add | Kind::AddRgb => format!("{a} + {b}"),
                Kind::Multiply | Kind::MultiplyRgb | Kind::Scale => format!("{a} * {b}"),
                Kind::Subtract => format!("{a} - {b}"),
                Kind::OneMinus => format!("1.0f - {a}"),
                Kind::Saturate => format!("clamp({a}, 0.0f, 1.0f)"),
                Kind::Mix => format!("mix({a}, {b}, vec3<f32>({c}))"),
                Kind::Vec2 => format!("vec2<f32>({a}, {b})"),
                Kind::TilingAndOffset => format!("{a} * {b} + {c}"),
                Kind::ValueNoise => value_noise(code, scope, id, a, b),
                Kind::Fresnel => {
                    *uses_fresnel = true;
                    let power = if a.is_empty() { "1.0" } else { a };
                    format!("pow(1.0 - clamp(me_normal_dot_view, 0.0, 1.0), max({power}, 0.0001))")
                }
                Kind::Sin => format!("sin({a})"),
                Kind::Channel(channel) => format!("{a}.{}", match channel { Channel::R => "r", Channel::G => "g", Channel::B => "b" }),
                Kind::Time => {
                    steps.push(Step::Time { prefix: std::mem::take(code), id, scope: scope.to_owned() });
                    names.insert(id, format!("{scope}mg{id}_seconds"));
                    continue;
                }
                Kind::Sample(slot) => {
                    let uv = if a.is_empty() { "me_uv" } else { a };
                    writeln!(code, "    let {scope}mg{id}_coords = {uv} + vec2<f32>(0.0);").unwrap();
                    steps.push(Step::Sample { prefix: std::mem::take(code), id, scope: scope.to_owned(), slot: *slot });
                    names.insert(id, format!("{scope}mg{id}_{}", slot.name()));
                    continue;
                }
                Kind::Custom(spec) => custom_fn::emit_custom(spec, id, scope, &inputs, code)?,
                Kind::SubGraph(call) => {
                    let ctx = expand.as_deref_mut().ok_or("Surface graph uses SubGraph nodes; compile with a SubGraph resolver.")?;
                    let resolved = ctx.check_depth_and_cycle(call, depth)?;
                    let canonical = resolved.path.replace('\\', "/");
                    let res: Result<(String, String), String> = (|| {
                        subgraph::check_interface(id, call, &resolved)?;
                        let child_topo = Topology::new_for_subgraph(&resolved.asset)?;
                        let child_scope = ctx.next_scope();
                        let mut nested = Vec::new();
                        let (child_out, _) = child_topo.emit_nodes(
                            false, &child_scope, depth + 1, &inputs, Some(&resolved.asset),
                            code, steps, uses_fresnel, Some(ctx), &mut nested,
                        )?;
                        nested.sort();
                        nested.dedup();
                        let digest = subgraph::compute_digest(&resolved, &nested);
                        Ok((child_out.ok_or("Missing SubGraphOutput value.")?, digest))
                    })();
                    ctx.active_stack.pop();
                    let (child_out, digest) = res?;
                    if depth == 0 { ctx.root_hashes.insert(id, digest.clone()); }
                    child_digests.push((canonical.clone(), digest));
                    ctx.deps.entry(canonical).or_insert(resolved);
                    names.insert(id, child_out);
                    continue;
                }
                Kind::Tint if legacy => return Ok((None, Some((a.to_owned(), None)))),
                Kind::Tint | Kind::Pbr => {
                    let arr = [get(0), get(1), get(2), get(3), get(4), get(5), get(6), get(7), get(8), get(9)];
                    let output = GraphOutput::write(code, matches!(kind, Kind::Pbr), arr);
                    return Ok((None, Some((String::new(), Some(output)))));
                }
            };
            writeln!(code, "    let {name} = {expression};").unwrap();
            names.insert(id, name);
        }
        Ok((None, None))
    }
}

fn value_noise(code: &mut String, scope: &str, id: u32, uv: &str, scale: &str) -> String {
    let (p, cell, weight) = (format!("{scope}mg{id}_p"), format!("{scope}mg{id}_cell"), format!("{scope}mg{id}_weight"));
    let (seed, hash, corners) = (format!("{scope}mg{id}_seed"), format!("{scope}mg{id}_hash"), format!("{scope}mg{id}_corners"));
    writeln!(code, "    let {p} = clamp({uv} * {scale}, vec2<f32>(-8388608.0), vec2<f32>(8388607.0));").unwrap();
    writeln!(code, "    let {cell} = bitcast<vec2<u32>>(vec2<i32>(floor({p})));").unwrap();
    writeln!(code, "    let {weight} = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract({p}));").unwrap();
    writeln!(code, "    let {seed} = ((vec4<u32>({cell}.x) + vec4<u32>(0u, 1u, 0u, 1u)) * 0x8da6b343u) ^ ((vec4<u32>({cell}.y) + vec4<u32>(0u, 0u, 1u, 1u)) * 0xd8163841u);").unwrap();
    writeln!(code, "    let {hash} = ({seed} ^ ({seed} >> vec4<u32>(16u))) * 0x45d9f3bu;").unwrap();
    writeln!(code, "    let {corners} = vec4<f32>(({hash} ^ ({hash} >> vec4<u32>(16u))) >> vec4<u32>(8u)) / 16777215.0f;").unwrap();
    format!("mix(mix({corners}.x, {corners}.y, {weight}.x), mix({corners}.z, {corners}.w, {weight}.x), {weight}.y)")
}

fn fragment(uv: &str, code: &str, color: &str) -> String {
    format!("@fragment fn fs_custom(@location(2) {uv}: vec2<f32>) -> @location(0) vec4<f32> {{\n{code}    return vec4<f32>({color}, 1.0);\n}}\n")
}

impl Slot {
    pub fn name(self) -> &'static str {
        match self { Self::Albedo => "albedo", Self::Normal => "normal", Self::Orm => "orm", Self::Emissive => "emissive" }
    }

    pub fn reference(self, uv: &str) -> String {
        match self {
            Self::Albedo => format!("vec3<f32>(0.2 + 0.6 * abs(fract({uv}.x * 4.0) - step(0.5, fract({uv}.y * 4.0))))"),
            Self::Normal => format!("vec3<f32>(0.5 + 0.2 * sin({uv} * 25.13274), 1.0)"),
            Self::Orm => format!("vec3<f32>(1.0, fract({uv}.y), fract({uv}.x))"),
            Self::Emissive => format!("vec3<f32>(fract({uv}), 0.25)"),
        }
    }
}

enum Step {
    Time { prefix: String, id: u32, scope: String },
    Sample { prefix: String, id: u32, scope: String, slot: Slot },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphOutput {
    Tint(&'static str),
    Pbr {
        base: &'static str, metallic: Option<&'static str>, roughness: Option<&'static str>,
        normal: Option<&'static str>, emission: Option<&'static str>, occlusion: Option<&'static str>,
        clearcoat: Option<&'static str>, clearcoat_roughness: Option<&'static str>,
        anisotropy: Option<&'static str>, subsurface: Option<&'static str>,
    },
}

impl GraphOutput {
    fn write(code: &mut String, is_pbr: bool, inputs: [&str; 10]) -> Self {
        let base = if is_pbr { "me_base" } else { "me_tint" };
        let names = [
            base, "me_metallic", "me_roughness", "me_normal", "me_emission", "me_occlusion",
            "me_clearcoat", "me_clearcoat_roughness", "me_anisotropy", "me_subsurface",
        ];
        let mut outputs = [None; 10];
        for (index, value) in inputs.into_iter().enumerate().filter(|(_, value)| !value.is_empty()) {
            let (lo, hi) = match index {
                0 | 3 => ("vec3<f32>(0.0)", "vec3<f32>(1.0)"),
                4 => ("vec3<f32>(0.0)", "vec3<f32>(65504.0)"),
                7 => ("0.04", "1.0"),
                8 => ("-1.0", "1.0"),
                _ => ("0.0", "1.0"),
            };
            let name = names[index];
            writeln!(code, "    let {name} = clamp({value}, {lo}, {hi});").unwrap();
            outputs[index] = Some(name);
        }
        if !is_pbr { return Self::Tint(base); }
        let [_, metallic, roughness, normal, emission, occlusion, clearcoat, clearcoat_roughness, anisotropy, subsurface] = outputs;
        Self::Pbr { base, metallic, roughness, normal, emission, occlusion, clearcoat, clearcoat_roughness, anisotropy, subsurface }
    }
}

pub struct GraphProgram {
    steps: Vec<Step>,
    code: String,
    output: GraphOutput,
    uses_fresnel: bool,
}

impl GraphProgram {
    pub fn output(&self) -> GraphOutput { self.output }

    pub fn body(&self, uv: &str, time: &str, sample: impl Fn(Slot, &str) -> String) -> String {
        let reference_angle = "sqrt(max(1.0 - dot(me_uv * 2.0 - vec2<f32>(1.0), me_uv * 2.0 - vec2<f32>(1.0)), 0.0))";
        self.body_with_normal_dot_view(uv, time, reference_angle, sample)
    }

    pub fn body_with_normal_dot_view(&self, uv: &str, time: &str, normal_dot_view: &str, sample: impl Fn(Slot, &str) -> String) -> String {
        let mut body = format!("    let me_uv = {uv} + vec2<f32>(0.0);\n");
        if self.uses_fresnel { writeln!(body, "    let me_normal_dot_view = {normal_dot_view};").unwrap(); }
        for step in &self.steps {
            match step {
                Step::Time { prefix, id, scope } => writeln!(body, "{prefix}    let {scope}mg{id}_seconds = {time};").unwrap(),
                Step::Sample { prefix, id, scope, slot } => {
                    let expression = sample(*slot, &format!("{scope}mg{id}_coords"));
                    writeln!(body, "{prefix}    let {scope}mg{id}_{} = {expression};", slot.name()).unwrap();
                }
            }
        }
        body.push_str(&self.code);
        body
    }

    fn preview(&self, time: &str) -> String {
        let color = match self.output { GraphOutput::Tint(color) | GraphOutput::Pbr { base: color, .. } => color };
        fragment(UV, &self.body(UV, time, Slot::reference), color)
    }

    pub fn timed_uv_preview(&self) -> Option<String> {
        self.steps.iter().any(|step| matches!(step, Step::Time { .. })).then(|| {
            format!("@group(0) @binding(0) var<uniform> me_preview_clock: vec4<f32>;\n{}", self.preview("me_preview_clock.x"))
        })
    }
}

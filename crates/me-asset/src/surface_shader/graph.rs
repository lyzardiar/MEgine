//! Typed surface graphs stored in the first line of the generated WGSL.
use super::{MAX_BYTES, Program, render_state::RenderState};
pub use super::render_state::{BlendMode, CullMode};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[cfg(test)]
mod tests;

pub const MAX_NODES: usize = 96;
const MARKER: &str = "// me-surface-graph";
const UV: &str = "me_graph_v2_uv";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    #[serde(default, skip_serializing_if = "RenderState::is_default")]
    pub render_state: RenderState,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: u32,
    pub at: [f32; 2],
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub from: u32,
    pub to: u32,
    pub input: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    Float,
    Vec2,
    Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slot { Albedo, Normal, Orm, Emissive }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel { R, G, B }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Kind {
    Uv,
    U,
    V,
    Float(f32),
    Color([f32; 3]),
    Rgb,
    Add,
    Multiply,
    AddRgb,
    MultiplyRgb,
    Scale,
    Mix,
    Tint,
    Sample(Slot),
    Channel(Channel),
    Time,
    Sin,
    Vec2,
    Pbr,
    TilingAndOffset,
    OneMinus,
    Saturate,
    Subtract,
    ValueNoise,
    Fresnel,
}

impl Kind {
    fn extended(self) -> bool {
        matches!(self, Self::Sample(_) | Self::Channel(_) | Self::Time | Self::Sin | Self::Vec2 | Self::Pbr
            | Self::TilingAndOffset | Self::OneMinus | Self::Saturate | Self::Subtract | Self::ValueNoise | Self::Fresnel)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Uv => "UV",
            Self::U => "U",
            Self::V => "V",
            Self::Float(_) => "Float",
            Self::Color(_) => "Color",
            Self::Rgb => "RGB",
            Self::Add => "Add",
            Self::Multiply => "Multiply",
            Self::AddRgb => "Add RGB",
            Self::MultiplyRgb => "Multiply RGB",
            Self::Scale => "Scale",
            Self::Mix => "Mix",
            Self::Tint => "Tint",
            Self::Sample(slot) => match slot {
                Slot::Albedo => "Sample Albedo", Slot::Normal => "Sample Normal", Slot::Orm => "Sample ORM", Slot::Emissive => "Sample Emissive",
            },
            Self::Channel(channel) => match channel { Channel::R => "Channel R", Channel::G => "Channel G", Channel::B => "Channel B" },
            Self::Time => "Time",
            Self::Sin => "Sin",
            Self::Vec2 => "Vec2",
            Self::Pbr => "PBR",
            Self::TilingAndOffset => "UV Tiling and Offset",
            Self::OneMinus => "One Minus",
            Self::Saturate => "Saturate",
            Self::Subtract => "Subtract",
            Self::ValueNoise => "Value Noise",
            Self::Fresnel => "Fresnel",
        }
    }

    pub fn inputs(self) -> &'static [(&'static str, Port)] {
        match self {
            Self::Uv | Self::Time | Self::Float(_) | Self::Color(_) => &[],
            Self::U | Self::V | Self::Sample(_) => &[("UV", Port::Vec2)],
            Self::Rgb => &[("R", Port::Float), ("G", Port::Float), ("B", Port::Float)],
            Self::Add | Self::Multiply | Self::Subtract => &[("A", Port::Float), ("B", Port::Float)],
            Self::AddRgb | Self::MultiplyRgb => &[("A", Port::Rgb), ("B", Port::Rgb)],
            Self::Scale => &[("RGB", Port::Rgb), ("Factor", Port::Float)],
            Self::Mix => &[("A", Port::Rgb), ("B", Port::Rgb), ("Factor", Port::Float)],
            Self::Tint | Self::Channel(_) => &[("RGB", Port::Rgb)],
            Self::Sin => &[("Radians", Port::Float)],
            Self::Vec2 => &[("U", Port::Float), ("V", Port::Float)],
            Self::TilingAndOffset => &[("UV", Port::Vec2), ("Tiling", Port::Vec2), ("Offset", Port::Vec2)],
            Self::ValueNoise => &[("UV", Port::Vec2), ("Scale", Port::Float)],
            Self::Fresnel => &[("Power", Port::Float)],
            Self::OneMinus | Self::Saturate => &[("Value", Port::Float)],
            Self::Pbr => &[("Base Color", Port::Rgb), ("Metallic", Port::Float), ("Roughness", Port::Float),
                ("Normal", Port::Rgb), ("Emission", Port::Rgb), ("Occlusion", Port::Float)],
        }
    }

    pub fn output(self) -> Option<Port> {
        match self {
            Self::Uv | Self::Vec2 | Self::TilingAndOffset => Some(Port::Vec2),
            Self::U | Self::V | Self::Float(_) | Self::Add | Self::Multiply | Self::Time | Self::Sin | Self::Channel(_)
                | Self::OneMinus | Self::Saturate | Self::Subtract | Self::ValueNoise | Self::Fresnel => Some(Port::Float),
            Self::Color(_) | Self::Rgb | Self::AddRgb | Self::MultiplyRgb | Self::Scale | Self::Mix | Self::Sample(_) => Some(Port::Rgb),
            Self::Tint | Self::Pbr => None,
        }
    }

    pub fn required(self, input: usize) -> bool {
        match self { Self::Pbr => input == 0, Self::Sample(_) | Self::Fresnel => false, _ => true }
    }
}

impl Default for Graph {
    fn default() -> Self {
        Self {
            nodes: vec![Node { id: 1, at: [40.0, 72.0], kind: Kind::Color([0.20, 0.55, 0.90]) }, Node { id: 2, at: [300.0, 72.0], kind: Kind::Tint }],
            links: vec![Link { from: 1, to: 2, input: 0 }],
            render_state: RenderState::default(),
        }
    }
}

impl Graph {
    fn version(&self) -> &'static str {
        if self.nodes.iter().any(|node| node.kind.extended()) { "v2" } else { "v1" }
    }

    /// Replace one input link after validating the entire draft.
    pub fn connect(&mut self, link: Link) -> Result<bool, String> {
        let mut candidate = self.clone();
        candidate.links.retain(|edge| edge.to != link.to || edge.input != link.input);
        candidate.links.push(link);
        Topology::new(&candidate)?;
        if candidate.links.len() == self.links.len() && self.links.contains(&link) {
            return Ok(false);
        }
        self.links = candidate.links;
        Ok(true)
    }
}

pub struct CompiledGraph {
    pub source: String,
    pub program: Program,
}

pub(super) struct Generated {
    pub body: String,
    pub plan: Option<GraphProgram>,
    pub render_state: RenderState,
}

/// Compile only reachable nodes and preserve the full draft in the source header.
pub fn compile_graph(graph: &Graph) -> Result<CompiledGraph, String> {
    graph.render_state.validate()?;
    let topology = Topology::new(graph)?;
    let version = graph.version();
    let mut generated = topology.generate()?;
    let render_state = graph.render_state.normalized();
    generated.render_state = render_state;
    let canonical = Graph {
        nodes: topology.nodes.values().copied().collect(),
        links: topology.inputs.iter().map(|(&(to, input), &from)| Link { from, to, input }).collect(),
        render_state,
    };
    let json = serde_json::to_string(&canonical).map_err(|error| error.to_string())?;
    let source = format!("{MARKER} {version} {json}\n{}", generated.body);
    let program = Program::from_parts(&source, Some(generated))?;
    Ok(CompiledGraph { source, program })
}

/// Read the graph header and verify it against the generated shader body.
pub fn read_graph(source: &str) -> Result<Option<Graph>, String> {
    let Some((graph, _)) = decode(source)? else { return Ok(None); };
    super::program::validate_fragment(source)?;
    Ok(Some(graph))
}

pub(super) fn decode(source: &str) -> Result<Option<(Graph, Generated)>, String> {
    if source.len() > MAX_BYTES {
        return Err("Shader source exceeds 16 KiB.".into());
    }
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut markers = text.lines().enumerate().filter(|(_, line)| {
        line.trim_start().strip_prefix(MARKER).is_some_and(|suffix| suffix.is_empty() || suffix.starts_with(char::is_whitespace))
    });
    let Some((line, header)) = markers.next() else { return Ok(None); };
    if line != 0 || markers.next().is_some() {
        return Err("Expected one surface graph marker on the first line.".into());
    }
    let record = header.strip_prefix(MARKER).and_then(|suffix| suffix.strip_prefix(' '))
        .ok_or("Expected a surface graph version and JSON on the first line.")?;
    let (version, json) = record.split_once(' ').unwrap_or((record, ""));
    if !matches!(version, "v1" | "v2") {
        return Err(format!("Unsupported surface graph version: {version:?}."));
    }
    let graph: Graph = serde_json::from_str(json).map_err(|error| format!("Invalid surface graph JSON: {error}"))?;
    if version != graph.version() { return Err("Surface graph version does not match its node types.".into()); }
    graph.render_state.validate()?;
    let topology = Topology::new(&graph)?;
    let mut generated = topology.generate()?;
    generated.render_state = graph.render_state.normalized();
    let body = text.split_once('\n').map_or("", |(_, body)| body).replace("\r\n", "\n");
    if body != generated.body && !(version == "v2" && topology.matches_tagged_fragment(&body)?) {
        return Err("Surface graph WGSL differs from the generated source.".into());
    }
    Ok(Some((graph, generated)))
}

struct Topology {
    nodes: BTreeMap<u32, Node>,
    inputs: BTreeMap<(u32, u8), u32>,
    reachable: Vec<u32>,
}

impl Topology {
    fn new(graph: &Graph) -> Result<Self, String> {
        if graph.nodes.len() > MAX_NODES {
            return Err(format!("Surface graphs permit at most {MAX_NODES} nodes."));
        }
        let mut topology = Self { nodes: BTreeMap::new(), inputs: BTreeMap::new(), reachable: Vec::new() };
        let mut root = None;
        for &node in &graph.nodes {
            if node.id == 0 || topology.nodes.insert(node.id, node).is_some() {
                return Err(format!("Invalid or duplicate surface graph node ID {}.", node.id));
            }
            if node.at.iter().any(|value| !value.is_finite() || value.abs() > 100000.0) {
                return Err(format!("Invalid position on node {}.", node.id));
            }
            let finite = match node.kind {
                Kind::Float(value) => value.is_finite(),
                Kind::Color(values) => values.iter().all(|value| value.is_finite()),
                _ => true,
            };
            if !finite {
                return Err(format!("Expected finite values on node {}.", node.id));
            }
            if node.kind.output().is_none() && root.replace(node.id).is_some() {
                return Err("Expected exactly one Tint or PBR output.".into());
            }
        }
        let root = root.ok_or("Expected exactly one Tint or PBR output.")?;
        for &Link { from, to, input } in &graph.links {
            let output = topology.nodes.get(&from).ok_or_else(|| format!("Missing source node {from}."))?.kind.output();
            let destination = topology.nodes.get(&to).ok_or_else(|| format!("Missing destination node {to}."))?;
            let &(name, expected) = destination.kind.inputs().get(usize::from(input)).ok_or_else(|| format!("Unknown input {input} on node {to}."))?;
            if output != Some(expected) {
                return Err(format!("Node {from} cannot feed {name} on node {to}. Expected {expected:?}, got {output:?}."));
            }
            if topology.inputs.insert((to, input), from).is_some() {
                return Err(format!("Multiple links to {name} on node {to}."));
            }
        }
        let mut active = BTreeSet::new();
        let mut finished = BTreeSet::new();
        let mut order = Vec::new();
        topology.visit(root, &mut active, &mut finished, &mut order)?;
        topology.reachable = std::mem::take(&mut order);
        for &id in topology.nodes.keys() {
            topology.visit(id, &mut active, &mut finished, &mut order)?;
        }
        Ok(topology)
    }

    fn visit(&self, id: u32, active: &mut BTreeSet<u32>, finished: &mut BTreeSet<u32>, order: &mut Vec<u32>) -> Result<(), String> {
        if finished.contains(&id) {
            return Ok(());
        }
        if !active.insert(id) {
            return Err(format!("Surface graph cycle at node {id}."));
        }
        for (_, &from) in self.inputs.range((id, 0)..=(id, u8::MAX)) {
            self.visit(from, active, finished, order)?;
        }
        active.remove(&id);
        finished.insert(id);
        order.push(id);
        Ok(())
    }

    fn generate(&self) -> Result<Generated, String> {
        // An unused v2 node upgrades the metadata only. Keep the original Tint shader and key.
        self.emit(!self.reachable.iter().any(|id| self.nodes[id].kind.extended()))
    }

    // Early v2 files always emitted the extended fragment with a tagged UV argument.
    fn matches_tagged_fragment(&self, body: &str) -> Result<bool, String> {
        let Some((tag, _)) = body.strip_prefix("@fragment fn fs_custom(@location(2) me_graph_v2_").and_then(|rest| rest.split_once("_uv:")) else { return Ok(false); };
        if tag.len() != 16 || !tag.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) { return Ok(false); }
        Ok(body == self.emit(false)?.body.replace(UV, &format!("me_graph_v2_{tag}_uv")))
    }

    fn emit(&self, legacy: bool) -> Result<Generated, String> {
        let mut code = String::new();
        let mut steps = Vec::new();
        let mut uses_fresnel = false;
        let mut names = BTreeMap::<u32, String>::new();
        for &id in &self.reachable {
            let kind = self.nodes[&id].kind;
            let mut inputs = [""; 6];
            for (index, &(name, _)) in kind.inputs().iter().enumerate() {
                if let Some(from) = self.inputs.get(&(id, index as u8)) { inputs[index] = &names[from]; }
                else if kind.required(index) { return Err(format!("Connect {name} on {} node {id}.", kind.label())); }
            }
            let [a, b, c, ..] = inputs;
            let name = if legacy { format!("n{id}") } else { format!("n{id}v") };
            let expression = match kind {
                Kind::Uv if !legacy => { names.insert(id, "me_uv".into()); continue; }
                Kind::Uv => "uv".into(),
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
                Kind::ValueNoise => value_noise(&mut code, id, a, b),
                Kind::Fresnel => {
                    uses_fresnel = true;
                    let power = if a.is_empty() { "1.0" } else { a };
                    format!("pow(1.0 - clamp(me_normal_dot_view, 0.0, 1.0), max({power}, 0.0001))")
                }
                Kind::Sin => format!("sin({a})"),
                Kind::Channel(channel) => format!("{a}.{}", match channel { Channel::R => "r", Channel::G => "g", Channel::B => "b" }),
                Kind::Time => {
                    steps.push(Step::Time { prefix: std::mem::take(&mut code), id });
                    names.insert(id, format!("mg{id}_seconds"));
                    continue;
                }
                Kind::Sample(slot) => {
                    let uv = if a.is_empty() { "me_uv" } else { a };
                    writeln!(code, "    let mg{id}_coords = {uv} + vec2<f32>(0.0);").unwrap();
                    steps.push(Step::Sample { prefix: std::mem::take(&mut code), id, slot });
                    names.insert(id, format!("mg{id}_{}", slot.name()));
                    continue;
                }
                Kind::Tint if legacy => {
                    return Ok(Generated { body: fragment("uv", &code, a), plan: None, render_state: RenderState::default() });
                }
                Kind::Tint | Kind::Pbr => {
                    let output = GraphOutput::write(&mut code, kind, inputs);
                    let plan = GraphProgram { steps, code, output, uses_fresnel };
                    return Ok(Generated { body: plan.preview("me_uv.x * 0.0"), plan: Some(plan), render_state: RenderState::default() });
                }
            };
            writeln!(code, "    let {name} = {expression};").unwrap();
            names.insert(id, name);
        }
        Err("Missing surface graph output.".into())
    }
}

fn value_noise(code: &mut String, id: u32, uv: &str, scale: &str) -> String {
    // Keep unit lattice steps representable, including after large tiling or offset.
    let p = format!("mg{id}_p");
    let cell = format!("mg{id}_cell");
    let weight = format!("mg{id}_weight");
    let seed = format!("mg{id}_seed");
    let hash = format!("mg{id}_hash");
    let corners = format!("mg{id}_corners");
    writeln!(code, "    let {p} = clamp({uv} * {scale}, vec2<f32>(-8388608.0), vec2<f32>(8388607.0));").unwrap();
    writeln!(code, "    let {cell} = bitcast<vec2<u32>>(vec2<i32>(floor({p})));").unwrap();
    writeln!(code, "    let {weight} = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract({p}));").unwrap();
    // Hash the four corners in (00, 10, 01, 11) order.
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

    /// Reference maps for the standalone fragment and the editor's unassigned preview mesh.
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
    Time { prefix: String, id: u32 },
    Sample { prefix: String, id: u32, slot: Slot },
}

/// The names of the validated output expressions. Missing PBR channels inherit the material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphOutput {
    Tint(&'static str),
    Pbr {
        base: &'static str, metallic: Option<&'static str>, roughness: Option<&'static str>,
        normal: Option<&'static str>, emission: Option<&'static str>, occlusion: Option<&'static str>,
    },
}

impl GraphOutput {
    fn write(code: &mut String, kind: Kind, inputs: [&str; 6]) -> Self {
        let base = if kind == Kind::Pbr { "me_base" } else { "me_tint" };
        let names = [base, "me_metallic", "me_roughness", "me_normal", "me_emission", "me_occlusion"];
        let mut outputs = [None; 6];
        for (index, value) in inputs.into_iter().enumerate().filter(|(_, value)| !value.is_empty()) {
            let (lo, hi) = match index {
                0 | 3 => ("vec3<f32>(0.0)", "vec3<f32>(1.0)"),
                4 => ("vec3<f32>(0.0)", "vec3<f32>(65504.0)"),
                _ => ("0.0", "1.0"),
            };
            let name = names[index];
            writeln!(code, "    let {name} = clamp({value}, {lo}, {hi});").unwrap();
            outputs[index] = Some(name);
        }
        if kind == Kind::Tint { return Self::Tint(base); }
        let [_, metallic, roughness, normal, emission, occlusion] = outputs;
        Self::Pbr { base, metallic, roughness, normal, emission, occlusion }
    }
}

/// Generated only from validated graph nodes, never inferred from WGSL names or comments alone.
pub struct GraphProgram {
    steps: Vec<Step>,
    code: String,
    output: GraphOutput,
    uses_fresnel: bool,
}

impl GraphProgram {
    pub fn output(&self) -> GraphOutput { self.output }

    pub fn body(&self, uv: &str, time: &str, sample: impl Fn(Slot, &str) -> String) -> String {
        // The portable fragment has only UV input. Model a unit sphere under an orthographic view.
        let reference_angle = "sqrt(max(1.0 - dot(me_uv * 2.0 - vec2<f32>(1.0), me_uv * 2.0 - vec2<f32>(1.0)), 0.0))";
        self.body_with_normal_dot_view(uv, time, reference_angle, sample)
    }

    pub fn body_with_normal_dot_view(&self, uv: &str, time: &str, normal_dot_view: &str, sample: impl Fn(Slot, &str) -> String) -> String {
        let mut body = format!("    let me_uv = {uv} + vec2<f32>(0.0);\n");
        if self.uses_fresnel { writeln!(body, "    let me_normal_dot_view = {normal_dot_view};").unwrap(); }
        for step in &self.steps {
            match step {
                Step::Time { prefix, id } => writeln!(body, "{prefix}    let mg{id}_seconds = {time};").unwrap(),
                Step::Sample { prefix, id, slot } => {
                    let expression = sample(*slot, &format!("mg{id}_coords"));
                    writeln!(body, "{prefix}    let mg{id}_{} = {expression};", slot.name()).unwrap();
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

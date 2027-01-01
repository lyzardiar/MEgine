//! Typed surface graphs stored in the first line of the generated WGSL.
mod codegen;
pub mod custom_fn;
pub mod subgraph;

use super::{MAX_BYTES, Program, render_state::RenderState};
pub use super::render_state::{BlendMode, CullMode};
pub use codegen::{GraphOutput, GraphProgram};
pub(super) use codegen::Generated;
use codegen::Topology;
pub use custom_fn::{
    CustomFunctionSpec, CustomPort, MAX_CUSTOM_EXPR_BYTES, MAX_CUSTOM_INPUTS, MAX_CUSTOM_NAME_BYTES,
};
pub use subgraph::{
    MAX_EXPANDED_NODES, MAX_SUBGRAPH_DEPTH, MAX_SUBGRAPH_INPUTS, MemorySubGraphResolver,
    NoSubGraphResolver, ResolvedSubGraph, SUBGRAPH_SCHEMA_VERSION, SubGraphAsset, SubGraphRef,
    SubGraphResolver,
};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
use subgraph::ExpandCtx;

#[cfg(test)]
use codegen::UV;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod ext_tests;

pub const MAX_NODES: usize = 96;
const MARKER: &str = "// me-surface-graph";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    #[serde(default, skip_serializing_if = "RenderState::is_default")]
    pub render_state: RenderState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Port {
    Float,
    Vec2,
    Rgb,
}

impl Port {
    pub fn label(self) -> &'static str {
        match self { Self::Float => "Float", Self::Vec2 => "Vec2", Self::Rgb => "RGB" }
    }

    pub fn wgsl_type(self) -> &'static str {
        match self { Self::Float => "f32", Self::Vec2 => "vec2<f32>", Self::Rgb => "vec3<f32>" }
    }

    pub fn next(self) -> Self {
        match self { Self::Float => Self::Vec2, Self::Vec2 => Self::Rgb, Self::Rgb => Self::Float }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slot { Albedo, Normal, Orm, Emissive }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel { R, G, B }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    Custom(CustomFunctionSpec),
    SubGraph(SubGraphRef),
    SubGraphInput(u8),
    SubGraphOutput,
}

impl Kind {
    fn extended(&self) -> bool {
        matches!(self, Self::Sample(_) | Self::Channel(_) | Self::Time | Self::Sin | Self::Vec2 | Self::Pbr
            | Self::TilingAndOffset | Self::OneMinus | Self::Saturate | Self::Subtract | Self::ValueNoise | Self::Fresnel)
    }

    fn is_v3(&self) -> bool {
        matches!(self, Self::Custom(_) | Self::SubGraph(_) | Self::SubGraphInput(_) | Self::SubGraphOutput)
    }

    pub fn uses_v2_runtime(&self) -> bool {
        self.extended() || matches!(self, Self::Custom(_) | Self::SubGraph(_))
    }

    pub fn label(&self) -> &'static str {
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
            Self::Custom(_) => "Custom",
            Self::SubGraph(_) => "SubGraph",
            Self::SubGraphInput(_) => "Input",
            Self::SubGraphOutput => "Output",
        }
    }

    pub fn display_title(&self) -> String {
        match self {
            Self::Custom(spec) => spec.name.clone(),
            Self::SubGraph(r) => if r.name.is_empty() {
                r.path.rsplit('/').next().unwrap_or(&r.path).to_owned()
            } else {
                r.name.clone()
            },
            Self::SubGraphInput(i) => format!("Input {i}"),
            Self::SubGraphOutput => "Output".into(),
            _ => self.label().into(),
        }
    }

    pub fn input_specs(&self, subgraph_output: Option<Port>) -> Vec<(Cow<'_, str>, Port)> {
        let borrow = |slice: &'static [(&'static str, Port)]| -> Vec<(Cow<'_, str>, Port)> {
            slice.iter().map(|&(n, p)| (Cow::Borrowed(n), p)).collect()
        };
        match self {
            Self::Uv | Self::Time | Self::Float(_) | Self::Color(_) | Self::SubGraphInput(_) => Vec::new(),
            Self::U | Self::V | Self::Sample(_) => borrow(&[("UV", Port::Vec2)]),
            Self::Rgb => borrow(&[("R", Port::Float), ("G", Port::Float), ("B", Port::Float)]),
            Self::Add | Self::Multiply | Self::Subtract => borrow(&[("A", Port::Float), ("B", Port::Float)]),
            Self::AddRgb | Self::MultiplyRgb => borrow(&[("A", Port::Rgb), ("B", Port::Rgb)]),
            Self::Scale => borrow(&[("RGB", Port::Rgb), ("Factor", Port::Float)]),
            Self::Mix => borrow(&[("A", Port::Rgb), ("B", Port::Rgb), ("Factor", Port::Float)]),
            Self::Tint | Self::Channel(_) => borrow(&[("RGB", Port::Rgb)]),
            Self::Sin => borrow(&[("Radians", Port::Float)]),
            Self::Vec2 => borrow(&[("U", Port::Float), ("V", Port::Float)]),
            Self::TilingAndOffset => borrow(&[("UV", Port::Vec2), ("Tiling", Port::Vec2), ("Offset", Port::Vec2)]),
            Self::ValueNoise => borrow(&[("UV", Port::Vec2), ("Scale", Port::Float)]),
            Self::Fresnel => borrow(&[("Power", Port::Float)]),
            Self::OneMinus | Self::Saturate => borrow(&[("Value", Port::Float)]),
            Self::Pbr => borrow(&[
                ("Base Color", Port::Rgb), ("Metallic", Port::Float), ("Roughness", Port::Float),
                ("Normal", Port::Rgb), ("Emission", Port::Rgb), ("Occlusion", Port::Float),
                ("Clearcoat", Port::Float), ("Clearcoat Roughness", Port::Float),
                ("Anisotropy", Port::Float), ("Subsurface", Port::Float),
            ]),
            Self::Custom(spec) => spec.inputs.iter().map(|p| (Cow::Borrowed(p.name.as_str()), p.port)).collect(),
            Self::SubGraph(r) => r.inputs.iter().map(|p| (Cow::Borrowed(p.name.as_str()), p.port)).collect(),
            Self::SubGraphOutput => subgraph_output.into_iter().map(|p| (Cow::Borrowed("Output"), p)).collect(),
        }
    }

    pub fn inputs(&self) -> Vec<(Cow<'_, str>, Port)> {
        self.input_specs(None)
    }

    pub fn output_port(&self, subgraph_inputs: &[CustomPort]) -> Option<Port> {
        match self {
            Self::Uv | Self::Vec2 | Self::TilingAndOffset => Some(Port::Vec2),
            Self::U | Self::V | Self::Float(_) | Self::Add | Self::Multiply | Self::Time | Self::Sin | Self::Channel(_)
                | Self::OneMinus | Self::Saturate | Self::Subtract | Self::ValueNoise | Self::Fresnel => Some(Port::Float),
            Self::Color(_) | Self::Rgb | Self::AddRgb | Self::MultiplyRgb | Self::Scale | Self::Sample(_) | Self::Mix => Some(Port::Rgb),
            Self::Custom(spec) => Some(spec.output),
            Self::SubGraph(r) => Some(r.output),
            Self::SubGraphInput(i) => subgraph_inputs.get(usize::from(*i)).map(|p| p.port),
            Self::Tint | Self::Pbr | Self::SubGraphOutput => None,
        }
    }

    pub fn output(&self) -> Option<Port> {
        self.output_port(&[])
    }

    pub fn required(&self, input: usize) -> bool {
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
    pub fn version(&self) -> &'static str {
        if self.nodes.iter().any(|node| node.kind.is_v3()) { "v3" }
        else if self.nodes.iter().any(|node| node.kind.extended()) { "v2" }
        else { "v1" }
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

pub fn collect_subgraph_refs(graph: &Graph) -> Vec<(Option<AssetGuid>, String)> {
    graph.nodes.iter().filter_map(|node| match &node.kind {
        Kind::SubGraph(r) => Some((r.guid, r.path.clone())),
        _ => None,
    }).collect()
}

pub struct CompiledGraph {
    pub source: String,
    pub program: Program,
    pub dependencies: Vec<ResolvedSubGraph>,
}

/// Compile only reachable nodes and preserve the full draft in the source header.
pub fn compile_graph(graph: &Graph) -> Result<CompiledGraph, String> {
    compile_graph_with(graph, None)
}

pub fn compile_graph_with(graph: &Graph, resolver: Option<&dyn SubGraphResolver>) -> Result<CompiledGraph, String> {
    compile_graph_with_stack(graph, resolver, &[])
}

/// Validate and compile a standalone preview of `asset`, seeding cycle detection with `self_path`.
pub fn compile_subgraph_preview_with(
    asset: &SubGraphAsset,
    self_path: Option<&str>,
    resolver: Option<&dyn SubGraphResolver>,
) -> Result<CompiledGraph, String> {
    asset.validate()?;
    let preview = asset.build_preview_graph()?;
    let self_stack: Vec<String> = self_path
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| path.replace('\\', "/"))
        .into_iter()
        .collect();
    compile_graph_with_stack(&preview, resolver, &self_stack)
}

fn compile_graph_with_stack(
    graph: &Graph,
    resolver: Option<&dyn SubGraphResolver>,
    initial_stack: &[String],
) -> Result<CompiledGraph, String> {
    graph.render_state.validate()?;
    let topology = Topology::new(graph)?;
    let version = graph.version();
    let (mut generated, root_hashes, dependencies) = if topology.has_reachable_subgraph() {
        let res = resolver.ok_or("Surface graph uses SubGraph nodes; compile with a SubGraph resolver.")?;
        let mut ctx = ExpandCtx::new(res);
        ctx.active_stack.extend(initial_stack.iter().cloned());
        let generated = topology.generate(Some(&mut ctx))?;
        (generated, ctx.root_hashes, ctx.deps.into_values().collect())
    } else {
        (topology.generate(None)?, BTreeMap::new(), Vec::new())
    };
    let render_state = graph.render_state.normalized();
    generated.render_state = render_state;
    let nodes = topology.nodes().values().map(|node| {
        let mut cloned = node.clone();
        if let Kind::SubGraph(r) = &mut cloned.kind && let Some(hash) = root_hashes.get(&cloned.id) {
            r.hash = hash.clone();
        }
        cloned
    }).collect();
    let canonical = Graph {
        nodes,
        links: topology.inputs().iter().map(|(&(to, input), &from)| Link { from, to, input }).collect(),
        render_state,
    };
    let json = serde_json::to_string(&canonical).map_err(|error| error.to_string())?;
    let source = format!("{MARKER} {version} {json}\n{}", generated.body);
    let program = Program::from_parts(&source, Some(generated))?;
    Ok(CompiledGraph { source, program, dependencies })
}

/// Read the graph header and verify it against the generated shader body.
pub fn read_graph(source: &str) -> Result<Option<Graph>, String> {
    read_graph_with(source, None)
}

/// Read the graph header and verify it against the generated shader body, resolving SubGraphs when provided.
pub fn read_graph_with(source: &str, resolver: Option<&dyn SubGraphResolver>) -> Result<Option<Graph>, String> {
    let Some((graph, generated, _)) = decode_with(source, resolver)? else { return Ok(None); };
    super::program::validate_fragment(source)?;
    if let Some(built) = generated && built.rebuilt {
        super::program::validate_fragment(&built.body)?;
    }
    Ok(Some(graph))
}

pub(super) fn decode(source: &str) -> Result<Option<(Graph, Option<Generated>, Vec<ResolvedSubGraph>)>, String> {
    decode_with(source, None)
}

pub(super) fn decode_with(
    source: &str,
    resolver: Option<&dyn SubGraphResolver>,
) -> Result<Option<(Graph, Option<Generated>, Vec<ResolvedSubGraph>)>, String> {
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
    if !matches!(version, "v1" | "v2" | "v3") {
        return Err(format!("Unsupported surface graph version: {version:?}."));
    }
    let graph: Graph = serde_json::from_str(json).map_err(|error| format!("Invalid surface graph JSON: {error}"))?;
    if version != graph.version() { return Err("Surface graph version does not match its node types.".into()); }
    graph.render_state.validate()?;
    let topology = Topology::new(&graph)?;
    let body = text.split_once('\n').map_or("", |(_, body)| body).replace("\r\n", "\n");
    if topology.has_reachable_subgraph() {
        let Some(res) = resolver else { return Ok(Some((graph, None, Vec::new()))); };
        super::program::validate_fragment(source)?;
        let mut ctx = ExpandCtx::new(res);
        let mut generated = topology.generate(Some(&mut ctx))?;
        generated.render_state = graph.render_state.normalized();
        let all_hashes_saved = ctx.root_hashes.keys().all(|id| {
            matches!(&topology.nodes()[id].kind, Kind::SubGraph(r) if !r.hash.is_empty())
        });
        let all_hashes_match = ctx.root_hashes.iter().all(|(id, live)| {
            matches!(&topology.nodes()[id].kind, Kind::SubGraph(r) if r.hash == *live)
        });
        if !all_hashes_saved || all_hashes_match {
            if body != generated.body {
                return Err("Surface graph WGSL differs from the generated source.".into());
            }
        } else {
            generated.rebuilt = true;
        }
        return Ok(Some((graph, Some(generated), ctx.deps.into_values().collect())));
    }
    let mut generated = topology.generate(None)?;
    generated.render_state = graph.render_state.normalized();
    if body != generated.body && !(version == "v2" && topology.matches_tagged_fragment(&body)?) {
        return Err("Surface graph WGSL differs from the generated source.".into());
    }
    Ok(Some((graph, Some(generated), Vec::new())))
}

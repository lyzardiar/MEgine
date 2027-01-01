//! Typed surface graphs stored in the first line of the generated WGSL.
pub mod catalog;
mod codegen;
pub mod custom_fn;
mod emit_v4;
mod fold;
mod nodes;
mod program_plan;
pub mod subgraph;

pub use super::properties::{
    CompileStats, GraphDiagnostic, GraphGroup, GraphKeyword, GraphProperty, GraphPropertyKind,
    PropertyId, PropertyLayout, PropertySlot, StickyNote,
};
pub use super::render_state::{BlendMode, CullMode, DepthCompare, RenderState};
use super::{MAX_BYTES, Program};
pub use catalog::{NodeCatalogEntry, node_catalog, search_catalog};
pub(super) use codegen::Generated;
use codegen::Topology;
pub use codegen::{GraphContext, GraphOutput, GraphProgram};
pub use custom_fn::{
    CustomFunctionSpec, CustomPort, MAX_CUSTOM_EXPR_BYTES, MAX_CUSTOM_INPUTS, MAX_CUSTOM_NAME_BYTES,
};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub use subgraph::{
    MAX_EXPANDED_NODES, MAX_SUBGRAPH_DEPTH, MAX_SUBGRAPH_INPUTS, MemorySubGraphResolver,
    NoSubGraphResolver, ResolvedSubGraph, SUBGRAPH_SCHEMA_VERSION, SubGraphAsset, SubGraphRef,
    SubGraphResolver,
};
use subgraph::ExpandCtx;

#[cfg(test)]
use codegen::UV;
#[cfg(test)]
mod ext_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod v4_tests;

pub const MAX_NODES: usize = 512;
const MARKER: &str = "// me-surface-graph";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    #[serde(default, skip_serializing_if = "RenderState::is_default")]
    pub render_state: RenderState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<GraphProperty>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<GraphKeyword>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<GraphGroup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<StickyNote>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Port {
    Float,
    Vec2,
    Rgb,
    Vec4,
    Bool,
}

impl Port {
    pub fn label(self) -> &'static str {
        match self {
            Self::Float => "Float",
            Self::Vec2 => "Vec2",
            Self::Rgb => "RGB",
            Self::Vec4 => "Vec4",
            Self::Bool => "Bool",
        }
    }

    pub fn wgsl_type(self) -> &'static str {
        match self {
            Self::Float => "f32",
            Self::Vec2 => "vec2<f32>",
            Self::Rgb => "vec3<f32>",
            Self::Vec4 => "vec4<f32>",
            Self::Bool => "bool",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Float => Self::Vec2,
            Self::Vec2 => Self::Rgb,
            Self::Rgb => Self::Vec4,
            Self::Vec4 => Self::Bool,
            Self::Bool => Self::Float,
        }
    }

    pub fn is_v4(self) -> bool {
        matches!(self, Self::Vec4 | Self::Bool)
    }

    pub fn can_coerce(from: Self, to: Self) -> bool {
        if from == to {
            return true;
        }
        matches!(
            (from, to),
            (Self::Bool, Self::Float)
                | (Self::Float, Self::Bool)
                | (Self::Float, Self::Vec2 | Self::Rgb | Self::Vec4)
                | (Self::Vec2, Self::Float | Self::Rgb | Self::Vec4)
                | (Self::Rgb, Self::Float | Self::Vec2 | Self::Vec4)
                | (Self::Vec4, Self::Float | Self::Vec2 | Self::Rgb)
        )
    }

    pub fn coerce_wgsl(from: Self, to: Self, expr: &str) -> Option<String> {
        if from == to {
            return Some(expr.to_owned());
        }
        match (from, to) {
            (Self::Bool, Self::Float) => Some(format!("select(0.0f, 1.0f, {expr})")),
            (Self::Float, Self::Bool) => Some(format!("(({expr}) > 0.5f)")),
            (Self::Float, Self::Vec2) => Some(format!("vec2<f32>({expr})")),
            (Self::Float, Self::Rgb) => Some(format!("vec3<f32>({expr})")),
            (Self::Float, Self::Vec4) => Some(format!("vec4<f32>({expr})")),
            (Self::Vec2, Self::Float) => Some(format!("({expr}).x")),
            (Self::Vec2, Self::Rgb) => Some(format!("vec3<f32>({expr}, 0.0f)")),
            (Self::Vec2, Self::Vec4) => Some(format!("vec4<f32>({expr}, 0.0f, 1.0f)")),
            (Self::Rgb, Self::Float) => Some(format!("({expr}).x")),
            (Self::Rgb, Self::Vec2) => Some(format!("({expr}).xy")),
            (Self::Rgb, Self::Vec4) => Some(format!("vec4<f32>({expr}, 1.0f)")),
            (Self::Vec4, Self::Float) => Some(format!("({expr}).x")),
            (Self::Vec4, Self::Vec2) => Some(format!("({expr}).xy")),
            (Self::Vec4, Self::Rgb) => Some(format!("({expr}).xyz")),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slot { Albedo, Normal, Orm, Emissive }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel { R, G, B, A }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorBlendMode {
    Overlay,
    Screen,
    SoftLight,
    HardLight,
    Darken,
    Lighten,
    Difference,
    ColorBurn,
    ColorDodge,
}

impl ColorBlendMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Overlay => "Overlay",
            Self::Screen => "Screen",
            Self::SoftLight => "Soft Light",
            Self::HardLight => "Hard Light",
            Self::Darken => "Darken",
            Self::Lighten => "Lighten",
            Self::Difference => "Difference",
            Self::ColorBurn => "Color Burn",
            Self::ColorDodge => "Color Dodge",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompareOp {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl CompareOp {
    pub fn label(self) -> &'static str {
        match self {
            Self::Equal => "Equal",
            Self::NotEqual => "Not Equal",
            Self::Less => "Less",
            Self::LessEqual => "Less Equal",
            Self::Greater => "Greater",
            Self::GreaterEqual => "Greater Equal",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Kind {
    // v1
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
    // v2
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
    // v3
    Custom(CustomFunctionSpec),
    SubGraph(SubGraphRef),
    SubGraphInput(u8),
    SubGraphOutput,
    // v4 Blackboard / Constants
    Property(String),
    KeywordBranch(String),
    Vec3Const([f32; 3]),
    Vec4Const([f32; 4]),
    BoolConst(bool),
    // v4 Geometry / Scene Inputs
    WorldPos,
    WorldNormal,
    ViewDir,
    CameraPos,
    ScreenPos,
    Facing,
    SinTime,
    CosTime,
    // v4 Basic / Advanced Math
    Divide,
    Power,
    Sqrt,
    Abs,
    Negate,
    Sign,
    Floor,
    Ceil,
    Round,
    Fract,
    Modulo,
    Min,
    Max,
    Clamp,
    Lerp,
    InverseLerp,
    Smoothstep,
    Step,
    Remap,
    Posterize,
    Exp,
    Log2,
    Cos,
    Tan,
    Atan2,
    // v4 Vector & Derivatives
    Vec3,
    Vec4,
    Dot,
    Cross,
    Normalize,
    Length,
    Distance,
    Reflect,
    Ddx,
    Ddy,
    Reroute(Port),
    // v4 UV & Procedural
    RotateUv,
    PolarCoordinates,
    RadialShear,
    Twirl,
    Flipbook,
    Spherize,
    ParallaxOffset,
    TriplanarSample(Slot),
    GradientNoise,
    Voronoi,
    FbmNoise,
    Checkerboard,
    Brick,
    CircleSdf,
    RoundedRectSdf,
    // v4 Color & Blend
    HsvToRgb,
    RgbToHsv,
    HueShift,
    Saturation,
    Contrast,
    Luminance,
    BlendColor(ColorBlendMode),
    // v4 Normal Tools
    NormalStrength,
    NormalBlend,
    NormalFromHeight,
    // v4 Logic & Master
    Branch,
    Compare(CompareOp),
    Unlit,
}

impl Default for Graph {
    fn default() -> Self {
        Self {
            nodes: vec![
                Node { id: 1, at: [40.0, 72.0], kind: Kind::Color([0.20, 0.55, 0.90]) },
                Node { id: 2, at: [300.0, 72.0], kind: Kind::Tint },
            ],
            links: vec![Link { from: 1, to: 2, input: 0 }],
            render_state: RenderState::default(),
            properties: Vec::new(),
            keywords: Vec::new(),
            groups: Vec::new(),
            notes: Vec::new(),
        }
    }
}

impl Graph {
    pub fn has_v4_features(&self) -> bool {
        !self.properties.is_empty()
            || !self.keywords.is_empty()
            || !self.groups.is_empty()
            || !self.notes.is_empty()
            || self.render_state.has_v4_fields()
            || self.nodes.iter().any(|n| n.kind.is_v4())
            || self.links.iter().any(|l| l.input >= 10)
    }

    pub fn version(&self) -> &'static str {
        if self.has_v4_features() { "v4" }
        else if self.nodes.iter().any(|node| node.kind.is_v3()) { "v3" }
        else if self.nodes.iter().any(|node| node.kind.extended()) { "v2" }
        else { "v1" }
    }

    /// Replace one input link after validating the entire draft.
    pub fn connect(&mut self, link: Link) -> Result<bool, String> {
        let mut candidate = self.clone();
        candidate.links.retain(|edge| edge.to != link.to || edge.input != link.input);
        candidate.links.push(link);
        Topology::new(&candidate).map_err(|d| d.message)?;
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
    compile_graph_with_stack(graph, resolver, &[]).map_err(|d| d.message)
}

/// Compile a graph and return structured diagnostics carrying `node_id` and `port` on failure.
pub fn compile_graph_detailed(
    graph: &Graph,
    resolver: Option<&dyn SubGraphResolver>,
) -> Result<CompiledGraph, GraphDiagnostic> {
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
    compile_graph_with_stack(&preview, resolver, &self_stack).map_err(|d| d.message)
}

fn compile_graph_with_stack(
    graph: &Graph,
    resolver: Option<&dyn SubGraphResolver>,
    initial_stack: &[String],
) -> Result<CompiledGraph, GraphDiagnostic> {
    let start = std::time::Instant::now();
    graph.render_state.validate().map_err(GraphDiagnostic::plain)?;
    let layout = PropertyLayout::build(&graph.properties).map_err(GraphDiagnostic::plain)?;
    let topology = Topology::new(graph)?;
    let version = graph.version();
    let (mut generated, root_hashes, dependencies) = if topology.has_reachable_subgraph() {
        let res = resolver.ok_or_else(|| GraphDiagnostic::plain("Surface graph uses SubGraph nodes; compile with a SubGraph resolver."))?;
        let mut ctx = ExpandCtx::new(res);
        ctx.active_stack.extend(initial_stack.iter().cloned());
        let generated = topology.generate(Some(&mut ctx), &layout, &graph.keywords, &graph.render_state)?;
        (generated, ctx.root_hashes, ctx.deps.into_values().collect())
    } else {
        (topology.generate(None, &layout, &graph.keywords, &graph.render_state)?, BTreeMap::new(), Vec::new())
    };
    let render_state = graph.render_state.normalized();
    generated.render_state = render_state.clone();
    if let Some(plan) = generated.plan.as_mut() {
        plan.stats.compile_us = start.elapsed().as_micros() as u64;
    }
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
        properties: graph.properties.clone(),
        keywords: graph.keywords.clone(),
        groups: graph.groups.clone(),
        notes: graph.notes.clone(),
    };
    let json = serde_json::to_string(&canonical).map_err(|e| GraphDiagnostic::plain(e.to_string()))?;
    let source = format!("{MARKER} {version} {json}\n{}", generated.body);
    let program = Program::from_parts(&source, Some(generated)).map_err(GraphDiagnostic::plain)?;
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
        return Err("Shader source exceeds 256 KiB.".into());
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
    if !matches!(version, "v1" | "v2" | "v3" | "v4") {
        return Err(format!("Unsupported surface graph version: {version:?}."));
    }
    let graph: Graph = serde_json::from_str(json).map_err(|error| format!("Invalid surface graph JSON: {error}"))?;
    if version != graph.version() { return Err("Surface graph version does not match its node types.".into()); }
    graph.render_state.validate()?;
    let layout = PropertyLayout::build(&graph.properties)?;
    let topology = Topology::new(&graph).map_err(|d| d.message)?;
    let body = text.split_once('\n').map_or("", |(_, body)| body).replace("\r\n", "\n");
    if topology.has_reachable_subgraph() {
        let Some(res) = resolver else { return Ok(Some((graph, None, Vec::new()))); };
        super::program::validate_fragment(source)?;
        let mut ctx = ExpandCtx::new(res);
        let mut generated = topology.generate(Some(&mut ctx), &layout, &graph.keywords, &graph.render_state).map_err(|d| d.message)?;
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
    let mut generated = topology.generate(None, &layout, &graph.keywords, &graph.render_state).map_err(|d| d.message)?;
    generated.render_state = graph.render_state.normalized();
    if body != generated.body && !(version == "v2" && topology.matches_tagged_fragment(&body, &layout, &graph.keywords, &graph.render_state)?) {
        return Err("Surface graph WGSL differs from the generated source.".into());
    }
    Ok(Some((graph, Some(generated), Vec::new())))
}

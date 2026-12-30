//! Typed surface graphs stored in the first line of the generated WGSL.
use super::{MAX_BYTES, Program};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[cfg(test)]
mod tests;

pub const MAX_NODES: usize = 96;
const MARKER: &str = "// me-surface-graph";
const VERSION: &str = "v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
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
}

impl Kind {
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
        }
    }

    pub fn inputs(self) -> &'static [(&'static str, Port)] {
        match self {
            Self::Uv | Self::Float(_) | Self::Color(_) => &[],
            Self::U | Self::V => &[("UV", Port::Vec2)],
            Self::Rgb => &[("R", Port::Float), ("G", Port::Float), ("B", Port::Float)],
            Self::Add | Self::Multiply => &[("A", Port::Float), ("B", Port::Float)],
            Self::AddRgb | Self::MultiplyRgb => &[("A", Port::Rgb), ("B", Port::Rgb)],
            Self::Scale => &[("RGB", Port::Rgb), ("Factor", Port::Float)],
            Self::Mix => &[("A", Port::Rgb), ("B", Port::Rgb), ("Factor", Port::Float)],
            Self::Tint => &[("RGB", Port::Rgb)],
        }
    }

    pub fn output(self) -> Option<Port> {
        match self {
            Self::Uv => Some(Port::Vec2),
            Self::U | Self::V | Self::Float(_) | Self::Add | Self::Multiply => Some(Port::Float),
            Self::Color(_) | Self::Rgb | Self::AddRgb | Self::MultiplyRgb | Self::Scale | Self::Mix => Some(Port::Rgb),
            Self::Tint => None,
        }
    }
}

impl Default for Graph {
    fn default() -> Self {
        Self {
            nodes: vec![Node { id: 1, at: [40.0, 72.0], kind: Kind::Color([0.20, 0.55, 0.90]) }, Node { id: 2, at: [300.0, 72.0], kind: Kind::Tint }],
            links: vec![Link { from: 1, to: 2, input: 0 }],
        }
    }
}

impl Graph {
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

/// Compile the Tint subgraph and preserve the full graph in the source header.
pub fn compile_graph(graph: &Graph) -> Result<CompiledGraph, String> {
    let topology = Topology::new(graph)?;
    let body = topology.body()?;
    let canonical = Graph {
        nodes: topology.nodes.values().copied().collect(),
        links: topology.inputs.iter().map(|(&(to, input), &from)| Link { from, to, input }).collect(),
    };
    let json = serde_json::to_string(&canonical).map_err(|error| error.to_string())?;
    let source = format!("{MARKER} {VERSION} {json}\n{body}");
    let program = Program::compile(&source)?;
    Ok(CompiledGraph { source, program })
}

/// Read the graph header and verify it against the generated shader body.
pub fn read_graph(source: &str) -> Result<Option<Graph>, String> {
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut markers = text.lines().enumerate().filter(|(_, line)| {
        line.trim_start().strip_prefix(MARKER).is_some_and(|suffix| suffix.is_empty() || suffix.starts_with(char::is_whitespace))
    });
    let Some((line, header)) = markers.next() else { return Ok(None); };
    if source.len() > MAX_BYTES {
        return Err("Shader source exceeds 16 KiB.".into());
    }
    if line != 0 || markers.next().is_some() {
        return Err("Expected one surface graph marker on the first line.".into());
    }
    let record = header.strip_prefix(MARKER).and_then(|suffix| suffix.strip_prefix(' '))
        .ok_or("Expected a surface graph version and JSON on the first line.")?;
    let (version, json) = record.split_once(' ').unwrap_or((record, ""));
    if version != VERSION {
        return Err(format!("Unsupported surface graph version: {version:?}."));
    }
    let graph = serde_json::from_str(json).map_err(|error| format!("Invalid surface graph JSON: {error}"))?;
    let generated = Topology::new(&graph)?.body()?;
    let body = text.split_once('\n').map_or("", |(_, body)| body);
    if body.replace("\r\n", "\n") != generated {
        return Err("Surface graph WGSL differs from the generated source.".into());
    }
    Program::compile(text)?;
    Ok(Some(graph))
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
        let mut tint = None;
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
            if node.kind == Kind::Tint && tint.replace(node.id).is_some() {
                return Err("Expected exactly one Tint node.".into());
            }
        }
        let tint = tint.ok_or("Expected exactly one Tint node.")?;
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
        topology.visit(tint, &mut active, &mut finished, &mut order)?;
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

    fn body(&self) -> Result<String, String> {
        let mut body = String::from("@fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32> {\n");
        for &id in &self.reachable {
            let kind = self.nodes[&id].kind;
            let mut inputs = [0; 3];
            for (index, &(name, _)) in kind.inputs().iter().enumerate() {
                inputs[index] = *self.inputs.get(&(id, index as u8)).ok_or_else(|| format!("Connect {name} on {} node {id}.", kind.label()))?;
            }
            let [a, b, c] = inputs;
            let expression = match kind {
                Kind::Uv => "uv".into(),
                Kind::U => format!("n{a}.x"),
                Kind::V => format!("n{a}.y"),
                Kind::Float(value) => format!("{value:e}f"),
                Kind::Color([r, g, b]) => format!("vec3<f32>({r:e}f, {g:e}f, {b:e}f)"),
                Kind::Rgb => format!("vec3<f32>(n{a}, n{b}, n{c})"),
                Kind::Add | Kind::AddRgb => format!("n{a} + n{b}"),
                Kind::Multiply | Kind::MultiplyRgb | Kind::Scale => format!("n{a} * n{b}"),
                Kind::Mix => format!("mix(n{a}, n{b}, vec3<f32>(n{c}))"),
                Kind::Tint => {
                    writeln!(body, "    return vec4<f32>(n{a}, 1.0);").unwrap();
                    break;
                }
            };
            writeln!(body, "    let n{id} = {expression};").unwrap();
        }
        body.push_str("}\n");
        Ok(body)
    }
}

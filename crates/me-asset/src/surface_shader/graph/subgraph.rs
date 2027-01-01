//! Reusable surface subgraph assets (`.mgraph.ron`), recursive expansion and digesting.
use super::{CustomPort, Graph, Kind, Link, Node, Port, RenderState, Topology};
use crate::surface_shader::{MAX_BYTES, validate_subgraph_reference};
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SUBGRAPH_SCHEMA_VERSION: u32 = 1;
pub const MAX_SUBGRAPH_INPUTS: usize = 6;
pub const MAX_SUBGRAPH_DEPTH: usize = 8;
pub const MAX_EXPANDED_NODES: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubGraphRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guid: Option<AssetGuid>,
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub inputs: Vec<CustomPort>,
    pub output: Port,
    /// 16-hex-char blake3 digest of the resolved subgraph (and its transitive subgraphs) at save time.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubGraphAsset {
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub inputs: Vec<CustomPort>,
    pub output: Port,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}

impl Default for SubGraphAsset {
    fn default() -> Self {
        Self {
            schema_version: SUBGRAPH_SCHEMA_VERSION,
            name: "New SubGraph".into(),
            inputs: vec![
                CustomPort { name: "Base".into(), port: Port::Rgb },
                CustomPort { name: "Factor".into(), port: Port::Float },
            ],
            output: Port::Rgb,
            nodes: vec![
                Node { id: 1, at: [40.0, 40.0], kind: Kind::SubGraphInput(0) },
                Node { id: 2, at: [40.0, 140.0], kind: Kind::SubGraphInput(1) },
                Node { id: 3, at: [240.0, 80.0], kind: Kind::Scale },
                Node { id: 4, at: [440.0, 80.0], kind: Kind::SubGraphOutput },
            ],
            links: vec![
                Link { from: 1, to: 3, input: 0 },
                Link { from: 2, to: 3, input: 1 },
                Link { from: 3, to: 4, input: 0 },
            ],
        }
    }
}

impl SubGraphAsset {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SUBGRAPH_SCHEMA_VERSION {
            return Err(format!("Unsupported SubGraph schema_version {} (expected {SUBGRAPH_SCHEMA_VERSION}).", self.schema_version));
        }
        let name = self.name.trim();
        if name.is_empty() || name.len() > 64 || name.chars().any(char::is_control) {
            return Err("SubGraph name must be non-empty, <= 64 bytes, and free of control characters.".into());
        }
        if self.inputs.len() > MAX_SUBGRAPH_INPUTS {
            return Err(format!("SubGraph permits at most {MAX_SUBGRAPH_INPUTS} inputs."));
        }
        for (idx, port) in self.inputs.iter().enumerate() {
            let pname = port.name.trim();
            if pname.is_empty() || pname.len() > 32 || pname.chars().any(char::is_control) {
                return Err(format!("SubGraph input {idx} has an invalid port name."));
            }
        }
        Topology::new_for_subgraph(self)?;
        Ok(())
    }

    pub fn to_ron(&self) -> Result<String, String> {
        self.validate()?;
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())
    }

    pub fn from_ron(source: &str) -> Result<Self, String> {
        let text = source.strip_prefix('\u{feff}').unwrap_or(source);
        if text.len() > MAX_BYTES {
            return Err("SubGraph source exceeds 256 KiB.".into());
        }
        let asset: Self = ron::from_str(text).map_err(|e| format!("Invalid SubGraph RON: {e}"))?;
        asset.validate()?;
        Ok(asset)
    }

    pub fn reference(&self, guid: Option<AssetGuid>, path: impl Into<String>, hash: String) -> SubGraphRef {
        SubGraphRef {
            guid,
            path: path.into(),
            name: self.name.clone(),
            inputs: self.inputs.clone(),
            output: self.output,
            hash,
        }
    }

    pub fn to_graph(&self) -> Graph {
        Graph {
            nodes: self.nodes.clone(),
            links: self.links.clone(),
            render_state: RenderState::default(),
            properties: Vec::new(),
            keywords: Vec::new(),
            groups: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn apply_graph(&mut self, graph: &Graph) {
        self.nodes = graph.nodes.clone();
        self.links = graph.links.clone();
    }

    /// Replace one input link after validating the entire subgraph draft.
    pub fn connect(&mut self, link: Link) -> Result<bool, String> {
        let mut candidate = self.clone();
        candidate.links.retain(|edge| edge.to != link.to || edge.input != link.input);
        candidate.links.push(link);
        Topology::new_for_subgraph(&candidate)?;
        if candidate.links.len() == self.links.len() && self.links.contains(&link) {
            return Ok(false);
        }
        self.links = candidate.links;
        Ok(true)
    }

    pub fn collect_subgraph_refs(&self) -> Vec<(Option<AssetGuid>, String)> {
        self.nodes.iter().filter_map(|node| match &node.kind {
            Kind::SubGraph(r) => Some((r.guid, r.path.clone())),
            _ => None,
        }).collect()
    }

    pub(super) fn build_preview_graph(&self) -> Result<Graph, String> {
        let topology = Topology::new_for_subgraph(self)?;
        let reachable: BTreeSet<u32> = topology.reachable().iter().copied().collect();
        let nodes = self.nodes.iter().filter(|n| reachable.contains(&n.id)).cloned().collect();
        let links = self.links.iter()
            .filter(|l| reachable.contains(&l.from) && reachable.contains(&l.to))
            .copied()
            .collect();
        let graph = wrap_preview_nodes(&self.inputs, self.output, nodes, links)?;
        if graph.nodes.len() > super::MAX_NODES {
            return Err(format!(
                "SubGraph preview requires {} nodes (including output wrapper), exceeding maximum of {}.",
                graph.nodes.len(), super::MAX_NODES
            ));
        }
        Ok(graph)
    }

    /// Wrap this subgraph into a standalone previewable `Graph` with Tint output.
    ///
    /// When the subgraph topology is valid, unreachable draft nodes are pruned first so
    /// output wrapper nodes do not unnecessarily overflow `MAX_NODES`.
    pub fn preview_graph(&self) -> Graph {
        if let Ok(topology) = Topology::new_for_subgraph(self) {
            let reachable: BTreeSet<u32> = topology.reachable().iter().copied().collect();
            let nodes = self.nodes.iter().filter(|n| reachable.contains(&n.id)).cloned().collect();
            let links = self.links.iter()
                .filter(|l| reachable.contains(&l.from) && reachable.contains(&l.to))
                .copied()
                .collect();
            if let Ok(graph) = wrap_preview_nodes(&self.inputs, self.output, nodes, links) {
                return graph;
            }
        }
        wrap_preview_nodes(&self.inputs, self.output, self.nodes.clone(), self.links.clone())
            .unwrap_or_else(|_| Graph {
                nodes: self.nodes.clone(),
                links: self.links.clone(),
                render_state: RenderState::default(),
                properties: Vec::new(),
                keywords: Vec::new(),
                groups: Vec::new(),
                notes: Vec::new(),
            })
    }
}

fn alloc_id(used: &mut BTreeSet<u32>) -> Result<u32, String> {
    let next = match used.last().copied() {
        None => 1,
        Some(max) => max.checked_add(1).or_else(|| (1..=u32::MAX).find(|id| !used.contains(id)))
            .ok_or("Surface subgraph exhausted available node IDs.")?,
    };
    used.insert(next);
    Ok(next)
}

fn wrap_preview_nodes(
    inputs: &[CustomPort],
    output: Port,
    mut nodes: Vec<Node>,
    mut links: Vec<Link>,
) -> Result<Graph, String> {
    let mut used: BTreeSet<u32> = nodes.iter().map(|n| n.id).collect();
    let mut output_node_id = None;

    for node in &mut nodes {
        match node.kind {
            Kind::SubGraphInput(idx) => {
                let port = inputs.get(usize::from(idx)).map_or(Port::Float, |p| p.port);
                node.kind = match port {
                    Port::Float => Kind::Float(0.5),
                    Port::Vec2 => Kind::Uv,
                    Port::Rgb => Kind::Color([0.2, 0.55, 0.9]),
                    Port::Vec4 => Kind::Vec4Const([0.2, 0.55, 0.9, 1.0]),
                    Port::Bool => Kind::BoolConst(true),
                };
            }
            Kind::SubGraphOutput => {
                node.kind = Kind::Tint;
                output_node_id = Some(node.id);
            }
            _ => {}
        }
    }
    if let Some(out_id) = output_node_id
        && matches!(output, Port::Float | Port::Vec2 | Port::Bool)
        && let Some(pos) = links.iter().position(|l| l.to == out_id && l.input == 0)
    {
        let from = links.remove(pos).from;
        let at = nodes.iter().find(|n| n.id == out_id).map_or([0.0, 0.0], |n| n.at);
        match output {
            Port::Float | Port::Bool => {
                let rgb = alloc_id(&mut used)?;
                nodes.push(Node { id: rgb, at, kind: Kind::Rgb });
                links.extend([
                    Link { from, to: rgb, input: 0 },
                    Link { from, to: rgb, input: 1 },
                    Link { from, to: rgb, input: 2 },
                    Link { from: rgb, to: out_id, input: 0 },
                ]);
            }
            Port::Vec2 => {
                let u = alloc_id(&mut used)?;
                let v = alloc_id(&mut used)?;
                let b = alloc_id(&mut used)?;
                let rgb = alloc_id(&mut used)?;
                nodes.extend([
                    Node { id: u, at, kind: Kind::U },
                    Node { id: v, at, kind: Kind::V },
                    Node { id: b, at, kind: Kind::Float(0.5) },
                    Node { id: rgb, at, kind: Kind::Rgb },
                ]);
                links.extend([
                    Link { from, to: u, input: 0 },
                    Link { from, to: v, input: 0 },
                    Link { from: u, to: rgb, input: 0 },
                    Link { from: v, to: rgb, input: 1 },
                    Link { from: b, to: rgb, input: 2 },
                    Link { from: rgb, to: out_id, input: 0 },
                ]);
            }
            Port::Rgb | Port::Vec4 => unreachable!(),
        }
    }
    Ok(Graph {
        nodes,
        links,
        render_state: RenderState::default(),
        properties: Vec::new(),
        keywords: Vec::new(),
        groups: Vec::new(),
        notes: Vec::new(),
    })
}

#[derive(Clone, Debug)]
pub struct ResolvedSubGraph {
    pub path: String,
    pub guid: Option<AssetGuid>,
    pub asset: SubGraphAsset,
    pub bytes: Vec<u8>,
    pub meta: Option<Vec<u8>>,
}

pub trait SubGraphResolver {
    fn resolve_subgraph(&self, guid: Option<AssetGuid>, hint: &str) -> Result<ResolvedSubGraph, String>;
}

pub struct NoSubGraphResolver;

impl SubGraphResolver for NoSubGraphResolver {
    fn resolve_subgraph(&self, _guid: Option<AssetGuid>, hint: &str) -> Result<ResolvedSubGraph, String> {
        Err(format!("SubGraph '{hint}' requires a SubGraph resolver."))
    }
}

#[derive(Default)]
pub struct MemorySubGraphResolver {
    by_path: BTreeMap<String, ResolvedSubGraph>,
    by_guid: BTreeMap<AssetGuid, String>,
}

impl MemorySubGraphResolver {
    pub fn new() -> Self { Self::default() }

    pub fn insert(&mut self, path: impl Into<String>, guid: Option<AssetGuid>, asset: &SubGraphAsset) -> Result<(), String> {
        let ron_text = asset.to_ron()?;
        let norm = path.into().replace('\\', "/");
        if let Some(id) = guid {
            self.by_guid.insert(id, norm.clone());
        }
        self.by_path.insert(norm.clone(), ResolvedSubGraph {
            path: norm,
            guid,
            asset: asset.clone(),
            bytes: ron_text.into_bytes(),
            meta: None,
        });
        Ok(())
    }

    pub fn insert_ron(&mut self, path: impl Into<String>, guid: Option<AssetGuid>, ron_text: &str) -> Result<(), String> {
        let asset = SubGraphAsset::from_ron(ron_text)?;
        let norm = path.into().replace('\\', "/");
        if let Some(id) = guid {
            self.by_guid.insert(id, norm.clone());
        }
        self.by_path.insert(norm.clone(), ResolvedSubGraph {
            path: norm,
            guid,
            asset,
            bytes: ron_text.as_bytes().to_vec(),
            meta: None,
        });
        Ok(())
    }
}

impl SubGraphResolver for MemorySubGraphResolver {
    fn resolve_subgraph(&self, guid: Option<AssetGuid>, hint: &str) -> Result<ResolvedSubGraph, String> {
        validate_subgraph_reference(guid, hint)?;
        let path = match guid {
            Some(id) => self.by_guid.get(&id).map(String::as_str)
                .ok_or_else(|| format!("Missing SubGraph GUID {id} ({hint})."))?,
            None => return self.by_path.get(&hint.replace('\\', "/")).cloned()
                .ok_or_else(|| format!("Missing SubGraph '{hint}'.")),
        };
        self.by_path.get(path).cloned().ok_or_else(|| format!("Missing SubGraph '{path}'."))
    }
}

pub(super) fn validate_ref(r: &SubGraphRef, node_id: u32) -> Result<(), String> {
    validate_subgraph_reference(r.guid, &r.path)
        .map_err(|err| format!("SubGraph node {node_id}: {err}"))?;
    if r.name.chars().any(char::is_control) {
        return Err(format!("SubGraph node {node_id} has an invalid name."));
    }
    if r.inputs.len() > MAX_SUBGRAPH_INPUTS {
        return Err(format!("SubGraph node {node_id} permits at most {MAX_SUBGRAPH_INPUTS} inputs."));
    }
    if !r.hash.is_empty() && !is_digest(&r.hash) {
        return Err(format!("SubGraph node {node_id} has an invalid digest '{}'.", r.hash));
    }
    Ok(())
}

pub(super) fn is_digest(hash: &str) -> bool {
    hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) fn check_interface(node_id: u32, call: &SubGraphRef, resolved: &ResolvedSubGraph) -> Result<(), String> {
    let matches = call.output == resolved.asset.output
        && call.inputs.len() == resolved.asset.inputs.len()
        && call.inputs.iter().zip(&resolved.asset.inputs).all(|(a, b)| a.port == b.port);
    if !matches {
        return Err(format!("SubGraph '{}' interface changed; sync node {node_id}.", resolved.path));
    }
    Ok(())
}

pub(super) fn compute_digest(resolved: &ResolvedSubGraph, child_digests: &[(String, String)]) -> String {
    let mut hasher = blake3::Hasher::new_derive_key("MEgine surface subgraph v1");
    let text = String::from_utf8_lossy(&resolved.bytes);
    let norm = text.strip_prefix('\u{feff}').unwrap_or(&text).replace("\r\n", "\n");
    hasher.update(&(norm.len() as u64).to_le_bytes());
    hasher.update(norm.as_bytes());
    for (path, digest) in child_digests {
        hasher.update(&(path.len() as u64).to_le_bytes());
        hasher.update(path.as_bytes());
        hasher.update(digest.as_bytes());
    }
    let hash = hasher.finalize();
    let bytes = hash.as_bytes();
    let mut hex = String::with_capacity(16);
    for byte in &bytes[..8] {
        use std::fmt::Write;
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

pub(super) struct ExpandCtx<'a> {
    pub resolver: &'a dyn SubGraphResolver,
    pub active_stack: Vec<String>,
    pub next_seq: u32,
    pub expanded_nodes: usize,
    pub deps: BTreeMap<String, ResolvedSubGraph>,
    pub root_hashes: BTreeMap<u32, String>,
}

impl<'a> ExpandCtx<'a> {
    pub fn new(resolver: &'a dyn SubGraphResolver) -> Self {
        Self {
            resolver,
            active_stack: Vec::new(),
            next_seq: 0,
            expanded_nodes: 0,
            deps: BTreeMap::new(),
            root_hashes: BTreeMap::new(),
        }
    }

    pub fn record_node(&mut self) -> Result<(), String> {
        self.expanded_nodes += 1;
        if self.expanded_nodes > MAX_EXPANDED_NODES {
            return Err(format!("SubGraph expansion exceeds maximum of {MAX_EXPANDED_NODES} expanded nodes."));
        }
        Ok(())
    }

    pub fn check_depth_and_cycle(&mut self, call: &SubGraphRef, depth: usize) -> Result<ResolvedSubGraph, String> {
        if depth + 1 > MAX_SUBGRAPH_DEPTH {
            return Err(format!("SubGraph nesting exceeds maximum depth of {MAX_SUBGRAPH_DEPTH} at '{}'.", call.path));
        }
        let resolved = self.resolver.resolve_subgraph(call.guid, &call.path)?;
        let canonical = resolved.path.replace('\\', "/");
        if let Some(pos) = self.active_stack.iter().position(|p| p == &canonical) {
            let mut chain: Vec<&str> = self.active_stack[pos..].iter().map(String::as_str).collect();
            chain.push(&canonical);
            return Err(format!("SubGraph cycle detected: {}", chain.join(" -> ")));
        }
        self.active_stack.push(canonical);
        Ok(resolved)
    }

    pub fn next_scope(&mut self) -> String {
        let seq = self.next_seq;
        self.next_seq += 1;
        format!("sg{seq}_")
    }
}

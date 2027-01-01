//! Topology validation, subgraph expansion, constant folding, CSE, and WGSL emission.
use super::{
    Channel, CompileStats, CustomPort, Graph, GraphDiagnostic, GraphKeyword, Kind, Link, MAX_NODES,
    Node, Port, PropertyLayout, RenderState, Slot, custom_fn, emit_v4,
    fold::{self, ConstVal},
    subgraph::{self, ExpandCtx, SubGraphAsset},
};
pub use super::program_plan::{GraphContext, GraphOutput, GraphProgram};
use super::program_plan::{ContextFlags, Step};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[cfg(test)]
pub(super) const UV: &str = "me_graph_v2_uv";
#[cfg(not(test))]
pub(super) const UV: &str = "me_graph_v2_uv";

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
    root: u32,
}

struct EmitState<'a> {
    legacy: bool,
    optimize: bool,
    layout: &'a PropertyLayout,
    keywords: &'a [GraphKeyword],
    render_state: &'a RenderState,
    flags: ContextFlags,
    stats: CompileStats,
    cse: BTreeMap<String, String>,
    samples: BTreeMap<(u8, String), String>,
    vertex_steps: Vec<Step>,
    vertex_offset_code: Option<String>,
}

impl Topology {
    pub(super) fn nodes(&self) -> &BTreeMap<u32, Node> { &self.nodes }
    pub(super) fn inputs(&self) -> &BTreeMap<(u32, u8), u32> { &self.inputs }
    pub(super) fn reachable(&self) -> &[u32] { &self.reachable }

    pub(super) fn new(graph: &Graph) -> Result<Self, GraphDiagnostic> {
        let layout = PropertyLayout::build(&graph.properties).map_err(GraphDiagnostic::plain)?;
        Self::build(&graph.nodes, &graph.links, None, &layout)
    }

    pub(super) fn new_for_subgraph(asset: &SubGraphAsset) -> Result<Self, String> {
        let empty = PropertyLayout::default();
        Self::build(&asset.nodes, &asset.links, Some((&asset.inputs, asset.output)), &empty).map_err(|d| d.message)
    }

    fn build(
        nodes: &[Node],
        links: &[Link],
        sg: Option<(&[CustomPort], Port)>,
        layout: &PropertyLayout,
    ) -> Result<Self, GraphDiagnostic> {
        if nodes.len() > MAX_NODES {
            return Err(GraphDiagnostic::plain(format!("Surface graphs permit at most {MAX_NODES} nodes.")));
        }
        let mut topology = Self { nodes: BTreeMap::new(), inputs: BTreeMap::new(), reachable: Vec::new(), root: 0 };
        let (sg_inputs, sg_output) = sg.map_or((&[][..], None), |(ins, out)| (ins, Some(out)));
        let mut root = None;
        for node in nodes {
            if node.id == 0 || topology.nodes.insert(node.id, node.clone()).is_some() {
                return Err(GraphDiagnostic::node(node.id, format!("Invalid or duplicate surface graph node ID {}.", node.id)));
            }
            if node.at.iter().any(|v| !v.is_finite() || v.abs() > 100000.0) {
                return Err(GraphDiagnostic::node(node.id, format!("Invalid position on node {}.", node.id)));
            }
            match &node.kind {
                Kind::Float(v) if !v.is_finite() => {
                    return Err(GraphDiagnostic::node(node.id, format!("Expected finite values on node {}.", node.id)));
                }
                Kind::Color(vs) | Kind::Vec3Const(vs) if !vs.iter().all(|v| v.is_finite()) => {
                    return Err(GraphDiagnostic::node(node.id, format!("Expected finite values on node {}.", node.id)));
                }
                Kind::Vec4Const(vs) if !vs.iter().all(|v| v.is_finite()) => {
                    return Err(GraphDiagnostic::node(node.id, format!("Expected finite values on node {}.", node.id)));
                }
                Kind::Property(name) if layout.slot_by_name(name).is_none() => {
                    return Err(GraphDiagnostic::node(node.id, format!("Unknown Blackboard property '{name}' on node {}.", node.id)));
                }
                Kind::Custom(spec) => custom_fn::validate_spec(spec, node.id).map_err(|m| GraphDiagnostic::node(node.id, m))?,
                Kind::SubGraph(r) => subgraph::validate_ref(r, node.id).map_err(|m| GraphDiagnostic::node(node.id, m))?,
                Kind::SubGraphInput(idx) => {
                    if sg.is_none() {
                        return Err(GraphDiagnostic::node(node.id, format!("SubGraphInput node {} is only allowed inside a SubGraph asset.", node.id)));
                    }
                    if usize::from(*idx) >= sg_inputs.len() {
                        return Err(GraphDiagnostic::node(node.id, format!("SubGraphInput index {idx} on node {} is out of range.", node.id)));
                    }
                }
                Kind::SubGraphOutput => {
                    if sg.is_none() {
                        return Err(GraphDiagnostic::node(node.id, format!("SubGraphOutput node {} is only allowed inside a SubGraph asset.", node.id)));
                    }
                    if root.replace(node.id).is_some() {
                        return Err(GraphDiagnostic::node(node.id, "SubGraph requires exactly one SubGraphOutput node."));
                    }
                }
                Kind::Tint | Kind::Pbr | Kind::Unlit => {
                    if sg.is_some() {
                        return Err(GraphDiagnostic::node(node.id, "SubGraph cannot contain Tint or PBR output nodes."));
                    }
                    if root.replace(node.id).is_some() {
                        return Err(GraphDiagnostic::node(node.id, "Expected exactly one Tint or PBR output."));
                    }
                }
                _ => {}
            }
        }
        let root = root.ok_or_else(|| GraphDiagnostic::plain(if sg.is_some() {
            "SubGraph requires exactly one SubGraphOutput node."
        } else {
            "Expected exactly one Tint or PBR output."
        }))?;
        topology.root = root;
        for &Link { from, to, input } in links {
            let src_node = topology.nodes.get(&from)
                .ok_or_else(|| GraphDiagnostic::port(to, input, format!("Missing source node {from}.")))?;
            let output = src_node.kind.output_port_with_props(sg_inputs, layout);
            let dst_node = topology.nodes.get(&to)
                .ok_or_else(|| GraphDiagnostic::port(to, input, format!("Missing destination node {to}.")))?;
            let specs = dst_node.kind.input_specs(sg_output);
            let (name, expected) = specs.get(usize::from(input))
                .ok_or_else(|| GraphDiagnostic::port(to, input, format!("Unknown input {input} on node {to}.")))?;
            let is_vertex_offset = matches!((&dst_node.kind, input), (Kind::Pbr, 14) | (Kind::Unlit, 3));
            let port_ok = match output {
                Some(got) if got == *expected => true,
                Some(got) if (is_vertex_offset || got.is_v4() || expected.is_v4() || src_node.kind.is_v4() || dst_node.kind.is_v4())
                    && Port::can_coerce(got, *expected) => true,
                _ => false,
            };
            if !port_ok {
                return Err(GraphDiagnostic::port(
                    to, input,
                    format!("Node {from} cannot feed {name} on node {to}. Expected {expected:?}, got {output:?}."),
                ));
            }
            if topology.inputs.insert((to, input), from).is_some() {
                return Err(GraphDiagnostic::port(to, input, format!("Multiple links to {name} on node {to}.")));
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

    fn visit(&self, id: u32, active: &mut BTreeSet<u32>, finished: &mut BTreeSet<u32>, order: &mut Vec<u32>) -> Result<(), GraphDiagnostic> {
        if finished.contains(&id) { return Ok(()); }
        if !active.insert(id) { return Err(GraphDiagnostic::node(id, format!("Surface graph cycle at node {id}."))); }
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

    pub(super) fn generate(
        &self,
        expand: Option<&mut ExpandCtx<'_>>,
        layout: &PropertyLayout,
        keywords: &[GraphKeyword],
        render_state: &RenderState,
    ) -> Result<Generated, GraphDiagnostic> {
        let uses_v2 = self.reachable.iter().any(|id| self.nodes[id].kind.uses_v2_runtime());
        let optimize = !layout.is_empty()
            || !keywords.is_empty()
            || render_state.has_v4_fields()
            || self.reachable.iter().any(|id| self.nodes[id].kind.is_v4())
            || self.inputs.keys().any(|&(_, inp)| inp >= 10);
        self.emit(!uses_v2, optimize, expand, layout, keywords, render_state)
    }

    pub(super) fn matches_tagged_fragment(
        &self,
        body: &str,
        layout: &PropertyLayout,
        keywords: &[GraphKeyword],
        render_state: &RenderState,
    ) -> Result<bool, String> {
        let Some((tag, _)) = body.strip_prefix("@fragment fn fs_custom(@location(2) me_graph_v2_").and_then(|rest| rest.split_once("_uv:")) else {
            return Ok(false);
        };
        if tag.len() != 16 || !tag.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Ok(false);
        }
        let generated = self.emit(false, false, None, layout, keywords, render_state).map_err(|d| d.message)?;
        Ok(body == generated.body.replace(UV, &format!("me_graph_v2_{tag}_uv")))
    }

    fn emit(
        &self,
        legacy: bool,
        optimize: bool,
        expand: Option<&mut ExpandCtx<'_>>,
        layout: &PropertyLayout,
        keywords: &[GraphKeyword],
        render_state: &RenderState,
    ) -> Result<Generated, GraphDiagnostic> {
        let (mut code, mut steps, mut my_children) = (String::new(), Vec::new(), Vec::new());
        let mut st = EmitState {
            legacy,
            optimize,
            layout,
            keywords,
            render_state,
            flags: ContextFlags::default(),
            stats: CompileStats { reachable_nodes: self.reachable.len(), ..Default::default() },
            cse: BTreeMap::new(),
            samples: BTreeMap::new(),
            vertex_steps: Vec::new(),
            vertex_offset_code: None,
        };
        let (_, output) = self.emit_nodes("", 0, &[], None, &mut code, &mut steps, &mut st, expand, &mut my_children)?;
        let output = output.ok_or_else(|| GraphDiagnostic::plain("Missing surface graph output."))?;
        if legacy {
            return Ok(Generated { body: fragment("uv", &code, &output.0), plan: None, render_state: RenderState::default(), rebuilt: false });
        }
        let mut plan = GraphProgram {
            steps,
            code,
            output: output.1.unwrap(),
            flags: st.flags,
            vertex_steps: st.vertex_steps,
            vertex_offset_code: st.vertex_offset_code,
            property_layout: layout.clone(),
            stats: st.stats,
            pipeline_hash: [0u8; 32],
        };
        plan.pipeline_hash = plan.compute_pipeline_hash();
        let preview = plan.preview("me_uv.x * 0.0");
        Ok(Generated { body: preview, plan: Some(plan), render_state: RenderState::default(), rebuilt: false })
    }

    fn emit_vertex_offset(&self, root_node: u32, port_idx: u8, st: &mut EmitState<'_>) -> Result<(), GraphDiagnostic> {
        let (mut active, mut finished, mut order) = (BTreeSet::new(), BTreeSet::new(), Vec::new());
        self.visit(root_node, &mut active, &mut finished, &mut order)?;
        for &id in &order {
            if matches!(
                self.nodes[&id].kind,
                Kind::Sample(_) | Kind::TriplanarSample(_) | Kind::Ddx | Kind::Ddy
                    | Kind::NormalFromHeight | Kind::ScreenPos | Kind::Facing
            ) {
                return Err(GraphDiagnostic::port(
                    self.root, port_idx,
                    format!("Node {id} ({}) cannot be used in Vertex Offset.", self.nodes[&id].kind.label()),
                ));
            }
            if matches!(
                self.nodes[&id].kind,
                Kind::ViewDir | Kind::CameraPos | Kind::ParallaxOffset
            ) {
                return Err(GraphDiagnostic::node(
                    id,
                    format!(
                        "Node {id} ({}) is only available in the fragment stage and cannot be used in Vertex Offset.",
                        self.nodes[&id].kind.label()
                    ),
                ));
            }
        }
        let mut vcode = String::new();
        let mut vsteps = Vec::new();
        let mut vnames = BTreeMap::<u32, String>::new();
        for &id in &order {
            let kind = &self.nodes[&id].kind;
            let specs = kind.input_specs(None);
            let mut inputs = Vec::with_capacity(specs.len());
            for (idx, (name, expected)) in specs.iter().enumerate() {
                if let Some(from) = self.inputs.get(&(id, idx as u8)) {
                    let src_port = self.nodes[from].kind.output_port_with_props(&[], st.layout);
                    let raw = vnames[from].as_str();
                    if let Some(got) = src_port && got != *expected {
                        inputs.push(Port::coerce_wgsl(got, *expected, raw).unwrap_or_else(|| raw.to_owned()));
                    } else {
                        inputs.push(raw.to_owned());
                    }
                } else if kind.required(idx) {
                    return Err(GraphDiagnostic::port(id, idx as u8, format!("Connect {name} on {} node {id}.", kind.label())));
                } else {
                    inputs.push(String::new());
                }
            }
            let get = |i: usize| inputs.get(i).map_or("", String::as_str);
            let opt = |i: usize, def: &str| { let s = get(i); if s.is_empty() { def.to_owned() } else { s.to_owned() } };
            let name = format!("vtx_n{id}v");
            let expr = match kind {
                Kind::Uv => { vnames.insert(id, "me_uv".into()); continue; }
                Kind::Float(v) => format!("{v:e}f"),
                Kind::Color([r, g, b]) | Kind::Vec3Const([r, g, b]) => format!("vec3<f32>({r:e}f, {g:e}f, {b:e}f)"),
                Kind::Time => { vsteps.push(Step::Time { prefix: std::mem::take(&mut vcode), id, scope: "vtx_".into() }); vnames.insert(id, format!("vtx_mg{id}_seconds")); continue; }
                Kind::SinTime => { vsteps.push(Step::SinTime { prefix: std::mem::take(&mut vcode), id, scope: "vtx_".into() }); vnames.insert(id, format!("vtx_mg{id}_sintime")); continue; }
                Kind::CosTime => { vsteps.push(Step::CosTime { prefix: std::mem::take(&mut vcode), id, scope: "vtx_".into() }); vnames.insert(id, format!("vtx_mg{id}_costime")); continue; }
                Kind::Property(pname) => { vsteps.push(Step::Property { prefix: std::mem::take(&mut vcode), id, scope: "vtx_".into(), name: pname.clone() }); vnames.insert(id, format!("vtx_mg{id}_prop")); continue; }
                Kind::Sin => format!("sin({})", get(0)),
                Kind::Add | Kind::AddRgb => format!("{} + {}", get(0), get(1)),
                Kind::Multiply | Kind::MultiplyRgb | Kind::Scale => format!("{} * {}", get(0), get(1)),
                Kind::Subtract => format!("{} - {}", get(0), get(1)),
                Kind::OneMinus => format!("1.0f - {}", get(0)),
                Kind::Saturate => format!("clamp({}, 0.0f, 1.0f)", get(0)),
                Kind::Rgb => format!("vec3<f32>({}, {}, {})", get(0), get(1), get(2)),
                Kind::Vec2 => format!("vec2<f32>({}, {})", get(0), get(1)),
                Kind::Mix => format!("mix({}, {}, vec3<f32>({}))", get(0), get(1), get(2)),
                _ => emit_v4::emit_v4_node(kind, id, "vtx_", &get, &opt, &mut vcode)
                    .ok_or_else(|| GraphDiagnostic::port(self.root, port_idx, format!("Node {id} ({}) is unsupported in Vertex Offset.", kind.label())))?,
            };
            writeln!(vcode, "    let {name} = {expr};").unwrap();
            vnames.insert(id, name);
        }
        let root_raw = vnames[&root_node].as_str();
        let root_port = self.nodes[&root_node].kind.output_port_with_props(&[], st.layout);
        let root_expr = if let Some(got) = root_port && got != Port::Rgb {
            Port::coerce_wgsl(got, Port::Rgb, root_raw).ok_or_else(|| {
                GraphDiagnostic::port(
                    self.root,
                    port_idx,
                    format!("Node {root_node} ({got:?}) cannot coerce to RGB for Vertex Offset."),
                )
            })?
        } else {
            root_raw.to_owned()
        };
        writeln!(vcode, "    let me_vertex_offset = {root_expr};").unwrap();
        st.vertex_steps = vsteps;
        st.vertex_offset_code = Some(vcode);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_nodes(
        &self,
        scope: &str,
        depth: usize,
        bound_inputs: &[&str],
        sg_asset: Option<&SubGraphAsset>,
        code: &mut String,
        steps: &mut Vec<Step>,
        st: &mut EmitState<'_>,
        mut expand: Option<&mut ExpandCtx<'_>>,
        child_digests: &mut Vec<(String, String)>,
    ) -> Result<(Option<String>, Option<(String, Option<GraphOutput>)>), GraphDiagnostic> {
        let mut names = BTreeMap::<u32, String>::new();
        let mut consts = BTreeMap::<u32, ConstVal>::new();
        let sg_output = sg_asset.map(|a| a.output);
        let sg_inputs = sg_asset.map_or(&[][..], |a| &a.inputs);
        let legacy = st.legacy;

        for &id in &self.reachable {
            if let Some(ctx) = expand.as_deref_mut() {
                ctx.record_node().map_err(|m| GraphDiagnostic::node(id, m))?;
            }
            let kind = &self.nodes[&id].kind;
            let specs = kind.input_specs(sg_output);
            let mut inputs = Vec::with_capacity(specs.len());
            let mut input_consts = Vec::with_capacity(specs.len());
            for (index, (name, expected)) in specs.iter().enumerate() {
                if let Some(from) = self.inputs.get(&(id, index as u8)) {
                    let raw = names[from].as_str();
                    let src_port = self.nodes[from].kind.output_port_with_props(sg_inputs, st.layout);
                    let expr = if let Some(got) = src_port && got != *expected {
                        Port::coerce_wgsl(got, *expected, raw).unwrap_or_else(|| raw.to_owned())
                    } else {
                        raw.to_owned()
                    };
                    input_consts.push(if src_port == Some(*expected) { consts.get(from).copied() } else { None });
                    inputs.push(expr);
                } else if kind.required(index) {
                    return Err(GraphDiagnostic::port(id, index as u8, format!("Connect {name} on {} node {id}.", kind.label())));
                } else {
                    input_consts.push(None);
                    inputs.push(String::new());
                }
            }
            let get = |i: usize| inputs.get(i).map_or("", String::as_str);
            let opt = |i: usize, def: &str| { let s = get(i); if s.is_empty() { def.to_owned() } else { s.to_owned() } };
            let (a, b, c) = (get(0), get(1), get(2));
            let name = if legacy { format!("n{id}") } else { format!("{scope}n{id}v") };

            // Track context flags for v4 scene inputs.
            match kind {
                Kind::WorldPos => st.flags.world_pos = true,
                Kind::WorldNormal => st.flags.world_normal = true,
                Kind::ViewDir | Kind::ParallaxOffset => st.flags.view_dir = true,
                Kind::CameraPos => st.flags.camera_pos = true,
                Kind::ScreenPos => st.flags.screen_pos = true,
                Kind::Facing => st.flags.front_facing = true,
                Kind::Fresnel => st.flags.fresnel = true,
                Kind::TriplanarSample(_) => { st.flags.world_pos = true; st.flags.world_normal = true; }
                _ => {}
            }

            // Record intrinsic constant values on v4 graphs for constant folding.
            if st.optimize {
                match *kind {
                    Kind::Float(v) => { consts.insert(id, ConstVal::Float(v)); }
                    Kind::Color(v) | Kind::Vec3Const(v) => { consts.insert(id, ConstVal::Vec3(v)); }
                    Kind::Vec4Const(v) => { consts.insert(id, ConstVal::Vec4(v)); }
                    Kind::BoolConst(b) => { consts.insert(id, ConstVal::Bool(b)); }
                    _ => {}
                }
                if let Some(folded) = fold::try_fold(kind, &input_consts) {
                    let expr = folded.to_wgsl();
                    st.stats.folded_constants += 1;
                    consts.insert(id, folded);
                    if let Some(existing) = st.cse.get(&expr) {
                        st.stats.cse_hits += 1;
                        names.insert(id, existing.clone());
                        continue;
                    }
                    st.cse.insert(expr.clone(), name.clone());
                    writeln!(code, "    let {name} = {expr};").unwrap();
                    names.insert(id, name);
                    continue;
                }
            }

            let expression = match kind {
                Kind::Uv if !legacy => { names.insert(id, "me_uv".into()); continue; }
                Kind::Uv => "uv".into(),
                Kind::SubGraphInput(idx) => { names.insert(id, bound_inputs[usize::from(*idx)].to_owned()); continue; }
                Kind::SubGraphOutput => return Ok((Some(a.to_owned()), None)),
                Kind::Property(pname) => {
                    steps.push(Step::Property { prefix: std::mem::take(code), id, scope: scope.to_owned(), name: pname.clone() });
                    names.insert(id, format!("{scope}mg{id}_prop"));
                    continue;
                }
                Kind::KeywordBranch(kw_name) => {
                    let active = st.keywords.iter().any(|k| k.name == *kw_name && k.default_enabled)
                        || st.render_state.keywords.iter().any(|k| k == kw_name);
                    if active { a.to_owned() } else { b.to_owned() }
                }
                Kind::U => format!("{a}.x"),
                Kind::V => format!("{a}.y"),
                Kind::Float(v) => format!("{v:e}f"),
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
                    let power = if a.is_empty() { "1.0" } else { a };
                    format!("pow(1.0 - clamp(me_normal_dot_view, 0.0, 1.0), max({power}, 0.0001))")
                }
                Kind::Sin => format!("sin({a})"),
                Kind::Channel(ch) => format!("{a}.{}", match ch { Channel::R => "r", Channel::G => "g", Channel::B => "b", Channel::A => "a" }),
                Kind::Time => { steps.push(Step::Time { prefix: std::mem::take(code), id, scope: scope.to_owned() }); names.insert(id, format!("{scope}mg{id}_seconds")); continue; }
                Kind::SinTime => { steps.push(Step::SinTime { prefix: std::mem::take(code), id, scope: scope.to_owned() }); names.insert(id, format!("{scope}mg{id}_sintime")); continue; }
                Kind::CosTime => { steps.push(Step::CosTime { prefix: std::mem::take(code), id, scope: scope.to_owned() }); names.insert(id, format!("{scope}mg{id}_costime")); continue; }
                Kind::Sample(slot) => {
                    let uv = if a.is_empty() { "me_uv" } else { a };
                    if st.optimize {
                        let key = (*slot as u8, uv.to_owned());
                        if let Some(prev) = st.samples.get(&key) {
                            st.stats.cse_hits += 1;
                            names.insert(id, prev.clone());
                            continue;
                        }
                        let out_name = format!("{scope}mg{id}_{}", slot.name());
                        st.samples.insert(key, out_name.clone());
                    }
                    st.stats.texture_samples += 1;
                    writeln!(code, "    let {scope}mg{id}_coords = {uv} + vec2<f32>(0.0);").unwrap();
                    steps.push(Step::Sample { prefix: std::mem::take(code), id, scope: scope.to_owned(), slot: *slot });
                    names.insert(id, format!("{scope}mg{id}_{}", slot.name()));
                    continue;
                }
                Kind::TriplanarSample(slot) => {
                    let pos = opt(0, "me_world_pos");
                    let nrm = opt(1, "me_world_normal");
                    let tile = opt(2, "1.0f");
                    let blend = opt(3, "4.0f");
                    let p = format!("{scope}mg{id}_");
                    writeln!(code, "    let {p}wraw = pow(max(abs({nrm}), vec3<f32>(1e-4f)), vec3<f32>(max({blend}, 0.1f)));").unwrap();
                    writeln!(code, "    let {p}w = {p}wraw / max({p}wraw.x + {p}wraw.y + {p}wraw.z, 1e-6f);").unwrap();
                    writeln!(code, "    let {p}uvx = ({pos}).zy * {tile}; let {p}uvy = ({pos}).xz * {tile}; let {p}uvz = ({pos}).xy * {tile};").unwrap();
                    st.stats.texture_samples += 3;
                    steps.push(Step::Triplanar { prefix: std::mem::take(code), id, scope: scope.to_owned(), slot: *slot });
                    names.insert(id, format!("{scope}mg{id}_{}", slot.name()));
                    continue;
                }
                Kind::Custom(spec) => {
                    let refs: Vec<&str> = inputs.iter().map(String::as_str).collect();
                    custom_fn::emit_custom(spec, id, scope, &refs, code).map_err(|m| GraphDiagnostic::node(id, m))?
                }
                Kind::SubGraph(call) => {
                    let ctx = expand.as_deref_mut().ok_or_else(|| GraphDiagnostic::node(id, "Surface graph uses SubGraph nodes; compile with a SubGraph resolver."))?;
                    let resolved = ctx.check_depth_and_cycle(call, depth).map_err(|m| GraphDiagnostic::node(id, m))?;
                    let canonical = resolved.path.replace('\\', "/");
                    let refs: Vec<&str> = inputs.iter().map(String::as_str).collect();
                    let res: Result<(String, String), GraphDiagnostic> = (|| {
                        subgraph::check_interface(id, call, &resolved).map_err(|m| GraphDiagnostic::node(id, m))?;
                        let child_topo = Topology::new_for_subgraph(&resolved.asset).map_err(|m| GraphDiagnostic::node(id, m))?;
                        let child_scope = ctx.next_scope();
                        let mut nested = Vec::new();
                        let (child_out, _) = child_topo.emit_nodes(
                            &child_scope, depth + 1, &refs, Some(&resolved.asset),
                            code, steps, st, Some(ctx), &mut nested,
                        )?;
                        nested.sort();
                        nested.dedup();
                        let digest = subgraph::compute_digest(&resolved, &nested);
                        Ok((child_out.ok_or_else(|| GraphDiagnostic::node(id, "Missing SubGraphOutput value."))?, digest))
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
                    if matches!(kind, Kind::Pbr) && let Some(&vtx_from) = self.inputs.get(&(id, 14)) {
                        self.emit_vertex_offset(vtx_from, 14, st)?;
                    }
                    let mut arr = [""; 16];
                    for (i, slot) in arr.iter_mut().enumerate() { *slot = get(i); }
                    let output = GraphOutput::write_tint_or_pbr(code, matches!(kind, Kind::Pbr), arr);
                    return Ok((None, Some((String::new(), Some(output)))));
                }
                Kind::Unlit => {
                    if let Some(&vtx_from) = self.inputs.get(&(id, 3)) {
                        self.emit_vertex_offset(vtx_from, 3, st)?;
                    }
                    let output = GraphOutput::write_unlit(code, get(0), get(1), get(2));
                    return Ok((None, Some((String::new(), Some(output)))));
                }
                other => emit_v4::emit_v4_node(other, id, scope, &get, &opt, code)
                    .ok_or_else(|| GraphDiagnostic::node(id, format!("Unsupported node kind on node {id}.")))?,
            };
            st.stats.estimated_alu += 1;
            if st.optimize && is_cse_safe(kind) {
                if let Some(existing) = st.cse.get(&expression) {
                    st.stats.cse_hits += 1;
                    names.insert(id, existing.clone());
                    continue;
                }
                st.cse.insert(expression.clone(), name.clone());
            }
            writeln!(code, "    let {name} = {expression};").unwrap();
            names.insert(id, name);
        }
        Ok((None, None))
    }
}

fn is_cse_safe(kind: &Kind) -> bool {
    !matches!(
        kind,
        Kind::Custom(_) | Kind::SubGraph(_) | Kind::ValueNoise | Kind::GradientNoise
            | Kind::Voronoi | Kind::FbmNoise | Kind::Brick | Kind::Checkerboard
            | Kind::Ddx | Kind::Ddy | Kind::NormalFromHeight | Kind::HueShift
            | Kind::HsvToRgb | Kind::RgbToHsv | Kind::BlendColor(_) | Kind::NormalBlend
            | Kind::NormalStrength | Kind::RotateUv | Kind::PolarCoordinates | Kind::RadialShear
            | Kind::Twirl | Kind::Flipbook | Kind::Spherize | Kind::ParallaxOffset
            | Kind::RoundedRectSdf | Kind::Modulo | Kind::InverseLerp | Kind::Remap
            | Kind::Posterize | Kind::Normalize | Kind::Saturation
    )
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

pub(super) fn fragment(uv: &str, code: &str, color: &str) -> String {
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

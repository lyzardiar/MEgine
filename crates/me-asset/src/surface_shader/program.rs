//! Validate a portable surface fragment and retain verified graph bindings for PBR.
use super::{
    graph::{self, CompileStats, Generated, GraphProgram, PropertyLayout, ResolvedSubGraph, SubGraphResolver},
    properties::GraphProperty,
    render_state::RenderState,
};
use naga::{Binding, Expression, Module, ScalarKind, ShaderStage, Statement, TypeInner, VectorSize};
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::{Arc, OnceLock};

pub const MAX_BYTES: usize = 256 * 1024;
const MAX_EXPRESSIONS: usize = 4096;
const MAX_TYPES: usize = 256;
const PROGRAM_CACHE_CAP: usize = 256;

pub fn validate(source: &str) -> Result<(), String> {
    graph::decode(source)?;
    validate_fragment(source)
}

pub fn validate_with(source: &str, resolver: &dyn SubGraphResolver) -> Result<(), String> {
    let decoded = graph::decode_with(source, Some(resolver))?;
    validate_fragment(source)?;
    if let Some((_, Some(generated), _)) = decoded && generated.rebuilt {
        validate_fragment(&generated.body)?;
    }
    Ok(())
}

pub(super) fn validate_fragment(source: &str) -> Result<(), String> {
    parse(source).map(drop)
}

pub(super) fn parse_fragment_module(source: &str) -> Result<Module, String> {
    parse(source)
}

/// Share Naga's validation with the preview and allow only a pure UV-to-color function.
fn parse(source: &str) -> Result<Module, String> {
    if source.len() > MAX_BYTES {
        return Err("Shader source exceeds 256 KiB.".into());
    }
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let module = naga::front::wgsl::parse_str(source).map_err(|error| error.emit_to_string(source))?;
    let [entry] = module.entry_points.as_slice() else {
        return Err("Expected one fragment entry named fs_custom.".into());
    };
    let f = &entry.function;
    let vector = |ty, size| {
        matches!(&module.types[ty].inner,
            TypeInner::Vector { size: width, scalar } if *width == size && scalar.kind == ScalarKind::Float && scalar.width == 4)
    };
    if entry.name != "fs_custom" || entry.stage != ShaderStage::Fragment
        || !matches!(f.arguments.as_slice(), [uv] if matches!(uv.binding, Some(Binding::Location { location: 2, .. })) && vector(uv.ty, VectorSize::Bi))
        || !f.result.as_ref().is_some_and(|color| matches!(color.binding, Some(Binding::Location { location: 0, .. })) && vector(color.ty, VectorSize::Quad))
    {
        return Err("Use @fragment fn fs_custom(@location(2) uv: vec2<f32>) -> @location(0) vec4<f32>.".into());
    }
    if !module.global_variables.is_empty() || !module.overrides.is_empty() || !module.functions.is_empty()
        || !f.local_variables.is_empty() || f.expressions.len() + module.global_expressions.len() > MAX_EXPRESSIONS
        || module.types.len() > MAX_TYPES
        || module.types.iter().any(|(_, ty)| !matches!(ty.inner, TypeInner::Scalar(_) | TypeInner::Vector { .. }))
        || !f.body.iter().all(|stmt| matches!(stmt, Statement::Emit(_) | Statement::Return { .. }))
    {
        return Err(format!(
            "Surface shaders permit at most {MAX_EXPRESSIONS} scalar/vector expressions and let values. Resources, var, calls and control flow are unavailable."
        ));
    }
    if !f.expressions.iter().chain(module.global_expressions.iter()).all(|(_, expression)| {
        matches!(expression, Expression::Literal(_) | Expression::Constant(_) | Expression::ZeroValue(_)
            | Expression::Compose { .. } | Expression::AccessIndex { .. } | Expression::Splat { .. }
            | Expression::Swizzle { .. } | Expression::FunctionArgument(_) | Expression::Unary { .. }
            | Expression::Binary { .. } | Expression::Select { .. } | Expression::Relational { .. }
            | Expression::Math { .. } | Expression::As { .. } | Expression::Derivative { .. })
    }) {
        return Err("Surface shaders permit only scalar and vector value expressions.".into());
    }
    validator().validate(&module).map_err(|error| error.emit_to_string(source))?;
    Ok(module)
}

fn build_hook_wgsl(mut module: Module) -> Result<String, String> {
    let mut function = module.entry_points.remove(0).function;
    function.name = Some("me_surface_tint".into());
    function.arguments[0].binding = None;
    function.result.as_mut().expect("validated color output").binding = None;
    for (handle, value) in module.constants.iter_mut() {
        value.name = Some(format!("me_surface_constant_{}", handle.index()));
    }
    module.functions.append(function, naga::Span::UNDEFINED);
    let info = validator().validate(&module).map_err(|error| error.to_string())?;
    naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty())
        .map_err(|error| error.to_string())
}

fn validate_vertex_offset(vertex_body: &str) -> Result<(), String> {
    let source = format!(
        "struct GpuDrawObject {{ custom_params: array<vec4<f32>, 4>, }};\n\
         @vertex fn vs_validate(@location(0) me_vtx_pos: vec3<f32>, @location(1) me_vtx_nrm: vec3<f32>, @location(2) me_vtx_uv: vec2<f32>) -> @builtin(position) vec4<f32> {{\n\
             let me_vtx_time = 0.0f;\n\
             let me_vtx_obj = GpuDrawObject(array<vec4<f32>, 4>());\n\
         {vertex_body}\
             let me_vtx_offset: vec3<f32> = me_vertex_offset;\n\
             return vec4<f32>(me_vtx_pos + me_vtx_offset, 1.0f);\n\
         }}\n"
    );
    let module = naga::front::wgsl::parse_str(&source)
        .map_err(|error| format!("Vertex Offset WGSL invalid: {}", error.emit_to_string(&source)))?;
    validator()
        .validate(&module)
        .map_err(|error| format!("Vertex Offset WGSL validation failed: {}", error.emit_to_string(&source)))?;
    Ok(())
}

fn validator() -> naga::valid::Validator {
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
}

struct ProgramCache {
    order: VecDeque<([u8; 32], Arc<Program>)>,
}

impl ProgramCache {
    fn get(&mut self, hash: &[u8; 32]) -> Option<Arc<Program>> {
        let pos = self.order.iter().position(|(k, _)| k == hash)?;
        let entry = self.order.remove(pos)?;
        let cloned = Arc::clone(&entry.1);
        self.order.push_back(entry);
        Some(cloned)
    }

    fn insert(&mut self, hash: [u8; 32], program: Arc<Program>) {
        if let Some(pos) = self.order.iter().position(|(k, _)| k == &hash) {
            self.order.remove(pos);
        }
        if self.order.len() >= PROGRAM_CACHE_CAP {
            self.order.pop_front();
        }
        self.order.push_back((hash, program));
    }
}

static COMPILE_CACHE: Mutex<ProgramCache> = Mutex::new(ProgramCache { order: VecDeque::new() });

pub struct Program {
    hook: OnceLock<String>,
    hook_source: Option<String>,
    key: [u8; 32],
    pipeline_key: [u8; 32],
    graph: Option<Box<GraphProgram>>,
    properties: Vec<GraphProperty>,
    render_state: RenderState,
}

impl Program {
    pub fn compile(source: &str) -> Result<Self, String> {
        let generated = graph::decode_with(source, None)?.map(|(_, generated, _)| generated);
        match generated {
            Some(None) => Err("Surface graph uses SubGraph nodes; compile with a SubGraph resolver.".into()),
            Some(Some(built)) => Self::from_parts(source, Some(built)),
            None => Self::from_parts(source, None),
        }
    }

    /// Thread-safe LRU cache (256 entries, keyed by BLAKE3 hash of `source`).
    pub fn compile_cached(source: &str) -> Result<Arc<Self>, String> {
        let hash = *blake3::hash(source.as_bytes()).as_bytes();
        if let Some(hit) = COMPILE_CACHE.lock().get(&hash) {
            return Ok(hit);
        }
        let compiled = Arc::new(Self::compile(source)?);
        COMPILE_CACHE.lock().insert(hash, Arc::clone(&compiled));
        Ok(compiled)
    }

    pub fn compile_with(source: &str, resolver: &dyn SubGraphResolver) -> Result<(Self, Vec<ResolvedSubGraph>), String> {
        match graph::decode_with(source, Some(resolver))? {
            Some((_, Some(built), deps)) => Ok((Self::from_parts(source, Some(built))?, deps)),
            Some((_, None, _)) => Err("Surface graph uses SubGraph nodes; compile with a SubGraph resolver.".into()),
            None => Ok((Self::from_parts(source, None)?, Vec::new())),
        }
    }

    pub(super) fn from_parts(source: &str, generated: Option<Generated>) -> Result<Self, String> {
        let parse_src = match &generated {
            Some(g) if g.rebuilt => g.body.as_str(),
            _ => source,
        };
        let properties = extract_properties(source);
        let module = parse(parse_src)?;
        if let Some(plan) = generated.as_ref().and_then(|g| g.plan.as_ref())
            && plan.uses_vertex_offset()
            && let Some(vbody) = plan.vertex_body("me_vtx_pos", "me_vtx_nrm", "me_vtx_uv", "me_vtx_time", "me_vtx_obj")
        {
            validate_vertex_offset(&vbody)?;
        }

        // GraphProgram skips eager naga::back::wgsl::write_string round-trip for compile speed.
        // Hook WGSL is materialized lazily only if a caller explicitly requests `program.hook()`.
        let is_graph_plan = generated.as_ref().is_some_and(|g| g.plan.is_some());
        let (hook, hook_source, eager_hook_hash) = if is_graph_plan {
            (OnceLock::new(), Some(parse_src.to_owned()), None)
        } else {
            let text = build_hook_wgsl(module)?;
            let h = *blake3::hash(text.as_bytes()).as_bytes();
            let lock = OnceLock::new();
            let _ = lock.set(text);
            (lock, None, Some(h))
        };

        let (key, pipeline_key, graph, render_state) = match generated {
            Some(Generated { body, plan, render_state, .. }) => {
                let base_key = match &plan {
                    Some(_) => blake3::derive_key("MEgine surface graph v2", body.as_bytes()),
                    None => eager_hook_hash.unwrap_or_else(|| *blake3::hash(body.as_bytes()).as_bytes()),
                };
                let key = if render_state.is_default() {
                    base_key
                } else {
                    let mut hasher = blake3::Hasher::new_derive_key("MEgine surface render state v1");
                    hasher.update(&base_key);
                    hasher.update(&render_state.hash_bytes());
                    *hasher.finalize().as_bytes()
                };
                let pipe_base = match &plan {
                    Some(p) => p.pipeline_hash(),
                    None => base_key,
                };
                let mut pipe_hasher = blake3::Hasher::new_derive_key("MEgine surface pso key v4");
                pipe_hasher.update(&pipe_base);
                pipe_hasher.update(&render_state.pipeline_hash_bytes());
                let pipeline_key = *pipe_hasher.finalize().as_bytes();
                (key, pipeline_key, plan.map(Box::new), render_state)
            }
            None => {
                let h = eager_hook_hash.unwrap_or_else(|| *blake3::hash(parse_src.as_bytes()).as_bytes());
                let mut pipe_hasher = blake3::Hasher::new_derive_key("MEgine surface pso key v4");
                pipe_hasher.update(&h);
                pipe_hasher.update(&RenderState::default().pipeline_hash_bytes());
                (h, *pipe_hasher.finalize().as_bytes(), None, RenderState::default())
            }
        };
        Ok(Self { hook, hook_source, key, pipeline_key, graph, properties, render_state })
    }

    pub fn graph(&self) -> Option<&GraphProgram> { self.graph.as_deref() }

    pub fn hook(&self) -> &str {
        self.hook.get_or_init(|| {
            let src = self.hook_source.as_deref().unwrap_or("");
            parse(src).and_then(build_hook_wgsl).unwrap_or_default()
        })
    }

    pub fn key(&self) -> [u8; 32] { self.key }

    /// Pipeline-state-only cache key: excludes Blackboard defaults, `alpha_cutoff`, and `render_queue`.
    pub fn pipeline_key(&self) -> [u8; 32] { self.pipeline_key }

    pub fn render_state(&self) -> RenderState { self.render_state.clone() }
    pub fn properties(&self) -> &[GraphProperty] { &self.properties }
    pub fn property_layout(&self) -> Option<&PropertyLayout> { self.graph.as_deref().map(GraphProgram::property_layout) }
    pub fn default_custom_params(&self) -> [[f32; 4]; 4] {
        self.property_layout().map_or([[0.0; 4]; 4], PropertyLayout::pack_defaults)
    }
    pub fn stats(&self) -> Option<CompileStats> { self.graph.as_deref().map(GraphProgram::stats) }
}

fn extract_properties(source: &str) -> Vec<GraphProperty> {
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let Some(first) = text.lines().next() else { return Vec::new(); };
    let Some(rest) = first.strip_prefix("// me-surface-graph ") else { return Vec::new(); };
    let Some(("v4", json)) = rest.split_once(' ') else { return Vec::new(); };
    serde_json::from_str::<graph::Graph>(json).map_or_else(|_| Vec::new(), |g| g.properties)
}

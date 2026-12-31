//! Validate a portable surface fragment and retain verified graph bindings for PBR.
use super::{graph::{self, Generated, GraphProgram, ResolvedSubGraph, SubGraphResolver}, render_state::RenderState};
use naga::{Binding, Expression, Module, ScalarKind, ShaderStage, Statement, TypeInner, VectorSize};

pub const MAX_BYTES: usize = 16 * 1024;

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
        return Err("Shader source exceeds 16 KiB.".into());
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
        || !f.local_variables.is_empty() || f.expressions.len() + module.global_expressions.len() > 256
        || module.types.len() > 64
        || module.types.iter().any(|(_, ty)| !matches!(ty.inner, TypeInner::Scalar(_) | TypeInner::Vector { .. }))
        || !f.body.iter().all(|stmt| matches!(stmt, Statement::Emit(_) | Statement::Return { .. }))
    {
        return Err("Surface shaders permit at most 256 scalar/vector expressions and let values. Resources, var, calls and control flow are unavailable.".into());
    }
    if !f.expressions.iter().chain(module.global_expressions.iter()).all(|(_, expression)| {
        matches!(expression, Expression::Literal(_) | Expression::Constant(_) | Expression::ZeroValue(_)
            | Expression::Compose { .. } | Expression::AccessIndex { .. } | Expression::Splat { .. }
            | Expression::Swizzle { .. } | Expression::FunctionArgument(_) | Expression::Unary { .. }
            | Expression::Binary { .. } | Expression::Select { .. } | Expression::Relational { .. }
            | Expression::Math { .. } | Expression::As { .. })
    }) {
        return Err("Surface shaders permit only scalar and vector value expressions.".into());
    }
    validator().validate(&module).map_err(|error| error.emit_to_string(source))?;
    Ok(module)
}

fn validator() -> naga::valid::Validator {
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
}

pub struct Program {
    hook: String,
    key: [u8; 32],
    graph: Option<Box<GraphProgram>>,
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
        let mut module = parse(parse_src)?;
        let mut function = module.entry_points.remove(0).function;
        function.name = Some("me_surface_tint".into());
        function.arguments[0].binding = None;
        function.result.as_mut().expect("validated color output").binding = None;
        for (handle, value) in module.constants.iter_mut() {
            value.name = Some(format!("me_surface_constant_{}", handle.index()));
        }
        module.functions.append(function, naga::Span::UNDEFINED);
        let info = validator().validate(&module).map_err(|error| error.to_string())?;
        let hook = naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty()).map_err(|error| error.to_string())?;
        // The same WGSL without a graph marker is a manual tint, with no material bindings.
        let (key, graph, render_state) = match generated {
            Some(Generated { body, plan, render_state, .. }) => {
                let base_key = match &plan {
                    Some(_) => blake3::derive_key("MEgine surface graph v2", body.as_bytes()),
                    None => *blake3::hash(hook.as_bytes()).as_bytes(),
                };
                let key = if render_state.is_default() {
                    base_key
                } else {
                    let mut hasher = blake3::Hasher::new_derive_key("MEgine surface render state v1");
                    hasher.update(&base_key);
                    hasher.update(&render_state.hash_bytes());
                    *hasher.finalize().as_bytes()
                };
                (key, plan.map(Box::new), render_state)
            }
            None => (*blake3::hash(hook.as_bytes()).as_bytes(), None, RenderState::default()),
        };
        Ok(Self { hook, key, graph, render_state })
    }

    pub fn graph(&self) -> Option<&GraphProgram> { self.graph.as_deref() }
    pub fn hook(&self) -> &str { &self.hook }
    pub fn key(&self) -> [u8; 32] { self.key }
    pub fn render_state(&self) -> RenderState { self.render_state }
}

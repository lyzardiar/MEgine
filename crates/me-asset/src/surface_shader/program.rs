//! Validate a portable surface fragment and lower it to a resource-free PBR hook.
use naga::{Binding, Expression, Module, ScalarKind, ShaderStage, Statement, TypeInner, VectorSize};

pub const MAX_BYTES: usize = 16 * 1024;

pub fn validate(source: &str) -> Result<(), String> {
    parse(source).map(drop)
}

/// Share Naga's validation with the preview and allow only a pure UV-to-color function.
fn parse(source: &str) -> Result<Module, String> {
    if source.len() > MAX_BYTES {
        return Err("Shader source exceeds 16 KiB.".into());
    }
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
}

impl Program {
    pub fn compile(source: &str) -> Result<Self, String> {
        let mut module = parse(source)?;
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
        let key = *blake3::hash(hook.as_bytes()).as_bytes();
        Ok(Self { hook, key })
    }

    pub fn hook(&self) -> &str { &self.hook }
    pub fn key(&self) -> [u8; 32] { self.key }
}

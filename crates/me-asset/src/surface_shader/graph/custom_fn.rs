//! Validated, lexically scoped custom WGSL expressions for surface graphs.
use super::Port;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub const MAX_CUSTOM_INPUTS: usize = 6;
pub const MAX_CUSTOM_EXPR_BYTES: usize = 1024;
pub const MAX_CUSTOM_NAME_BYTES: usize = 48;

const RESERVED_PREFIX: &str = "me_cf_";
const KEYWORDS: &[&str] = &[
    "let", "var", "fn", "return", "if", "else", "for", "while", "loop", "struct",
    "true", "false", "switch", "case", "default", "break", "continue", "discard",
    "const", "override", "alias", "continuing", "enable", "diagnostic", "requires",
    "f32", "f16", "i32", "u32", "bool", "vec2", "vec3", "vec4", "vec2f", "vec3f",
    "vec4f", "vec2i", "vec3i", "vec4i", "vec2u", "vec3u", "vec4u", "mat2x2",
    "mat2x3", "mat2x4", "mat3x2", "mat3x3", "mat3x4", "mat4x2", "mat4x3", "mat4x4",
    "array", "ptr", "atomic", "texture_2d", "sampler", "void", "self", "super", "type",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomPort {
    pub name: String,
    pub port: Port,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomFunctionSpec {
    pub name: String,
    #[serde(default)]
    pub inputs: Vec<CustomPort>,
    pub output: Port,
    pub expr: String,
}

impl CustomFunctionSpec {
    pub fn default_preset() -> Self {
        Self {
            name: "Custom".into(),
            inputs: vec![
                CustomPort { name: "a".into(), port: Port::Float },
                CustomPort { name: "b".into(), port: Port::Float },
            ],
            output: Port::Float,
            expr: "a + b".into(),
        }
    }

    pub fn remap_preset() -> Self {
        Self {
            name: "Remap".into(),
            inputs: vec![
                CustomPort { name: "v".into(), port: Port::Float },
                CustomPort { name: "in_min".into(), port: Port::Float },
                CustomPort { name: "in_max".into(), port: Port::Float },
                CustomPort { name: "out_min".into(), port: Port::Float },
                CustomPort { name: "out_max".into(), port: Port::Float },
            ],
            output: Port::Float,
            expr: "let t = clamp((v - in_min) / max(in_max - in_min, 0.0001), 0.0, 1.0);\nmix(out_min, out_max, t)".into(),
        }
    }

    pub fn posterize_preset() -> Self {
        Self {
            name: "Posterize".into(),
            inputs: vec![
                CustomPort { name: "color".into(), port: Port::Rgb },
                CustomPort { name: "steps".into(), port: Port::Float },
            ],
            output: Port::Rgb,
            expr: "let s = max(steps, 1.0);\nfloor(color * s) / s".into(),
        }
    }

    pub fn grayscale_preset() -> Self {
        Self {
            name: "Grayscale".into(),
            inputs: vec![CustomPort { name: "color".into(), port: Port::Rgb }],
            output: Port::Float,
            expr: "dot(color, vec3<f32>(0.2126, 0.7152, 0.0722))".into(),
        }
    }
}

struct ParsedBody {
    lets: Vec<(String, Option<String>, String)>,
    tail: String,
}

pub(super) fn validate_spec(spec: &CustomFunctionSpec, node_id: u32) -> Result<(), String> {
    let body = parse_and_check_spec(spec, node_id)?;
    let name = spec.name.trim();
    let mut wrapped = String::from("@fragment fn fs_custom(@location(2) me_cf_uv: vec2<f32>) -> @location(0) vec4<f32> {\n");
    for input in &spec.inputs {
        let dummy = match input.port {
            Port::Float => "me_cf_uv.x",
            Port::Vec2 => "me_cf_uv",
            Port::Rgb => "vec3<f32>(me_cf_uv, 0.5)",
            Port::Vec4 => "vec4<f32>(me_cf_uv, 0.5, 1.0)",
            Port::Bool => "(me_cf_uv.x > 0.5)",
        };
        writeln!(wrapped, "    let {}: {} = {};", input.name, input.port.wgsl_type(), dummy).unwrap();
    }
    for (local, ty, rhs) in &body.lets {
        match ty {
            Some(ty) => writeln!(wrapped, "    let {local}: {ty} = {rhs};").unwrap(),
            None => writeln!(wrapped, "    let {local} = {rhs};").unwrap(),
        }
    }
    let out_vec3 = match spec.output {
        Port::Float => "vec3<f32>(me_cf_out)",
        Port::Vec2 => "vec3<f32>(me_cf_out, 0.0)",
        Port::Rgb => "me_cf_out",
        Port::Vec4 => "me_cf_out.xyz",
        Port::Bool => "vec3<f32>(select(0.0, 1.0, me_cf_out))",
    };
    writeln!(wrapped, "    let me_cf_out: {} = ({});", spec.output.wgsl_type(), body.tail).unwrap();
    writeln!(wrapped, "    return vec4<f32>({out_vec3}, 1.0);\n}}").unwrap();
    crate::surface_shader::program::parse_fragment_module(&wrapped)
        .map_err(|detail| format!("Custom node {node_id} ({name}) error: {detail}"))?;
    Ok(())
}

pub(super) fn emit_custom(
    spec: &CustomFunctionSpec,
    node_id: u32,
    scope: &str,
    bound_inputs: &[&str],
    code: &mut String,
) -> Result<String, String> {
    let body = parse_and_check_spec(spec, node_id)?;
    let mut mapping = BTreeMap::<String, String>::new();
    for (i, input) in spec.inputs.iter().enumerate() {
        let var = format!("{scope}mg{node_id}_i{i}");
        writeln!(code, "    let {var}: {} = {};", input.port.wgsl_type(), bound_inputs[i]).unwrap();
        mapping.insert(input.name.clone(), var);
    }
    for (k, (local, ty, rhs)) in body.lets.iter().enumerate() {
        let renamed_rhs = rename_identifiers(rhs, &mapping);
        let var = format!("{scope}mg{node_id}_l{k}");
        match ty {
            Some(ty) => writeln!(code, "    let {var}: {ty} = {renamed_rhs};").unwrap(),
            None => writeln!(code, "    let {var} = {renamed_rhs};").unwrap(),
        }
        mapping.insert(local.clone(), var);
    }
    Ok(format!("({})", rename_identifiers(&body.tail, &mapping)))
}

fn parse_and_check_spec(spec: &CustomFunctionSpec, node_id: u32) -> Result<ParsedBody, String> {
    let name = spec.name.trim();
    if name.is_empty() || name.len() > MAX_CUSTOM_NAME_BYTES || name.chars().any(char::is_control)
        || name.to_ascii_lowercase().contains("me-surface-graph")
    {
        return Err(format!("Custom node {node_id} has an invalid name."));
    }
    if spec.inputs.len() > MAX_CUSTOM_INPUTS {
        return Err(format!("Custom node {node_id} ({name}) permits at most {MAX_CUSTOM_INPUTS} inputs."));
    }
    let mut seen = BTreeSet::new();
    for input in &spec.inputs {
        check_ident(&input.name).map_err(|err| format!("Custom node {node_id} ({name}) input '{}': {err}", input.name))?;
        if !seen.insert(input.name.as_str()) {
            return Err(format!("Custom node {node_id} ({name}) has duplicate input '{}'.", input.name));
        }
    }
    if spec.expr.trim().is_empty() || spec.expr.len() > MAX_CUSTOM_EXPR_BYTES
        || spec.expr.to_ascii_lowercase().contains("me-surface-graph")
        || spec.expr.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(format!("Custom node {node_id} ({name}) has an invalid or oversized expression."));
    }
    let normalized = spec.expr.replace("\r\n", "\n").replace('\r', "\n");
    let stripped = strip_comments(&normalized).map_err(|err| format!("Custom node {node_id} ({name}) error: {err}"))?;
    let mut parts: Vec<&str> = stripped.split(';').map(str::trim).collect();
    while parts.last().is_some_and(|s| s.is_empty()) {
        parts.pop();
    }
    let tail = parts.pop().filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Custom node {node_id} ({name}) error: missing result expression."))?;
    if starts_with_let(tail) {
        return Err(format!("Custom node {node_id} ({name}) error: expression must end with a result value, not a let statement."));
    }
    let mut lets = Vec::with_capacity(parts.len());
    for stmt in parts {
        let rest = stmt.strip_prefix("let").filter(|s| s.starts_with(char::is_whitespace)).map(str::trim_start)
            .ok_or_else(|| format!("Custom node {node_id} ({name}) error: expected 'let <name> = <expr>;' before the result."))?;
        let (lhs, rhs) = rest.split_once('=')
            .ok_or_else(|| format!("Custom node {node_id} ({name}) error: expected '=' in let statement."))?;
        let (local, ty) = match lhs.split_once(':') {
            Some((id, ty)) => {
                let ty = ty.trim();
                if ty.is_empty() { return Err(format!("Custom node {node_id} ({name}) error: empty type annotation.")); }
                check_no_reserved_prefix(ty, node_id, name)?;
                (id.trim(), Some(ty.to_owned()))
            }
            None => (lhs.trim(), None),
        };
        check_ident(local).map_err(|err| format!("Custom node {node_id} ({name}) local '{local}': {err}"))?;
        if !seen.insert(local) {
            return Err(format!("Custom node {node_id} ({name}) local '{local}' shadows an input or existing variable."));
        }
        let rhs = rhs.trim();
        if rhs.is_empty() { return Err(format!("Custom node {node_id} ({name}) error: empty initializer for '{local}'.")); }
        check_no_reserved_prefix(rhs, node_id, name)?;
        lets.push((local.to_owned(), ty, rhs.to_owned()));
    }
    check_no_reserved_prefix(tail, node_id, name)?;
    Ok(ParsedBody { lets, tail: tail.to_owned() })
}

fn starts_with_let(s: &str) -> bool {
    s.strip_prefix("let").is_some_and(|rest| rest.starts_with(char::is_whitespace))
}

fn check_ident(id: &str) -> Result<(), &'static str> {
    let bytes = id.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 { return Err("identifier must be 1..=32 bytes."); }
    if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') || !bytes[1..].iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_') {
        return Err("invalid WGSL identifier.");
    }
    if id.starts_with(RESERVED_PREFIX) { return Err("prefix 'me_cf_' is reserved."); }
    if KEYWORDS.contains(&id) { return Err("identifier is a reserved WGSL keyword or type."); }
    Ok(())
}

fn strip_comments(src: &str) -> Result<String, &'static str> {
    let b = src.as_bytes();
    let (mut i, mut depth, mut out) = (0, 0usize, String::with_capacity(src.len()));
    while i < b.len() {
        if depth == 0 && b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            while i < b.len() && b[i] != b'\n' { i += 1; }
        } else if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            depth += 1;
            i += 2;
        } else if depth > 0 && b[i] == b'*' && i + 1 < b.len() && b[i + 1] == b'/' {
            depth -= 1;
            i += 2;
            if depth == 0 { out.push(' '); }
        } else if depth > 0 {
            i += 1;
        } else {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    if depth != 0 { return Err("unclosed block comment."); }
    Ok(out)
}

fn scan_wgsl<F: FnMut(&str, bool)>(src: &str, mut on_ident: F) {
    let b = src.as_bytes();
    let (mut i, mut prev_dot) = (0, false);
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            if b[i] == b'0' && i + 1 < b.len() && matches!(b[i + 1], b'x' | b'X') {
                i += 2;
                while i < b.len() && b[i].is_ascii_hexdigit() { i += 1; }
                if i < b.len() && b[i] == b'.' {
                    i += 1;
                    while i < b.len() && b[i].is_ascii_hexdigit() { i += 1; }
                }
                if i < b.len() && matches!(b[i], b'p' | b'P') {
                    i += 1;
                    if i < b.len() && matches!(b[i], b'+' | b'-') { i += 1; }
                    while i < b.len() && b[i].is_ascii_digit() { i += 1; }
                }
            } else {
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') { i += 1; }
                if i < b.len() && matches!(b[i], b'e' | b'E') {
                    i += 1;
                    if i < b.len() && matches!(b[i], b'+' | b'-') { i += 1; }
                    while i < b.len() && b[i].is_ascii_digit() { i += 1; }
                }
            }
            if i < b.len() && matches!(b[i], b'f' | b'h' | b'u' | b'i') { i += 1; }
            on_ident(&src[start..i], true);
            prev_dot = false;
        } else if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') { i += 1; }
            on_ident(&src[start..i], prev_dot);
            prev_dot = false;
        } else {
            let ch = src[i..].chars().next().unwrap();
            if ch == '.' { prev_dot = true; } else if !ch.is_ascii_whitespace() { prev_dot = false; }
            on_ident(&src[i..i + ch.len_utf8()], true);
            i += ch.len_utf8();
        }
    }
}

fn check_no_reserved_prefix(src: &str, node_id: u32, name: &str) -> Result<(), String> {
    let mut bad = None;
    scan_wgsl(src, |tok, is_member| {
        if bad.is_none() && !is_member && (tok == "me_cf_uv" || tok == "me_cf_out" || tok.starts_with(RESERVED_PREFIX)) {
            bad = Some(tok.to_owned());
        }
    });
    match bad {
        Some(tok) => Err(format!("Custom node {node_id} ({name}) error: identifier '{tok}' is reserved.")),
        None => Ok(()),
    }
}

fn rename_identifiers(src: &str, mapping: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(src.len());
    scan_wgsl(src, |tok, is_member| {
        if !is_member && let Some(mapped) = mapping.get(tok) {
            out.push_str(mapped);
        } else {
            out.push_str(tok);
        }
    });
    out
}

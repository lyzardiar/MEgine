//! Compile a restricted watch expression. All property reads and coercions are mediated.

use crate::debug_rewrite::{children, parse};
use tree_sitter::Node;

pub(crate) const HOST_READ_ONLY: &str = "Error: World mutation is disabled during debugger evaluation";

pub(crate) fn compile(input: &str) -> Result<String, &'static str> {
    if input.len() > 16 * 1024 { return Err("Debugger expression is too long"); }
    let expression = format!("({input}\n)");
    let source = if parse(&expression).is_some() { expression } else { format!("(()=>{{{input}\n}})()") };
    let tree = parse(&source).ok_or("Expected a debugger expression")?;
    let mut statements = children(tree.root_node());
    let statement = statements.next().filter(|node| node.kind() == "expression_statement").ok_or("Expected a debugger expression")?;
    if statements.next().is_some() { return Err("Expected a single debugger expression"); }
    let node = children(statement).next().ok_or("Expected a debugger expression")?;
    let mut out = String::from("(r,p,o)=>(");
    emit(node, &source, &mut out, 0)?;
    out.push(')');
    Ok(out)
}

fn emit(node: Node<'_>, source: &str, out: &mut String, depth: usize) -> Result<(), &'static str> {
    if depth > 128 { return Err("Debugger expression is too deeply nested"); }
    let kind = node.kind();
    let text = &source[node.byte_range()];
    let next = |node, out: &mut String| emit(node, source, out, depth + 1);
    let need = |field| node.child_by_field_name(field).ok_or("Incomplete debugger expression");
    match kind {
        "number" | "string" | "true" | "false" | "null" => out.push_str(text),
        "this" | "identifier" | "undefined" if !text.contains('\\') => out.push_str(&format!("r({text:?})")),
        "parenthesized_expression" => {
            out.push('(');
            next(children(node).next().ok_or("Empty expression")?, out)?;
            out.push(')');
        }
        "member_expression" | "subscript_expression" => {
            if node.child_by_field_name("optional_chain").is_some() { return Err("Optional chaining is unavailable in debugger evaluation"); }
            out.push_str("p(");
            next(need("object")?, out)?;
            out.push(',');
            if kind == "member_expression" {
                let key = need("property")?;
                let name = &source[key.byte_range()];
                if key.kind() != "property_identifier" || name.contains('\\') { return Err("Unsupported debugger property"); }
                out.push_str(&format!("{name:?}"));
            } else {
                next(need("index")?, out)?;
            }
            out.push(')');
        }
        "unary_expression" => {
            let op = &source[need("operator")?.byte_range()];
            if !matches!(op, "!" | "typeof" | "void" | "+" | "-" | "~") { return Err("Debugger evaluation is read-only"); }
            out.push_str(op);
            out.push(' ');
            let scalar = matches!(op, "+" | "-" | "~");
            if scalar { out.push_str("o("); }
            next(need("argument")?, out)?;
            if scalar { out.push(')'); }
        }
        "binary_expression" => {
            let op = &source[need("operator")?.byte_range()];
            let scalar = match op {
                "===" | "!==" | "&&" | "||" | "??" => false,
                "+" | "-" | "*" | "/" | "%" | "**" | "==" | "!=" | "<" | "<=" | ">" | ">=" | "<<" | ">>" | ">>>" | "&" | "|" | "^" => true,
                _ => return Err("Unsupported debugger operator"),
            };
            out.push('(');
            if scalar { out.push_str("o("); }
            next(need("left")?, out)?;
            if scalar { out.push(')'); }
            out.push_str(op);
            if scalar { out.push_str("o("); }
            next(need("right")?, out)?;
            if scalar { out.push(')'); }
            out.push(')');
        }
        "ternary_expression" => {
            out.push('(');
            next(need("condition")?, out)?;
            out.push('?');
            next(need("consequence")?, out)?;
            out.push(':');
            next(need("alternative")?, out)?;
            out.push(')');
        }
        "call_expression" => {
            let function = unparen(need("function")?);
            let method = match function.kind() {
                "member_expression" => function.child_by_field_name("property").map(|key| &source[key.byte_range()]),
                "subscript_expression" => function.child_by_field_name("index").filter(|key| key.kind() == "string")
                    .map(|key| &source[key.start_byte() + 1..key.end_byte() - 1]),
                _ => None,
            };
            if method.is_some_and(is_host_write) { return Err(HOST_READ_ONLY); }
            let args = need("arguments")?;
            if function.kind() != "arrow_function" || children(args).next().is_some()
                || function.child_by_field_name("parameters").is_none_or(|params| children(params).next().is_some())
                || function.child(0).is_some_and(|child| child.kind() == "async") {
                return Err("Function calls are disabled during debugger evaluation");
            }
            // Only a fresh zero-argument IIFE with a checked body may run.
            let body = function.child_by_field_name("body").ok_or("Expected an inline function body")?;
            out.push_str("(()=>");
            if body.kind() == "statement_block" { emit_block(body, source, out, depth + 1)?; } else { next(body, out)?; }
            out.push_str(")()");
        }
        _ => return Err("Debugger evaluation is read-only or the expression is unsupported"),
    }
    Ok(())
}

fn emit_block(block: Node<'_>, source: &str, out: &mut String, depth: usize) -> Result<(), &'static str> {
    if depth > 128 { return Err("Debugger expression is too deeply nested"); }
    out.push('{');
    for node in children(block) {
        match node.kind() {
            "while_statement" => {
                let condition = node.child_by_field_name("condition").ok_or("Expected a loop condition")?;
                let body = node.child_by_field_name("body").filter(|body| body.kind() == "statement_block").ok_or("Expected a loop block")?;
                out.push_str("while(");
                emit(condition, source, out, depth + 1)?;
                out.push(')');
                emit_block(body, source, out, depth + 1)?;
            }
            "return_statement" | "expression_statement" => {
                if node.kind() == "return_statement" { out.push_str("return "); }
                if let Some(expr) = children(node).next() { emit(expr, source, out, depth + 1)?; }
                out.push(';');
            }
            "empty_statement" => {}
            _ => return Err("Debugger evaluation is read-only"),
        }
    }
    out.push('}');
    Ok(())
}

fn unparen(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let Some(child) = children(node).next() else { break; };
        node = child;
    }
    node
}

fn is_host_write(name: &str) -> bool {
    matches!(name, "setPosition" | "setAnchoredPosition" | "setRectRotation" | "setFixedRect" | "setSpotLight" | "setLightSpotAngles2D" | "setLightShadowSoftness2D" | "setLightHeight2D" | "requestReflectionProbeRender" | "setTransform" | "setText" | "setActive" | "setSpriteOrder"
        | "setSliderValue" | "setToggleOn" | "setDropdownValue" | "setDropdownOptions" | "setSpriteColor" | "info" | "warn" | "error")
}

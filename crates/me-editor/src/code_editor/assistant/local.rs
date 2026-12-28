//! Bounded, deterministic responses for the code editor's local commands.
mod formatting;

use self::formatting::{Source, json_format};

const LIMIT: usize = 128 * 1024;
const HOOKS: &[(&str, &str)] = &[
    ("onAwake", "initialize the behaviour"),
    ("onEnable", "react to activation"),
    ("onStart", "run first-start setup"),
    ("onUpdate", "run work on variable frame steps"),
    ("onFixedUpdate", "run work on fixed simulation steps"),
    ("onDisable", "react to deactivation"),
    ("onDestroy", "release behaviour resources"),
    ("onCanvasClick", "handle a Canvas click"),
    ("onCanvasAction", "handle a Canvas action"),
];

pub(super) fn respond(command: &str, source: &str, ext: &str) -> (String, Option<String>) {
    let language = match ext {
        "js" | "mjs" => "JavaScript",
        "ts" => "TypeScript",
        "rs" => "Rust",
        "wgsl" => "WGSL",
        "json" => "JSON",
        "ron" => "RON",
        "md" => "Markdown",
        _ => "Plain text",
    };
    if source.len() > LIMIT { return (format!("{language} · Local commands accept up to {} KiB of text.", LIMIT / 1024), None); }
    let lines = source.lines().count();
    let summary = format!("{language} · {lines} lines · {} bytes", source.len());
    if ext == "json" { return json_response(command, source, &summary); }

    let syntax = Source::scan(source, ext);
    let trailing = || syntax.trim(source, ext);
    match command {
        "/explain" if matches!(ext, "ts" | "js" | "mjs") => (explain_script(summary, &syntax.mask), None),
        "/explain" => {
            let purpose = match ext {
                "rs" => "Rust source. Review item declarations and imports for the file's structure.",
                "wgsl" => "WGSL shader source. Entry points use @vertex, @fragment, or @compute.",
                "ron" => "RON project data. Named fields and nested values describe the serialized data.",
                "md" => "Markdown document. Headings, lists, and fenced blocks structure the text.",
                _ => "Available local checks cover file structure and trailing whitespace.",
            };
            (format!("{summary}\n{purpose}"), None)
        }
        "/review" => {
            let mut findings = Vec::new();
            let code = matches!(ext, "js" | "mjs" | "ts" | "rs" | "wgsl" | "ron");
            if code && let Some(line) = conflict(&syntax.mask) {
                findings.push(format!("Merge conflict markers start on line {line}."));
            }
            let (count, _) = trailing();
            if count > 0 { findings.push(format!("{count} lines have removable trailing spaces or tabs.")); }
            if findings.is_empty() {
                let status = if code { "Local checks found no merge marker sequence or removable trailing whitespace." }
                    else if ext == "md" { "Markdown spacing is preserved." } else { "No removable trailing whitespace found." };
                findings.push(status.into());
            }
            (format!("{summary}\n{}", findings.join("\n")), None)
        }
        "/fix" => {
            let (count, replacement) = trailing();
            if count == 0 {
                let status = if ext == "md" { "Markdown spacing is preserved." } else { "No removable trailing whitespace found." };
                (format!("{summary}\n{status}"), None)
            } else {
                (format!("{summary}\nProposed trimming trailing spaces or tabs on {count} lines."), Some(replacement))
            }
        }
        _ => ("Local commands are /explain, /review, and /fix.".into(), None),
    }
}

fn json_response(command: &str, source: &str, summary: &str) -> (String, Option<String>) {
    if let Err(error) = serde_json::from_str::<serde::de::IgnoredAny>(source) {
        return (format!("{summary}\n{error}"), None);
    }
    match command {
        "/explain" => {
            let shape = match source.trim_start().as_bytes().first() { Some(b'{') => "object", Some(b'[') => "array", _ => "scalar value" };
            (format!("{summary}\nValid JSON with a top-level {shape}."), None)
        }
        "/review" => (format!("{summary}\nJSON syntax is valid."), None),
        "/fix" => {
            let Some(replacement) = json_format(source) else {
                return (format!("{summary}\nJSON is valid. Its nesting or formatted size exceeds the local editing limit."), None);
            };
            if replacement == source { (format!("{summary}\nJSON spacing already matches the local formatter."), None) }
            else { (format!("{summary}\nProposed JSON formatting with unchanged values and key order."), Some(replacement)) }
        }
        _ => ("Local commands are /explain, /review, and /fix.".into(), None),
    }
}

fn conflict(code: &str) -> Option<usize> {
    let mut start = None;
    let mut divider = false;
    for (index, line) in code.lines().enumerate() {
        if line.starts_with("<<<<<<< ") { start = Some(index + 1); divider = false; }
        else if line.trim_end() == "=======" { divider = true; }
        else if line.starts_with(">>>>>>> ") && divider && start.is_some() { return start; }
    }
    None
}

fn explain_script(mut summary: String, code: &str) -> String {
    let tokens = formatting::script_tokens(code);
    let Some(default) = tokens.windows(3).position(|window| window == ["export", "default", "{"]) else {
        if tokens.windows(2).any(|window| window == ["export", "default"]) { summary.push_str("\nThe script has a default export."); }
        else { summary.push_str("\nUse an export default object to author an MEngine behaviour."); }
        return summary;
    };
    summary.push_str("\nThe default export is an object.");
    let body = &tokens[default + 3..];
    let mut depth = 1;
    let mut fields = false;
    let mut hooks = Vec::new();
    for (index, token) in body.iter().enumerate() {
        if depth == 1 && (index == 0 || body[index - 1] == ",") {
            let separator = body.get(index + 1).copied().unwrap_or("");
            if *token == "fields" && separator == ":" { fields = true; }
            if matches!(separator, "(" | ":") && let Some((hook, tip)) = HOOKS.iter().find(|(hook, _)| hook == token) && !hooks.contains(hook) {
                hooks.push(*hook);
                summary.push_str(&format!("\n{hook} · {tip}."));
            }
        }
        match *token {
            "{" | "[" | "(" => depth += 1,
            "}" | "]" | ")" => depth -= 1,
            _ => {}
        }
        if depth <= 0 { break; }
    }
    if fields { summary.push_str("\nThe fields property defines settings for the Inspector."); }
    if hooks.is_empty() { summary.push_str("\nAdd onStart(ctx) for first-start setup or onUpdate(ctx, dt) for frame work."); }
    summary
}

#[cfg(test)]
mod tests;

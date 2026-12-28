use super::*;

#[test]
fn explanation_describes_lifecycle_properties_in_the_default_object() {
    let source = "// export default { onDestroy(ctx) {} }\nexport default { fields: { speed: 2 }, onStart(ctx) {}, onUpdate(ctx, dt) { const fake = 'onDestroy(ctx)'; } }";
    let (reply, replacement) = respond("/explain", source, "ts");
    assert!(reply.contains("TypeScript · 2 lines"));
    assert!(reply.contains("onStart · run first-start setup"));
    assert!(reply.contains("onUpdate · run work on variable frame steps"));
    assert!(reply.contains("Inspector"));
    assert!(!reply.contains("onDestroy"));
    assert!(replacement.is_none());
}

#[test]
fn review_reports_complete_merge_markers_but_ignores_markers_in_templates() {
    let source = "const example = `\n<<<<<<< HEAD\n=======\n>>>>>>> A\n`;\n<<<<<<< HEAD\nhello()\n=======\nworld()\n>>>>>>> mode\n";
    let (reply, replacement) = respond("/review", source, "js");
    assert!(reply.contains("Merge conflict markers start on line 6"));
    assert!(replacement.is_none());
    assert!(respond("/review", "=======\n", "js").0.contains("no merge marker sequence"));
}

#[test]
fn source_trimming_preserves_literals_line_endings_and_final_newline_state() {
    let source = "const label = `heading  \r\n中间\t\r\n`;  \r\nconst speed = 2; \t";
    let (reply, replacement) = respond("/fix", source, "ts");
    assert!(reply.contains("2 lines"));
    assert_eq!(replacement.as_deref(), Some("const label = `heading  \r\n中间\t\r\n`;\r\nconst speed = 2;"));
    let rust = "let source = r#\"raw  \nvalue \t\"#; \t\n";
    assert_eq!(respond("/fix", rust, "rs").1.as_deref(), Some("let source = r#\"raw  \nvalue \t\"#;\n"));
    let nested = "const outer = `a${`nested  \n`}`;  ";
    assert_eq!(respond("/fix", nested, "js").1.as_deref(), Some("const outer = `a${`nested  \n`}`;"));
    assert!(respond("/fix", "/// Keep the hard line break.  \n", "rs").1.is_none());
    assert!(respond("/fix", "Hard break  \n", "md").1.is_none());
}

#[test]
fn json_fixes_keep_order_duplicates_tokens_and_line_endings() {
    let source = "{\"z\": -0, \"a\": 1E+20,\"a\": \"escaped\\\"  text\", \"e\": {}, \"n\": [true,null]}\r\n";
    let expected = "{\r\n  \"z\": -0,\r\n  \"a\": 1E+20,\r\n  \"a\": \"escaped\\\"  text\",\r\n  \"e\": {},\r\n  \"n\": [\r\n    true,\r\n    null\r\n  ]\r\n}\r\n";
    assert_eq!(respond("/fix", source, "json").1.as_deref(), Some(expected));
    assert!(respond("/fix", expected, "json").1.is_none());
    assert_eq!(respond("/fix", "[ 1 ]", "json").1.as_deref(), Some("[\n  1\n]"));
    assert!(respond("/fix", "{\"bad\": 1,}", "json").1.is_none());
    assert!(respond("/review", "[1,]", "json").0.contains("line 1"));
}

#[test]
fn limits_apply_to_source_input_and_json_depth() {
    let source = "x".repeat(LIMIT + 1);
    assert!(respond("/fix", &source, "ts").1.is_none());
    let deep = format!("{}0{}", "[".repeat(65), "]".repeat(65));
    assert!(respond("/fix", &deep, "json").1.is_none());
}

use super::*;

fn pick(text: &str, ext: &str, label: &str) -> Item {
    let caret = text.find('|').unwrap();
    let text = text.replacen('|', "", 1);
    complete(&text, caret, ext, false).into_iter().find(|item| item.label == label).unwrap_or_else(|| panic!("missing {label} in {text}"))
}

#[test]
fn completion_uses_real_hosts_and_nested_signatures() {
    let item = pick("ctx?.input.isActionP|", "js", "isActionPressed");
    assert!(item.detail.contains("actionId: string"));
    assert_eq!(item.insert, "isActionPressed()");
    assert_eq!(item.cursor, "isActionPressed(".len());
    assert_eq!(pick("ME.storage.setI|tem('key', 'value')", "ts", "setItem").insert, "setItem");
    assert_eq!(pick("ctx.time.el|", "ts", "elapsed").insert, "elapsed");
    assert_eq!(pick("const host: ScriptGlobalHostApi = ME; host.rayc|", "ts", "raycast3D").insert, "raycast3D()");
    assert_eq!(pick("export default { onUpdate(engine, dt) { engine.audio.| } }", "js", "playOneShot2D").insert, "playOneShot2D()");
    assert_eq!(pick("let input = ME.input; input.isActionP|", "js", "isActionPressed").insert, "isActionPressed()");
    assert_eq!(pick("function update(engine: ScriptContext): void { engine.audio.playO| }", "ts", "playOneShot2D").insert, "playOneShot2D()");
    assert!(complete("other.", "other.".len(), "js", true).is_empty());
}

#[test]
fn completion_replaces_whole_utf8_word_and_preserves_snippet_caret() {
    let text = "const 角色速度 = 1; 角色x;";
    let start = text.rfind("角色").unwrap();
    let caret = start + "角色".len();
    let item = complete(text, caret, "js", false).into_iter().find(|item| item.label == "角色速度").unwrap();
    assert_eq!(&text[item.range], "角色x");
    assert_eq!(item.cursor, "角色速度".len());
    assert!(complete(text, start + 1, "js", true).is_empty());

    let hook = pick("export default {\n  onUp|\n};", "ts", "onUpdate");
    assert!(hook.insert.starts_with("onUpdate(ctx, dt) {\n    "));
    assert!(hook.insert[hook.cursor..].starts_with('\n'));
    assert!(complete("", 0, "js", false).is_empty());
    assert!(complete("", 0, "js", true).iter().any(|item| item.label == "behaviour"));
}

#[test]
fn completion_is_quiet_in_comments_strings_and_template_literals() {
    for prefix in ["// ctx.", "/* line\nctx.", "'ctx.", "\"ctx.", "`ctx."] {
        let text = format!("{prefix}look");
        assert!(complete(&text, prefix.len(), "ts", true).is_empty(), "{text}");
    }
    assert_eq!(pick("/* example */ ctx.setDest|", "ts", "setDestination").insert, "setDestination()");
}

#[test]
fn definition_resolves_same_file_shadowing_parameters_and_fields() {
    let source = "let 值 = 1; function f(参数) { let 值 = 参数; return 值; }\n值;";
    let parameter_use = source.rfind("参数").unwrap();
    assert_eq!(definition(source, parameter_use), source.find("参数"));
    assert_eq!(definition(source, source.find("return 值").unwrap() + "return ".len()), source.rfind("let 值").map(|p| p + 4));
    assert_eq!(definition(source, source.rfind("值").unwrap()), source.find("值"));

    let source = "const local = { speed: 1 }; local.speed; export default { fields: { enabled: true }, onStart(ctx) { this.enabled; } };";
    assert_eq!(definition(source, source.rfind("speed").unwrap()), source.find("speed"));
    assert_eq!(definition(source, source.rfind("enabled").unwrap()), source.find("enabled"));
    assert!(definition("const name = 1; 'name';", 18).is_none());
}

#[test]
fn highlight_reports_ordered_non_overlapping_utf8_ranges() {
    let line = "const 中文: EntityId = locate(0x2a, 1.25e-2, '字'); // 注释";
    let spans = highlight(line, "ts");
    assert!(spans.windows(2).all(|pair| pair[0].0.end <= pair[1].0.start));
    let hits: Vec<_> = spans.into_iter().map(|(range, kind)| (&line[range], kind)).collect();
    assert_eq!(hits, [
        ("const", Token::Keyword), ("EntityId", Token::Type), ("locate", Token::Function),
        ("0x2a", Token::Number), ("1.25e-2", Token::Number), ("'字'", Token::String), ("// 注释", Token::Comment),
    ]);
    assert!(highlight("A plain README", "md").is_empty());
}

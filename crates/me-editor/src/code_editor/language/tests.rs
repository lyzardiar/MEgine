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
fn completion_sdk_asset_reader_methods_and_request_handle() {
    assert_eq!(pick("ctx.as|", "js", "assets").detail, "assets: ScriptAssetReader");
    let reference = pick("ctx.assets.readJ|", "js", "readJson");
    assert_eq!(reference.insert, "readJson()");
    assert_eq!(reference.cursor, "readJson(".len());
    assert_eq!(reference.detail, "readJson(reference: string, handlers?: ScriptAssetHandlers<ScriptAssetJson>): ScriptAssetRequest");
    let text = pick("function update(host: ScriptContext) { host.assets.readT|ext('data'); }", "ts", "readText");
    assert_eq!(text.insert, "readText");
    assert_eq!(text.detail, "readText(reference: string, handlers?: ScriptAssetHandlers<string>): ScriptAssetRequest");
    for (source, ext) in [
        ("const request = ctx.assets.readJson('data'); request.can|", "js"),
        ("export default { onUpdate(host) { const request = host.assets.readText('data', { onComplete(ctx) {} }); request.can|(); } }", "js"),
        ("function update(reader: ScriptAssetReader) { const request = reader.readText('data'); request.can| }", "ts"),
        ("const request: ScriptAssetRequest = getRequest(); request.can|", "ts"),
    ] {
        let cancel = pick(source, ext, "cancel");
        assert_eq!(cancel.detail, "cancel(): boolean");
        assert_eq!(cancel.insert, if source.contains("|(") { "cancel" } else { "cancel()" });
    }
    for text in [
        "ME.assets.read",
        "const ctx = { assets: {} }; ctx.assets.read",
        "const ctx = { assets: {} }; const request = ctx.assets.readText('data'); request.can",
        "const request = ctx.assets.readText('data').other; request.can",
    ] {
        assert!(complete(text, text.len(), "js", false).into_iter().all(|item| !matches!(item.label.as_str(), "readJson" | "readText" | "cancel")));
    }
}

#[test]
fn completion_sdk_components_resolves_class_members_and_generic_calls() {
    let plain = "import { Behaviour } from '@mengine/sdk'; export default class Actor extends Behaviour { onStart() { ";
    let aliased = "import { Behaviour as Base } from '@mengine/sdk'; @component export default class Actor extends Base { onStart() { ";
    let complete_class = |prefix, fragment, label, ext| pick(&format!("{prefix}{fragment} }} }}"), ext, label);
    assert_eq!(complete_class(plain, "this.ga|", "gameObject", "js").detail, "gameObject: GameObject");
    assert_eq!(complete_class(plain, "this.gameObject.parent?.na|", "name", "js").insert, "name");
    assert_eq!(complete_class(aliased, "this.transform.po|", "position", "ts").detail, "position: ScriptVec3");
    let item = complete_class(aliased, "this.gameObject.getComponen|", "getComponent", "ts");
    assert!(item.detail.contains("type: ComponentConstructor<T>"));
    assert_eq!((item.insert.as_str(), item.cursor), ("getComponent()", "getComponent(".len()));
    assert_eq!(complete_class(aliased, "this.getComponen|<Transform>()", "getComponent", "ts").insert, "getComponent");
    assert_eq!(complete_class(aliased, "const owner = this.gameObject; owner.tr|", "transform", "ts").insert, "transform");
    assert_eq!(complete_class(aliased, "this.ctx.input.isActionP|", "isActionPressed", "ts").insert, "isActionPressed()");
    assert_eq!(pick("let object: GameObject; object.getComponen|", "ts", "getComponent").insert, "getComponent()");
    assert_eq!(pick("let component: Component; component.tra|", "ts", "transform").insert, "transform");
    assert_eq!(pick("class Test extends Beha| {}", "ts", "Behaviour").insert, "Behaviour");
}

#[test]
fn completion_sdk_components_keeps_this_in_its_own_scope() {
    let prefix = "import { Behaviour } from '@mengine/sdk'; class Actor extends Behaviour {";
    let arrow = format!("{prefix} update<T>(value: T) {{ return () => {{ this.transform.po| }} }} }}");
    assert_eq!(pick(&arrow, "ts", "position").insert, "position");
    for (header, fragment) in [
        (prefix, "update() { function nested() { this.transform.| } } }"),
        (prefix, "update() { function nested<T>() { this.transform.| } } }"),
        (prefix, "update() { const nested = { method() { this.gameObject.| } }; } }"),
        (prefix, "update() { class Inner { method() { this.transform.| } } } }"),
        (prefix, "static update() { this.gameObject.| } }"),
        ("import { Behaviour } from './local'; class Actor extends Behaviour {", "update() { this.gameObject.| } }"),
        ("import { type Behaviour } from '@mengine/sdk'; class Actor extends Behaviour {", "update() { this.gameObject.| } }"),
        ("class Behaviour {} class Actor extends Behaviour {", "update() { this.gameObject.| } }"),
    ] {
        let text = format!("{header}{fragment}");
        let caret = text.find('|').unwrap();
        assert!(complete(&text.replacen('|', "", 1), caret, "ts", true).is_empty(), "{text}");
    }
}

#[test]
fn completion_sdk_components_keeps_object_behaviour_callbacks() {
    let text = "export default { fields: { speed: { type: 'f32' } },\n  onStar|\n};";
    assert!(pick(text, "ts", "onStart").insert.starts_with("onStart(ctx) {"));
    let text = "export default { fields: { speed: { type: 'f32' } }, onUpdate(host, dt) { host.audio.playO| } };";
    assert_eq!(pick(text, "js", "playOneShot2D").insert, "playOneShot2D()");
    assert_eq!(pick("export default { fields: { speed: { type: 'f32' } }, onUpdate() { this.spe| } };", "js", "speed").insert, "speed");
}

#[test]
fn completion_sdk_messages_and_timers() {
    let send = pick("ctx.sendE|", "js", "sendEvent");
    assert!(send.detail.contains("target: EntityId, slotId: number, name: string, data?: ScriptMessageData"));
    assert_eq!(send.insert, "sendEvent()");
    let timer = pick("ctx.setT|imer(1)", "ts", "setTimer");
    assert!(timer.detail.contains("repeat?: boolean, data?: ScriptMessageData"));
    assert!(timer.detail.ends_with("number | null"));
    assert_eq!(timer.insert, "setTimer");
    assert_eq!(pick("ctx.cancelT|", "js", "cancelTimer").detail, "cancelTimer(id: number): boolean");
    let legacy = pick("export default {\n  onEv|\n}", "js", "onEvent");
    assert!(legacy.insert.starts_with("onEvent(ctx, event) {"));
    assert!(legacy.insert.ends_with("},"));
    let native = pick("import { Behaviour as Base } from '@mengine/sdk'; class Actor extends Base {\n  onTim|\n}", "ts", "onTimer");
    assert!(native.detail.contains("timer: ScriptTimerEvent"));
    assert!(native.insert.starts_with("onTimer(ctx, timer) {"));
    assert!(native.insert.ends_with('}'));
    assert_eq!(pick("export default { onEvent(host, message) { host.sendE| } }", "js", "sendEvent").insert, "sendEvent()");
    assert_eq!(pick("export default { onEvent(host, message) { message.source.lo| } }", "js", "lo").detail, "lo: number");
    assert_eq!(pick("export default { onEvent(host, message) { message.sourceSlotI| } }", "js", "sourceSlotId").detail, "sourceSlotId: number");
    assert_eq!(pick("import { Behaviour } from '@mengine/sdk'; class Actor extends Behaviour { onTimer(host, fired) { fired.i| } }", "ts", "id").detail, "id: number");
    assert_eq!(pick("function handle(fired: ScriptTimerEvent) { fired.da| }", "ts", "data").detail, "data: ScriptMessageData");
    for text in ["const fake = { onEvent(host, data) { data.| } };", "class Fake { onTimer(host, data) { data.| } }", "ME.sendE|"] {
        let caret = text.find('|').unwrap();
        assert!(complete(&text.replacen('|', "", 1), caret, "js", true).is_empty(), "{text}");
    }
}

#[test]
fn completion_sdk_prefab_pool() {
    let import = pick("import { Prefa| } from '@mengine/sdk';", "js", "PrefabPool");
    assert!(import.detail.contains("source: string | ScriptAssetRef, capacity: number, options?: ScriptPrefabSpawnOptions"));
    assert_eq!(import.insert, "PrefabPool");
    let prefix = "import { PrefabPool as Pool } from '@mengine/sdk';";
    let make = pick(&format!("{prefix} const worldPool = new Po|"), "js", "Pool");
    assert_eq!((make.insert.as_str(), make.cursor), ("Pool()", "Pool(".len()));
    assert_eq!(pick(&format!("{prefix} const pool = new Po|ol('actor', 5);"), "ts", "Pool").insert, "Pool");
    for member in ["warm", "acquire", "release", "reset", "dispose", "ready", "capacity", "pending", "available", "activeCount", "error"] {
        let item = pick(&format!("{prefix} const worldPool = new Pool('actor', 5); worldPool.{member}|"), "js", member);
        let method = matches!(member, "warm" | "acquire" | "release" | "reset" | "dispose");
        assert_eq!(item.insert, if method { format!("{member}()") } else { member.to_owned() });
    }
    assert_eq!(pick("import type { PrefabPool as Pool } from '@mengine/sdk'; let cache: Pool; cache.av|", "ts", "available").detail, "available: number");
    assert_eq!(pick(&format!("{prefix} class Actor {{ private pool = new Pool('actor', 5); onStart() {{ this.pool.pen| }} }}"), "ts", "pending").detail, "pending: number");
    let unmatched = format!("{prefix} class Actor {{ private pool = new Pool('actor', 5); onStart() {{ this.pool.pre }} }}");
    let cursor = unmatched.find(".pre ").unwrap() + 4;
    assert!(!complete(&unmatched, cursor, "ts", false).iter().any(|item| item.label == "pending"));
    assert_eq!(pick(&format!("{prefix} class Actor {{ private pool!: Pool; onStart() {{ this.pool.acq| }} }}"), "ts", "acquire").insert, "acquire()");
    for text in [
        "const pool = {}; pool.|",
        "const pool = new PrefabPool('actor', 5); pool.|",
        "import PrefabPool from '@mengine/sdk'; const pool = new PrefabPool('actor', 5); pool.|",
        "import { PrefabPool } from './local'; const pool = new PrefabPool(); pool.|",
        "import type { PrefabPool } from '@mengine/sdk'; const pool = new PrefabPool(); pool.|",
        "class PrefabPool {} const pool: PrefabPool = new PrefabPool(); pool.|",
        "import { PrefabPool } from '@mengine/sdk'; class Actor { static pool = new PrefabPool(); onStart() { this.pool.| } }",
        "import { PrefabPool } from '@mengine/sdk'; function local(PrefabPool) { const pool = new PrefabPool(); pool.| }",
    ] {
        let caret = text.find('|').unwrap();
        assert!(complete(&text.replacen('|', "", 1), caret, "ts", true).is_empty(), "{text}");
    }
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

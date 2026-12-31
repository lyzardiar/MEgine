use super::*;
use crate::{ScriptError, SourceLocation};

const MOVER: &str = "assets/script-debugger-mvp/Scripts/DebugMover.ts";
const HELPER: &str = "assets/script-debugger-mvp/Scripts/MathHelper.js";

#[test]
fn behaviour_typescript_inspector_reads_static_defaults_without_construction() {
    let project = Project::new();
    let path = "assets/Dial.ts";
    let source = r#"import { Behaviour as Component, component as register, serializeField as field } from "@mengine/sdk";
        import type { EntityId, ScriptAssetRef, ScriptVec2 as Vec2, ScriptRgba } from "@mengine/sdk";
        @register()
        export default class Dial extends Component {
            @field() speed: number = -2.5;
            @field("i32") steps: number = 0x7;
            @field ready = true;
            @field offset: Vec2 = [1, /* comment */ -2,];
            @field tint: ScriptRgba = [0, 0.5, 1, 1];
            @field label: string = "仪表 🐈";
            @field target: EntityId | null = null;
            @field icon: ScriptAssetRef | null = { path: "assets/icon.png", guid: null };
            constructor() { super(); throw new Error("Inspector executed the constructor"); }
        }"#.replace('\n', "\r\n");
    project.write(path, &source);
    let module = CachedTsTranspileLoader::new(project.root()).unwrap().load(None, path).unwrap();
    assert_eq!(source.matches("\r\n").count(), module.executable_js.matches("\r\n").count());
    let schema = ScriptSchemaCache::new(project.root()).unwrap().query(None, path).unwrap();
    let expected = [
        ("speed", ScriptFieldValue::F32(-2.5)),
        ("steps", ScriptFieldValue::I32(7)),
        ("ready", ScriptFieldValue::Bool(true)),
        ("offset", ScriptFieldValue::Vec2([1.0, -2.0])),
        ("tint", ScriptFieldValue::Color([0.0, 0.5, 1.0, 1.0])),
        ("label", ScriptFieldValue::Str("仪表 🐈".into())),
        ("target", ScriptFieldValue::EntityRef(ScriptEntityRef::Unassigned)),
        ("icon", ScriptFieldValue::AssetRef { guid: None, path: "assets/icon.png".into() }),
    ];
    for (name, default) in expected {
        assert_eq!(schema.fields.iter().find(|field| field.name == name).unwrap().default, default, "{name}");
    }
    assert_eq!(schema.fields.len(), 8);
}

#[test]
fn behaviour_typescript_lowers_list_defaults_and_native_component_fields() {
    let source = r#"
        import { Behaviour, component, serializeField, Image, Text as Label } from "@mengine/sdk";
        import type { EntityId as Entity, ScriptAssetRef, ScriptVec2 as Vec2, ScriptVec3, ScriptRgba } from "@mengine/sdk";
        export type Ref = Entity | null;
        type AssetRefs = (ScriptAssetRef | null)[];
        type LabelRef = Label | null;
        @component export default class Lists extends Behaviour {
            @serializeField bools: readonly boolean[] = [true, false];
            @serializeField("i32[]") ints: number[] = [-1, 0x7];
            @serializeField floats: Array<number> = [0.5];
            @serializeField offsets: Vec2[] = [[1, 2], [3, 4]];
            @serializeField points: ReadonlyArray<ScriptVec3> = [[1, 2, 3]];
            @serializeField colors: ScriptRgba[] = [[1, 0, 0, 1]];
            @serializeField labels: string[] = ["start", "end"];
            @serializeField entities: Ref[] = [null, null];
            @serializeField assets: AssetRefs = [null, { path: "assets/icon.png" }, null];
            @serializeField title: LabelRef = null;
            @serializeField image: Image | null = null;
            onStart() { this.getComponent<Label>(); this.gameObject.getComponent<Image>(); }
        }
    "#;
    let (js, _) = crate::ts_strip::strip(source, "Lists.ts", "Lists.mjs").unwrap();
    for fragment in [
        r#""bools":{type:"bool[]",default:[true,false]}"#, r#""ints":{type:"i32[]",default:[-1,0x7]}"#,
        r#""floats":{type:"f32[]",default:[0.5]}"#, r#""offsets":{type:"vec2[]",default:[[1,2],[3,4]]}"#,
        r#""points":{type:"vec3[]",default:[[1,2,3]]}"#, r#""colors":{type:"color[]",default:[[1,0,0,1]]}"#,
        r#""labels":{type:"string[]",default:["start","end"]}"#, r#""entities":{type:"entity[]",default:[null,null]}"#,
        r#""assets":{type:"asset[]",default:[null,{path:"assets/icon.png"},null]}"#,
        r#""title":{type:"entity",componentType:"Text",default:null}"#, r#""image":{type:"entity",componentType:"Image",default:null}"#,
    ] { assert!(js.contains(fragment), "{fragment}: {js}"); }
    // Erased type arguments leave padding to preserve source columns.
    let compact = js.split_whitespace().collect::<String>();
    assert!(compact.contains("this.getComponent(Label);this.gameObject.getComponent(Image);"), "{js}");
}

#[test]
fn behaviour_typescript_rejects_unsupported_list_types_and_defaults() {
    let check = |field: &str| {
        let source = format!(r#"
            import {{ Behaviour, component, serializeField, type Text, type ScriptAssetRef }} from "@mengine/sdk";
            type Loop = Loop[];
            @component export default class Lists extends Behaviour {{ {field} }}
        "#);
        crate::ts_strip::strip(&source, "Lists.ts", "Lists.mjs").map(|_| ()).map_err(|error| error.feature)
    };
    for field in [
        "@serializeField value: number[][] = [];", "@serializeField value: (number | string)[] = [];",
        "@serializeField value: (number | null)[] = [];", "@serializeField value: (Text | null)[] = [];",
        "@serializeField value: Loop = [];", "@serializeField('asset[]') value: string[] = [];",
    ] { assert_eq!(check(field), Err("unsupported serialized field type"), "{field}"); }
    for field in [
        "@serializeField value: number[] = [1, 'wrong'];", "@serializeField value: number[] = [,,];",
        "@serializeField value: number[] = [1, ...other];", "@serializeField('i32[]') value = [0.5];",
    ] { assert_eq!(check(field), Err("invalid serialized field default"), "{field}"); }
    assert_eq!(check("@serializeField('asset[]', 'WeaponStats') value: ScriptAssetRef[] = [];"), Err("dataSchema requires an asset field"));
    assert_eq!(check("@serializeField('asset', 'WeaponStats') value: ScriptAssetRef[];"), Err("dataSchema requires a scalar asset field"));
    let field = |len| format!("@serializeField value: boolean[] = [{}];", vec!["true"; len].join(","));
    assert_eq!(check(&field(crate::MAX_SCRIPT_LIST_LEN)), Ok(()));
    assert_eq!(check(&field(crate::MAX_SCRIPT_LIST_LEN + 1)), Err("invalid serialized field default"));
}

fn fixture(project: &Project) {
    for (path, source, meta) in [
        (MOVER, include_str!("../../../assets/script-debugger-mvp/Scripts/DebugMover.ts"), include_str!("../../../assets/script-debugger-mvp/Scripts/DebugMover.ts.meta")),
        (HELPER, include_str!("../../../assets/script-debugger-mvp/Scripts/MathHelper.js"), include_str!("../../../assets/script-debugger-mvp/Scripts/MathHelper.js.meta")),
    ] {
        project.write(path, source);
        project.write(&format!("{path}.meta"), meta);
    }
}

#[test]
fn typescript_mixed_modules_cover_supported_syntax_and_preserve_js_literals() {
    let project = Project::new();
    project.write("assets/lib/math.ts", "export type Meta = number; export const helper = (x: number): number => x + 1;");
    project.write("assets/features/increment.js", "export const inc = (n) => n + 1;");
    project.write("assets/features/entry.ts", r#"
        import type { X } from "./missing.ts";
        export type { X as Alias } from "./missing-again.ts";
        import { type Meta, helper as getValue, type Unused } from "../lib/math.ts";
        import { inc } from "./increment.js";
        export { type Wrapped, inc };
        export interface Base { readonly nested: number; }
        interface Derived<N extends number> extends Base { current: N; }
        type Wrapped<T> = { value: T } | [T, T];
        const a: number = 1, b: number = 2;
        function identity<T extends number>(value?: T): T { return value!; }
        /[@]/.test("after function declaration");
        const arrow = <T extends number>(value: T): T => value as T;
        const specialized = identity<number>;
        const choose = true ? arrow(2) : (value) => value;
        if (choose !== 2 || specialized?.<number>(2) !== 2) throw Error("generic or ternary");
        class BaseValues { getValue() { return 0; } }
        class Values extends BaseValues {
            public readonly label?: string;
            private secret!: number;
            protected value: number = 3;
            constructor(value: number) { super(); this.secret = value; }
            override getValue(): number { return this.value + this.secret; }
            public method<T>(v: T): T { return v; }
        }
        enum Numeric { Zero, Seven = 0x7, Eight, Negative = -2 }
        enum Text {
            Japanese = "日本",
            Name = "enum: interface @ nope",
        }
        const r = /[\/@]namespace\{2\}/;
        if (r.test("@namespace{2}")) /@/.test("@");
        const ratio = (8 / 2) / 2;
        const t = ~raw @namespace ${ ~nested ${(arrow(2) as number) + 1}~ }~;
        // @namespace type X = ...
        /* @decorator namespace const enum */
        const data = { nested: identity<number>(a + b), current: getValue(2) } satisfies Derived<number>;
        const { nested }: Base = data;
        const linked = new Values(2).method<number>(inc(2));
        if (t !== "raw @namespace nested 3" || !Object.isFrozen(Numeric) || Text.Japanese !== "日本"
            || Numeric.Eight !== 8 || Numeric.Negative !== -2 || linked !== 3 || ratio !== 2) throw Error("transpile semantics");
        export default { fields: { value: { type: "i32", default: nested + new Values(2).getValue() } } };
    "#);
    let entry = "assets/features/entry.ts";
    let path = project.root().join(entry);
    let source = fs::read_to_string(&path).unwrap().replace('~', "\u{60}").replace('\n', "\r\n");
    fs::write(path, &source).unwrap();
    let loader = CachedTsTranspileLoader::new(project.root()).unwrap();
    let module = loader.load(None, entry).unwrap();
    assert_eq!(source.lines().count(), module.executable_js.lines().count());
    assert_eq!(source.matches("\r\n").count(), module.executable_js.matches("\r\n").count());
    assert!(module.executable_js.contains(r"/[\/@]namespace\{2\}/"));
    assert!(module.executable_js.contains("8 / 2"));
    assert!(module.executable_js.contains("\u{60}raw @namespace \x24{"));
    assert!(module.executable_js.contains("../lib/math.ts"));
    assert_eq!(ScriptSchemaCache::new(project.root()).unwrap().query(None, entry).unwrap().fields[0].default, ScriptFieldValue::I32(8));
    let plain = loader.load(None, "assets/features/increment.js").unwrap();
    assert_eq!(plain.executable_js, "export const inc = (n) => n + 1;");
    assert!(plain.source_map().unwrap().is_none());
    assert_eq!(plain.generated_position(1, 13), Some((1, 13)));
}

#[test]
fn typescript_source_map_preserves_utf16_and_both_directions() {
    let project = Project::new();
    let path = "assets/map.ts";
    let source = "type Gone = number;\r\n/* 🐈 */ enum E { A = 1 }; const n: number = E.A;\r\n";
    project.write(path, source);
    let loader = CachedTsTranspileLoader::new(project.root()).unwrap();
    let module = loader.load(None, path).unwrap();
    let map = module.source_map().unwrap().unwrap();
    let original = source.lines().nth(1).unwrap();
    let emitted = module.executable_js.lines().nth(1).unwrap();
    let col = |text: &str, word: &str| text[..text.find(word).unwrap()].encode_utf16().count() as u32 + 1;
    let orig_col = col(original, "E.A");
    let gen_col = col(emitted, "E.A");
    assert_ne!(orig_col, gen_col);
    assert_eq!(map.source(), path);
    assert_eq!(map.original_position(2, gen_col + 2), Some((2, orig_col + 2)));
    assert_eq!(map.generated_position(2, orig_col + 2), Some((2, gen_col + 2)));
    assert_eq!(map.original_position(2, col(emitted, "Object.freeze")), Some((2, col(original, "enum"))));
    assert_eq!(map.generated_position(1, 1), None);
    assert_eq!(map.generated_position(2, col(original, "number")), None);
    let byte_col = emitted.find("E.A").unwrap() as u32 + 1;
    assert_eq!(loader.map_location(path, 2, byte_col), SourceLocation { script_path: path.into(), line: 2, col: orig_col });
    let mut missing = module.clone();
    missing.source_map_v3 = Some("{truncated".into());
    assert_eq!(missing.map_location(2, gen_col), SourceLocation { script_path: path.into(), line: 2, col: 0 });
    assert_eq!(missing.generated_position(2, orig_col), None);
    assert_eq!(loader.map_location("assets/not-loaded.ts", 3, 9).col, 0);
    let map = SourceMapV3::from_json(r#"{"version":3,"sources":["\uD83D\uDC08.ts"],"names":[],"mappings":"AAAA,IAAI,C"}"#).unwrap();
    assert_eq!(map.source(), "🐈.ts");
    assert_eq!(map.original_position(1, 5), Some((1, 5)));
    assert_eq!(map.original_position(1, 6), None);
    for mappings in ["g", "AAAA,,IAAI", "AAAA,AAAA", "AAAE,IAAH", "AACD", "AAAAA"] {
        let document = format!(r#"{{"version":3,"sources":["a.ts"],"names":[],"mappings":"{mappings}"}}"#);
        assert!(SourceMapV3::from_json(&document).is_err(), "{mappings}");
    }
}

#[test]
fn typescript_cache_hits_and_repairs_missing_corrupt_and_stale_pairs() {
    let project = Project::new();
    let path = "assets/value.ts";
    let source = "export const value: number = 2;";
    project.write(path, source);
    let loader = CachedTsTranspileLoader::new(project.root()).unwrap();
    let module = loader.load(None, path).unwrap();
    let dir = project.root().join("Library/Cache/scripts");
    let mut paths = fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().path()).collect::<Vec<_>>();
    paths.sort_unstable();
    let [js, map] = paths.as_slice() else { panic!("expected one cache pair") };
    let map_contents = fs::read_to_string(map).unwrap();
    let sentinel = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    fs::OpenOptions::new().write(true).open(map).unwrap().set_modified(sentinel).unwrap();
    let another_loader = CachedTsTranspileLoader::new(project.root()).unwrap();
    assert_eq!(another_loader.load(None, path).unwrap().executable_js, module.executable_js);
    assert_eq!(fs::metadata(map).unwrap().modified().unwrap(), sentinel);
    for (file, corrupt) in [(map, Some("{")), (map, None), (js, Some("export const value = 3;"))] {
        if let Some(corrupt) = corrupt { fs::write(file, corrupt).unwrap(); } else { fs::remove_file(file).unwrap(); }
        assert_eq!(loader.load(None, path).unwrap().executable_js, module.executable_js);
        assert_eq!(fs::read_to_string(map).unwrap(), map_contents);
        assert_eq!(fs::read_to_string(js).unwrap(), module.executable_js);
    }
    fs::OpenOptions::new().write(true).open(map).unwrap().set_modified(sentinel).unwrap();
    assert_eq!(loader.rebuild(None, path).unwrap().executable_js, module.executable_js);
    assert_ne!(fs::metadata(map).unwrap().modified().unwrap(), sentinel);
    project.write(path, "export const value: number = 4;");
    let revised = loader.load(None, path).unwrap();
    assert_ne!(module.content_blake3, revised.content_blake3);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
}

#[test]
fn typescript_rejected_syntax_carries_original_path_feature_and_location() {
    let project = Project::new();
    let loader = CachedTsTranspileLoader::new(project.root()).unwrap();
    for (path, source, line, col, feature) in [
        ("assets/decorator.ts", "// header\n  @tag class X {}", 2, 3, "decorator"),
        ("assets/namespace.ts", "export namespace X {}", 1, 8, "namespace"),
        ("assets/const.ts", "const enum X { A }", 1, 1, "const enum"),
        ("assets/constructor.ts", "class X { constructor(private n: number) {} }", 1, 23, "constructor parameter property"),
        ("assets/component.tsx", "export default <div/>;", 1, 1, "TSX/JSX"),
        ("assets/component.ts", "export default <div/>;", 1, 16, "JSX or angle-bracket assertion"),
        ("assets/unclosed.ts", "export interface Foo {\n  field: number;", 1, 22, "unclosed delimiter"),
        ("assets/malformed.ts", "export const x: = 1;", 1, 17, "type annotation"),
        ("assets/missing-type.ts", "interface A { value: ; }", 1, 22, "missing type"),
        ("assets/parse-error.ts", "/* 🐈 */ const n: number = ;", 1, 28, "invalid TypeScript syntax"),
    ] {
        project.write(path, source);
        let ScriptError::Fault(fault) = loader.load(None, path).unwrap_err() else { panic!("{path} did not return a script fault") };
        assert_eq!(fault.kind, ScriptFaultKind::TsUnsupportedSyntax { feature }, "{path}: {fault:?}");
        assert_eq!(fault.location, Some(SourceLocation { script_path: path.into(), line, col }), "{path}");
    }
    project.write("assets/types.d.ts", "export interface A {}");
    let fault = to_fault(loader.load(None, "assets/types.d.ts").unwrap_err(), "assets/types.d.ts");
    assert_eq!(fault.kind, ScriptFaultKind::InvalidScriptPath);
    let fault = to_fault(loader.load(None, "../outside.ts").unwrap_err(), "../outside.ts");
    assert_eq!(fault.kind, ScriptFaultKind::InvalidScriptPath);
}

#[test]
fn typescript_player_session_runs_fixed_fixture_and_keeps_rejected_slot_fields() {
    let project = Project::new();
    fixture(&project);
    let sidecar = me_asset::AssetMeta::read(&project.root().join(MOVER), MOVER, me_asset::ImporterKind::Script).unwrap();
    let scene = include_str!("../../../assets/script-debugger-mvp/scenes/Main.mscene.ron");
    assert!(scene.contains(&format!("script_guid: Some((({})))", sidecar.guid.as_bytes().iter().map(u8::to_string).collect::<Vec<_>>().join(", "))));
    let authored = fs::read_to_string(project.root().join(MOVER)).unwrap();
    assert_eq!(authored.lines().count(), 27);
    for (line, snippet) in [(18, "type LocalVec"), (19, "this.frameCount +="), (21, "clampStep(rawDelta"), (22, "const stats"), (23, "const pos")] {
        assert!(authored.lines().nth(line - 1).unwrap().contains(snippet));
    }
    let helper = fs::read_to_string(project.root().join(HELPER)).unwrap();
    assert_eq!(helper.lines().count(), 4);
    assert!(helper.lines().nth(1).unwrap().contains("const clamped"));
    assert!(helper.lines().nth(2).unwrap().contains("return clamped"));

    project.write("assets/bad.ts", "namespace Unsupported {}");
    project.write("scripts/main.ts", "globalThis.onSample = (value: number): number => value;");
    let mut app = app();
    app.world.resource_mut::<Time>().fixed_dt = 1.0 / 60.0;
    let mut valid = slot(1, MOVER);
    valid.script_guid = Some(sidecar.guid);
    valid.fields = [
        ("speed", ScriptFieldValue::F32(30.0)),
        ("maxStep", ScriptFieldValue::F32(0.25)),
        ("hudLabel", ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(11))),
    ].into_iter().map(|(name, value)| ScriptFieldEntry { name: name.into(), value }).collect();
    let mut bad = slot(2, "assets/bad.ts");
    bad.fields = vec![ScriptFieldEntry { name: "keep".into(), value: ScriptFieldValue::I32(42) }];
    let mut hud = TestScene::new("HudStatusText", 11);
    hud.text = "TS:Edit".into();
    let hud = app.world.spawn(hud).id();
    let actor = app.world.spawn((
        TestScene::new("DebugActor", 2),
        LocalTransform::from_translation(me_base::Vec3::new(-2.0, 0.0, 0.0)),
        ScriptComponents::from_slots(vec![valid, bad.clone()], 3),
    )).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::player(project.root(), Some("scripts/main.ts".into())).with_adapter(TestAdapter)).unwrap();
    assert_eq!(app.world.get::<ScriptComponents>(actor).unwrap().slots[1].fields, bad.fields);
    let faults = logs(&mut app.world);
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].fault_kind, Some(ScriptFaultKind::TsUnsupportedSyntax { feature: "namespace" }));
    for frame in 1..=4 {
        app.tick(1.0 / 60.0);
        assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation[0], -2.0 + frame as f32 * 0.25);
        assert_eq!(app.world.get::<TestScene>(hud).unwrap().text, format!("TS:F{frame}:D0.25"));
    }
    assert!(logs(&mut app.world).is_empty());
}

#[test]
fn typescript_default_session_maps_runtime_exception_stack() {
    let project = Project::new();
    let path = "assets/throws.ts";
    let source = "export default {\n  onUpdate(ctx: object): void { /* 🐈 */ enum E { A = 0 }; throw Error('failure'); }\n};";
    project.write(path, source);
    let mut app = app();
    app.world.spawn(ScriptComponents::from_slots(vec![slot(1, path)], 2));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    app.tick(0.125);
    let faults = logs(&mut app.world);
    assert_eq!(faults.len(), 1);
    let fault = &faults[0];
    assert_eq!(fault.fault_kind, Some(ScriptFaultKind::RuntimeException));
    let line = source.lines().nth(1).unwrap();
    let location = fault.origin.source_location.as_ref().unwrap();
    assert_eq!(location.script_path, path);
    assert_eq!(location.line, 2);
    let throw_col = line[..line.find("throw").unwrap()].encode_utf16().count() + 1;
    let error_col = line[..line.find("Error").unwrap()].encode_utf16().count() + 1;
    assert!((throw_col..=error_col + 5).contains(&(location.col as usize)), "{fault:?}");
    assert!(fault.origin.stack_trace.contains(&format!("{path}:2:{}", location.col)));
}

fn creator_map_manifest(digest: &str, edit: Option<&str>) -> String {
    let sha = if edit == Some("digest") { "00" } else { digest };
    let first_source = if edit == Some("escape") { "CreatorScripts/../bad.ts" } else { "CreatorScripts/first.ts" };
    let first_map_source = if edit == Some("source") { "different.ts" } else { first_source };
    let first_mappings = if edit == Some("vlq") { "!" } else { "AAUA" };
    let extra = if edit == Some("content") { r#","sourcesContent":["code"]"# } else { "" };
    let second_first = if edit == Some("overlap") { 3 } else { 6 };
    let second_last = if edit == Some("line") { 10000 } else { 6 };
    format!(
        r#"{{"version":1,"sha256":"{sha}","modules":[{{"firstLine":3,"lastLine":3,"source":"{first_source}","map":{{"version":3,"sources":["{first_map_source}"],"names":[],"mappings":"{first_mappings}"{extra}}}}},{{"firstLine":{second_first},"lastLine":{second_last},"source":"CreatorScripts/sub/second.ts","map":{{"version":3,"sources":["CreatorScripts/sub/second.ts"],"names":[],"mappings":"AAoBA"}}}}]}}"#
    )
}

fn creator_map_fixture(project: &Project) -> (String, String, String) {
    use sha2::{Digest, Sha256};
    // Two generated CJS factory bodies separated by unmapped bundle glue.
    let body = "function first(module) {\nmodule.exports = function fail() { /* 🐈 */ throw Error('creator-failure'); };\n}\nfunction second(module) {\nmodule.exports = function run() { a.exports(); };\n}\nconst a={}, b={}; first(a); second(b);\nexport default {onUpdate() { b.exports(); }};\n";
    let js = format!("// Generated by MEngine creator-compat v1 sha256={:x}\n{body}", Sha256::digest(body.as_bytes()));
    let digest = format!("{:x}", Sha256::digest(js.as_bytes()));
    let manifest = creator_map_manifest(&digest, None);
    let relative = format!("Library/CreatorSourceMaps/{digest}.json");
    project.write("assets/bundle.js", &js);
    project.write(&relative, &manifest);
    (js, relative, digest)
}

#[test]
fn creator_map_maps_cjs_runtime_locations_and_preserves_script_identity() {
    let project = Project::new();
    let (js, _, _) = creator_map_fixture(&project);
    let path = "assets/bundle.js";
    let loader = CachedTsTranspileLoader::new(project.root()).unwrap();
    loader.load(None, path).unwrap();
    let row = js.lines().nth(2).unwrap();
    let byte = row.find("throw").unwrap();
    let location = loader.map_frame(path, 3, byte as u32 + 1);
    assert_eq!(location.col, row[..byte].encode_utf16().count() as u32 + 1);
    assert_eq!(loader.map_frame(path, 3, 0).line, 11);
    assert_eq!(loader.map_frame(path, 4, 2).script_path, path);
    let mut app = app();
    app.world.spawn(ScriptComponents::from_slots(vec![slot(1, path)], 2));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    app.tick(0.125);
    let faults = logs(&mut app.world);
    assert_eq!(faults.len(), 1, "{faults:?}");
    let fault = &faults[0];
    assert_eq!(fault.origin.script_path, path);
    let loc = fault.origin.source_location.as_ref().unwrap();
    assert_eq!((loc.script_path.as_str(), loc.line), ("CreatorScripts/first.ts", 11));
    assert!(fault.formatted_message().contains("CreatorScripts/first.ts:11"));
    assert!(fault.formatted_message().starts_with("[Script assets/bundle.js#1]"));
    for label in ["CreatorScripts/first.ts:11:", "CreatorScripts/sub/second.ts:21:", "assets/bundle.js:9:"] {
        assert!(fault.origin.stack_trace.contains(label), "{}", fault.origin.stack_trace);
    }
}

#[test]
fn creator_map_packaged_fault_retains_js_location_and_can_be_mapped_offline() {
    let project = Project::new();
    let (js, sidecar, _) = creator_map_fixture(&project);
    let path = "assets/bundle.js";
    let map = std::fs::read(project.root().join(&sidecar)).unwrap();
    std::fs::remove_file(project.root().join(&sidecar)).unwrap();
    let mut app = app();
    app.world.spawn(ScriptComponents::from_slots(vec![slot(1, path)], 2));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    app.tick(0.125);
    let faults = logs(&mut app.world);
    assert_eq!(faults.len(), 1);
    let fault = &faults[0];
    let loc = fault.origin.source_location.as_ref().unwrap();
    assert_eq!((&*loc.script_path, loc.line), (path, 3));
    assert!(fault.formatted_message().contains("assets/bundle.js:3:"), "{fault:?}");
    let resolve = |text: &str, line| crate::RawJsSourceLoader::creator_source_position(project.root(), text, line, loc.col);
    assert!(resolve(&js, 3).is_none());
    project.write(&sidecar, &String::from_utf8(map).unwrap());
    let target = resolve(&js, 3).unwrap();
    assert_eq!((&*target.script_path, target.line), ("CreatorScripts/first.ts", 11));
    assert!(resolve(&js, 0).is_none());
    assert!(resolve(&js, 4).is_none());
    assert!(resolve(&format!("{js} "), 3).is_none());
    assert!(resolve("export default {}", 3).is_none());
}

#[test]
fn creator_map_rejects_corrupt_or_unconfined_cache_and_evicts_old_mapping() {
    let project = Project::new();
    let (js, relative, digest) = creator_map_fixture(&project);
    let valid = creator_map_manifest(&digest, None);
    let path = "assets/bundle.js";
    let loader = CachedTsTranspileLoader::new(project.root()).unwrap();
    let check = |expected: &str| {
        loader.load(None,path).unwrap();
        assert_eq!(loader.map_frame(path,3,1).script_path,expected);
    };
    check("CreatorScripts/first.ts");
    let raw = RawJsSourceLoader::new(project.root()).unwrap();
    raw.load(None,path).unwrap();
    assert_eq!(raw.map_frame(path,3,1).script_path,"CreatorScripts/first.ts");
    for edit in ["digest","overlap","line","escape","content","source","vlq"] {
        project.write(&relative, &creator_map_manifest(&digest, Some(edit)));
        check(path);
    }
    fs::File::create(project.root().join(&relative)).unwrap().set_len(8*1024*1024+1).unwrap();
    check(path);
    project.write(&relative, &valid);
    project.write(path,&format!("{js}\n"));
    check(path);
    project.write(path,&js);
    check("CreatorScripts/first.ts");
    fs::remove_file(project.root().join(&relative)).unwrap();
    check(path);
}

#[test]
fn creator_map_keeps_each_reload_revision_bound_to_its_input_bytes() {
    use crate::loader::revision::{ScriptReloadEntry, ScriptSourceSnapshot};
    let project = Project::new();
    let (_, sidecar, _) = creator_map_fixture(&project);
    let path = "assets/bundle.js";
    let capture = || ScriptSourceSnapshot::capture(project.root(), &[ScriptReloadEntry::new(None,path)], None, &Default::default()).unwrap();
    let frozen = capture();
    fs::remove_file(project.root().join(sidecar)).unwrap();
    assert_eq!(frozen.map_frame(path,6,1).script_path,"CreatorScripts/sub/second.ts");
    assert_eq!(capture().map_frame(path,6,1).script_path,path);
}

#[cfg(any(windows,unix))]
#[test]
fn creator_map_declines_linked_cache_directories() {
    let project = Project::new();
    let (_, relative, digest) = creator_map_fixture(&project);
    let external = Project::new();
    external.write(&relative, &creator_map_manifest(&digest, None));
    let directory = "Library/CreatorSourceMaps";
    let mapping = project.root().join(directory);
    fs::remove_dir_all(&mapping).unwrap();
    #[cfg(windows)]
    let link = std::os::windows::fs::symlink_dir;
    #[cfg(unix)]
    let link = std::os::unix::fs::symlink;
    if let Err(error) = link(external.root().join(directory), &mapping) {
        #[cfg(windows)]
        if error.raw_os_error() == Some(1314) { return; }
        panic!("could not create test directory link: {error}");
    }
    let loader = CachedTsTranspileLoader::new(project.root()).unwrap();
    loader.load(None,"assets/bundle.js").unwrap();
    assert_eq!(loader.map_frame("assets/bundle.js",3,1).script_path,"assets/bundle.js");
}

#[test]
fn typescript_debug_mapper_composes_instrumentation_with_source_map() {
    use std::{rc::Rc, sync::Arc};

    const PREFIX: &str = "void 0; ";
    struct DebugLoader(Arc<CachedTsTranspileLoader>);
    impl ScriptSourceLoader for DebugLoader {
        fn load(&self, guid: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            let mut module = self.0.load(guid, path)?;
            let at = module.executable_js.find("throw ").unwrap();
            module.executable_js.insert_str(at, PREFIX);
            Ok(module)
        }
    }
    struct DebugMapper(Arc<CachedTsTranspileLoader>, u32);
    impl StackFrameMapper for DebugMapper {
        fn map_location(&self, module: &str, line: u32, col: u32) -> SourceLocation {
            let col = if line == 2 && col > self.1 { col - PREFIX.len() as u32 } else { col };
            self.0.map_location(module, line, col)
        }
    }

    let project = Project::new();
    let path = "assets/debug.ts";
    let source = "export default {\n  onUpdate(ctx: object): void { enum E { A = 0 }; throw Error('failure'); }\n};";
    project.write(path, source);
    let loader = Arc::new(CachedTsTranspileLoader::new(project.root()).unwrap());
    let module = loader.load(None, path).unwrap();
    let gen_col = module.executable_js.lines().nth(1).unwrap().find("throw ").unwrap() as u32 + 1;
    let mut app = app();
    app.world.spawn(ScriptComponents::from_slots(vec![slot(1, path)], 2));
    let mut options = ScriptSessionOptions::editor(project.root(), None);
    options.loader = Some(Arc::new(DebugLoader(loader.clone())));
    options.stack_mapper = Some(Rc::new(DebugMapper(loader, gen_col)));
    begin_play_session(&mut app.world, options).unwrap();
    app.tick(0.125);
    let faults = logs(&mut app.world);
    assert_eq!(faults.len(), 1);
    let loc = faults[0].origin.source_location.as_ref().unwrap();
    let expected = source.lines().nth(1).unwrap().find("Error").unwrap() as u32 + 1;
    assert_eq!(loc, &SourceLocation { script_path: path.into(), line: 2, col: expected });
}

#[test]
fn slow_static_import_does_not_consume_the_player_execution_budget() {
    struct SlowLoader(CachedTsTranspileLoader);
    impl ScriptSourceLoader for SlowLoader {
        fn load(&self, guid: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            if path == "assets/helper.ts" { std::thread::sleep(std::time::Duration::from_millis(80)); }
            self.0.load(guid, path)
        }
    }

    let project = Project::new();
    let path = "assets/entry.ts";
    project.write("assets/helper.ts", "export const value: string = 'ready';");
    project.write(path, "import { value } from './helper.ts'; export default { onAwake(ctx) { ctx.log.info(value); } };");
    let mut app = app();
    app.world.spawn(ScriptComponents::from_slots(vec![slot(1, path)], 2));
    let mut options = ScriptSessionOptions::player(project.root(), None);
    options.loader = Some(std::sync::Arc::new(SlowLoader(CachedTsTranspileLoader::new(project.root()).unwrap())));
    begin_play_session(&mut app.world, options).unwrap();
    assert_eq!(trace(&mut app.world), ["ready"]);
}

#[test]
fn imported_module_execution_still_times_out_during_load() {
    let project = Project::new();
    let path = "assets/entry.ts";
    project.write("assets/helper.ts", "const end = Date.now() + 150; while (Date.now() < end) {}");
    project.write(path, "import './helper.ts'; export default {};");
    let mut app = app();
    app.world.spawn(ScriptComponents::from_slots(vec![slot(1, path)], 2));
    begin_play_session(&mut app.world, ScriptSessionOptions::player(project.root(), None)).unwrap();
    let errors = logs(&mut app.world);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].fault_kind, Some(ScriptFaultKind::ExecutionTimeout));
    assert_eq!(errors[0].message, "JavaScript execution exceeded 50 ms");
    assert_eq!(errors[0].origin.hook, "load");
}

#[test]
fn creator_large_module_watchdog_only_extends_cold_work() {
    for (method, expected_ms) in [("onAwake", 100), ("onUpdate", 50)] {
        let project = Project::new();
        let path = "assets/large.js";
        let pad = "x".repeat(256 * 1024);
        let script = format!("// Generated by MEngine creator-compat v1 sha256=test\n//{pad}\nexport default {{ {method}() {{ while(true) {{}} }} }};");
        project.write(path, &script);
        let mut app = app();
        app.world.spawn(ScriptComponents::from_slots(vec![slot(1, path)], 2));
        begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
        app.tick(0.125);
        let errors = logs(&mut app.world);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].fault_kind, Some(ScriptFaultKind::ExecutionTimeout));
        assert_eq!(errors[0].message, format!("JavaScript execution exceeded {expected_ms} ms"));
        assert_eq!(errors[0].origin.hook, method);
    }
}

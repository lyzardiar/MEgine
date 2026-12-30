use super::strip;
use rquickjs::{Context, Function, Module, Promise, Runtime};

#[test]
fn exported_type_declarations_erase_nested_types_once() {
    let alias = r#"export type AvatarPose = Pick<Player, "pos" | "yaw" | "motion" | "hp">;"#;
    let (js, _) = strip(alias, "types.ts", "types.mjs").unwrap();
    assert!(js.trim().is_empty(), "{js}");

    let source = concat!(
        "export type Nested = Pack<Number, Nest<\"🐈\" | \"b\">>; export const result: number = 42;\r\n",
        "export interface Types { mapper: <T>(value: T) => T; }\r\n",
        "export const answer = result + 1;\r\n",
    );
    let (js, map) = strip(source, "types.ts", "types.mjs").unwrap();
    assert_eq!(js.matches("\r\n").count(), 3);
    assert!(js.lines().nth(1).unwrap().trim().is_empty(), "{js}");
    let col = |text: &str| text[..text.find("result").unwrap()].encode_utf16().count() as u32 + 1;
    assert_eq!(map.original_position(1, col(&js)), Some((1, col(source))));
    let runtime = Runtime::new().unwrap();
    Context::full(&runtime).unwrap().with(|ctx| {
        let (module, promise) = Module::declare(ctx, "types.mjs", js).and_then(Module::eval).unwrap();
        promise.finish::<()>().unwrap();
        assert_eq!(module.get::<_, i32>("result").unwrap(), 42);
        assert_eq!(module.get::<_, i32>("answer").unwrap(), 43);
    });
}

#[test]
fn conflicting_edits_report_a_source_position() {
    use super::{Edit, StripError, emit::render};

    let source = "// 🐈\r\nlet value = 1;";
    let start = source.find("value").unwrap();
    let edits = vec![Edit { range: start..start + 5, replacement: None },
        Edit { range: start + 1..start + 5, replacement: Some("renamed".into()) }];
    assert_eq!(render(source, "input.ts", "input.mjs", &[], edits).unwrap_err(),
        StripError { line: 2, col: 6, feature: "overlapping TypeScript edits" });
}

#[test]
fn behaviour_typescript_get_component_resolves_value_classes() {
    let source = r#"import { Behaviour, CharacterController3D, component, serializeField } from "@mengine/sdk";
        import Door from "./Door.ts";
        import { Type as Imported } from "./Other.ts";
        class Local {}
        @component export default class Main extends Behaviour {@serializeField /* 🐈 */ enabled = true;
            onUpdate() {
                const door = this.getComponent<Door>();
                const imported = this.gameObject.getComponent<Imported>(/* empty */);
                const local = (() => this.getComponent<Local>())();
                const controller = this.getComponent<CharacterController3D>();
                const objectController = this.gameObject.getComponent<CharacterController3D>();
                const explicit = this.getComponent(Door);
                const custom = fake.getComponent<Door>();
                const dynamic = function() { return this.getComponent<Door>(); };
            }
        }"#;
    let (js, map) = strip(source, "Main.ts", "Main.mjs").unwrap();
    let compact: String = js.chars().filter(|ch| !ch.is_whitespace()).collect();
    assert!(compact.contains("constdoor=this.getComponent(Door);"), "{js}");
    assert!(compact.contains("this.gameObject.getComponent(Imported/*empty*/);"), "{js}");
    assert!(compact.contains("()=>this.getComponent(Local)"), "{js}");
    assert!(compact.contains("constcontroller=this.getComponent(CharacterController3D);"), "{js}");
    assert!(compact.contains("constobjectController=this.gameObject.getComponent(CharacterController3D);"), "{js}");
    assert!(compact.contains("constexplicit=this.getComponent(Door);"), "{js}");
    assert!(compact.contains("constcustom=fake.getComponent();"), "{js}");
    assert!(compact.contains("returnthis.getComponent();"), "{js}");
    let col = |line: &str| line[..line.rfind("enabled").unwrap()].encode_utf16().count() as u32 + 1;
    assert_eq!(map.original_position(5, col(js.lines().nth(4).unwrap())), Some((5, col(source.lines().nth(4).unwrap()))));
}

#[test]
fn character_controller_field_typescript_lowers_sdk_import_aliases() {
    let source = r#"import { Behaviour, component, serializeField, type CharacterController3D as Motor, type EntityId } from "@mengine/sdk";
        import type { CharacterController3D as Driver } from "@mengine/sdk";
        @component export default class Main extends Behaviour {
            @serializeField motor: Motor | null = null;
            @serializeField() driver: null | Driver;
            @serializeField target: EntityId | null = null;
        }"#;
    let (js, _) = strip(source, "Main.ts", "Main.mjs").unwrap();
    for name in ["motor", "driver"] {
        assert!(js.contains(&format!(r#""{name}":{{type:"entity",componentType:"CharacterController3D",default:null}}"#)), "{js}");
    }
    assert!(js.contains(r#""target":{type:"entity",default:null}"#), "{js}");
}

#[test]
fn character_controller_field_typescript_rejects_invalid_annotations_and_defaults() {
    let prefix = "import { Behaviour, component, serializeField } from '@mengine/sdk';\n";
    let sdk = "import type { CharacterController3D } from '@mengine/sdk';";
    for (binding, class, field, feature) in [
        ("class CharacterController3D {}", "Main", "@serializeField motor: CharacterController3D | null = null;", "unsupported serialized field type"),
        ("import type { CharacterController3D } from './Other.ts';", "Main", "@serializeField motor: CharacterController3D | null = null;", "unsupported serialized field type"),
        (sdk, "Main<CharacterController3D>", "@serializeField motor: CharacterController3D | null = null;", "unsupported serialized field type"),
        (sdk, "Main", "@serializeField motor: CharacterController3D | null = 12;", "component field requires a null default"),
        (sdk, "Main", "@serializeField motor: CharacterController3D | null = this.getComponent(Motor);", "component field requires a null default"),
        (sdk, "Main", "@serializeField('entity') motor: CharacterController3D | null = null;", "component field requires inferred serializeField type"),
    ] {
        let source = format!("{prefix}{binding}\n@component export default class {class} extends Behaviour {{\n    {field}\n}}");
        let error = strip(&source, "Main.ts", "Main.mjs").unwrap_err();
        assert_eq!((error.feature, error.line), (feature, 4), "{source}: {error:?}");
    }
}

#[test]
fn behaviour_typescript_rejects_unsafe_fields_and_type_only_components() {
    let prefix = "import { Behaviour, component, serializeField } from '@mengine/sdk';\n";
    for (body, feature) in [
        ("@serializeField speed: number = Math.random();", "invalid serialized field default"),
        ("@serializeField('i32') count = 1.5;", "invalid serialized field default"),
        ("@serializeField('vec2') position = [1,,2];", "invalid serialized field default"),
        ("@serializeField gameObject = 'reserved';", "invalid serialized field name"),
        ("@serializeField size = 1; size() {}", "duplicate serialized field"),
        ("@serializeField static speed = 2;", "serializeField requires an instance field"),
        ("@serializeField speed() {}", "serializeField requires an instance field"),
        ("onUpdate = () => {};", "component lifecycle must be a method"),
        ("static ['fields'] = {};", "reserved component metadata"),
        ("onUpdate() { this.getComponent<Missing>(); }", "getComponent type has no runtime class binding"),
    ] {
        let source = format!("{prefix}@component export default class Example extends Behaviour {{\n    {body}\n}}");
        let error = strip(&source, "Example.ts", "Example.mjs").unwrap_err();
        assert_eq!((error.feature, error.line), (feature, 3), "{body}: {error:?}");
    }
    for (imports, body) in [
        ("import type Target from './Target.ts';", "onUpdate() { this.getComponent<Target>(); }"),
        ("import { type Target } from './Target.ts';", "onUpdate() { this.getComponent<Target>(); }"),
        ("import Target from './Target.ts';", "onUpdate(Target: object) { this.getComponent<Target>(); }"),
        ("import Target from './Target.ts';", "onUpdate<Target>() { this.getComponent<Target>(); }"),
        ("import Target from './Target.ts';", "onUpdate() { const { Target } = globalThis; this.getComponent<Target>(); }"),
    ] {
        let source = format!("{prefix}{imports}\n@component export default class Example extends Behaviour {{ {body} }}");
        assert_eq!(strip(&source, "Example.ts", "Example.mjs").unwrap_err().feature, "getComponent type has no runtime class binding", "{source}");
    }
    for source in [
        "import { component } from './other.ts'; /* @mengine/sdk */ @component export default class Example {}",
        "import { type component, Behaviour } from '@mengine/sdk'; @component export default class Example extends Behaviour {}",
    ] {
        assert_eq!(strip(source, "Example.ts", "Example.mjs").unwrap_err().feature, "decorator");
    }
}

#[test]
fn typescript_not_and_non_null_assertions_execute_in_context() {
    let source = r#"
        const locked: boolean = false;
        function canOpen(): boolean { return !locked; }
        function hasKey(value: unknown): boolean { return !!value; }
        function* gates() { yield !locked; }
        function itemId(config?: { return?: { id: number } }): number | undefined {
            return config?.return!!.id;
        }
        class Inventory {
            #await: { available: boolean } | undefined = { available: true };
            ready(): boolean { return this.#await!.available; }
        }
        export default !locked;
        export async function verify() {
            let thrown: unknown;
            try { throw !locked; } catch (error) { thrown = error; }
            if (thrown !== true || canOpen() !== true || hasKey(1) !== true || hasKey(0) !== false
                || (await !locked) !== true || gates().next().value !== true) throw Error("prefix operators");

            const of: { id: number } | undefined = { id: 7 };
            const store = { if: () => [7] };
            if (itemId({ return: of }) !== 7 || itemId() !== undefined || store.if()![0] !== 7
                || of!.id !== 7 || new Inventory().ready() !== true) throw Error("postfix assertions");

            let checks = 0;
            if (true) !locked && ++checks;
            if (false) {} else !locked && ++checks;
            if (false) {} !locked && ++checks;
            try {} catch {} !locked && ++checks;
            for (const count of !locked ? [1] : [0]) checks += count;
            for await (const count of !locked ? [1] : [0]) !locked && (checks += count);
            checks += 1
            !/missing/.test("ready") && ++checks;
            if (checks !== 8) throw Error("statement boundaries");
        }
    "#;
    let (js, _) = strip(source, "inventory.ts", "inventory.mjs").unwrap();
    let runtime = Runtime::new().unwrap();
    let context = Context::full(&runtime).unwrap();
    context.with(|ctx| {
        let (module, promise) = Module::declare(ctx.clone(), "inventory.mjs", js).and_then(Module::eval)
            .unwrap_or_else(|error| panic!("{error}: {:?}", ctx.catch()));
        promise.finish::<()>().unwrap_or_else(|error| panic!("{error}: {:?}", ctx.catch()));
        assert!(module.get::<_, bool>("default").unwrap());
        let verify: Function = module.get("verify").unwrap();
        let checks: Promise = verify.call(()).unwrap();
        checks.finish::<()>().unwrap_or_else(|error| panic!("{error}: {:?}", ctx.catch()));
    });
}

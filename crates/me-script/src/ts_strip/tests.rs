use super::strip;
use rquickjs::{Context, Function, Module, Promise, Runtime};

#[test]
fn behaviour_typescript_get_component_resolves_value_classes() {
    let source = r#"import { Behaviour, component, serializeField } from "@mengine/sdk";
        import Door from "./Door.ts";
        import { Type as Imported } from "./Other.ts";
        class Local {}
        @component export default class Main extends Behaviour {@serializeField /* 🐈 */ enabled = true;
            onUpdate() {
                const door = this.getComponent<Door>();
                const imported = this.gameObject.getComponent<Imported>(/* empty */);
                const local = (() => this.getComponent<Local>())();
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
    assert!(compact.contains("constexplicit=this.getComponent(Door);"), "{js}");
    assert!(compact.contains("constcustom=fake.getComponent();"), "{js}");
    assert!(compact.contains("returnthis.getComponent();"), "{js}");
    let col = |line: &str| line[..line.rfind("enabled").unwrap()].encode_utf16().count() as u32 + 1;
    assert_eq!(map.original_position(5, col(js.lines().nth(4).unwrap())), Some((5, col(source.lines().nth(4).unwrap()))));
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

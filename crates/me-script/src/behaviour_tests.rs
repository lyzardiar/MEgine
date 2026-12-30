use super::*;

fn launch(project: &Project, slots: Vec<ScriptSlot>) -> (App, Entity) {
    let mut app = app();
    let actor = app.world.spawn((HierarchyOrder(0), TestScene::new("Hero", 10), LocalTransform::IDENTITY, ScriptComponents::from_slots(slots, 100))).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(TestAdapter)).unwrap();
    (app, actor)
}

fn marker(world: &mut World, actor: Entity, name: &str) -> ScriptAnimationEventDispatch {
    call_animation_event(world, actor, name, &ScriptAnimationEventParam::None, ScriptAnimationEventContext {
        player: actor, clip_name: "Walk", state_name: None, tick: 7, slot: 0,
    })
}

#[test]
fn typed_data_declaration_preserves_js_and_ts_defaults() {
    let project = Project::new();
    let guid = "00112233-4455-6677-8899-aabbccddeeff";
    let path = "assets/Data/old.data.json";
    project.write("assets/typed.js", &format!(r#"
        export default {{ fields: {{
            selected: {{type: "asset", dataSchema: "WeaponStats", default: {{guid: "{guid}", path: "{path}"}}}},
            missing: {{type: "asset", dataSchema: "WeaponStats"}},
            empty: {{type: "asset", dataSchema: "WeaponStats", default: {{guid: null, path: ""}}}},
            ordinary: {{type: "asset", default: {{path: "assets/a.png"}}}},
        }} }};
    "#));
    project.write("assets/typed.ts", &format!(r#"
        import {{ Behaviour, component, serializeField, type ScriptAssetRef }} from "@mengine/sdk";
        @component
        export default class Weapon extends Behaviour {{
            @serializeField("asset", "WeaponStats") selected: ScriptAssetRef = {{guid: "{guid}", path: "{path}"}};
            @serializeField('asset', 'WeaponStats') missing?: ScriptAssetRef;
            @serializeField("asset", "WeaponStats") empty: ScriptAssetRef | null = null;
            @serializeField("asset") ordinary = {{path: "assets/a.png"}};
        }}
    "#));
    let js = query_script_schema(project.root(), None, "assets/typed.js").unwrap();
    let ts = query_script_schema(project.root(), None, "assets/typed.ts").unwrap();
    assert_eq!(js.fields, ts.fields);
    assert_eq!(js.fields.len(), 4);
    let selected = &js.fields[0];
    assert_eq!(selected.data_schema.as_deref(), Some("WeaponStats"));
    assert_eq!(selected.default, ScriptFieldValue::AssetRef { guid: Some(guid.parse().unwrap()), path: path.into() });
    for field in &js.fields[1..3] {
        assert_eq!(field.data_schema.as_deref(), Some("WeaponStats"));
        assert_eq!(field.default, ScriptFieldValue::AssetRef { guid: None, path: String::new() });
    }
    assert_eq!(js.fields[3].data_schema, None);
    assert_eq!(js.fields[3].default, ScriptFieldValue::AssetRef { guid: None, path: "assets/a.png".into() });
}

#[test]
fn typed_data_declaration_rejects_invalid_js_and_ts_contracts() {
    let project = Project::new();
    let mut cache = ScriptSchemaCache::new(project.root()).unwrap();
    for (definition, expected) in [
        (r#"type: "bool", dataSchema: "WeaponStats""#, "dataSchema requires an asset field"),
        (r#"type: "asset", dataSchema: null"#, "dataSchema must be a string"),
        (r#"type: "asset", dataSchema: 1"#, "dataSchema must be a string"),
        (r#"type: "asset", get dataSchema() { throw new Error("unreadable schema"); }"#, "unreadable schema"),
        (r#"type: "asset", dataSchema: "Weapon$Stats""#, "invalid dataSchema name"),
        (r#"type: "asset", dataSchema: "constructor""#, "invalid dataSchema name"),
        (r#"type: "asset", dataSchema: "WeaponStats", default: { path: "assets/Data/weapons.data.json" }"#, "typed data asset default requires a nonzero GUID"),
        (r#"type: "asset", dataSchema: "WeaponStats", default: { guid: "00000000-0000-0000-0000-000000000000" }"#, "typed data asset default requires a nonzero GUID"),
    ] {
        let path = "assets/invalid.js";
        project.write(path, &format!("export default {{ fields: {{ weapon: {{ {definition} }} }} }};"));
        let fault = to_fault(cache.query(None, path).unwrap_err(), path);
        assert_eq!(fault.kind, ScriptFaultKind::InvalidDataSchema);
        assert!(fault.message.contains(expected), "{definition}: {fault:?}");
    }
    let path = "assets/legacy.js";
    project.write(path, r#"
        const field = new Proxy({type: "asset"}, {
            get(target, key) {
                if (key === "dataSchema") throw new Error("legacy property reader");
                return Reflect.get(target, key);
            },
        });
        export default {fields: {asset: field}};
    "#);
    let fault = to_fault(cache.query(None, path).unwrap_err(), path);
    assert_eq!(fault.kind, ScriptFaultKind::ModuleEval);
    assert!(fault.message.contains("legacy property reader"), "{fault:?}");

    for (args, value, expected) in [
        (r#""bool", "WeaponStats""#, "true", "dataSchema requires an asset field"),
        (r#""asset", "WeaponStats", 0"#, "null", "invalid dataSchema name"),
        (r#""asset", "__proto__""#, "null", "invalid dataSchema name"),
        (r#""asset", schema"#, "null", "invalid dataSchema name"),
        (r#""asset", "WeaponStats""#, r#"{ path: "assets/Data/weapons.data.json" }"#, "typed data asset default requires a nonzero GUID"),
    ] {
        let path = "assets/invalid.ts";
        project.write(path, &format!(r#"
            import {{ Behaviour, component, serializeField }} from "@mengine/sdk";
            @component
            export default class Weapon extends Behaviour {{ @serializeField({args}) weapon = {value}; }}
        "#));
        let fault = to_fault(cache.query(None, path).unwrap_err(), path);
        assert!(fault.message.contains(expected), "{args}: {fault:?}");
    }
}

#[test]
fn character_controller_field_schema_preserves_entity_storage_and_rejects_duplicate_overrides() {
    let project = Project::new();
    project.write("assets/Motor.ts", r#"
        import { Behaviour, component, serializeField, type CharacterController3D as Motor, type EntityId } from "@mengine/sdk";
        @component export default class Main extends Behaviour {
            @serializeField motor: Motor | null = null;
            @serializeField target: EntityId | null = null;
        }
    "#);
    let schema = query_script_schema(project.root(), None, "assets/Motor.ts").unwrap();
    assert_eq!(schema.fields.len(), 2);
    let motor = &schema.fields[0];
    assert_eq!(motor.name, "motor");
    assert_eq!(motor.field_type, ScriptFieldType::Entity);
    assert_eq!(motor.component_type, Some(ScriptComponentType::CharacterController3D));
    assert_eq!(motor.default, ScriptFieldValue::EntityRef(ScriptEntityRef::Unassigned));
    assert_eq!(schema.fields[1].component_type, None);
    assert_eq!(schema.fields[1].default, motor.default);

    let saved = ScriptFieldEntry { name: "motor".into(), value: ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(11)) };
    schema.validate_data_overrides(std::slice::from_ref(&saved)).unwrap();
    let (merged, warnings) = schema.merged(std::slice::from_ref(&saved));
    assert_eq!(merged[0], saved);
    assert!(warnings.is_empty());
    let fault = schema.validate_data_overrides(&[saved.clone(), saved]).unwrap_err();
    assert!(fault.message.contains("motor: duplicate saved field"), "{fault:?}");
}

#[test]
fn character_controller_field_schema_rejects_malformed_or_legacy_object_metadata() {
    let project = Project::new();
    let mut cache = ScriptSchemaCache::new(project.root()).unwrap();
    let path = "assets/Motor.js";
    for (definition, expected) in [
        (r#"type:"entity",componentType:null"#, "componentType must be a string"),
        (r#"type:"entity",componentType:"Transform""#, "unsupported componentType"),
        (r#"type:"bool",componentType:"CharacterController3D""#, "componentType requires an entity field"),
        (r#"type:"asset",dataSchema:"WeaponStats",componentType:"CharacterController3D""#, "componentType requires an entity field"),
        (r#"type:"entity",componentType:"CharacterController3D",default:17"#, "componentType requires a null default"),
    ] {
        project.write(path, &format!(r#"
            import {{ Behaviour }} from "@mengine/sdk";
            export default class Motor extends Behaviour {{
                static __mengine_component = true;
                static fields = {{ motor: {{ {definition} }} }};
            }}
        "#));
        let fault = to_fault(cache.query(None, path).unwrap_err(), path);
        assert_eq!(fault.kind, ScriptFaultKind::ModuleEval);
        assert!(fault.message.contains(expected), "{definition}: {fault:?}");
    }
    project.write(path, r#"export default { fields: { motor: { type:"entity",componentType:"CharacterController3D" } } };"#);
    let fault = to_fault(cache.query(None, path).unwrap_err(), path);
    assert_eq!(fault.kind, ScriptFaultKind::ModuleEval);
    assert!(fault.message.contains("componentType requires a Behaviour class"), "{fault:?}");
}

#[test]
fn behaviour_typescript_looks_up_later_slots_and_detaches_stale_handles() {
    let project = Project::new();
    project.write("Counter.js", r#"
        import { Behaviour } from "@mengine/sdk";
        export default class Counter extends Behaviour {
            static __mengine_component = true;
            #count = 0;
            next() { return ++this.#count; }
            onAwake() { this.ctx.log.info("awake:" + this.slotId + ":" + this.next()); }
            onDestroy() { this.ctx.log.info("destroy:" + this.slotId); }
        }
    "#);
    project.write("Reader.ts", r#"
        import { Behaviour, component, serializeField, Transform, ME_CMD_TRANSFORM_STRIDE } from "@mengine/sdk";
        import Counter from "./Counter.js";
        @component
        export default class Reader extends Behaviour {
            @serializeField("i32") speed: number = 3;
            onAwake() {
                if (ME_CMD_TRANSFORM_STRIDE !== globalThis.ME_CMD_TRANSFORM_STRIDE) throw Error("ABI mismatch");
                const first = this.getComponent<Counter>();
                const second = this.getComponent(Counter, 3);
                if (first === second || this.getComponents(Counter).length !== 2) throw Error("slot identity");
                if (this.getComponent<Transform>() !== this.transform || this.gameObject.name !== "Hero") throw Error("owner");
                this.previous = second;
                this.transform.position = [this.speed, first.next(), second.next() + second.next()];
            }
            marker(_, event, ctx) {
                if (ctx !== this.ctx) throw Error("context");
                this.ctx.setText(this.gameObject.name + event.tick);
            }
            onUpdate() {
                if (this.getComponents(Counter).length !== 1 || this.getComponent(Counter, 3)) throw Error("stale");
                try { this.previous.transform.position = [99,0,0]; }
                catch (error) { this.ctx.log.info("expired:" + error.name); }
            }
        }
    "#);
    let mut reader = slot(1, "Reader.ts");
    reader.fields.push(ScriptFieldEntry { name: "speed".into(), value: ScriptFieldValue::I32(8) });
    let (mut app, actor) = launch(&project, vec![reader, slot(2, "Counter.js"), slot(3, "Counter.js")]);
    assert_eq!(trace(&mut app.world), ["awake:2:2", "awake:3:3"]);
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation, [8.0, 1.0, 3.0]);
    let fired = marker(&mut app.world, actor, "marker");
    assert_eq!(fired.slots[0].outcome, ScriptAnimationEventSlotOutcome::Committed { ops: 1 });
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "Hero7");
    app.world.get_mut::<ScriptComponents>(actor).unwrap().slots.pop();
    app.tick(0.125);
    assert_eq!(trace(&mut app.world), ["destroy:3", "expired:ReferenceError"]);
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation[0], 8.0);
}

#[test]
fn behaviour_reload_swaps_registered_instances_and_keeps_declared_state() {
    let project = Project::new();
    let source = r#"
        import { Behaviour } from "@mengine/sdk";
        export default class Counter extends Behaviour {
            static __mengine_component = true;
            static reloadState = { value: "number" };
            value = 0;
            onAwake() {
                if (this.getComponent(Counter) !== this) throw Error("not registered");
                this.ctx.log.info("awake:" + this.value);
            }
            onFixedUpdate() { this.value += 1; this.transform.position = [this.value, 0, 0]; }
        }
    "#;
    project.write("Counter.js", source);
    let (mut app, actor) = launch(&project, vec![slot(1, "Counter.js")]);
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["awake:0"]);
    project.write("Counter.js", &source.replace("+= 1", "+= 10"));
    let watch = script_reload_watch(&app.world).unwrap();
    assert!(watch.observe(watch.capture()));
    poll_script_reload(&mut app.world);
    app.tick_fixed_once();
    assert_eq!(app.world.non_send::<ScriptHost>().slot_status(actor, 1).unwrap().generation, 1, "{:?}", script_reload_status(&app.world));
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation[0], 11.0);
    assert!(trace(&mut app.world).iter().any(|line| line == "awake:1"));
}

#[test]
fn behaviour_invalid_exports_and_exceptions_preserve_legacy_objects() {
    let project = Project::new();
    project.write("bad.js", r#"import { Behaviour } from "@mengine/sdk"; export default class Bad extends Behaviour {}"#);
    project.write("near.js", r#"import { Behaviour } from "@mengine/sdk/impl"; export default {};"#);
    project.write("fault.js", r#"
        import { Behaviour } from "@mengine/sdk";
        export default class Fault extends Behaviour {
            static __mengine_component = true;
            onAwake() {
                globalThis.expired = this;
                this.transform.position = [10, 0, 0];
                throw Error("rollback");
            }
        }
    "#);
    project.write("legacy.js", r#"
        export default {
            onAwake(ctx) {
                try { globalThis.expired.ctx.setText("leaked"); }
                catch (error) { ctx.setText(error.name); }
            }
        };
    "#);
    let (app, actor) = launch(&project, vec![slot(1, "bad.js"), slot(2, "near.js"), slot(3, "fault.js"), slot(4, "legacy.js")]);
    let host = app.world.non_send::<ScriptHost>();
    for id in 1..=3 { assert!(host.slot_status(actor, id).unwrap().fault.is_some()); }
    assert!(host.slot_status(actor, 4).unwrap().fault.is_none());
    assert_eq!(app.world.get::<LocalTransform>(actor).unwrap().translation[0], 0.0);
    assert_eq!(app.world.get::<TestScene>(actor).unwrap().text, "ReferenceError");
}

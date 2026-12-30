use super::*;
use std::{cell::Cell, rc::Rc};

#[derive(Component)]
struct Motor(f32);

#[derive(Default)]
struct Motors {
    reads_until_missing: Rc<Cell<u32>>,
}

impl ScriptHostAdapter for Motors {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.entity_name(world, entity) }
    fn entity_stable_id(&self, world: &World, entity: Entity) -> Option<u64> { TestAdapter.entity_stable_id(world, entity) }

    fn has_character_controller_3d(&self, world: &World, entity: Entity) -> bool {
        let remaining = self.reads_until_missing.get();
        if remaining > 0 { self.reads_until_missing.set(remaining - 1); }
        remaining != 1 && world.get::<Motor>(entity).is_some()
    }

    fn apply_runtime_command(&self, world: &mut World, entity: Entity, command: ScriptRuntimeCommand) {
        if let ScriptRuntimeCommand::MoveCharacter3D(displacement) = command {
            world.get_mut::<Motor>(entity).expect("move requires a live controller").0 += displacement[0];
        }
    }
}

fn motor_slot() -> ScriptSlot {
    let mut assignment = slot(1, "Drive.ts");
    assignment.fields.push(ScriptFieldEntry { name: "motor".into(), value: ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(2)) });
    assignment
}

fn body(world: &mut World, name: &'static str, stable: u64) -> Entity {
    world.spawn((TestScene::new(name, stable), LocalTransform::IDENTITY, Motor(0.0))).id()
}

#[test]
fn character_controller_field_rebinds_in_play() {
    let project = Project::new();
    project.write("Drive.ts", r#"
        import { Behaviour, CharacterController3D, component, serializeField, type EntityId } from "@mengine/sdk";
        @component export default class Drive extends Behaviour {
            @serializeField motor: CharacterController3D | null = null;
            @serializeField target: EntityId | null = null;
            check() {
                if (!(this.motor instanceof CharacterController3D) || !Object.isFrozen(this.motor) || !Object.isFrozen(this.motor.gameObject.entity)) throw Error("controller handle");
                if (this.motor.gameObject.getComponent(CharacterController3D) !== this.motor || this.motor.getMovement() !== null) throw Error("wrong controller");
                if (!Object.isFrozen(this.target) || this.gameObject.resolve(this.target).name !== "A" || "gameObject" in this.target) throw Error("plain field");
                return this.motor.gameObject.name;
            }
            onAwake() { this.ctx.log.info("awake:" + this.check()); }
            onEnable() { this.ctx.log.info("enable:" + this.check()); }
            onStart() { this.ctx.log.info("start:" + this.check()); }
            onFixedUpdate() {
                if (this.motor === null) { this.ctx.log.info("null"); return; }
                this.ctx.log.info(this.check());
                this.motor.move([1,0,0]);
                globalThis.saved = this.motor;
            }
        }
    "#);
    project.write("Watch.ts", r#"
        import { Behaviour, component } from "@mengine/sdk";
        @component export default class Watch extends Behaviour {
            onFixedUpdate() {
                try { globalThis.saved.move([100,0,0]); }
                catch (error) { this.ctx.log.info(error.name); }
            }
        }
    "#);
    let mut app = app();
    let a = body(&mut app.world, "A", 2);
    let b = body(&mut app.world, "B", 3);
    let c = app.world.spawn((TestScene::new("B", 4), LocalTransform::IDENTITY)).id();
    let mut assigned = motor_slot();
    assigned.fields.push(ScriptFieldEntry { name: "target".into(), value: ScriptFieldValue::EntityRef(ScriptEntityRef::bind(a)) });
    let owner = spawn(&mut app.world, "owner", 1, assigned);
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(Motors::default())).unwrap();
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["awake:A", "enable:A", "start:A", "A"]);
    let bind = |world: &mut World, reference| {
        world.get_mut::<ScriptComponents>(owner).unwrap().slots[0].fields[0].value = ScriptFieldValue::EntityRef(reference);
    };
    let tick = |app: &mut App, expected: &str| {
        app.tick_fixed_once();
        assert_eq!(trace(&mut app.world), [expected]);
    };
    for reference in [ScriptEntityRef::Unassigned, ScriptEntityRef::Missing(2), ScriptEntityRef::bind(c)] {
        bind(&mut app.world, reference);
        tick(&mut app, "null");
    }
    let bound = ScriptEntityRef::bind_stable(b, 3);
    bind(&mut app.world, bound);
    tick(&mut app, "B");
    assert_eq!(app.world.get::<Motor>(a).unwrap().0, 1.0);
    assert_eq!(app.world.entity_mut(b).take::<Motor>().unwrap().0, 1.0);
    tick(&mut app, "null");
    app.world.entity_mut(b).insert(Motor(0.0));
    tick(&mut app, "B");
    assert_eq!(app.world.get::<Motor>(b).unwrap().0, 1.0);
    app.world.despawn(b);
    let replacement = body(&mut app.world, "B", 3);
    tick(&mut app, "null");
    assert_eq!(app.world.get::<ScriptComponents>(owner).unwrap().slots[0].fields[0].value, ScriptFieldValue::EntityRef(bound));
    bind(&mut app.world, ScriptEntityRef::Entity(3));
    let duplicate = body(&mut app.world, "Duplicate", 3);
    tick(&mut app, "null");
    app.world.despawn(duplicate);
    tick(&mut app, "B");
    app.world.get_mut::<ScriptComponents>(owner).unwrap().slots[0] = slot(1, "Watch.ts");
    tick(&mut app, "ReferenceError");
    assert_eq!(app.world.get::<Motor>(replacement).unwrap().0, 1.0);
}

const DRIVE: &str = r#"
    import { Behaviour, CharacterController3D, component, serializeField } from "@mengine/sdk";
    @component export default class Drive extends Behaviour {
        @serializeField motor: CharacterController3D | null = null;
        static reloadState = { count: "number" };
        count = 0;
        check() {
            if (!(this.motor instanceof CharacterController3D) || this.motor.gameObject === this.gameObject) throw Error("invalid binding");
        }
        onAwake() { this.check(); this.ctx.log.info("awake:" + this.count); }
        onEnable() { this.check(); }
        onStart() { this.check(); }
        onFixedUpdate() {
            if (this.motor.getMovement() !== null) throw Error("unexpected movement");
            this.motor.move([1,0,0]);
            this.ctx.log.info("old:" + ++this.count);
        }
    }
"#;

fn start(project: &Project, adapter: Motors) -> (App, Entity, Entity) {
    project.write("Drive.ts", DRIVE);
    let mut app = app();
    let target = body(&mut app.world, "body", 2);
    let owner = spawn(&mut app.world, "owner", 1, motor_slot());
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None).with_adapter(adapter)).unwrap();
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["awake:0", "old:1"]);
    (app, owner, target)
}

#[test]
fn hr_character_controller_field_stages_handles_without_live_physics_access() {
    let project = Project::new();
    let (mut app, owner, target) = start(&project, Motors::default());
    for (index, op) in ["getMovement()", "move([100,0,0])"].into_iter().enumerate() {
        let attempt = format!("onStart() {{ try {{ this.motor.{op}; }} catch (_) {{}} }}");
        project.write("Drive.ts", &DRIVE.replace("onStart() { this.check(); }", &attempt));
        observe(&mut app, false);
        app.tick_fixed_once();
        stage(&mut app, ScriptReloadStage::Start, owner);
        let messages = trace(&mut app.world);
        assert_eq!(messages.len(), 2, "{messages:?}");
        assert!(messages[0].contains(if index == 0 { "getCharacterMovement3D" } else { "moveCharacter3D" }), "{messages:?}");
        assert_eq!(messages[1], format!("old:{}", index + 2));
        assert_eq!(app.world.get::<Motor>(target).unwrap().0, (index + 2) as f32);
        assert_eq!(app.world.non_send::<ScriptHost>().slot_status(owner, 1).unwrap().generation, 0);
    }
    project.write("Drive.ts", &DRIVE.replace("old:", "new:").replace("[1,0,0]", "[10,0,0]"));
    observe(&mut app, false);
    app.tick_fixed_once();
    assert_eq!(trace(&mut app.world), ["awake:3", "new:4"]);
    assert_eq!(app.world.get::<Motor>(target).unwrap().0, 13.0);
    assert!(matches!(script_reload_status(&app.world)[0].state, ScriptReloadState::Applied { generation: 1, recovered: true, .. }));
}

#[test]
fn hr_character_controller_field_rechecks_attachment_before_publication() {
    let project = Project::new();
    let adapter = Motors::default();
    let count = adapter.reads_until_missing.clone();
    let (mut app, owner, target) = start(&project, adapter);
    project.write("Drive.ts", &DRIVE.replace("old:", "new:"));
    observe(&mut app, false);
    // Simulate the adapter observing removal between candidate staging and publication.
    count.set(2);
    app.tick_fixed_once();
    assert!(matches!(script_reload_status(&app.world)[0].state, ScriptReloadState::Pending(ScriptReloadPendingReason::WorldChanged)));
    assert_eq!(trace(&mut app.world), ["old:2"]);
    assert_eq!(app.world.non_send::<ScriptHost>().slot_status(owner, 1).unwrap().generation, 0);
    assert_eq!(app.world.get::<Motor>(target).unwrap().0, 2.0);
}

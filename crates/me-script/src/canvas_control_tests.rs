use super::*;

#[derive(Component)]
struct Controls {
    slider: f32,
    toggle: bool,
    index: i32,
    options: Vec<ScriptDropdownOption>,
    peer: Option<Entity>,
}

impl Default for Controls {
    fn default() -> Self { Self { slider: 0.0, toggle: false, index: -1, options: Vec::new(), peer: None } }
}

struct CanvasAdapter;
impl ScriptHostAdapter for CanvasAdapter {
    fn entity_name<'w>(&self, world: &'w World, entity: Entity) -> Option<&'w str> { TestAdapter.entity_name(world, entity) }
    fn get_slider_value(&self, world: &World, entity: Entity) -> Option<f32> { Some(world.get::<Controls>(entity)?.slider) }
    fn get_toggle_on(&self, world: &World, entity: Entity) -> Option<bool> { Some(world.get::<Controls>(entity)?.toggle) }
    fn get_dropdown_value(&self, world: &World, entity: Entity) -> Option<i32> { Some(world.get::<Controls>(entity)?.index) }

    fn apply_canvas_control(&self, world: &mut World, entity: Entity, command: CanvasControlCommand) -> Vec<CanvasValueChange> {
        let Some(mut control) = world.get_mut::<Controls>(entity) else { return Vec::new(); };
        let mut changes = Vec::new();
        let value = match command {
            CanvasControlCommand::SetSliderValue(value) if value != control.slider => {
                control.slider = value;
                CanvasControlValue::Slider(value)
            }
            CanvasControlCommand::SetToggleOn(value) if value != control.toggle => {
                control.toggle = value;
                if value && let Some(peer) = control.peer && let Some(mut old) = world.get_mut::<Controls>(peer) && old.toggle {
                    old.toggle = false;
                    changes.push(CanvasValueChange { entity: peer, value: CanvasControlValue::Toggle(false) });
                }
                CanvasControlValue::Toggle(value)
            }
            CanvasControlCommand::SetDropdownValue(index) => {
                let previous = control.index;
                control.index = dropdown_index(index, control.options.len());
                if previous == control.index { return changes; }
                let option_text = control.options.get(control.index as usize).map_or_else(String::new, |option| option.text.clone());
                CanvasControlValue::Dropdown { index: control.index, option_text }
            }
            CanvasControlCommand::SetDropdownOptions(options) => {
                control.index = dropdown_index(control.index, options.len());
                control.options = options;
                return changes;
            }
            _ => return changes,
        };
        changes.push(CanvasValueChange { entity, value });
        changes
    }
}

fn dropdown_index(index: i32, options: usize) -> i32 { if options == 0 { -1 } else { index.clamp(0, options as i32 - 1) } }

fn start(world: &mut World, project: &Project) {
    begin_play_session(world, ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into())).with_adapter(CanvasAdapter)).unwrap();
}

#[test]
fn value_callback_arguments_and_slot_order() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.valueChanged = function(entity, ...values) {
            const target = ME.findEntityByName("control");
            if (this !== globalThis || !Object.isFrozen(entity) || entity.lo !== target.lo || entity.hi !== target.hi) throw Error("bad entity reference");
            ME.log.info("global:" + JSON.stringify(values));
        };
    "#);
    project.write("assets/hooks.js", r#"
        export default {
            onSliderChanged(ctx, value) { this.capture(ctx, value); },
            onToggleChanged(ctx, isOn) { this.capture(ctx, isOn); },
            onDropdownChanged(ctx, index, text) { this.capture(ctx, index, text); },
            capture(ctx, ...values) {
                if (!Object.isFrozen(ctx.entity) || !Object.isFrozen(ctx)) throw Error("unfrozen context");
                ctx.log.info(ctx.slotId + ":" + JSON.stringify(values));
            },
        };
    "#);
    let mut app = app();
    let disabled = ScriptSlot { enabled: false, ..slot(3, "assets/hooks.js") };
    let entity = app.world.spawn((TestScene::new("control", 1), ScriptComponents::from_slots(vec![slot(9, "assets/hooks.js"), disabled, slot(2, "assets/hooks.js")], 10))).id();
    start(&mut app.world, &project);
    for value in [CanvasControlValue::Slider(1.25), CanvasControlValue::Toggle(true), CanvasControlValue::Dropdown { index: 2, option_text: "Bow".into() },
        CanvasControlValue::Dropdown { index: -1, option_text: "placeholder".into() }] {
        let event = CanvasValueEvent::new(entity, value);
        call_canvas_global_value(&mut app.world, &event, "valueChanged").unwrap();
        call_canvas_entity_value(&mut app.world, &event);
    }
    assert_eq!(trace(&mut app.world), ["global:[1.25]", "9:[1.25]", "2:[1.25]", "global:[true]", "9:[true]", "2:[true]",
        "global:[2,\"Bow\"]", "9:[2,\"Bow\"]", "2:[2,\"Bow\"]", "global:[-1,\"\"]", "9:[-1,\"\"]", "2:[-1,\"\"]"]);
    assert!(drain_canvas_value_events(&mut app.world).is_empty());
}

#[test]
fn staged_control_writes_and_strict_quickjs_inputs() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.write = (entity) => {
            if (ME.getSliderValue() !== 0 || ME.getToggleOn() !== false || ME.getDropdownValue() !== -1) throw Error("bad defaults");
            if (ME.getSliderValue(null) !== null || ME.getDropdownValue(ME.findEntityByName("plain")) !== null) throw Error("expected null");
            ME.setSliderValue(entity, Number.MAX_VALUE);
            ME.setToggleOn(entity, true, undefined);
            const options = Array(1024).fill("Basic");
            options[1] = { text: "Bow", interactable: false, spriteGuid: "00112233-4455-6677-8899-aabbccddeeff", spritePath: "assets/bow.png", spriteSliceId: 4294967295 };
            ME.setDropdownOptions(entity, options, true);
            ME.setDropdownValue(entity, 1.9, true);
            ME.setDropdownValue(entity, 1, true);
            if (ME.getDropdownValue() !== -1) throw Error("staged writes leaked into read snapshot");
        };
        globalThis.clear = (entity) => {
            if (ME.getDropdownValue() !== 1 || ME.getSliderValue() < 3e38 || !ME.getToggleOn()) throw Error("committed values missing");
            ME.setDropdownOptions(entity, []);
        };
        globalThis.invalid = (entity) => {
            ME.setSliderValue(entity, 5, true);
            const cases = [
                [() => ME.setSliderValue(entity, "0"), TypeError],
                [() => ME.setSliderValue(entity, Infinity), RangeError],
                [() => ME.setToggleOn(null, 1), TypeError],
                [() => ME.setToggleOn(entity, true, 1), TypeError],
                [() => ME.setDropdownValue(entity, NaN), RangeError],
                [() => ME.setDropdownValue(entity, true), TypeError],
                [() => ME.setDropdownOptions(entity, "[]"), TypeError],
                [() => ME.setDropdownOptions(entity, Array(1025)), RangeError],
                [() => ME.setDropdownOptions(entity, [null]), TypeError],
                [() => ME.setDropdownOptions(entity, [{text: 4}]), TypeError],
                [() => ME.setDropdownOptions(entity, [{text: "", interactable: 1}]), TypeError],
                [() => ME.setDropdownOptions(entity, [{text: "", spriteGuid: "bad"}]), TypeError],
                [() => ME.setDropdownOptions(entity, [{text: "", spriteSliceId: 4294967296}]), RangeError],
            ];
            for (const [invoke, type] of cases) {
                let caught;
                try { invoke(); } catch (error) { caught = error; }
                if (!(caught instanceof type)) throw Error("wrong error: " + caught);
            }
            ME.log.info("error classes verified");
        };
    "#);
    let mut app = app();
    let entity = app.world.spawn(Controls::default()).id();
    app.world.spawn(TestScene::new("plain", 1));
    start(&mut app.world, &project);
    let event = CanvasValueEvent::new(entity, CanvasControlValue::Toggle(false));
    call_canvas_global_value(&mut app.world, &event, "write").unwrap();
    let pending = drain_canvas_value_events(&mut app.world);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].entity(), entity);
    assert_eq!(pending[0].depth(), 2);
    assert_eq!(*pending[0].value(), CanvasControlValue::Dropdown { index: 1, option_text: "Bow".into() });
    let control = app.world.get::<Controls>(entity).unwrap();
    assert_eq!(control.slider, f32::MAX);
    assert!(control.toggle);
    assert_eq!(control.options.len(), MAX_SCRIPT_DROPDOWN_OPTIONS);
    assert_eq!(control.options[0], ScriptDropdownOption { text: "Basic".into(), interactable: true, sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0 });
    assert_eq!(control.options[1], ScriptDropdownOption { text: "Bow".into(), interactable: false, sprite_guid: Some("00112233445566778899aabbccddeeff".parse().unwrap()), sprite_path: "assets/bow.png".into(), sprite_slice_id: u32::MAX });
    assert!(call_canvas_global_value(&mut app.world, &event, "invalid").is_err());
    assert_eq!(trace(&mut app.world), ["error classes verified", "invalid host write in setSliderValue"]);
    assert_eq!(app.world.get::<Controls>(entity).unwrap().slider, f32::MAX);
    call_canvas_global_value(&mut app.world, &event, "clear").unwrap();
    assert_eq!(app.world.get::<Controls>(entity).unwrap().index, -1);
    assert!(drain_canvas_value_events(&mut app.world).is_empty());
}

#[test]
fn old_toggle_slot_faults_discard_writes_and_keep_new_toggle_dispatch() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.trigger = () => ME.setToggleOn(ME.findEntityByName("new"), true, true);
        globalThis.badBinding = (entity) => {
            ME.setSliderValue(entity, 9, true);
            throw Error("global fault");
        };
    "#);
    project.write("assets/healthy.js", r#"
        export default {onToggleChanged(ctx, isOn) {
            if (ctx.getToggleOn() !== isOn || ctx.getToggleOn(ctx.findEntityByName("old")) || !ctx.getToggleOn(ctx.findEntityByName("new"))) throw Error("non-atomic group write");
            ctx.log.info(ctx.slotId + ":" + isOn);
        }};
    "#);
    project.write("assets/faults.js", r#"
        export default {onToggleChanged(ctx) {
            ctx.setSliderValue(ctx.entity, ctx.slotId, true);
            if (ctx.slotId === 8) throw Error("slot fault");
            if (ctx.slotId === 3) { while (true) {} }
            try { ctx.setToggleOn(ctx.entity, 0); } catch (_) {}
        }};
    "#);
    let mut app = app();
    let old = app.world.spawn((TestScene::new("old", 1), Controls { toggle: true, ..Default::default() },
        ScriptComponents::from_slots(vec![slot(8, "assets/faults.js"), slot(3, "assets/faults.js"), slot(4, "assets/faults.js"), slot(6, "assets/healthy.js")], 9))).id();
    let new = app.world.spawn((TestScene::new("new", 2), Controls { peer: Some(old), ..Default::default() },
        ScriptComponents::from_slots(vec![slot(7, "assets/healthy.js")], 8))).id();
    start(&mut app.world, &project);
    call_canvas_global_value(&mut app.world, &CanvasValueEvent::new(new, CanvasControlValue::Slider(0.0)), "trigger").unwrap();
    let events = drain_canvas_value_events(&mut app.world);
    assert_eq!(events.iter().map(|event| (event.entity(), event.value())).collect::<Vec<_>>(), [(old, &CanvasControlValue::Toggle(false)), (new, &CanvasControlValue::Toggle(true))]);
    assert!(call_canvas_global_value(&mut app.world, &events[0], "badBinding").is_err());
    for event in &events { call_canvas_entity_value(&mut app.world, event); }
    call_canvas_entity_value(&mut app.world, &events[0]);
    let entries = logs(&mut app.world);
    assert_eq!(entries.iter().filter_map(|entry| entry.fault_kind).collect::<Vec<_>>(), [ScriptFaultKind::RuntimeException, ScriptFaultKind::RuntimeException,
        ScriptFaultKind::ExecutionTimeout, ScriptFaultKind::RuntimeException]);
    assert_eq!(entries.iter().filter(|entry| entry.fault_kind.is_none()).map(|entry| entry.message.as_str()).collect::<Vec<_>>(), ["6:false", "7:true", "6:false"]);
    for slot in [8, 3, 4] { assert!(app.world.non_send::<ScriptHost>().slot_status(old, slot).unwrap().fault.is_some()); }
    assert_eq!(app.world.get::<Controls>(old).unwrap().slider, 0.0);
    assert!(!app.world.get::<Controls>(old).unwrap().toggle);
    assert!(app.world.get::<Controls>(new).unwrap().toggle);
    assert!(drain_canvas_value_events(&mut app.world).is_empty());
}

#[test]
fn callback_depth_caps_notifications_but_commits_values_and_warns_once() {
    let project = Project::new();
    project.write("scripts/main.js", r#"
        globalThis.binding = (entity, value) => {
            if (value === 4) ME.setToggleOn(entity, true, true);
        };
    "#);
    project.write("assets/cascade.js", r#"
        export default {
            onSliderChanged(ctx, value) {
                if (ctx.getSliderValue() !== value) throw Error("value not committed");
                ctx.log.info("level " + value);
                ctx.setSliderValue(ctx.entity, value + 1, true);
            },
            onUpdate(ctx) { if (ctx.getSliderValue() === 6) ctx.setSliderValue(ctx.entity, 7, true); },
        };
    "#);
    let mut app = app();
    let entity = app.world.spawn((Controls { slider: 1.0, ..Default::default() }, ScriptComponents::from_slots(vec![slot(1, "assets/cascade.js")], 2))).id();
    start(&mut app.world, &project);
    let mut events = vec![CanvasValueEvent::new(entity, CanvasControlValue::Slider(1.0))];
    for depth in 1..=MAX_UI_CALLBACK_DEPTH {
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].depth(), depth);
        call_canvas_global_value(&mut app.world, &events[0], "binding").unwrap();
        call_canvas_entity_value(&mut app.world, &events[0]);
        events = drain_canvas_value_events(&mut app.world);
    }
    assert!(events.is_empty());
    let control = app.world.get::<Controls>(entity).unwrap();
    assert_eq!(control.slider, 5.0);
    assert!(control.toggle);
    let entries = logs(&mut app.world);
    assert_eq!(entries.iter().filter(|entry| entry.level == ScriptLogLevel::Warn).count(), 1);
    assert_eq!(entries.iter().filter(|entry| entry.level == ScriptLogLevel::Info).map(|entry| entry.message.as_str()).collect::<Vec<_>>(), ["level 1", "level 2", "level 3", "level 4"]);
    call_canvas_entity_value(&mut app.world, &CanvasValueEvent::new(entity, CanvasControlValue::Slider(5.0)));
    end_play_session(&mut app.world);
    start(&mut app.world, &project);
    assert!(drain_canvas_value_events(&mut app.world).is_empty());
    script_update_system(&mut app.world);
    let events = drain_canvas_value_events(&mut app.world);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].depth(), 1);
    assert_eq!(*events[0].value(), CanvasControlValue::Slider(7.0));
}

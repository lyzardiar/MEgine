use super::*;
use crate::{DebugBreakpoint, DebugRequest, DebugResponse, ScriptDebugChannelHook, ScriptDebugCommand, ScriptDebugEvent, ScriptFieldEntry, ScriptFieldValue, SourceMapV3,
    host_api::ScriptTime, script_debug_channel, sourcemap::Segment, vm_runtime::{Hook, SlotArgs}};
use me_ecs::Entity;
use std::cell::RefCell;

const PATH: &str = "scripts/main.ts";
const KEY: SlotKey = (Entity::PLACEHOLDER, 3);

struct Frozen(crate::LoadedScriptModule);

impl ScriptSourceLoader for Frozen {
    fn load(&self, _: Option<me_base::AssetGuid>, path: &str) -> Result<crate::LoadedScriptModule, ScriptError> {
        assert_eq!(path, PATH);
        Ok(self.0.clone())
    }
}

fn source(js: &str, map: Option<SourceMapV3>) -> Arc<dyn ScriptSourceLoader> {
    Arc::new(Frozen(crate::LoadedScriptModule { module_specifier: PATH.into(), executable_js: js.into(),
        source_map_v3: map.map(|map| map.to_json()), content_blake3: *blake3::hash(js.as_bytes()).as_bytes() }))
}

fn author() -> ScriptSlot { ScriptSlot { script_path: PATH.into(), ..Default::default() } }

fn live_slot(vm: &mut QuickJsVm, input: Arc<dyn ScriptSourceLoader>) -> (Behavior, Instance) {
    let module = input.load(None, PATH).unwrap();
    vm.configure_loader(input);
    let behavior = vm.load_behavior(module).0.unwrap();
    let instance = vm.instantiate(&behavior).unwrap();
    (behavior, instance)
}

fn callback(hook: Hook) -> SlotCallback<'static> {
    SlotCallback { args: SlotArgs::Lifecycle(hook), token: 0, entity: Entity::PLACEHOLDER, slot_id: 3, time: ScriptTime::default() }
}

#[test]
fn reload_candidate_migrates_own_scalars_before_awake_and_uses_snapshot_fields() {
    let mut live = QuickJsVm::new().unwrap();
    let old_source = source(r#"globalThis.onlyOldGeneration = "live"; export default {
        reloadState: {counter:"number", changed:"number", absent:"string", invalid:"number", label:"string", enabled:"boolean", nonScalar:"number"},
        counter:12, changed:42, invalid:NaN, label:"甲", enabled:false, nonScalar:{x:5}
    };"#, None);
    let (old_behavior, old) = live_slot(&mut live, old_source);
    let frozen = source(r#"if (globalThis.onlyOldGeneration !== undefined) throw Error("old module global leaked"); export default {
        fields: {speed:{type:"i32",default:2}, fresh:{type:"bool",default:true}},
        reloadState: {counter:"number", changed:"string", absent:"string", invalid:"number", label:"string", enabled:"boolean", nonScalar:"number"},
        counter:0, changed:"new type", absent:"new value", invalid:8, label:"new label", enabled:true, nonScalar:7,
        onAwake() {
            if (this.counter !== 12 || this.changed !== "new type" || this.absent !== "new value" || this.invalid !== 8
                || this.label !== "甲" || this.enabled !== false || this.nonScalar !== 7 || this.speed !== 7 || this.fresh !== true
                || Object.hasOwn(this, "removed")) throw new Error("incorrect prepared state");
            this.counter++;
        }
    };"#, None);
    let author = ScriptSlot { fields: vec![ScriptFieldEntry { name: "speed".into(), value: ScriptFieldValue::I32(7) },
        ScriptFieldEntry { name: "removed".into(), value: ScriptFieldValue::Str("preserved".into()) }], ..author() };
    let snapshot = author.clone();
    let mut candidate = QuickJsVm::new_reload_candidate(frozen, &live).unwrap();
    let slot = candidate.prepare_reload_slot(KEY, &author, Some((&live, &old_behavior, &old)), None, |_, _| FieldTarget::None).unwrap();
    assert_eq!(slot.fields.len(), 2);
    assert!(candidate.call_reload_hook(&slot, callback(Hook::Awake)).unwrap());
    assert_eq!(author, snapshot);
    live.context().with(|ctx| assert_eq!(old.clone().restore(&ctx).unwrap().get::<_, i32>("counter").unwrap(), 12));
    assert!(candidate.can_publish_reload(&live));
    candidate.publish_reload(&live, &[]);
    candidate.context().with(|ctx| assert_eq!(slot.instance.clone().restore(&ctx).unwrap().get::<_, i32>("counter").unwrap(), 13));
}

#[test]
fn reload_candidate_faults_leave_the_old_vm_alive() {
    let mut live = QuickJsVm::new().unwrap();
    let (behavior, old) = live_slot(&mut live, source("export default {counter:1,onFixedUpdate(){this.counter++}};", None));
    let bad_field = ScriptSlot { fields: vec![ScriptFieldEntry {name:"speed".into(), value:ScriptFieldValue::I32(3)}], ..author() };
    let cases = [
        ("export default {;", &bad_field, None, "syntax"),
        ("export default {fields:{speed:{type:'bool'}}};", &bad_field, Some(ScriptFaultKind::ModuleEval), "Schema type"),
        ("export default {fields:{speed:{type:'invalid'}}};", &bad_field, Some(ScriptFaultKind::ModuleEval), "unknown script field type"),
        ("await 0; export default {};", &bad_field, Some(ScriptFaultKind::ModuleEval), "top-level await"),
        ("Promise.resolve(1).then(()=>{}); export default {};", &bad_field, Some(ScriptFaultKind::ModuleEval), "empty job queue"),
        ("while (true) {} export default {};", &bad_field, Some(ScriptFaultKind::ExecutionTimeout), "50 ms"),
        ("const buffer = new ArrayBuffer(64*1024*1024); export default {onStart(){return buffer}};", &bad_field, Some(ScriptFaultKind::OutOfMemory), "memory"),
    ];
    for (index, (js, author, kind, witness)) in cases.into_iter().enumerate() {
        let mut candidate = QuickJsVm::reload_candidate_with_limit(source(js, None), &live, 16 * 1024 * 1024).unwrap();
        let fault = candidate.prepare_reload_slot(KEY, author, None, None, |_, _| FieldTarget::None).err().expect(witness);
        if let Some(kind) = kind {
            assert_eq!(fault.kind, kind, "{fault}");
            assert!(fault.message.contains(witness), "{fault}");
        }
        assert!(!candidate.can_publish_reload(&live), "{fault}");
        live.call_behavior(&old, &behavior, callback(Hook::FixedUpdate)).unwrap();
        live.context().with(|ctx| assert_eq!(old.clone().restore(&ctx).unwrap().get::<_, i32>("counter").unwrap(), 2 + index as i32));
    }

    let mut candidate = QuickJsVm::new_reload_candidate(source("export default { async onAwake() {} };", None), &live).unwrap();
    let slot = candidate.prepare_reload_slot(KEY, &author(), None, None, |_, _| FieldTarget::None).unwrap();
    assert!(candidate.call_reload_hook(&slot, callback(Hook::Awake)).unwrap_err().message.contains("synchronously"));
    assert!(!candidate.can_publish_reload(&live));
}

#[test]
fn reload_candidate_rejects_accessors_author_conflicts_and_state_limits() {
    let mut live = QuickJsVm::new().unwrap();
    let (old_behavior, old) = live_slot(&mut live, source("export default {reloadState:{counter:'number'},get counter(){throw Error('getter ran')}};", None));
    let declaration = "export default {reloadState:{counter:'number'},counter:0};";
    let mut candidate = QuickJsVm::new_reload_candidate(source(declaration, None), &live).unwrap();
    let fault = candidate.prepare_reload_slot(KEY, &author(), Some((&live, &old_behavior, &old)), None, |_, _| FieldTarget::None).err().unwrap();
    assert!(fault.message.contains("own data properties"), "{fault}");
    assert!(!fault.message.contains("getter ran"), "{fault}");

    for (js, expected) in [
        ("export default { get reloadState(){ throw Error('getter ran') } };", "own data properties"),
        ("export default { reloadState: {get x(){ throw Error('getter ran') }} };", "own data properties"),
        ("export default { reloadState: {x:'number'}, get x(){ throw Error('getter ran') } };", "own data properties"),
        ("export default { fields:{x:{type:'f32'}}, reloadState:{x:'number'}, x:0 };", "conflicts"),
        ("export default { reloadState:Object.fromEntries(Array.from({length:33},(_,i)=>['key'+i,'number'])) };", "32 keys"),
        ("export default { reloadState:{text:'string'}, text:'界'.repeat(5462) };", "16 KiB"),
    ] {
        let mut candidate = QuickJsVm::new_reload_candidate(source(js, None), &live).unwrap();
        let fault = candidate.prepare_reload_slot(KEY, &author(), None, None, |_, _| FieldTarget::None).err().unwrap();
        assert!(fault.message.contains(expected), "{fault}");
        assert!(!fault.message.contains("getter ran") && !candidate.can_publish_reload(&live), "{fault}");
    }
}

fn line_map(js: &str, first_original_line: u32) -> SourceMapV3 {
    let lines = js.lines().enumerate().map(|(line, _)| vec![Segment {generated:0, original:Some((first_original_line - 1 + line as u32, 0))}]).collect();
    SourceMapV3::new("frozen.js".into(), PATH.into(), lines)
}

#[test]
fn reload_candidate_debugger_stays_quiet_until_new_source_map_is_published() {
    let (transport, client) = script_debug_channel();
    let mut live = QuickJsVm::new().unwrap();
    let hook = Rc::new(RefCell::new(ScriptDebugChannelHook::new(transport)));
    live.enable_debugger(hook, None).unwrap();
    let old_js = "export default {onAwake(){\n  let old = 1;\n}};";
    let (_old_behavior, _old) = live_slot(&mut live, source(old_js, Some(line_map(old_js, 9))));
    let _ = client.events.try_iter().count();
    let request = |id| DebugRequest { id, command: ScriptDebugCommand::SetBreakpoints {
        path: PATH.into(), breakpoints: vec![DebugBreakpoint { line: 10, ..Default::default() }],
    }};
    let binding = |id| match client.events.try_recv().unwrap() {
        ScriptDebugEvent::Response { id: actual, result: Ok(DebugResponse::Breakpoints(bindings)) } if actual == id => bindings[0].clone(),
        event => panic!("unexpected debug event {event:?}"),
    };
    client.requests.send(request(1)).unwrap();
    live.script.debug.as_ref().unwrap().poll();
    let old_binding = binding(1);
    assert!(old_binding.site_id.is_some(), "{old_binding:?}");

    let bad_js = "debugger;\nexport default {onAwake(){\n  throw Error('candidate only');\n}};";
    let mut failed = QuickJsVm::new_reload_candidate(source(bad_js, Some(line_map(bad_js, 20))), &live).unwrap();
    let failed_slot = failed.prepare_reload_slot(KEY, &author(), None, None, |_, _| FieldTarget::None).unwrap();
    let fault = failed.call_reload_hook(&failed_slot, callback(Hook::Awake)).unwrap_err();
    assert_eq!(fault.location.unwrap().line, 22);
    assert!(client.events.try_recv().is_err());
    client.requests.send(request(2)).unwrap();
    live.script.debug.as_ref().unwrap().poll();
    assert_eq!(binding(2), old_binding);

    let next_js = "export default {onAwake(){\n  debugger;\n  let next = 1;\n}};";
    let mut next = QuickJsVm::new_reload_candidate(source(next_js, Some(line_map(next_js, 9))), &live).unwrap();
    let next_slot = next.prepare_reload_slot(KEY, &author(), None, None, |_, _| FieldTarget::None).unwrap();
    next.call_reload_hook(&next_slot, callback(Hook::Awake)).unwrap();
    assert!(client.events.try_recv().is_err());
    assert!(next.can_publish_reload(&live));
    next.publish_reload(&live, &[]);
    let changed = client.events.try_iter().find_map(|event| match event {
        ScriptDebugEvent::BreakpointsChanged { path, bindings } if path == PATH => Some(bindings[0].clone()),
        _ => None,
    }).unwrap();
    assert!(changed.site_id.is_some() && changed.site_id != old_binding.site_id, "{changed:?}");
    assert_eq!(changed.location.unwrap().line, 10);
}

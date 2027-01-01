use super::*;
use crate::script_host::SceneScriptHost;
use me_app::App;
use me_base::AssetGuid;
use me_script::{LoadedScriptModule, ScriptComponents, ScriptError, ScriptFieldEntry, ScriptFieldValue, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot,
    ScriptSourceLoader, begin_play_session, call_canvas_entity_click, end_play_session, sync_play_session};
use std::{path::Path, sync::Arc};

struct Source(String);

impl ScriptSourceLoader for Source {
    fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
        Ok(LoadedScriptModule { module_specifier: path.into(), executable_js: self.0.clone(), source_map_v3: None, content_blake3: [1; 32] })
    }
}

fn slot() -> ScriptSlot { ScriptSlot { slot_id: 1, script_path: "assets/EntityEdits.js".into(), ..Default::default() } }

fn script_app(source: impl Into<String>) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let script = ScriptComponents::from_slots(vec![slot()], 2);
    let actor = app.world.spawn((SceneName("Actor".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY, script)).id();
    let mut options = ScriptSessionOptions::editor(Path::new(env!("CARGO_MANIFEST_DIR")), None).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(Source(source.into())));
    begin_play_session(&mut app.world, options).unwrap();
    (app, actor)
}

fn click(world: &mut World, actor: Entity, step: u32) -> Vec<me_script::ScriptLog> {
    call_canvas_entity_click(world, actor, step);
    sync_play_session(world);
    world.non_send_mut::<ScriptHost>().drain_logs()
}

#[test]
fn runtime_entity_commands_apply_in_order_and_reject_stale_handles() {
    let (mut app, actor) = script_app(r#"
        let root, child, copy, resolved;
        const check = (value, description) => { if (!value) throw Error(description); };
        export default { onCanvasClick(ctx, count) {
            if (count === 1) {
                root = ctx.createEntity({name: 'Root', tag: 'test'});
                child = ctx.createEntity({name: 'Child', tag: 'test', parent: root.pending});
                check(root.ok && child.ok && ctx.getEntityCreateResult(root.requestId) === null, 'deferred requests');
                check(ctx.findEntitiesWithTag('test').length === 0, 'premature tag match');
                check(ctx.addComponent(child.pending, 'AudioSource').ok, 'audio not staged');
                check(ctx.addComponent(child.pending, 'AudioSource').ok, 'duplicate add not accepted');
                check(ctx.addComponent(child.pending, 'ScriptComponents').reason === 'UnsupportedComponent', 'uncontrolled component');
                check(ctx.setEntityParent(root.pending, root.pending).reason === 'HierarchyCycle', 'self parent accepted');
                check(ctx.setEntityParent(root.pending, child.pending).reason === 'HierarchyCycle', 'pending cycle accepted');
                check(ctx.setEntityParent(child.pending, null).ok, 'detach failed');
                check(ctx.setEntityParent(root.pending, child.pending).ok, 'projected detach was ignored');
                check(ctx.addComponent({__meRuntimeRequest: root.requestId}, 'AudioSource').reason === 'InvalidTarget', 'forged pending handle');
                copy = ctx.cloneEntity(child.pending, {name: 'Copy'});
                check(copy.ok, 'clone pending entity');
            } else if (count === 2) {
                resolved = ctx.getEntityCreateResult(child.requestId).entity;
                const clone = ctx.getEntityCreateResult(copy.requestId).entity;
                check(ctx.getPrefabSpawnResult(copy.requestId) === null, 'result namespace leaked');
                check(ctx.getNodeInfo(clone).children.length === 1, 'clone lost descendants');
                check(ctx.findEntitiesWithTag('test').length === 4 && ctx.findEntityWithTag('TEST') === null, 'tag query');
                check(ctx.findEntityWithTag('test').lo === ctx.findEntitiesWithTag('test')[0].lo, 'tag ordering');
                check(ctx.removeComponent(child.pending, 'AudioSource').ok, 'committed pending handle');
                check(ctx.destroyEntity(clone).ok, 'destroy clone');
                check(ctx.addComponent(clone, 'AudioSource').reason === 'TargetMissing', 'entity already queued for destruction');
            } else if (count === 3) {
                const {entity} = ctx.getEntityCreateResult(root.requestId);
                check(ctx.getEntityCreateResult(copy.requestId).reason === 'TargetMissing', 'destroyed result returned a handle');
                check(ctx.destroyEntity(copy.pending).reason === 'TargetMissing', 'stale pending accepted');
                check(ctx.removeComponent({...resolved, __meWorld: 'foreign'}, 'AudioSource').reason === 'InvalidTarget', 'foreign world accepted');
                check(ctx.setEntityParent(resolved, entity).reason === 'HierarchyCycle', 'live cycle accepted');
                check(ctx.destroyEntity(resolved).ok, 'destroy live root');
                ctx.log.info('runtime entity checks complete');
            }
        }};
    "#);
    let world = &mut app.world;
    for step in 1..=3 {
        let logs = click(world, actor, step);
        assert!(logs.iter().all(|log| log.fault_kind.is_none()), "step {step}: {logs:?}");
        assert_eq!(world.query::<&SceneTag>().iter(world).filter(|tag| tag.0 == "test").count(), [4, 2, 0][step as usize - 1]);
        assert_eq!(world.query::<&me_audio::AudioSource>().iter(world).count(), if step == 1 { 2 } else { 0 });
        if step == 3 { assert!(logs.iter().any(|log| log.message == "runtime entity checks complete"), "{logs:?}"); }
    }
    end_play_session(world);
}

#[test]
fn runtime_entity_commands_roll_back_with_the_script_callback() {
    let (mut app, actor) = script_app(r#"
        export default { onCanvasClick(ctx) {
            const created = ctx.createEntity({tag: 'rolled-back'});
            const clone = ctx.cloneEntity(created.pending, {parent: ctx.entity});
            if (!created.ok || !clone.ok || !ctx.addComponent(ctx.entity, 'AudioSource').ok || !ctx.destroyEntity(ctx.entity).ok) throw Error('staging failed');
            throw Error('roll back entity edits');
        }};
    "#);
    let world = &mut app.world;
    let logs = click(world, actor, 1);
    assert!(logs.iter().any(|log| log.fault_kind.is_some() && log.message.contains("roll back entity edits")), "{logs:?}");
    assert!(world.get_entity(actor).is_ok());
    assert!(world.get::<me_audio::AudioSource>(actor).is_none());
    assert_eq!(world.query::<&SceneTag>().iter(world).count(), 0);
    end_play_session(world);
}

#[test]
fn runtime_entity_clone_rebinds_fields_and_preserves_scene_ownership() {
    let mut world = World::new();
    let source = create(&mut world, Some(11), None, ScriptEntityCreate { name: "Source".into(), tag: "test".into() }).unwrap();
    let child = create(&mut world, Some(11), Some(source), ScriptEntityCreate { name: "Child".into(), tag: "test".into() }).unwrap();
    let other = create(&mut world, Some(12), None, ScriptEntityCreate { name: "Other".into(), tag: String::new() }).unwrap();
    world.get_mut::<LocalTransform>(child).unwrap().translation = [1.0, 0.0, 0.0];
    let mut assignment = slot();
    assignment.fields.push(ScriptFieldEntry { name: "child".into(), value: ScriptFieldValue::EntityRef(me_script::ScriptEntityRef::bind_stable(child, record_id(&world, child))) });
    world.entity_mut(source).insert(ScriptComponents::from_slots(vec![assignment], 2));
    assert_eq!(reparent(&mut world, child, Some(other)), Err("CrossSceneParent".into()));
    assert_eq!(clone_subtree(&mut world, Some(11), source, Some(other), None), Err("CrossSceneParent".into()));
    let clone = clone_subtree(&mut world, Some(11), source, None, Some("Copy".into())).unwrap();
    let clone_child = world.query::<(Entity, &ParentEntity)>().iter(&world).find_map(|(entity, parent)| (parent.0 == clone).then_some(entity)).unwrap();
    let field = &world.get::<ScriptComponents>(clone).unwrap().slots[0].fields[0].value;
    assert_eq!(*field, ScriptFieldValue::EntityRef(me_script::ScriptEntityRef::bind_stable(clone_child, record_id(&world, clone_child))));
    assert_eq!(owner(&world, Some(clone_child)), Some(11));
    assert_ne!(record_id(&world, clone_child), record_id(&world, child));
    assert_eq!(world.get::<LocalTransform>(clone_child).unwrap().translation, [1.0, 0.0, 0.0]);
    assert!(reparent(&mut world, clone_child, None).unwrap());
    assert_eq!(world.get::<LocalTransform>(clone_child).unwrap().translation, [1.0, 0.0, 0.0]);
}

#[test]
fn runtime_entity_supports_all_18_controlled_components_and_has_component() {
    let all = ScriptRuntimeComponent::ALL;
    assert_eq!(all.len(), 18);
    let mut world = World::new();
    let entity = create(&mut world, None, None, ScriptEntityCreate { name: "All".into(), tag: String::new() }).unwrap();
    for &kind in &all {
        assert_eq!(ScriptRuntimeComponent::parse(kind.as_str()), Some(kind));
        assert!(!has_component(&world, entity, kind));
        if supports_component(kind) {
            edit_component(&mut world, entity, kind, true).unwrap();
            assert!(has_component(&world, entity, kind), "missing after add: {kind:?}");
            // Idempotent re-add
            edit_component(&mut world, entity, kind, true).unwrap();
            assert!(has_component(&world, entity, kind));
            edit_component(&mut world, entity, kind, false).unwrap();
            assert!(!has_component(&world, entity, kind), "present after remove: {kind:?}");
            // Idempotent re-remove
            edit_component(&mut world, entity, kind, false).unwrap();
        } else {
            assert_eq!(edit_component(&mut world, entity, kind, true), Err("UnsupportedComponent".into()));
        }
    }

    let js_list = |items: &[&str]| items.iter().map(|n| format!("'{n}'")).collect::<Vec<_>>().join(", ");
    let supported: Vec<&str> = all.iter().copied().filter(|&k| supports_component(k)).map(|k| k.as_str()).collect();
    let unsupported: Vec<&str> = all.iter().copied().filter(|&k| !supports_component(k)).map(|k| k.as_str()).collect();
    let js_source = format!(r#"
        const check = (cond, msg) => {{ if (!cond) throw Error(msg); }};
        const supported = [{supported}];
        const unsupported = [{unsupported}];
        let pending;
        export default {{ onCanvasClick(ctx, count) {{
            if (count === 1) {{
                for (const name of supported) {{
                    check(ctx.hasComponent(name) === false, 'expected absent ' + name);
                    check(ME.hasComponent(ctx.entity, name) === false, 'ME expected absent ' + name);
                    check(ctx.addComponent(ctx.entity, name).ok, 'add failed ' + name);
                    check(ctx.hasComponent(name) === false, 'live snapshot must stay isolated for ' + name);
                }}
                for (const name of unsupported) {{
                    check(ctx.hasComponent(name) === false, 'expected absent unsupported ' + name);
                    check(ME.hasComponent(ctx.entity, name) === false, 'ME expected absent unsupported ' + name);
                    check(ctx.addComponent(ctx.entity, name).reason === 'UnsupportedComponent', 'expected UnsupportedComponent for ' + name);
                    check(ctx.hasComponent(name) === false, 'unsupported must stay absent ' + name);
                }}
                pending = ctx.createEntity({{ name: 'Tmp' }});
                check(ctx.hasComponent(pending.pending, 'PointLight') === false, 'pending initially absent');
                check(ctx.addComponent(pending.pending, 'PointLight').ok, 'pending add');
                check(ctx.hasComponent(pending.pending, 'PointLight') === true, 'pending staged add visible');
                check(ctx.removeComponent(pending.pending, 'PointLight').ok, 'pending remove');
                check(ctx.hasComponent(pending.pending, 'PointLight') === false, 'pending staged remove visible');
                check(ctx.addComponent(pending.pending, 'MeshRenderer').ok, 'pending add mesh');
                let threwRange = false;
                try {{ ctx.hasComponent('NoSuchComponent'); }} catch (e) {{ threwRange = e instanceof RangeError; }}
                check(threwRange, 'unknown component name must throw RangeError');
                check(ctx.addComponent(ctx.entity, 'NoSuchComponent').reason === 'UnsupportedComponent', 'bad add');
                check(ctx.removeComponent(ctx.entity, 'NoSuchComponent').reason === 'UnsupportedComponent', 'bad remove');
            }} else if (count === 2) {{
                const tmp = ctx.getEntityCreateResult(pending.requestId).entity;
                check(ctx.hasComponent(tmp, 'MeshRenderer') === true, 'committed pending mesh');
                check(ctx.hasComponent(tmp, 'PointLight') === false, 'removed pending light');
                for (const name of supported) {{
                    check(ctx.hasComponent(name) === true, 'expected attached ' + name);
                    check(ME.hasComponent(name) === true, 'ME 1-arg expected attached ' + name);
                    check(ctx.removeComponent(ctx.entity, name).ok, 'remove failed ' + name);
                }}
                for (const name of unsupported) {{
                    check(ctx.hasComponent(name) === false, 'expected absent unsupported step 2 ' + name);
                    check(ME.hasComponent(name) === false, 'ME expected absent unsupported step 2 ' + name);
                    check(ctx.removeComponent(ctx.entity, name).reason === 'UnsupportedComponent', 'expected UnsupportedComponent remove ' + name);
                }}
            }} else if (count === 3) {{
                for (const name of supported.concat(unsupported)) check(ctx.hasComponent(name) === false, 'expected removed ' + name);
                check(ctx.addComponent(ctx.entity, 'PointLight').ok, 'stage rollback add');
                throw Error('rollback components');
            }}
        }}}};
    "#, supported = js_list(&supported), unsupported = js_list(&unsupported));
    let (mut app, actor) = script_app(js_source);
    let w = &mut app.world;
    let logs1 = click(w, actor, 1);
    assert!(logs1.iter().all(|l| l.fault_kind.is_none()), "step 1: {logs1:?}");
    for &kind in &all {
        if supports_component(kind) { assert!(has_component(w, actor, kind), "step 1 missing {kind:?}"); }
        else { assert!(!has_component(w, actor, kind), "step 1 unexpected unsupported {kind:?}"); }
    }
    let logs2 = click(w, actor, 2);
    assert!(logs2.iter().all(|l| l.fault_kind.is_none()), "step 2: {logs2:?}");
    for &kind in &all { assert!(!has_component(w, actor, kind), "step 2 still has {kind:?}"); }
    let logs3 = click(w, actor, 3);
    assert!(logs3.iter().any(|l| l.fault_kind.is_some() && l.message.contains("rollback components")), "step 3: {logs3:?}");
    assert!(!has_component(w, actor, ScriptRuntimeComponent::PointLight));
    end_play_session(w);
}

use super::*;
use crate::ScriptRuntimeComponent;
use crate::host_api::{HostBridge, entity_object};
use me_ecs::{Entity, World};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct StubWave13Adapter {
    components: RefCell<Vec<(Entity, ScriptRuntimeComponent)>>,
    hosted_ports: RefCell<Vec<u16>>,
    connected_addrs: RefCell<Vec<String>>,
    disconnect_count: RefCell<u32>,
    rpcs_sent: RefCell<Vec<(Entity, String, String, String)>>,
    rpcs_queued: RefCell<Vec<(Option<Entity>, ScriptNetRpc)>>,
    props: RefCell<HashMap<(Entity, String), ScriptNetPropValue>>,
    inputs: RefCell<Vec<([f32; 3], f32, u32)>>,
    dlc_mounted: RefCell<Vec<ScriptDlcMountInfo>>,
    dlc_files: RefCell<HashMap<String, String>>,
    dlc_mount_requests: RefCell<Vec<(String, String, Option<String>, i32)>>,
    dlc_unmount_requests: RefCell<Vec<String>>,
}

impl StubWave13Adapter {
    fn grant_net(&self, entity: Entity) {
        let mut comps = self.components.borrow_mut();
        comps.push((entity, ScriptRuntimeComponent::NetworkObject3D));
        comps.push((entity, ScriptRuntimeComponent::NetworkTransform3D));
    }
}

impl crate::ScriptHostAdapter for StubWave13Adapter {
    fn has_runtime_component(
        &self,
        _world: &World,
        target: Entity,
        component: ScriptRuntimeComponent,
    ) -> bool {
        self.components.borrow().contains(&(target, component))
    }

    fn net_host(&self, _world: &mut World, port: u16) -> Result<bool, String> {
        self.hosted_ports.borrow_mut().push(port);
        Ok(true)
    }

    fn net_connect(&self, _world: &mut World, addr: &str) -> Result<bool, String> {
        self.connected_addrs.borrow_mut().push(addr.to_owned());
        Ok(true)
    }

    fn net_disconnect(&self, _world: &mut World) -> Result<(), String> {
        *self.disconnect_count.borrow_mut() += 1;
        Ok(())
    }

    fn net_get_status(&self, _world: &World) -> ScriptNetStatus {
        ScriptNetStatus {
            role: "server".into(),
            connected: true,
            peer_id: 1,
            rtt_ms: 12.5,
            server_tick: 42,
            peer_count: 3,
        }
    }

    fn net_entity_id(&self, _world: &World, entity: Entity) -> Option<u64> {
        Some(entity.to_bits())
    }

    fn net_send_rpc(
        &self,
        _world: &mut World,
        entity: Entity,
        method: &str,
        payload: &str,
        target: &str,
    ) -> Result<bool, String> {
        self.rpcs_sent
            .borrow_mut()
            .push((entity, method.to_owned(), payload.to_owned(), target.to_owned()));
        Ok(true)
    }

    fn peek_net_rpcs(&self, _world: &World, entity: Option<Entity>) -> Vec<ScriptNetRpc> {
        self.rpcs_queued
            .borrow()
            .iter()
            .filter(|(owner, _)| entity.is_none() || *owner == entity)
            .map(|(_, rpc)| rpc.clone())
            .collect()
    }

    fn clear_net_rpcs(&self, _world: &mut World, entity: Option<Entity>) -> Result<(), String> {
        self.rpcs_queued
            .borrow_mut()
            .retain(|(owner, _)| entity.is_some() && *owner != entity);
        Ok(())
    }

    fn net_set_prop(
        &self,
        _world: &mut World,
        entity: Entity,
        key: &str,
        value: Option<ScriptNetPropValue>,
    ) -> Result<bool, String> {
        let mut props = self.props.borrow_mut();
        match value {
            Some(v) => {
                props.insert((entity, key.to_owned()), v);
            }
            None => {
                props.remove(&(entity, key.to_owned()));
            }
        }
        Ok(true)
    }

    fn net_get_prop(
        &self,
        _world: &World,
        entity: Entity,
        key: &str,
    ) -> Option<ScriptNetPropValue> {
        self.props.borrow().get(&(entity, key.to_owned())).cloned()
    }

    fn net_submit_input(
        &self,
        _world: &mut World,
        move_axis: [f32; 3],
        look_yaw: f32,
        buttons: u32,
    ) -> Result<bool, String> {
        self.inputs.borrow_mut().push((move_axis, look_yaw, buttons));
        Ok(true)
    }

    fn dlc_list_mounted(&self, _world: &World) -> Vec<ScriptDlcMountInfo> {
        self.dlc_mounted.borrow().clone()
    }

    fn dlc_mount_pak(
        &self,
        _world: &mut World,
        id: &str,
        rel_path: &str,
        expected_blake3: Option<&str>,
        priority: i32,
    ) -> Result<bool, String> {
        self.dlc_mount_requests.borrow_mut().push((
            id.to_owned(),
            rel_path.to_owned(),
            expected_blake3.map(str::to_owned),
            priority,
        ));
        Ok(true)
    }

    fn dlc_unmount(&self, _world: &mut World, id: &str) -> Result<bool, String> {
        self.dlc_unmount_requests.borrow_mut().push(id.to_owned());
        Ok(true)
    }

    fn dlc_read_text(&self, _world: &World, virtual_path: &str) -> Option<String> {
        self.dlc_files.borrow().get(virtual_path).cloned()
    }
}

#[test]
fn wave13_staged_commit_read_after_write_and_double_drain() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let other = world.spawn_empty().id();
    let adapter = StubWave13Adapter::default();
    adapter.grant_net(entity);
    adapter.props.borrow_mut().insert((entity, "hp".into()), ScriptNetPropValue::Int(100));
    adapter.rpcs_queued.borrow_mut().push((
        Some(entity),
        ScriptNetRpc {
            net_id: 7,
            sender_peer: 2,
            method: "Hit".into(),
            payload: r#"{"dmg":15}"#.into(),
        },
    ));
    adapter.rpcs_queued.borrow_mut().push((
        Some(other),
        ScriptNetRpc {
            net_id: 9,
            sender_peer: 3,
            method: "Ping".into(),
            payload: "{}".into(),
        },
    ));
    adapter.dlc_mounted.borrow_mut().push(ScriptDlcMountInfo {
        id: "base".into(),
        priority: 10,
        entry_count: 5,
    });
    adapter.dlc_files.borrow_mut().insert("dlc://base/manifest.txt".into(), "hello-dlc".into());

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let mut host = HostBridge::default();
    host.begin(&mut world, &adapter, Some(entity));
    let _bridge = host.with_raycast(&world, &adapter, || {
        context.with(|ctx| {
            let bridge = host.install(&ctx).unwrap();
            ctx.globals().set("ent", entity_object(&ctx, entity).unwrap()).unwrap();
            let result: String = ctx.eval(r#"
                (() => {
                    const status = ME.netGetStatus();
                    if (status.role !== 'server' || !status.connected || status.peerId !== 1 || status.rttMs !== 12.5 || status.serverTick !== 42 || status.peerCount !== 3) {
                        return 'bad-status';
                    }
                    if (!ME.netHost(7777) || !ME.netConnect('127.0.0.1:7777') || !ME.netDisconnect()) {
                        return 'bad-conn';
                    }
                    if (!ME.netSendRpc(ent, 'Fire', '{"x":1}', 'all')) return 'bad-rpc-all';
                    if (!ME.netSendRpc(ent, 'Ack', '{}')) return 'bad-rpc-default';
                    if (ME.netSendRpc(ent, 'Bad', '{}', 'invalid')) return 'bad-rpc-target';

                    const firstDrain = ME.netDrainRpcs(ent);
                    if (firstDrain.length !== 1 || firstDrain[0].netId !== 7 || firstDrain[0].senderPeer !== 2 || firstDrain[0].method !== 'Hit') {
                        return 'bad-drain-1';
                    }
                    const secondDrain = ME.netDrainRpcs(ent);
                    if (secondDrain.length !== 0) return 'bad-drain-2';

                    if (ME.netGetProp(ent, 'hp') !== 100) return 'bad-prop-initial';
                    if (!ME.netSetProp(ent, 'hp', 85)) return 'bad-prop-set-int';
                    if (ME.netGetProp(ent, 'hp') !== 85) return 'bad-prop-raw-int';
                    if (!ME.netSetProp(ent, 'hp', null)) return 'bad-prop-clear';
                    if (ME.netGetProp(ent, 'hp') !== null) return 'bad-prop-cleared';
                    if (!ME.netSetProp(ent, 'pos', { x: 1, y: 2.5, z: -3 })) return 'bad-prop-vec3';
                    const pos = ME.netGetProp(ent, 'pos');
                    if (!pos || pos.x !== 1 || pos.y !== 2.5 || pos.z !== -3) return 'bad-prop-vec3-read';
                    if (!ME.netSetProp(ent, 'name', 'Hero')) return 'bad-prop-str';
                    if (ME.netGetProp(ent, 'name') !== 'Hero') return 'bad-prop-str-read';
                    if (!ME.netSetProp(ent, 'alive', true)) return 'bad-prop-bool';
                    if (ME.netGetProp(ent, 'alive') !== true) return 'bad-prop-bool-read';
                    if (!ME.netSetProp(ent, 'ratio', 0.5)) return 'bad-prop-float';
                    if (ME.netGetProp(ent, 'ratio') !== 0.5) return 'bad-prop-float-read';

                    if (!ME.netSubmitInput([1, 0, -1], 1.5, 5)) return 'bad-input';

                    const mounted = ME.dlcListMounted();
                    if (mounted.length !== 1 || mounted[0].id !== 'base' || mounted[0].priority !== 10 || mounted[0].entryCount !== 5) {
                        return 'bad-dlc-list';
                    }
                    if (ME.dlcReadText('dlc://base/manifest.txt') !== 'hello-dlc') return 'bad-dlc-read';
                    if (ME.dlcReadText('dlc://missing') !== null) return 'bad-dlc-missing';
                    if (!ME.dlcMountPak('exp1', 'dlc/exp1.mepak', '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef', 20)) return 'bad-dlc-mount';
                    if (!ME.dlcMountPak('exp2', 'dlc/exp2.mepak')) return 'bad-dlc-mount-default';
                    if (!ME.dlcUnmount('exp1')) return 'bad-dlc-unmount';
                    return 'ok';
                })()
            "#).unwrap();
            assert_eq!(result, "ok");
            bridge
        })
    });
    let invocation = host.finish();
    host.commit(invocation, &mut world, &adapter, None);

    assert_eq!(adapter.hosted_ports.borrow().as_slice(), &[7777]);
    assert_eq!(adapter.connected_addrs.borrow().as_slice(), &["127.0.0.1:7777"]);
    assert_eq!(*adapter.disconnect_count.borrow(), 1);
    assert_eq!(adapter.rpcs_sent.borrow().len(), 2);
    assert_eq!(adapter.rpcs_sent.borrow()[0], (entity, "Fire".into(), r#"{"x":1}"#.into(), "all".into()));
    assert_eq!(adapter.rpcs_sent.borrow()[1], (entity, "Ack".into(), "{}".into(), "server".into()));
    // Only entity's RPC was cleared; other's remains intact.
    assert_eq!(adapter.rpcs_queued.borrow().len(), 1);
    assert_eq!(adapter.rpcs_queued.borrow()[0].0, Some(other));
    assert!(!adapter.props.borrow().contains_key(&(entity, "hp".into())));
    assert_eq!(adapter.props.borrow().get(&(entity, "pos".into())), Some(&ScriptNetPropValue::Vec3([1.0, 2.5, -3.0])));
    assert_eq!(adapter.props.borrow().get(&(entity, "name".into())), Some(&ScriptNetPropValue::String("Hero".into())));
    assert_eq!(adapter.props.borrow().get(&(entity, "alive".into())), Some(&ScriptNetPropValue::Bool(true)));
    assert_eq!(adapter.props.borrow().get(&(entity, "ratio".into())), Some(&ScriptNetPropValue::Float(0.5)));
    assert_eq!(adapter.inputs.borrow().as_slice(), &[([1.0, 0.0, -1.0], 1.5, 5)]);
    assert_eq!(
        adapter.dlc_mount_requests.borrow().as_slice(),
        &[
            ("exp1".into(), "dlc/exp1.mepak".into(), Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into()), 20),
            ("exp2".into(), "dlc/exp2.mepak".into(), None, 1),
        ]
    );
    assert_eq!(adapter.dlc_unmount_requests.borrow().as_slice(), &["exp1".to_owned()]);
}

#[test]
fn wave13_rolls_back_all_staged_ops_on_throw_and_preserves_rpcs() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let adapter = StubWave13Adapter::default();
    adapter.grant_net(entity);
    adapter.props.borrow_mut().insert((entity, "score".into()), ScriptNetPropValue::Int(10));
    adapter.rpcs_queued.borrow_mut().push((
        Some(entity),
        ScriptNetRpc {
            net_id: 1,
            sender_peer: 4,
            method: "Keep".into(),
            payload: "{}".into(),
        },
    ));

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let mut host = HostBridge::default();
    host.begin(&mut world, &adapter, Some(entity));
    let _bridge = host.with_raycast(&world, &adapter, || {
        context.with(|ctx| {
            let bridge = host.install(&ctx).unwrap();
            ctx.globals().set("ent", entity_object(&ctx, entity).unwrap()).unwrap();
            let err = ctx.eval::<(), _>(r#"
                ME.netHost(8888);
                ME.netConnect('10.0.0.1:8888');
                ME.netDisconnect();
                ME.netSendRpc(ent, 'Lost', '{}', 'server');
                const drained = ME.netDrainRpcs();
                if (drained.length !== 1) throw new Error('expected rpc');
                ME.netSetProp(ent, 'score', 999);
                ME.netSubmitInput([1, 2, 3], 0.5, 9);
                ME.dlcMountPak('mod1', 'dlc/mod1.mepak', null, 5);
                ME.dlcUnmount('base');
                throw new Error('rollback');
            "#);
            assert!(err.is_err());
            bridge
        })
    });
    let _aborted = host.finish();

    assert!(adapter.hosted_ports.borrow().is_empty());
    assert!(adapter.connected_addrs.borrow().is_empty());
    assert_eq!(*adapter.disconnect_count.borrow(), 0);
    assert!(adapter.rpcs_sent.borrow().is_empty());
    assert_eq!(adapter.rpcs_queued.borrow().len(), 1);
    assert_eq!(adapter.props.borrow().get(&(entity, "score".into())), Some(&ScriptNetPropValue::Int(10)));
    assert!(adapter.inputs.borrow().is_empty());
    assert!(adapter.dlc_mount_requests.borrow().is_empty());
    assert!(adapter.dlc_unmount_requests.borrow().is_empty());
}

#[test]
fn wave13_propagates_getter_exceptions_and_guards_read_only() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let adapter = StubWave13Adapter::default();
    adapter.grant_net(entity);

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let mut host = HostBridge::default();
    host.begin(&mut world, &adapter, Some(entity));
    let _bridge = host.with_raycast(&world, &adapter, || {
        context.with(|ctx| {
            let bridge = host.install(&ctx).unwrap();
            ctx.globals().set("ent", entity_object(&ctx, entity).unwrap()).unwrap();
            let result: String = ctx.eval(r#"
                (() => {
                    const check = (name, fn, msg) => {
                        try {
                            fn();
                            return name + ': did not throw';
                        } catch (e) {
                            return (e && e.message === msg) ? '' : (name + ': got ' + (e && e.message));
                        }
                    };
                    const cases = [
                        check('prop-obj', () => ME.netSetProp(ent, 'k', { get x() { throw new Error('boom-prop'); }, y: 0, z: 0 }), 'boom-prop'),
                        check('prop-arr', () => {
                            const arr = [1, 2, 3];
                            Object.defineProperty(arr, 1, { get() { throw new Error('boom-arr'); } });
                            ME.netSetProp(ent, 'k', arr);
                        }, 'boom-arr'),
                        check('input', () => ME.netSubmitInput({ get z() { throw new Error('boom-input'); }, x: 0, y: 0 }, 0, 0), 'boom-input'),
                        check('target', () => ME.netGetProp({ get lo() { throw new Error('boom-target'); }, hi: 0 }, 'k'), 'boom-target'),
                    ].filter(Boolean);
                    return cases.length ? cases.join('; ') : 'ok';
                })()
            "#).unwrap();
            assert_eq!(result, "ok");
            bridge
        })
    });
    let _inv = host.finish();

    // Debugger read-only guard blocks mutating ops while allowing reads.
    let ro_runtime = rquickjs::Runtime::new().unwrap();
    let ro_context = rquickjs::Context::full(&ro_runtime).unwrap();
    let mut ro_host = HostBridge::default();
    ro_host.read_only_flag().set(true);
    ro_host.begin(&mut world, &adapter, Some(entity));
    let _ro_bridge = ro_host.with_raycast(&world, &adapter, || {
        ro_context.with(|ctx| {
            let bridge = ro_host.install(&ctx).unwrap();
            assert!(ctx.eval::<bool, _>("ME.netGetStatus().role === 'server'").unwrap());
            assert!(ctx.eval::<bool, _>("ME.dlcListMounted().length === 0").unwrap());
            assert!(ctx.eval::<(), _>("ME.netHost(1234)").is_err());
            assert!(ctx.eval::<(), _>("ME.netDrainRpcs()").is_err());
            assert!(ctx.eval::<(), _>("ME.dlcMountPak('a', 'a.pak')").is_err());
            bridge
        })
    });
    let _ro_inv = ro_host.finish();
}

#[test]
fn wave13_global_drain_blocks_second_drain_even_for_specific_entity() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let adapter = StubWave13Adapter::default();
    adapter.rpcs_queued.borrow_mut().push((
        Some(entity),
        ScriptNetRpc {
            net_id: 5,
            sender_peer: 1,
            method: "Hello".into(),
            payload: "{}".into(),
        },
    ));

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let mut host = HostBridge::default();
    host.begin(&mut world, &adapter, Some(entity));
    let _bridge = host.with_raycast(&world, &adapter, || {
        context.with(|ctx| {
            let bridge = host.install(&ctx).unwrap();
            ctx.globals().set("ent", entity_object(&ctx, entity).unwrap()).unwrap();
            assert!(ctx.eval::<bool, _>(r#"
                const a = ME.netDrainRpcs();
                const b = ME.netDrainRpcs(ent);
                const c = ME.netDrainRpcs();
                a.length === 1 && b.length === 0 && c.length === 0
            "#).unwrap());
            bridge
        })
    });
    let invocation = host.finish();
    host.commit(invocation, &mut world, &adapter, None);
    assert!(adapter.rpcs_queued.borrow().is_empty());
}

#[test]
fn wave13_entity_drain_before_global_drain_does_not_double_deliver() {
    let mut world = World::new();
    let entity_a = world.spawn_empty().id();
    let entity_b = world.spawn_empty().id();
    let adapter = StubWave13Adapter::default();
    adapter.rpcs_queued.borrow_mut().push((
        Some(entity_a),
        ScriptNetRpc {
            net_id: entity_a.to_bits(),
            sender_peer: 1,
            method: "OnlyA".into(),
            payload: "{}".into(),
        },
    ));
    adapter.rpcs_queued.borrow_mut().push((
        Some(entity_b),
        ScriptNetRpc {
            net_id: entity_b.to_bits(),
            sender_peer: 2,
            method: "OnlyB".into(),
            payload: "{}".into(),
        },
    ));

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let mut host = HostBridge::default();
    host.begin(&mut world, &adapter, Some(entity_a));
    let _bridge = host.with_raycast(&world, &adapter, || {
        context.with(|ctx| {
            let bridge = host.install(&ctx).unwrap();
            ctx.globals().set("entA", entity_object(&ctx, entity_a).unwrap()).unwrap();
            let result: String = ctx.eval(r#"
                (() => {
                    const drainedA = ME.netDrainRpcs(entA);
                    if (drainedA.length !== 1 || drainedA[0].method !== 'OnlyA') return 'bad-a';
                    const drainedAll = ME.netDrainRpcs();
                    if (drainedAll.length !== 1 || drainedAll[0].method !== 'OnlyB') return 'bad-all';
                    const drainedAgain = ME.netDrainRpcs();
                    if (drainedAgain.length !== 0) return 'bad-again';
                    return 'ok';
                })()
            "#).unwrap();
            assert_eq!(result, "ok");
            bridge
        })
    });
    let invocation = host.finish();
    host.commit(invocation, &mut world, &adapter, None);
    assert!(adapter.rpcs_queued.borrow().is_empty());
}

#[test]
fn wave13_pre_stage_validation_rejects_oversize_and_invalid_dlc_args() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    let adapter = StubWave13Adapter::default();
    adapter.grant_net(entity);

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let mut host = HostBridge::default();
    host.begin(&mut world, &adapter, Some(entity));
    let _bridge = host.with_raycast(&world, &adapter, || {
        context.with(|ctx| {
            let bridge = host.install(&ctx).unwrap();
            ctx.globals().set("ent", entity_object(&ctx, entity).unwrap()).unwrap();
            let result: String = ctx.eval(r#"
                (() => {
                    if (ME.netSetProp(ent, 'k'.repeat(65), 1)) return 'oversize-key';
                    if (ME.netSetProp(ent, 'k', 's'.repeat(513))) return 'oversize-str';
                    if (ME.netSendRpc(ent, 'm'.repeat(65), '{}')) return 'oversize-method';
                    if (ME.netSendRpc(ent, 'm', 'p'.repeat(513))) return 'oversize-payload';
                    if (ME.dlcMountPak('__project__', 'dlc/a.mepak')) return 'bad-dlc-prefix';
                    if (ME.dlcMountPak('Bad ID', 'dlc/a.mepak')) return 'bad-dlc-chars';
                    if (ME.dlcMountPak('a'.repeat(65), 'dlc/a.mepak')) return 'bad-dlc-len';
                    if (ME.dlcMountPak('valid', 'assets/a.mepak')) return 'bad-dlc-dir';
                    if (ME.dlcMountPak('valid', '../x.mepak')) return 'bad-dlc-dotdot';
                    if (ME.dlcMountPak('valid', '/dlc/a.mepak')) return 'bad-dlc-leading-slash';
                    if (ME.dlcMountPak('valid', 'dlc/a.pak')) return 'bad-dlc-ext';
                    if (ME.dlcMountPak('valid', 'dlc/a:b.mepak')) return 'bad-dlc-colon';
                    if (ME.dlcMountPak('valid', 'dlc/' + 'a'.repeat(250) + '.mepak')) return 'bad-dlc-path-len';
                    if (ME.dlcMountPak('valid', 'dlc/a.mepak', 'abc123')) return 'bad-blake3-short';
                    if (ME.dlcMountPak('valid', 'dlc/a.mepak', 'g'.repeat(64))) return 'bad-blake3-hex';
                    if (ME.dlcMountPak('valid', 'dlc/a.mepak', 'a'.repeat(65))) return 'bad-blake3-long';
                    return 'ok';
                })()
            "#).unwrap();
            assert_eq!(result, "ok");
            bridge
        })
    });
    let invocation = host.finish();
    assert!(invocation.ops.is_empty(), "invalid calls must not stage any ops");
    host.commit(invocation, &mut world, &adapter, None);
    assert!(adapter.props.borrow().is_empty());
    assert!(adapter.rpcs_sent.borrow().is_empty());
    assert!(adapter.dlc_mount_requests.borrow().is_empty());
}

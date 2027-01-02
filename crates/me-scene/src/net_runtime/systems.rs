//! Fixed-update inbound/outbound multiplayer synchronization systems.

use super::{
    NetSessionKind, NetworkObject3D, NetworkTransform3D, NetworkWorld3D, effective_net_id,
};
use bevy_ecs::prelude::{Entity, Query, Res, ResMut};
use me_app::Time;
use me_ecs::{LocalTransform, SceneRecordId};
use me_net::{
    ClientEvent, DEFAULT_MAX_EXTRAPOLATION_SECS, MAX_ENTITY_PROPS, NetId, NetPeerId,
    NetTransformSample, ReplicatedEntityState, ReplicatedPropValue, ServerEvent,
};
use std::collections::{BTreeMap, HashMap, HashSet};

/// RFC-1982 serial number comparison for wrapping `u32` ticks/sequences.
#[inline]
pub(crate) fn seq_gt(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) > 0
}

#[inline]
pub(crate) fn seq_lt(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) < 0
}

/// Fixed-update inbound networking: polls sessions, ingests RPCs/props, interpolates and reconciles.
pub fn poll_network_in_3d_system(
    time: Option<Res<Time>>,
    mut net: ResMut<NetworkWorld3D>,
    mut query: Query<(
        Entity,
        &NetworkObject3D,
        Option<&NetworkTransform3D>,
        Option<&SceneRecordId>,
        &mut LocalTransform,
    )>,
) {
    let dt = time.map_or(1.0 / 60.0, |t| t.fixed_dt.max(0.0));
    match &mut net.session {
        NetSessionKind::Offline => {}
        NetSessionKind::Server(server) => {
            let events = server.poll(dt);
            for event in events {
                match event {
                    ServerEvent::InputReceived { peer_id, input } => {
                        net.last_inputs.insert(peer_id.0, input);
                    }
                    ServerEvent::RpcReceived { rpc } => net.push_incoming_rpc(rpc),
                    ServerEvent::PeerConnected { .. }
                    | ServerEvent::PeerReconnected { .. }
                    | ServerEvent::PeerDisconnected { .. } => {}
                }
            }
        }
        NetSessionKind::Client(_) => {
            let mut rpcs = Vec::new();
            let mut max_tick_by_entity: HashMap<u64, u32> = HashMap::new();
            let mut auth_states: HashMap<u64, NetTransformSample> = HashMap::new();
            let mut prop_updates: HashMap<u64, BTreeMap<String, ReplicatedPropValue>> =
                HashMap::new();
            let mut last_ack: Option<u32> = None;
            let mut next_render_time = net.client_render_time + f64::from(dt);
            if let NetSessionKind::Client(client) = &mut net.session {
                let events = client.poll(dt);
                for event in events {
                    match event {
                        ClientEvent::RpcReceived { rpc } => rpcs.push(rpc),
                        ClientEvent::SnapshotReceived {
                            server_tick,
                            last_processed_input,
                            states,
                        } => {
                            if last_ack.is_none_or(|prev| seq_gt(last_processed_input, prev)) {
                                last_ack = Some(last_processed_input);
                            }
                            for state in states {
                                let nid = state.net_id.0;
                                if max_tick_by_entity
                                    .get(&nid)
                                    .is_some_and(|&prev| seq_lt(server_tick, prev))
                                {
                                    continue;
                                }
                                max_tick_by_entity.insert(nid, server_tick);
                                if let Some(tf) = state.transform {
                                    auth_states.insert(nid, tf);
                                }
                                if !state.props.is_empty() {
                                    let entry = prop_updates.entry(nid).or_default();
                                    entry.clear();
                                    for (k, v) in state.props {
                                        entry.insert(k, v);
                                    }
                                }
                            }
                        }
                        ClientEvent::Connected { .. }
                        | ClientEvent::Reconnected { .. }
                        | ClientEvent::Disconnected { .. } => {}
                    }
                }
                if let Some(target_render_time) = client.interpolation_render_time() {
                    if (net.client_render_time <= 0.0 && target_render_time > 0.0)
                        || (target_render_time - next_render_time).abs() > 0.25
                    {
                        next_render_time = target_render_time;
                    }
                    net.client_render_time = next_render_time;
                }
            }
            let last_ack = last_ack.unwrap_or(0);
            for rpc in rpcs {
                net.push_incoming_rpc(rpc);
            }
            for (nid, map) in prop_updates {
                if !map.is_empty() {
                    net.props.insert(nid, map);
                }
            }
            let client_render_time = net.client_render_time;
            if let NetSessionKind::Client(client) = &mut net.session {
                let local_peer = client.peer_id().map(|p| p.0);
                let latest_time = client.interpolator().latest_time();
                let mut primary_nid: Option<u64> = None;
                for (entity, obj, nt, rid, _) in query.iter() {
                    if !obj.enabled || !nt.is_some_and(|t| t.enabled && t.predict_owner) {
                        continue;
                    }
                    if !local_peer.is_some_and(|p| obj.owner_peer == p) {
                        continue;
                    }
                    let nid = effective_net_id(obj, rid, entity);
                    if auth_states.contains_key(&nid) && primary_nid.is_none_or(|best| nid < best) {
                        primary_nid = Some(nid);
                    }
                }
                let mut reconciled_primary = false;
                for (entity, obj, nt, rid, mut local) in query.iter_mut() {
                    if !obj.enabled {
                        continue;
                    }
                    let Some(nt) = nt.filter(|nt| nt.enabled) else {
                        continue;
                    };
                    let nid = effective_net_id(obj, rid, entity);
                    let is_local_owner = local_peer.is_some_and(|p| obj.owner_peer == p);
                    if is_local_owner && nt.predict_owner {
                        if !reconciled_primary
                            && primary_nid == Some(nid)
                            && let Some(auth) = auth_states.get(&nid)
                        {
                            let outcome = client.prediction_mut().reconcile_with_current(
                                last_ack,
                                auth.position,
                                local.translation,
                                nt.reconciliation_threshold.max(0.0),
                            );
                            reconciled_primary = true;
                            if outcome.corrected {
                                if nt.sync_position {
                                    let mut pos = outcome.authoritative_pos;
                                    for inp in &outcome.replay_inputs {
                                        pos[0] += inp.move_axis[0] * dt;
                                        pos[1] += inp.move_axis[1] * dt;
                                        pos[2] += inp.move_axis[2] * dt;
                                    }
                                    local.translation = pos;
                                }
                                if nt.sync_rotation {
                                    local.rotation = auth.rotation;
                                }
                                if nt.sync_scale {
                                    local.scale = auth.scale;
                                }
                            }
                        }
                        continue;
                    }
                    let Some(latest) = latest_time else {
                        continue;
                    };
                    let render_time = if nt.interpolate {
                        client_render_time
                    } else {
                        latest
                    };
                    let Some(sample) = client.interpolator().sample(
                        NetId(nid),
                        render_time,
                        DEFAULT_MAX_EXTRAPOLATION_SECS,
                    ) else {
                        continue;
                    };
                    if nt.sync_position {
                        local.translation = sample.position;
                    }
                    if nt.sync_rotation {
                        local.rotation = sample.rotation;
                    }
                    if nt.sync_scale {
                        local.scale = sample.scale;
                    }
                }
            }
        }
    }
}

/// Fixed-update outbound networking: gathers server entities and publishes snapshots at each entity's configured rate.
pub fn publish_network_out_3d_system(
    time: Option<Res<Time>>,
    mut net: ResMut<NetworkWorld3D>,
    query: Query<(
        Entity,
        &NetworkObject3D,
        Option<&NetworkTransform3D>,
        Option<&SceneRecordId>,
        &LocalTransform,
    )>,
) {
    if !matches!(net.session, NetSessionKind::Server(_)) {
        return;
    }
    let dt = time.map_or(1.0 / 60.0, |t| t.fixed_dt.max(0.0));
    let base_interval = (1.0 / net.server_snapshot_rate_hz.max(1.0)).max(1e-4);
    net.server_snapshot_accum += dt;

    let mut live_nids = HashSet::new();
    let mut states = Vec::new();
    let mut sent_transforms = Vec::new();

    for (entity, obj, nt, rid, local) in query.iter() {
        if !obj.enabled {
            continue;
        }
        let nid = effective_net_id(obj, rid, entity);
        live_nids.insert(nid);

        let entity_interval = if obj.sync_interval_secs.is_finite() && obj.sync_interval_secs > 0.0 {
            obj.sync_interval_secs.max(1e-4)
        } else {
            base_interval
        };
        let accum = net.entity_sync_accum.entry(nid).or_insert(0.0);
        *accum += dt;
        if *accum + 1e-6 < entity_interval {
            continue;
        }
        let elapsed = (*accum).max(1e-4);
        let inv_dt = 1.0 / elapsed;
        *accum = (*accum - entity_interval).min(entity_interval);

        let transform = nt.filter(|nt| nt.enabled).map(|nt| {
            let position = if nt.sync_position { local.translation } else { [0.0; 3] };
            let rotation = if nt.sync_rotation {
                local.rotation
            } else {
                [0.0, 0.0, 0.0, 1.0]
            };
            let scale = if nt.sync_scale { local.scale } else { [1.0; 3] };
            let linear_velocity = net
                .last_sent_transforms
                .get(&nid)
                .map(|prev| {
                    [
                        (position[0] - prev.position[0]) * inv_dt,
                        (position[1] - prev.position[1]) * inv_dt,
                        (position[2] - prev.position[2]) * inv_dt,
                    ]
                })
                .filter(|v| v.iter().all(|c| c.is_finite()))
                .unwrap_or([0.0; 3]);
            let sample = NetTransformSample {
                position,
                rotation,
                scale,
                linear_velocity,
            };
            sent_transforms.push((nid, sample));
            sample
        });
        let props = if obj.replicate_props {
            net.props
                .get(&nid)
                .map(|m| m.iter().take(MAX_ENTITY_PROPS).map(|(k, v)| (k.clone(), v.clone())).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        states.push(ReplicatedEntityState {
            net_id: NetId(nid),
            owner_peer: NetPeerId(obj.owner_peer),
            transform,
            props,
        });
    }

    if !net.last_sent_transforms.is_empty() {
        net.last_sent_transforms.retain(|nid, _| live_nids.contains(nid));
    }
    if !net.entity_sync_accum.is_empty() {
        net.entity_sync_accum.retain(|nid, _| live_nids.contains(nid));
    }
    if let NetSessionKind::Server(server) = &mut net.session {
        let live_ids: Vec<u64> = live_nids.iter().copied().collect();
        server.prune_entity_owners(&live_ids);
    }

    if states.is_empty() {
        return;
    }
    net.server_snapshot_accum = (net.server_snapshot_accum - base_interval).clamp(0.0, base_interval);
    states.sort_by_key(|s| s.net_id);
    for (nid, sample) in sent_transforms {
        net.last_sent_transforms.insert(nid, sample);
    }
    if let NetSessionKind::Server(server) = &mut net.session {
        let _ = server.publish_snapshot(&states);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NetworkPlugin3D, SceneName};
    use me_app::App;
    use me_ecs::WorldTransform;
    use me_net::{MemoryNetworkHub, NetClientConfig, NetServerConfig};

    #[test]
    fn u32_wraparound_comparisons_follow_rfc1982() {
        assert!(seq_gt(0, u32::MAX));
        assert!(seq_gt(5, u32::MAX - 2));
        assert!(!seq_gt(u32::MAX, 0));
        assert!(seq_lt(u32::MAX, 0));
        assert!(seq_lt(u32::MAX - 10, 3));
        assert!(!seq_lt(0, u32::MAX));
        assert!(!seq_gt(42, 42));
        assert!(!seq_lt(42, 42));
    }

    #[test]
    fn poll_network_in_preserves_props_on_empty_prop_snapshot() {
        let hub = MemoryNetworkHub::new();
        let srv_addr = "mem:srv-props";
        let cli_addr = "mem:cli-props";

        let mut server_app = App::new();
        server_app.add_plugin(NetworkPlugin3D);
        let mut client_app = App::new();
        client_app.add_plugin(NetworkPlugin3D);

        server_app
            .world
            .resource_mut::<NetworkWorld3D>()
            .start_server_with_transport(
                hub.register(srv_addr),
                NetServerConfig {
                    tick_rate_hz: 60.0,
                    snapshot_rate_hz: 20.0,
                    ..NetServerConfig::default()
                },
            );
        client_app
            .world
            .resource_mut::<NetworkWorld3D>()
            .connect_client_with_transport(
                hub.register(cli_addr),
                NetClientConfig {
                    server_addr: srv_addr.into(),
                    tick_rate_hz: 60.0,
                    ..NetClientConfig::default()
                },
            );

        let obj = NetworkObject3D {
            enabled: true,
            net_id: 42,
            sync_interval_secs: 0.05,
            replicate_props: false,
            ..Default::default()
        };
        server_app.world.spawn((SceneName("S".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY, obj.clone()));
        client_app.world.spawn((SceneName("C".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY, obj));

        // Seed an existing replicated prop on the client.
        client_app
            .world
            .resource_mut::<NetworkWorld3D>()
            .set_prop(42, "score".into(), ReplicatedPropValue::Int(7))
            .unwrap();

        // Handshake and deliver a snapshot with empty props.
        hub.step_deliver();
        server_app.tick(1.0 / 60.0);
        hub.step_deliver();
        client_app.tick(1.0 / 60.0);
        for _ in 0..6 {
            server_app.tick(1.0 / 60.0);
            hub.step_deliver();
            client_app.tick(1.0 / 60.0);
        }

        assert_eq!(
            client_app.world.resource::<NetworkWorld3D>().get_prop(42, "score"),
            Some(&ReplicatedPropValue::Int(7)),
            "empty props chunk must not wipe existing client props"
        );
    }

    #[test]
    fn non_empty_prop_snapshot_deletes_removed_keys() {
        let hub = MemoryNetworkHub::new();
        let srv_addr = "mem:srv-del-props";
        let cli_addr = "mem:cli-del-props";

        let mut server_app = App::new();
        server_app.add_plugin(NetworkPlugin3D);
        let mut client_app = App::new();
        client_app.add_plugin(NetworkPlugin3D);

        server_app
            .world
            .resource_mut::<NetworkWorld3D>()
            .start_server_with_transport(
                hub.register(srv_addr),
                NetServerConfig {
                    tick_rate_hz: 60.0,
                    snapshot_rate_hz: 60.0,
                    ..NetServerConfig::default()
                },
            );
        client_app
            .world
            .resource_mut::<NetworkWorld3D>()
            .connect_client_with_transport(
                hub.register(cli_addr),
                NetClientConfig {
                    server_addr: srv_addr.into(),
                    tick_rate_hz: 60.0,
                    ..NetClientConfig::default()
                },
            );

        let obj = NetworkObject3D {
            enabled: true,
            net_id: 9,
            sync_interval_secs: 0.01,
            replicate_props: true,
            ..Default::default()
        };
        server_app.world.spawn((SceneName("S".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY, obj.clone()));
        client_app.world.spawn((SceneName("C".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY, obj));

        {
            let mut srv_net = server_app.world.resource_mut::<NetworkWorld3D>();
            srv_net.set_prop(9, "keep".into(), ReplicatedPropValue::Int(1)).unwrap();
            srv_net.set_prop(9, "gone".into(), ReplicatedPropValue::Int(2)).unwrap();
        }
        hub.step_deliver();
        for _ in 0..4 {
            server_app.tick(1.0 / 60.0);
            hub.step_deliver();
            client_app.tick(1.0 / 60.0);
        }
        assert_eq!(client_app.world.resource::<NetworkWorld3D>().get_prop(9, "keep"), Some(&ReplicatedPropValue::Int(1)));
        assert_eq!(client_app.world.resource::<NetworkWorld3D>().get_prop(9, "gone"), Some(&ReplicatedPropValue::Int(2)));

        server_app.world.resource_mut::<NetworkWorld3D>().remove_prop(9, "gone");
        for _ in 0..4 {
            server_app.tick(1.0 / 60.0);
            hub.step_deliver();
            client_app.tick(1.0 / 60.0);
        }
        assert_eq!(client_app.world.resource::<NetworkWorld3D>().get_prop(9, "keep"), Some(&ReplicatedPropValue::Int(1)));
        assert_eq!(client_app.world.resource::<NetworkWorld3D>().get_prop(9, "gone"), None);
    }

    #[test]
    fn despawn_prunes_entity_owners_and_last_sent_transforms_even_when_empty() {
        let hub = MemoryNetworkHub::new();
        let srv_addr = "mem:srv-prune";
        let cli_addr = "mem:cli-prune";

        let mut server_app = App::new();
        server_app.add_plugin(NetworkPlugin3D);
        let mut client_app = App::new();
        client_app.add_plugin(NetworkPlugin3D);

        server_app
            .world
            .resource_mut::<NetworkWorld3D>()
            .start_server_with_transport(
                hub.register(srv_addr),
                NetServerConfig {
                    tick_rate_hz: 60.0,
                    snapshot_rate_hz: 60.0,
                    ..NetServerConfig::default()
                },
            );
        client_app
            .world
            .resource_mut::<NetworkWorld3D>()
            .connect_client_with_transport(
                hub.register(cli_addr),
                NetClientConfig {
                    server_addr: srv_addr.into(),
                    tick_rate_hz: 60.0,
                    ..NetClientConfig::default()
                },
            );

        // Handshake first so client has peer_id 1.
        hub.step_deliver();
        server_app.tick(1.0 / 60.0);
        hub.step_deliver();
        client_app.tick(1.0 / 60.0);
        let peer_id = client_app.world.resource::<NetworkWorld3D>().status().peer_id;
        assert_eq!(peer_id, 1);

        let e = server_app
            .world
            .spawn((
                SceneName("Owned".into()),
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                NetworkObject3D {
                    enabled: true,
                    net_id: 55,
                    owner_peer: peer_id,
                    sync_interval_secs: 0.01,
                    replicate_props: false,
                    ..Default::default()
                },
                NetworkTransform3D::default(),
            ))
            .id();

        for _ in 0..3 {
            server_app.tick(1.0 / 60.0);
            hub.step_deliver();
            client_app.tick(1.0 / 60.0);
        }
        assert!(server_app.world.resource::<NetworkWorld3D>().last_sent_transforms.contains_key(&55));

        // Despawn the only entity: states is empty, yet both caches and server.entity_owners must be pruned.
        server_app.world.despawn(e);
        server_app.tick(1.0 / 60.0);
        assert!(!server_app.world.resource::<NetworkWorld3D>().last_sent_transforms.contains_key(&55));
        assert!(!server_app.world.resource::<NetworkWorld3D>().entity_sync_accum.contains_key(&55));

        client_app.world.resource_mut::<NetworkWorld3D>().clear_rpcs(None);
        server_app
            .world
            .resource_mut::<NetworkWorld3D>()
            .send_rpc(55, "ping".into(), "old".into(), me_net::NetRpcTarget::Owner)
            .unwrap();
        hub.step_deliver();
        client_app.tick(1.0 / 60.0);
        assert!(
            client_app.world.resource::<NetworkWorld3D>().peek_rpcs(Some(55)).is_empty(),
            "pruned entity owner must not receive Owner-targeted RPC"
        );
    }
}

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
use std::collections::{BTreeMap, HashMap};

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
            let mut last_ack = 0u32;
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
                            last_ack = last_ack.max(last_processed_input);
                            for state in states {
                                let nid = state.net_id.0;
                                if max_tick_by_entity
                                    .get(&nid)
                                    .is_some_and(|&prev| server_tick < prev)
                                {
                                    continue;
                                }
                                max_tick_by_entity.insert(nid, server_tick);
                                if let Some(tf) = state.transform {
                                    auth_states.insert(nid, tf);
                                }
                                let map = state.props.into_iter().collect();
                                prop_updates.insert(nid, map);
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
            for rpc in rpcs {
                net.push_incoming_rpc(rpc);
            }
            for (nid, map) in prop_updates {
                if map.is_empty() {
                    net.props.remove(&nid);
                } else {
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

/// Fixed-update outbound networking: gathers server entities and publishes snapshots at the configured rate.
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
    let mut min_interval = 1.0 / net.server_snapshot_rate_hz.max(1.0);
    for (_, obj, _, _, _) in query.iter() {
        if obj.enabled && obj.sync_interval_secs.is_finite() && obj.sync_interval_secs > 0.0 {
            min_interval = min_interval.min(obj.sync_interval_secs);
        }
    }
    net.server_snapshot_accum += dt;
    let interval = min_interval.max(1e-4);
    if net.server_snapshot_accum < interval {
        return;
    }
    let elapsed = net.server_snapshot_accum.max(1e-4);
    let inv_dt = 1.0 / elapsed;
    net.server_snapshot_accum = (net.server_snapshot_accum - interval).min(interval);

    let mut states = Vec::new();
    let mut sent_transforms = Vec::new();

    for (entity, obj, nt, rid, local) in query.iter() {
        if !obj.enabled {
            continue;
        }
        let nid = effective_net_id(obj, rid, entity);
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

    states.sort_by_key(|s| s.net_id);
    for (nid, sample) in sent_transforms {
        net.last_sent_transforms.insert(nid, sample);
    }
    if let NetSessionKind::Server(server) = &mut net.session {
        let _ = server.publish_snapshot(&states);
    }
}

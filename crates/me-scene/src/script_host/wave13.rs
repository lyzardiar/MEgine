//! Wave 13 `SceneScriptHost` methods for Multiplayer (`me-net`) and DLC hot-mounting (`DlcMountRegistry`).

use crate::{DlcMountRegistry, NetworkObject3D, NetworkWorld3D, effective_net_id};
use me_ecs::{Entity, LocalTransform, SceneRecordId, World};
use me_net::{NetRpcTarget, ReplicatedPropValue};
use me_script::{ScriptDlcMountInfo, ScriptNetPropValue, ScriptNetRpc, ScriptNetStatus};

fn ensure_net(world: &mut World) {
    if !world.contains_resource::<NetworkWorld3D>() {
        world.insert_resource(NetworkWorld3D::default());
    }
}

fn ensure_dlc(world: &mut World) {
    if !world.contains_resource::<DlcMountRegistry>() {
        world.insert_resource(DlcMountRegistry::default());
    }
}

pub(super) fn net_entity_id(world: &World, entity: Entity) -> Option<u64> {
    let obj = world.get::<NetworkObject3D>(entity)?;
    Some(effective_net_id(obj, world.get::<SceneRecordId>(entity), entity))
}

fn script_to_prop(value: ScriptNetPropValue) -> ReplicatedPropValue {
    match value {
        ScriptNetPropValue::Bool(b) => ReplicatedPropValue::Bool(b),
        ScriptNetPropValue::Int(i) => ReplicatedPropValue::Int(i),
        ScriptNetPropValue::Float(f) => ReplicatedPropValue::Float(f),
        ScriptNetPropValue::Vec3(v) => ReplicatedPropValue::Vec3(v),
        ScriptNetPropValue::String(s) => ReplicatedPropValue::String(s),
    }
}

fn prop_to_script(value: &ReplicatedPropValue) -> ScriptNetPropValue {
    match value {
        ReplicatedPropValue::Bool(b) => ScriptNetPropValue::Bool(*b),
        ReplicatedPropValue::Int(i) => ScriptNetPropValue::Int(*i),
        ReplicatedPropValue::Float(f) => ScriptNetPropValue::Float(*f),
        ReplicatedPropValue::Vec3(v) => ScriptNetPropValue::Vec3(*v),
        ReplicatedPropValue::String(s) => ScriptNetPropValue::String(s.clone()),
    }
}

fn parse_rpc_target(target: &str) -> Result<NetRpcTarget, String> {
    match target {
        "server" => Ok(NetRpcTarget::Server),
        "all" => Ok(NetRpcTarget::All),
        "owner" => Ok(NetRpcTarget::Owner),
        _ => Err("InvalidRpcTarget".into()),
    }
}

pub(super) fn net_host(world: &mut World, port: u16) -> Result<bool, String> {
    ensure_net(world);
    world
        .get_resource_mut::<NetworkWorld3D>()
        .expect("inserted NetworkWorld3D")
        .start_server_udp(port)?;
    Ok(true)
}

pub(super) fn net_connect(world: &mut World, addr: &str) -> Result<bool, String> {
    ensure_net(world);
    world
        .get_resource_mut::<NetworkWorld3D>()
        .expect("inserted NetworkWorld3D")
        .connect_client_udp(addr)?;
    Ok(true)
}

pub(super) fn net_disconnect(world: &mut World) -> Result<(), String> {
    if let Some(mut net) = world.get_resource_mut::<NetworkWorld3D>() {
        net.disconnect();
    }
    Ok(())
}

pub(super) fn net_get_status(world: &World) -> ScriptNetStatus {
    world
        .get_resource::<NetworkWorld3D>()
        .map_or_else(
            || ScriptNetStatus {
                role: "offline".into(),
                ..Default::default()
            },
            NetworkWorld3D::status,
        )
}

pub(super) fn net_send_rpc(
    world: &mut World,
    entity: Entity,
    method: &str,
    payload: &str,
    target: &str,
) -> Result<bool, String> {
    let Some(net_id) = net_entity_id(world, entity) else {
        return Ok(false);
    };
    let target = parse_rpc_target(target)?;
    ensure_net(world);
    world
        .get_resource_mut::<NetworkWorld3D>()
        .expect("inserted NetworkWorld3D")
        .send_rpc(net_id, method.to_owned(), payload.to_owned(), target)
}

pub(super) fn peek_net_rpcs(world: &World, entity: Option<Entity>) -> Vec<ScriptNetRpc> {
    let Some(net) = world.get_resource::<NetworkWorld3D>() else {
        return Vec::new();
    };
    let filter = match entity {
        Some(e) => match net_entity_id(world, e) {
            Some(id) => Some(id),
            None => return Vec::new(),
        },
        None => None,
    };
    net.peek_rpcs(filter)
        .into_iter()
        .map(|rpc| ScriptNetRpc {
            net_id: rpc.net_id.0,
            sender_peer: rpc.sender.0,
            method: rpc.method,
            payload: rpc.payload,
        })
        .collect()
}

pub(super) fn clear_net_rpcs(world: &mut World, entity: Option<Entity>) -> Result<(), String> {
    let filter = match entity {
        Some(e) => match net_entity_id(world, e) {
            Some(id) => Some(id),
            None => return Ok(()),
        },
        None => None,
    };
    if let Some(mut net) = world.get_resource_mut::<NetworkWorld3D>() {
        net.clear_rpcs(filter);
    }
    Ok(())
}

pub(super) fn net_set_prop(
    world: &mut World,
    entity: Entity,
    key: &str,
    value: Option<ScriptNetPropValue>,
) -> Result<bool, String> {
    let Some(net_id) = net_entity_id(world, entity) else {
        return Ok(false);
    };
    ensure_net(world);
    let mut net = world
        .get_resource_mut::<NetworkWorld3D>()
        .expect("inserted NetworkWorld3D");
    match value {
        Some(v) => {
            net.set_prop(net_id, key.to_owned(), script_to_prop(v))?;
            Ok(true)
        }
        None => Ok(net.remove_prop(net_id, key)),
    }
}

pub(super) fn net_get_prop(
    world: &World,
    entity: Entity,
    key: &str,
) -> Option<ScriptNetPropValue> {
    let net_id = net_entity_id(world, entity)?;
    let net = world.get_resource::<NetworkWorld3D>()?;
    net.get_prop(net_id, key).map(prop_to_script)
}

pub(super) fn net_submit_input(
    world: &mut World,
    move_axis: [f32; 3],
    look_yaw: f32,
    buttons: u32,
) -> Result<bool, String> {
    let local_peer = world
        .get_resource::<NetworkWorld3D>()
        .map_or(0, |net| net.status().peer_id);
    let mut primary_predicted: Option<(u64, [f32; 3])> = None;
    let mut fallback_owned: Option<(u64, [f32; 3])> = None;
    let mut q = world.query::<(
        Entity,
        &NetworkObject3D,
        Option<&crate::NetworkTransform3D>,
        Option<&SceneRecordId>,
        &LocalTransform,
    )>();
    for (entity, obj, nt, rid, tf) in q.iter(world) {
        if !obj.enabled || obj.owner_peer != local_peer {
            continue;
        }
        let nid = effective_net_id(obj, rid, entity);
        if nt.is_some_and(|t| t.enabled && t.predict_owner) {
            if primary_predicted.is_none_or(|(best_nid, _)| nid < best_nid) {
                primary_predicted = Some((nid, tf.translation));
            }
        } else if fallback_owned.is_none_or(|(best_nid, _)| nid < best_nid) {
            fallback_owned = Some((nid, tf.translation));
        }
    }
    let predicted_pos = primary_predicted
        .or(fallback_owned)
        .map_or([0.0; 3], |(_, pos)| pos);
    ensure_net(world);
    world
        .get_resource_mut::<NetworkWorld3D>()
        .expect("inserted NetworkWorld3D")
        .submit_input(move_axis, look_yaw, buttons, predicted_pos)
}

pub(super) fn dlc_list_mounted(world: &World) -> Vec<ScriptDlcMountInfo> {
    let Some(registry) = world.get_resource::<DlcMountRegistry>() else {
        return Vec::new();
    };
    registry
        .list()
        .into_iter()
        .map(|entry| ScriptDlcMountInfo {
            id: entry.id,
            priority: entry.priority,
            entry_count: entry.entry_count,
        })
        .collect()
}

pub(super) fn dlc_mount_pak(
    world: &mut World,
    id: &str,
    rel_path: &str,
    expected_blake3: Option<&str>,
    priority: i32,
) -> Result<bool, String> {
    ensure_dlc(world);
    world
        .get_resource_mut::<DlcMountRegistry>()
        .expect("inserted DlcMountRegistry")
        .mount_pak_relative(id, rel_path, expected_blake3, priority)?;
    Ok(true)
}

pub(super) fn dlc_unmount(world: &mut World, id: &str) -> Result<bool, String> {
    let Some(mut registry) = world.get_resource_mut::<DlcMountRegistry>() else {
        return Ok(false);
    };
    Ok(registry.unmount(id))
}

pub(super) fn dlc_read_text(world: &World, virtual_path: &str) -> Option<String> {
    world.get_resource::<DlcMountRegistry>()?.read_text(virtual_path)
}

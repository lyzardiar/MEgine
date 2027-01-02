//! Authored multiplayer components (`NetworkObject3D`, `NetworkTransform3D`),
//! runtime resource (`NetworkWorld3D`), and fixed-timestep plugin (`NetworkPlugin3D`).

mod systems;
pub use systems::{poll_network_in_3d_system, publish_network_out_3d_system};

use bevy_ecs::prelude::{Component, Entity, Resource, World};
use bevy_ecs::schedule::IntoScheduleConfigs;
use me_app::{App, PhysicsFixedUpdate, Plugin, Stage};
use me_ecs::{LocalTransform, SceneRecordId, WorldTransform};
use me_net::{
    ClientInputFrame, MAX_ENTITY_PROPS, MAX_RPC_METHOD_BYTES, MAX_RPC_PAYLOAD_BYTES,
    NetClientConfig, NetClientSession, NetConnectionState, NetId, NetPeerId, NetRpcMessage,
    NetRpcTarget, NetServerConfig, NetServerSession, NetTransformSample, NetTransport,
    ReplicatedPropValue, UdpTransport,
};
use me_script::{ScriptFixedUpdate, ScriptNetStatus};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const MAX_INCOMING_RPCS: usize = 128;
pub const MAX_PROP_KEY_BYTES: usize = 64;

/// Authority ownership mode for a replicated scene entity.
#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize,
    RkyvDeserialize,
)]
pub enum NetworkAuthority {
    #[default]
    Server,
    Owner,
}

/// Authored network identity and replication settings serialized inside `EntityRecord`.
#[derive(
    Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize,
    RkyvDeserialize,
)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct NetworkObject3D {
    pub enabled: bool,
    /// Explicit stable network ID. `0` auto-assigns deterministically from `SceneRecordId` / handle bits.
    pub net_id: u64,
    /// Owning peer ID (`0` = server).
    pub owner_peer: u32,
    pub authority: NetworkAuthority,
    pub sync_interval_secs: f32,
    pub replicate_props: bool,
}

impl Default for NetworkObject3D {
    fn default() -> Self {
        Self {
            enabled: true,
            net_id: 0,
            owner_peer: 0,
            authority: NetworkAuthority::Server,
            sync_interval_secs: 0.05,
            replicate_props: true,
        }
    }
}

/// Authored transform replication and interpolation/prediction settings serialized inside `EntityRecord`.
#[derive(
    Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize,
    RkyvDeserialize,
)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct NetworkTransform3D {
    pub enabled: bool,
    pub sync_position: bool,
    pub sync_rotation: bool,
    pub sync_scale: bool,
    pub interpolate: bool,
    pub interpolation_delay_secs: f32,
    pub predict_owner: bool,
    pub reconciliation_threshold: f32,
    pub position_threshold: f32,
    pub rotation_threshold_deg: f32,
}

impl Default for NetworkTransform3D {
    fn default() -> Self {
        Self {
            enabled: true,
            sync_position: true,
            sync_rotation: true,
            sync_scale: false,
            interpolate: true,
            interpolation_delay_secs: 0.10,
            predict_owner: true,
            reconciliation_threshold: 0.05,
            position_threshold: 0.005,
            rotation_threshold_deg: 0.5,
        }
    }
}

/// Type-erased packet transport wrapper allowing UDP and in-memory transports to share one session type.
pub struct DynTransport(std::sync::Mutex<Box<dyn NetTransport>>);

impl DynTransport {
    pub fn new<T: NetTransport + 'static>(transport: T) -> Self {
        Self(std::sync::Mutex::new(Box::new(transport)))
    }
}

impl NetTransport for DynTransport {
    fn local_addr(&self) -> String {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).local_addr()
    }

    fn send(&mut self, addr: &str, bytes: &[u8]) -> Result<(), me_net::NetError> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(addr, bytes)
    }

    fn recv(&mut self) -> Option<(String, Vec<u8>)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).recv()
    }
}

enum NetSessionKind {
    Offline,
    Server(NetServerSession<DynTransport>),
    Client(NetClientSession<DynTransport>),
}

impl Default for NetSessionKind {
    fn default() -> Self {
        Self::Offline
    }
}

/// Transient multiplayer runtime resource managing active server/client sessions and replicated state.
#[derive(Resource, Default)]
pub struct NetworkWorld3D {
    session: NetSessionKind,
    server_snapshot_rate_hz: f32,
    pub props: HashMap<u64, BTreeMap<String, ReplicatedPropValue>>,
    pub incoming_rpcs: Vec<NetRpcMessage>,
    pub last_inputs: HashMap<u32, ClientInputFrame>,
    pub server_snapshot_accum: f32,
    pub client_render_time: f64,
    pub local_addr: String,
    last_sent_transforms: HashMap<u64, NetTransformSample>,
    entity_sync_accum: HashMap<u64, f32>,
}

impl NetworkWorld3D {
    pub fn start_server_udp(&mut self, port: u16) -> Result<(), String> {
        let host = if me_net::is_loopback_only_env() {
            "127.0.0.1"
        } else {
            "0.0.0.0"
        };
        let addr = format!("{host}:{port}");
        let transport = UdpTransport::bind(&addr).map_err(|err| err.to_string())?;
        self.start_server_with_transport(transport, NetServerConfig::default());
        Ok(())
    }

    pub fn connect_client_udp(&mut self, addr: &str) -> Result<(), String> {
        if addr.is_empty() || addr.contains('\0') {
            return Err("InvalidNetworkAddress".into());
        }
        let bind_addr = if me_net::is_loopback_only_env() {
            "127.0.0.1:0"
        } else {
            "0.0.0.0:0"
        };
        let transport = UdpTransport::bind(bind_addr).map_err(|err| err.to_string())?;
        let config = NetClientConfig {
            server_addr: addr.to_owned(),
            ..NetClientConfig::default()
        };
        self.connect_client_with_transport(transport, config);
        Ok(())
    }

    pub fn start_server_with_transport<T: NetTransport + 'static>(
        &mut self,
        transport: T,
        config: NetServerConfig,
    ) {
        self.clear_transient();
        let dyn_transport = DynTransport::new(transport);
        self.local_addr = dyn_transport.local_addr();
        self.server_snapshot_rate_hz = config.snapshot_rate_hz.max(1.0);
        self.session = NetSessionKind::Server(NetServerSession::new(dyn_transport, config));
    }

    pub fn connect_client_with_transport<T: NetTransport + 'static>(
        &mut self,
        transport: T,
        config: NetClientConfig,
    ) {
        self.clear_transient();
        let dyn_transport = DynTransport::new(transport);
        self.local_addr = dyn_transport.local_addr();
        self.session = NetSessionKind::Client(NetClientSession::new(dyn_transport, config));
    }

    pub fn disconnect(&mut self) {
        if let NetSessionKind::Client(client) = &mut self.session {
            client.disconnect();
        }
        self.session = NetSessionKind::Offline;
        self.local_addr.clear();
        self.server_snapshot_accum = 0.0;
        self.client_render_time = 0.0;
    }

    pub fn clear_transient(&mut self) {
        self.disconnect();
        self.props.clear();
        self.incoming_rpcs.clear();
        self.last_inputs.clear();
        self.last_sent_transforms.clear();
        self.entity_sync_accum.clear();
    }

    pub fn status(&self) -> ScriptNetStatus {
        match &self.session {
            NetSessionKind::Offline => ScriptNetStatus {
                role: "offline".into(),
                ..Default::default()
            },
            NetSessionKind::Server(server) => ScriptNetStatus {
                role: "server".into(),
                connected: true,
                peer_id: NetPeerId::SERVER.0,
                rtt_ms: 0.0,
                server_tick: server.server_tick(),
                peer_count: server.peer_count() as u32,
            },
            NetSessionKind::Client(client) => ScriptNetStatus {
                role: "client".into(),
                connected: client.state() == NetConnectionState::Connected,
                peer_id: client.peer_id().map_or(0, |p| p.0),
                rtt_ms: client.rtt_ms(),
                server_tick: client.server_tick(),
                peer_count: u32::from(client.state() == NetConnectionState::Connected),
            },
        }
    }

    pub fn set_prop(
        &mut self,
        net_id: u64,
        key: String,
        val: ReplicatedPropValue,
    ) -> Result<(), String> {
        if key.is_empty() || key.len() > MAX_PROP_KEY_BYTES || key.contains('\0') {
            return Err("InvalidNetPropKey".into());
        }
        match &val {
            ReplicatedPropValue::Float(f) if !f.is_finite() => {
                return Err("InvalidNetPropValue".into());
            }
            ReplicatedPropValue::Vec3(v) if !v.iter().all(|c| c.is_finite()) => {
                return Err("InvalidNetPropValue".into());
            }
            ReplicatedPropValue::String(s) if s.len() > MAX_RPC_PAYLOAD_BYTES => {
                return Err("NetPropStringTooLong".into());
            }
            _ => {}
        }
        let map = self.props.entry(net_id).or_default();
        if !map.contains_key(&key) && map.len() >= MAX_ENTITY_PROPS {
            return Err("MaxEntityPropsExceeded".into());
        }
        map.insert(key, val);
        Ok(())
    }

    pub fn remove_prop(&mut self, net_id: u64, key: &str) -> bool {
        let Some(map) = self.props.get_mut(&net_id) else {
            return false;
        };
        let removed = map.remove(key).is_some();
        if map.is_empty() {
            self.props.remove(&net_id);
        }
        removed
    }

    pub fn get_prop(&self, net_id: u64, key: &str) -> Option<&ReplicatedPropValue> {
        self.props.get(&net_id)?.get(key)
    }

    pub fn send_rpc(
        &mut self,
        net_id: u64,
        method: String,
        payload: String,
        target: NetRpcTarget,
    ) -> Result<bool, String> {
        if method.is_empty() || method.len() > MAX_RPC_METHOD_BYTES || method.contains('\0') {
            return Err("InvalidRpcMethod".into());
        }
        if payload.len() > MAX_RPC_PAYLOAD_BYTES || payload.contains('\0') {
            return Err("InvalidRpcPayload".into());
        }
        match &mut self.session {
            NetSessionKind::Offline => Ok(false),
            NetSessionKind::Server(server) => {
                let rpc = NetRpcMessage {
                    seq: 0,
                    net_id: NetId(net_id),
                    method,
                    payload,
                    target,
                    sender: NetPeerId::SERVER,
                };
                server.send_rpc(rpc).map_err(|err| err.to_string())?;
                Ok(true)
            }
            NetSessionKind::Client(client) => {
                client
                    .send_rpc(NetId(net_id), method, payload, target)
                    .map_err(|err| err.to_string())?;
                Ok(true)
            }
        }
    }

    pub fn peek_rpcs(&self, net_id_filter: Option<u64>) -> Vec<NetRpcMessage> {
        self.incoming_rpcs
            .iter()
            .filter(|rpc| net_id_filter.is_none_or(|id| rpc.net_id.0 == id))
            .cloned()
            .collect()
    }

    pub fn clear_rpcs(&mut self, net_id_filter: Option<u64>) {
        match net_id_filter {
            None => self.incoming_rpcs.clear(),
            Some(id) => self.incoming_rpcs.retain(|rpc| rpc.net_id.0 != id),
        }
    }

    pub fn submit_input(
        &mut self,
        move_axis: [f32; 3],
        look_yaw: f32,
        buttons: u32,
        predicted_pos: [f32; 3],
    ) -> Result<bool, String> {
        if !move_axis.iter().all(|v| v.is_finite())
            || !look_yaw.is_finite()
            || !predicted_pos.iter().all(|v| v.is_finite())
        {
            return Err("InvalidNetworkInput".into());
        }
        match &mut self.session {
            NetSessionKind::Client(client) => {
                client
                    .submit_input(move_axis, look_yaw, buttons, predicted_pos)
                    .map_err(|err| err.to_string())?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn push_incoming_rpc(&mut self, rpc: NetRpcMessage) {
        if self.incoming_rpcs.len() >= MAX_INCOMING_RPCS {
            self.incoming_rpcs.remove(0);
        }
        self.incoming_rpcs.push(rpc);
    }
}

/// Deterministic `net_id` resolver: authored ID, else `SceneRecordId`, else raw entity bits.
pub fn effective_net_id(
    obj: &NetworkObject3D,
    record_id: Option<&SceneRecordId>,
    entity: Entity,
) -> u64 {
    if obj.net_id != 0 {
        obj.net_id
    } else if let Some(rid) = record_id
        && rid.0 != 0
    {
        rid.0
    } else {
        entity.to_bits()
    }
}

/// Disconnects any active multiplayer session and clears transient runtime buffers.
pub fn clear_net_runtime(world: &mut World) {
    if let Some(mut net) = world.get_resource_mut::<NetworkWorld3D>() {
        net.clear_transient();
    }
}

/// Registers multiplayer components, `NetworkWorld3D`, and fixed-timestep sync systems.
pub struct NetworkPlugin3D;

impl Plugin for NetworkPlugin3D {
    fn name(&self) -> &'static str {
        "me.scene.network_3d"
    }

    fn build(&self, app: &mut App) {
        app.insert_resource(NetworkWorld3D::default());
        app.world.register_component::<NetworkObject3D>();
        app.world.register_component::<NetworkTransform3D>();
        app.add_systems(
            Stage::FixedUpdate,
            poll_network_in_3d_system.before(ScriptFixedUpdate),
        );
        app.add_systems(
            Stage::FixedUpdate,
            publish_network_out_3d_system.after(PhysicsFixedUpdate),
        );
    }
}

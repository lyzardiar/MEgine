//! Integration and unit tests for `me-net`.

use crate::*;

fn pump_hub(
    hub: &MemoryNetworkHub,
    server: &mut NetServerSession<MemoryTransport>,
    clients: &mut [&mut NetClientSession<MemoryTransport>],
    dt: f32,
) -> (Vec<ServerEvent>, Vec<Vec<ClientEvent>>) {
    let mut server_events = Vec::new();
    let mut client_events: Vec<Vec<ClientEvent>> = vec![Vec::new(); clients.len()];
    hub.step_deliver();
    server_events.extend(server.poll(dt));
    hub.step_deliver();
    for (idx, client) in clients.iter_mut().enumerate() {
        client_events[idx].extend(client.poll(dt));
    }
    hub.step_deliver();
    (server_events, client_events)
}

#[test]
fn protocol_roundtrip_and_rejection_guards() {
    let packet = NetPacket::Snapshot {
        server_tick: 42,
        last_processed_input: 9,
        states: vec![ReplicatedEntityState {
            net_id: NetId(1001),
            owner_peer: NetPeerId(2),
            transform: Some(NetTransformSample {
                position: [1.0, 2.0, 3.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
                linear_velocity: [0.5, 0.0, -0.5],
            }),
            props: vec![
                ("hp".into(), ReplicatedPropValue::Int(95)),
                ("alive".into(), ReplicatedPropValue::Bool(true)),
                ("speed".into(), ReplicatedPropValue::Float(6.5)),
                ("tag".into(), ReplicatedPropValue::String("hero".into())),
            ],
        }],
    };

    let bytes = encode_packet(&packet).expect("encode valid snapshot");
    assert!(bytes.len() <= MAX_PACKET_BYTES);
    assert_eq!(&bytes[..8], &NET_PROTOCOL_MAGIC);
    assert_eq!(decode_packet(&bytes).expect("decode valid snapshot"), packet);

    // Corruption rejection (flip a payload byte).
    let mut corrupted = bytes.clone();
    let last = corrupted.len() - 1;
    corrupted[last] ^= 0x5A;
    assert!(matches!(
        decode_packet(&corrupted),
        Err(NetError::ChecksumMismatch)
    ));

    // Magic rejection.
    let mut bad_magic = bytes.clone();
    bad_magic[0] = b'X';
    assert!(matches!(decode_packet(&bad_magic), Err(NetError::BadMagic)));

    // Oversize rejection on both encode and decode.
    let too_many_states: Vec<ReplicatedEntityState> = (0..64)
        .map(|i| ReplicatedEntityState {
            net_id: NetId(i),
            owner_peer: NetPeerId::SERVER,
            transform: Some(NetTransformSample::default()),
            props: vec![],
        })
        .collect();
    let oversize_packet = NetPacket::Snapshot {
        server_tick: 1,
        last_processed_input: 0,
        states: too_many_states,
    };
    assert!(matches!(
        encode_packet(&oversize_packet),
        Err(NetError::PacketTooLarge { .. })
    ));
    let raw_oversize = vec![0u8; MAX_PACKET_BYTES + 1];
    assert!(matches!(
        decode_packet(&raw_oversize),
        Err(NetError::PacketTooLarge { .. })
    ));

    // Non-finite float rejection.
    let nan_packet = NetPacket::InputBatch {
        peer_id: NetPeerId(1),
        ack_snapshot_tick: 0,
        inputs: vec![ClientInputFrame {
            input_seq: 1,
            tick: 1,
            move_axis: [f32::NAN, 0.0, 0.0],
            look_yaw: 0.0,
            buttons: 0,
        }],
    };
    assert!(matches!(
        encode_packet(&nan_packet),
        Err(NetError::InvalidPayload(_))
    ));
}

#[test]
fn handshake_heartbeat_rtt_snapshot_and_slerp_extrapolation() {
    let hub = MemoryNetworkHub::new();
    let server_cfg = NetServerConfig {
        tick_rate_hz: 20.0,
        ..Default::default()
    };
    let mut server = NetServerSession::new(hub.register("server"), server_cfg);
    let client_cfg = NetClientConfig {
        server_addr: "server".into(),
        tick_rate_hz: 20.0,
        heartbeat_interval_secs: 0.05,
        ..Default::default()
    };
    let mut client = NetClientSession::new(hub.register("client-a"), client_cfg);

    let (sev, cev) = pump_hub(&hub, &mut server, &mut [&mut client], 0.0);
    assert!(matches!(sev.as_slice(), [ServerEvent::PeerConnected { peer_id, .. }] if *peer_id == NetPeerId(1)));
    assert!(matches!(cev[0].as_slice(), [ClientEvent::Connected { peer_id, .. }] if *peer_id == NetPeerId(1)));
    assert_eq!(client.state(), NetConnectionState::Connected);
    assert_eq!(server.peer_count(), 1);

    // Trigger heartbeat -> ack over several virtual ticks to measure RTT > 0.
    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.06);
    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.02);
    assert!(client.rtt_ms() >= 19.0, "expected RTT ~20ms, got {}", client.rtt_ms());

    // Push two snapshots separated by 2 ticks at 20 Hz (span = 0.1s).
    let entity = NetId(7);
    let q0 = [0.0, 0.0, 0.0, 1.0];
    // 90 deg around Y, deliberately negated to test shortest-arc sign flip.
    let half = std::f32::consts::FRAC_PI_4;
    let q1 = [0.0, -half.sin(), 0.0, -half.cos()];

    let tick0 = server.server_tick();
    server
        .publish_snapshot(&[ReplicatedEntityState {
            net_id: entity,
            owner_peer: NetPeerId(1),
            transform: Some(NetTransformSample {
                position: [0.0, 0.0, 0.0],
                rotation: q0,
                scale: [1.0, 1.0, 1.0],
                linear_velocity: [10.0, 0.0, 0.0],
            }),
            props: vec![],
        }])
        .expect("publish snap 0");
    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.05);
    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.05);
    let tick1 = server.server_tick();
    assert!(tick1 > tick0, "expected server tick to advance");
    server
        .publish_snapshot(&[ReplicatedEntityState {
            net_id: entity,
            owner_peer: NetPeerId(1),
            transform: Some(NetTransformSample {
                position: [1.0, 0.0, 0.0],
                rotation: q1,
                scale: [2.0, 2.0, 2.0],
                linear_velocity: [10.0, 0.0, 0.0],
            }),
            props: vec![],
        }])
        .expect("publish snap 1");
    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.0);

    let t0 = f64::from(tick0) / 20.0;
    let t1 = f64::from(tick1) / 20.0;
    // Sample midpoint between tick0 and tick1.
    let mid = client
        .interpolator()
        .sample(entity, (t0 + t1) * 0.5, DEFAULT_MAX_EXTRAPOLATION_SECS)
        .expect("midpoint sample");
    assert!((mid.position[0] - 0.5).abs() < 1e-4, "got mid.position={:?}", mid.position);
    assert!((mid.scale[0] - 1.5).abs() < 1e-4, "got mid.scale={:?}", mid.scale);
    // Shortest-arc midpoint between 0 and 90 deg is 45 deg (w = cos(22.5 deg) ~ 0.9239).
    let expected_w = (std::f32::consts::FRAC_PI_8).cos();
    assert!(
        (mid.rotation[3].abs() - expected_w).abs() < 1e-3,
        "expected shortest-arc slerp w≈{expected_w}, got {:?}",
        mid.rotation
    );

    // Extrapolation past latest (t1) by 0.5s must clamp to 0.15s => pos.x = 1.0 + 10*0.15 = 2.5.
    let extrap = client
        .interpolator()
        .sample(entity, t1 + 0.5, 0.15)
        .expect("extrapolated sample");
    assert!((extrap.position[0] - 2.5).abs() < 1e-4, "got extrap.position={:?}", extrap.position);
}

#[test]
fn prediction_and_reconciliation_under_divergence() {
    let mut buffer = PredictionBuffer::new(64);
    for seq in 1..=5 {
        buffer.push(
            ClientInputFrame {
                input_seq: seq,
                tick: seq,
                move_axis: [1.0, 0.0, 0.0],
                look_yaw: 0.0,
                buttons: 0,
            },
            [seq as f32, 0.0, 0.0],
        );
    }

    // Within threshold: no correction, seq 1..=2 discarded.
    let ok = buffer.reconcile(2, [2.01, 0.0, 0.0], 0.05);
    assert!(!ok.corrected);
    assert!(ok.replay_inputs.is_empty());
    assert_eq!(buffer.len(), 3);

    // Diverged at seq 3: corrected == true, error == 1.5, remaining unacked [4, 5] replayed.
    let diverged = buffer.reconcile(3, [1.5, 0.0, 0.0], 0.05);
    assert!(diverged.corrected);
    assert!((diverged.error - 1.5).abs() < 1e-5);
    let replay_seqs: Vec<u32> = diverged.replay_inputs.iter().map(|i| i.input_seq).collect();
    assert_eq!(replay_seqs, vec![4, 5]);
}

#[test]
fn reliable_rpc_delivers_exactly_once_under_33_percent_loss() {
    let hub = MemoryNetworkHub::new();
    let mut server = NetServerSession::new(
        hub.register("server"),
        NetServerConfig {
            reliable_resend_secs: 0.05,
            ..Default::default()
        },
    );
    let mut client = NetClientSession::new(
        hub.register("client"),
        NetClientConfig {
            server_addr: "server".into(),
            reliable_resend_secs: 0.05,
            timeout_secs: 10.0,
            ..Default::default()
        },
    );
    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.0);
    assert_eq!(client.state(), NetConnectionState::Connected);

    hub.set_packet_loss_pattern(Some(3));
    let mut server_rpcs = Vec::new();
    let mut client_rpcs = Vec::new();

    for i in 0..6 {
        client
            .send_rpc(NetId(10), "fire".into(), format!("shot-{i}"), NetRpcTarget::Server)
            .expect("client send rpc");
        server
            .send_rpc(NetRpcMessage {
                seq: i + 1,
                net_id: NetId(10),
                method: "damage".into(),
                payload: format!("hp-{i}"),
                target: NetRpcTarget::Peer(NetPeerId(1)),
                sender: NetPeerId::SERVER,
            })
            .expect("server send rpc");
    }

    // Step enough time for retransmissions and ACKs to clear through 33% loss.
    for _ in 0..40 {
        let (sev, cev) = pump_hub(&hub, &mut server, &mut [&mut client], 0.05);
        for ev in sev {
            if let ServerEvent::RpcReceived { rpc } = ev {
                server_rpcs.push(rpc.payload);
            }
        }
        for ev in &cev[0] {
            if let ClientEvent::RpcReceived { rpc } = ev {
                client_rpcs.push(rpc.payload.clone());
            }
        }
    }

    server_rpcs.sort();
    client_rpcs.sort();
    let expected_server: Vec<String> = (0..6).map(|i| format!("shot-{i}")).collect();
    let expected_client: Vec<String> = (0..6).map(|i| format!("hp-{i}")).collect();
    assert_eq!(server_rpcs, expected_server);
    assert_eq!(client_rpcs, expected_client);
}

#[test]
fn link_outage_reconnects_preserving_peer_id_and_token() {
    let hub = MemoryNetworkHub::new();
    let mut server = NetServerSession::new(
        hub.register("server"),
        NetServerConfig {
            peer_timeout_secs: 0.4,
            reconnect_window_secs: 5.0,
            ..Default::default()
        },
    );
    let mut client = NetClientSession::new(
        hub.register("client"),
        NetClientConfig {
            server_addr: "server".into(),
            timeout_secs: 0.3,
            heartbeat_interval_secs: 0.1,
            reconnect_backoff_secs: 0.1,
            max_reconnect_attempts: 10,
            ..Default::default()
        },
    );
    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.0);
    let initial_peer_id = client.peer_id().expect("assigned peer id");
    let initial_token = client.session_token();

    // Sever link until both sides time out.
    hub.set_link_down("server", "client", true);
    let mut saw_server_disconnect = false;
    for _ in 0..5 {
        let (sev, _) = pump_hub(&hub, &mut server, &mut [&mut client], 0.15);
        saw_server_disconnect |= sev
            .iter()
            .any(|e| matches!(e, ServerEvent::PeerDisconnected { peer_id } if *peer_id == initial_peer_id));
    }
    assert!(saw_server_disconnect);
    assert_eq!(client.state(), NetConnectionState::Reconnecting);

    // Restore link and verify seamless reconnect preserving NetPeerId & session token.
    hub.set_link_down("server", "client", false);
    let mut saw_server_reconnect = false;
    let mut saw_client_reconnect = false;
    for _ in 0..5 {
        let (sev, cev) = pump_hub(&hub, &mut server, &mut [&mut client], 0.12);
        saw_server_reconnect |= sev
            .iter()
            .any(|e| matches!(e, ServerEvent::PeerReconnected { peer_id, .. } if *peer_id == initial_peer_id));
        saw_client_reconnect |= cev[0]
            .iter()
            .any(|e| matches!(e, ClientEvent::Reconnected { peer_id, .. } if *peer_id == initial_peer_id));
    }
    assert!(saw_server_reconnect);
    assert!(saw_client_reconnect);
    assert_eq!(client.state(), NetConnectionState::Connected);
    assert_eq!(client.peer_id(), Some(initial_peer_id));
    assert_eq!(client.session_token(), initial_token);
}

#[test]
fn udp_loopback_end_to_end_and_policy_guard() {
    // Non-loopback address must be rejected when loopback_only is enabled.
    assert!(matches!(
        UdpTransport::bind_with_loopback_policy("8.8.8.8:0", true),
        Err(NetError::LoopbackOnlyRejected(_))
    ));

    let server_transport = UdpTransport::bind_with_loopback_policy("127.0.0.1:0", true)
        .expect("bind loopback server");
    let server_addr = server_transport.local_addr();
    let client_transport = UdpTransport::bind_with_loopback_policy("127.0.0.1:0", true)
        .expect("bind loopback client");

    let mut server = NetServerSession::new(server_transport, NetServerConfig::default());
    let mut client = NetClientSession::new(
        client_transport,
        NetClientConfig {
            server_addr,
            ..Default::default()
        },
    );

    let mut connected = false;
    let mut got_snapshot = false;
    let mut got_rpc = false;
    let mut snapshot_sent = false;

    for _ in 0..50 {
        let sev = server.poll(0.016);
        for ev in sev {
            if let ServerEvent::RpcReceived { rpc } = ev
                && rpc.method == "ping_rpc"
            {
                got_rpc = true;
            }
        }
        if server.peer_count() == 1 && !snapshot_sent {
            snapshot_sent = true;
            server
                .publish_snapshot(&[ReplicatedEntityState {
                    net_id: NetId(99),
                    owner_peer: NetPeerId(1),
                    transform: Some(NetTransformSample {
                        position: [3.0, 4.0, 5.0],
                        ..Default::default()
                    }),
                    props: vec![],
                }])
                .expect("udp snapshot");
        }
        let cev = client.poll(0.016);
        for ev in cev {
            match ev {
                ClientEvent::Connected { .. } => {
                    connected = true;
                    client
                        .send_rpc(NetId(99), "ping_rpc".into(), "ok".into(), NetRpcTarget::Server)
                        .expect("udp rpc");
                }
                ClientEvent::SnapshotReceived { states, .. } => {
                    got_snapshot = states.iter().any(|s| s.net_id == NetId(99));
                }
                _ => {}
            }
        }
        if connected && got_snapshot && got_rpc {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    assert!(connected, "UDP client failed to connect");
    assert!(got_snapshot, "UDP client failed to receive snapshot");
    assert!(got_rpc, "UDP server failed to receive RPC");
}

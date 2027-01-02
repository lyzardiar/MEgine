//! Regression tests for P0/P1 code review fixes in `me-net`.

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
fn spoofed_disconnect_from_wrong_addr_is_ignored() {
    let hub = MemoryNetworkHub::new();
    let mut server = NetServerSession::new(hub.register("server"), NetServerConfig::default());
    let mut victim = NetClientSession::new(
        hub.register("victim"),
        NetClientConfig {
            server_addr: "server".into(),
            ..Default::default()
        },
    );
    let mut attacker = hub.register("attacker");

    let _ = pump_hub(&hub, &mut server, &mut [&mut victim], 0.0);
    let victim_id = victim.peer_id().expect("victim peer id");
    assert_eq!(server.peer_count(), 1);

    let spoofed = encode_packet(&NetPacket::Disconnect { peer_id: victim_id }).expect("encode");
    attacker.send("server", &spoofed).expect("send spoofed");
    let (sev, _) = pump_hub(&hub, &mut server, &mut [&mut victim], 0.016);

    assert!(
        !sev.iter()
            .any(|e| matches!(e, ServerEvent::PeerDisconnected { .. })),
        "spoofed disconnect must not emit PeerDisconnected"
    );
    assert_eq!(server.peer_count(), 1);
    assert_eq!(victim.state(), NetConnectionState::Connected);
}

#[test]
fn client_drops_spoofed_disconnect_and_snapshot_from_unknown_source() {
    let hub = MemoryNetworkHub::new();
    let mut server = NetServerSession::new(hub.register("server"), NetServerConfig::default());
    let mut client = NetClientSession::new(
        hub.register("client"),
        NetClientConfig {
            server_addr: "server".into(),
            ..Default::default()
        },
    );
    let mut attacker = hub.register("attacker");

    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.0);
    assert_eq!(client.state(), NetConnectionState::Connected);

    let spoofed_snap = encode_packet(&NetPacket::Snapshot {
        server_tick: 999,
        last_processed_input: 0,
        states: vec![ReplicatedEntityState {
            net_id: NetId(42),
            owner_peer: NetPeerId(1),
            transform: Some(NetTransformSample {
                position: [99.0, 99.0, 99.0],
                ..Default::default()
            }),
            props: vec![],
        }],
    })
    .expect("encode snapshot");
    let spoofed_disc =
        encode_packet(&NetPacket::Disconnect { peer_id: NetPeerId(1) }).expect("encode disc");
    attacker.send("client", &spoofed_snap).expect("send snap");
    attacker.send("client", &spoofed_disc).expect("send disc");

    let (_, cev) = pump_hub(&hub, &mut server, &mut [&mut client], 0.016);
    assert!(cev[0].is_empty(), "spoofed packets must be dropped: {:?}", cev[0]);
    assert_eq!(client.state(), NetConnectionState::Connected);
    assert_eq!(client.interpolator().snapshot_count(), 0);
    assert!(client.server_tick() < 999);
}

#[test]
fn zero_token_active_hijack_and_peer_table_cap_are_rejected() {
    let hub = MemoryNetworkHub::new();
    let mut server = NetServerSession::new(
        hub.register("server"),
        NetServerConfig {
            max_clients: 1,
            peer_timeout_secs: 0.2,
            reconnect_window_secs: 5.0,
            ..Default::default()
        },
    );
    let mut client = NetClientSession::new(
        hub.register("client"),
        NetClientConfig {
            server_addr: "server".into(),
            ..Default::default()
        },
    );
    let mut attacker = hub.register("attacker");
    let mut newcomer = hub.register("newcomer");

    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.0);
    let victim_id = client.peer_id().expect("victim id");
    let victim_token = client.session_token();
    assert_ne!(victim_token, 0);

    // Token == 0 must be rejected.
    let zero_tok = encode_packet(&NetPacket::ConnectRequest {
        protocol: NET_PROTOCOL_VERSION,
        session_token: 0,
        reconnect_peer: None,
    })
    .expect("encode");
    attacker.send("server", &zero_tok).expect("send");

    // Reconnect attempt while peer is STILL connected must be rejected (even with matching token).
    let hijack = encode_packet(&NetPacket::ConnectRequest {
        protocol: NET_PROTOCOL_VERSION,
        session_token: victim_token,
        reconnect_peer: Some(victim_id),
    })
    .expect("encode");
    attacker.send("server", &hijack).expect("send");

    let (sev, _) = pump_hub(&hub, &mut server, &mut [&mut client], 0.016);
    assert!(
        !sev.iter()
            .any(|e| matches!(e, ServerEvent::PeerReconnected { .. } | ServerEvent::PeerConnected { .. })),
        "zero-token and active hijack requests must not connect: {sev:?}"
    );
    let mut rejects = 0;
    while let Some((_, raw)) = attacker.recv() {
        if matches!(decode_packet(&raw), Ok(NetPacket::ConnectReject { .. })) {
            rejects += 1;
        }
    }
    assert_eq!(rejects, 2, "expected ConnectReject for both bad requests");

    // Time out the victim so it stays in the reconnect window (max_clients = 1).
    hub.set_link_down("server", "client", true);
    let (sev, _) = pump_hub(&hub, &mut server, &mut [&mut client], 0.25);
    assert!(
        sev.iter()
            .any(|e| matches!(e, ServerEvent::PeerDisconnected { peer_id } if *peer_id == victim_id))
    );
    assert_eq!(server.peer_count(), 0);

    // Newcomer must still be rejected while disconnected peer occupies the reconnect slot.
    let fresh = encode_packet(&NetPacket::ConnectRequest {
        protocol: NET_PROTOCOL_VERSION,
        session_token: 12345,
        reconnect_peer: None,
    })
    .expect("encode");
    newcomer.send("server", &fresh).expect("send");
    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.016);
    let (_, reply) = newcomer.recv().expect("expected reject reply");
    assert!(matches!(
        decode_packet(&reply),
        Ok(NetPacket::ConnectReject { .. })
    ));
}

#[test]
fn disconnected_client_ignores_late_packets_and_server_restart_resets_state() {
    let hub = MemoryNetworkHub::new();
    let mut server = NetServerSession::new(
        hub.register("server"),
        NetServerConfig {
            tick_rate_hz: 20.0,
            peer_timeout_secs: 0.2,
            reconnect_window_secs: 5.0,
            ..Default::default()
        },
    );
    let mut client = NetClientSession::new(
        hub.register("client"),
        NetClientConfig {
            server_addr: "server".into(),
            tick_rate_hz: 20.0,
            timeout_secs: 0.2,
            heartbeat_interval_secs: 1.0,
            reconnect_backoff_secs: 0.1,
            max_reconnect_attempts: 10,
            ..Default::default()
        },
    );
    let mut fake_server = hub.register("server");

    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.0);
    // Advance server tick and push a snapshot + predicted input.
    for _ in 0..5 {
        let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.05);
    }
    let old_tick = server.server_tick();
    assert!(old_tick >= 4);
    server
        .publish_snapshot(&[ReplicatedEntityState {
            net_id: NetId(1),
            owner_peer: NetPeerId(1),
            transform: Some(NetTransformSample::default()),
            props: vec![],
        }])
        .expect("publish");
    client
        .submit_input([1.0, 0.0, 0.0], 0.0, 0, [1.0, 0.0, 0.0])
        .expect("input");
    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.0);
    assert_eq!(client.interpolator().snapshot_count(), 1);
    assert_eq!(client.prediction_mut().len(), 1);

    // Server restarts at lower tick and accepts reconnecting client.
    hub.set_link_down("server", "client", true);
    let _ = pump_hub(&hub, &mut server, &mut [&mut client], 0.25);
    assert_eq!(client.state(), NetConnectionState::Reconnecting);
    let restart_accept = encode_packet(&NetPacket::ConnectAccept {
        peer_id: client.peer_id().unwrap(),
        session_token: client.session_token(),
        server_tick: 1,
    })
    .expect("encode");
    hub.set_link_down("server", "client", false);
    fake_server.send("client", &restart_accept).expect("send");
    let (_, cev) = pump_hub(&hub, &mut server, &mut [&mut client], 0.016);
    assert!(
        cev[0]
            .iter()
            .any(|e| matches!(e, ClientEvent::Reconnected { server_tick: 1, .. }))
    );
    assert_eq!(client.server_tick(), 1);
    assert_eq!(client.interpolator().snapshot_count(), 0);
    assert_eq!(client.prediction_mut().len(), 0);

    // After explicit disconnect, late ConnectAccept and Snapshot must be ignored.
    client.disconnect();
    assert_eq!(client.state(), NetConnectionState::Disconnected);
    let late_accept = encode_packet(&NetPacket::ConnectAccept {
        peer_id: client.peer_id().unwrap(),
        session_token: client.session_token(),
        server_tick: 50,
    })
    .expect("encode");
    let late_snap = encode_packet(&NetPacket::Snapshot {
        server_tick: 51,
        last_processed_input: 0,
        states: vec![ReplicatedEntityState {
            net_id: NetId(1),
            owner_peer: NetPeerId(1),
            transform: Some(NetTransformSample::default()),
            props: vec![],
        }],
    })
    .expect("encode");
    fake_server.send("client", &late_accept).expect("send");
    fake_server.send("client", &late_snap).expect("send");
    let (_, cev) = pump_hub(&hub, &mut server, &mut [&mut client], 0.016);
    assert!(cev[0].is_empty(), "disconnected client must ignore late packets");
    assert_eq!(client.state(), NetConnectionState::Disconnected);
    assert_eq!(client.interpolator().snapshot_count(), 0);
}

#[test]
fn rpc_relay_requires_entity_owner_and_excludes_sender() {
    let hub = MemoryNetworkHub::new();
    let mut server = NetServerSession::new(hub.register("server"), NetServerConfig::default());
    let mut owner = NetClientSession::new(
        hub.register("owner"),
        NetClientConfig {
            server_addr: "server".into(),
            timeout_secs: 10.0,
            ..Default::default()
        },
    );
    let mut other = NetClientSession::new(
        hub.register("other"),
        NetClientConfig {
            server_addr: "server".into(),
            timeout_secs: 10.0,
            ..Default::default()
        },
    );

    let _ = pump_hub(&hub, &mut server, &mut [&mut owner, &mut other], 0.0);
    let owner_id = owner.peer_id().expect("owner id");
    server
        .publish_snapshot(&[ReplicatedEntityState {
            net_id: NetId(77),
            owner_peer: owner_id,
            transform: Some(NetTransformSample::default()),
            props: vec![],
        }])
        .expect("publish owner");
    let _ = pump_hub(&hub, &mut server, &mut [&mut owner, &mut other], 0.016);

    // Non-owner tries to relay RPC::All for NetId(77) -> must be dropped.
    other
        .send_rpc(NetId(77), "emote".into(), "spoof".into(), NetRpcTarget::All)
        .expect("other rpc");
    let (sev, cev) = pump_hub(&hub, &mut server, &mut [&mut owner, &mut other], 0.016);
    assert!(
        !sev.iter().any(|e| matches!(e, ServerEvent::RpcReceived { rpc } if rpc.payload == "spoof"))
    );
    assert!(!cev[0].iter().any(|e| matches!(e, ClientEvent::RpcReceived { .. })));

    // Owner relays RPC::All for NetId(77) -> server & other receive it, owner does NOT echo.
    owner
        .send_rpc(NetId(77), "emote".into(), "wave".into(), NetRpcTarget::All)
        .expect("owner rpc");
    let (sev, cev) = pump_hub(&hub, &mut server, &mut [&mut owner, &mut other], 0.016);
    assert!(
        sev.iter()
            .any(|e| matches!(e, ServerEvent::RpcReceived { rpc } if rpc.payload == "wave"))
    );
    assert!(
        !cev[0]
            .iter()
            .any(|e| matches!(e, ClientEvent::RpcReceived { rpc } if rpc.payload == "wave")),
        "owner sender must not receive echoed All RPC"
    );
    assert!(
        cev[1]
            .iter()
            .any(|e| matches!(e, ClientEvent::RpcReceived { rpc } if rpc.payload == "wave")),
        "other peer must receive relayed All RPC"
    );
}

#[test]
fn reconcile_with_current_detects_teleport_on_empty_or_evicted_buffer() {
    let mut buffer = PredictionBuffer::new(4);
    let teleport = buffer.reconcile_with_current(0, [10.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.05);
    assert!(teleport.corrected);
    assert!((teleport.error - 9.0).abs() < 1e-5);
    assert!(teleport.replay_inputs.is_empty());

    let steady = buffer.reconcile_with_current(0, [1.02, 0.0, 0.0], [1.0, 0.0, 0.0], 0.05);
    assert!(!steady.corrected);

    // Overflow buffer (keep seqs 5..=8) and reconcile against evicted seq 2.
    for seq in 1..=8 {
        buffer.push(
            ClientInputFrame {
                input_seq: seq,
                tick: seq,
                ..Default::default()
            },
            [seq as f32, 0.0, 0.0],
        );
    }
    let evicted = buffer.reconcile_with_current(2, [2.0, 0.0, 0.0], [8.0, 0.0, 0.0], 0.05);
    assert!(evicted.corrected);
    assert!((evicted.error - 6.0).abs() < 1e-5);
    assert_eq!(evicted.replay_inputs.len(), 4);
}

#[test]
fn snapshot_interpolator_handles_u32_wraparound_and_recycles_maps() {
    let mut interp = SnapshotInterpolator::new(3);
    let entity = NetId(11);
    let rate = 20.0_f32;
    let make_state = |x: f32| {
        vec![ReplicatedEntityState {
            net_id: entity,
            owner_peer: NetPeerId(1),
            transform: Some(NetTransformSample {
                position: [x, 0.0, 0.0],
                ..Default::default()
            }),
            props: vec![],
        }]
    };

    interp.push_snapshot(u32::MAX - 1, rate, &make_state(0.0));
    let t0 = interp.latest_time().expect("t0");
    interp.push_snapshot(u32::MAX, rate, &make_state(1.0));
    let t1 = interp.latest_time().expect("t1");
    interp.push_snapshot(0, rate, &make_state(2.0));
    let t2 = interp.latest_time().expect("t2");
    interp.push_snapshot(1, rate, &make_state(3.0));
    let t3 = interp.latest_time().expect("t3");

    assert!(t1 > t0 && t2 > t1 && t3 > t2, "times must remain monotonic: {t0}, {t1}, {t2}, {t3}");
    assert!(((t2 - t1) - 0.05).abs() < 1e-5, "wrap delta mismatch: {}", t2 - t1);
    assert_eq!(interp.snapshot_count(), 3);
    assert_eq!(interp.latest_tick(), Some(1));

    // Sample midpoint across the u32::MAX -> 0 wrap boundary.
    let mid = interp
        .sample(entity, (t1 + t2) * 0.5, DEFAULT_MAX_EXTRAPOLATION_SECS)
        .expect("wrap midpoint");
    assert!((mid.position[0] - 1.5).abs() < 1e-4, "got mid.position={:?}", mid.position);
}

#[test]
fn decode_packet_reuses_aligned_scratch_buffer() {
    let packet = NetPacket::Snapshot {
        server_tick: 7,
        last_processed_input: 3,
        states: vec![ReplicatedEntityState {
            net_id: NetId(1),
            owner_peer: NetPeerId(1),
            transform: Some(NetTransformSample::default()),
            props: vec![("tag".into(), ReplicatedPropValue::String("ok".into()))],
        }],
    };
    let wire = encode_packet(&packet).expect("encode");
    assert_eq!(decode_packet(&wire).expect("first decode"), packet);
    let (ptr1, cap1) = protocol::decode_scratch_ptr_and_cap();
    assert!(cap1 >= MAX_PACKET_BYTES && cap1 <= 64 * 1024);
    assert_eq!(decode_packet(&wire).expect("second decode"), packet);
    let (ptr2, cap2) = protocol::decode_scratch_ptr_and_cap();
    assert_eq!((ptr1, cap1), (ptr2, cap2), "decode scratch buffer must be reused");
}

#[test]
fn encode_snapshot_chunks_binary_searches_on_packet_too_large() {
    let states: Vec<ReplicatedEntityState> = (0..40)
        .map(|i| ReplicatedEntityState {
            net_id: NetId(i),
            owner_peer: NetPeerId(1),
            transform: Some(NetTransformSample::default()),
            props: vec![("k".into(), ReplicatedPropValue::String("payload-bytes".into()))],
        })
        .collect();
    // Force a single oversized range so encode_snapshot_chunks must binary-split under PacketTooLarge.
    let chunks = session::encode_snapshot_chunks(5, 2, &states, &[0..states.len()])
        .expect("binary split encode");
    assert!(chunks.len() > 1, "expected multiple chunks after splitting");
    let mut decoded_ids = Vec::new();
    for raw in chunks {
        assert!(raw.len() <= MAX_PACKET_BYTES);
        match decode_packet(&raw).expect("decode chunk") {
            NetPacket::Snapshot {
                server_tick: 5,
                last_processed_input: 2,
                states: chunk_states,
            } => {
                decoded_ids.extend(chunk_states.into_iter().map(|s| s.net_id.0));
            }
            other => panic!("unexpected packet: {other:?}"),
        }
    }
    let expected: Vec<u64> = (0..40).collect();
    assert_eq!(decoded_ids, expected);
}

#[test]
fn snapshot_interpolator_handles_partial_snapshots_with_staggered_intervals() {
    let mut interp = SnapshotInterpolator::new(16);
    let fast = NetId(1);
    let slow = NetId(2);
    let rate = 20.0_f32;
    let state = |id: NetId, x: f32| ReplicatedEntityState {
        net_id: id,
        owner_peer: NetPeerId(1),
        transform: Some(NetTransformSample {
            position: [x, 0.0, 0.0],
            ..Default::default()
        }),
        props: vec![],
    };

    // slow appears only at ticks 0 and 4; fast appears every tick.
    interp.push_snapshot(0, rate, &[state(fast, 0.0), state(slow, 0.0)]);
    let t0 = interp.latest_time().expect("t0");
    interp.push_snapshot(1, rate, &[state(fast, 1.0)]);
    interp.push_snapshot(2, rate, &[state(fast, 2.0)]);
    let t2 = interp.latest_time().expect("t2");
    interp.push_snapshot(3, rate, &[state(fast, 3.0)]);
    interp.push_snapshot(4, rate, &[state(fast, 4.0), state(slow, 8.0)]);
    let t4 = interp.latest_time().expect("t4");

    let mid = interp
        .sample(slow, (t0 + t4) * 0.5, DEFAULT_MAX_EXTRAPOLATION_SECS)
        .expect("interpolated slow");
    assert!((mid.position[0] - 4.0).abs() < 1e-4, "got {:?}", mid.position);

    let q1 = interp
        .sample(slow, t0 + (t4 - t0) * 0.25, DEFAULT_MAX_EXTRAPOLATION_SECS)
        .expect("quarter slow");
    assert!((q1.position[0] - 2.0).abs() < 1e-4, "got {:?}", q1.position);

    let fast_mid = interp
        .sample(fast, t2, DEFAULT_MAX_EXTRAPOLATION_SECS)
        .expect("fast at t2");
    assert!((fast_mid.position[0] - 2.0).abs() < 1e-4, "got {:?}", fast_mid.position);

    // Slow entity absent from latest snapshot still extrapolates cleanly.
    interp.push_snapshot(5, rate, &[state(fast, 5.0)]);
    let t5 = interp.latest_time().expect("t5");
    let slow_latest = interp
        .sample(slow, t5, DEFAULT_MAX_EXTRAPOLATION_SECS)
        .expect("slow falls back to latest known");
    assert!((slow_latest.position[0] - 8.0).abs() < 1e-4, "got {:?}", slow_latest.position);
}

#[test]
fn snapshot_interpolator_anchor_advances_past_half_u32_range() {
    let mut interp = SnapshotInterpolator::new(2);
    let entity = NetId(99);
    let rate = 20.0_f32;
    let step = 1_000_000_000_u32;
    let mut tick = 0_u32;
    let mut prev_time = None;
    for i in 0..6 {
        interp.push_snapshot(
            tick,
            rate,
            &[ReplicatedEntityState {
                net_id: entity,
                owner_peer: NetPeerId(1),
                transform: Some(NetTransformSample {
                    position: [i as f32, 0.0, 0.0],
                    ..Default::default()
                }),
                props: vec![],
            }],
        );
        let t = interp.latest_time().expect("latest_time");
        if let Some(pt) = prev_time {
            assert!(t > pt, "step {i}: server_time went backward ({t} <= {pt})");
            let expected_dt = f64::from(step) / f64::from(rate);
            assert!(((t - pt) - expected_dt).abs() < 1e-3, "step {i}: dt={} expected={expected_dt}", t - pt);
        }
        prev_time = Some(t);
        tick = tick.wrapping_add(step);
    }
    assert!(prev_time.unwrap() > (f64::from(u32::MAX) / f64::from(rate)));
}

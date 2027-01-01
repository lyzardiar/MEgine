//! Round-trip, transaction, play-snapshot, end-to-end 2-World networking,
//! and DLC mount registry tests for Wave 13 (v114 · `MSCEN114`).

use crate::format::{
    SCENE_BIN_MAGIC, SCENE_SCHEMA_VERSION, capture_scene_document, decode_scene_bin,
    encode_scene_bin, restore_scene_snapshot,
};
use crate::{
    DlcMountRegistry, NetworkAuthority, NetworkObject3D, NetworkPlugin3D, NetworkTransform3D,
    NetworkWorld3D, PlayWorldSnapshot, SceneName, ScenePlugin, SceneScriptHost, TransactionBatch,
    TransactionLog,
};
use crate::transaction::SceneOp;
use me_app::App;
use me_ecs::{LocalTransform, SceneRecordId, World, WorldTransform};
use me_net::{MemoryNetworkHub, NetClientConfig, NetServerConfig};
use me_platform::vfs::write_pak_file;
use me_script::{ScriptHostAdapter, ScriptNetPropValue};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!("mengine-v114-{label}-{}-{nanos}", std::process::id()))
}

fn sample_net_object(net_id: u64) -> NetworkObject3D {
    NetworkObject3D {
        enabled: true,
        net_id,
        owner_peer: 2,
        authority: NetworkAuthority::Owner,
        sync_interval_secs: 0.05,
        replicate_props: true,
    }
}

fn sample_net_transform() -> NetworkTransform3D {
    NetworkTransform3D {
        enabled: true,
        sync_position: true,
        sync_rotation: true,
        sync_scale: true,
        interpolate: true,
        interpolation_delay_secs: 0.08,
        predict_owner: true,
        reconciliation_threshold: 0.04,
        position_threshold: 0.003,
        rotation_threshold_deg: 0.25,
    }
}

#[test]
fn v114_binary_and_ron_round_trip_network_components() {
    let mut world = World::new();
    let net_obj = sample_net_object(42);
    let net_tf = sample_net_transform();
    world.spawn((
        SceneName("PlayerAvatar".into()),
        LocalTransform::from_translation(me_base::Vec3::new(1.0, 2.0, 3.0)),
        WorldTransform::IDENTITY,
        net_obj.clone(),
        net_tf.clone(),
    ));

    let doc = capture_scene_document(&mut world, "v114-roundtrip");
    assert_eq!(doc.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(doc.schema_version, 114);
    assert_eq!(doc.entities.len(), 1);
    assert_eq!(doc.entities[0].network_object_3d.as_ref(), Some(&net_obj));
    assert_eq!(doc.entities[0].network_transform_3d.as_ref(), Some(&net_tf));

    let bin = encode_scene_bin(&doc).expect("encode v114 bin");
    assert_eq!(SCENE_BIN_MAGIC, b"MSCEN114");
    assert!(bin.starts_with(b"MSCEN114"));
    let decoded_bin = decode_scene_bin(&bin).expect("decode v114 bin");
    assert_eq!(decoded_bin.entities[0].network_object_3d.as_ref(), Some(&net_obj));
    assert_eq!(decoded_bin.entities[0].network_transform_3d.as_ref(), Some(&net_tf));

    #[cfg(feature = "ron-format")]
    {
        let ron_text = ron::ser::to_string_pretty(&doc, ron::ser::PrettyConfig::default())
            .expect("serialize v114 ron");
        assert!(ron_text.contains("network_object_3d"));
        assert!(ron_text.contains("network_transform_3d"));
        let decoded_ron = crate::format::decode_scene_ron(&ron_text).expect("decode v114 ron");
        assert_eq!(decoded_ron.entities[0].network_object_3d.as_ref(), Some(&net_obj));
        assert_eq!(decoded_ron.entities[0].network_transform_3d.as_ref(), Some(&net_tf));
    }

    let mut restored = World::new();
    let map = restore_scene_snapshot(&mut restored, &decoded_bin);
    let e = map[&doc.entities[0].stable_id];
    assert_eq!(restored.get::<NetworkObject3D>(e), Some(&net_obj));
    assert_eq!(restored.get::<NetworkTransform3D>(e), Some(&net_tf));
}

#[test]
fn v114_transactions_apply_undo_redo_and_reject_invalid_values() {
    let mut world = World::new();
    let entity = world
        .spawn((
            SceneName("NetEntity".into()),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ))
        .id();
    let bits = entity.to_bits();
    let mut log = TransactionLog::default();

    // Reject negative/zero/NaN sync interval and NaN transform thresholds.
    let bad_obj = NetworkObject3D {
        sync_interval_secs: 0.0,
        ..Default::default()
    };
    let bad_obj_nan = NetworkObject3D {
        sync_interval_secs: f32::NAN,
        ..Default::default()
    };
    let bad_tf = NetworkTransform3D {
        interpolation_delay_secs: f32::NAN,
        ..Default::default()
    };
    let bad_tf_rot = NetworkTransform3D {
        rotation_threshold_deg: 200.0,
        ..Default::default()
    };
    for op in [
        SceneOp::SetNetworkObject3D { entity_bits: bits, value: Some(Box::new(bad_obj)) },
        SceneOp::SetNetworkObject3D { entity_bits: bits, value: Some(Box::new(bad_obj_nan)) },
        SceneOp::SetNetworkTransform3D { entity_bits: bits, value: Some(Box::new(bad_tf)) },
        SceneOp::SetNetworkTransform3D { entity_bits: bits, value: Some(Box::new(bad_tf_rot)) },
    ] {
        let batch = TransactionBatch { label: "invalid".into(), ops: vec![op] };
        assert!(!log.dry_run(&world, &batch).valid);
        assert!(log.apply(&mut world, batch).is_err());
    }

    let net_obj = sample_net_object(7);
    let net_tf = sample_net_transform();
    let batch = TransactionBatch {
        label: "add-net".into(),
        ops: vec![
            SceneOp::SetNetworkObject3D { entity_bits: bits, value: Some(Box::new(net_obj.clone())) },
            SceneOp::SetNetworkTransform3D { entity_bits: bits, value: Some(Box::new(net_tf.clone())) },
        ],
    };
    assert!(log.dry_run(&world, &batch).valid);
    log.apply(&mut world, batch).expect("apply net batch");
    assert_eq!(world.get::<NetworkObject3D>(entity), Some(&net_obj));
    assert_eq!(world.get::<NetworkTransform3D>(entity), Some(&net_tf));

    log.undo(&mut world).expect("undo add-net");
    assert!(world.get::<NetworkObject3D>(entity).is_none());
    assert!(world.get::<NetworkTransform3D>(entity).is_none());

    log.redo(&mut world).expect("redo add-net");
    assert_eq!(world.get::<NetworkObject3D>(entity), Some(&net_obj));
    assert_eq!(world.get::<NetworkTransform3D>(entity), Some(&net_tf));
}

#[test]
fn v114_play_snapshot_restores_components_and_disconnects_net_world() {
    let mut app = App::new();
    app.add_plugin(NetworkPlugin3D);
    let net_obj = sample_net_object(100);
    let net_tf = sample_net_transform();
    let entity = app
        .world
        .spawn((
            SceneName("Hero".into()),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            net_obj.clone(),
            net_tf.clone(),
        ))
        .id();

    let snap = PlayWorldSnapshot::capture(&mut app.world, "play-v114");

    // Simulate active multiplayer session and component mutation during Play.
    let hub = MemoryNetworkHub::new();
    let server_tp = hub.register("srv:1");
    app.world
        .get_resource_mut::<NetworkWorld3D>()
        .unwrap()
        .start_server_with_transport(server_tp, NetServerConfig::default());
    app.world
        .get_resource_mut::<NetworkWorld3D>()
        .unwrap()
        .set_prop(100, "hp".into(), me_net::ReplicatedPropValue::Int(50))
        .unwrap();
    app.world.get_mut::<NetworkObject3D>(entity).unwrap().owner_peer = 99;
    app.world.entity_mut(entity).remove::<NetworkTransform3D>();

    assert_eq!(app.world.get_resource::<NetworkWorld3D>().unwrap().status().role, "server");

    let map = snap.try_restore(&mut app.world).expect("restore snapshot");
    let net = app.world.get_resource::<NetworkWorld3D>().unwrap();
    assert_eq!(net.status().role, "offline");
    assert!(!net.status().connected);
    assert!(net.props.is_empty());

    let restored_e = *map.values().next().unwrap();
    assert_eq!(app.world.get::<NetworkObject3D>(restored_e), Some(&net_obj));
    assert_eq!(app.world.get::<NetworkTransform3D>(restored_e), Some(&net_tf));
}

#[test]
fn v114_end_to_end_two_world_replication_props_and_rpcs() {
    let hub = MemoryNetworkHub::new();
    let srv_addr = "mem:server";
    let cli_addr = "mem:client";

    let mut server_app = App::new();
    server_app.add_plugin(ScenePlugin);
    let mut client_app = App::new();
    client_app.add_plugin(ScenePlugin);

    server_app
        .world
        .get_resource_mut::<NetworkWorld3D>()
        .unwrap()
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
        .get_resource_mut::<NetworkWorld3D>()
        .unwrap()
        .connect_client_with_transport(
            hub.register(cli_addr),
            NetClientConfig {
                server_addr: srv_addr.into(),
                tick_rate_hz: 60.0,
                interpolation_delay_secs: 0.05,
                ..NetClientConfig::default()
            },
        );

    let net_obj = NetworkObject3D {
        enabled: true,
        net_id: 777,
        owner_peer: 0,
        authority: NetworkAuthority::Server,
        sync_interval_secs: 0.05,
        replicate_props: true,
    };
    let net_tf = NetworkTransform3D {
        enabled: true,
        sync_position: true,
        sync_rotation: true,
        sync_scale: false,
        interpolate: true,
        interpolation_delay_secs: 0.05,
        predict_owner: false,
        ..Default::default()
    };

    let srv_entity = server_app
        .world
        .spawn((
            SceneName("MovingCrate".into()),
            SceneRecordId(777),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            net_obj.clone(),
            net_tf.clone(),
        ))
        .id();
    let cli_entity = client_app
        .world
        .spawn((
            SceneName("MovingCrate".into()),
            SceneRecordId(777),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            net_obj,
            net_tf,
        ))
        .id();

    let host = SceneScriptHost;

    // Handshake: deliver ConnectRequest -> Server -> ConnectAccept -> Client.
    hub.step_deliver();
    server_app.tick(1.0 / 60.0);
    hub.step_deliver();
    client_app.tick(1.0 / 60.0);

    assert_eq!(host.net_get_status(&server_app.world).peer_count, 1);
    assert!(host.net_get_status(&client_app.world).connected);

    // Server sets a replicated prop and broadcasts an RPC via SceneScriptHost.
    assert_eq!(host.net_entity_id(&server_app.world, srv_entity), Some(777));
    assert_eq!(host.net_entity_id(&client_app.world, cli_entity), Some(777));
    assert!(
        host.net_set_prop(
            &mut server_app.world,
            srv_entity,
            "score",
            Some(ScriptNetPropValue::Int(42)),
        )
        .unwrap()
    );
    assert!(
        host.net_send_rpc(&mut server_app.world, srv_entity, "announce", "ready", "all")
            .unwrap()
    );

    // Move entity on server and pump enough fixed steps to emit multiple snapshots.
    for step in 1..=12 {
        server_app
            .world
            .get_mut::<LocalTransform>(srv_entity)
            .unwrap()
            .translation = [step as f32 * 0.5, 0.0, 0.0];
        server_app.tick(1.0 / 60.0);
        hub.step_deliver();
        client_app.tick(1.0 / 60.0);
    }

    let cli_pos = client_app.world.get::<LocalTransform>(cli_entity).unwrap().translation;
    assert!(cli_pos[0] > 0.5, "expected client transform to interpolate forward, got {cli_pos:?}");

    assert_eq!(
        host.net_get_prop(&client_app.world, cli_entity, "score"),
        Some(ScriptNetPropValue::Int(42))
    );

    let rpcs = host.peek_net_rpcs(&client_app.world, Some(cli_entity));
    assert_eq!(rpcs.len(), 1);
    assert_eq!(rpcs[0].net_id, 777);
    assert_eq!(rpcs[0].method, "announce");
    assert_eq!(rpcs[0].payload, "ready");
    host.clear_net_rpcs(&mut client_app.world, Some(cli_entity)).unwrap();
    assert!(host.peek_net_rpcs(&client_app.world, Some(cli_entity)).is_empty());

    // Client sends RPC back to Server and submits input.
    assert!(host.net_submit_input(&mut client_app.world, [1.0, 0.0, 0.0], 0.5, 3).unwrap());
    assert!(
        host.net_send_rpc(&mut client_app.world, cli_entity, "ping", "from-client", "server")
            .unwrap()
    );
    hub.step_deliver();
    server_app.tick(1.0 / 60.0);
    let srv_rpcs = host.peek_net_rpcs(&server_app.world, Some(srv_entity));
    assert_eq!(srv_rpcs.len(), 1);
    assert_eq!(srv_rpcs[0].method, "ping");
    assert_eq!(srv_rpcs[0].payload, "from-client");
    assert!(server_app.world.get_resource::<NetworkWorld3D>().unwrap().last_inputs.contains_key(&1));
}

#[test]
fn v114_dlc_mount_registry_verifies_overrides_rejects_traversal_and_unmounts() {
    let root = unique_temp_dir("dlc");
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::create_dir_all(root.join("dlc")).unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("assets/greeting.txt"), "base-hello").unwrap();
    std::fs::write(root.join(".git/config"), "secret-git-config").unwrap();
    std::fs::write(root.join("project.ron"), "secret-project").unwrap();

    let pak_path = root.join("dlc/exp1.mepak");
    let (hash, _len) = write_pak_file(
        &pak_path,
        &[("assets/greeting.txt".to_owned(), b"dlc-hello".to_vec())],
    )
    .expect("write mepak");
    let hash_hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    let wrong_hex = "0".repeat(64);

    let mut registry = DlcMountRegistry::default();
    registry.set_project_root(root.clone());
    assert_eq!(registry.read_text("assets/greeting.txt").as_deref(), Some("base-hello"));
    assert_eq!(registry.read_text(".git/config"), None);
    assert_eq!(registry.read_text("project.ron"), None);
    assert_eq!(registry.read_text("ProjectSettings/audio.ron"), None);

    // Reject traversal, outside-dlc/, wrong extension, reserved id, and bad BLAKE3.
    assert!(registry.mount_pak_relative("exp1", "../exp1.mepak", None, 10).is_err());
    assert!(registry.mount_pak_relative("exp1", "data/exp1.mepak", None, 10).is_err());
    assert!(registry.mount_pak_relative("exp1", "dlc/exp1.zip", None, 10).is_err());
    assert!(registry.mount_pak_relative("__project__", "dlc/exp1.mepak", None, 10).is_err());
    assert!(registry.mount_pak_relative("exp1", "dlc/exp1.mepak", Some(&wrong_hex), 10).is_err());

    // Priority 0 DLC overrides base project asset (mounted at i32::MIN).
    let info = registry
        .mount_pak_relative("exp1", "dlc/exp1.mepak", Some(&hash_hex), 0)
        .expect("mount verified dlc at priority 0");
    assert_eq!(info.id, "exp1");
    assert_eq!(info.entry_count, 1);
    assert_eq!(info.blake3_hex, hash_hex);
    assert_eq!(registry.read_text("assets/greeting.txt").as_deref(), Some("dlc-hello"));
    assert_eq!(registry.list().len(), 1);

    // Unmount cannot remove __project__, removes exp1 cleanly, restores base asset.
    assert!(!registry.unmount("__project__"));
    assert!(registry.unmount("exp1"));
    assert!(registry.list().is_empty());
    assert_eq!(registry.read_text("assets/greeting.txt").as_deref(), Some("base-hello"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn v114_net_entity_id_resolves_explicit_record_and_fallback() {
    let mut world = World::new();
    let host = SceneScriptHost;
    let plain = world.spawn(SceneName("NoNet".into())).id();
    assert_eq!(host.net_entity_id(&world, plain), None);

    let explicit = world
        .spawn((
            SceneName("Explicit".into()),
            SceneRecordId(55),
            NetworkObject3D { net_id: 999, ..Default::default() },
        ))
        .id();
    assert_eq!(host.net_entity_id(&world, explicit), Some(999));

    let from_record = world
        .spawn((
            SceneName("FromRecord".into()),
            SceneRecordId(55),
            NetworkObject3D { net_id: 0, ..Default::default() },
        ))
        .id();
    assert_eq!(host.net_entity_id(&world, from_record), Some(55));

    let from_bits = world
        .spawn((
            SceneName("FromBits".into()),
            NetworkObject3D { net_id: 0, ..Default::default() },
        ))
        .id();
    assert_eq!(host.net_entity_id(&world, from_bits), Some(from_bits.to_bits()));
}

use super::super::{Dialog, Registry, Selection};
use super::*;
use serde_json::json;

#[test]
fn game_window_respects_portrait_landscape_and_short_monitors() {
    let [w, h] = player_size(Some([750., 1334.]), Some([1600., 900.]));
    assert!(w < h && h <= 840);
    assert!(((w - 16) as f32 / (h - 89) as f32 - 750. / 1334.).abs() < 0.002);
    let [w, h] = player_size(Some([1920., 1080.]), Some([1280., 720.]));
    assert!(w > h && w < 1280 && h < 720);
    assert_eq!(
        player_size(Some([f32::NAN, 0.]), None),
        player_size(None, None)
    );
}

#[test]
fn startup_play_is_explicit_and_never_retries_a_skipped_launch() {
    let doc = Some("assets/Test.prefab");
    let mut idle = doc.map(|path| Startup {
        document: path.into(),
        play: false,
    });
    assert_eq!(take_startup_play(&mut idle, doc, doc, false), Ok(false));
    assert!(idle.is_none());
    for (selected, opened, dirty, valid) in [
        (doc, doc, false, true),
        (doc, doc, true, false),
        (doc, Some("assets/Other.scene"), false, false),
        (None, doc, false, false),
        (None, None, false, false),
    ] {
        let mut pending = doc.map(|path| Startup {
            document: path.into(),
            play: true,
        });
        let decision = take_startup_play(&mut pending, selected, opened, dirty);
        assert_eq!(decision == Ok(true), valid);
        assert_eq!(take_startup_play(&mut pending, doc, doc, false), Ok(false));
    }
}

#[test]
fn startup_button_and_ctrl_p_share_one_request_and_cancel_during_indexing() {
    use std::fs;
    use winit::keyboard::KeyCode;

    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    let path = "assets/Entry.scene";
    fs::create_dir(root.join("assets")).unwrap();
    fs::create_dir_all(root.join("extensions/mengine-link")).unwrap();
    fs::write(root.join("extensions/mengine-link/main.js"), "").unwrap();
    fs::write(root.join(path), "[]").unwrap();
    let mut state = State::with_registry(Registry::memory());
    let enable = |state: &mut State, play| {
        state
            .enable_creator_link(root.into(), root.into(), path.into(), play)
            .unwrap();
    };
    state.registry.set_enabled("cocos.creator", true).unwrap();
    state.registry.start_with(root.into(), "cocos.creator");
    assert!(state.registry.busy());
    for auto_play in [false, true] {
        enable(&mut state, auto_play);
        assert_eq!(state.link.as_ref().unwrap().play_queued(), auto_play);
        assert!(state.link_key(Some(KeyCode::KeyP), true, false, false));
        state.link_command("LinkPlay");
        let link = state.link.as_mut().unwrap();
        assert!(link.job.is_none());
        assert_eq!(
            take_startup_play(&mut link.startup, Some(path), Some(path), false),
            Ok(true)
        );
        assert_eq!(
            take_startup_play(&mut link.startup, Some(path), Some(path), false),
            Ok(false)
        );
        // A later registry job cannot acquire an implicit restart.
        state.link_command("LinkPlay");
        assert!(!state.link.as_ref().unwrap().play_queued());
        assert!(!state.link_busy());
    }
    enable(&mut state, false);
    state.pending = Some(root.into());
    state.show(Dialog::Pending, "ExternalCancel");
    assert!(state.opening_creator());
    assert!(state.link_key(Some(KeyCode::KeyP), true, false, false));
    assert!(state.link.as_ref().unwrap().play_queued());
    state.link_command("LinkCancelQueuedPlay");
    assert!(!state.link.as_ref().unwrap().play_queued());
    state.link_command("LinkQueuePlay");
    assert!(state.link.as_ref().unwrap().play_queued());
    state.cancel_dialog();
    assert!(state.link.is_none());
    assert!(!state.opening_creator());

    enable(&mut state, true);
    state.link_command("LinkCancel");
    assert!(!state.link.as_ref().unwrap().play_queued());
    state.link_command("LinkPlay");
    assert!(state.link.as_ref().unwrap().play_queued());
    state.reject_link_refresh();
    state.link_command("LinkPlay");
    assert!(state.link.as_ref().unwrap().startup.is_none());
}

#[test]
fn node_indices_accept_root_and_reject_malformed_or_deep_selections() {
    assert_eq!(node_indices(&json!([])), Some(vec![]));
    assert_eq!(node_indices(&json!([1, 4])), Some(vec![1, 4]));
    for invalid in [
        json!(null),
        json!([-1]),
        json!(["2"]),
        json!([1.2]),
        json!(vec![0; 513]),
    ] {
        assert_eq!(node_indices(&invalid), None);
    }
}

#[test]
fn saved_document_switch_and_inspect_reload_before_using_old_hierarchy() {
    use std::{
        fs,
        time::{Duration, Instant},
    };

    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    fs::create_dir(root.join("assets")).unwrap();
    fs::create_dir_all(root.join("extensions/mengine-link")).unwrap();
    fs::write(root.join("extensions/mengine-link/main.js"), "").unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"Example","creator":{"version":"3.8.5"}}"#,
    )
    .unwrap();
    let a = "assets/A.scene";
    let b = "assets/B.scene";
    let save = |path: &str, name: &str| {
        fs::write(
            root.join(path),
            json!([
                {"__type__":"cc.SceneAsset","scene":{"__id__":1}},
                {"__type__":"cc.Scene","_name":name}
            ])
            .to_string(),
        )
        .unwrap();
    };
    save(a, "First");
    save(b, "Original");

    let mut state = State::with_registry(Registry::memory());
    state.registry.set_enabled("cocos.creator", true).unwrap();
    state.registry.start_with(root.to_owned(), "cocos.creator");
    let settle = |state: &mut State| {
        let start = Instant::now();
        while state.registry.busy() {
            state.poll();
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    settle(&mut state);
    state
        .enable_creator_link(root.to_owned(), root.to_owned(), a.into(), false)
        .unwrap();
    state.link.as_mut().unwrap().start = false; // Exercise only the local snapshot.
    state.open_scene_path(a.into());

    save(b, "Revised");
    state.open_scene_path(b.into());
    assert!(state.registry.busy());
    assert!(!state.link_busy());
    settle(&mut state);
    assert_eq!(state.scene().unwrap().name, "Revised");

    // Promote an existing document to linked editing with a different entry.
    state
        .enable_creator_link(root.to_owned(), root.to_owned(), a.into(), false)
        .unwrap();
    state.link_command("LinkPlay");
    let link = state.link.as_mut().unwrap();
    assert_eq!(link.entry, a);
    assert_eq!(
        take_startup_play(&mut link.startup, Some(b), Some(b), false),
        Ok(true)
    );
    link.start = false;

    // A second save after opening must also block any RPC based on the old
    // hierarchy, even when the selected node has a reusable serialized index.
    let scene = state.scene().unwrap();
    state.selected = Some(Selection::Node(scene.node(scene.root).unwrap().id.clone()));
    save(b, "Edited");
    state.link_command("LinkInspect");
    assert!(state.registry.busy());
    assert!(!state.link_busy());
    assert!(state.selected.is_none());
    settle(&mut state);
    assert_eq!(state.scene().unwrap().name, "Edited");
    assert!(state.registry.linked_document_matches(b));
}

#[test]
fn stable_creator_locator_and_restored_selection_validate_distinct_node_identity() {
    use std::{
        fs,
        time::{Duration, Instant},
    };

    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    fs::create_dir(root.join("assets")).unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"Example","creator":{"version":"3.8.5"}}"#,
    )
    .unwrap();
    let scene = "assets/Scene.scene";
    let prefab = "assets/Panel.prefab";
    fs::write(
        root.join(scene),
        json!([
            {"__type__":"cc.SceneAsset","scene":{"__id__":1}},
            {"__type__":"cc.Scene","_name":"Scene","_children":[{"__id__":2},{"__id__":3}]},
            {"__type__":"cc.Node","_name":"Label","_id":"label-a","_parent":{"__id__":1}},
            {"__type__":"cc.Node","_name":"Label","_id":"label-b","_parent":{"__id__":1}}
        ])
        .to_string(),
    )
    .unwrap();
    fs::write(root.join(prefab), json!([
        {"__type__":"cc.Prefab","data":{"__id__":1}},
        {"__type__":"cc.Node","_name":"Panel","_children":[{"__id__":2},{"__id__":3},{"__id__":4}]},
        {"__type__":"cc.Node","_name":"Label","_parent":{"__id__":1},"_prefab":{"__id__":5}},
        {"__type__":"cc.Node","_name":"Label","_parent":{"__id__":1},"_prefab":{"__id__":6}},
        {"__type__":"cc.Node","_name":"Label","_parent":{"__id__":1},"_prefab":{"__id__":7}},
        {"__type__":"cc.PrefabInfo","root":{"__id__":1},"fileId":"unique"},
        {"__type__":"cc.PrefabInfo","root":{"__id__":1},"fileId":"duplicate"},
        {"__type__":"cc.PrefabInfo","root":{"__id__":1},"fileId":"duplicate"}
    ]).to_string()).unwrap();
    let mut state = State::with_registry(Registry::memory());
    state.registry.set_enabled("cocos.creator", true).unwrap();
    state.registry.start_with(root.to_owned(), "cocos.creator");
    let settle = |state: &mut State| {
        let start = Instant::now();
        while state.registry.busy() {
            state.poll();
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let form = |path: &str, uuid: &str, file_id: Option<&str>| {
        Form::from_inspection(&json!({
            "path":path,"fileId":file_id,"precondition":"hash",
            "node":{"uuid":uuid,"name":"Label","active":true}
        }))
        .unwrap()
    };
    settle(&mut state);
    state.open_scene_path(scene.into());
    assert!(state.reveal_node(2).is_some());
    assert_eq!(
        state.link_locator().unwrap(),
        json!({"indices":[0],"name":"Label","_id":"label-a"})
    );
    assert!(
        state
            .select_linked_node(&[0], &form(scene, "label-b", None))
            .is_none()
    );
    assert!(
        state
            .select_linked_node(&[0], &form(scene, "label-a", None))
            .is_some()
    );

    state.open_scene_path(prefab.into());
    settle(&mut state);
    assert!(state.reveal_node(2).is_some());
    assert_eq!(
        state.link_locator().unwrap(),
        json!({"indices":[0],"name":"Label","fileId":"unique"})
    );
    assert!(
        state
            .select_linked_node(&[0], &form(prefab, "live-id", Some("duplicate")))
            .is_none()
    );
    assert!(
        state
            .select_linked_node(&[0], &form(prefab, "live-id", Some("unique")))
            .is_some()
    );
    assert!(state.reveal_node(3).is_some());
    assert_eq!(
        state.link_locator().unwrap(),
        json!({"indices":[1],"name":"Label"})
    );
    assert!(
        state
            .select_linked_node(&[1], &form(prefab, "live-id", Some("duplicate")))
            .is_none()
    );
}

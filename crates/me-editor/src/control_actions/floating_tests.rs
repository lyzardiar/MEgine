use super::*;
use crate::state::ActiveModal;

#[test]
fn dock_actions_share_last_main_and_protected_tab_guards() {
    use crate::menu_engine::MenuEntry;
    let mut state = EditorState::default();
    let mut app = crate::build_editor_app(true);
    let enabled = |state: &EditorState, command: &str| {
        crate::context_menus::build_dock_tab_context_menu(state).iter()
            .any(|entry| matches!(entry, MenuEntry::Item {id, enabled: true, ..} if id == command))
    };
    state.dock.main = me_ui::DockNode::Tabs {
        tabs: vec![DockTab::new("scene_view", "Scene", false), DockTab::new("project", "Project", true)],
        active: 0,
    };
    state.context_dock_target = Some(("r".into(), 0));
    assert!(!enabled(&state, "DockCtx_Close"));
    assert!(enabled(&state, "DockCtx_Float"));
    for name in ["DockCtx_Close", "DockClose_r_0"] {
        assert!(handle_unity_command(name, &mut state, &mut app, None));
        assert_eq!(state.dock.total_main_tabs(), 2);
    }
    assert!(handle_unity_command("DockCtx_Float", &mut state, &mut app, None));
    let wid = state.dock.floating[0].window_id;
    assert!(handle_unity_command(&format!("FloatClose_{wid}"), &mut state, &mut app, None));
    assert!(state.dock.is_tab_present("scene_view"));
    assert!(!enabled(&state, "DockCtx_Float"));
    assert!(!enabled(&state, "DockCtx_Close"));
    assert!(handle_unity_command("DockCtx_Close", &mut state, &mut app, None));
    assert!(handle_unity_command("DockCtx_Float", &mut state, &mut app, None));
    assert_eq!(state.dock.total_main_tabs(), 1);
    assert_eq!(state.dock.floating.len(), 1);
    assert!(state.dock.redock_window(wid));
    state.dock.maximized = Some(DockTab::new("scene_view", "Scene", false));
    assert!(!enabled(&state, "DockCtx_Close"));
    assert!(handle_unity_command("DockCtx_Maximize", &mut state, &mut app, None));
    assert!(state.dock.maximized.is_none() && state.dock.is_tab_present("project"));
}

#[test]
fn close_floating_window_checks_mixer_in_inactive_tabs_and_nested_groups() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/dock");
    std::fs::create_dir_all(&dir).unwrap();
    for split in [false, true] {
        let project = me_project::StagingDir::new(&dir).unwrap();
        let root = project.path();
        std::fs::create_dir_all(root.join("assets")).unwrap();
        let mut state = EditorState::for_project(root.into(), root.join("assets"));
        let mut app = crate::build_editor_app(true);
        let wid = state.dock.detach_to_floating(DockTab::new("aux", "Aux", true), [50.; 2], [600.; 2]).0;
        let path = format!("f{wid}_r");
        state.dock.add_tab_to_group(&path, DockTab::new("audio_mixer", "Audio Mixer", true));
        if split {
            assert!(state.dock.dock_drop(&path, 1, &path, me_ui::DockDropZone::Bottom));
        } else {
            state.dock.activate_tab(&path, 0);
        }
        state.mixer.asset.groups[0].name.push_str(" changed");
        assert!(state.mixer.dirty());
        let close = format!("FloatClose_{wid}");
        for answer in ["MixerLeaveCancel", "MixerLeaveDiscard"] {
            assert!(handle_unity_command(&close, &mut state, &mut app, None));
            assert!(state.active_modal == ActiveModal::AudioMixerLeave);
            assert!(state.dock.is_tab_present("aux") && state.dock.is_tab_present("audio_mixer"));
            assert!(handle_unity_command(answer, &mut state, &mut app, None));
            assert!(state.active_modal == ActiveModal::None);
            let cancelled = answer == "MixerLeaveCancel";
            assert_eq!(state.mixer.dirty(), cancelled);
            assert_eq!(state.dock.is_tab_present("aux"), cancelled);
            assert_eq!(state.dock.is_tab_present("audio_mixer"), cancelled);
        }
    }
}

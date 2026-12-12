use super::*;
use crate::state::ActiveModal;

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

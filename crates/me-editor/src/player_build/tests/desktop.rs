use super::*;
use std::ffi::OsStr;

#[test]
fn desktop_platform_commands_use_the_package_entry_and_fixed_profile() {
    let parent = Path::new("Game Builds");
    for (target, name, platform) in [(BuildTarget::Linux, "Player", "linux"), (BuildTarget::MacOs, "Player.app", "macos")] {
        assert_eq!(desktop::output_name(target), name);
        let output = parent.join(name);
        let request = Request { project: "My Project".into(), parent: parent.into(), target, development: true, single_js: false,
            web_preset: WebEnginePreset::Auto, windows: Default::default(), manifest: vec![], scenes: vec![] };
        let command = request.command(Path::new("Tools/me-cli"), &request.project, Path::new("Saved Inputs"), &output);
        assert_eq!(command.get_args().collect::<Vec<_>>(),
            ["editor-build", "Saved Inputs", "My Project", "--target", platform, "--out"].map(OsStr::new)
                .into_iter().chain([output.as_os_str()]).collect::<Vec<_>>());
        let player = if target == BuildTarget::Linux { output.join(desktop::PLAYER) } else { output.clone() };
        let command = desktop::launch_command(target, &player).unwrap();
        if target == BuildTarget::Linux {
            assert_eq!(command.get_program(), player.as_os_str());
            assert_eq!(command.get_current_dir(), Some(output.as_path()));
            assert_eq!(command.get_args().len(), 0);
        } else {
            assert_eq!(command.get_program(), OsStr::new("/usr/bin/open"));
            assert_eq!(command.get_current_dir(), Some(parent));
            assert_eq!(command.get_args().collect::<Vec<_>>(), [OsStr::new("-n"), output.as_os_str()]);
        }
    }
}

#[test]
fn desktop_packages_verify_the_scene_catalog_and_launch_entry() {
    let tmp = staging();
    let row = scene("assets/scenes/Start.mscene.ron");
    let archive = "assets/scenes/Start.mscene.bin";
    let scene = me_project::BuiltSceneEntry { build_index: 0, guid: row.guid, short_name: "Start".into(), bundle_path: archive.into(), source_path: row.path.clone() };
    let scenes = ron::to_string(&vec![scene]).unwrap();
    for target in [BuildTarget::Linux, BuildTarget::MacOs] {
        let output = tmp.path().join(desktop::output_name(target));
        let mac = target == BuildTarget::MacOs;
        let resources = if mac { output.join(desktop::MAC_RESOURCES) } else { output.clone() };
        let player = output.join(if mac { desktop::MAC_PLAYER } else { desktop::PLAYER });
        let player_binary = if mac { "../MacOS/me-player" } else { desktop::PLAYER };
        fs::create_dir_all(resources.join("assets/scenes")).unwrap();
        fs::create_dir_all(player.parent().unwrap()).unwrap();
        fs::write(resources.join(me_project::PROJECT_FILE), format!(r#"(name:"Desktop Game",engine_version:"2.0.0-alpha.0",startup_scene:"{archive}")"#)).unwrap();
        fs::write(resources.join(archive), b"scene").unwrap();
        let manifest = resources.join("build-manifest.ron");
        fs::write(&manifest, format!(r#"(target:"{}",player_binary:"{player_binary}",startup_scene:"{archive}",scenes:{scenes})"#, target.cli_name())).unwrap();
        let verify = || package::verify(&output, target, true, false, std::slice::from_ref(&row), &Default::default());
        assert!(verify().is_err());
        fs::write(&player, b"executable").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&player, fs::Permissions::from_mode(0o755)).unwrap();
        }
        if mac {
            assert!(verify().is_err());
            fs::write(output.join("Contents/Info.plist"), b"<plist/>").unwrap();
        }
        assert_eq!(verify().unwrap(), if mac { output.canonicalize().unwrap() } else { player.canonicalize().unwrap() });
        fs::remove_file(resources.join(archive)).unwrap();
        assert!(verify().is_err());
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn host_desktop_card_selects_the_native_target_and_shows_launch_after_build() {
    use crate::workspace::{build_editor_ui_tree, find_rect};
    let tmp = staging();
    let root = tmp.path().canonicalize().unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_shell_app(true);
    let theme = crate::theme_ext::build_ide_theme();
    let target = BuildTarget::default();
    assert_eq!(state.build_target, target);
    state.active_modal = ActiveModal::BuildSettings;
    select_target(&mut state, BuildTarget::WebWasm);
    assert!(crate::tool_actions::handle_tool_command(target.desktop_card(), &mut state, &mut app));
    assert_eq!(state.build_target, target);
    let path = root.join(if target == BuildTarget::MacOs { "Player.app" } else { "Player/me-player" });
    finish_fixture(&mut state, target, Ok(path.clone()));
    assert_eq!(published_player(&state), Some(path.as_path()));
    let tree = build_editor_ui_tree(&theme, &mut app, &state, 800.0, 720.0);
    assert!(find_rect(&tree, target.desktop_card()).is_some());
    assert!(find_rect(&tree, "BuildDevToggle").is_none());
    assert!(find_rect(&tree, "BuildLaunchPlayer").is_some());
}

use super::*;
use me_asset::{AssetMeta, ImporterKind};
use me_script::{ScriptAssetSources, ScriptPreflightError};
use std::fs;

#[test]
fn editor_data_sources_follow_play_and_reject_ambiguous_registrations() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path();
    fs::create_dir_all(root.join("assets/Data")).unwrap();
    let first = root.join("assets/Data/first.json");
    let second = root.join("assets/Data/second.json");
    let meta = AssetMeta::for_path("assets/Data/first.json", ImporterKind::Raw);
    for file in [&first, &second] {
        fs::write(file, "{").unwrap();
        meta.write(file).unwrap();
    }
    let mut state = EditorState::for_project(root.to_owned(), root.join("assets"));
    let mut app = crate::build_editor_shell_app(true);
    state.scene_dirty = true;
    state.enter_play_mode_with(&mut app, |_, _, _| panic!("duplicate GUID must fail before Play"));
    assert!(!state.is_playing && state.scene_dirty);
    assert!(state.play_restore.edit_snapshot.is_none());
    assert!(!app.world.contains_resource::<ScriptAssetSources>());

    AssetMeta::for_path("assets/Data/second.json", ImporterKind::Raw).write(&second).unwrap();
    state.enter_play_mode_with(&mut app, |_, app, _| {
        assert!(app.world.contains_resource::<ScriptAssetSources>());
        Err(ScriptPreflightError { failures: vec![] }.into())
    });
    assert!(state.is_playing);
    assert!(!app.world.contains_resource::<ScriptAssetSources>());
    state.exit_play_mode(&mut app);
    for _ in 0..2 {
        state.enter_play_mode(&mut app);
        assert!(state.is_playing && app.world.contains_resource::<ScriptAssetSources>());
        state.exit_play_mode(&mut app);
        assert!(!state.is_playing && state.scene_dirty);
        assert!(!app.world.contains_resource::<ScriptAssetSources>());
    }
}

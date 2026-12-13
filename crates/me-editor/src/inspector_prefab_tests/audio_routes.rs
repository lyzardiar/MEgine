use super::*;
use crate::inspector_panel::prefab::{apply, focus};
use me_audio::{AudioBus, AudioListener, AudioSource};
use me_project::audio_mixer::MixerGroupId;
use me_scene::{PrefabAsset, SerializedAudioSource};

const WIDTH: f32 = 360.0;
const VOLUME: &str = "audio_source.volume";
const ROUTING: &str = "audio_source.routing";
const LISTENER: &str = "audio_listener.enabled";

fn audio_project() -> Project {
    let project = Project::stage();
    let path = project.asset(SOURCE);
    let mut prefab: PrefabAsset = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let child = prefab.entities.iter_mut().find(|row| row.stable_id == 11).unwrap();
    child.audio_source = Some(SerializedAudioSource { volume: 0.75, ..Default::default() });
    child.audio_listener = Some(Default::default());
    fs::write(&path, ron::to_string(&prefab).unwrap()).unwrap();
    // The old scene fixture predates audio tracking. Opt in for both linked children.
    let scene_path = project.asset(SCENE);
    let mut scene = me_scene::load_scene_ron(&scene_path).unwrap();
    for row in &mut scene.entities {
        if matches!(row.stable_id, 101 | 201) {
            row.prefab_audio_tracked = true;
        }
    }
    me_scene::save_scene_ron(&scene_path, &scene).unwrap();
    project
}

fn values(editor: &Inspector, id: u64) -> (f32, AudioBus, bool) {
    let entity = editor.entity(id);
    let source = editor.app.world.get::<AudioSource>(entity).unwrap();
    let listener = editor.app.world.get::<AudioListener>(entity).unwrap();
    (source.volume, source.bus, listener.enabled)
}

fn disk_values(editor: &Inspector) -> (f32, AudioBus, bool) {
    let bytes = fs::read_to_string(editor.project.asset(SOURCE)).unwrap();
    let prefab: PrefabAsset = ron::from_str(&bytes).unwrap();
    let child = prefab.entities.iter().find(|row| row.stable_id == 11).unwrap();
    let source = child.audio_source.as_ref().unwrap();
    (source.volume, source.bus, child.audio_listener.unwrap().enabled)
}

fn click(editor: &mut Inspector, id: &str) {
    if editor.state.open_menu == OpenMenu::None {
        focus(&mut editor.state, id.to_owned());
    }
    let tree = editor.tree(WIDTH);
    editor.click(&tree, id, MouseButton::Left);
}

fn locate(editor: &mut Inspector, key: &str, control: &str) -> UiTree {
    editor.select(100);
    editor.state.fold_audio = true;
    editor.state.audio.fold_listener = true;
    click(editor, "PrefabOverridesBtn");
    click(editor, &format!("PrefabOvrItem_101_{key}"));
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert_eq!(editor.state.inspected_entity(), Some(editor.entity(101)));
    let tree = editor.tree(WIDTH);
    assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some(control));
    let field = rect(&tree, control);
    let body = rect(&tree, "InspectorBody");
    assert!(field.y >= body.y - 1.0 && field.y + field.height <= body.y + body.height + 1.0);
    tree
}

fn apply_component(editor: &mut Inspector, menu: &str) {
    let before = fs::read(editor.project.asset(SOURCE)).unwrap();
    click(editor, menu);
    click(editor, "CompCtx_ApplyPrefab");
    click(editor, apply::CONFIRM);
    assert!(apply::writing(&editor.state));
    assert_eq!(fs::read(editor.project.asset(SOURCE)).unwrap(), before);
    apply::finish_write(&mut editor.state, &mut editor.app);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    editor.tree(WIDTH);
    assert_eq!(prefab_ops::keyboard_target(&editor.state).as_deref(), Some(menu));
}

#[test]
fn audit_route_audio_prefab_locate_revert_apply_to_source_and_reopen() {
    let mut editor = Inspector::open(audio_project(), SCENE);
    let meta = me_asset::AssetMeta::sidecar_path(&editor.project.asset(SOURCE));
    let original_meta = fs::read(&meta).unwrap();
    let scene = fs::read(editor.project.asset(SCENE)).unwrap();
    let initial = (0.75, AudioBus::Sfx, true);
    assert_eq!(values(&editor, 101), initial);
    editor.select(101);
    editor.state.fold_audio = false;
    editor.state.audio.fold_listener = false;
    assert!(crate::state::audio::actions::write_number(
        &mut editor.state, &mut editor.app, "AudioEdit_Volume", "0.25"
    ));
    click(&mut editor, "AudioOutputGroupPickBtn");
    click(&mut editor, &format!("AudioGroupPick_{}", MixerGroupId::MUSIC.0));
    click(&mut editor, "AudioLstEnabledToggle");
    let edited = (0.25, AudioBus::Music, false);
    assert_eq!(values(&editor, 101), edited);
    assert_eq!(values(&editor, 201), initial);
    assert_eq!(disk_values(&editor), initial);

    for (key, control, reverted) in [
        (VOLUME, "AudioEdit_Volume", (0.75, AudioBus::Music, false)),
        (ROUTING, "AudioOutputGroupPickBtn", (0.25, AudioBus::Sfx, false)),
        (LISTENER, "AudioLstEnabledToggle", (0.25, AudioBus::Music, true)),
    ] {
        let tree = locate(&mut editor, key, control);
        editor.click(&tree, control, MouseButton::Right);
        assert_eq!(editor.state.prefab_ui.target.as_deref(), Some(key));
        click(&mut editor, "FieldCtx_RevertField");
        assert_eq!(values(&editor, 101), reverted);
        assert!(!editor.node(101).overridden_fields.contains(key));
        assert_eq!(values(&editor, 201), initial);
        editor.state.undo(&mut editor.app).unwrap();
        assert_eq!(values(&editor, 101), edited);
    }
    apply_component(&mut editor, "CompMenu_AudioSrc");
    let source_only = (0.25, AudioBus::Music, true);
    assert_eq!(disk_values(&editor), source_only);
    assert_eq!(values(&editor, 201), source_only);
    assert_eq!(values(&editor, 101), edited);
    assert!(editor.node(101).overridden_fields.contains(LISTENER));
    for key in [VOLUME, ROUTING] {
        assert!(!editor.node(101).overridden_fields.contains(key));
    }
    apply_component(&mut editor, "CompMenu_AudioLst");
    assert_eq!(disk_values(&editor), edited);
    assert_eq!(fs::read(&meta).unwrap(), original_meta);
    assert_eq!(fs::read(editor.project.asset(SCENE)).unwrap(), scene);
    assert!(editor.state.try_save_current_scene(&mut editor.app));
    let reopened = Inspector::open(editor.project, SCENE);
    for id in [101, 201] {
        assert_eq!(values(&reopened, id), edited);
        assert!(reopened.node(id).overridden_fields.is_empty());
    }
}

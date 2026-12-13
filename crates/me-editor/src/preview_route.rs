use super::*;
use crate::state::{EditorState, FocusPanel};
use me_audio::{AudioClipRef, AudioEngine, AudioSource, MixerGroupId};
use me_ecs::{LocalTransform, WorldTransform};
use me_scene::SceneName;

fn command(id: &str, state: &mut EditorState, app: &mut App) {
    assert!(crate::control_actions::handle_unity_command(id, state, app, None), "{id}");
}

fn tail_peak(app: &mut App) -> f32 {
    let mut samples = [0.0f32; 2 * 1600];
    assert_eq!(app.world.get_non_send_mut::<AudioEngine>().unwrap().render_mock_into(&mut samples), 1600);
    samples[1600..].iter().fold(0.0f32, |peak, sample| peak.max(sample.abs()))
}

#[test]
fn changing_the_output_group_reroutes_a_running_source_preview_without_restarting_it() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let source = AudioSource { clip: AudioClipRef::BuiltIn("beep".into()), looping: true, ..Default::default() };
    let entity = app.world.spawn((SceneName("Audition".into()), LocalTransform::default(), WorldTransform::IDENTITY, source)).id();
    state.select_entity(Some(entity), &app);
    state.focus_panel = FocusPanel::Inspector;
    app.world.get_non_send_mut::<AudioEngine>().unwrap().set_mixer_group_muted(MixerGroupId::MUSIC, true, 0.0).unwrap();
    command("AudioSrcPreviewPlayPauseBtn", &mut state, &mut app);
    assert!(tail_peak(&mut app) > 0.001);
    let first = app.world.get_non_send::<AudioEngine>().unwrap().preview_telemetry().unwrap();
    command("AudioOutputGroupPickBtn", &mut state, &mut app);
    let choice = format!("AudioGroupPick_{}", MixerGroupId::MUSIC.0);
    command(&choice, &mut state, &mut app);
    assert_eq!(app.world.get::<AudioSource>(entity).unwrap().bus, AudioBus::Music);
    assert_eq!(tail_peak(&mut app), 0.0);
    assert_eq!(app.world.get_non_send::<AudioEngine>().unwrap().preview_slot(), Some(first.id));

    command("AudioBusPick_Ui", &mut state, &mut app);
    assert!(tail_peak(&mut app) > 0.001);
    let current = app.world.get_non_send::<AudioEngine>().unwrap().preview_telemetry().unwrap();
    assert_eq!(current.id, first.id);
    assert!(current.cursor > first.cursor);
}

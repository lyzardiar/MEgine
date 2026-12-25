use super::*;

fn paste_enabled(state: &mut EditorState, app: &App, kind: CompKind) -> bool {
    set_context(state, kind);
    state.open_menu = OpenMenu::CompContext;
    crate::context_menus::build_component_context_menu(state, app).into_iter().any(|row| {
        matches!(row, MenuEntry::Item { id, enabled: true, .. } if id == "CompCtx_Paste")
    })
}

#[test]
fn copy_replaces_the_previous_kind_for_menus_and_direct_commands() {
    use me_audio::AudioSource;
    use me_physics::RigidBody3D;
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let source = app.world.spawn((
        LocalTransform { translation: [1.0, 2.0, 3.0], ..LocalTransform::IDENTITY },
        Camera3D { far: 876.0, ..Default::default() },
        AudioSource { volume: 0.25, ..Default::default() },
        RigidBody3D::default(),
    )).id();
    let target = app.world.spawn((LocalTransform::IDENTITY, Camera3D::default(), AudioSource::default(), RigidBody3D::default())).id();
    let before = history(&app);
    let kinds = [CompKind::Camera, CompKind::Transform, CompKind::RigidBody, CompKind::AudioSource];
    for copied in [kinds[0], kinds[1], kinds[2], kinds[3], kinds[0], kinds[2], kinds[3]] {
        state.select_entity(Some(source), &app);
        command(&mut state, &mut app, copied, "CompCtx_Copy");
        state.select_entity(Some(target), &app);
        for kind in kinds {
            assert_eq!(paste_enabled(&mut state, &app, kind), kind == copied, "copied {copied:?}, target {kind:?}");
            if kind != copied { press(&mut state, &mut app, "CompCtx_Paste"); }
        }
        assert_eq!(history(&app), before);
        assert_eq!(app.world.get::<LocalTransform>(target), Some(&LocalTransform::IDENTITY));
        assert_eq!(app.world.get::<Camera3D>(target), Some(&Camera3D::default()));
        assert_eq!(app.world.get::<AudioSource>(target).unwrap().volume, AudioSource::default().volume);
    }
    command(&mut state, &mut app, CompKind::AudioSource, "CompCtx_Paste");
    assert_eq!(app.world.get::<AudioSource>(target).unwrap().volume, 0.25);
    assert_eq!(history(&app), before + 1);
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<AudioSource>(target).unwrap().volume, AudioSource::default().volume);
}

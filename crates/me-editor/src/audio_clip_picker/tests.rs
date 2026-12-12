use super::*;
use crate::controls_ctx::find_named_rect;
use me_ui::{UiStyle, WidgetKind};

fn build_tree(state: &EditorState, app: &App, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn(
        "Root",
        WidgetKind::Panel,
        UiStyle {
            width: Some(260.0),
            height: Some(height),
            ..Default::default()
        },
    );
    let anchor = tree.spawn(
        ANCHOR,
        WidgetKind::Panel,
        UiStyle {
            width: Some(250.0),
            height: Some(28.0),
            ..Default::default()
        },
    );
    tree.add_child(root, anchor);
    tree.set_root(root);
    tree.compute_layout(260.0, height);
    build(&mut tree, root, state, app, [260.0, height]);
    tree.compute_layout(260.0, height);
    tree
}

fn press(state: &mut EditorState, app: &mut App, code: KeyCode, text: Option<&str>, shift: bool) {
    assert!(super::super::input::key(
        state,
        app,
        EditorKeyInput {
            code: Some(code),
            pressed: true,
            repeat: false,
            text,
        },
        [false, shift, false]
    ));
}

#[test]
fn audio_clip_picker_large_catalog_draw_pages_and_focus_reuse_the_snapshot() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.project_root = PathBuf::from("synthetic-picker-project");
    let entity = app.world.spawn(me_audio::AudioSource::default()).id();
    state.select_entity(Some(entity), &app);
    let entries = (0u32..50_000)
        .rev()
        .map(|index| {
            let folder = if index % 1000 == 0 { "Échos" } else { "other" };
            let path = state
                .project_root
                .join(format!("assets/{folder}/Clip-{index:05}.wav"));
            let guid = AssetGuid::from_hash(&index.to_le_bytes());
            (path, guid)
        })
        .collect();
    assert!(super::super::production::install_index(
        &mut app,
        &state.project_root,
        entries,
        None
    ));
    let snapshot = catalog(&state, &app);
    open(&mut state, &mut app);
    let first = build_tree(&state, &app, 400.0);
    let (first_stamp, first_count) = {
        let first_view = state.audio.clip_picker.view.borrow();
        let first_view = first_view.as_ref().unwrap();
        assert!(Rc::ptr_eq(&snapshot, &first_view.catalog));
        assert!(first_view.matches.is_none());
        (first_view.generation, first_view.range().len())
    };
    assert_eq!(
        first
            .iter()
            .filter(|(_, node)| node.name.starts_with(ASSET)
                && matches!(node.kind, WidgetKind::Button { .. }))
            .count(),
        first_count
    );
    assert!(find_named_rect(&first, NEXT).unwrap().y < 400.0);

    build_tree(&state, &app, 400.0);
    assert_eq!(state.audio.clip_picker.generation.get(), first_stamp);
    press(&mut state, &mut app, KeyCode::PageDown, None, false);
    let next = build_tree(&state, &app, 400.0);
    assert_eq!(state.audio.page, 1);
    let next_stamp = state.audio.clip_picker.generation.get();
    assert!(find_named_rect(&next, &format!("{ASSET}{next_stamp}_{first_count}")).is_some());
    assert!(find_named_rect(&next, &format!("{ASSET}{first_stamp}_0")).is_none());

    focus_search(&mut state);
    press(&mut state, &mut app, KeyCode::KeyE, Some(" ÉCHOS "), false);
    build_tree(&state, &app, 400.0);
    assert_eq!(state.audio.page, 0);
    let (matches_ptr, filter_stamp) = {
        let view = state.audio.clip_picker.view.borrow();
        let view = view.as_ref().unwrap();
        assert_eq!(view.len(), 50);
        assert!(view.entry(0).unwrap().label.ends_with("Clip-00000.wav"));
        (view.matches.as_ref().unwrap().as_ptr(), view.generation)
    };
    build_tree(&state, &app, 400.0);
    let cached = state.audio.clip_picker.view.borrow();
    assert_eq!(
        cached.as_ref().unwrap().matches.as_ref().unwrap().as_ptr(),
        matches_ptr
    );
    assert_eq!(cached.as_ref().unwrap().generation, filter_stamp);
    drop(cached);

    press(&mut state, &mut app, KeyCode::Tab, None, true);
    assert_eq!(state.audio.keyboard.as_deref(), Some(NEXT));
    press(&mut state, &mut app, KeyCode::NumpadEnter, None, false);
    assert_eq!(state.audio.page, 1);
    build_tree(&state, &app, 400.0);
    press(&mut state, &mut app, KeyCode::Escape, None, false);
    assert_eq!(state.open_menu, OpenMenu::None);
    assert_eq!(state.audio.keyboard.as_deref(), Some(ANCHOR));
    assert!(!state.audio.search_focused);
    open(&mut state, &mut app);
    assert!(Rc::ptr_eq(&snapshot, &catalog(&state, &app)));
}

#[test]
fn audio_clip_picker_rejects_rendered_rows_after_refresh_and_target_change() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.project_root = PathBuf::from("old-tree-picker-project");
    let entity = app.world.spawn(me_audio::AudioSource::default()).id();
    let other = app.world.spawn(me_audio::AudioSource::default()).id();
    state.select_entity(Some(entity), &app);
    let entries = vec![(
        state.project_root.join("assets/Old.wav"),
        AssetGuid::from_hash(b"old"),
    )];
    assert!(super::super::production::install_index(
        &mut app,
        &state.project_root,
        entries,
        None
    ));
    open(&mut state, &mut app);
    let id = {
        let tree = build_tree(&state, &app, 600.0);
        tree.iter()
            .find(|(_, node)| {
                node.name.starts_with(ASSET) && matches!(node.kind, WidgetKind::Button { .. })
            })
            .unwrap()
            .1
            .name
            .clone()
    };
    assert!(super::super::production::install_index(
        &mut app,
        &state.project_root,
        Vec::new(),
        None
    ));
    assert!(selected(&id, &state, &app).is_none());
    state.select_entity(Some(other), &app);
    assert!(!can_choose_builtin(&state));
    assert!(selected(&id, &state, &app).is_none());
}

#[test]
fn audio_clip_picker_single_asset_publish_preserves_a_previous_snapshot() {
    let root = Path::new("catalog");
    let first = root.join("assets/A.wav");
    let second = root.join("assets/B.wav");
    let replacement = AssetGuid::from_hash(b"replacement");
    let duplicate = AssetGuid::from_hash(b"duplicate");
    let mut current = Rc::new(Catalog::new(root, vec![(second.clone(), duplicate)]));
    let previous = Rc::clone(&current);
    Catalog::publish(&mut current, root, &second, duplicate);
    assert!(Rc::ptr_eq(&current, &previous));

    Catalog::publish(&mut current, root, &first, duplicate);
    assert!(!Rc::ptr_eq(&current, &previous));
    assert_eq!(
        previous.candidates(duplicate).collect::<Vec<_>>(),
        vec![second.as_path()]
    );
    assert_eq!(current.candidates(duplicate).count(), 2);
    assert_eq!(current.entries[0].path.as_path(), first);
    assert_eq!(current.entries[1].path.as_path(), second);

    Catalog::publish(&mut current, root, &second, replacement);
    assert_eq!(
        current.candidates(duplicate).collect::<Vec<_>>(),
        vec![first.as_path()]
    );
    assert_eq!(
        current.candidates(replacement).collect::<Vec<_>>(),
        vec![second.as_path()]
    );
}

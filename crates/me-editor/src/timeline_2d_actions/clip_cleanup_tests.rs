use super::*;
use me_anim::anim2d::{Track2D, WrapMode2D};
use me_ui::{UiTree, WidgetKind};

fn malformed(tracks: bool, events: bool) -> String {
    let mut clip = AnimationClip2D::default();
    if tracks {
        let mut kind = TrackProperty2D::SpriteOpacity.empty_kind();
        assert!(kind.upsert_key(0, TrackValue2D::Opacity(0.5)));
        clip.tracks = vec![Track2D { slot: 0, kind }; 2];
    }
    if events {
        // Two identical invalid events share one diagnostic.
        clip.events = vec![marker(2, 0, "valid"), marker(61, 0, "late"), marker(61, 0, "late")];
    }
    format!("// Preserve me until cleanup is confirmed\r\n{}\r\n", ron::to_string(&clip).unwrap())
}

fn open(replay: &mut Replay, text: &str) -> (PathBuf, ClipRef) {
    let relative = "assets/Broken.anim2d.ron";
    let (path, guid) = replay.asset(relative, text, ImporterKind::Animation2DClip);
    let reference = ClipRef { guid, path: relative.into() };
    replay.state.refresh_assets();
    replay.spawn_player(AnimationDriver2D::Timeline(reference.clone()));
    replay.state.focus_panel = FocusPanel::Timeline;
    (path, reference)
}

fn button(replay: &Replay, label: &str) -> String {
    let mut tree = UiTree::new();
    crate::timeline_2d_panel::build(&mut tree, &replay.app, &replay.state, 1100.0, 600.0);
    let action = events::load_notice(&replay.state).unwrap().action();
    assert!(tree.iter().any(|(_, node)| node.name == action));
    assert!(tree.iter().any(|(_, node)| node.name == format!("{action}::lbl")
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text == label)));
    action
}

#[test]
fn animation_clip_filtered_data_requires_consent_for_toolbar_shortcut_and_leave_save() {
    for (tracks, events) in [(true, false), (false, true), (true, true)] {
        let mut replay = Replay::new();
        let original = malformed(tracks, events);
        let (path, reference) = open(&mut replay, &original);
        let meta = sidecar(&path);
        let warning = events::load_notice(&replay.state).unwrap();
        assert_eq!(warning.summary.contains("1 track(s)") && warning.summary.contains("DuplicateTrack"), tracks);
        assert_eq!(warning.summary.contains("2 event(s)") && warning.summary.contains("TickOutOfBounds"), events);
        assert!(dirty_clips(&replay.state).is_empty());
        replay.command("Btn_Tl2dSave");
        assert_eq!(fs::read(&path).unwrap(), original.as_bytes());

        replay.command("Seg_Tl2dWrapMode");
        let draft = clip(&replay.state).unwrap().clone();
        assert_eq!(draft.wrap_mode, WrapMode2D::Loop);
        assert!(key(KeyCode::KeyS, true, &mut replay.state, &mut replay.app));
        assert!(replay.state.status_message.contains("Confirm removal"));
        replay.command("Btn_Tl2dSave");
        assert!(save_clip_document(&mut replay.state, reference.guid).is_err());
        assert_eq!(dirty_clips(&replay.state), [reference.guid]);
        assert_eq!(fs::read(&path).unwrap(), original.as_bytes());
        assert_eq!(sidecar(&path), meta);
        assert_eq!(clip(&replay.state), Some(&draft));

        let confirm = button(&replay, "Delete skipped on save");
        replay.command(&confirm);
        if events {
            replay.command("Btn_Tl2dNextEvent");
            replay.command("Input_Tl2dEventFunc");
            replay.state.numeric_draft = "invalid event".into();
            assert!(save_clip_document(&mut replay.state, reference.guid).is_err());
            assert!(events::escape(&mut replay.state));
        }
        assert_eq!(fs::read(&path).unwrap(), original.as_bytes());
        let cancel = button(&replay, "Cancel deletion");
        replay.command(&cancel);
        replay.command(&confirm); // Stale after cancellation.
        replay.command("Btn_Tl2dSave");
        assert_eq!(fs::read(&path).unwrap(), original.as_bytes());
        replay.timeline_undo(false);
        assert!(dirty_clips(&replay.state).is_empty());
        replay.timeline_undo(true);
        let confirm = button(&replay, "Delete skipped on save");
        replay.command(&confirm);
        assert!(key(KeyCode::KeyS, true, &mut replay.state, &mut replay.app));
        assert_eq!(read_clip(&path), draft);
        assert_eq!(sidecar(&path), meta);
        assert!(events::load_notice(&replay.state).is_none());
        assert!(dirty_clips(&replay.state).is_empty());
        replay.assert_scene_clean();
    }
}

#[test]
fn animation_clip_conflict_and_refresh_never_move_consent_to_another_source() {
    let mut replay = Replay::new();
    let original = malformed(true, true);
    let (path, reference) = open(&mut replay, &original);
    let meta = sidecar(&path);
    let first = button(&replay, "Delete skipped on save");
    replay.command(&first);
    assert_eq!(dirty_clips(&replay.state), [reference.guid]);
    let external = format!("// another revision\n{original}");
    fs::write(&path, &external).unwrap();
    load_clip(&mut replay.state, &reference).unwrap();
    replay.command(&first);
    replay.command("Btn_Tl2dSave");
    assert!(dirty_clips(&replay.state).is_empty());
    assert_eq!(fs::read(&path).unwrap(), external.as_bytes());

    replay.command("Seg_Tl2dWrapMode");
    let draft = clip(&replay.state).unwrap().clone();
    let next = button(&replay, "Delete skipped on save");
    replay.command(&next);
    fs::write(&path, &original).unwrap();
    replay.command("Btn_Tl2dSave");
    assert_eq!(replay.state.status_message, "Animation Clip changed on disk while open");
    assert_eq!(fs::read(&path).unwrap(), original.as_bytes());
    assert!(!events::load_notice(&replay.state).unwrap().confirmed);

    // A clean external revision must not remove the draft's original warning.
    fs::write(&path, draft.to_ron().unwrap()).unwrap();
    load_clip(&mut replay.state, &reference).unwrap();
    let stale = button(&replay, "Delete skipped on save");
    replay.command(&stale);
    assert_eq!(replay.state.status_message, "Animation Clip changed on disk while open");
    fs::write(&path, &external).unwrap();
    assert!(save_clip_document(&mut replay.state, reference.guid).unwrap_err().contains("Confirm removal"));
    assert_eq!(fs::read(&path).unwrap(), external.as_bytes());
    assert_eq!(sidecar(&path), meta);
    assert_eq!(clip(&replay.state), Some(&draft));
}

#[test]
fn animation_clip_inactive_save_checks_its_own_consent_without_switching_selection() {
    let mut replay = Replay::new();
    let text = malformed(true, false);
    let (path, reference) = open(&mut replay, &text);
    let (copy, other) = replay.asset("assets/Copy.anim2d.ron", &text, ImporterKind::Animation2DClip);
    let copy_ref = ClipRef { guid: other, path: "assets/Copy.anim2d.ron".into() };
    replay.command("Seg_Tl2dWrapMode");
    let draft = clip(&replay.state).unwrap().clone();
    let confirm = button(&replay, "Delete skipped on save");
    activate(&mut replay.state, None, Some(copy_ref.clone()), false);
    replay.command(&confirm);
    assert!(!events::load_notice(&replay.state).unwrap().confirmed);
    assert!(save_clip_document(&mut replay.state, reference.guid).is_err());
    assert_eq!(fs::read(&path).unwrap(), text.as_bytes());

    activate(&mut replay.state, None, Some(reference.clone()), false);
    let confirm = button(&replay, "Delete skipped on save");
    replay.command(&confirm);
    activate(&mut replay.state, None, Some(copy_ref.clone()), true);
    save_clip_document(&mut replay.state, reference.guid).unwrap();
    assert_eq!(read_clip(&path), draft);
    assert_eq!(replay.state.anim2d.active.as_ref(), Some(&copy_ref));
    assert!(replay.state.anim2d.read_only);
    assert_eq!(fs::read(&copy).unwrap(), text.as_bytes());
    assert!(!events::load_notice(&replay.state).unwrap().confirmed);
    assert!(dirty_clips(&replay.state).is_empty());
}

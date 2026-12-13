use super::*;

const FUNCTION: &str = "Input_Tl2dEventFunc";
const TICK: &str = "Input_Tl2dEventTick";

fn project() -> (Replay, PathBuf, ClipRef) {
    let mut replay = Replay::new();
    let mut kind = TrackProperty2D::SpriteOpacity.empty_kind();
    assert!(kind.upsert_key(0, TrackValue2D::Opacity(0.4)));
    let original = AnimationClip2D {
        tracks: vec![me_anim::anim2d::Track2D { slot: 0, kind }],
        events: vec![marker(5, 0, "first"), marker(5, 0, "second"), marker(20, 0, "last")],
        ..Default::default()
    };
    let (path, _) = replay.timeline_clip(&original);
    let reference = replay.state.anim2d.active.clone().unwrap();
    replay.command("Btn_Tl2dNextEvent");
    (replay, path, reference)
}

#[test]
fn timeline_event_search_commits_valid_text_and_invalid_tick_survives_track_and_player_switch() {
    let (mut replay, path, reference) = project();
    let owner = replay.state.anim2d.owner.unwrap();
    let bytes = fs::read(&path).unwrap();
    let relative = "assets/Other.anim2d.ron";
    let (_, other) = replay.asset(relative, &bytes, ImporterKind::Animation2DClip);
    replay.command(FUNCTION);
    replay.state.numeric_draft = "onStep".into();
    crate::controls_ctx::finish_text_focus_on_press("HierarchySearchInput", &mut replay.state, &mut replay.app);
    assert_eq!(clip(&replay.state).unwrap().events[0].function, "onStep");
    assert!(!events::has_field_focus(&replay.state));
    replay.command(TICK);
    replay.state.numeric_draft = "-1".into();
    crate::controls_ctx::finish_text_focus_on_press("ProjectSearchInput", &mut replay.state, &mut replay.app);
    replay.command("Tl2dTrack_0");
    assert!(events::selected(&replay.state).is_none());
    assert!(events::save_error(&replay.state).is_some());
    replay.command("Btn_Tl2dReviewEvent");
    assert_eq!(replay.state.numeric_field.as_deref(), Some(TICK));
    assert_eq!(replay.state.numeric_draft, "-1");
    replay.state.numeric_draft = "not a tick".into();
    replay.spawn_player(AnimationDriver2D::Timeline(ClipRef { guid: other, path: relative.into() }));
    replay.command("Btn_Tl2dNextEvent");
    assert_eq!(events::field_value(&replay.state, TICK).as_deref(), Some("5"));
    assert!(events::save_error(&replay.state).is_none());
    assert!(!replay.state.anim2d.dirty());
    assert_eq!(dirty_clips(&replay.state), [reference.guid]);
    assert!(save_clip_document(&mut replay.state, reference.guid).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    replay.state.select_entity(Some(owner), &replay.app);
    replay.command("Btn_Tl2dReviewEvent");
    assert_eq!(replay.state.numeric_draft, "not a tick");
    assert!(events::escape(&mut replay.state));
    replay.command("Btn_Tl2dSave");
    assert_eq!(read_clip(&path).events[0].function, "onStep");
    assert!(dirty_clips(&replay.state).is_empty());
    replay.assert_scene_clean();
}

#[test]
fn timeline_event_drafts_follow_same_tick_reorder_move_and_delete_without_leaking() {
    let (mut replay, path, _) = project();
    replay.command(FUNCTION);
    replay.state.numeric_draft = "invalid first".into();
    replay.command("Btn_Tl2dEventSubNext");
    assert_eq!(events::field_value(&replay.state, FUNCTION).as_deref(), Some("second"));
    replay.command(FUNCTION);
    replay.state.numeric_draft = "invalid second".into();
    replay.command("Btn_Tl2dEventMoveUp");
    assert_eq!(events::field_value(&replay.state, FUNCTION).as_deref(), Some("invalid second"));
    replay.timeline_undo(false);
    assert_eq!(events::selected(&replay.state).unwrap().1.function, "second");
    assert_eq!(events::field_value(&replay.state, FUNCTION).as_deref(), Some("invalid second"));
    replay.command(TICK);
    replay.state.numeric_draft = "20".into();
    replay.command("Btn_Tl2dReviewEvent");
    assert_eq!(events::selected(&replay.state).unwrap().1.function, "first");
    assert_eq!(replay.state.numeric_draft, "invalid first");
    assert!(events::escape(&mut replay.state));
    replay.command("Btn_Tl2dEventDelete");
    replay.command("Btn_Tl2dReviewEvent");
    assert_eq!(events::selected(&replay.state).unwrap().1.function, "second");
    assert_eq!(replay.state.numeric_draft, "invalid second");
    replay.state.numeric_draft = "fixedSecond".into();
    replay.command("Btn_Tl2dSave");
    assert_eq!(read_clip(&path).events, [marker(20, 0, "last"), marker(20, 0, "fixedSecond")]);
    assert!(dirty_clips(&replay.state).is_empty());
}

#[test]
fn timeline_event_live_input_stays_on_original_event_when_disk_changes() {
    let (mut replay, path, reference) = project();
    let mut external = read_clip(&path);
    external.events.swap(0, 1);
    replay.command(FUNCTION);
    replay.state.numeric_draft = "localOnly".into();
    fs::write(&path, external.to_ron().unwrap()).unwrap();
    load_clip(&mut replay.state, &reference).unwrap();
    let events = &clip(&replay.state).unwrap().events;
    assert_eq!(events[0].function, "localOnly");
    assert_eq!(events[1].function, "second");
    assert!(save_clip_document(&mut replay.state, reference.guid).unwrap_err().contains("changed on disk"));
    assert_eq!(read_clip(&path), external);
}

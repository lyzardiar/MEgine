use super::*;
use me_audio::{AudioBus, AudioClipRef, AudioListener, AudioSource, MixerGroupRef};
use me_physics::{Collider2D, Collider3D, ColliderShape2D, ColliderShape3D, CompositeCollider2D, RigidBody2D, RigidBody3D, RigidBodyInterpolation2D};

impl Probe {
    fn copy_from(&mut self, source: Entity, menu: &str) {
        let before = self.history();
        self.state.select_entity(Some(source), &self.app);
        self.menu(menu, "CompCtx_Copy");
        self.state.select_entity(Some(self.entity), &self.app);
        assert_eq!(self.history(), before);
    }

    fn assert_paste_as_new_disabled(&mut self, reason: &str) {
        self.click("CompMenu_Transform");
        let entries = crate::context_menus::build_component_context_menu(&self.state, &self.app);
        assert!(entries.iter().any(|entry| matches!(entry, crate::menu_engine::MenuEntry::Item { id, shortcut, enabled: false, .. }
            if id == "CompCtx_PasteAsNew_Disabled" && shortcut == reason)));
        self.state.close_menus();
    }
}

#[test]
fn ordinary_component_copy_invalidates_a_versioned_paste_as_new() {
    use crate::menu_engine::MenuEntry;
    let mut p = Probe::empty(320.0);
    let source = p.object("Copy Source");
    let empty = p.object("Empty Target");
    let body = RigidBody3D { gravity_scale: 0.5, ..Default::default() };
    p.app.world.entity_mut(source).insert((Camera3D::default(), body));
    p.app.world.entity_mut(p.entity).insert(RigidBody3D::default());
    let entries = |p: &Probe| crate::context_menus::build_component_context_menu(&p.state, &p.app);

    p.copy_from(source, "CompMenu_Camera");
    p.click("CompMenu_RigidBody");
    let old = entries(&p).into_iter().find_map(|entry| match entry {
        MenuEntry::Item { id, enabled: true, .. } if id.starts_with("CompCtx_PasteAsNew_") => Some(id),
        _ => None,
    }).unwrap();
    p.copy_from(source, "CompMenu_RigidBody");
    p.click("CompMenu_RigidBody");
    let history = p.history();
    p.command(&old);
    assert_eq!(p.state.status_message, "Inspector target or clipboard changed");
    assert!(p.app.world.get::<Camera3D>(p.entity).is_none());
    assert_eq!(p.history(), history);
    assert!(entries(&p).iter().any(|entry| matches!(entry, MenuEntry::Item { id, enabled: false, .. } if id == "CompCtx_PasteAsNew_Disabled")));
    p.click("CompCtx_Paste");
    assert_eq!(p.app.world.get::<RigidBody3D>(p.entity), Some(&body));

    p.state.select_entity(Some(empty), &p.app);
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    assert_eq!(p.app.world.get::<RigidBody3D>(empty), Some(&body));
    assert!(p.app.world.get::<Camera3D>(empty).is_none());
    assert_eq!(p.history(), (history.0 + 2, 0));
}

#[test]
fn physics_3d_copy_sections_and_undo_survive_reopen() {
    let mut p = Probe::empty(320.0);
    let source = p.object("Physics Source");
    let body = RigidBody3D { linear_velocity: [1.5, -2.0, 0.25], lock_rotation: [true, false, true], ccd_enabled: true, ..Default::default() };
    let collider = Collider3D { shape: ColliderShape3D::CapsuleZ { half_height: 1.25, radius: 0.3 }, is_sensor: true, collision_mask: 0x41, ..Default::default() };
    p.app.world.entity_mut(source).insert((body, collider));
    p.app.world.entity_mut(p.entity).insert(Collider3D::default());
    let history = p.history();
    p.copy_from(source, "CompMenu_RigidBody");
    p.menu("CompMenu_Collider", "CompCtx_PasteNew");
    assert_eq!(p.app.world.get::<RigidBody3D>(p.entity), Some(&body));
    assert_eq!(p.app.world.get::<Collider3D>(p.entity), Some(&Collider3D::default()));
    p.state.undo(&mut p.app).unwrap();
    assert!(p.app.world.get::<RigidBody3D>(p.entity).is_none());
    p.state.redo(&mut p.app).unwrap();
    p.copy_from(source, "CompMenu_Collider");
    p.menu("CompMenu_Collider", "CompCtx_Paste");
    p.command("CompCtx_PasteNew");
    p.menu("CompMenu_Collider", "CompCtx_Paste");
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.menu("CompMenu_Collider", "CompCtx_Reset");
    assert_eq!(p.app.world.get::<Collider3D>(p.entity), Some(&Collider3D::default()));
    p.state.undo(&mut p.app).unwrap();
    p.save_reload("Edit Target");
    assert_eq!(p.app.world.get::<RigidBody3D>(p.entity), Some(&body));
    assert_eq!(p.app.world.get::<Collider3D>(p.entity), Some(&collider));
}

#[test]
fn physics_3d_rejects_mutations_while_locked_playing_or_paused() {
    let mut p = Probe::empty(200.0);
    let source = p.object("Body");
    p.app.world.entity_mut(source).insert(RigidBody3D { gravity_scale: 0.25, ..Default::default() });
    p.copy_from(source, "CompMenu_RigidBody");
    let history = p.history();
    for (locked, playing, paused) in [(true, false, false), (false, true, false), (false, false, true)] {
        if locked { p.state.locked_entities.insert(p.entity.to_bits()); } else { p.state.locked_entities.clear(); }
        (p.state.is_playing, p.state.is_paused) = (playing, paused);
        p.state.context_comp = Some(CompKind::RigidBody);
        p.command("CompCtx_PasteNew");
        assert!(p.app.world.get::<RigidBody3D>(p.entity).is_none());
        let before = RigidBody3D { gravity_scale: 2.0, ..Default::default() };
        p.app.world.entity_mut(p.entity).insert(before);
        for id in ["CompCtx_Paste", "CompCtx_Reset", "CompCtx_Remove"] { p.command(id); }
        assert_eq!(p.app.world.get::<RigidBody3D>(p.entity), Some(&before));
        p.app.world.entity_mut(p.entity).remove::<RigidBody3D>();
        assert_eq!(p.history(), history);
    }
}

#[test]
fn physics_2d_component_menu_copies_geometry_and_interpolation_without_sharing() {
    let mut p = Probe::empty(320.0);
    let source = p.object("Physics 2D Source");
    let body = RigidBody2D { gravity_scale: 1.5, interpolation: RigidBodyInterpolation2D::Interpolate, ..Default::default() };
    let shape = ColliderShape2D::Polygon { vertices: vec![[-0.6, -0.3], [0.4, -0.3], [0.1, 0.9]] };
    let collider = Collider2D { shape, offset: [0.25, -0.75], friction: 0.375, collision_mask: 0x8000_0001, ..Default::default() };
    p.app.world.entity_mut(source).insert((body, collider.clone()));
    p.app.world.entity_mut(p.entity).insert(RigidBody2D::default());
    let history = p.history();
    p.copy_from(source, "P2BodyMenu");
    p.menu("P2BodyMenu", "CompCtx_Paste");
    assert_eq!(p.app.world.get::<RigidBody2D>(p.entity), Some(&body));
    p.copy_from(source, "P2ColliderMenu");
    p.app.world.get_mut::<Collider2D>(source).unwrap().shape = ColliderShape2D::default();
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    p.menu("P2ColliderMenu", "CompCtx_Paste");
    assert_eq!(p.history(), (history.0 + 2, 0));
    assert_eq!(p.app.world.get::<Collider2D>(p.entity), Some(&collider));
    p.menu("P2ColliderMenu", "CompCtx_Reset");
    assert_eq!(p.app.world.get::<Collider2D>(p.entity), Some(&Collider2D::default()));
    p.state.undo(&mut p.app).unwrap();
    p.menu("P2BodyMenu", "P2RemoveBody");
    assert!(p.app.world.get::<RigidBody2D>(p.entity).is_none());
    p.state.undo(&mut p.app).unwrap();
    p.save_reload("Edit Target");
    assert_eq!(p.app.world.get::<RigidBody2D>(p.entity), Some(&body));
    assert_eq!(p.app.world.get::<Collider2D>(p.entity), Some(&collider));
}

#[test]
fn physics_2d_paste_respects_composite_conflicts_and_locked_inspector() {
    let mut p = Probe::empty(200.0);
    let source = p.object("Edge Source");
    let edge = Collider2D { shape: ColliderShape2D::Edge { vertices: vec![[-1.0, 0.0], [0.0, 0.25], [1.0, -0.2]] }, ..Default::default() };
    p.app.world.entity_mut(source).insert(edge.clone());
    p.copy_from(source, "P2ColliderMenu");
    let history = p.history();
    p.app.world.entity_mut(p.entity).insert(CompositeCollider2D::default());
    assert!(!crate::inspector_actions::multi_components::can_paste_new(&p.state, &p.app));
    p.command("CompCtx_PasteNew");
    assert!(p.app.world.get::<Collider2D>(p.entity).is_none());
    assert_eq!(p.history(), history);
    p.app.world.entity_mut(p.entity).remove::<CompositeCollider2D>();
    p.click("InspLockBtn");
    p.state.select_entity(Some(source), &p.app);
    p.state.open_menu = OpenMenu::Component;
    p.command("P2AddBody");
    assert!(p.app.world.get::<RigidBody2D>(source).is_some());
    assert!(p.app.world.get::<RigidBody2D>(p.entity).is_none());
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    assert_eq!(p.app.world.get::<Collider2D>(p.entity), Some(&edge));
    p.state.locked_entities.insert(p.entity.to_bits());
    p.state.context_comp = Some(CompKind::Collider2D);
    for id in ["CompCtx_Reset", "P2RemoveCollider"] { p.command(id); }
    assert_eq!(p.app.world.get::<Collider2D>(p.entity), Some(&edge));
    assert_eq!(p.history(), (history.0 + 2, 0));
}

#[test]
fn audio_source_clipboard_roundtrips_asset_and_mixer_without_playback_state() {
    use crate::state::audio::Owner;
    use me_scene::SerializedAudioSource;
    let mut p = Probe::empty(320.0);
    let source = p.object("Speaker");
    let group = MixerGroupRef { id: AudioBus::Music.into(), name_hint: "Music".into() };
    let clip = AudioClipRef::Asset { guid: me_base::AssetGuid::from_hash(b"audio-inspector-copy"), path: "assets/voice.ogg".into() };
    let authored = SerializedAudioSource { clip, output_group: Some(group), bus: AudioBus::Music, volume: 0.625, pitch: 1.25, priority: 58,
        looping: true, loop_region: Some([24, 960]), spatial: true, min_distance: 0.5, max_distance: 16.5, ..Default::default() };
    p.app.world.entity_mut(source).insert(AudioSource { play_requested: true, clip_id: "temporary-key".into(), ..AudioSource::from(&authored) });
    let history = p.history();
    p.copy_from(source, "CompMenu_AudioSrc");
    p.assert_paste_as_new_disabled("Copied source has a Mixer group binding");
    assert_eq!(p.history(), history);
    assert!(p.app.world.get::<AudioSource>(p.entity).is_none());
    assert_eq!(p.search("Audio Source").as_deref(), Some("AddComp_AudioSrc"));
    p.tap(KeyCode::Enter);
    let initial = p.app.world.get::<AudioSource>(p.entity).unwrap().clone();
    p.menu("CompMenu_AudioSrc", "CompCtx_Paste");
    assert_eq!(p.app.world.get::<AudioSource>(p.entity), Some(&AudioSource::from(&authored)));
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.undo();
    assert_eq!(p.app.world.get::<AudioSource>(p.entity), Some(&initial));
    p.undo();
    assert!(p.app.world.get::<AudioSource>(p.entity).is_none());
    p.redo();
    p.redo();
    assert_eq!(p.app.world.get::<AudioSource>(p.entity), Some(&AudioSource::from(&authored)));
    p.state.audio.preview_owner = Some(Owner::Source(p.entity));
    p.menu("CompMenu_AudioSrc", "CompCtx_Reset");
    assert!(p.state.audio.preview_owner.is_none());
    assert_eq!(p.app.world.get::<AudioSource>(p.entity), Some(&AudioSource::from(&SerializedAudioSource::default())));
    p.menu("CompMenu_AudioSrc", "CompCtx_Paste");
    p.menu("CompMenu_AudioSrc", "CompCtx_Remove");
    assert!(p.app.world.get::<AudioSource>(p.entity).is_none());
    p.state.undo(&mut p.app).unwrap();
    p.save_reload("Edit Target");
    assert_eq!(p.app.world.get::<AudioSource>(p.entity), Some(&AudioSource::from(&authored)));
}

#[test]
fn audio_clipboard_preserves_disabled_listener_and_replaces_old_copy() {
    let mut p = Probe::empty(200.0);
    let source = p.object("Listener");
    p.app.world.entity_mut(source).insert((AudioSource { clip_id: "chime".into(), ..Default::default() }, AudioListener { enabled: false }));
    p.state.fold_audio = true;
    p.copy_from(source, "CompMenu_AudioSrc");
    p.menu("CompMenu_Transform", "CompCtx_PasteNew");
    p.state.fold_audio = true;
    p.copy_from(source, "CompMenu_AudioLst");
    let history = p.history();
    p.menu("CompMenu_AudioSrc", "CompCtx_PasteNew");
    let enabled = |p: &Probe| p.app.world.get::<AudioListener>(p.entity).unwrap().enabled;
    assert!(!enabled(&p));
    assert_eq!(p.history(), (history.0 + 1, 0));
    p.undo();
    assert!(p.app.world.get::<AudioListener>(p.entity).is_none());
    p.redo();
    assert!(!enabled(&p));
    p.menu("CompMenu_AudioLst", "CompCtx_Reset");
    assert!(enabled(&p));
    p.click("CompMenu_AudioLst");
    p.state.locked_entities.insert(p.entity.to_bits());
    let history = p.history();
    p.command("CompCtx_Paste");
    assert!(enabled(&p));
    assert_eq!(p.history(), history);
    p.state.locked_entities.clear();
    p.state.close_menus();
    p.menu("CompMenu_AudioLst", "CompCtx_Paste");
    assert!(!enabled(&p));
    assert_eq!(p.history(), (history.0 + 1, 0));
    p.undo();
    assert!(enabled(&p));
    p.redo();
    assert!(!enabled(&p));
    let history = p.history();
    p.click("CompMenu_AudioSrc");
    p.command("CompCtx_Paste");
    assert_eq!(p.history(), history);
    p.state.close_menus();
    p.save_reload("Edit Target");
    assert!(!enabled(&p));
    assert_eq!(p.app.world.get::<AudioSource>(p.entity).unwrap().clip, AudioClipRef::BuiltIn("chime".into()));
}

#[test]
fn audio_paste_undo_recovers_legacy_builtin_and_skips_temporary_registration() {
    let mut p = Probe::empty(320.0);
    let source = p.object("Transient");
    let empty = p.object("Empty");
    p.app.world.entity_mut(source).insert(AudioSource { clip_id: "runtime-only".into(), play_requested: true, volume: 0.75, ..Default::default() });
    p.app.world.entity_mut(p.entity).insert(AudioSource { clip_id: "beep".into(), ..Default::default() });
    p.copy_from(source, "CompMenu_AudioSrc");
    let history = p.history();
    p.state.select_entity(Some(empty), &p.app);
    p.assert_paste_as_new_disabled("Copied source uses a runtime-only clip registration");
    assert_eq!(p.history(), history);
    assert!(p.app.world.get::<AudioSource>(empty).is_none());
    p.state.select_entity(Some(p.entity), &p.app);
    p.menu("CompMenu_AudioSrc", "CompCtx_Paste");
    let copied = p.app.world.get::<AudioSource>(p.entity).unwrap();
    assert_eq!(copied.clip, AudioClipRef::None);
    assert!(copied.clip_id.is_empty() && !copied.play_requested);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<AudioSource>(p.entity).unwrap().clip, AudioClipRef::BuiltIn("beep".into()));
}

#[test]
fn audio_add_and_route_use_the_inspected_entity_until_unlocked() {
    use crate::state::audio::Owner;
    use me_project::audio_mixer::MixerGroupId;
    let mut p = Probe::empty(320.0);
    let other = p.object("Other Source");
    p.click("InspLockBtn");
    p.state.select_entity(Some(other), &p.app);
    p.state.open_menu = OpenMenu::Component;
    p.command("AddComp_AudioSrc");
    assert!(p.app.world.get::<AudioSource>(other).is_some());
    assert!(p.app.world.get::<AudioSource>(p.entity).is_none());
    assert_eq!(p.search("Audio Source").as_deref(), Some("AddComp_AudioSrc"));
    p.tap(KeyCode::Enter);
    let bus = |p: &Probe, entity| p.app.world.get::<AudioSource>(entity).unwrap().bus;
    assert_eq!(bus(&p, p.entity), AudioBus::Sfx);
    let history = p.history();
    p.state.audio.preview_owner = Some(Owner::Source(p.entity));
    p.click("AudioOutputGroupPickBtn");
    assert_eq!(p.state.mixer_group_picker, Some(p.entity));
    let music = format!("AudioGroupPick_{}", MixerGroupId::MUSIC.0);
    p.click(&music);
    assert_eq!((bus(&p, p.entity), bus(&p, other)), (AudioBus::Music, AudioBus::Sfx));
    assert_eq!(p.history(), (history.0 + 1, 0));
    assert!(p.state.audio.preview_owner.is_none());
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(bus(&p, p.entity), AudioBus::Sfx);
    p.click("AudioOutputGroupPickBtn");
    p.click("InspLockBtn");
    assert_eq!(p.state.inspected_entity(), Some(other));
    assert!(p.state.mixer_group_picker.is_none());
    p.command(&music);
    assert_eq!(bus(&p, other), AudioBus::Sfx);
    assert_eq!(p.history(), (history.0, 1));
}

#[test]
fn locked_audio_targets_reject_add_fields_and_listener_edits() {
    use crate::state::audio::{actions, input};
    let mut p = Probe::empty(200.0);
    let history = p.history();
    for (locked, paused) in [(true, false), (false, true)] {
        if locked { p.state.locked_entities.insert(p.entity.to_bits()); } else { p.state.locked_entities.clear(); }
        p.state.is_paused = paused;
        p.command("AddComp_AudioSrc");
        p.command("AddComp_AudioLst");
        assert!(p.app.world.get::<AudioSource>(p.entity).is_none());
        assert!(p.app.world.get::<AudioListener>(p.entity).is_none());
    }
    p.state.is_paused = false;
    p.state.locked_entities.insert(p.entity.to_bits());
    p.app.world.entity_mut(p.entity).insert((AudioSource::default(), AudioListener::default()));
    p.command("AudioLoopToggle");
    p.command("AudioLstEnabledToggle");
    p.command("AudioLstRemoveSelfBtn");
    assert!(!actions::write_number(&mut p.state, &mut p.app, "AudioEdit_Volume", "0.25"));
    assert!(!input::focus_number("AudioEdit_MinDist", &mut p.state, &mut p.app));
    let tree = p.tree();
    assert!(tree.iter().any(|(_, node)| node.name == "AudioSourceReadOnly"));
    for id in ["AudioClipPickBtn", "AudioOutputGroupPickBtn", "AudioLoopToggle", "AudioLstEnabledToggle", "Slider_AudioVol", "AudioEdit_MinDist"] {
        assert!(!p.state.audio.focus_order.borrow().iter().any(|key| key == id), "{id}");
    }
    let r = rect(&tree, "Slider_AudioVol");
    assert!(!input::begin_drag("Slider_AudioVol", r, r.x, &mut p.state, &mut p.app));
    assert_eq!(p.app.world.get::<AudioSource>(p.entity), Some(&AudioSource::default()));
    assert!(p.app.world.get::<AudioListener>(p.entity).unwrap().enabled);
    assert_eq!(p.history(), history);
}

#[test]
fn audio_group_search_confirms_only_a_matching_row_even_before_relayout() {
    let mut p = Probe::empty(200.0);
    p.command("AddComp_AudioSrc");
    let history = p.history();
    p.click("AudioOutputGroupPickBtn");
    p.click("Inp_AudioGroupSearch");
    p.key(KeyCode::KeyX, ModifiersState::empty(), Some("xyz"));
    p.tap(KeyCode::Enter);
    assert!(p.tree().iter().any(|(_, n)| n.name == "AudioGroupNoMatches"));
    assert_eq!(p.history(), history);
    for _ in 0..3 { p.tap(KeyCode::Backspace); }
    p.key(KeyCode::KeyM, ModifiersState::empty(), Some("muSIc"));
    p.tap(KeyCode::Enter);
    assert!(p.state.mixer_group_picker.is_none());
    assert_eq!(p.app.world.get::<AudioSource>(p.entity).unwrap().bus, AudioBus::Music);
    assert_eq!(p.history(), (history.0 + 1, 0));
}

use super::*;
use me_app::Time;
use me_vfx::{ParticleRuntime2D, ParticleStats2D};

fn reopen_authored_scene(editor: &mut Editor, expected: &ParticleSystem2D) {
    for extension in ["ron", "bin"] {
        let path = editor.state.assets_root.join(format!("scenes/ParticleAuthoring.mscene.{extension}"));
        editor.state.active_scene_path = Some(path.clone());
        editor.click("Menu_File");
        editor.click("SaveSceneBtn");
        assert!(!editor.state.scene_dirty && path.is_file(), "{extension}");

        editor.state.open_scene_document(&path, &mut editor.app).unwrap();
        let (entity, saved) = editor.app.world.query::<(Entity, &ParticleSystem2D)>().single(&editor.app.world).unwrap();
        assert_eq!(saved, expected, "{extension}");
        editor.state.select_entity(Some(entity), &editor.app);
    }
}

fn choose(editor: &mut Editor, control: &str, value: &str) {
    editor.click(control);
    editor.click(&format!("CanvasPick_{control}_{value}"));
}

fn play_stats(editor: &Editor) -> ParticleStats2D {
    let entity = editor.state.inspected_entity().unwrap();
    editor.app.world.resource::<ParticleRuntime2D>().simulation().stats(entity.to_bits()).unwrap()
}

#[test]
fn native_particle_main_and_overlapping_bursts_survive_scene_reopen() {
    let (mut editor, _, _project) = flipbook_sprite();
    editor.attach_fixture(ParticleSystem2D::default());

    editor.click("Particle2DEnabled");
    assert!(!editor.settings().enabled);
    assert_eq!(editor.history(), (1, 0));
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Toggle Particle System 2D"));
    assert!(editor.settings().enabled);
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Toggle Particle System 2D"));
    assert!(!editor.settings().enabled);
    editor.click("Particle2DEnabled");
    assert!(editor.settings().enabled);

    editor.input("duration", "0.125");
    editor.click("Particle2DLoop");
    editor.click("Particle2DAwake");
    editor.input("max_particles", "3");
    editor.input("rate_per_second", "0");
    let before_invalid = editor.history();
    editor.input("max_particles", "0");
    editor.assert_issue("max_particles");
    editor.key(KeyCode::Escape);
    assert_eq!(editor.settings().max_particles, 3);
    assert_eq!(editor.history(), before_invalid);

    editor.click("Particle2DAddBurst");
    editor.input("bursts[0].count", "2");
    editor.click("Particle2DAddBurst");
    editor.input("bursts[1].count", "4");
    assert_eq!(editor.settings().bursts, [ParticleBurst { time_seconds: 0.0, count: 2 }, ParticleBurst { time_seconds: 0.0, count: 4 }]);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().bursts.iter().map(|burst| burst.count).collect::<Vec<_>>(), [2, 1]);
    editor.state.redo(&mut editor.app).unwrap();

    let configured = editor.settings().clone();
    assert_eq!((configured.enabled, configured.looping, configured.play_on_awake, configured.duration, configured.rate_per_second, configured.max_particles),
        (true, false, false, 0.125, 0.0, 3));
    reopen_authored_scene(&mut editor, &configured);

    editor.app.world.resource_mut::<Time>().fixed_dt = 0.125;
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.step_play_frame(&mut editor.app);
    assert_eq!(play_stats(&editor), ParticleStats2D::default());
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(editor.settings(), &configured);

    editor.click("Particle2DAwake");
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.step_play_frame(&mut editor.app);
    let stats = play_stats(&editor);
    assert_eq!((stats.requested, stats.spawned, stats.dropped_capacity, stats.alive), (6, 3, 3, 3));
    editor.state.step_play_frame(&mut editor.app);
    assert_eq!(play_stats(&editor).requested, 6);
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(editor.settings(), &ParticleSystem2D { play_on_awake: true, ..configured });
}

#[test]
fn native_particle_motion_and_rendering_roundtrip_preserves_inspector_values() {
    let (mut editor, _, _project) = flipbook_sprite();
    editor.attach_fixture(ParticleSystem2D::default());
    choose(&mut editor, "Particle2DSpace", "1");
    editor.input("seed", "0");
    choose(&mut editor, "Particle2DSeedMode", "1");
    assert_eq!(editor.settings().seed, ParticleSeed::RandomOnPlay);
    assert!(find_rect(&editor.tree(), "Particle2DField_seed").is_none());
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.settings().seed, ParticleSeed::Fixed(0));
    editor.click("Particle2DFoldMain");
    editor.click("Particle2DFoldEmission");

    editor.click("Particle2DFoldShape");
    for (field, input) in [("direction_degrees[0]", "45"), ("direction_degrees[1]", "90"),
        ("start_speed[1]", "3"), ("start_speed[0]", "2"), ("acceleration[0]", "2"), ("acceleration[1]", "-1")] {
        editor.input(field, input);
    }
    editor.click("Particle2DFoldShape");
    editor.click("Particle2DFoldAppearance");
    for (field, input) in [("start_size[1]", "0.75"), ("start_size[0]", "0.5"),
        ("start_color[0]", "0.25"), ("start_color[1]", "0.5"), ("start_color[2]", "0.75"), ("start_color[3]", "0")] {
        editor.input(field, input);
    }
    let before_invalid = editor.history();
    editor.input("start_color[3]", "1.01");
    editor.assert_issue("start_color[3]");
    editor.key(KeyCode::Escape);
    assert_eq!(editor.history(), before_invalid);
    editor.click("Particle2DFoldAppearance");

    editor.click("Particle2DFoldRendering");
    choose(&mut editor, "Particle2DLayer", "3");
    editor.input("order_in_layer", "-7");
    choose(&mut editor, "Particle2DSort", "1");
    choose(&mut editor, "Particle2DBlend", "1");
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Edit Particle Settings"));
    assert_eq!(editor.settings().blend_mode, ParticleBlendMode::Alpha);
    assert_eq!(editor.state.redo(&mut editor.app).as_deref(), Some("Edit Particle Settings"));

    let expected = ParticleSystem2D {
        simulation_space: ParticleSimulationSpace::World, seed: ParticleSeed::Fixed(0),
        direction_degrees: [45.0, 90.0], start_speed: [2.0, 3.0], acceleration: [2.0, -1.0],
        start_size: [0.5, 0.75], start_color: [0.25, 0.5, 0.75, 0.0],
        sorting_layer: "Foreground".into(), order_in_layer: -7, sort_mode: ParticleSortMode::YoungestFirst,
        blend_mode: ParticleBlendMode::Additive, ..Default::default()
    };
    assert_eq!(editor.settings(), &expected);
    reopen_authored_scene(&mut editor, &expected);
}

fn sprite_label(tree: &UiTree) -> &str {
    let (_, node) = tree.iter().find(|(_, node)| node.name == "Particle2DSprite::lbl").unwrap();
    let WidgetKind::Label { text, .. } = &node.kind else { panic!("Sprite picker should have a label"); };
    text
}

#[test]
fn native_particle_sprite_ping_reveals_authored_slice_and_falls_back_for_missing_slice() {
    let (mut editor, source, _project) = flipbook_sprite();
    let emitter = editor.attach_fixture(ParticleSystem2D::default());
    let mut meta = crate::canvas_preview::asset_meta(&source).unwrap();
    let index = editor.state.asset_index.iter().position(|entry| entry.path == source).unwrap();
    editor.click("Particle2DFoldMain");
    editor.click("Particle2DFoldEmission");
    editor.click("Particle2DFoldRendering");
    choose(&mut editor, SPRITE, &format!("{index}-4"));
    let original = SpriteReference { guid: Some(meta.guid), path: "assets/RuleSwatches.png".into(), slice_id: 4 };
    assert_eq!(sprite_ref(editor.settings()), original);
    assert!(sprite_label(&editor.tree()).ends_with("#4"));
    editor.click("InspLockBtn");
    assert_eq!(editor.state.locked_entity, Some(emitter));

    editor.state.project_search = "different asset".into();
    editor.state.project_type_filter = crate::state::AssetTypeFilter::Models;
    editor.state.project_keyboard_cursor = Some(crate::project_panel::rows::Cursor::Asset("stale.glb".into()));
    assert!(!editor.state.expanded_project_sprites.contains(&meta.guid));
    editor.click("Particle2DPing");
    assert_eq!(editor.state.selected_asset.as_ref(), Some(&source));
    assert_eq!(editor.state.project_sprite_slice, 4);
    assert!(editor.state.project_search.is_empty());
    assert_eq!(editor.state.project_type_filter, crate::state::AssetTypeFilter::All);
    assert_eq!(crate::project_panel::selection::count(&editor.state), 1);
    assert!(matches!(&editor.state.project_keyboard_cursor,
        Some(crate::project_panel::rows::Cursor::Slice { path, key })
        if path == &source && key.guid == meta.guid && key.slice_id == 4));
    assert!(find_rect(&editor.tree(), &format!("ProjSlice_{index}-4")).is_some());
    assert_eq!(editor.history(), (1, 0));

    editor.state.enter_play_mode(&mut editor.app);
    editor.state.toggle_pause();
    editor.app.world.get_mut::<ParticleSystem2D>(emitter).unwrap().sprite_slice_id = 2;
    assert!(sprite_label(&editor.tree()).ends_with("#4"));
    editor.click("Particle2DPing");
    assert_eq!(editor.state.project_sprite_slice, 4);
    assert_eq!(editor.settings().sprite_slice_id, 2);
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(sprite_ref(editor.settings()), original);

    meta.sprite.slices.retain(|slice| slice.id != 4);
    meta.write(&source).unwrap();
    assert_eq!(sprite_label(&editor.tree()), "Missing Sprite");
    editor.click("Particle2DPing");
    assert_eq!(editor.state.selected_asset.as_ref(), Some(&source));
    assert_eq!(editor.state.project_sprite_slice, 0);
    assert_eq!(editor.state.project_keyboard_cursor, Some(crate::project_panel::rows::Cursor::Asset(source.clone())));
    assert_eq!(sprite_ref(editor.settings()), original);
    assert_eq!(editor.history(), (1, 0));

    editor.state.refresh_assets();
    let index = editor.state.asset_index.iter().position(|entry| entry.path == source).unwrap();
    choose(&mut editor, SPRITE, &format!("{index}-2"));
    assert_eq!(sprite_ref(editor.settings()), SpriteReference { slice_id: 2, ..original.clone() });
    assert!(sprite_label(&editor.tree()).ends_with("#2"));
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Change Particle Sprite"));
    assert_eq!(sprite_ref(editor.settings()), original);
    assert_eq!(sprite_label(&editor.tree()), "Missing Sprite");
}

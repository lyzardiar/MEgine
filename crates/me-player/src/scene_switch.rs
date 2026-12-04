use me_ecs::World;
use me_ui_bridge::CanvasRuntime;

pub(crate) fn run_if_requested(args: &[std::ffi::OsString]) -> Option<me_scene::scene_switch::verify::Result> {
    let flag = args.iter().position(|arg| arg == "--verify-project-scene-list")?;
    Some((|| {
        use me_scene::scene_switch::verify::{OUTPOST, check, check_legacy, prepare, run};
        let output = args.get(flag + 1).ok_or("expected an output directory")?;
        let output = std::path::Path::new(output);
        let project = me_project::Project::open(&prepare(output)?)?;
        let scene = project.scene(None, me_project::Role::Player, true)?;
        check(scene.relative.to_string_lossy().replace('\\', "/") == OUTPOST, "Player startup did not use index 0")?;
        let mut app = crate::load_app(&project.root, Some(&scene.absolute), true)?;
        let script_entry = Some(project.manifest.script_entry.clone());
        let scripts = me_script::ScriptSessionOptions::player(&project.root, script_entry.clone()).with_adapter(me_scene::SceneScriptHost);
        me_scene::scene_switch::begin(&mut app.world, project.scene_list()?.catalog, OUTPOST, scripts, 0);
        crate::begin_player_session(&mut app, &project.root, script_entry)?;
        let result = run(&mut app, &project, output, me_app::App::tick_fixed_once, me_ui_bridge::canvas_replay::verify_scene_list_click);
        crate::end_player_session(&mut app);
        result?;
        check_legacy(output, &project, me_project::Role::Player, |legacy, path| {
            let mut app = crate::load_app(&legacy.root, Some(path), true)?;
            crate::begin_player_session(&mut app, &legacy.root, Some(legacy.manifest.script_entry.clone()))?;
            app.tick_fixed_once();
            crate::end_player_session(&mut app);
            Ok(())
        })?;
        println!("Player scene list / Single checks passed");
        Ok(())
    })())
}

pub(crate) fn frame_boundary(world: &mut World) {
    if !me_scene::scene_switch::take_switched_before_input(world) { advance(world); }
}

pub(crate) fn before_input(world: &mut World) -> bool {
    if !advance(world) { return false; }
    me_scene::scene_switch::mark_switched_before_input(world);
    true
}

pub(crate) fn advance(world: &mut World) -> bool {
    me_scene::scene_switch::apply_pending(world, |world, project, scene| {
        crate::tilemap_capture::preflight(project, scene, world)?;
        crate::presentation::prepare_shared_sprite_parts(world, project)?;
        me_render::sprite_skin::SpriteRigAssets2D::prepare_player(world, project, me_scene::scene_record_id)
            .map_err(|errors| format!("SpriteSkin2D preflight failed: {errors:?}"))
    }, |world| {
        world.resource_mut::<CanvasRuntime>().reset_interaction();
        crate::audio_session::release_scene(world);
    }, |world, project| {
        world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.begin_play(world));
        crate::audio_session::begin_world(world, project, None);
    })
}

use crate::{external_projects, run_editor};
#[cfg(any(test, feature = "qa-harness"))]
use crate::{
    game_input, headless, headless_anim2d_events, headless_animator_blend_tree_1d,
    headless_audio_mixer, headless_audio_ue, headless_camera_follow_2d, headless_canvas,
    headless_canvas_alpha_hit, headless_canvas_graphic_effects, headless_composite_collider_2d,
    headless_edge_collider_2d, headless_font_assets, headless_frame_debugger,
    headless_gpu_profiler, headless_input_actions, headless_joints_3d, headless_lighting_2d,
    headless_line_renderer_2d, headless_localization, headless_nav3d, headless_particles_2d,
    headless_particles_3d, headless_physics_3d, headless_platformer_sample,
    headless_polygon_collider_2d, headless_prefab_overrides, headless_project_save,
    headless_render_texture, headless_rigidbody_2d_interpolation, headless_script_debugger,
    headless_script_execution_priority, headless_script_hot_reload, headless_script_ui,
    headless_skinning_3d, headless_sorting_group, headless_spatial_audio, headless_spot_light,
    headless_sprite_adaptive_tiling, headless_sprite_normal_2d, headless_sprite_shape_2d,
    headless_trail_renderer_2d, headless_urp, headless_virtual_list,
};

#[cfg(not(any(test, feature = "qa-harness")))]
fn is_qa_flag(flag: &str) -> bool {
    flag.starts_with("--verify-")
        || flag.starts_with("--capture-")
        || flag.starts_with("--headless-")
        || flag.starts_with("--replay-")
        || flag.starts_with("--canvas-screen-reader-")
        || matches!(
            flag,
            "--bake-static-navmesh-3d-fixture"
                | "--compare-static-navmesh-3d"
                | "--gpu-profile-report"
        )
}

pub(super) fn run() {
    let mut args_os: Vec<_> = std::env::args_os().skip(1).collect();
    #[cfg(any(test, feature = "qa-harness"))]
    if headless::run_targeted_capture(&args_os) { return; }
    if args_os.iter().any(|arg| arg == "--import-cocos" || arg == "--import-document" || arg == "--import-to") {
        args_os = external_projects::cocos::native::import(&args_os).unwrap_or_else(|error| {
            eprintln!("Native Cocos import failed: {error}");
            std::process::exit(1);
        });
    }
    #[cfg(not(any(test, feature = "qa-harness")))]
    if let Some(flag) = args_os.iter().filter_map(|arg| arg.to_str()).find(|arg| is_qa_flag(arg)) {
        eprintln!("QA flag '{flag}' requires building me-editor with --features qa-harness.");
        std::process::exit(2);
    }
    #[cfg(any(test, feature = "qa-harness"))]
    if let Some(result) = game_input::touch::verify_if_requested(&args_os) {
        if let Err(error) = result { eprintln!("{error}"); std::process::exit(1); }
        return;
    }
    #[cfg(any(test, feature = "qa-harness"))]
    if headless::run_early_verifier(&args_os) { return; }
    if external_projects::run_if_requested(&args_os) { return; }
    if args_os.len() == 1 && args_os[0] == "--engine-info" {
        me_project::print_engine_info(me_project::Role::Editor);
        return;
    }
    #[cfg(any(test, feature = "qa-harness"))]
    if headless::run_physics_verifier(&args_os) { return; }
    #[cfg(any(test, feature = "qa-harness"))]
    let args: Vec<_> = args_os.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
    #[cfg(any(test, feature = "qa-harness"))]
    {
        if let Some(result) = headless_spot_light::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("Spot Light 3D verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if let Some(result) = headless_gpu_profiler::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("GPU Profiler verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if headless_canvas::pixel_snap::run_if_requested(&args_os) { return; }
        if let Some(result) = headless_canvas_alpha_hit::run_if_requested(&args_os) {
            if let Err(error) = result { eprintln!("Canvas Image Alpha verification failed: {error}"); std::process::exit(1); }
            return;
        }
        if headless_sorting_group::run_if_requested(&args) { return; }
        if headless_script_execution_priority::run_if_requested(&args) { return; }
        if headless_script_hot_reload::run_if_requested(&args) { return; }
        if let Some(result) = headless_canvas_graphic_effects::run_if_requested(&args) {
            if let Err(error) = result { eprintln!("Canvas graphic effects capture failed: {error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_localization::run_if_requested(&args) {
            if let Err(error) = result { eprintln!("Localization verification: {error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_font_assets::run_if_requested(&args) {
            if let Err(error) = result { eprintln!("Canvas font verification failed: {error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_render_texture::run_if_requested(&args) {
            if let Err(error) = result { eprintln!("Render Texture verification failed: {error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_frame_debugger::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("Frame Debugger verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
    }
    me_base::telemetry::init_application_log(true, me_base::telemetry::editor_log_path(), std::io::stdout);
    #[cfg(any(test, feature = "qa-harness"))]
    {
        if headless_sprite_adaptive_tiling::run_if_requested(&args) { return; }
        if let Some(result) = headless_line_renderer_2d::run_if_requested(&args_os) {
            if let Err(error) = result { eprintln!("Line Renderer 2D verification failed: {error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_trail_renderer_2d::run_if_requested(&args_os) {
            if let Err(error) = result { eprintln!("Trail Renderer 2D verification failed: {error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_rigidbody_2d_interpolation::run_if_requested(&args_os) {
            if let Err(error) = result { eprintln!("Rigidbody 2D interpolation verification failed: {error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_composite_collider_2d::run_if_requested(&args) {
            if let Err(error) = result { eprintln!("Composite Collider 2D verification failed: {error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_polygon_collider_2d::run_if_requested(&args) {
            if let Err(error) = result { eprintln!("Polygon Scene verification failed: {error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_edge_collider_2d::run_if_requested(&args_os) {
            if let Err(error) = result { eprintln!("Edge Collider 2D verification failed: {error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_joints_3d::run_if_requested(&args).or_else(|| headless_physics_3d::run_if_requested(&args)) {
            if let Err(error) = result {
                eprintln!("3D physics verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if args_os.first().is_some_and(|arg| arg == "--verify-empty-project-save") {
            if let Err(error) = headless_project_save::verify(&args_os[1..]) {
                eprintln!("Empty project save verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if let Some(result) = headless_prefab_overrides::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("Prefab overrides verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if let Some(result) = headless_lighting_2d::run_if_requested(&args)
            .or_else(|| headless_sprite_normal_2d::run_if_requested(&args))
            .or_else(|| headless_sprite_shape_2d::run_if_requested(&args)) {
            if let Err(error) = result {
                eprintln!("2D Editor verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if headless_particles_2d::run_cli(&args) { return; }
        if let Some(result) = headless_particles_3d::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("3D particle verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if headless_script_ui::run_if_requested(&args) { return; }
        if headless_script_debugger::run_if_requested(&args) { return; }
        if headless_skinning_3d::run_if_requested(&args) { return; }
        if let Some(result) = headless_camera_follow_2d::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("Camera Follow 2D verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if let Some(result) = headless_platformer_sample::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("Platformer Editor verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if let Some(result) = headless_spatial_audio::run_if_requested(&args) {
            if let Err(error) = result { eprintln!("{error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_audio_mixer::run_if_requested(&args) {
            if let Err(error) = result { eprintln!("{error}"); std::process::exit(1); }
            return;
        }
        if let Some(result) = headless_audio_ue::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("Audio verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if let Some(result) = headless_anim2d_events::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("Animation Event Editor verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if let Some(result) = headless_virtual_list::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("Canvas Virtual List Editor: {error}");
                std::process::exit(1);
            }
            return;
        }
        if args.iter().any(|arg| matches!(arg.as_str(), "--verify-static-navmesh-3d" | "--bake-static-navmesh-3d-fixture" | "--compare-static-navmesh-3d")) {
            let result = std::thread::Builder::new().name("static-navmesh-3d".into()).stack_size(16 * 1024 * 1024)
                .spawn(move || headless_nav3d::run(&args).map_err(|error| error.to_string()))
                .map_err(|error| error.to_string())
                .and_then(|worker| worker.join().map_err(|_| String::from("navigation worker panicked")))
                .and_then(|result| result);
            if let Err(error) = result { eprintln!("Static 3D navigation: {error}"); std::process::exit(1); }
            return;
        }
        if args.iter().any(|arg| arg == "--verify-reverse-tab-fixed-step") {
            if !args.iter().any(|arg| arg == "--nographics") { eprintln!("--verify-reverse-tab-fixed-step requires --nographics"); std::process::exit(1); }
            let result = std::thread::Builder::new().name("reverse-tab-replay".into()).stack_size(16 * 1024 * 1024).spawn(game_input::reverse_tab_fixed_steps_and_lifecycle_replay).expect("spawn reverse-tab replay").join();
            if result.is_err() { eprintln!("reverse-tab fixed-step lifecycle replay FAILED"); std::process::exit(1); }
            println!("reverse-tab fixed-step lifecycle replay PASS: reverse, fixed steps, freeze, focus loss, rebind and cancel");
            return;
        }
        if let Some(result) = headless_input_actions::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("Editor input actions verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if let Some(result) = headless_animator_blend_tree_1d::run_if_requested(&args) {
            if let Err(error) = result {
                eprintln!("Animator 1D Editor verification failed: {error}");
                std::process::exit(1);
            }
            return;
        }
        if headless_canvas::anim2d::run_if_requested(&args) || headless_canvas::anim2d_blend::run_if_requested(&args) || headless_canvas::run_if_requested(&args) { return; }
        if args.iter().any(|a| a == "--verify-urp-materials") {
            if let Err(error) = headless_urp::verify(&args) {
                eprintln!("{error}");
                std::process::exit(1);
            }
            return;
        }
        if headless::run_capture_or_verify_m3(&args_os) { return; }
    }
    if let Err(err) = run_editor(&args_os) {
        eprintln!("me-editor: {err}");
        std::process::exit(if err.is_activity_conflict() { 5 } else if err.code == "NoEnabledStartupScene" { 3 } else { 1 });
    }
}

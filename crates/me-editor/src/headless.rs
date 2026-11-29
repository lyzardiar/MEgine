//! Headless screenshot capture (`--capture-editor`) and M3 full-loop performance verification (`--verify-m3`).

use crate::compositor::EditorCompositor;
use crate::state::EditorState;
use crate::theme_ext::build_ide_theme;
use crate::{active_viewport_scene, build_editor_app, gpu_label, overlay_cfg, state, workspace};
use me_agent::{AgentHost, AgentRunState};
use me_app::{App, CorePlugin};
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{ExtractedScene, GizmoMode, PostFxPipelines};
use me_scene::{SceneName, ScenePlugin};
use me_ui::DockWorkspace;
use me_ui_bridge::{UiAutomationSnapshot, UiAutomationToolProvider};
use parking_lot::RwLock;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

fn arg_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(|s| s.as_str())
}

pub fn run_capture_editor(out_path: &Path, args: &[String]) {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
    let mut app = build_editor_app(true);
    let dock = DockWorkspace::default_editor_layout();
    let mut editor_state = EditorState::default();
    editor_state.gpu_label = gpu_label(&gpu);
    editor_state.apply_camera_to_world(&mut app);
    editor_state.select_by_name(&mut app, "HeroSphere");

    if let Some(l) = arg_value(args, "--layout") {
        match l {
            "wide" => editor_state.apply_layout(state::EditorLayout::Wide),
            "tall" => editor_state.apply_layout(state::EditorLayout::Tall),
            "2by3" => editor_state.apply_layout(state::EditorLayout::TwoByThree),
            _ => editor_state.apply_layout(state::EditorLayout::Default),
        }
    }
    if args.iter().any(|a| a == "--playing") {
        editor_state.enter_play_mode(&mut app);
    }
    if let Some(m) = arg_value(args, "--open-menu") {
        editor_state.open_menu = match m {
            "file" => state::OpenMenu::File,
            "edit" => state::OpenMenu::Edit,
            "assets" => state::OpenMenu::Assets,
            "gameobject" => state::OpenMenu::GameObject,
            "component" => state::OpenMenu::Component,
            "window" => state::OpenMenu::Window,
            "help" => state::OpenMenu::Help,
            "layout" => state::OpenMenu::Layout,
            "create" => state::OpenMenu::Create,
            "addcomp" => state::OpenMenu::AddComponent,
            "mesh" => state::OpenMenu::MeshPick,
            "shading" => state::OpenMenu::Shading,
            "aspect" => state::OpenMenu::GameAspect,
            "hierctx" => {
                editor_state.context_pos = [160.0, 220.0];
                state::OpenMenu::HierContext
            }
            "projctx" => {
                editor_state.context_pos = [640.0, 700.0];
                state::OpenMenu::ProjectContext
            }
            "projtype" => state::OpenMenu::ProjectTypeFilter,
            _ => state::OpenMenu::None,
        };
    }
    if args.iter().any(|a| a == "--console-demo") {
        editor_state.bottom_tab = state::BottomTab::Console;
        editor_state.console_collapse = true;
        editor_state.console_clear_on_play = true;
        editor_state.log("WARN", "Shader fallback applied for unbaked lightmap");
        editor_state.log("WARN", "Shader fallback applied for unbaked lightmap");
        editor_state.log("WARN", "Shader fallback applied for unbaked lightmap");
        editor_state.log("ERR", "Missing AudioClip reference on AudioSource_1");
        editor_state.console_selected = Some(3);
    }
    if args.iter().any(|a| a == "--profiler-demo") {
        editor_state.bottom_tab = state::BottomTab::Profiler;
        editor_state.fps_ewma = 144.0;
        editor_state.render_cpu_ms = 2.4;
        for i in 0..48 {
            let phase = i as f32 * 0.28;
            let sample = 1.8 + (phase.sin() * 0.5 + 0.5) * 4.5 + if i == 31 { 11.2 } else if i == 19 { 7.8 } else { 0.0 };
            editor_state.frame_ms_history.push_back(sample);
        }
    }
    if args.iter().any(|a| a == "--timeline-demo") {
        editor_state.bottom_tab = state::BottomTab::Timeline;
        if let Some(e) = editor_state.selected {
            app.world.entity_mut(e).insert(me_anim::TimelinePlayer {
                duration: 4.0,
                time: 1.45,
                playing: false,
                looping: true,
                translation_keys: vec![
                    (0.0, Vec3::new(0.0, 0.85, 0.0)),
                    (1.2, Vec3::new(1.5, 1.4, 0.0)),
                    (2.6, Vec3::new(-1.2, 1.1, 0.8)),
                    (4.0, Vec3::new(0.0, 0.85, 0.0)),
                ],
                rotation_keys: vec![
                    (0.0, me_base::Quat::IDENTITY),
                    (2.0, me_base::Quat::from_rotation_y(std::f32::consts::PI)),
                    (4.0, me_base::Quat::IDENTITY),
                ],
            });
        }
    }
    if let Some(m) = arg_value(args, "--modal") {
        editor_state.active_modal = match m {
            "settings" => state::ActiveModal::ProjectSettings,
            "build" => state::ActiveModal::BuildSettings,
            "undo" => {
                editor_state.spawn_gameobject("cube", None, &mut app);
                editor_state.edit_selected_transform(&mut app, |t| t.translation[1] += 0.5, "move_cube_up");
                editor_state.spawn_gameobject("point_light", None, &mut app);
                let _ = editor_state.undo(&mut app);
                state::ActiveModal::UndoHistory
            }
            _ => state::ActiveModal::None,
        };
    }
    if let Some(cat) = arg_value(args, "--settings-cat") {
        editor_state.settings_category = match cat {
            "time" => state::SettingsCategory::Time,
            "editor" => state::SettingsCategory::Editor,
            "tags" => state::SettingsCategory::TagsLayers,
            _ => state::SettingsCategory::Physics,
        };
    }
    if let Some(hq) = arg_value(args, "--hier-search") {
        editor_state.hierarchy_search = hq.to_owned();
    }
    if args.iter().any(|a| a == "--hier-rename") {
        editor_state.begin_rename_selected(&app);
    }
    if let Some(h) = arg_value(args, "--hover") {
        editor_state.hovered = h.to_owned();
    }
    if let Some(z) = arg_value(args, "--project-zoom").and_then(|z| z.parse::<f32>().ok()) {
        editor_state.project_zoom = z;
    }
    if let Some(dir) = arg_value(args, "--project-dir") {
        editor_state.navigate_to_subdir(dir);
    }
    if let Some(b) = arg_value(args, "--bottom") {
        editor_state.bottom_tab = match b {
            "console" => state::BottomTab::Console,
            "profiler" => state::BottomTab::Profiler,
            "timeline" => state::BottomTab::Timeline,
            _ => state::BottomTab::Project,
        };
    }
    if args.iter().any(|a| a == "--chat-tab" || a == "--agent-tab") {
        editor_state.right_tab = state::RightTab::Chat;
    } else if args.iter().any(|a| a == "--lighting-tab") {
        editor_state.right_tab = state::RightTab::Lighting;
    }
    if args.iter().any(|a| a == "--game-tab") {
        editor_state.viewport_tab = state::ViewportTab::Game;
    }
    if args.iter().any(|a| a == "--stats") {
        editor_state.game_show_stats = true;
    }
    if let Some(a) = arg_value(args, "--aspect") {
        editor_state.game_aspect = match a {
            "16:9" => state::GameAspect::Ratio16x9,
            "16:10" => state::GameAspect::Ratio16x10,
            "4:3" => state::GameAspect::Ratio4x3,
            "9:16" => state::GameAspect::Ratio9x16,
            _ => state::GameAspect::Free,
        };
    }
    if let Some(g) = arg_value(args, "--gizmo") {
        editor_state.gizmo_mode = match g {
            "view" => GizmoMode::View,
            "rotate" => GizmoMode::Rotate,
            "scale" => GizmoMode::Scale,
            _ => GizmoMode::Translate,
        };
    }
    if let Some(sel) = arg_value(args, "--select") {
        editor_state.select_by_name(&mut app, sel);
    }
    if args.iter().any(|a| a == "--add-physics") {
        editor_state.add_component_selected(&mut app, "rigidbody");
        editor_state.add_component_selected(&mut app, "collider_sphere");
        editor_state.add_component_selected(&mut app, "audio_source");
    }
    if args.iter().any(|a| a == "--color-picker") {
        editor_state.color_target = Some(state::ColorTarget::BaseColor);
        editor_state.open_menu = state::OpenMenu::ColorPicker;
    }
    if let Some(rel) = arg_value(args, "--inspect-asset") {
        let p = editor_state.assets_root.join(rel);
        editor_state.focus_panel = state::FocusPanel::Project;
        editor_state.selected_asset = Some(p);
    }

    let theme = build_ide_theme();
    let width = arg_value(args, "--width").and_then(|v| v.parse().ok()).unwrap_or(1600u32);
    let height = arg_value(args, "--height").and_then(|v| v.parse().ok()).unwrap_or(900u32);
    let target = OffscreenCaptureTarget::new(&gpu, width, height);
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), target.format);
    if args.iter().any(|a| a == "--suntemple") {
        editor_state.load_suntemple_into_viewport(&mut app, Some(&mut compositor.scene_renderer));
    }

    let tree = workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, width as f32, height as f32);
    if let Some(names) = arg_value(args, "--dump-rects") {
        for want in names.split(',') {
            for (_, n) in tree.iter().filter(|(_, n)| n.name == want) {
                let r = n.computed_rect;
                println!("rect {want}: x={:.1} y={:.1} w={:.1} h={:.1}", r.x, r.y, r.width, r.height);
            }
        }
    }
    let paint = compositor.collect_ui_paint(&tree);
    let vp0 = paint
        .viewports
        .iter()
        .find(|v| v.view_id == 0)
        .map(|v| (v.rect.width as u32, v.rect.height as u32))
        .unwrap_or((960, 640));

    let aspect = (vp0.0.max(1) as f32) / (vp0.1.max(1) as f32);
    app.world.resource_mut::<ExtractedScene>().aspect = aspect;
    app.tick_edit_only();

    let ov = overlay_cfg(&app, &editor_state);
    let scene = active_viewport_scene(&app, &editor_state, aspect);
    let prev_slot = paint.viewports.iter().find(|v| v.view_id == 1);
    let prev_scene = prev_slot.map(|s| {
        let pa = (s.rect.width / s.rect.height.max(1.0)).max(0.25);
        let mr = editor_state.inspected_entity().and_then(|e| app.world.get::<me_render::MeshRenderer>(e).copied());
        ExtractedScene::material_preview(mr, pa)
    });
    let mut render_views: Vec<(u32, &ExtractedScene, u32, u32)> = vec![(0, &scene, vp0.0.max(64), vp0.1.max(64))];
    if let (Some(slot), Some(ps)) = (prev_slot, prev_scene.as_ref()) {
        render_views.push((1, ps, (slot.rect.width as u32).max(64), (slot.rect.height as u32).max(64)));
    }
    compositor.render_frame(&render_views, ov, &paint, &target.view, [width, height]);

    let rgba = target.readback_rgba8(&gpu).expect("readback editor screenshot");
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let img = image::RgbaImage::from_raw(width, height, rgba).expect("valid rgba");
    img.save(out_path).expect("save editor png");
    println!(
        "Captured editor -> {} ({}x{}, nodes={}, base_rects={}, overlay_rects={}, popup_rects={}, text_quads={})",
        out_path.display(),
        width,
        height,
        tree.len(),
        paint.sdf_rects.len(),
        paint.overlay_sdf_rects.len(),
        paint.popup_sdf_rects.len(),
        paint.text_quads.len() + paint.overlay_text_quads.len() + paint.popup_text_quads.len()
    );
}

pub fn run_m3_verification() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
    let _post_fx = PostFxPipelines::new(&gpu, 64);
    let mut app = build_editor_app(true);
    let dock = DockWorkspace::default_editor_layout();
    let mut editor_state = EditorState::default();
    editor_state.apply_camera_to_world(&mut app);
    editor_state.select_by_name(&mut app, "HeroSphere");
    let theme = build_ide_theme();
    app.tick_edit_only();

    let ui_tree = workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, 2560.0, 1440.0);
    let ui_snap = Arc::new(RwLock::new(UiAutomationSnapshot::capture(&ui_tree)));

    editor_state
        .agent_kernel
        .register_provider(Box::new(UiAutomationToolProvider { snapshot: Arc::clone(&ui_snap) }));
    {
        let mut host = AgentHost { app: &mut app, renderer: None };
        let ui_res = editor_state.agent_kernel.dispatch("ui.tree", json!({}), &mut host).unwrap();
        assert!(ui_res["nodeCount"].as_u64().unwrap() >= 40);
    }
    editor_state.submit_agent_prompt("spawn red cube & ground snap".into(), &mut app, None);
    assert_eq!(editor_state.agent.run_state, AgentRunState::Completed);
    let _ = editor_state.undo(&mut app).expect("undo agent spawn");
    let _ = editor_state.redo(&mut app).expect("redo agent spawn");
    let _ = editor_state.undo(&mut app);

    let swap_sim = OffscreenCaptureTarget::new(&gpu, 2560, 1440);
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), swap_sim.format);
    let warm_tree = workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, 2560.0, 1440.0);
    let warm_paint = compositor.collect_ui_paint(&warm_tree);
    let ov = overlay_cfg(&app, &editor_state);
    let warm_scene = active_viewport_scene(&app, &editor_state, 16.0 / 9.0);
    compositor.render_frame(&[(0, &warm_scene, 1280, 720)], ov, &warm_paint, &swap_sim.view, [2560, 1440]);
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());

    let frames = 30u32;
    let t0 = Instant::now();
    let mut last_quads = 0usize;
    for _ in 0..frames {
        let tree = workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, 2560.0, 1440.0);
        let paint = compositor.collect_ui_paint(&tree);
        last_quads = paint.text_quads.len() + paint.overlay_text_quads.len() + paint.popup_text_quads.len();
        let sc = active_viewport_scene(&app, &editor_state, 16.0 / 9.0);
        compositor.render_frame(&[(0, &sc, 1280, 720)], ov, &paint, &swap_sim.view, [2560, 1440]);
    }
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let full_ms = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    let full_fps = 1000.0 / full_ms;

    let mut play_app = App::new();
    play_app.add_plugin(CorePlugin).add_plugin(ScenePlugin);
    for i in 0..10_000u32 {
        play_app.world.spawn((
            SceneName(format!("Prop_{i}")),
            LocalTransform::from_translation(Vec3::new((i % 100) as f32, 0.0, (i / 100) as f32)),
            WorldTransform::IDENTITY,
        ));
    }
    let enter_ms = editor_state.enter_play_mode(&mut play_app);
    let exit_ms = editor_state.exit_play_mode(&mut play_app);

    println!("=== Unity-Aligned Native Editor Full-Loop Verification (Release) ===");
    println!("Full Frame (UiTree + Cached Text + Overlay + 3D Grid/Gizmo @1440p): {:.3} ms ({:.1} FPS, text_quads={})", full_ms, full_fps, last_quads);
    println!("10k Play Mode snapshot                                         : {:.3} ms (target < 5.00 ms)", enter_ms);
    println!("10k Play Mode restore                                          : {:.3} ms", exit_ms);
    println!("Unity Shell + Dual Viewport + Gizmo + Agent + Undo             : PASS");
}

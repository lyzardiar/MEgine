//! Isolated Editor Game replay inputs for the 2D particle collision matrix.

use super::{Camera, Contract, Editor, Result, Tolerance, inspector_capture, require};
use crate::{controls::EditorInputController, controls_ctx::hover_name, inspector_particle_2d, keyboard::EditorKeyInput, particle_preview::{self, Playback}};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_scene::{SceneName, TransactionLog, particle_collision_evidence as evidence};
use me_vfx::{ParticleCollision2D, ParticleRuntime2D, ParticleSystem2D};
use std::{collections::BTreeMap, fs, path::Path, time::Instant};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

const PACK: &str = "assets/particles-2d-collision";
const SCENES: [&str; 4] = ["SweepAndFilter", "TieAndCorner", "BudgetAndRegression", "BudgetAndRegressionT5b"];

pub(super) fn run(output: &Path) -> Result {
    let root = std::env::current_dir()?;
    let artifacts = root.join("tmp/docs-artifacts");
    let output = std::path::absolute(output)?;
    require(output.starts_with(&artifacts) && output != artifacts && !output.components().any(|c| matches!(c, std::path::Component::ParentDir)),
        "collision report must be under tmp/docs-artifacts")?;
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    let artifacts = artifacts.canonicalize()?;
    require(output.starts_with(&artifacts) && output != artifacts, "collision report resolved outside tmp/docs-artifacts")?;
    let project = output.join("project");
    fs::create_dir(&project)?;
    crate::headless_canvas::copy_fixture(&root.join(PACK), &project.join(PACK))?;
    let old = "assets/particles-2d/scenes/Main.mscene.ron";
    fs::create_dir_all(project.join(old).parent().unwrap())?;
    for path in [old.to_owned(), format!("{old}.meta")] { fs::copy(root.join(&path), project.join(path))?; }
    let budget = project.join(PACK).join("scenes/BudgetAndRegression.mscene.ron");
    let t5 = fs::read_to_string(&budget)?;
    let t5b = t5.replace("max_queries_per_step: 4", "max_queries_per_step: 3");
    require(t5 != t5b, "T5b mutation did not change budget")?;
    fs::write(budget.with_file_name("BudgetAndRegressionT5b.mscene.ron"), t5b)?;

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let adapter = gpu.adapter.get_info();
    let contract = Contract { camera: Camera { size: [320, 180], format: "Rgba8UnormSrgb".into(), orthographic_half_height: 4.5 },
        tolerance: Tolerance { channel: 1, world_units: 1e-4 }, seed7_shape_samples: [0.0; 2], frames: BTreeMap::new() };
    let mut editor = Editor::new(project.clone(), output.clone(), contract, gpu)?;
    for run in 1..=2 {
        for (name, frames) in SCENES.into_iter().map(|name| (name, &[0, 1, 2, 3, 4, 5][..]))
            .chain([("LegacyMain", &[0, 1, 2, 3, 4, 5, 6, 10][..])]) {
            let path = if name == "LegacyMain" { project.join(old) } else { project.join(PACK).join("scenes").join(format!("{name}.mscene.ron")) };
            editor.state.open_scene_document(&path, &mut editor.app)?;
            editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
            if run == 1 && name == "SweepAndFilter" { verify_preview_restore(&mut editor)?; }
            editor.state.enter_play_mode(&mut editor.app);
            evidence::enable(&mut editor.app.world);
            let mut report = Vec::new();
            for frame in 0..=*frames.last().unwrap() {
                if frame != 0 { editor.state.step_play_frame(&mut editor.app); }
                require(editor.app.world.resource::<me_app::Time>().frame_count == frame, "Editor did not advance exactly one step")?;
                report.push(evidence::sample(&editor.app.world, frame).ok_or("Editor has no particle runtime")?);
                if frames.contains(&frame) {
                    let (image, _) = editor.game()?;
                    image.save(output.join(format!("{name}-r{run}-f{frame}.png")))?;
                }
            }
            editor.state.exit_play_mode(&mut editor.app);
            require(!editor.app.world.contains_resource::<ParticleRuntime2D>(), "Stop left a particle runtime")?;
            fs::write(output.join(format!("{name}-r{run}.json")), serde_json::to_vec_pretty(&serde_json::json!({ "frames": report }))?)?;
        }
    }
    editor.state.open_scene_document(&project.join(PACK).join("scenes/SweepAndFilter.mscene.ron"), &mut editor.app)?;
    capture_radius_scale(&mut editor)?;
    fs::write(output.join("adapter.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "name": adapter.name, "backend": format!("{:?}", adapter.backend), "size": [320, 180],
    }))?)?;
    Ok(())
}

fn capture_radius_scale(editor: &mut Editor) -> Result {
    use inspector_capture::{Capture, SIZE, bounds, field, layout, node, scroll_to_group, visible};
    const GROUP: &str = "Particle2DFoldCollision";
    const FIELD: &str = "Particle2DField_collision.radius_scale";
    const SLIDER: &str = "Particle2DSlider_collision.radius_scale";
    const DRAFT: &str = "1.25";
    const PNG: &str = "inspector-radius-scale-focused.png";

    let emitter = editor.select("T1_Emitter")?;
    let author = |app: &me_app::App| app.world.get::<ParticleSystem2D>(emitter).map(|v| v.collision).ok_or("T1 has no ParticleSystem2D");
    let committed = author(&editor.app)?;
    let history = editor.history();
    let dirty = editor.state.scene_dirty;
    require(committed.enabled && committed.radius_scale == 0.5 && !dirty, "unexpected T1 Collision baseline")?;

    let capture = Capture::new(&editor.gpu, &mut editor.state);
    require(inspector_particle_2d::handle(GROUP, &mut editor.state, &mut editor.app), "Collision group did not open")?;
    let (tree, body) = scroll_to_group(&mut editor.app, &mut editor.state, GROUP)?;
    let rect = |id: &str| -> Result<me_ui::UiRect> {
        let node = node(&tree, id)?;
        visible(&tree, node, body)?;
        Ok(node.computed_rect)
    };
    let label = rect(&format!("{FIELD}::label"))?;
    let slider = rect(SLIDER)?;
    let input = rect(FIELD)?;
    require(input.width >= 168.0 && slider.width == input.width && slider.x == input.x
        && label.y + label.height <= slider.y && slider.y + slider.height <= input.y, "Radius Scale rows overlap or have insufficient width")?;
    for (id, rect) in [(SLIDER, slider), (FIELD, input)] {
        require(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5) == id, format!("{id} center hit is obstructed"))?;
    }
    let mut controls = EditorInputController::default();
    let key = |controls: &mut EditorInputController, editor: &mut Editor, code, text| {
        controls.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text }, &mut editor.state, &mut editor.app, None);
    };
    let type_draft = |controls: &mut EditorInputController, editor: &mut Editor, tree: &me_ui::UiTree| {
        let [x, y] = [input.x + input.width * 0.5, input.y + input.height * 0.5];
        controls.handle_cursor_moved(x, y, Some(tree), &mut editor.state, &mut editor.app);
        for event in [ElementState::Pressed, ElementState::Released] {
            controls.handle_mouse_button(MouseButton::Left, event, tree, &mut editor.state, &mut editor.app, None);
        }
        for (code, text) in [(KeyCode::Digit1, "1"), (KeyCode::Period, "."), (KeyCode::Digit2, "2"), (KeyCode::Digit5, "5")] {
            key(controls, editor, code, Some(text));
        }
    };
    type_draft(&mut controls, editor, &tree);
    require(author(&editor.app)? == committed && editor.history() == history && editor.state.scene_dirty == dirty,
        "Radius Scale draft changed authoring before Enter")?;

    let (tree, body) = layout(&mut editor.app, &editor.state)?;
    let paint = editor.compositor.collect_ui_paint(&tree);
    let committed_value = committed.radius_scale.to_string();
    let focused = field(&tree, body, &paint, FIELD, &committed_value, Some(DRAFT))?;
    require(focused.editable, "Radius Scale draft is not editable")?;
    capture.save(&mut editor.compositor, &editor.gpu, &editor.app, &editor.state, &paint, &editor.output.join(PNG))?;

    key(&mut controls, editor, KeyCode::Escape, None);
    require(author(&editor.app)? == committed && editor.history() == history && editor.state.scene_dirty == dirty,
        "Esc changed Collision authoring")?;
    let (tree, body) = layout(&mut editor.app, &editor.state)?;
    field(&tree, body, &editor.compositor.collect_ui_paint(&tree), FIELD, &committed_value, None)?;
    type_draft(&mut controls, editor, &tree);
    key(&mut controls, editor, KeyCode::Enter, None);
    require(author(&editor.app)? == ParticleCollision2D { radius_scale: 1.25, ..committed }
        && editor.history() == (history.0 + 1, 0) && editor.state.scene_dirty, "Enter did not commit Radius Scale once")?;
    let (tree, body) = layout(&mut editor.app, &editor.state)?;
    field(&tree, body, &editor.compositor.collect_ui_paint(&tree), FIELD, DRAFT, None)?;
    fs::write(editor.output.join("inspector-radius-scale-focused.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "png": PNG, "size": SIZE, "inspector_clip": bounds(body), "emitter": "T1_Emitter", "field": focused,
        "label_rect": bounds(label), "slider_rect": bounds(slider), "center_hits": [SLIDER, FIELD],
        "escape_restored": committed.radius_scale, "enter_committed": 1.25, "enter_undo_entries": 1,
    }))?)?;
    Ok(())
}

fn verify_preview_restore(editor: &mut Editor) -> Result {
    let emitter = editor.select("T1_Emitter")?;
    editor.state.scene_is_2d = true;
    editor.state.dock.maximized = Some(me_ui::DockTab::new("scene_view", "Scene", false));
    let now = Instant::now();
    particle_preview::sync(&mut editor.state, &mut editor.app, now);
    editor.preview_control("ParticlePreviewStep")?;
    editor.preview_control("ParticlePreviewStep")?;
    let preview = &editor.state.particle_preview;
    let before = (preview.frame(), preview.seed(), preview.stats(), editor.state.scene_dirty);
    require(before.0 == 2 && before.2.collision.step_queries_used == 2 && before.2.collision.step_collided_hits == 1, "T1 preview F2 did not collide")?;
    require(particle_preview::scene_quads(&editor.state, &editor.app, 2).is_none(), "preview exposed a Game draw batch")?;
    let draw_count = |state: &crate::state::EditorState| {
        let mut tree = me_ui::UiTree::new();
        let viewport = tree.spawn("scene_view", me_ui::WidgetKind::Panel, me_ui::UiStyle::default());
        particle_preview::collision_overlay::draw(&mut tree, viewport, state, [320.0, 180.0]);
        tree.get(viewport).unwrap().children.len()
    };
    require(draw_count(&editor.state) > 0, "Scene lost collision geometry")?;
    let edit_game = editor.game()?.0;
    editor.preview_control("ParticlePreviewContacts")?;
    require(draw_count(&editor.state) == 0 && editor.game()?.0 == edit_game, "Contacts changed Game or remained visible in Scene")?;

    let history = editor.app.world.resource::<TransactionLog>().undo_len();
    let config = editor.app.world.get::<ParticleSystem2D>(emitter).unwrap().clone();
    let obstacle = editor.entity("ThinWall")?;
    let pose = *editor.app.world.get::<me_ecs::LocalTransform>(obstacle).unwrap();
    editor.state.enter_play_mode(&mut editor.app);
    require(editor.state.particle_preview.playback() == Playback::Suspended && draw_count(&editor.state) == 0,
        "Play did not suspend collision preview")?;
    editor.state.step_play_frame(&mut editor.app);
    editor.app.world.get_mut::<me_ecs::LocalTransform>(obstacle).unwrap().translation[0] += 4.0;
    editor.state.exit_play_mode(&mut editor.app);
    particle_preview::sync(&mut editor.state, &mut editor.app, now);
    let preview = &editor.state.particle_preview;
    let after = (preview.frame(), preview.seed(), preview.stats(), editor.state.scene_dirty);
    // Contacts contain ECS handles. Compare stable identity and all numeric fields after remapping.
    let mut expected = before.2;
    if let Some(hit) = expected.collision.last_hit.as_mut() { hit.hit_entity = editor.entity("ThinWall")?; }
    require(after == (before.0, before.1, expected, before.3) && draw_count(&editor.state) == 0, "Stop did not restore collision preview statistics and Contacts")?;
    editor.preview_control("ParticlePreviewContacts")?;
    require(draw_count(&editor.state) > 0, "restored Contacts no longer draws the saved F2")?;
    require(editor.app.world.resource::<TransactionLog>().undo_len() == history, "preview changed Undo history")?;
    let selected = editor.state.selected.ok_or("Stop lost emitter selection")?;
    require(editor.app.world.get::<SceneName>(selected).is_some_and(|name| name.0 == "T1_Emitter")
        && editor.app.world.get::<ParticleSystem2D>(selected) == Some(&config), "Stop did not restore authored emitter")?;
    let obstacle = editor.entity("ThinWall")?;
    require(editor.app.world.get::<me_ecs::LocalTransform>(obstacle) == Some(&pose), "Stop did not restore obstacle transform")?;
    editor.state.dock.maximized = None;
    Ok(())
}

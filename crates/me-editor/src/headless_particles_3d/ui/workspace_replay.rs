//! P3D-04 S2/S3 evidence rendered through the Editor workspace compositor.

use super::{Driver, Editor, FRAME, PLAY, RESTART, ROOT, Result, STEP, STOP, TRACK, bounds, hit, rect, require};
use crate::particle_preview::{self, Playback};
use crate::state::{EditorLayout, FocusPanel, FocusedInput};
use crate::theme_ext::pk;
use me_gpu::OffscreenCaptureTarget;
use me_ui::{DockNode, UiTree};
use me_vfx::ParticleSystem3D;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use winit::keyboard::KeyCode;

const SIZE: [u32; 2] = [1120, 1000];
const WIDTH: f32 = 200.0;
const TEXTURE: &str = "Particle3DTexture";
const MAX_ALIVE: &str = "Particle3DField_max_particles";
const RENDERER: &str = "Particle3DFoldRenderer";
const LOCATE_TEXTURE: &str = "ParticlePreviewLocateTexture";
const LOCATE_BUDGET: &str = "ParticlePreviewLocateBudget";
const MISSING_SPRITE: &str = "assets/textures/MissingQuadrants.png";

pub(in crate::headless_particles_3d) fn replay_workspace(editor: &mut Editor) -> BTreeMap<&'static str, Value> {
    let cases = [("playback", playback as fn(&mut Driver<'_>, &mut Vec<Value>) -> Result), ("texture", texture), ("budget", budget)];
    cases.into_iter().map(|(name, run)| {
        let mut rows = Vec::new();
        let result = (|| {
            let mut driver = Driver::new(editor);
            configure_workspace(&mut driver)?;
            driver.open_main()?;
            run(&mut driver, &mut rows)
        })();
        (name, json!({"passed": result.is_ok(), "error": result.err().map(|error| error.to_string()), "observations": rows}))
    }).collect()
}

fn configure_workspace(d: &mut Driver<'_>) -> Result {
    [d.width, d.height] = SIZE.map(|axis| axis as f32);
    let state = &mut d.editor.state;
    state.apply_layout(EditorLayout::TwoByThree);
    state.particle_3d_inspector = Default::default();
    let splitter = crate::dock_host::DOCK_SPLIT_PX;
    let span = d.width - splitter;
    let side = span - WIDTH;
    let DockNode::Split { ratio, first, .. } = &mut state.dock.main else { return Err("missing workspace columns".into()); };
    *ratio = (side + 0.25) / span;
    let DockNode::Split { ratio, first, .. } = first.as_mut() else { return Err("missing viewport column".into()); };
    *ratio = (WIDTH + 0.25) / (side - splitter);
    let DockNode::Split { ratio, .. } = first.as_mut() else { return Err("missing Scene/Game split".into()); };
    *ratio = 0.68;
    Ok(())
}

fn capture(d: &mut Driver<'_>, file: &str, rows: &mut Vec<Value>) -> Result<UiTree> {
    let tree = d.tree();
    let scene_pane = rect(&tree, "ScenePane")?;
    let inspector = rect(&tree, "InspectorBody")?;
    let strip = rect(&tree, ROOT)?;
    let scene_view = rect(&tree, "scene_view")?;
    let editor = &mut d.editor;
    let target = OffscreenCaptureTarget::try_new(&editor.gpu, SIZE[0], SIZE[1])?;
    let paint = editor.compositor.collect_ui_paint(&tree);
    let (scene, preview, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let views: Vec<_> = [scene.as_ref(), preview.as_ref(), game.as_ref()].into_iter().enumerate()
        .filter_map(|(id, slot)| slot.map(|(scene, width, height)| (id as u32, scene, *width, *height))).collect();
    editor.compositor.render_frame(&views, crate::overlay_cfg(&editor.app, &editor.state), false, &paint, &target.view, SIZE);
    image::save_buffer(editor.output.join(file), &target.readback_rgba8(&editor.gpu)?, SIZE[0], SIZE[1], image::ColorType::Rgba8)?;
    let stats = editor.state.particle_preview.stats_3d();
    rows.push(json!({"png": file, "pixel_size": SIZE, "dpi_scale": 1.0, "scene_pane": bounds(scene_pane), "inspector_body": bounds(inspector),
        "scene_preview": bounds(strip), "viewport_ids": views.iter().map(|view| view.0).collect::<Vec<_>>(),
        "frame": editor.state.particle_preview.frame(), "alive": stats.alive, "dropped": stats.dropped_capacity,
        "scene_labels": Driver::labels(&tree, "ParticlePreview::"), "texture_labels": Driver::labels(&tree, "Particle3DTexture::")}));
    require(scene_pane.width == WIDTH && strip.width == WIDTH && strip.y == scene_view.y + scene_view.height,
        format!("expected a docked {WIDTH}px Scene strip, got {scene_pane:?}, {strip:?}, {scene_view:?}"))?;
    require(scene.is_some() && game.is_some(), "missing Scene or Game from the full workspace")?;
    Ok(tree)
}

fn playback(d: &mut Driver<'_>, rows: &mut Vec<Value>) -> Result {
    d.click(PLAY)?;
    d.sync(0);
    for _ in 0..7 { d.sync(17); }
    let tree = capture(d, "finished-f7.png", rows)?;
    d.check_mode(Playback::Finished, 7)?;
    d.scene_ordinals(&[])?;
    require(Driver::labels(&tree, "ParticlePreview::Status").join(" ").contains("Finished · F7 · 116.7 ms"), "missing Finished F7 status")?;

    d.click_inspector("Particle3DEnabled")?;
    d.sync(0);
    let tree = capture(d, "unavailable-f0.png", rows)?;
    let selected = d.editor.state.selected.ok_or("no selected emitter")?;
    require(d.editor.app.world.get::<ParticleSystem3D>(selected).is_some_and(|config| !config.enabled), "Inspector did not disable the emitter")?;
    require(Driver::labels(&tree, "ParticlePreview::Status").join(" ").contains("Unavailable · F0"), "missing Unavailable F0 status")?;
    require(Driver::labels(&tree, "ParticlePreview::Diagnostic").join(" ").contains("Particle System 3D is disabled."), "missing disabled reason")?;
    for control in [PLAY, STEP, RESTART, STOP, TRACK, FRAME] { d.click(control)?; }
    d.sync(120);
    d.check_mode(Playback::Ready, 0)?;
    require(particle_preview::scene_simulation_3d(&d.editor.state, &d.editor.app, 0).is_none(), "disabled preview published a simulation")
}

fn click_warning(d: &mut Driver<'_>, control: &str, rows: &mut Vec<Value>) -> Result {
    let entity = d.editor.state.selected.ok_or("no selected emitter")?;
    d.editor.app.world.get_mut::<ParticleSystem3D>(entity).ok_or("missing fixture emitter")?.sprite_path = MISSING_SPRITE.into();
    d.sync(0);
    d.click(STEP)?;
    d.click(STEP)?;
    d.scene_image()?; // Resolve the Sprite before laying out the diagnostic controls.
    d.click_inspector(RENDERER)?;

    let tree = d.tree();
    require(rect(&tree, &format!("{RENDERER}::body")).is_err(), "Renderer must be collapsed before the locator click")?;
    let strip = rect(&tree, ROOT)?;
    require(rect(&tree, "ScenePane")?.width == WIDTH, "warning click requires a 200px Scene pane")?;
    let [budget, texture] = [hit(&tree, LOCATE_BUDGET)?, hit(&tree, LOCATE_TEXTURE)?];
    let labels = Driver::labels(&tree, "ParticlePreview::Diagnostic");
    let diagnostics = labels.join(" ");
    require(diagnostics.contains("Max Alive reached") && diagnostics.contains("Sprite reference unavailable"), "both S2 warnings must be visible before clicking")?;
    require(budget.0.y + budget.0.height <= texture.0.y, "warning targets overlap")?;
    let (area, at) = if control == LOCATE_BUDGET { budget } else { texture };
    require(area.width >= 20.0 && area.height >= 20.0 && strip.contains(at[0], at[1]), format!("invalid warning hit rectangle {area:?}"))?;
    rows.push(json!({"clicked": control, "rect": bounds(area), "center": at, "scene_width": WIDTH,
        "labels": labels, "sprite_path": MISSING_SPRITE}));
    d.click_at(&tree, at);
    d.sync(0);
    Ok(())
}

fn assert_reveal(d: &Driver<'_>, tree: &UiTree, field: &str, rows: &mut Vec<Value>) -> Result {
    d.check_mode(Playback::Paused, 2)?;
    let (area, _) = hit(tree, field)?;
    let body = rect(tree, "InspectorBody")?;
    let renderer = rect(tree, &format!("{RENDERER}::body"))?;
    let outlined = tree.iter().any(|(_, node)| node.name == field && node.style.border_color == pk::PINK);
    let panel = d.editor.state.focus_panel;
    rows.push(json!({"field": field, "rect": bounds(area), "renderer_body": bounds(renderer), "focus_panel": format!("{panel:?}"), "focus_outline": outlined}));
    require(panel == FocusPanel::Inspector && outlined && [body, renderer].into_iter().all(|r| r.contains(area.x, area.y)
        && r.contains(area.x + area.width - 0.5, area.y + area.height - 0.5)), format!("{field} was not revealed and outlined inside Renderer"))
}

fn texture(d: &mut Driver<'_>, rows: &mut Vec<Value>) -> Result {
    click_warning(d, LOCATE_TEXTURE, rows)?;
    let tree = capture(d, "dual-warning-texture.png", rows)?;
    assert_reveal(d, &tree, TEXTURE, rows)?;
    d.press(KeyCode::Enter);
    require(d.editor.state.canvas_picker.as_deref() == Some(TEXTURE), "Enter on the located Texture did not open its Sprite picker")?;
    rows.push(json!({"keyboard_activation": "Enter", "picker": TEXTURE}));
    let history = d.editor.history();
    d.click("CanvasPick_Particle3DTexture_none")?;
    d.sync(0);
    d.check_mode(Playback::Ready, 0)?;
    let entity = d.editor.state.selected.ok_or("no selected emitter")?;
    let reference = d.editor.app.world.get::<ParticleSystem3D>(entity).ok_or("missing fixture emitter")?;
    require(reference.sprite_path.is_empty() && reference.sprite_guid.is_none() && reference.sprite_slice_id == 0 && d.editor.history().0 == history.0 + 1,
        "None did not clear the Sprite reference in one authoring transaction")?;
    d.click(STEP)?;
    d.click(STEP)?;
    d.scene_image()?;
    let tree = capture(d, "sprite-cleared-f2.png", rows)?;
    let labels = Driver::labels(&tree, "ParticlePreview::Diagnostic").join(" ");
    require(labels.contains("Max Alive reached") && !labels.contains("Sprite reference unavailable") && rect(&tree, LOCATE_TEXTURE).is_err()
        && Driver::labels(&tree, "Particle3DTexture::warning").is_empty(), "clearing the Sprite did not clear both texture warnings while retaining the budget warning")
}

fn budget(d: &mut Driver<'_>, rows: &mut Vec<Value>) -> Result {
    click_warning(d, LOCATE_BUDGET, rows)?;
    let _ = d.tree(); // The first layout schedules opening the collapsed group for the next Editor update.
    d.sync(0);
    let tree = capture(d, "dual-warning-max-alive.png", rows)?;
    assert_reveal(d, &tree, MAX_ALIVE, rows)?;
    d.press(KeyCode::Enter);
    let state = &d.editor.state;
    rows.push(json!({"keyboard_activation": "Enter", "focused_input": format!("{:?}", state.focused_input), "numeric_field": state.numeric_field}));
    require(state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(MAX_ALIVE),
        "Enter did not activate the Max Alive field reached through the budget locator")
}

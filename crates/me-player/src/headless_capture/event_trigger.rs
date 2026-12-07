//! EventTrigger replay using the Player's normal Canvas input and offscreen renderer.

use crate::{args::Options, write_png};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_ui_bridge::{CanvasRuntime, canvas_event_trigger_replay::{Replay, SIZE, Step, Trace, attach_replacement_slot, edit_layout}, canvas_replay::{CanvasEvent, KeyPhase}};
use serde_json::json;
use std::path::Path;

pub(super) fn run(app: &mut App, project: &Path, legacy: Option<&Path>, script_entry: Option<String>, options: &Options, replay: Replay, report: &Path) -> Result<(), String> {
    let explicit_start = matches!(replay.steps.first(), Some(Step::Play));
    if explicit_start == replay.start_in_play { return Err("Player EventTrigger replay requires one startup mode".into()); }
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|err| format!("initialize headless GPU: {err}"))?;
    Trace::install(&mut app.world, replay.case);
    Trace::begin(&mut app.world, 0);
    let (mut canvas, mut presentation) = super::begin_offscreen_session(app, project, legacy, script_entry, options, &gpu)?;
    canvas.refresh(app);
    let mut focused = true;
    if explicit_start { Trace::finish_step(&mut app.world, json!({"focusedWindow": focused})); }
    for (step, action) in replay.steps.iter().enumerate().skip(usize::from(explicit_start)) {
        if step > 0 { Trace::begin(&mut app.world, step); }
        if let Some((action, position)) = action.pointer() {
            canvas.apply_frame(app, vec![CanvasEvent::Pointer(action, Some(position))], 0.0, &[], None)?;
        } else if let Some((key, down, modifiers)) = action.key() {
            canvas.apply_frame(app, vec![CanvasEvent::Key { key, phase: if down { KeyPhase::Down } else { KeyPhase::Up }, modifiers }], 0.0, &[], None)?;
        } else {
            match action {
                Step::Sync => canvas.refresh(app),
                Step::Layout { edits } => { edit_layout(&mut app.world, edits)?; canvas.refresh(app); }
                Step::AttachReplacementSlot { target_id, missing_slot_id, same_asset_as_slot_id } => {
                    attach_replacement_slot(&mut app.world, *target_id, *missing_slot_id, *same_asset_as_slot_id)?;
                    canvas.refresh(app);
                }
                Step::Focused { focused: next } => {
                    focused = *next;
                    let event = if focused { CanvasEvent::FocusGained } else { CanvasEvent::FocusLost };
                    canvas.apply_frame(app, vec![event], 0.0, &[], None)?;
                }
                _ => return Err(format!("step {step} uses an Editor-only EventTrigger operation")),
            }
        }
        Trace::finish_step(&mut app.world, json!({"focusedWindow": focused}));
    }
    // Presentation uses the committed frame. Do not route input while rendering evidence.
    let [width, height] = SIZE;
    let capture = options.capture.as_deref().ok_or("EventTrigger requires a capture path")?;
    let (rgba, _) = presentation.capture(app, &gpu, width, height)?;
    write_png(capture, &rgba, width, height)?;
    app.world.resource::<Trace>().write(report)?;
    app.world.resource_mut::<CanvasRuntime>().reset_interaction();
    println!("Canvas EventTrigger Player replay: {} steps", replay.steps.len());
    Ok(())
}

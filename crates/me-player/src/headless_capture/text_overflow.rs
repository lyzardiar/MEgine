//! Canvas text overflow report through the native Player capture path.

use super::{App, GpuDevice, Path, PlayerCanvas, Presentation, ScriptFrame, write_png};
use me_ui_bridge::canvas_text_overflow_report::{TextOverflowEventTrace, TextOverflowReport};

pub(super) fn replay(app: &mut App, canvas: &mut PlayerCanvas, presentation: &mut Presentation, gpu: &GpuDevice,
    frames: Vec<ScriptFrame>, output: &Path, final_png: &Path) -> Result<(), String> {
    let final_path = std::path::absolute(final_png).map_err(|err| err.to_string())?;
    let mut steps = Vec::with_capacity(frames.len());
    for (index, frame) in frames.into_iter().enumerate() {
        let step = frame.text_overflow.ok_or("missing Canvas text overflow replay step")?;
        let png = step.saves_png().then(|| TextOverflowReport::frame_png(output, index)).transpose()?;
        if let Some(png) = &png {
            if std::path::absolute(png).map_err(|err| err.to_string())? == final_path {
                return Err("Canvas text overflow frame PNGs and final PNG require distinct paths".into());
            }
        }
        steps.push((step, png));
    }
    let mut report = TextOverflowReport::default();
    app.world.init_resource::<TextOverflowEventTrace>();
    let end = steps.len();
    for (index, (mut step, png)) in steps.into_iter().enumerate() {
        (|| -> Result<(), String> {
            step.apply_before(&mut app.world)?;
            presentation.sync_canvas_mask_assets(app);
            canvas.refresh(app);
            let input = step.inputs(&app.world)?;
            canvas.apply_frame(app, input, 0.0, &[], None)?;
            if !canvas.tick_fixed_preparing_canvas(app, |app| { presentation.sync_canvas_mask_assets(app); }) {
                return Err("Player Canvas target unavailable".into());
            }
            let [width, height] = canvas.target_size();
            let (rgba, _) = presentation.capture(app, gpu, width, height)?;
            canvas.report_cancels(app);
            if let Some(path) = &png { write_png(path, &rgba, width, height)?; }
            if index + 1 == end { write_png(final_png, &rgba, width, height)?; }
            report.sample(&mut app.world, &step, [width, height], &rgba, png.as_deref())
        })().map_err(|err| format!("Canvas text overflow Player frame {:?}: {err}", step.id))?;
    }
    let adapter = gpu.adapter.get_info();
    report.write(output, "player", &format!("{:?} · {}", adapter.backend, adapter.name))
}

use crate::presentation::Presentation;
use me_app::App;
use me_gpu::GpuDevice;
use std::path::Path;

pub fn write(presentation: &mut Presentation, app: &App, gpu: &GpuDevice, size: [u32; 2], step: Option<u32>, dir: &Path) -> Result<(), String> {
    let (session, step) = presentation.capture_frame_debug(app, gpu, size, step).map_err(|err| err.to_string())?;
    let report = session.report();
    let ron = ron::ser::to_string_pretty(report, ron::ser::PrettyConfig::default())
        .map_err(|err| format!("serialize Frame Debugger report: {err}"))?;
    let preview = session.preview();
    let [width, height] = preview.size();
    let rgba = preview.read_rgba8(gpu).map_err(|err| format!("read Frame Debugger preview: {err}"))?;
    std::fs::create_dir_all(dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
    let image_path = dir.join("preview.png");
    image::save_buffer_with_format(&image_path, &rgba, width, height, image::ColorType::Rgba8, image::ImageFormat::Png)
        .map_err(|err| format!("save {}: {err}", image_path.display()))?;
    let report_path = dir.join("report.ron");
    std::fs::write(&report_path, ron).map_err(|err| format!("write {}: {err}", report_path.display()))?;
    println!("me-player Frame Debugger capture OK -> {} ({width}x{height}, step={step}/{}, attachment={:?})",
        dir.display(), session.last_step(), preview.attachment());
    Ok(())
}

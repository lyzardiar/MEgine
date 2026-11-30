use serde::Serialize;
use std::{fs, path::Path};

pub fn write(dir: &Path, report: &impl Serialize, rgba: &[u8], [width, height]: [u32; 2]) -> Result<(), String> {
    let ron = ron::ser::to_string_pretty(report, ron::ser::PrettyConfig::default()).map_err(|err| format!("serialize frame debugger report: {err}"))?;
    fs::create_dir_all(dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
    let preview = dir.join("preview.png");
    image::save_buffer_with_format(&preview, rgba, width, height, image::ColorType::Rgba8, image::ImageFormat::Png)
        .map_err(|err| format!("save {}: {err}", preview.display()))?;
    let path = dir.join("report.ron");
    fs::write(&path, ron).map_err(|err| format!("write {}: {err}", path.display()))
}

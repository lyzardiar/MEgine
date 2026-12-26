use std::{io, path::Path};

fn save_fast_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::{ExtendedColorType, ImageEncoder};
    use std::io::Write;
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "PNG dimensions overflow".to_owned())?;
    if rgba.len() != expected {
        return Err(format!("invalid rgba size: got {}, expected {expected}", rgba.len()));
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut writer = std::io::BufWriter::new(file);
    PngEncoder::new_with_quality(&mut writer, CompressionType::Fast, FilterType::NoFilter)
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())
}

pub(super) fn project_capture_output(path: &Path) -> io::Result<()> {
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Project captures require a .png output path"));
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() || me_project::cache_paths::is_reparse_or_symlink(&meta) => {
            Err(io::Error::new(io::ErrorKind::InvalidInput, "Expected a regular PNG output file"))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

pub(super) fn save_capture_png(path: &Path, width: u32, height: u32, rgba: &[u8], assets: Option<&Path>) -> me_project::Result<()> {
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let failure = |error: String| me_project::ProjectError::at("CaptureFailed", path, error);
    let encode = |target: &Path| save_fast_png(target, width, height, rgba).map_err(failure);
    std::fs::create_dir_all(parent).map_err(|error| failure(error.to_string()))?;
    let Some(assets) = assets else { return encode(path); };

    project_capture_output(path).map_err(|error| failure(error.to_string()))?;
    let parent = parent.canonicalize().map_err(|error| failure(error.to_string()))?;
    let target = parent.join(path.file_name().expect("validated PNG file name"));
    let assets = assets.canonicalize().unwrap_or_else(|_| assets.to_owned());
    let in_assets = target.strip_prefix(&assets).is_ok_and(|relative| {
        !relative.iter().next().is_some_and(|name| name == "tmp")
    });

    let stage = me_project::StagingDir::new(&parent)?;
    let staged = stage.path().join("capture.png");
    encode(&staged)?;
    project_capture_output(&target).map_err(|error| failure(error.to_string()))?;
    // Replace the directory entry without opening an existing file or following its links.
    let published = if in_assets { me_project::rename_exclusive(&staged, &target) } else { std::fs::rename(&staged, &target) };
    published.map_err(|error| failure(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_capture_output_protects_authored_files_and_replaces_screenshots() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = stage.path();
        let assets = root.join("assets");
        std::fs::create_dir(&assets).unwrap();
        let source = assets.join("Main.mscene.ron");
        let texture = assets.join("Texture.png");
        std::fs::write(&source, b"scene").unwrap();
        std::fs::write(&texture, b"texture").unwrap();
        assert!(project_capture_output(&source).is_err());
        assert!(save_capture_png(&texture, 1, 1, &[0; 4], Some(&assets)).is_err());
        assert_eq!(std::fs::read(&texture).unwrap(), b"texture");

        let output = root.join("Capture.PNG");
        std::fs::hard_link(&source, &output).unwrap();
        for pixel in [[1, 2, 3, 255], [4, 5, 6, 255]] {
            save_capture_png(&output, 1, 1, &pixel, Some(&assets)).unwrap();
            assert_eq!(image::open(&output).unwrap().into_rgba8().get_pixel(0, 0).0, pixel);
        }
        assert_eq!(std::fs::read(&source).unwrap(), b"scene");
        save_capture_png(&root.join("standalone"), 1, 1, &[0; 4], None).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn project_capture_output_rejects_a_symbolic_link() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let source = stage.path().join("scene.mscene.ron");
        let output = stage.path().join("Capture.png");
        std::fs::write(&source, b"scene").unwrap();
        std::os::unix::fs::symlink(&source, &output).unwrap();
        assert!(project_capture_output(&output).is_err());
        assert!(save_capture_png(&output, 1, 1, &[0; 4], Some(stage.path())).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"scene");
    }
}

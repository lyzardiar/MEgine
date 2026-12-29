use me_asset::{CookedTextureFormat, Ktx2Target, transcode_ktx2};
use std::{fs, path::{Path, PathBuf}, process::Command};

pub(crate) struct BasisEncoder(PathBuf);

impl BasisEncoder {
    pub(super) fn open(path: &Path) -> Result<Self, String> {
        let program = path.canonicalize().map_err(|error| format!("ME_BASISU_BIN {}: {error}", path.display()))?;
        if !program.is_file() { return Err(format!("ME_BASISU_BIN {}: expected a basisu executable", path.display())); }
        Ok(Self(program))
    }

    pub(super) fn stage(&self, output: &Path, source: &Path, srgb: bool) -> Result<String, String> {
        let bytes = fs::read(source).map_err(|error| error.to_string())?;
        let image = me_asset::decode_source_image(source, &bytes).map_err(|error| error.to_string())?.into_rgba8();
        let work = me_project::StagingDir::new(output).map_err(|error| error.to_string())?;
        image.save_with_format(work.path().join("sprite.png"), image::ImageFormat::Png).map_err(|error| error.to_string())?;
        let run = Command::new(&self.0).current_dir(work.path())
            .args(["-ktx2", "-uastc", "-ktx2_no_zstandard", if srgb { "-srgb" } else { "-linear" }, "-file", "sprite.png", "-output_file", "sprite.ktx2"])
            .output().map_err(|error| format!("basisu: {error}"))?;
        if !run.status.success() {
            let stderr = String::from_utf8_lossy(&run.stderr);
            let stdout = String::from_utf8_lossy(&run.stdout);
            let details = if stderr.trim().is_empty() { stdout.trim() } else { stderr.trim() };
            return Err(format!("basisu {}: {details}", run.status));
        }
        let encoded = fs::read(work.path().join("sprite.ktx2")).map_err(|error| format!("basisu output: {error}"))?;
        let cooked = transcode_ktx2(&encoded, Ktx2Target::Rgba8, image.width().max(image.height())).map_err(|error| error.to_string())?;
        let format = if srgb { CookedTextureFormat::Rgba8Srgb } else { CookedTextureFormat::Rgba8Unorm };
        if (cooked.width, cooked.height) != image.dimensions() || cooked.format != format || cooked.mips.len() != 1 {
            return Err("basisu changed the Sprite dimensions, color space or mip count".into());
        }
        let hex = blake3::hash(&encoded).to_hex().to_string();
        let relative = format!("Library/Cache/{}/{}.ktx2", &hex[..2], hex);
        let destination = output.join(&relative);
        fs::create_dir_all(destination.parent().expect("texture cache shard")).map_err(|error| error.to_string())?;
        fs::write(&destination, &encoded).map_err(|error| error.to_string())?;
        Ok(relative)
    }
}

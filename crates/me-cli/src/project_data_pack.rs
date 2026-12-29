//! Stage marked script data as owned payload files without copying project directories.

use me_asset::{AssetError, project_data};
use std::{collections::BTreeMap, fs::{self, OpenOptions}, io::Write, path::Path};

pub(crate) enum Sidecars { Original, Portable }

pub(crate) fn stage(project: &Path, output: &Path, sidecars: Sidecars) -> Result<BTreeMap<String, String>, AssetError> {
    let mut hashes = BTreeMap::new();
    project_data::visit(project, |path, bytes, original, meta| {
        let sidecar = format!("{path}.meta");
        if !crate::build_cmd::windows_package::valid_native_payload_path(path) || !crate::build_cmd::windows_package::valid_native_payload_path(&sidecar) {
            return Err(AssetError::InvalidProjectData(format!("{path}: path cannot be exported")));
        }
        let binary = matches!(sidecars, Sidecars::Portable).then(|| meta.encode_bin()).transpose()?;
        for (path, bytes) in [(path, bytes), (&sidecar, binary.as_deref().unwrap_or(original))] {
            let destination = output.join(path);
            let error = |error: std::io::Error| AssetError::InvalidProjectData(format!("{path}: {error}"));
            fs::create_dir_all(destination.parent().expect("data asset has a parent")).map_err(error)?;
            OpenOptions::new().create_new(true).write(true).open(&destination).and_then(|mut file| file.write_all(bytes)).map_err(error)?;
            hashes.insert(path.to_owned(), blake3::hash(bytes).to_hex().to_string());
        }
        Ok(())
    })?;
    Ok(hashes)
}

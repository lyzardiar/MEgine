use me_project::android_apk::{self, PAGE_SIZE};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs::File, io::{self, Read}, path::Path};

impl super::Manifest {
    pub(super) fn verify_android(&self, apk: &Path) -> Result<(), String> {
        if self.abis != ["arm64-v8a"] || self.signing_schemes != ["v1", "v2"] {
            return Err("Android manifest differs from the requested ARM64, v1/v2-signed build.".into());
        }
        if !self.native_libs.iter().any(|library| library.apk_entry == "lib/arm64-v8a/libme_android_player.so")
            || self.native_libs.iter().any(|library| library.abi != "arm64-v8a" || library.bytes == 0 || library.min_pt_load_align < PAGE_SIZE
                || !matches!(library.apk_entry.as_str(), "lib/arm64-v8a/libme_android_player.so" | "lib/arm64-v8a/libc++_shared.so"))
        {
            return Err("Android manifest has missing or unexpected native Player libraries.".into());
        }
        let payload: BTreeSet<_> = self.assets.iter().filter(|a| a.bytes > 0).map(|a| a.vfs_path.as_str()).collect();
        for required in [me_project::PROJECT_FILE, "build-manifest.ron", "asset-index.ron", "ProjectSettings/AndroidSettings.ron"] {
            if !payload.contains(required) { return Err(format!("Missing APK payload {required}.")); }
        }
        for scene in self.scenes.iter().map(|s| s.bundle_path.as_str()) {
            if !payload.contains(scene) { return Err(format!("Missing APK scene {scene}.")); }
        }
        let mut file = File::open(apk).map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() != self.apk_bytes {
            return Err("APK length differs from the signed build manifest.".into());
        }
        if hash_file(&mut file).map_err(|e| e.to_string())? != self.apk_sha256 {
            return Err("APK SHA-256 differs from the file verified by the packager.".into());
        }
        android_apk::audit_signed(&mut file, &self.native_libs, &self.assets)
            .map_err(|e| format!("Invalid signed Android Player: {e}"))
    }
}

fn hash_file(file: &mut impl Read) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut buf = [0; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 { return Ok(format!("{:x}", hash.finalize())); }
        hash.update(&buf[..n]);
    }
}

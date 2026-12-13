use super::*;
use serde_json::json;

fn model(uri: &str) -> serde_json::Value {
    json!({
        "asset":{"version":"2.0"},
        "scenes":[{"nodes":[0]}],
        "nodes":[{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
        "buffers":[{"byteLength":36,"uri":uri}],
        "bufferViews":[{"buffer":0,"byteLength":36}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}],
    })
}

fn write_model(path: &Path, data: &serde_json::Value) {
    fs::write(path, serde_json::to_vec(data).unwrap()).unwrap();
}

fn triangle(height: f32) -> Vec<u8> {
    [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, height, 0.0]
        .into_iter().flat_map(f32::to_le_bytes).collect()
}

#[test]
fn project_gltf_external_buffer_worker_updates_missing_changed_and_removed_buffer() {
    let dir = stage();
    let root = dir.path();
    let path = root.join("assets/Model.gltf");
    let buffers = root.join("assets/mesh data");
    fs::create_dir(&buffers).unwrap();
    let source = buffers.join("géo.bin");
    write_model(&path, &model("./mesh%20data/g%C3%A9o.bin"));

    let key = image_key(&path);
    let mut cache = Cache::default();
    cache.set_project_root(root);
    cache.set_disk_enabled(true);
    let mut worker_preview = || {
        if let Some(entry) = cache.entries.get_mut(&key) { entry.checked -= RECHECK; }
        cache.begin(1, 64);
        cache.request_many(std::iter::once(&key), false);
        let reply = cache.worker.as_ref().unwrap().replies.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(reply.job.disk_root.is_none());
        cache.arrived(reply);
        cache.request_many(std::iter::once(&key), false);
        let result = cache.visible(&key).unwrap();
        (result.version, result.pixels.clone())
    };
    let (missing, pixels) = worker_preview();
    assert!(pixels.is_none());
    fs::write(&source, triangle(1.0)).unwrap();
    let (present, pixels) = worker_preview();
    let pixels = pixels.unwrap();
    assert!(present > missing && pixels.pixels().any(|pixel| pixel[3] == 255));
    assert_eq!(worker_preview(), (present, Some(pixels.clone())));
    fs::write(&source, triangle(3.0)).unwrap();
    let (changed, new_pixels) = worker_preview();
    assert!(changed > present && new_pixels.unwrap() != pixels);
    fs::remove_file(source).unwrap();
    let (removed, pixels) = worker_preview();
    assert!(removed > changed && pixels.is_none());
}

#[test]
fn project_gltf_external_buffer_rejects_nonlocal_uris_and_enforces_total_budget() {
    let dir = stage();
    let root = dir.path();
    let path = root.join("assets/models/Model.gltf");
    let folder = path.parent().unwrap();
    fs::create_dir(folder).unwrap();
    let outside = root.join("assets/escape.bin");
    fs::write(&outside, triangle(1.0)).unwrap();
    let first = folder.join("mesh.bin");
    fs::write(&first, triangle(1.0)).unwrap();

    let preview = || document_previews::decode(root, &path, 64, || false).0;
    let absolute = outside.to_string_lossy().replace('\\', "/");
    for uri in [
        "../escape.bin", "%2e%2e/escape.bin", "..%5cescape.bin", "/mesh.bin",
        "file:///mesh.bin", "https://example.invalid/mesh.bin", "//example.invalid/mesh.bin",
        "mesh.bin#fragment", "mesh.bin?query", "mesh%xx.bin", absolute.as_str(),
    ] {
        write_model(&path, &model(uri));
        assert!(preview().is_none(), "{uri}");
    }

    let second = folder.join("second.bin");
    fs::write(&second, [0_u8; 4]).unwrap();
    let mut doc = model("mesh.bin");
    doc["buffers"].as_array_mut().unwrap().push(json!({"byteLength":4,"uri":"second.bin"}));
    write_model(&path, &doc);
    assert!(preview().is_some());

    // Both files are individually within the cap, but must share one budget.
    fs::OpenOptions::new().write(true).open(&first).unwrap().set_len(12 * 1024 * 1024).unwrap();
    fs::OpenOptions::new().write(true).open(&second).unwrap().set_len(5 * 1024 * 1024).unwrap();
    assert!(preview().is_none());

    write_model(&path, &model("mesh.bin"));
    assert!(preview().is_some());
    fs::write(&first, [0_u8; 12]).unwrap();
    assert!(preview().is_none(), "file shorter than the declared buffer");
    let mut overdeclared = model("mesh.bin");
    overdeclared["buffers"][0]["byteLength"] = json!(16 * 1024 * 1024 + 1);
    write_model(&path, &overdeclared);
    assert!(preview().is_none(), "declared buffer over the budget");
}

#[cfg(any(unix, windows))]
#[test]
fn project_gltf_external_buffer_rejects_linked_files_and_directories() {
    #[cfg(unix)]
    use std::os::unix::fs::{symlink as symlink_dir, symlink as symlink_file};
    #[cfg(windows)]
    use std::os::windows::fs::{symlink_dir, symlink_file};
    let dir = stage();
    let root = dir.path();
    let models = root.join("assets/models");
    fs::create_dir(&models).unwrap();
    let real = models.join("real");
    fs::create_dir(&real).unwrap();
    let buffer = real.join("mesh.bin");
    fs::write(&buffer, triangle(1.0)).unwrap();
    let mut uris = vec!["linked/mesh.bin"];
    match symlink_dir(&real, models.join("linked")) {
        Ok(()) => {
            symlink_file(&buffer, models.join("linked.bin")).unwrap();
            uris.push("linked.bin");
        }
        #[cfg(windows)]
        Err(error) if error.raw_os_error() == Some(1314) => {
            // The standard Windows account can exercise the same directory
            // reparse-point guard without enabling privileged symlinks.
            use std::os::windows::process::CommandExt;
            let output = std::process::Command::new("cmd.exe")
                .args(["/d", "/c", "mklink", "/J", "linked", "real"])
                .current_dir(me_project::cache_paths::to_display_path(&models))
                .creation_flags(0x0800_0000)
                .output().unwrap();
            assert!(output.status.success(), "create fixture junction: {}", String::from_utf8_lossy(&output.stderr));
            eprintln!("Created directory junction. File symlink unavailable (Windows 1314).");
        }
        Err(error) => panic!("{error}"),
    }
    assert_eq!(fs::read(models.join("linked/mesh.bin")).unwrap(), triangle(1.0));

    let path = models.join("Model.gltf");
    for uri in uris {
        write_model(&path, &model(uri));
        assert!(document_previews::decode(root, &path, 64, || false).0.is_none(), "{uri}");
    }
    write_model(&path, &model("real/mesh.bin"));
    assert!(document_previews::decode(root, &path, 64, || false).0.is_some());
}

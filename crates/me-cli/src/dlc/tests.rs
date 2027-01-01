use super::*;
use std::fs;

fn sample_pack_args(src: &Path, out: &Path, manifest: &Path) -> PackArgs {
    PackArgs {
        source_dir: src.to_path_buf(),
        out: out.to_path_buf(),
        id: "exp1".to_owned(),
        version: "1.2.3".to_owned(),
        chunk_size: 16,
        priority: 10,
        url: None,
        manifest: Some(manifest.to_path_buf()),
        channel: Some("stable".to_owned()),
        release_id: Some("rel-1".to_owned()),
        sign_key_env: None,
    }
}

fn write_sample_source(src: &Path) {
    fs::create_dir_all(src.join("assets/nested")).unwrap();
    fs::write(src.join("assets/config.txt"), b"dlc_v2_payload_for_chunking").unwrap();
    fs::write(src.join("assets/nested/info.txt"), b"hello-expansion").unwrap();
}

#[test]
fn pack_and_verify_signed_manifest_succeeds() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let src = stage.path().join("src");
    let bundles = stage.path().join("bundles");
    let pak = bundles.join("exp1.mepak");
    let manifest = stage.path().join("manifest.json");
    write_sample_source(&src);

    let key = b"super-secret-dlc-key";
    let pack_summary = run_pack_with_key(&sample_pack_args(&src, &pak, &manifest), Some(key)).unwrap();
    assert_eq!(pack_summary.entry_count, 2);
    assert!(pack_summary.signed);
    assert!(pack_summary.chunk_count >= 2);

    let verify_args = VerifyArgs { manifest, bundles_dir: bundles, sign_key_env: None };
    let report = run_verify_with_key(&verify_args, Some(key)).unwrap();
    assert!(report.signature_verified);
    assert_eq!(report.bundle_count, 1);
    assert_eq!(report.bundles[0].entry_count, 2);
}

#[test]
fn verify_rejects_tampered_bundle_with_exit_3() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let src = stage.path().join("src");
    let bundles = stage.path().join("bundles");
    let pak = bundles.join("exp1.mepak");
    let manifest = stage.path().join("manifest.json");
    write_sample_source(&src);

    let key = b"super-secret-dlc-key";
    run_pack_with_key(&sample_pack_args(&src, &pak, &manifest), Some(key)).unwrap();

    let mut bytes = fs::read(&pak).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    fs::write(&pak, bytes).unwrap();

    let verify_args = VerifyArgs { manifest, bundles_dir: bundles, sign_key_env: None };
    let (exit, msg) = run_verify_with_key(&verify_args, Some(key)).unwrap_err();
    assert_eq!(exit, 3, "unexpected error: {msg}");
}

#[test]
fn verify_rejects_wrong_signing_key_with_exit_3() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let src = stage.path().join("src");
    let bundles = stage.path().join("bundles");
    let pak = bundles.join("exp1.mepak");
    let manifest = stage.path().join("manifest.json");
    write_sample_source(&src);

    run_pack_with_key(&sample_pack_args(&src, &pak, &manifest), Some(b"right-key")).unwrap();

    let verify_args = VerifyArgs { manifest, bundles_dir: bundles, sign_key_env: None };
    let (exit, msg) = run_verify_with_key(&verify_args, Some(b"wrong-key")).unwrap_err();
    assert_eq!(exit, 3, "unexpected error: {msg}");
}

#[test]
fn missing_sign_key_env_fails_with_exit_2() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let args = vec![
        OsString::from("verify"),
        stage.path().join("manifest.json").into_os_string(),
        OsString::from("--bundles-dir"),
        stage.path().as_os_str().to_os_string(),
        OsString::from("--sign-key-env"),
        OsString::from("ME_CLI_DLC_TEST_DEFINITELY_MISSING_KEY"),
    ];
    let (exit, _msg) = run(&args).unwrap_err();
    assert_eq!(exit, 2);
}

#[test]
fn pack_rejects_symlink_or_junction_inside_source_dir() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let outside = stage.path().join("outside");
    let src = stage.path().join("src");
    fs::create_dir_all(&outside).unwrap();
    fs::create_dir_all(&src).unwrap();
    let outside_file = outside.join("secret.txt");
    fs::write(&outside_file, b"nope").unwrap();
    fs::write(src.join("ok.txt"), b"ok").unwrap();

    let link_path = src.join("link_target");
    #[cfg(unix)]
    let created = std::os::unix::fs::symlink(&outside_file, &link_path).is_ok();
    #[cfg(windows)]
    let created = match std::os::windows::fs::symlink_file(&outside_file, &link_path) {
        Ok(()) => true,
        Err(_) => std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link_path)
            .arg(&outside)
            .status()
            .is_ok_and(|s| s.success()),
    };
    assert!(created, "failed to create test symlink or junction");

    let pak = stage.path().join("bundles/exp1.mepak");
    let manifest = stage.path().join("manifest.json");
    let (exit, msg) = run_pack_with_key(&sample_pack_args(&src, &pak, &manifest), None).unwrap_err();
    assert_eq!(exit, 3, "unexpected error: {msg}");
    assert!(msg.contains("symlink") || msg.contains("reparse"), "unexpected message: {msg}");
}

#[test]
fn pack_rejects_windows_reserved_device_output_name() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let src = stage.path().join("src");
    write_sample_source(&src);
    let pak = stage.path().join("bundles/CON.mepak");
    let manifest = stage.path().join("manifest.json");

    let (exit, msg) = run_pack_with_key(&sample_pack_args(&src, &pak, &manifest), None).unwrap_err();
    assert_eq!(exit, 2, "unexpected error: {msg}");
    assert!(msg.contains("CON.mepak"), "unexpected message: {msg}");
}

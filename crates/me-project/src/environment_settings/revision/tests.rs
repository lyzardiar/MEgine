use super::*;
use crate::StagingDir;

const MANIFEST: &str = r#"(name: "Shadow Lab", engine_version: "1.0.0", startup_scene: "assets/Main.mscene.ron")"#;
const HIGH: MainLightShadows = MainLightShadows { resolution: 4096, soft_shadows: true, softness: 2.0 };
const LOW: MainLightShadows = MainLightShadows { resolution: 1024, soft_shadows: false, softness: 0.2 };

fn project() -> (StagingDir, PathBuf) {
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    fs::write(temp.path().join(PROJECT_FILE), MANIFEST).unwrap();
    let path = temp.path().join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    (temp, path)
}

#[test]
fn missing_follows_tier_and_first_save_creates_only_the_settings_file() {
    let (temp, path) = project();
    let root = temp.path();
    let initial = EnvironmentRevision::read(root).unwrap();
    assert!(initial.writable());
    assert_eq!(initial.shadows(), None);
    assert!(!path.parent().unwrap().exists());
    let saved = initial.save_shadows(root, HIGH).unwrap();
    assert_eq!(saved, EnvironmentRevision::read(root).unwrap());
    assert_eq!(saved.shadows(), Some(HIGH));
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("bloom"));
    assert!(!ron::to_string(&ProjectEnvironmentSettings::default()).unwrap().contains("main_light_shadows"));
    assert!(initial.save_shadows(root, LOW).is_err());
    assert_eq!(saved.save_shadows(root, HIGH).unwrap(), saved);
    assert_eq!(fs::read_to_string(path).unwrap(), text);
}

#[test]
fn edits_only_changed_numbers_and_preserves_nested_unknowns_bom_comments_and_sidecar() {
    let (temp, path) = project();
    let original = concat!("\u{feff}/* 世界 */ (\r\n",
        "  future: (main_light_shadows: \"// , (,)\", tint: [1, 2]),\r\n",
        "  hdr_texture: Some(\"assets/e.hdr\"), fog_enabled: true, background_intensity: Some(NaN),\r\n",
        "  main_light_shadows: Some(/* filter */ (resolution: 1024, soft_shadows: false, \r\n",
        "    softness: /* radius */ 0.20, future: \"opaque\", /* keep */)),\r\n) // end\r\n");
    fs::create_dir(path.parent().unwrap()).unwrap();
    fs::write(&path, original).unwrap();
    let meta = path.with_extension("ron.meta");
    fs::write(&meta, b"unchanged").unwrap();
    let revision = EnvironmentRevision::read(temp.path()).unwrap();
    assert_eq!(revision.shadows(), Some(LOW));
    let enabled = revision.save_shadows(temp.path(), MainLightShadows { soft_shadows: true, ..LOW }).unwrap();
    let expected = original.replace("false", "true");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    enabled.save_shadows(temp.path(), HIGH).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), expected.replace("1024", "4096").replace("0.20", "2.0"));
    assert_eq!(fs::read(meta).unwrap(), b"unchanged");
}

#[test]
fn insertion_and_implicit_some_preserve_line_endings_and_other_fields() {
    let (temp, path) = project();
    fs::create_dir(path.parent().unwrap()).unwrap();
    for original in [
        "(exposure_ev: 1.0)",
        "(exposure_ev: 1.0 // gain\r\n)",
        "(exposure_ev: 1.0, main_light_shadows: /* no override */ None,)",
        "#![enable(implicit_some)]\n(exposure_ev: 1.0, main_light_shadows: (resolution: 2048, soft_shadows: false, softness: 0.7))",
    ] {
        fs::write(&path, original).unwrap();
        let revision = EnvironmentRevision::read(temp.path()).unwrap();
        let saved = revision.save_shadows(temp.path(), HIGH).unwrap();
        let next = fs::read_to_string(&path).unwrap();
        assert_eq!(saved.shadows(), Some(HIGH));
        assert!(next.contains("exposure_ev: 1.0"));
        if original.contains("// gain") {
            assert!(next.contains("1.0, // gain\r\n"));
            assert!(!next.replace("\r\n", "").contains('\n'));
        }
        if original.contains("/*") { assert!(next.contains("/* no override */")); }
    }
}

#[test]
fn concurrent_environment_writers_cannot_publish_over_a_live_writer() {
    let (temp, path) = project();
    let root = temp.path();
    let revision = EnvironmentRevision::read(root).unwrap().save_shadows(root, HIGH).unwrap();
    let bytes = fs::read(&path).unwrap();
    let lock = super::writer_lock(root).unwrap();
    assert_eq!(revision.save_shadows(root, LOW).unwrap_err().code, "EnvironmentBusy");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    drop(lock);
    revision.save_shadows(root, LOW).unwrap();
    assert!(revision.save_shadows(root, HIGH).is_err());
    assert_eq!(EnvironmentRevision::read(root).unwrap().shadows(), Some(LOW));
}

#[test]
fn variant_newtype_and_raw_extension_names_survive_insert_and_update() {
    let (temp, path) = project();
    fs::create_dir(path.parent().unwrap()).unwrap();
    let source = "#![enable(unwrap_variant_newtypes)]\n(r#future-field: true)";
    fs::write(&path, source).unwrap();
    let updated = EnvironmentRevision::read(temp.path()).unwrap().save_shadows(temp.path(), LOW).unwrap();
    updated.save_shadows(temp.path(), HIGH).unwrap();
    let saved = fs::read_to_string(path).unwrap();
    assert!(saved.contains("r#future-field: true") && saved.contains("Some(resolution:4096"));
    assert_eq!(EnvironmentRevision::read(temp.path()).unwrap().shadows(), Some(HIGH));
}

#[test]
fn updating_none_keeps_ron_spacing_and_line_comments_with_embedded_cr() {
    let (temp, path) = project();
    fs::create_dir(path.parent().unwrap()).unwrap();
    let source = "(main_light_shadows\u{200e}:\u{85}None\u{2028} // keep this\rlegacy note\n)";
    fs::write(&path, source).unwrap();
    let revision = EnvironmentRevision::read(temp.path()).unwrap();
    revision.save_shadows(temp.path(), HIGH).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), source.replace("None", &ron::to_string(&Some(HIGH)).unwrap()));
}

#[test]
fn stale_body_sidecar_manifest_or_replaced_project_cannot_be_overwritten() {
    let (temp, path) = project();
    let root = temp.path();
    let other = project();
    let original = EnvironmentRevision::read(root).unwrap().save_shadows(root, HIGH).unwrap();
    assert!(original.save_shadows(other.0.path(), LOW).is_err());
    assert!(!other.1.exists());
    let bytes = fs::read(&path).unwrap();
    let meta = path.with_extension("ron.meta");
    fs::write(&meta, b"external").unwrap();
    assert!(original.save_shadows(root, LOW).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let revision = EnvironmentRevision::read(root).unwrap();
    fs::remove_file(&meta).unwrap();
    assert!(revision.save_shadows(root, LOW).is_err());
    fs::write(&path, b"(bloom_enabled: false)").unwrap();
    assert!(original.save_shadows(root, HIGH).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"(bloom_enabled: false)");
    fs::remove_file(&path).unwrap();
    assert!(original.save_shadows(root, LOW).is_err());
    fs::write(root.join(PROJECT_FILE), b"invalid").unwrap();
    let readonly = EnvironmentRevision::read(root).unwrap();
    assert!(!readonly.writable());
    assert!(readonly.save_shadows(root, LOW).is_err());
    assert!(!path.exists());
    fs::write(root.join(PROJECT_FILE), MANIFEST).unwrap();
    fs::write(&path, &bytes).unwrap();
    fs::rename(path.parent().unwrap(), root.join("previous")).unwrap();
    fs::create_dir(path.parent().unwrap()).unwrap();
    fs::write(&path, &bytes).unwrap();
    assert!(original.save_shadows(root, LOW).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn shadow_limits_and_malformed_input_are_checked_before_publication() {
    let (temp, path) = project();
    let revision = EnvironmentRevision::read(temp.path()).unwrap();
    for invalid in [
        MainLightShadows { resolution: 512, ..LOW }, MainLightShadows { resolution: 1536, ..HIGH },
        MainLightShadows { softness: 0.19, ..LOW }, MainLightShadows { softness: 2.01, ..HIGH },
        MainLightShadows { softness: f32::NAN, ..LOW }, MainLightShadows { softness: f32::INFINITY, ..HIGH },
    ] {
        let text = ron::to_string(&ProjectEnvironmentSettings { main_light_shadows: Some(invalid), ..Default::default() }).unwrap();
        assert!(ProjectEnvironmentSettings::from_ron_bytes(text.as_bytes()).is_err());
        assert!(revision.save_shadows(temp.path(), invalid).is_err());
        assert!(!path.parent().unwrap().exists());
    }
    fs::create_dir(path.parent().unwrap()).unwrap();
    for bytes in [b"(main_light_shadows: Some((resolution: 2048)))".as_slice(), b"\xff\xff", b"(bad"] {
        fs::write(&path, bytes).unwrap();
        assert!(EnvironmentRevision::read(temp.path()).is_err());
        assert!(revision.save_shadows(temp.path(), HIGH).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}

#[cfg(unix)]
#[test]
fn symlinked_settings_directory_document_or_sidecar_is_rejected() {
    use std::os::unix::fs::symlink;
    let (temp, path) = project();
    let root = temp.path();
    let dir = path.parent().unwrap();
    let outside = root.join("elsewhere");
    fs::create_dir(&outside).unwrap();
    let revision = EnvironmentRevision::read(root).unwrap();
    symlink(&outside, dir).unwrap();
    assert!(EnvironmentRevision::read(root).is_err());
    assert!(revision.save_shadows(root, LOW).is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    fs::remove_file(dir).unwrap();
    fs::create_dir(dir).unwrap();
    for link in [&path, &path.with_extension("ron.meta")] {
        symlink(root.join(PROJECT_FILE), link).unwrap();
        assert!(EnvironmentRevision::read(root).is_err());
        fs::remove_file(link).unwrap();
    }
    assert_eq!(fs::read_to_string(root.join(PROJECT_FILE)).unwrap(), MANIFEST);
}

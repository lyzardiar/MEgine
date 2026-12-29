use me_project::{PROJECT_FILE, Project, ProjectManifest, ProjectTemplate, SCHEMA_VERSION, StagingDir};
use std::fs;

const LEGACY: &str = r#"(schema_version: 1, name: "Legacy", engine_version: "1.0.0", startup_scene: "assets/scenes/Main.mscene.ron")"#;

#[test]
fn mounted_manifest_bytes_share_disk_validation() {
    let source = format!("\u{feff}{LEGACY}");
    let parsed = ProjectManifest::from_ron_bytes(source.as_bytes()).unwrap();
    assert_eq!(parsed.name, "Legacy");
    assert_eq!(parsed.startup_scene, "assets/scenes/Main.mscene.ron");
    assert_eq!(ProjectManifest::from_ron_bytes(b"(schema_version: 2)").unwrap_err().code, "UnsupportedProjectSchema");
    assert_eq!(ProjectManifest::from_ron_bytes(&[255]).unwrap_err().code, "InvalidManifest");
    let escape = LEGACY.replace("assets/scenes", "../outside");
    assert_eq!(ProjectManifest::from_ron_bytes(escape.as_bytes()).unwrap_err().code, "InvalidManifest");
}

#[test]
fn cli_template_flags_are_exact() {
    for (template, flag, label) in [
        (ProjectTemplate::Canvas2D, "2d", "Canvas 2D Starter"),
        (ProjectTemplate::Pixel2D, "pixel-2d", "Pixel 2D"),
        (ProjectTemplate::Basic3D, "3d", "Basic 3D"),
        (ProjectTemplate::Empty, "empty", "Empty"),
        (ProjectTemplate::CavernLantern, "cavern-lantern", "Cavern Lantern"),
    ] {
        assert_eq!(template.flag(), flag);
        assert_eq!(template.display_name(), label);
        assert_eq!(ProjectTemplate::parse(flag).unwrap(), template);
        assert_eq!(template.is_canvas(), matches!(flag, "2d" | "cavern-lantern"));
    }
    for flag in ["", "2D", "3D", "pixel2d", "Pixel-2D", " empty", "empty ", "cavern_lantern", "Cavern-Lantern", "future-vr"] {
        assert_eq!(ProjectTemplate::parse(flag).unwrap_err().code, "InvalidArgument");
    }
}

#[test]
fn manifest_accepts_legacy_and_future_unit_templates_without_rewriting() {
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let path = dir.path().join(PROJECT_FILE);
    fs::write(&path, LEGACY).unwrap();
    let project = Project::open(dir.path()).unwrap();
    assert_eq!(SCHEMA_VERSION, 1);
    assert_eq!(project.manifest.template, None);
    assert_eq!(fs::read_to_string(&path).unwrap(), LEGACY);

    for (field, expected) in [
        ("None", None),
        ("Some(Canvas2D)", Some(ProjectTemplate::Canvas2D)),
        ("Some(Pixel2D)", Some(ProjectTemplate::Pixel2D)),
        ("Some(Basic3D)", Some(ProjectTemplate::Basic3D)),
        ("Some(Empty)", Some(ProjectTemplate::Empty)),
        ("Some(CavernLantern)", Some(ProjectTemplate::CavernLantern)),
        ("Some(FutureVr)", None),
    ] {
        let input = format!("{}, template: {field})", LEGACY.trim_end_matches(')'));
        fs::write(&path, &input).unwrap();
        let project = Project::open(dir.path()).unwrap();
        assert_eq!(project.manifest.template, expected, "{field}");
        assert_eq!(fs::read_to_string(&path).unwrap(), input);
    }
}

#[test]
fn manifest_reports_bad_template_values_and_unsupported_schema() {
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let path = dir.path().join(PROJECT_FILE);
    for field in [r#"Some("future-vr")"#, r#"Some("pixel-2d")"#, "Some(2)", "Some(FutureVr(7))", "Some("] {
        let input = format!("{}, template: {field})", LEGACY.trim_end_matches(')'));
        fs::write(&path, input).unwrap();
        assert_eq!(Project::open(dir.path()).unwrap_err().code, "InvalidManifest", "{field}");
    }

    fs::write(&path, LEGACY.replace("schema_version: 1", "schema_version: 2")).unwrap();
    assert_eq!(Project::open(dir.path()).unwrap_err().code, "UnsupportedProjectSchema");
}

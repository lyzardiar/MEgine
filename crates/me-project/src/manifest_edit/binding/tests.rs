use super::*;

fn edit(source: &str, version: &str, build: Option<&str>) -> String {
    String::from_utf8(Project::edit_engine_binding(source.as_bytes(), version, build).unwrap()).unwrap()
}

#[test]
fn inserts_build_into_legacy_manifest_and_preserves_authored_bytes() {
    let prefix = "\u{feff}/* 项目 /* nested */ note */\r\n(\r\n  name: \"场景项目\",\r\n  startup_scene: \"assets/Main.mscene.ron\",\r\n";
    let unknown = r###"  r#future-field: (engine_version: "nested", engine_build: r#"Some(") /*"#),"###;
    let source = format!("{prefix}{unknown}\r\n  engine_version: /* keep */ r#\"1.0.0\"# // keep this\rlegacy note\r\n) // end\r\n");
    let next = edit(&source, "2.0.0", Some("dev-new"));
    let expected = format!("{prefix}{unknown}\r\n  engine_version: /* keep */ \"2.0.0\", // keep this\rlegacy note\r\n\r\n    engine_build: Some(\"dev-new\"),\r\n) // end\r\n");
    assert_eq!(next, expected);
    assert_eq!(edit(&source, "1.0.0", None), source);
}

#[test]
fn retains_wrapper_comments_and_refuses_to_discard_them_on_unbind() {
    let source = r###"(name: "Fixture", startup_scene: "Main.mscene.ron", engine_version: r#"1.0.0"#, engine_build: Some /* note */ (/* before */ r#"dev-old"# /* after */,), extension: true)"###;
    let build = "debug/\"quoted\"\\构建";
    let text = ron::to_string(&build).unwrap();
    let updated = edit(source, "1.0.0", Some(build));
    assert_eq!(updated, source.replace(r##"r#"dev-old"#"##, &text));
    assert_eq!(edit(source, "1.0.0", Some("dev-old")), source);
    let error = Project::edit_engine_binding(updated.as_bytes(), "1.0.0", None).unwrap_err();
    assert_eq!(error.code, "CannotPreserveManifest");
    assert!(error.message.contains(ANNOTATED));
}

#[test]
fn preserves_implicit_build_style_and_rolls_back_to_version_only() {
    let source = r###"#![enable(implicit_some, unwrap_variant_newtypes)]
(name: "Fixture", startup_scene: "Main.mscene.ron", engine_version: "1.0.0", engine_build: r#"dev-old"#, extension: (keep: true))"###;
    let updated = edit(source, "1.0.0", Some("dev-new"));
    assert_eq!(updated, source.replace(r##"r#"dev-old"#"##, "\"dev-new\""));
    let legacy = edit(&updated, "1.0.0", None);
    assert_eq!(legacy, updated.replace("engine_build: \"dev-new\"", "engine_build: None"));
    let bound = edit(&legacy, "2.0.0", Some("dev-target"));
    assert_eq!(bound, legacy.replace("\"1.0.0\"", "\"2.0.0\"").replace("engine_build: None", "engine_build: Some(\"dev-target\")"));
    let changed = bound.replace("keep: true", "keep: false");
    assert_eq!(edit(&changed, "1.0.0", None), legacy.replace("keep: true", "keep: false"));
}

#[test]
fn edits_only_the_changed_field_and_leaves_omitted_build_omitted() {
    let source = r###"(name: "Fixture", startup_scene: "Main.mscene.ron", engine_version: "1.0.0", engine_build: Some(/* pinned */ r#"dev-old"#))"###;
    assert_eq!(edit(source, "2.0.0", Some("dev-old")), source.replace("\"1.0.0\"", "\"2.0.0\""));
    let legacy = r#"(name: "Fixture", startup_scene: "Main.mscene.ron", engine_version: "1.0.0")"#;
    assert_eq!(edit(legacy, "2.0.0", None), legacy.replace("\"1.0.0\"", "\"2.0.0\""));
    assert_eq!(edit(legacy, "1.0.0", Some("dev-new")), "(name: \"Fixture\", startup_scene: \"Main.mscene.ron\", engine_version: \"1.0.0\",\n    engine_build: Some(\"dev-new\"),\n)");
}

#[test]
fn rejects_invalid_source_and_invalid_target_bindings() {
    let legacy = r#"(name: "Fixture", startup_scene: "Main.mscene.ron", engine_version: "1.0.0")"#;
    for source in [
        r#"(name: "Fixture", startup_scene: "Main.mscene.ron")"#,
        r#"(name: "Fixture", startup_scene: "Main.mscene.ron", engine_version: "invalid")"#,
        r#"(name: "Fixture", startup_scene: "Main.mscene.ron", engine_version: "1.0.0", engine_build: "bare")"#,
        r#"(name: "Fixture", startup_scene: "Main.mscene.ron", engine_version: "1.0.0", engine_build: Some("first"), engine_build: None)"#,
        r#"(name: "Fixture", startup_scene: "Main.mscene.ron", engine_version: "1.0.0", engine_build: Some("incomplete")"#,
    ] {
        assert_eq!(Project::edit_engine_binding(source.as_bytes(), "2.0.0", Some("target")).unwrap_err().code, "InvalidManifest");
    }
    assert_eq!(Project::edit_engine_binding(&[0xff], "1.0.0", None).unwrap_err().code, "InvalidManifest");
    assert_eq!(Project::edit_engine_binding(legacy.as_bytes(), "invalid", None).unwrap_err().code, "InvalidManifest");
    assert_eq!(Project::edit_engine_binding(legacy.as_bytes(), "1.0.0", Some(" ")).unwrap_err().code, "InvalidManifest");
    let future = legacy.replacen('(', "(schema_version: 999, ", 1);
    assert_eq!(Project::edit_engine_binding(future.as_bytes(), "2.0.0", None).unwrap_err().code, "UnsupportedProjectSchema");
}

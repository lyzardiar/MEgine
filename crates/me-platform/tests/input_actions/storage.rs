use super::*;
use me_platform::action_model::{INPUT_ACTIONS_PATH, INPUT_OVERRIDES_PATH, InputOverride, UserInputOverrides};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_3230d686");
        fs::create_dir_all(&parent).unwrap();
        loop {
            let path = parent.join(format!("test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("{error}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) { fs::remove_dir_all(&self.0).unwrap(); }
}

#[test]
fn missing_project_and_user_files_produce_exact_in_memory_defaults_and_zero_writes() {
    let scratch = Scratch::new();
    let bindings = ActionBindings::load(&scratch.0.join(INPUT_ACTIONS_PATH), Some(&scratch.0.join(INPUT_OVERRIDES_PATH))).unwrap();
    assert_eq!(bindings.baseline(), &InputActionAsset::builtin_default());
    assert_eq!(bindings.baseline().maps.iter().map(|map| map.actions.len()).sum::<usize>(), 12);
    assert!(bindings.overrides().overrides.is_empty());
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 0);
}

#[test]
fn explicit_unbind_round_trips_and_atomically_replaces_existing_save() {
    let scratch = Scratch::new();
    let asset = scratch.0.join(INPUT_ACTIONS_PATH);
    let path = scratch.0.join(INPUT_OVERRIDES_PATH);
    InputActionAsset::builtin_default().save(&asset).unwrap();
    let before = fs::read(&asset).unwrap();
    let mut bindings = ActionBindings::load(&asset, Some(&path)).unwrap();
    bindings.bind_action(JUMP, 0, InputBinding::UNBOUND, ConflictPolicy::Reject).unwrap();
    bindings.save_overrides(&path).unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains("Unbound"));
    let reopened = ActionBindings::load(&asset, Some(&path)).unwrap();
    assert_eq!(reopened.explicit_binding(JUMP, 0), Some(InputBinding::UNBOUND));
    assert_eq!(reopened.explicit_binding(JUMP, 1), None);
    assert_eq!(reopened.baseline().action(JUMP).unwrap().bindings[0], key(KeyCode::Space));
    bindings.reset_all_bindings(None).unwrap();
    bindings.save_overrides(&path).unwrap();
    assert!(ActionBindings::load(&asset, Some(&path)).unwrap().overrides().overrides.is_empty());
    assert_eq!(fs::read(&asset).unwrap(), before);
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
}

struct WarningCount(Arc<AtomicUsize>);

impl tracing::Subscriber for WarningCount {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool { *metadata.level() == tracing::Level::WARN }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id { tracing::span::Id::from_u64(1) }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, _: &tracing::Event<'_>) { self.0.fetch_add(1, Ordering::Relaxed); }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[test]
fn corrupt_utf8_syntax_and_schema_are_preserved_with_one_warning_per_path() {
    let scratch = Scratch::new();
    let warnings = Arc::new(AtomicUsize::new(0));
    tracing::subscriber::with_default(WarningCount(warnings.clone()), || {
        let mut bindings = defaults();
        for (i, corrupt) in [b"\xff".as_slice(), b"(", b"(schema_version: 2, overrides: [])"].into_iter().enumerate() {
            let path = scratch.0.join(format!("bad-{i}.ron"));
            fs::write(&path, corrupt).unwrap();
            bindings.bind_action(JUMP, 0, key(KeyCode::Q), ConflictPolicy::Reject).unwrap();
            bindings.load_overrides(&path).unwrap();
            bindings.load_overrides(&path).unwrap();
            assert_eq!(bindings.effective(), bindings.baseline());
            assert!(bindings.overrides().overrides.is_empty());
            assert_eq!(fs::read(&path).unwrap(), corrupt);
        }
    });
    assert_eq!(warnings.load(Ordering::Relaxed), 3);
}

#[test]
fn loader_ignores_orphans_and_prioritizes_explicit_binding_over_equal_default() {
    let scratch = Scratch::new();
    let path = scratch.0.join("user.ron");
    let entry = |action: &str, slot, binding| InputOverride { map: "Gameplay".into(), action: action.into(), slot, binding };
    let user = UserInputOverrides { overrides: vec![
        entry("Missing", 0, key(KeyCode::W)),
        entry("Jump", 2, key(KeyCode::W)),
        entry("Jump", 0, key(KeyCode::E)),
    ], ..UserInputOverrides::default() };
    fs::write(&path, ron::to_string(&user).unwrap()).unwrap();
    let mut bindings = defaults();
    bindings.load_overrides(&path).unwrap();
    assert_eq!(bindings.overrides().overrides.len(), 1);
    assert_eq!(bindings.explicit_binding(JUMP, 0), Some(key(KeyCode::E)));
    assert_eq!(bindings.explicit_binding(INTERACT, 0), None);
    assert_eq!(bindings.effective().action(INTERACT).unwrap().bindings[0], InputBinding::UNBOUND);
    bindings.reset_binding_slot(INTERACT, 0).unwrap();
    assert_eq!(bindings.effective(), bindings.baseline());
    assert!(bindings.overrides().overrides.is_empty());
}

#[test]
fn asset_loader_demotes_duplicate_slots_in_order_and_rejects_invalid_names() {
    let scratch = Scratch::new();
    let path = scratch.0.join("actions.ron");
    let mut asset = InputActionAsset::builtin_default();
    asset.maps[0].actions[1].bindings[0] = key(KeyCode::W);
    fs::write(&path, ron::to_string(&asset).unwrap()).unwrap();
    let loaded = InputActionAsset::load(&path).unwrap();
    assert_eq!(loaded.maps[0].actions[0].bindings[0], key(KeyCode::W));
    assert_eq!(loaded.maps[0].actions[1].bindings[0], InputBinding::UNBOUND);
    asset.maps[0].actions[1].name = "bad/name".into();
    fs::write(&path, ron::to_string(&asset).unwrap()).unwrap();
    assert!(InputActionAsset::load(&path).is_err());
}

#[test]
fn authoring_rebind_preserves_ron_extensions_comments_and_undo_baseline() {
    let scratch = Scratch::new();
    let path = scratch.0.join("InputActions.ron");
    let source = concat!(
        "// 保留注释 Key(Space)\r\n",
        "(vendor: (text: \"trigger: Key(Space)\"), maps: [\r\n",
        "  (name: \"Gameplay\", extra: 8, actions: [\r\n",
        "    (name: \"Jump\", tint: [1,2], bindings: (\r\n",
        "      (trigger: /* before */ Key(/*nested*/ Space) /*after*/, device: \"kbd\", ",
        "modifiers: (shift: true, fn_key: true)), (trigger: Unbound))),\r\n",
        "  ]),\r\n])\r\n",
    );
    fs::write(&path, source).unwrap();
    let (original, revision) = InputActionAsset::load_with_revision(&path).unwrap();
    let mut edited = original.clone();
    edited.maps[0].actions[0].bindings[0].trigger = InputTrigger::Key(KeyCode::Q);
    let saved = edited.save_if_revision(&path, revision.as_deref()).unwrap();
    assert_eq!(saved, source.replace("*/ Space)", "*/ Q)").as_bytes());
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(InputActionAsset::load(&path).unwrap(), edited);
    let restored = original.save_if_revision(&path, Some(&saved)).unwrap();
    assert_eq!(restored, source.as_bytes());
    assert_eq!(fs::read(&path).unwrap(), restored);
}

#[test]
fn authoring_omitted_fields_append_and_reload_keep_opaque_data() {
    let scratch = Scratch::new();
    let path = scratch.0.join("InputActions.ron");
    let source = r#"(maps: [(name: "Game", actions: [
        (name: "Jump", bindings: ((trigger: Key(A), modifiers: (shift:true, vendor:8)), (trigger: Unbound)))
    ])])"#;
    fs::write(&path, source).unwrap();
    let (mut edited, revision) = InputActionAsset::load_with_revision(&path).unwrap();
    let map = &mut edited.maps[0];
    map.default_enabled = false;
    map.name = "Play".into();
    let action = &mut map.actions[0];
    action.name = "Leap".into();
    action.bindings[0].modifiers = ModifierMask { ctrl: true, ..ModifierMask::NONE };
    action.bindings[1] = key(KeyCode::B);
    action.bindings[1].modifiers.alt = true;
    map.actions.push(InputActionAsset::builtin_default().maps[1].actions[0].clone());
    let saved = edited.save_if_revision(&path, revision.as_deref()).unwrap();
    assert!(std::str::from_utf8(&saved).unwrap().contains("vendor:8"));
    assert_eq!(InputActionAsset::load_with_revision(&path).unwrap(), (edited, Some(saved)));
}

#[test]
fn authoring_blocks_lossy_structural_rewrites_without_touching_source() {
    let scratch = Scratch::new();
    let path = scratch.0.join("InputActions.ron");
    for source in [
        r#"(maps: [(name:"Gameplay", actions:[], future: true)])"#,
        r#"(maps: [/* explanation */ (name:"Gameplay", actions:[])])"#,
    ] {
        fs::write(&path, source).unwrap();
        let (mut asset, revision) = InputActionAsset::load_with_revision(&path).unwrap();
        asset.maps.clear();
        let error = asset.save_if_revision(&path, revision.as_deref()).unwrap_err();
        assert!(error.to_string().contains("Original unchanged"));
        assert_eq!(fs::read(&path).unwrap(), source.as_bytes());
    }
    fs::write(&path, r#"(maps: [(name:"Gameplay", actions:[])])"#).unwrap();
    let (mut plain, revision) = InputActionAsset::load_with_revision(&path).unwrap();
    plain.maps.clear();
    plain.save_if_revision(&path, revision.as_deref()).unwrap();
    assert_eq!(InputActionAsset::load(&path).unwrap(), plain);
}

#[test]
fn authoring_rejects_busy_stage_and_stale_comment_only_revision() {
    use me_platform::action_model::ActionStorageError;
    let scratch = Scratch::new();
    let path = scratch.0.join(INPUT_ACTIONS_PATH);
    let stage = path.with_extension("ron.saving");
    let mut edited = InputActionAsset::builtin_default();
    let revision = edited.save_if_revision(&path, None).unwrap();
    fs::write(&stage, b"another writer").unwrap();
    edited.maps[0].default_enabled = false;
    assert!(edited.save_if_revision(&path, Some(&revision)).is_err());
    assert_eq!(fs::read(&path).unwrap(), revision);
    assert_eq!(fs::read(&stage).unwrap(), b"another writer");
    fs::remove_file(stage).unwrap();
    let external = [b"// external\n".as_slice(), &revision].concat();
    fs::write(&path, &external).unwrap();
    for stale in [Some(revision.as_slice()), None] {
        assert!(matches!(edited.save_if_revision(&path, stale), Err(ActionStorageError::AssetChanged { .. })));
        assert_eq!(fs::read(&path).unwrap(), external);
    }
}

#[cfg(any(unix, windows))]
#[test]
fn authoring_rejects_redirected_project_settings() {
    let scratch = Scratch::new();
    let dir = scratch.0.join("ProjectSettings");
    let other = scratch.0.join("elsewhere");
    fs::create_dir(&other).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&other, &dir).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J", "ProjectSettings", "elsewhere"])
            .current_dir(&scratch.0).creation_flags(0x0800_0000).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(dir.is_dir());
    }
    let path = scratch.0.join(INPUT_ACTIONS_PATH);
    let mut asset = InputActionAsset::builtin_default();
    assert!(InputActionAsset::load_with_revision(&path).is_err());
    assert!(asset.save_if_revision(&path, None).is_err());
    assert_eq!(fs::read_dir(&other).unwrap().count(), 0);
    let original = ron::to_string(&asset).unwrap();
    fs::write(other.join("InputActions.ron"), &original).unwrap();
    asset.maps.clear();
    assert!(asset.save_if_revision(&path, Some(original.as_bytes())).is_err());
    assert_eq!(fs::read_to_string(other.join("InputActions.ron")).unwrap(), original);
}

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

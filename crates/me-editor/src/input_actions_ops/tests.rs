use super::*;
use me_platform::input::{KeyCode, MouseButton};
use std::{fs, io};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let root = std::env::temp_dir().join(format!("me-editor-iab-01-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            match fs::create_dir(&root) {
                Ok(()) => return Self(root),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not create scratch project: {error}"),
            }
        }
    }

    fn open(&self) -> InputActionsDraft { InputActionsDraft::open(&self.0) }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn key(code: KeyCode) -> InputBinding { InputBinding::new(InputTrigger::Key(code)) }
fn slot(map: &str, action: &str, index: usize) -> BindingSlot { BindingSlot::new(map, action, index) }

fn bind(draft: &mut InputActionsDraft, slot: BindingSlot, binding: InputBinding, policy: ConflictPolicy) -> Result<bool, DraftError> {
    draft.edit(InputActionsEdit::Bind { slot, binding, policy })
}

#[test]
fn iab_01_preview_create_validate_save_reload_undo_redo_discard() {
    let project = Project::new();
    let scene = project.0.join("Scene.ron");
    fs::write(&scene, b"scene sentinel").unwrap();
    let mut draft = project.open();
    assert_eq!(draft.access(), DraftAccess::Preview);
    assert_eq!(draft.model().maps.iter().map(|map| map.actions.len()).collect::<Vec<_>>(), [10, 2]);
    assert!(matches!(draft.edit(InputActionsEdit::AddMap("Vehicle".into())), Err(DraftError::NotEditable)));
    assert!(matches!(draft.save(), Err(DraftError::NotEditable)));
    assert!(!project.0.join("ProjectSettings").exists());

    draft.create().unwrap();
    assert_eq!(draft.access(), DraftAccess::Editable);
    assert_eq!(InputActionAsset::load(draft.project_file()).unwrap(), InputActionAsset::builtin_default());
    let initial_file = fs::read(draft.project_file()).unwrap();
    for invalid in ["Jump/2", "Jump"] {
        assert!(!draft.edit(InputActionsEdit::AddAction { map: 0, name: invalid.into() }).unwrap());
        assert_eq!(draft.validation_errors()[&NameField::NewAction(0)].input, invalid);
        assert!(draft.is_dirty());
        assert!(!draft.can_save());
        assert!(matches!(draft.save(), Err(DraftError::InvalidNames)));
        assert_eq!(fs::read(draft.project_file()).unwrap(), initial_file);
        assert!(!draft.history().can_undo());
    }
    assert!(draft.edit(InputActionsEdit::AddAction { map: 0, name: "Dash".into() }).unwrap());
    assert!(draft.validation_errors().is_empty());
    let shift = key(KeyCode::ShiftLeft);
    let right = InputBinding::new(InputTrigger::Mouse(MouseButton::Right));
    let raw_shift = InputBinding { modifiers: ModifierMask { shift: true, ..ModifierMask::NONE }, ..shift };
    assert!(bind(&mut draft, slot("Gameplay", "Dash", 0), raw_shift, ConflictPolicy::UnbindExisting).unwrap());
    assert!(bind(&mut draft, slot("Gameplay", "Dash", 1), right, ConflictPolicy::UnbindExisting).unwrap());
    assert!(draft.undo());
    assert_eq!(draft.model().action("Gameplay/Dash").unwrap().bindings, [shift, InputBinding::UNBOUND]);
    assert!(draft.history().can_redo());
    assert!(draft.redo());
    assert_eq!(draft.model().action("Gameplay/Dash").unwrap().bindings, [shift, right]);
    assert!(draft.can_save());
    draft.save().unwrap();
    assert!(!draft.is_dirty());
    assert_eq!(project.open().model().action("Gameplay/Dash").unwrap().bindings, [shift, right]);
    assert!(draft.undo());
    assert!(draft.is_dirty());
    assert!(!draft.edit(InputActionsEdit::RenameMap { map: 0, name: "UI".into() }).unwrap());
    draft.discard();
    assert_eq!(draft.model().action("Gameplay/Dash").unwrap().bindings, [shift, right]);
    assert!(!draft.is_dirty());
    assert!(draft.validation_errors().is_empty());
    assert!(!draft.history().can_undo() && !draft.history().can_redo());
    assert_eq!(fs::read(&scene).unwrap(), b"scene sentinel");
    let settings_files = fs::read_dir(project.0.join("ProjectSettings")).unwrap().map(|entry| entry.unwrap().file_name()).collect::<Vec<_>>();
    assert_eq!(settings_files, [std::ffi::OsString::from("InputActions.ron")]);
}

#[test]
fn iab_01_corrupt_and_stale_drafts_preserve_disk() {
    let project = Project::new();
    let mut first = project.open();
    let mut stale_preview = project.open();
    first.create().unwrap();
    assert!(matches!(stale_preview.create(), Err(DraftError::ProjectFileChanged)));
    let mut stale = project.open();
    first.edit(InputActionsEdit::AddMap("Vehicle".into())).unwrap();
    first.save().unwrap();
    stale.edit(InputActionsEdit::RemoveMap(0)).unwrap();
    assert!(matches!(stale.save(), Err(DraftError::ProjectFileChanged)));
    assert!(stale.is_dirty());
    assert_eq!(project.open().model().maps[2].name, "Vehicle");

    let broken = b"(schema_version: 999, maps: [])";
    fs::write(first.project_file(), broken).unwrap();
    first.edit(InputActionsEdit::RemoveMap(0)).unwrap();
    assert!(matches!(first.save(), Err(DraftError::ProjectFileChanged)));
    let mut unreadable = project.open();
    assert_eq!(unreadable.access(), DraftAccess::Unreadable);
    assert!(unreadable.load_error().unwrap().to_string().contains("schema version"));
    assert!(matches!(unreadable.create(), Err(DraftError::CannotCreate)));
    assert!(matches!(unreadable.save(), Err(DraftError::NotEditable)));
    assert_eq!(fs::read(unreadable.project_file()).unwrap(), broken);
}

#[test]
fn binding_conflict_decisions_are_atomic_and_cross_map_is_advisory() {
    let project = Project::new();
    let mut draft = project.open();
    draft.create().unwrap();
    let jump = slot("Gameplay", "Jump", 0);
    let e = key(KeyCode::E);
    let space = key(KeyCode::Space);
    assert!(matches!(
        bind(&mut draft, jump.clone(), e, ConflictPolicy::Reject),
        Err(DraftError::Binding(BindingError::SameMapExactConflict { conflicting_action, conflicting_slot: 0 })) if conflicting_action == "Gameplay/Interact"
    ));
    assert!(!draft.is_dirty() && !draft.history().can_undo());
    assert!(bind(&mut draft, jump.clone(), e, ConflictPolicy::Swap).unwrap());
    assert_eq!(draft.model().action("Gameplay/Interact").unwrap().bindings[0], space);
    assert!(draft.undo());
    assert_eq!(draft.model().action("Gameplay/Interact").unwrap().bindings[0], e);
    assert!(bind(&mut draft, jump.clone(), e, ConflictPolicy::UnbindExisting).unwrap());
    assert!(!draft.history().can_redo());
    assert_eq!(draft.model().action("Gameplay/Interact").unwrap().bindings[0], InputBinding::UNBOUND);

    let pause = slot("UI", "Pause", 1);
    assert_eq!(shared_trigger_slots(draft.model(), &pause, e), [jump.clone()]);
    assert!(bind(&mut draft, pause.clone(), e, ConflictPolicy::Reject).unwrap());
    assert_eq!(shared_trigger_slots(draft.model(), &jump, e), [pause]);
    assert_eq!(draft.model().action("Gameplay/Jump").unwrap().bindings[0], e);
    let secondary = slot("Gameplay", "Jump", 1);
    assert!(bind(&mut draft, secondary, e, ConflictPolicy::Swap).unwrap());
    assert_eq!(draft.model().action("Gameplay/Jump").unwrap().bindings, [InputBinding::UNBOUND, e]);
}

#[test]
fn override_comparison_and_resets_include_linked_slots() {
    let mut bindings = ActionBindings::new(InputActionAsset::builtin_default()).unwrap();
    let jump = slot("Gameplay", "Jump", 0);
    let interact = slot("Gameplay", "Interact", 0);
    let free = slot("Gameplay", "Jump", 1);
    let pause = slot("UI", "Pause", 0);
    let e = key(KeyCode::E);
    let k = key(KeyCode::K);
    bindings.bind_action(&jump.action_id(), 0, e, ConflictPolicy::UnbindExisting).unwrap();
    bindings.bind_action(&free.action_id(), 1, k, ConflictPolicy::UnbindExisting).unwrap();
    assert_eq!(compare_binding(&bindings, &jump).unwrap().explicit, Some(e));
    let cleared = compare_binding(&bindings, &interact).unwrap();
    assert_eq!(cleared.project_default, e);
    assert_eq!(cleared.effective, InputBinding::UNBOUND);
    assert!(cleared.is_explicitly_cleared());
    let changes = reset_overrides(&mut bindings, OverrideReset::Slot(&interact)).unwrap();
    assert_eq!(changes.iter().map(|change| &change.slot).collect::<Vec<_>>(), [&jump, &interact]);
    assert!(changes.iter().all(|change| change.after.explicit.is_none()));
    assert_eq!(reset_overrides(&mut bindings, OverrideReset::Action { action_id: "Gameplay/Jump" }).unwrap().len(), 1);
    let naturally_empty = compare_binding(&bindings, &free).unwrap();
    assert_eq!(naturally_empty.effective, InputBinding::UNBOUND);
    assert!(!naturally_empty.is_explicitly_cleared());
    for target in [&jump, &pause] {
        bindings.bind_action(&target.action_id(), 0, key(KeyCode::F6), ConflictPolicy::Reject).unwrap();
    }
    assert_eq!(reset_overrides(&mut bindings, OverrideReset::Map("Gameplay")).unwrap()[0].slot, jump);
    assert_eq!(reset_overrides(&mut bindings, OverrideReset::All).unwrap()[0].slot, pause);
    assert!(bindings.overrides().overrides.is_empty());
}

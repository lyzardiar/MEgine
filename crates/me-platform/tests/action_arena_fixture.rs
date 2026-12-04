use me_platform::action_model::{InputActionAsset, InputBinding, InputTrigger, ModifierMask};
use me_platform::input::{KeyCode, MouseButton};
use std::path::Path;

#[test]
fn action_arena_fixture_loads_all_maps_and_binding_slots() {
    use InputTrigger::{Key, Mouse};
    use KeyCode::*;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/input-action-bindings/ProjectSettings/InputActions.ron");
    assert!(path.is_file(), "fixture is missing: {}", path.display());
    let asset = InputActionAsset::load(&path).expect("load ActionArena fixture");
    assert_eq!(asset.maps.len(), 2);
    assert_eq!(asset.maps.iter().map(|map| (map.name.as_str(), map.default_enabled, map.actions.len())).collect::<Vec<_>>(), [("Gameplay", true, 5), ("UI", true, 1)]);
    let binding = |trigger| InputBinding::new(trigger);
    let mut shift_e = binding(Key(E));
    shift_e.modifiers = ModifierMask { shift: true, ..ModifierMask::NONE };
    let cases = [
        ("Gameplay/MoveRight", [binding(Key(D)), binding(Key(ArrowRight))]),
        ("Gameplay/Jump", [binding(Key(Space)), InputBinding::UNBOUND]),
        ("Gameplay/SpecialInteract", [shift_e, InputBinding::UNBOUND]),
        ("Gameplay/Interact", [binding(Key(E)), InputBinding::UNBOUND]),
        ("Gameplay/PrimaryFire", [binding(Mouse(MouseButton::Left)), binding(Key(J))]),
        ("UI/Pause", [binding(Key(Escape)), binding(Key(P))]),
    ];
    for (id, expected) in cases { assert_eq!(asset.action(id).expect(id).bindings, expected, "{id}"); }
}

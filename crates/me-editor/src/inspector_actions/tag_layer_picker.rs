use super::*;
use me_ecs::ParentEntity;
use me_ui::{WidgetKind, icons::lucide};

fn assert_checked(editor: &mut Inspector, row_id: &str) {
    let tree = editor.tree();
    let (_, row) = tree.iter().find(|(_, node)| node.name == row_id).unwrap();
    assert!(row.children.iter().any(|&id| matches!(tree.get(id).unwrap().kind,
        WidgetKind::Icon { glyph: lucide::CHECK, .. })), "{row_id} has no check mark");
}

#[test]
fn inspector_tag_menu_commits_each_tag_and_checks_the_restored_value() {
    let mut editor = Inspector::new();
    let owner = editor.spawn("Tagged", [1.0; 3]);
    let other = editor.spawn("Other", [1.0; 3]);
    editor.app.world.entity_mut(owner).insert(SceneTag("Initial".into()));
    editor.select(owner);
    editor.click("InspLockBtn");
    editor.select(other);
    let depth = editor.count();

    for (row, expected) in ["Untagged", "MainCamera", "Player", "Respawn", "Finish", "EditorOnly", "GameController"].iter().enumerate() {
        let id = format!("SetTag_{row}");
        editor.click("InspTagPick");
        editor.click(&id);
        assert_eq!(editor.app.world.get::<SceneTag>(owner).unwrap().0, *expected);
        assert_eq!(editor.count(), depth + 1);
        editor.click("InspTagPick");
        assert_checked(&mut editor, &id);
        editor.click(&id);
        assert_eq!(editor.count(), depth + 1);
        editor.history(false);
        assert_eq!(editor.app.world.get::<SceneTag>(owner).unwrap().0, "Initial");
        assert_eq!(editor.count(), depth);
        assert!(editor.app.world.get::<SceneTag>(other).is_none());
    }
}

#[test]
fn inspector_layer_menu_maps_each_row_without_modifying_children() {
    let mut editor = Inspector::new();
    let owner = editor.spawn("Parent", [1.0; 3]);
    let child = editor.spawn("Child", [1.0; 3]);
    editor.app.world.entity_mut(owner).insert(SceneLayer(12));
    editor.app.world.entity_mut(child).insert((ParentEntity(owner), SceneLayer(19)));
    editor.select(owner);
    let depth = editor.count();

    for (row, expected) in [0, 1, 2, 4, 5, 6, 7, 8].into_iter().enumerate() {
        let id = format!("SetLayer_{row}");
        editor.click("InspLayerPick");
        editor.click(&id);
        assert_eq!(editor.app.world.get::<SceneLayer>(owner).unwrap().0, expected);
        assert_eq!(editor.count(), depth + 1);
        editor.click("InspLayerPick");
        assert_checked(&mut editor, &id);
        editor.click(&id);
        assert_eq!(editor.count(), depth + 1);
        assert_eq!(editor.app.world.get::<SceneLayer>(child).unwrap().0, 19);
        editor.history(false);
        assert_eq!(editor.app.world.get::<SceneLayer>(owner).unwrap().0, 12);
        assert_eq!(editor.count(), depth);
    }
}

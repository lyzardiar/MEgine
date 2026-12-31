use super::*;
use crate::{localization_table_ui::{self as tables, Draft, Inspector}, state::FocusPanel};
use std::time::{SystemTime, UNIX_EPOCH};

struct Fixture { path: PathBuf }

impl Fixture {
    fn new() -> Self {
        let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        Self { path: std::env::temp_dir().join(format!("me-localization-csv-{}-{time}.csv", std::process::id())) }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_file(&self.path); }
}

#[test]
fn localization_csv_inspector_import_undo_redo_export_and_template() {
    let file = Fixture::new();
    let asset = file.path.with_extension("loctable.ron");
    let mut state = EditorState::default();
    state.selected_asset = Some(asset.clone());
    state.focus_panel = FocusPanel::Project;
    let mut app = App::default();
    let mut base = Table::new("HUD".into());
    base.add_entry().unwrap().key = "hud.start".into();
    *state.localization_authoring.table.get_mut() = Inspector { path: asset.clone(), draft: Some(Draft::new(base.clone())), ..Default::default() };

    let mut tree = UiTree::new();
    let root = tables::build(&mut tree, &app, &state, &asset, 184.0, 420.0);
    tree.set_root(root);
    tree.compute_layout(184.0, 420.0);
    for id in [IMPORT, EXPORT, TEMPLATE] {
        let node = tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).unwrap();
        assert!(node.computed_rect.height > 0.0 && node.computed_rect.width > 0.0, "{id}");
    }

    let valid = "entry_id,key,comment,fr-FR\n1,hud.play,\"A, B\",Jouer\n,hud.quit,,Quitter\n";
    fs::write(&file.path, valid).unwrap();
    let choose_file = |_| Ok(Some(file.path.clone()));
    assert!(command_with_picker(IMPORT, &mut state, &mut app, choose_file));
    let imported = {
        let inspector = state.localization_authoring.table.borrow();
        let draft = inspector.draft.as_ref().unwrap();
        assert_eq!(draft.applied, base);
        assert_eq!(draft.undo, [base.clone()]);
        assert_eq!(draft.author.entries[0].entry_id, 1);
        assert_eq!(draft.author.entries[0].key, "hud.play");
        assert_eq!(draft.author.entries[1].key, "hud.quit");
        draft.author.clone()
    };
    assert!(!asset.exists());
    assert!(actions::command("Drop_LocTableLocaleCol", &mut state, &mut app));
    assert_eq!(state.localization_authoring.table.borrow().locale.as_deref(), Some("fr-FR"));
    assert!(actions::command("LocTableUndoBtn", &mut state, &mut app));
    fs::write(&file.path, "entry_id,key,en-US\n1,hud.preview,Preview\n2,hud.bad,{0}\n").unwrap();
    assert!(command_with_picker(IMPORT, &mut state, &mut app, choose_file));
    {
        let inspector = state.localization_authoring.table.borrow();
        let draft = inspector.draft.as_ref().unwrap();
        assert!(inspector.error.as_deref().is_some_and(|error| error.contains("CSV line 3")));
        assert_eq!(draft.author, base);
        assert!(draft.undo.is_empty());
        assert_eq!(draft.redo, [imported.clone()]);
    }
    assert!(actions::command("LocTableRedoBtn", &mut state, &mut app));
    assert!(command_with_picker(EXPORT, &mut state, &mut app, choose_file));
    let csv = fs::read(&file.path).unwrap();
    assert_eq!(base.import_csv(&csv).unwrap(), imported);
    assert!(command_with_picker(TEMPLATE, &mut state, &mut app, choose_file));
    assert_eq!(fs::read_to_string(&file.path).unwrap(), "\u{feff}entry_id,key,comment,en-US,fr-FR\r\n");
    assert_eq!(state.localization_authoring.table.borrow().draft.as_ref().unwrap().author, imported);

    assert!(command_with_picker(IMPORT, &mut state, &mut app, |_| Ok(None)));
    assert_eq!(state.localization_authoring.table.borrow().draft.as_ref().unwrap().undo, [base]);
    state.is_playing = true;
    assert!(command_with_picker(IMPORT, &mut state, &mut app, |_| panic!("Import must stay read only during Play")));
}

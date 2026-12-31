use super::*;
use crate::{localization_table_ui::{self as tables, Draft}, state::FocusPanel};
use me_asset::string_table::StringTableIndex;

const ORIGINAL: &str = "urn:uuid:fixture";
const SOURCE_LANG: &str = "en-US";
const TARGET_LANG: &str = "fr-FR";

fn fixture() -> Table {
    let mut table = Table::new("HUD \"&\nMenu".into());
    let first = table.add_entry().unwrap();
    first.key = "hud.play".into();
    first.translations.insert(SOURCE_LANG.into(), "Open <&> \"é\" {who}\r\nNext\t🚀".into());
    first.translations.insert(TARGET_LANG.into(), "Bonjour {who}".into());
    first.translations.insert("es-ES".into(), "Abrir {who}".into());
    first.comment = "Keep & preserve\ntranslator note".into();
    let second = table.add_entry().unwrap();
    second.key = "hud.quit".into();
    second.translations.insert(SOURCE_LANG.into(), "Quit".into());
    let third = table.add_entry().unwrap();
    third.key = "hud.no_source".into();
    third.translations.insert(TARGET_LANG.into(), "À garder".into());
    table
}

fn decode(table: &Table, xml: &str) -> Result<Table, String> {
    codec::import(table, xml.as_bytes(), ORIGINAL, SOURCE_LANG, TARGET_LANG)
}

#[test]
fn localization_xliff_roundtrip_escapes_text_and_distinguishes_missing_targets() {
    let table = fixture();
    let xml = codec::export(&table, ORIGINAL, SOURCE_LANG, TARGET_LANG).unwrap();
    assert!(xml.contains("&lt;&amp;&gt;") && xml.contains("&#13;&#10;") && xml.contains("&#9;"));
    assert!(xml.contains("<note>Keep &amp; preserve&#10;translator note</note>"));
    assert!(!xml.contains("hud.no_source"));
    assert_eq!(decode(&table, &format!("\u{feff}{xml}")).unwrap(), table);
    let with_header = xml.replace("<body>", "<header><tool tool-id=\"fixture\" tool-name=\"Fixture\"/></header><body>");
    assert_eq!(decode(&table, &with_header).unwrap(), table);
    let edited_xml = xml
        .replace("<target>Bonjour {who}</target>", "<target xml:lang=\"fr-FR\"/>")
        .replace("Keep &amp; preserve", "Do not replace the existing note")
        .replace("id=\"2\" resname", "id=\"vendor-key\" resname");
    let imported = decode(&table, &edited_xml).unwrap();
    let mut expected = table.clone();
    expected.entries[0].translations.insert(TARGET_LANG.into(), String::new());
    assert_eq!(imported, expected);
    assert!(!imported.entries[1].translations.contains_key(TARGET_LANG));
    let blank = codec::export(&imported, ORIGINAL, SOURCE_LANG, TARGET_LANG).unwrap();
    assert_eq!(blank.matches("<target></target>").count(), 1);
}

#[test]
fn localization_xliff_rejects_wrong_table_source_repeated_units_and_unsupported_markup() {
    let table = fixture();
    let xml = codec::export(&table, ORIGINAL, SOURCE_LANG, TARGET_LANG).unwrap();
    let edits = [
        ("<body>", "<header><trans-unit id=\"hidden\"/></header><body>", "must appear in the body"),
        (ORIGINAL, "urn:uuid:other", "different String Table"),
        ("version=\"1.2\"", "version=\"2.0\"", "Expected XLIFF 1.2"),
        ("target-language=\"fr-FR\"", "target-language=\"es-ES\"", "selected language pair"),
        ("<source>Quit</source>", "<source>Close</source>", "source differs"),
        ("<source>Quit</source>", "<source><ph id=\"1\"/></source>", "requires plain text"),
        ("id=\"2\" resname", "id=\"1\" resname", "Duplicate XLIFF unit"),
        ("id=\"2\" resname=\"hud.quit\"", "id=\"vendor\" resname=\"hud.play\"", "Duplicate XLIFF entry"),
        ("id=\"2\" resname", "id=\"44\" resname", "Unknown XLIFF entry"),
        ("id=\"2\" resname=\"hud.quit\"", "id=\"2\" resname=\"hud.play\"", "mismatched resname"),
        ("Bonjour {who}", "Bonjour {other}", "placeholders differ"),
        ("Bonjour {who}", "Bonjour {0}", "malformed target placeholder"),
        ("<target>Bonjour {who}</target>", "<target>Bonjour {who}</target><target>Bis {who}</target>", "repeated XLIFF element"),
    ];
    for (from, to, expected) in edits {
        assert!(xml.contains(from), "missing fixture text {from}");
        let error = decode(&table, &xml.replace(from, to)).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
    let dtd = xml.replace("<xliff", "<!DOCTYPE xliff [<!ENTITY payload \"Quit\">]>\n<xliff");
    assert!(decode(&table, &dtd).unwrap_err().contains("Invalid XLIFF XML"));
    let bytes = vec![b' '; codec::MAX_BYTES + 1];
    assert!(codec::import(&table, &bytes, ORIGINAL, SOURCE_LANG, TARGET_LANG).unwrap_err().contains("exceeds"));
    let mut invalid = table.clone();
    invalid.entries[0].comment.push('\0');
    assert!(codec::export(&invalid, ORIGINAL, SOURCE_LANG, TARGET_LANG).unwrap_err().contains("U+0000"));
}

#[test]
fn localization_xliff_inspector_routes_languages_undo_export_and_apply() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base).unwrap();
    let asset = stage.path().join("table.loctable.ron");
    let file = stage.path().join("table.xliff");
    let start = fixture();
    start.save(&asset).unwrap();
    AssetMeta::for_path("table.loctable.ron", ImporterKind::StringTable).write(&asset).unwrap();
    let original = original(&asset).unwrap();
    let mut state = EditorState::default();
    state.selected_asset = Some(asset.clone());
    state.focus_panel = FocusPanel::Project;
    *state.localization_authoring.table.get_mut() = Inspector { path: asset.clone(), locale: Some(TARGET_LANG.into()), draft: Some(Draft::new(start.clone())), ..Default::default() };
    let mut app = App::default();
    let mut tree = UiTree::new();
    let root = tables::build(&mut tree, &app, &state, &asset, 184.0, 420.0);
    tree.set_root(root);
    tree.compute_layout(184.0, 420.0);
    for id in [SOURCE, TARGET, IMPORT, EXPORT] {
        assert!(tree.iter().any(|(_, node)| node.name == id && node.computed_rect.height > 0.0 && node.computed_rect.width > 0.0), "{id}");
    }

    assert!(actions::command(SOURCE, &mut state, &mut app));
    assert_eq!(state.localization_authoring.table.borrow().xliff.source.as_deref(), Some("es-ES"));
    assert!(actions::command(SOURCE, &mut state, &mut app));
    assert!(actions::command(SOURCE, &mut state, &mut app));
    assert_eq!(state.localization_authoring.table.borrow().xliff.source.as_deref(), Some(SOURCE_LANG));
    assert!(actions::command(TARGET, &mut state, &mut app));
    assert_eq!(state.localization_authoring.table.borrow().xliff.target.as_deref(), Some("es-ES"));
    assert!(actions::command(TARGET, &mut state, &mut app));
    let xml = codec::export(&start, &original, SOURCE_LANG, TARGET_LANG).unwrap();
    let choose_file = |_| Ok(Some(file.clone()));
    fs::write(&file, xml.replace("Bonjour {who}", "Salut {someone}")).unwrap();
    assert!(command_with_picker(IMPORT, &mut state, &mut app, choose_file));
    {
        let inspector = state.localization_authoring.table.borrow();
        let draft = inspector.draft.as_ref().unwrap();
        assert_eq!(draft.author, start);
        assert!(draft.undo.is_empty());
        assert!(inspector.error.as_deref().is_some_and(|error| error.contains("placeholders differ")));
    }

    fs::write(&file, xml.replace("Bonjour {who}", "Salut {who}")).unwrap();
    assert!(command_with_picker(IMPORT, &mut state, &mut app, choose_file));
    let mut expected = start.clone();
    expected.entries[0].translations.insert(TARGET_LANG.into(), "Salut {who}".into());
    {
        let inspector = state.localization_authoring.table.borrow();
        let draft = inspector.draft.as_ref().unwrap();
        assert_eq!(draft.author, expected);
        assert_eq!(draft.applied, start);
        assert_eq!(draft.undo, [start.clone()]);
    }
    assert_eq!(StringTableIndex::read("table.loctable.ron", &asset).unwrap().table, start);
    assert!(actions::command("LocTableUndoBtn", &mut state, &mut app));
    assert_eq!(state.localization_authoring.table.borrow().draft.as_ref().unwrap().author, start);
    assert!(actions::command("LocTableRedoBtn", &mut state, &mut app));
    assert!(command_with_picker(EXPORT, &mut state, &mut app, choose_file));
    assert_eq!(codec::import(&start, &fs::read(&file).unwrap(), &original, SOURCE_LANG, TARGET_LANG).unwrap(), expected);
    assert!(command_with_picker(IMPORT, &mut state, &mut app, |_| Ok(None)));
    assert_eq!(state.localization_authoring.table.borrow().draft.as_ref().unwrap().undo, [start]);
    assert!(actions::command("LocTableApplyBtn", &mut state, &mut app));
    assert_eq!(StringTableIndex::read("table.loctable.ron", &asset).unwrap().table, expected);
    state.is_playing = true;
    assert!(command_with_picker(IMPORT, &mut state, &mut app, |_| panic!("Import must stay read only during Play")));
}

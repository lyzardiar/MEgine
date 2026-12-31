use super::StringTableAsset;

#[test]
fn localization_csv_roundtrips_bom_quotes_multiline_text_and_empty_translation() {
    let mut table = StringTableAsset::new("HUD".into());
    let row = table.add_entry().unwrap();
    row.key = "hud.start".into();
    row.comment = "菜单, \"开始\"\nSecond line".into();
    row.translations.insert("en-US".into(), "Use \"Play\", {name}\r\n{{ready}}".into());
    row.translations.insert("zh-CN".into(), String::new());
    let csv = table.export_csv(["fr_fr", "ZH-cn"]).unwrap();
    assert!(csv.starts_with("\u{feff}entry_id,key,comment,en-US,fr-FR,zh-CN\r\n"));
    assert!(csv.contains("\"Use \"\"Play\"\", {name}\r\n{{ready}}\",,\"\"\r\n"));
    assert_eq!(StringTableAsset::new("HUD".into()).import_csv(csv.as_bytes()).unwrap(), table);
    assert_eq!(table.import_csv(csv.as_bytes()).unwrap(), table);
}

#[test]
fn localization_csv_import_merges_by_id_and_key_without_reusing_retired_ids() {
    let mut table = StringTableAsset::new("HUD".into());
    let first = table.add_entry().unwrap();
    first.key = "hud.start".into();
    first.comment = "Keep this".into();
    first.translations.insert("fr".into(), "Démarrer".into());
    table.add_entry().unwrap().key = "hud.stop".into();
    table.add_entry().unwrap();
    table.entries.pop();
    let edited = table.import_csv(b"key,EN_us,entry_id\nhud.play,Play,1\nhud.stop,Stop,\nhud.resume,Resume,\nhud.pause,Pause,4\n").unwrap();
    assert_eq!(edited.entries.iter().map(|entry| (entry.entry_id, entry.key.as_str())).collect::<Vec<_>>(), [(1, "hud.play"), (2, "hud.stop"), (4, "hud.pause"), (5, "hud.resume")]);
    assert_eq!(edited.entries[0].comment, "Keep this");
    assert_eq!(edited.entries[0].translations["fr"], "Démarrer");
    assert_eq!(edited.next_entry_id, 6);
    let swapped = table.import_csv(b"entry_id,key\n1,hud.stop\n2,hud.start\n").unwrap();
    assert_eq!(swapped.entries[0].key, "hud.stop");
    let retired = table.import_csv(b"entry_id,key\n3,hud.retired\n").unwrap_err();
    assert!(retired.contains("CSV line 2") && retired.contains("retired"), "{retired}");
}

#[test]
fn localization_csv_rejects_invalid_rows_and_reports_physical_lines() {
    let table = StringTableAsset::new("HUD".into());
    for (csv, expected) in [
        ("entry_id,key,EN_us,en-US\n", "CSV line 1: Duplicate column en-US"),
        ("entry_id,key,English\n", "CSV line 1: InvalidLocaleTag"),
        ("id,key\n", "CSV line 1: Expected entry_id and key"),
        ("entry_id,key\n1,a\n1,b\n", "CSV line 3: Duplicate entry_id 1"),
        ("entry_id,key\n1,a\n2,a\n", "CSV line 3: Duplicate key"),
        ("entry_id,key,en\n1,a\n", "CSV line 2: Expected 3 fields"),
        ("entry_id,key,en\n1,a,\"Test\nvalue\"\n2,b,{0}\n", "CSV line 4: MalformedPlaceholderSyntax"),
        ("entry_id,key,en\n1,bad key,value\n", "CSV line 2: InvalidEntryKey"),
        ("entry_id,key,en\n1,a,\"missing quote", "CSV line 2: Unclosed quoted field"),
        ("entry_id,key,en\n1,a,\"closed\"extra", "CSV line 2: Expected a comma"),
        ("entry_id,key,en\n1,a,bad\"quote", "CSV line 2: Unexpected quote"),
    ] {
        let error = table.import_csv(csv.as_bytes()).unwrap_err();
        assert!(error.contains(expected), "expected {expected:?}, got {error:?}");
    }
    assert!(table.import_csv(b"entry_id,key,en\n1,a,\xff").unwrap_err().contains("UTF-8"));
    assert_eq!(table.export_csv(["zh_CN", "en"]).unwrap(), "\u{feff}entry_id,key,comment,en,zh-CN\r\n");
    assert!(table.entries.is_empty());
}

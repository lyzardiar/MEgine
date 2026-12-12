//! Production editor input replay for Canvas localization authoring.

use super::{Editor, Result, SCENE_LOCALE, authoring::widget, expect, workspace as ws};
use crate::{controls::{EditorInputController, hover_name}, keyboard::EditorKeyInput, localization_actions as actions, state::EditorState, theme_ext::pk};
use me_app::App;
use me_asset::{AssetMeta, string_table::StringTableIndex};
use me_ecs::Entity;
use me_scene::{LocalizedTextBinding as Binding, LocalizedParamValue as Param};
use me_script::localization_api::LocalizationRuntime;
use me_ui::{PaintOutput, UiTree, WidgetKind, rect_layout::intersect_rect};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::{event::{MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

const SETTINGS: &str = "ProjectSettings/LocalizationSettings.ron";
const QUEST: &str = "assets/tables/UiQuest.loctable.ron";

pub(super) fn verify(project: &Path, output: &Path, report: &mut Value, failures: &mut Vec<String>) -> Result {
    fs::create_dir(project)?;
    crate::headless_canvas::copy_fixture(Path::new(super::FIXTURE), project)?;
    // The frozen fixture has fr-FR. Add a parent translation only in this replay copy.
    let quest = project.join(QUEST);
    let mut table = StringTableIndex::read(QUEST, &quest)?.table;
    let confirm = table.entries.iter_mut().find(|row| row.entry_id == 1).ok_or("fixture confirm entry missing")?;
    confirm.translations.insert("fr".into(), "CONFIRMER (parent)".into());
    me_project::atomic_ron(&quest, &table, true)?;
    let mut editor = Editor::open(project)?;
    let mut input = EditorInputController::default();
    ws::dock(&mut editor, true);
    let mut cases = json!({});
    record(&mut cases, "input", input_field(&mut editor, &mut input, output));
    record(&mut cases, "float", float_fields(&mut editor, &mut input, output));
    let dropdown = (|| -> Result<Value> {
        let owner = editor.entity("LocaleDropdown")?;
        ws::select_inspector_entity(&mut editor, owner);
        let required = ["Pick_DropdownOptLocKey_0", "Btn_DropdownOptLocPing_0", "Btn_DropdownOptLocClear_0"];
        let tree = ws::reveal(&mut editor, &mut input, required[0])?;
        geometry(&tree, &required, &["Pick_DropdownOptLocKey_", "Btn_DropdownOptLoc"], &[])
    })();
    record(&mut cases, "dropdown", dropdown);
    for (level, locale, owner, entry, key) in [
        (1, "zh-CN", "ConfirmLabel", 1, "hud.btn_confirm"),
        (2, "zh-TW", "ConfirmLabel", 1, "hud.btn_confirm"),
        (3, "fr-CA", "ConfirmLabel", 1, "hud.btn_confirm"),
        (4, "fr-FR", "ServerFallbackLabel", 4, "status.server"),
    ] {
        record(&mut cases, &format!("L{level}"), trace(&mut editor, &mut input, output, level, locale, owner, entry, key));
    }
    record(&mut cases, "project", project_routes(&mut editor, &mut input, output));
    record(&mut cases, "settings", settings(&mut editor, &mut input, output));
    for (name, case) in cases.as_object().unwrap() {
        expect(failures, &format!("Localization author route {name}: {}", case["error"].as_str().unwrap_or("see author_routes")), case["pass"] == true);
    }
    report["author_routes"] = cases;
    Ok(())
}

fn record(cases: &mut Value, id: &str, result: Result<Value>) {
    cases[id] = result.unwrap_or_else(|error| json!({"pass": false, "error": error.to_string()}));
}

fn tap(editor: &mut Editor, input: &mut EditorInputController, code: KeyCode) {
    for pressed in [true, false] {
        input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
    }
}

fn type_text(editor: &mut Editor, input: &mut EditorInputController, text: &str) {
    input.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) }, &mut editor.state, &mut editor.app, None);
}

fn click(editor: &mut Editor, input: &mut EditorInputController, id: &str) -> Result<Value> {
    let tree = ws::tree(editor);
    ws::click(editor, input, &tree, id)
}

fn inspector_click(editor: &mut Editor, input: &mut EditorInputController, id: &str) -> Result<Value> {
    let tree = ws::reveal(editor, input, id)?;
    ws::click(editor, input, &tree, id)
}

fn geometry(tree: &UiTree, required: &[&str], prefixes: &[&str], fields: &[&str]) -> Result<Value> {
    let body = ws::rect(tree, "InspectorBody")?;
    let mut nodes = json!({});
    let mut pass = body.width == 200.0;
    for (_, node) in tree.iter() {
        let field = fields.contains(&node.name.as_str());
        let button = required.contains(&node.name.as_str())
            || matches!(node.kind, WidgetKind::Button { .. }) && prefixes.iter().any(|prefix| node.name.starts_with(prefix));
        if !field && !button { continue; }
        let rect = node.computed_rect;
        let ok = rect.x >= body.x && rect.x + rect.width <= body.x + body.width && if field { rect.width >= 56.0 } else { rect.height >= 22.0 };
        pass &= ok;
        nodes[&node.name] = json!({"rect": ws::rect_value(rect), "min_width": field.then_some(56), "min_height": button.then_some(22), "pass": ok});
    }
    let missing = required.iter().chain(fields).filter(|id| nodes[**id].is_null()).collect::<Vec<_>>();
    Ok(json!({"pass": pass && missing.is_empty(), "inspector": ws::rect_value(body), "nodes": nodes, "missing": missing}))
}

fn binding(editor: &Editor, owner: Entity) -> Option<Binding> { editor.app.world.get::<Binding>(owner).cloned() }

fn input_field(editor: &mut Editor, input: &mut EditorInputController, output: &Path) -> Result<Value> {
    let owner = editor.entity("NameInput")?;
    let text = editor.entity("NameInputText")?;
    let placeholder = editor.entity("NameInputPlaceholder")?;
    ws::select_inspector_entity(editor, owner);
    let jump = inspector_click(editor, input, "Btn_InputSelectPlaceholder")?;
    let selected = editor.state.inspected_entity().and_then(|entity| me_scene::scene_record_id(&editor.app.world, entity));
    let previous = binding(editor, placeholder).ok_or("fixture placeholder binding missing")?;
    let mut misplaced = previous.clone();
    misplaced.key = "hud.btn_confirm".into();
    misplaced.entry_id = Some(1);
    editor.app.world.entity_mut(text).insert(misplaced.clone());
    actions::refresh(&mut editor.app);
    ws::select_inspector_entity(editor, owner);
    ws::reveal(editor, input, "Btn_InputMoveLocToPlaceholder")?;
    let frame = "author_input_migration.png";
    let (tree, _) = ws::capture(editor, &output.join(frame))?;
    let geometry = geometry(&tree, &["Btn_InputSelectPlaceholder", "Btn_InputMoveLocToPlaceholder"], &[], &[])?;
    let warning = ws::label_lines(&tree, "InputLocSourceCard::warning");
    let before = editor.transaction_depths();
    let moved = ws::click(editor, input, &tree, "Btn_InputMoveLocToPlaceholder")?;
    let after = editor.transaction_depths();
    let migrated = binding(editor, text).is_none() && binding(editor, placeholder).as_ref() == Some(&misplaced);
    input.modifiers = ModifiersState::CONTROL;
    tap(editor, input, KeyCode::KeyZ);
    input.modifiers = ModifiersState::empty();
    let undone = editor.transaction_depths();
    let restored = binding(editor, text) == Some(misplaced) && binding(editor, placeholder) == Some(previous);
    Ok(json!({"pass": selected == Some(62) && migrated && restored && after == [before[0] + 1, 0] && undone == [before[0], 1] && geometry["pass"] == true,
        "placeholder_stable_id": selected, "jump": jump, "move": moved, "depths": [before, after, undone], "migrated": migrated, "restored": restored,
        "warning": warning, "geometry": geometry, "frame": frame}))
}

fn float_fields(editor: &mut Editor, input: &mut EditorInputController, output: &Path) -> Result<Value> {
    let owner = editor.entity("BonusLabel")?;
    let mut original = binding(editor, owner).ok_or("fixture bonus binding missing")?;
    original.params.insert("bonus".into(), Param::Float { value: 125.5, precision: 2 });
    editor.app.world.entity_mut(owner).insert(original.clone());
    actions::refresh(&mut editor.app);
    ws::select_inspector_entity(editor, owner);
    let fields = ["Input_LocParamVal_bonus", "Input_LocParamPrec_bonus"];
    ws::reveal(editor, input, fields[0])?;
    let frame = "author_float.png";
    let (tree, paint) = ws::capture(editor, &output.join(frame))?;
    let geometry = geometry(&tree, &["Chk_UiTextLocalize", "Pick_UiTextLocTable", "Pick_UiTextLocKey", "Drop_LocParamType_bonus",
        "Btn_LocParamDel_bonus", "Btn_LocParamAddCustom"], &["Btn_UiText", "Btn_Loc"], &fields)?;
    let inspector = ws::rect(&tree, "InspectorBody")?;
    let (value, precision) = (ws::rect(&tree, fields[0])?, ws::rect(&tree, fields[1])?);
    let mut precision_text = json!({"default": precision_display(&tree, &paint, fields[1], "2")?});
    let gap = precision.x - (value.x + value.width);
    let overlap = (-gap).max(0.0);
    let overflow = (inspector.x + 8.0 - value.x).max(0.0) + (precision.x + precision.width - (inspector.x + inspector.width - 8.0)).max(0.0);
    let layout_pass = inspector.width == 200.0 && value.width == 124.0 && precision.width == 56.0 && gap == 4.0 && value.y == precision.y && value.height == precision.height
        && value.x == inspector.x + 8.0 && overlap == 0.0 && overflow == 0.0;
    let mut trials = json!({});
    let mut hits = Vec::new();
    let mut edits_pass = true;
    for (name, field, text, expected) in [
        ("value", fields[0], "132.25", Some((132.25, 2))),
        ("precision_max", fields[1], "6", Some((125.5, 6))),
        ("precision_min", fields[1], "0", Some((125.5, 0))),
        ("precision_above_max", fields[1], "7", None),
        ("precision_below_min", fields[1], "-1", None),
    ] {
        let hit = match click(editor, input, field) {
            Ok(hit) => hit,
            Err(error) => {
                trials[name] = json!({"pass": false, "error": error.to_string()});
                edits_pass = false;
                continue;
            }
        };
        if hits.len() < 2 { hits.push(hit.clone()); }
        let focused = actions::field_value(&editor.state, field, "").1;
        let before = editor.transaction_depths();
        type_text(editor, input, text);
        let staged = actions::field_value(&editor.state, field, "") == (text, true)
            && binding(editor, owner).as_ref() == Some(&original) && editor.transaction_depths() == before;
        tap(editor, input, KeyCode::Enter);
        let after = editor.transaction_depths();
        let mut expected_binding = original.clone();
        if let Some((value, precision)) = expected {
            expected_binding.params.insert("bonus".into(), Param::Float { value, precision });
        }
        let actual = binding(editor, owner);
        let committed = actual.as_ref() == Some(&expected_binding) && after == expected.map_or(before, |_| [before[0] + 1, 0]);
        let edited_frame = (name == "precision_max").then_some("author_float_precision_6.png");
        if let Some(frame) = edited_frame {
            let (tree, paint) = ws::capture(editor, &output.join(frame))?;
            precision_text["max"] = precision_display(&tree, &paint, fields[1], "6")?;
        }
        let undone = expected.map(|_| {
            input.modifiers = ModifiersState::CONTROL;
            tap(editor, input, KeyCode::KeyZ);
            input.modifiers = ModifiersState::empty();
            editor.transaction_depths()
        });
        let restored = binding(editor, owner).as_ref() == Some(&original) && undone.is_none_or(|depths| depths == [before[0], 1]);
        let pass = focused && staged && committed && restored;
        edits_pass &= pass;
        trials[name] = json!({"pass": pass, "hit": hit, "input": text, "focused": focused, "staged": staged, "committed": committed,
            "actual": actual.and_then(|mut binding| binding.params.remove("bonus")), "depths": [Some(before), Some(after), undone],
            "restored": restored, "frame": edited_frame});
    }
    Ok(json!({"pass": geometry["pass"] == true && layout_pass && edits_pass && precision_text["default"]["pass"] == true && precision_text["max"]["pass"] == true,
        "geometry": geometry, "window": ws::SIZE, "layout": {"pass": layout_pass, "inspector": ws::rect_value(inspector),
        "value_width": value.width, "precision_width": precision.width, "gap": gap, "overflow_x": overflow, "overlap_x": overlap},
        "hit": hits, "edits": trials, "precision_text": precision_text, "frame": frame}))
}

fn precision_display(tree: &UiTree, paint: &PaintOutput, id: &str, expected: &str) -> Result<Value> {
    let field = widget(tree, id).ok_or("missing precision input")?;
    let caption = widget(tree, &format!("{id}::caption")).ok_or("missing precision caption")?;
    let (label, _, label_complete) = ws::painted_text(tree, paint, caption)?;
    let (value, glyphs, value_complete) = ws::painted_text(tree, paint, field)?;
    let rect = caption.computed_rect;
    let hit = hover_name(tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    let disjoint = glyphs.iter().all(|&glyph| intersect_rect(rect, glyph).is_none());
    Ok(json!({"pass": label_complete && value_complete && label["text"] == "Prec" && value["text"] == expected && disjoint && hit == id,
        "label": label, "value": value, "disjoint": disjoint, "caption_hit": hit}))
}

fn trace(editor: &mut Editor, input: &mut EditorInputController, output: &Path, level: u8, locale: &str, name: &str, entry: u64, key: &str) -> Result<Value> {
    let mut settings_hits = Vec::new();
    if level == 3 {
        settings_hits = open_settings(editor, input)?;
        settings_hits.push(click(editor, input, "ProjLocSection_0")?);
        settings_hits.push(click(editor, input, "Input_ProjLocAddTag")?);
        type_text(editor, input, locale);
        tap(editor, input, KeyCode::Enter);
        tap(editor, input, KeyCode::Escape);
    }
    crate::localization_preview::sync(&mut editor.state, &mut editor.app.world);
    let index = actions::catalog(&editor.app.world).ok_or("project catalog missing")?.settings.supported_locales.iter().position(|tag| tag == locale).ok_or("locale missing from picker")?;
    let open = click(editor, input, SCENE_LOCALE)?;
    let pick = click(editor, input, &format!("Btn_LocalePick_{index}"))?;
    let owner = editor.entity(name)?;
    ws::select_inspector_entity(editor, owner);
    let resolution = crate::localization_ui::resolution(&editor.app.world, owner).ok_or("trace resolution missing")?;
    let stage = !editor.state.is_playing && actions::locale(&editor.app.world) == locale && resolution.level == level;
    let button = if level == 1 { "Btn_LocTraceOpenEntry" } else { "Btn_LocTraceFillLocale" };
    ws::reveal(editor, input, button)?;
    let frame = format!("author_trace_l{level}.png");
    let (tree, _) = ws::capture(editor, &output.join(&frame))?;
    let geometry_trace = geometry(&tree, &[button], &["Btn_LocTrace"], &[])?;
    let badge = ws::label_lines(&tree, "UiTextLocTraceCard::stage");
    let mut chain = Value::Null;
    if level == 2 {
        let hit = inspector_click(editor, input, "Btn_LocTraceOpenSettings")?;
        let settings_tree = ws::tree(editor);
        let tag = ws::label_lines(&settings_tree, "ProjLocLanguageRow::tag");
        let summary = ws::label_lines(&settings_tree, "ProjLocFallbackSection::summary");
        let landed = widget(&settings_tree, "ProjLocFallbackSection").is_some() && tag == locale && summary == "zh-CN";
        let settings_frame = "author_trace_l2_chain_settings.png";
        ws::capture(editor, &output.join(settings_frame))?;
        chain = json!({"hit": hit, "landed_in_fallback_section": landed, "locale": tag, "chain": summary, "frame": settings_frame});
        tap(editor, input, KeyCode::Escape);
    }
    let hit = inspector_click(editor, input, button)?;
    let cell = format!("LocEntryValueInput_{entry}_{locale}");
    let landed = ws::tree(editor);
    let key_id = format!("LocEntryKeyInput_{entry}");
    let shown_key = widget(&landed, &key_id).and_then(|node| match &node.kind { WidgetKind::TextInput { value, .. } => Some(value.as_str()), _ => None });
    let revealed = editor.state.localization_authoring.table.borrow().reveal;
    let focused = actions::translation_field(&editor.state).is_some_and(|(id, tag, _)| id == entry && tag == locale)
        && widget(&landed, &cell).is_some_and(|node| matches!(node.kind, WidgetKind::TextInput { focused: true, .. }));
    let cell_present = widget(&landed, &cell).is_some();
    let path = editor.state.selected_asset.as_ref().map(|path| editor.state.rel_path(path));
    ws::reveal(editor, input, if level == 1 { &key_id } else { &cell })?;
    let target_frame = format!("author_trace_l{level}_destination.png");
    let (tree, _) = ws::capture(editor, &output.join(&target_frame))?;
    let geometry_target = geometry(&tree, &["LocTableRevertBtn", "LocTableApplyBtn", "LocTableUndoBtn", "LocTableRedoBtn",
        "Drop_LocTableFilter", "Drop_LocTableLocaleCol", "LocTableAddEntryBtn"], &["Btn_LocEntry", "LocTable"], &[])?;
    Ok(json!({"pass": stage && shown_key == Some(key) && revealed == Some(entry) && path.as_deref() == Some(QUEST) && (level == 1 || focused && cell_present)
        && (level != 2 || chain["landed_in_fallback_section"] == true) && geometry_trace["pass"] == true && geometry_target["pass"] == true,
        "open": open, "pick": pick, "fixture_settings_hits": settings_hits, "hit": hit, "chain_settings": chain,
        "badge": badge, "attempts": resolution.attempts, "table": path, "entry_id": revealed, "entry_key": shown_key,
        "cell": cell, "cell_present": cell_present, "cell_focused": focused, "frame": frame, "destination_frame": target_frame,
        "trace_geometry": geometry_trace, "table_geometry": geometry_target}))
}

fn reveal_project_item(
    state: &mut EditorState,
    app: &mut App,
    input: &mut EditorInputController,
    path: &Path,
) -> Result<(UiTree, String)> {
    let index = state.project_items().iter().position(|item| item.path == path)
        .ok_or_else(|| format!("Project item absent: {}", path.display()))?;
    let id = format!("ProjItem_{index}");
    let [width, height] = ws::SIZE.map(|size| size as f32);
    let layout = |state: &EditorState, app: &mut App| crate::workspace::layout_published_workspace(app, state, width, height);
    let mut tree = layout(state, app);
    let mut start_at_top = true;
    loop {
        if let Some(item) = widget(&tree, &id) {
            let rect = item.computed_rect;
            if hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5) == id {
                return Ok((tree, id));
            }
        }

        // Virtualized rows can be absent or have only a clipped edge on screen.
        // Page from the top until the same center used by press() is hittable.
        let grid = ws::rect(&tree, &crate::project_panel::project_grid_id(state))?;
        let before = state.project_scroll;
        let distance = if start_at_top { state.scroll_max.get()[2] } else { -grid.height * 0.5 };
        input.handle_cursor_moved(grid.x + grid.width * 0.5, grid.y + grid.height * 0.5, Some(&tree), state, app);
        input.handle_wheel(MouseScrollDelta::LineDelta(0.0, distance / 66.0), Some(&tree), state, app);
        if !start_at_top && state.project_scroll == before {
            return Err(format!("Project item {} could not be reached by scrolling", path.display()).into());
        }
        start_at_top = false;
        tree = layout(state, app);
    }
}

#[cfg(test)]
#[test]
fn localization_project_replay_reveals_virtualized_asset_before_pointer_press() {
    use me_ui::{DockNode, DockTab, SplitAxis};

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
    fs::create_dir_all(&artifacts).unwrap();
    let project = me_project::StagingDir::new(&artifacts).unwrap();
    let assets = project.path().join("assets");
    fs::create_dir(&assets).unwrap();
    for index in 0..24 {
        fs::write(assets.join(format!("a{index:02}.txt")), b"project row fixture").unwrap();
    }
    let target = assets.join("a23.txt");
    let mut state = EditorState::for_project(project.path().to_path_buf(), assets.clone());
    let mut app = crate::build_editor_shell_app(true);
    let mut input = EditorInputController::default();
    let tab = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
    state.dock.main = DockNode::Split {
        axis: SplitAxis::Vertical,
        ratio: 0.7,
        first: tab("scene_view", "Scene"),
        second: tab("project", "Project"),
    };
    state.project_zoom = 88.0;
    let original = assets.join("a00.txt");
    state.selected_asset = Some(original.clone());

    let [width, height] = ws::SIZE.map(|size| size as f32);
    let initial = crate::workspace::layout_published_workspace(&mut app, &state, width, height);
    assert!(state.scroll_max.get()[2] > 0.0);
    assert!(widget(&initial, "ProjItem_23").is_none());

    let (tree, id) = reveal_project_item(&mut state, &mut app, &mut input, &target).unwrap();
    assert_eq!(id, "ProjItem_23");
    let hit = ws::rect(&tree, &id).unwrap();
    assert_eq!(hover_name(&tree, hit.x + hit.width * 0.5, hit.y + hit.height * 0.5), id);
    assert!(state.project_scroll > 0.0);
    assert_eq!(state.selected_asset.as_ref(), Some(&original));

    input.handle_cursor_moved(hit.x + hit.width * 0.5, hit.y + hit.height * 0.5, Some(&tree), &mut state, &mut app);
    for edge in [winit::event::ElementState::Pressed, winit::event::ElementState::Released] {
        input.handle_mouse_button(MouseButton::Right, edge, &tree, &mut state, &mut app, None);
    }
    assert_eq!(state.selected_asset.as_ref(), Some(&target));
    assert_eq!(state.open_menu, crate::state::OpenMenu::ProjectContext);
}

fn created(editor: &mut Editor, name: &str) -> Result<Value> {
    let path = editor.state.current_dir.join(format!("{name}.loctable.ron"));
    let relative = editor.state.rel_path(&path);
    let source = StringTableIndex::read(&relative, &path)?;
    let meta_exists = fs::metadata(AssetMeta::sidecar_path(&path))?.len() > 0;
    let selected = editor.state.selected_asset.as_ref() == Some(&path);
    let renaming = editor.state.rename_asset_path.as_ref() == Some(&path) && widget(&ws::tree(editor), "ProjRenameInput").is_some();
    Ok(json!({"pass": meta_exists && selected && renaming && source.table.table_name == name && source.table.schema_version == 1
        && source.table.next_entry_id == 1 && source.table.entries.is_empty(), "path": relative, "guid": source.guid.to_string(),
        "selected": selected, "inline_rename": renaming, "meta_nonempty": meta_exists}))
}

fn project_routes(editor: &mut Editor, input: &mut EditorInputController, output: &Path) -> Result<Value> {
    editor.state.current_dir = editor.state.project_root.join("assets/tables");
    editor.state.refresh_assets();
    let plus = click(editor, input, "ProjCreateBtn")?;
    let submenu = click(editor, input, "MenuSub_assets-create-localization")?;
    let plus_frame = "author_project_plus.png";
    ws::capture(editor, &output.join(plus_frame))?;
    let plus_leaf = click(editor, input, "Menu_CreateStringTable")?;
    let first = created(editor, "NewStringTable")?;
    tap(editor, input, KeyCode::Escape);
    let old = editor.state.project_root.join(QUEST);
    let (tree, item) = reveal_project_item(&mut editor.state, &mut editor.app, input, &old)?;
    let right = ws::press(editor, input, &tree, &item, MouseButton::Right)?;
    let create = click(editor, input, "MenuSub_create")?;
    let localization = click(editor, input, "MenuNestedSub_assets-create-localization")?;
    let context_frame = "author_project_context.png";
    ws::capture(editor, &output.join(context_frame))?;
    let context_leaf = click(editor, input, "Menu_CreateStringTable")?;
    let second = created(editor, "NewStringTable 1")?;
    tap(editor, input, KeyCode::Escape);
    let owner = editor.entity("ConfirmLabel")?;
    let before_binding = binding(editor, owner).ok_or("fixture confirm binding missing")?;
    let before = StringTableIndex::read(QUEST, &old)?;
    let old_meta = AssetMeta::sidecar_path(&old);
    let meta = fs::read(&old_meta)?;
    let bytes = fs::read(&old)?;
    let (tree, item) = reveal_project_item(&mut editor.state, &mut editor.app, input, &old)?;
    let select = ws::click(editor, input, &tree, &item)?;
    tap(editor, input, KeyCode::F2);
    let tree = ws::tree(editor);
    let f2 = widget(&tree, "ProjRenameInput").is_some() && editor.state.rename_asset_path.as_ref() == Some(&old);
    let f2_frame = "author_project_f2.png";
    ws::capture(editor, &output.join(f2_frame))?;
    for _ in 0..editor.state.asset_rename_draft.chars().count() { tap(editor, input, KeyCode::Backspace); }
    type_text(editor, input, "UiQuestRenamed");
    tap(editor, input, KeyCode::Enter);
    let renamed = old.with_file_name("UiQuestRenamed.loctable.ron");
    let relative = editor.state.rel_path(&renamed);
    let after = StringTableIndex::read(&relative, &renamed)?;
    let resolved = actions::catalog(&editor.app.world).and_then(|catalog| catalog.entry(before_binding.table.as_ref(), before_binding.entry_id, &before_binding.key));
    let same_binding = binding(editor, owner).as_ref() == Some(&before_binding)
        && resolved.is_some_and(|(source, row)| source.path == relative && row.entry_id == 1 && row.key == "hud.btn_confirm");
    let paired = !old.exists() && !old_meta.exists() && fs::read(&renamed)? == bytes && fs::read(AssetMeta::sidecar_path(&renamed))? == meta;
    Ok(json!({"pass": first["pass"] == true && second["pass"] == true && first["guid"] != second["guid"] && f2 && paired && before.guid == after.guid && same_binding,
        "plus": {"hits": [plus, submenu, plus_leaf], "asset": first, "frame": plus_frame},
        "context": {"hits": [right, create, localization, context_leaf], "asset": second, "frame": context_frame},
        "rename": {"select": select, "inline_rename": f2, "typed": "UiQuestRenamed", "old": QUEST, "new": relative,
        "guid_before": before.guid.to_string(), "guid_after": after.guid.to_string(), "paired": paired, "binding_preserved_and_resolved": same_binding, "frame": f2_frame}}))
}

fn open_settings(editor: &mut Editor, input: &mut EditorInputController) -> Result<Vec<Value>> {
    Ok(vec![click(editor, input, "Menu_Edit")?, click(editor, input, "OpenProjectSettingsBtn")?, click(editor, input, "SettingsCat_Localization")?])
}

fn settings_frame(editor: &mut Editor, output: &Path, name: &str, expected: &str, color: [f32; 4]) -> Result<(UiTree, Value)> {
    let frame = format!("author_settings_{name}.png");
    let (tree, _) = ws::capture(editor, &output.join(&frame))?;
    let badge = widget(&tree, "ProjLocStateBadge").ok_or("settings badge missing")?;
    let text = ws::label_lines(&tree, "ProjLocStateBadge");
    let rect = ws::rect_value(badge.computed_rect);
    let actual_color = badge.style.text_color;
    let pass = text == expected && actual_color == color && rect[2] > 0.0 && rect[3] > 0.0;
    Ok((tree, json!({"pass": pass, "text": text, "color": actual_color, "expected_color": color, "rect": rect, "frame": frame})))
}

fn settings_sync(editor: &mut Editor, output: &Path, name: &str, locale: &str, translation: &str) -> Result<Value> {
    let disk = me_project::localization_settings::ProjectLocalizationSettings::load(&editor.state.project_root)?;
    // Read before building the next live frame so polling cannot hide a missed authoring reload.
    let catalog = actions::catalog(&editor.app.world).ok_or("settings catalog missing")?;
    let matches_disk = catalog.settings == disk;
    let revision = editor.app.world.resource::<LocalizationRuntime>().table_revision;
    let frame = format!("author_settings_sync_{name}.png");
    let (tree, _) = ws::capture(editor, &output.join(&frame))?;
    let caption = ws::label_lines(&tree, "Drop_ProjLocDefault::lbl");
    let confirm = editor.entity("ConfirmLabel")?;
    let active = actions::locale(&editor.app.world);
    let text = me_ui_bridge::canvas_localization::effective_ui_text(&editor.app.world, confirm);
    let pass = matches_disk && disk.default_locale == locale && caption == format!("Default Locale · {locale}") && active == locale && text == Some(translation);
    Ok(json!({"pass": pass, "disk_default": disk.default_locale, "catalog_matches_disk": matches_disk, "revision": revision,
        "settings_caption": caption, "active_locale": active, "canvas_text": text, "frame": frame}))
}

fn settings(editor: &mut Editor, input: &mut EditorInputController, output: &Path) -> Result<Value> {
    let path = editor.state.project_root.join(SETTINGS);
    let original = fs::read(&path)?;
    click(editor, input, SCENE_LOCALE)?;
    click(editor, input, "Btn_LocalePick_Default")?;
    fs::remove_file(&path)?;
    let open = open_settings(editor, input)?;
    let (_, mut legacy) = settings_frame(editor, output, "legacy", "Legacy Default (Unsaved)", pk::INFO)?;
    tap(editor, input, KeyCode::Tab);
    let untouched = !path.exists();
    tap(editor, input, KeyCode::Escape);
    legacy["zero_write"] = json!(untouched && !path.exists() && editor.state.active_modal == crate::state::ActiveModal::None);
    open_settings(editor, input)?;
    legacy["init_hit"] = click(editor, input, "ProjLocInitBtn")?;
    legacy["initialized"] = json!(path.is_file());
    legacy["undo_hit"] = click(editor, input, "ProjLocUndoBtn")?;
    legacy["undo_removed_file"] = json!(!path.exists());
    fs::write(&path, &original)?;
    let (_, mut saved) = settings_frame(editor, output, "saved", "Configured · Saved", pk::OK)?;
    click(editor, input, "ProjLocSection_0")?;
    saved["default_hit"] = click(editor, input, "Drop_ProjLocDefault")?;
    saved["edit_sync"] = settings_sync(editor, output, "edit", "fr-FR", "CONFIRMER")?;
    saved["undo_hit"] = click(editor, input, "ProjLocUndoBtn")?;
    saved["undo_sync"] = settings_sync(editor, output, "undo", "en-US", "CONFIRM ORDER")?;
    click(editor, input, "ProjLocSection_1")?;
    for _ in 0..5 {
        if widget(&ws::tree(editor), "Input_ProjLocChain_zh-CN").is_some() { break; }
        click(editor, input, "ProjLocLocaleNext")?;
    }
    let cycle_input = click(editor, input, "Input_ProjLocChain_zh-CN")?;
    let before_cycle = fs::read(&path)?;
    let before_revision = editor.app.world.resource::<LocalizationRuntime>().table_revision;
    type_text(editor, input, "zh-TW");
    tap(editor, input, KeyCode::Enter);
    let (tree, mut cycle) = settings_frame(editor, output, "cycle", "Fallback Cycle Blocked", pk::ERR)?;
    cycle["input_hit"] = cycle_input;
    cycle["disk_unchanged"] = json!(fs::read(&path)? == before_cycle);
    cycle["catalog_revision"] = json!(editor.app.world.resource::<LocalizationRuntime>().table_revision);
    cycle["catalog_unchanged"] = json!(cycle["catalog_revision"] == before_revision);
    cycle["error"] = json!(ws::label_lines(&tree, "ProjLocStateBadge::editError"));
    let red_edges = tree.iter().filter(|(_, node)| node.name.starts_with("ProjLocFallbackSection::cycleEdge") && node.style.text_color == pk::ERR)
        .filter_map(|(_, node)| super::label_text(node)).collect::<Vec<_>>();
    cycle["red_edges"] = json!(red_edges);
    cycle["pass"] = json!(cycle["pass"] == true && cycle["disk_unchanged"] == true && cycle["catalog_unchanged"] == true && red_edges == ["zh-CN → zh-TW", "zh-TW → zh-CN"]);
    click(editor, input, "ProjLocSection_0")?;
    saved["redo_hit"] = click(editor, input, "ProjLocRedoBtn")?;
    saved["redo_sync"] = settings_sync(editor, output, "redo", "fr-FR", "CONFIRMER")?;
    let corrupt = b"(schema_version: broken";
    fs::write(&path, corrupt)?;
    let (tree, mut quarantined) = settings_frame(editor, output, "quarantined", "Config Error (Quarantined)", pk::ERR)?;
    let detail = ws::label_lines(&tree, "ProjLocStateBadge::detail");
    let location = detail.split_once(':').and_then(|(line, tail)| tail.split_once(':').map(|(column, _)| (line, column)))
        .and_then(|(line, column)| Some([line.parse::<u32>().ok()?, column.parse::<u32>().ok()?]));
    quarantined["detail"] = json!(detail);
    quarantined["line_column"] = json!(location);
    quarantined["writes_locked"] = json!(widget(&tree, "Drop_ProjLocDefault").is_none() && widget(&tree, "Btn_ProjLocTableAdd").is_none());
    quarantined["reload_hit"] = click(editor, input, "ProjLocReloadDiskBtn")?;
    quarantined["reload_preserved_bytes"] = json!(fs::read(&path)? == corrupt);
    quarantined["reset_hit"] = click(editor, input, "ProjLocResetDefaultBtn")?;
    quarantined["reset_saved_default"] = json!(path.is_file()
        && me_project::localization_settings::ProjectLocalizationSettings::load(&editor.state.project_root)? == me_project::localization_settings::ProjectLocalizationSettings::default()
        && widget(&ws::tree(editor), "ProjLocStateBadge::detail").is_none());
    let pass = legacy["pass"] == true && legacy["zero_write"] == true && legacy["initialized"] == true && legacy["undo_removed_file"] == true
        && saved["pass"] == true && saved["edit_sync"]["pass"] == true && saved["undo_sync"]["pass"] == true && saved["redo_sync"]["pass"] == true && cycle["pass"] == true
        && quarantined["pass"] == true && location.is_some() && quarantined["writes_locked"] == true && quarantined["reload_preserved_bytes"] == true
        && quarantined["reset_saved_default"] == true;
    Ok(json!({"pass": pass, "open": open, "legacy": legacy, "saved": saved, "cycle": cycle, "quarantined": quarantined}))
}

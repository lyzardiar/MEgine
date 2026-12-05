use super::{Editor, LARGE, Result, expect};
use crate::{localization_actions as actions, localization_preview, localization_settings_ui, localization_table_ui as table};
use me_project::localization_settings::{PROJECT_LOCALIZATION_REL_PATH, ProjectLocalizationSettings, StartupLocalePolicy, save_user_locale};
use me_scene::{LocalizedParamValue, LocalizedTextBinding, UiDropdown};
use me_script::localization_api::LocalizationRuntime;
use me_ui::{UiStyle, UiTree, WidgetKind};
use me_ui_bridge::canvas_localization::effective_ui_text;
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn verify(editor: &mut Editor, project: &Path, report: &mut Value, failures: &mut Vec<String>) -> Result {
    table_roundtrip(editor, project, report, failures)?;
    scene_transactions(editor, report, failures)?;
    dirty_preview(editor, report, failures)?;
    narrow_inspector(editor, project, report, failures)?;
    preference(editor, project, report, failures)?;
    Ok(())
}

fn dirty_preview(editor: &mut Editor, report: &mut Value, failures: &mut Vec<String>) -> Result {
    let before = editor.transaction_depths();
    let dirty = editor.state.scene_dirty;
    editor.locale(&["zh-CN"])?;
    let switched = editor.observe(LARGE, None)?;
    let pass = dirty && before[0] > 0 && before[1] > 0 && editor.state.scene_dirty
        && editor.transaction_depths() == before && switched["active"] == "zh-CN";
    expect(failures, "UE-LC-05 preview preserves dirty state and both transaction stacks", pass);
    report["UE-LC-05-dirty-preview"] = json!({"pass": pass, "undo_redo": before});
    editor.locale(&["en-US"])?;
    Ok(())
}

fn table_roundtrip(editor: &mut Editor, project: &Path, report: &mut Value, failures: &mut Vec<String>) -> Result {
    let path = project.join("assets/tables/UiQuest.loctable.ron");
    let old = fs::read(&path)?;
    let mut tree = UiTree::new();
    editor.state.selected_asset = Some(path.clone());
    editor.state.focus_panel = crate::state::FocusPanel::Project;
    table::build(&mut tree, &editor.app, &editor.state, &path, 184.0, 420.0);
    actions::command("LocTableAddEntryBtn", &mut editor.state, &mut editor.app);
    table::field("LocEntryKeyInput_6", "hud.temp_btn", &mut editor.state);
    table::field("LocEntryValueInput_6_en-US", "RETRY", &mut editor.state);
    actions::command("LocTableApplyBtn", &mut editor.state, &mut editor.app);
    let label = editor.entity("ConfirmLabel")?;
    let reference = actions::catalog(&editor.app.world).and_then(|catalog| catalog.settings.tables.first()).cloned().ok_or("missing fixture table")?;
    actions::select_entry(&mut editor.state, &mut editor.app, label, None, Some(reference), 6, "hud.temp_btn".into());
    editor.locale(&["en-US"])?;
    editor.observe(LARGE, None)?;
    let is_retry = |editor: &Editor| effective_ui_text(&editor.app.world, label) == Some("RETRY");
    let first = is_retry(editor);
    editor.state.scene_dirty = false;
    table::field("LocEntryKeyInput_6", "hud.retry_v2", &mut editor.state);
    actions::command("LocTableApplyBtn", &mut editor.state, &mut editor.app);
    editor.observe(LARGE, None)?;
    let rename = first && is_retry(editor) && editor.app.world.get::<LocalizedTextBinding>(label).is_some_and(|binding| binding.entry_id == Some(6))
        && !editor.state.scene_dirty && fs::read(&path)? != old;
    expect(failures, "UE-LC-01 table hot reload preserves stable binding on rename", rename);
    let saved = fs::read(&path)?;
    let mut rejected = true;
    for invalid in ["bad key", "quest.desc"] {
        table::field("LocEntryKeyInput_6", invalid, &mut editor.state);
        actions::command("LocTableApplyBtn", &mut editor.state, &mut editor.app);
        rejected &= fs::read(&path)? == saved;
        actions::command("LocTableRevertBtn", &mut editor.state, &mut editor.app);
    }
    for invalid in ["{0}", "{gold"] {
        table::field("LocEntryValueInput_6_en-US", invalid, &mut editor.state);
        actions::command("LocTableApplyBtn", &mut editor.state, &mut editor.app);
        rejected &= fs::read(&path)? == saved;
        actions::command("LocTableRevertBtn", &mut editor.state, &mut editor.app);
    }
    expect(failures, "UE-LC-02 invalid drafts leave disk untouched", rejected);
    report["UE-LC-01"] = json!(rename);
    report["UE-LC-02"] = json!(rejected);
    Ok(())
}

fn scene_transactions(editor: &mut Editor, report: &mut Value, failures: &mut Vec<String>) -> Result {
    editor.state.selected_asset = None;
    let missing = editor.entity("MissingKeyLabel")?;
    editor.state.select_entity(Some(missing), &editor.app);
    let [before, _] = editor.transaction_depths();
    actions::command("Btn_LocCreateMissingEntry", &mut editor.state, &mut editor.app);
    editor.observe(LARGE, None)?;
    let new_entry = editor.app.world.get::<LocalizedTextBinding>(missing).and_then(|binding| binding.entry_id);
    let created = new_entry.is_some() && editor.transaction_depths()[0] == before + 1
        && effective_ui_text(&editor.app.world, missing) == Some("Missing key");
    let undo = editor.state.undo(&mut editor.app).is_some()
        && editor.app.world.get::<LocalizedTextBinding>(missing).is_some_and(|binding| binding.entry_id.is_none());
    expect(failures, "UE-LC-03 missing key creation and single scene undo", created && undo);
    let bonus = editor.entity("BonusLabel")?;
    editor.state.select_entity(Some(bonus), &editor.app);
    let before = editor.transaction_depths()[0];
    actions::command("Btn_LocParamFillAll", &mut editor.state, &mut editor.app);
    actions::command("Btn_LocParamFillAll", &mut editor.state, &mut editor.app);
    editor.observe(LARGE, None)?;
    let filled = editor.transaction_depths()[0] == before + 1
        && effective_ui_text(&editor.app.world, bonus).is_some_and(|text| !text.contains("{bonus}"));
    let undo = editor.state.undo(&mut editor.app).is_some();
    editor.observe(LARGE, None)?;
    let restored = effective_ui_text(&editor.app.world, bonus).is_some_and(|text| text.contains("{bonus}"));
    let redo = editor.state.redo(&mut editor.app).is_some();
    editor.observe(LARGE, None)?;
    let replayed = effective_ui_text(&editor.app.world, bonus).is_some_and(|text| !text.contains("{bonus}"));
    let content = editor.entity("Content")?;
    editor.state.select_entity(Some(content), &editor.app);
    let binding = |editor: &Editor| editor.app.world.get::<LocalizedTextBinding>(content).and_then(|value| value.params.get("gold")).cloned();
    let start = editor.transaction_depths()[0];
    let original = binding(editor);
    let begin = |editor: &Editor| actions::ParamDrag::begin(&editor.state, &editor.app, "Input_LocParamVal_gold", 0.0).ok_or("missing numeric field");
    let drag = begin(editor)?;
    drag.update(&mut editor.app, 24.0);
    drag.finish(&mut editor.state, &mut editor.app, None);
    let canceled = binding(editor) == original && editor.transaction_depths()[0] == start;
    let drag = begin(editor)?;
    drag.update(&mut editor.app, 12.0);
    drag.update(&mut editor.app, 24.0);
    drag.finish(&mut editor.state, &mut editor.app, Some(24.0));
    let committed = binding(editor) == Some(LocalizedParamValue::Int(128)) && editor.transaction_depths()[0] == start + 1;
    let reverted = editor.state.undo(&mut editor.app).is_some() && binding(editor) == original;
    let start = editor.transaction_depths()[0];
    actions::command("Chk_UiTextLocalize", &mut editor.state, &mut editor.app);
    let toggled = editor.transaction_depths()[0] == start + 1 && editor.app.world.get::<LocalizedTextBinding>(content).is_some_and(|value| !value.enabled);
    let toggle_undo = editor.state.undo(&mut editor.app).is_some() && editor.app.world.get::<LocalizedTextBinding>(content).is_some_and(|value| value.enabled);
    let dropdown = editor.entity("LocaleDropdown")?;
    let original = editor.app.world.get::<UiDropdown>(dropdown).and_then(|value| value.options.first()).map(|value| value.localization_key.clone());
    let start = editor.transaction_depths()[0];
    actions::apply_dropdown(&mut editor.state, &mut editor.app, dropdown, 0, "hud.btn_confirm".into());
    actions::apply_dropdown(&mut editor.state, &mut editor.app, dropdown, 0, "hud.btn_confirm".into());
    let dropdown_commit = editor.transaction_depths()[0] == start + 1;
    let dropdown_undo = editor.state.undo(&mut editor.app).is_some() && editor.app.world.get::<UiDropdown>(dropdown).and_then(|value| value.options.first()).map(|value| value.localization_key.clone()) == original;
    expect(failures, "UE-LC-04 parameter fill, scrub, cancellation, toggle and Dropdown undo", filled && undo && restored && redo && replayed && canceled && committed && reverted && toggled && toggle_undo && dropdown_commit && dropdown_undo);
    report["UE-LC-03"] = json!({"created": created, "undo": new_entry.is_some() && editor.app.world.get::<LocalizedTextBinding>(missing).is_some_and(|binding| binding.entry_id.is_none())});
    report["UE-LC-04"] = json!({"filled": filled, "undo": undo && restored, "redo": redo && replayed, "scrub_commit": committed, "scrub_cancel": canceled, "scrub_undo": reverted, "toggle_undo": toggled && toggle_undo, "dropdown_single_edit_and_undo": dropdown_commit && dropdown_undo});
    Ok(())
}

fn narrow_inspector(editor: &mut Editor, project: &Path, report: &mut Value, failures: &mut Vec<String>) -> Result {
    let mut tree = UiTree::new();
    let path = project.join("assets/tables/UiQuest.loctable.ron");
    editor.state.selected_asset = Some(path.clone());
    editor.state.focus_panel = crate::state::FocusPanel::Project;
    editor.state.insp_scroll = 0.0;
    table::command("LocTablePrevBtn", &mut editor.state, &mut editor.app);
    let root = table::build(&mut tree, &editor.app, &editor.state, &path, 200.0, 640.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 640.0);
    let table_geometry = check_geometry(&tree, &["LocTableAddEntryBtn", "LocEntryKeyInput_1", "Btn_LocEntryDelete_1", "Drop_LocTableFilter"]);
    let mut tree = UiTree::new();
    let root = tree.spawn("LocalizationInspectorTest", WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(640.0), padding: 8.0, ..Default::default() });
    tree.set_root(root);
    let content = editor.entity("Content")?;
    crate::localization_ui::text_binding(&mut tree, &editor.app, &editor.state, root, content);
    let dropdown = editor.entity("LocaleDropdown")?;
    let option = editor.app.world.get::<UiDropdown>(dropdown).and_then(|value| value.options.first()).ok_or("missing fixture dropdown option")?;
    crate::localization_ui::dropdown(&mut tree, &editor.app, &editor.state, root, dropdown, 0, option);
    tree.compute_layout(200.0, 640.0);
    let controls_geometry = check_geometry(&tree, &["Chk_UiTextLocalize", "Pick_UiTextLocTable", "Pick_UiTextLocKey", "Input_LocParamVal_gold", "Pick_DropdownOptLocKey_0"]);
    expect(failures, "UE-LC-06 200px table and localization controls geometry", table_geometry && controls_geometry);
    report["UE-LC-06-inspector"] = json!({"table": table_geometry, "bindings": controls_geometry});
    editor.state.selected_asset = None;
    Ok(())
}

fn check_geometry(tree: &UiTree, buttons: &[&str]) -> bool {
    let interactive = tree.iter().filter(|(_, node)| matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::TextInput { .. })).map(|(_, node)| node.computed_rect).collect::<Vec<_>>();
    let disjoint = interactive.iter().enumerate().all(|(index, a)| interactive[index + 1..].iter().all(|b| {
        (a.x + a.width).min(b.x + b.width) - a.x.max(b.x) <= 0.01 || (a.y + a.height).min(b.y + b.height) - a.y.max(b.y) <= 0.01
    }));
    disjoint && tree.iter().all(|(_, node)| {
        let rect = node.computed_rect;
        rect.x >= -0.01 && rect.x + rect.width <= 200.01
            && (rect.width <= 0.0 || rect.width > 4.0 || node.style.fill_color[3] == 0.0 || node.style.corner_radius == 0.0)
            && (!matches!(node.kind, WidgetKind::Button { .. }) || node.children.iter().all(|&id| tree.get(id).is_some_and(|child| child.name.contains("::"))))
    }) && buttons.iter().all(|name| {
        let Some(rect) = crate::workspace::find_rect(tree, name) else { return false; };
        rect.width > 4.0 && rect.height >= 22.0 && tree.hit_test(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0).and_then(|id| tree.get(id))
            .is_some_and(|node| node.name.split("::").next() == Some(*name))
    })
}

fn preference(editor: &mut Editor, project: &Path, report: &mut Value, failures: &mut Vec<String>) -> Result {
    let path = project.join(PROJECT_LOCALIZATION_REL_PATH);
    let settings = ProjectLocalizationSettings::load(project)?;
    let original = fs::read(&path)?;
    fs::remove_file(&path)?;
    localization_preview::sync(&mut editor.state, &mut editor.app.world);
    localization_settings_ui::open(&mut editor.state);
    let old_project = !path.exists();
    editor.state.active_modal = crate::state::ActiveModal::None;
    let mut saved_policy = settings;
    saved_policy.startup_policy = StartupLocalePolicy::SavedUserPreferenceOrDefault;
    saved_policy.save(project)?;
    save_user_locale(project, "zh-CN")?;
    let user_path = project.join("Save/localization_user.ron");
    let preference = fs::read(&user_path)?;
    let config = fs::read(&path)?;
    editor.state.enter_play_mode(&mut editor.app);
    let startup = editor.app.world.resource::<LocalizationRuntime>().active_locale() == "zh-CN";
    editor.locale(&["fr-FR"])?;
    editor.observe(LARGE, None)?;
    editor.state.exit_play_mode(&mut editor.app);
    let untouched = fs::read(&user_path)? == preference && fs::read(&path)? == config;
    fs::write(&path, original)?;
    expect(failures, "UE-LC-05 absent settings and saved preference isolation", old_project && startup && untouched);
    report["UE-LC-05"] = json!({"old_project_no_file": old_project, "saved_policy_startup": startup, "editor_play_preserved_files": untouched});
    Ok(())
}

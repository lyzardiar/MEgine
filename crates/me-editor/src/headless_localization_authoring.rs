use super::{Editor, LARGE, Result, expect};
use crate::{localization_actions as actions, localization_preview, localization_settings_ui, localization_table_ui as table};
use me_project::localization_settings::{PROJECT_LOCALIZATION_REL_PATH, ProjectLocalizationSettings, StartupLocalePolicy, save_user_locale};
use me_scene::{LocalizedTextBinding, RuntimeCanvasEntityBinding, UiDropdown, UiImage};
use me_script::localization_api::LocalizationRuntime;
use me_ui::{DockNode, DockTab, SplitAxis, UiNodeId, UiRect, UiTree, WidgetKind};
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
    editor.locale(&["en-US"])?;
    editor.observe(LARGE, None)?;
    editor.scroll_quest(-30.0)?;
    let original = editor.observe(LARGE, None)?;
    let before = editor.transaction_depths()[0];
    actions::select_entry(&mut editor.state, &mut editor.app, label, None, Some(reference.clone()), 6, "hud.temp_btn".into());
    actions::select_entry(&mut editor.state, &mut editor.app, label, None, Some(reference), 6, "hud.temp_btn".into());
    let picked = editor.observe(LARGE, None)?;
    let single = editor.transaction_depths() == [before + 1, 0];
    let picker_cycle = if single { history_cycle(editor, &original, &picked)? } else { Value::Null };
    let picker = single && picked["button"] == "RETRY" && picked["button_size"] != original["button_size"]
        && super::near(&original["top"], 75.0) && super::near(&picked["top"], 75.0) && cycle_pass(&picker_cycle);
    editor.scroll_quest(30.0)?;
    expect(failures, "UE-LC-04 picker single edit, duplicate no-op and Undo/Redo same-frame geometry", picker);
    report["UE-LC-04-picker"] = json!({"single_and_duplicate_noop": single, "pass": picker, "cycle": picker_cycle});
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
    let build = |editor: &Editor| {
        let mut tree = UiTree::new();
        let root = table::build(&mut tree, &editor.app, &editor.state, &path, 200.0, 640.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 640.0);
        tree
    };
    let clean = build(editor);
    let mut cases = serde_json::Map::new();
    for (name, field, invalid, warning) in [
        ("space_key", "LocEntryKeyInput_6", "bad key", "LocEntry_6::keyError"),
        ("duplicate_key", "LocEntryKeyInput_6", "quest.desc", "LocEntry_6::keyError"),
        ("positional_parameter", "LocEntryValueInput_6_en-US", "{0}", "LocEntrySyntaxErr_6"),
        ("unclosed_parameter", "LocEntryValueInput_6_en-US", "{gold", "LocEntrySyntaxErr_6"),
    ] {
        table::field(field, invalid, &mut editor.state);
        let bad = build(editor);
        let red = widget(&bad, field).is_some_and(|node| node.style.border_color == crate::theme_ext::pk::ERR);
        let warned = widget(&bad, warning).is_some() && widget(&bad, "LocTableHeader::validation").is_some();
        let disabled = widget(&bad, "LocTableApplyBtn").is_some_and(|node| node.kind == WidgetKind::Panel)
            && widget(&bad, "LocTableApplyBtn::lbl").is_some_and(|node| node.style.text_color == crate::theme_ext::pk::MUTED);
        actions::command("LocTableApplyBtn", &mut editor.state, &mut editor.app);
        let unchanged = fs::read(&path)? == saved;
        actions::command("LocTableRevertBtn", &mut editor.state, &mut editor.app);
        let reverted = build(editor);
        let restored = widget(&clean, field).zip(widget(&reverted, field)).is_some_and(|(old, new)| {
            old.kind == new.kind && old.style.border_color == new.style.border_color
        }) && [warning, "LocTableHeader::validation", "LocTableHeader::error"].into_iter().all(|id| widget(&reverted, id).is_none());
        let pass = red && warned && disabled && unchanged && restored;
        expect(failures, &format!("UE-LC-02 {name}: field, Apply, disk and Revert"), pass);
        cases.insert(name.into(), json!({"red": red, "warning": warned, "apply_disabled": disabled, "disk_unchanged": unchanged, "reverted": restored}));
    }
    report["UE-LC-01"] = json!(rename);
    report["UE-LC-02"] = Value::Object(cases);
    Ok(())
}

pub(super) fn widget<'a>(tree: &'a UiTree, name: &str) -> Option<&'a me_ui::UiNode> {
    tree.iter().find_map(|(_, node)| (node.name == name).then_some(node))
}

fn frame_values(frame: &Value) -> Value {
    let keys = ["button", "button_size", "quest", "quest_lines", "quest_height", "overflow", "top", "normalized_y", "bonus", "dropdown"];
    Value::Object(keys.into_iter().map(|key| (key.to_owned(), frame[key].clone())).collect())
}

fn history_cycle(editor: &mut Editor, original: &Value, changed: &Value) -> Result<Value> {
    let [undo, redo] = editor.transaction_depths();
    let undo_ok = editor.state.undo(&mut editor.app).is_some() && editor.transaction_depths() == [undo.saturating_sub(1), redo + 1];
    let restored = frame_values(&editor.observe(LARGE, None)?);
    let redo_ok = editor.state.redo(&mut editor.app).is_some() && editor.transaction_depths() == [undo, redo];
    let replayed = frame_values(&editor.observe(LARGE, None)?);
    let original = frame_values(original);
    let changed = frame_values(changed);
    Ok(json!({"undo": undo_ok && restored == original, "redo": redo_ok && replayed == changed,
        "before": original, "commit": changed, "after_undo": restored, "after_redo": replayed}))
}

fn cycle_pass(cycle: &Value) -> bool { cycle["undo"] == true && cycle["redo"] == true }

fn missing_scope(editor: &Editor, owner: me_ecs::Entity) -> Value {
    let mut tree = UiTree::new();
    let root = tree.spawn("MissingScope", WidgetKind::Panel, Default::default());
    crate::localization_ui::text_binding(&mut tree, &editor.app, &editor.state, root, owner);
    let text = tree.iter().filter_map(|(_, node)| {
        (node.name == "UiTextMissingKeyCard::scope" || node.name.starts_with("UiTextMissingKeyCard::table"))
            .then(|| super::label_text(node)).flatten()
    }).collect::<Vec<_>>();
    let actions = if widget(&tree, "UiTextBrokenTableCard").is_some() { &["Btn_LocRelinkTable", "Btn_LocUseAutoTables"][..] }
        else { &["Btn_LocRelinkExistingKey", "Btn_LocCreateMissingEntry", "Btn_LocOpenTargetTable"][..] };
    let repair = actions.iter().all(|id| widget(&tree, id).is_some_and(|node| matches!(node.kind, WidgetKind::Button { .. })));
    let strip = widget(&tree, "UiTextMissingKeyCard::bar").is_some_and(|node| node.style.width == Some(2.0) && node.style.corner_radius == 0.0);
    json!({"text": text, "repair": repair, "square_strip": strip})
}

fn scene_transactions(editor: &mut Editor, report: &mut Value, failures: &mut Vec<String>) -> Result {
    editor.state.selected_asset = None;
    let missing = editor.entity("MissingKeyLabel")?;
    editor.state.select_entity(Some(missing), &editor.app);
    editor.observe(LARGE, None)?;
    let badge = |editor: &Editor, label| {
        let mut tree = UiTree::new();
        let root = tree.spawn("MissingKeyBadge", WidgetKind::Panel, Default::default());
        crate::localization_ui::hierarchy_badge(&mut tree, root, "MissingKeyBadge", &editor.app.world, missing, false);
        tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == label))
    };
    let badge_missing = badge(editor, "!Loc");
    let scope = missing_scope(editor, missing);
    let original = editor.app.world.get::<LocalizedTextBinding>(missing).cloned().ok_or("missing fixture binding")?;
    let mut specified = original.clone();
    let mut reference = actions::catalog(&editor.app.world).ok_or("missing fixture catalog")?.settings.tables[1].clone();
    reference.path = "assets/tables/OldControls.loctable.ron".into();
    specified.table = Some(reference);
    *editor.app.world.get_mut::<LocalizedTextBinding>(missing).unwrap() = specified;
    let explicit_scope = missing_scope(editor, missing);
    editor.app.world.get_mut::<LocalizedTextBinding>(missing).unwrap().table.as_mut().unwrap().guid = None;
    let broken_scope = missing_scope(editor, missing);
    let mut untranslated = original.clone();
    untranslated.key = "hud.btn_confirm".into();
    *editor.app.world.get_mut::<LocalizedTextBinding>(missing).unwrap() = untranslated;
    let runtime = editor.app.world.remove_resource::<LocalizationRuntime>().ok_or("missing fixture runtime")?;
    let mut catalog = (*runtime.catalog).clone();
    catalog.settings.default_locale = "de-DE".into();
    catalog.settings.supported_locales = vec!["de-DE".into()];
    editor.app.world.insert_resource(LocalizationRuntime::new(catalog, None));
    let untranslated_scope = missing_scope(editor, missing);
    editor.app.world.insert_resource(runtime);
    *editor.app.world.get_mut::<LocalizedTextBinding>(missing).unwrap() = original;
    let scope_pass = scope["text"] == json!(["Searched: Project table order", "1. UiQuest", "2. Controls"])
        && explicit_scope["text"] == json!(["Searched: Specified table", "1. Controls"])
        && broken_scope["text"] == json!(["Searched: Specified table", "1. Missing: assets/tables/OldControls.loctable.ron"])
        && untranslated_scope["text"] == json!(["Searched: Project table order", "1. UiQuest"])
        && [&scope, &explicit_scope, &broken_scope, &untranslated_scope].into_iter().all(|case| case["repair"] == true && case["square_strip"] == true);
    expect(failures, "UE-LC-03 L5 project, specified, broken and untranslated lookup scope", scope_pass);
    let [before, _] = editor.transaction_depths();
    actions::command("Btn_LocRelinkExistingKey", &mut editor.state, &mut editor.app);
    let picking = editor.state.localization_authoring.picker.is_some();
    actions::command("LocPickerChoice_0", &mut editor.state, &mut editor.app);
    let relinked = picking && editor.transaction_depths()[0] == before + 1
        && crate::localization_ui::resolution(&editor.app.world, missing).is_some_and(|result| (1..=4).contains(&result.level))
        && editor.state.undo(&mut editor.app).is_some();
    expect(failures, "UE-LC-03 L5 pick existing key and undo", relinked);
    actions::command("Btn_LocCreateMissingEntry", &mut editor.state, &mut editor.app);
    editor.observe(LARGE, None)?;
    let new_entry = editor.app.world.get::<LocalizedTextBinding>(missing).and_then(|binding| binding.entry_id);
    let badge_cleared = !badge(editor, "!Loc") && badge(editor, "Loc");
    let created = new_entry.is_some() && editor.transaction_depths()[0] == before + 1
        && effective_ui_text(&editor.app.world, missing) == Some("Missing key");
    let undo = editor.state.undo(&mut editor.app).is_some()
        && editor.app.world.get::<LocalizedTextBinding>(missing).is_some_and(|binding| binding.entry_id.is_none());
    expect(failures, "UE-LC-03 missing key creation, cleared badge and single scene undo", badge_missing && badge_cleared && created && undo);
    report["UE-LC-03"] = json!({"created": created, "undo": undo, "missing_badge_before": badge_missing, "missing_badge_cleared": badge_cleared,
        "relinked": relinked, "scope_pass": scope_pass, "project_scope": scope, "specified_scope": explicit_scope,
        "broken_scope": broken_scope, "untranslated_scope": untranslated_scope});

    let mut cases = serde_json::Map::new();
    for (name, entity) in [("fill_all", "BonusLabel"), ("numeric_drag", "Content"), ("toggle", "Content"), ("dropdown", "LocaleDropdown")] {
        let owner = editor.entity(entity)?;
        editor.state.select_entity(Some(owner), &editor.app);
        let original = editor.observe(LARGE, None)?;
        let before = editor.transaction_depths();
        let mut cancel = true;
        match name {
            "fill_all" => {
                actions::command("Btn_LocParamFillAll", &mut editor.state, &mut editor.app);
                actions::command("Btn_LocParamFillAll", &mut editor.state, &mut editor.app);
            }
            "numeric_drag" => {
                let begin = |editor: &Editor| actions::ParamDrag::begin(&editor.state, &editor.app, "Input_LocParamVal_gold", 0.0).ok_or("missing numeric field");
                let drag = begin(editor)?;
                drag.update(&mut editor.app, 24.0);
                drag.finish(&mut editor.state, &mut editor.app, None);
                cancel = editor.transaction_depths() == before && frame_values(&editor.observe(LARGE, None)?) == frame_values(&original);
                let drag = begin(editor)?;
                drag.update(&mut editor.app, 12.0);
                drag.update(&mut editor.app, 24.0);
                drag.finish(&mut editor.state, &mut editor.app, Some(24.0));
            }
            "toggle" => { actions::command("Chk_UiTextLocalize", &mut editor.state, &mut editor.app); }
            "dropdown" => {
                actions::apply_dropdown(&mut editor.state, &mut editor.app, owner, 0, "hud.btn_confirm".into());
                actions::apply_dropdown(&mut editor.state, &mut editor.app, owner, 0, "hud.btn_confirm".into());
            }
            _ => unreachable!(),
        }
        let changed = editor.observe(LARGE, None)?;
        let changed_ok = match name {
            "fill_all" => changed["bonus"].as_str().is_some_and(|text| !text.contains("{bonus}")),
            "numeric_drag" => changed["quest"].as_str().is_some_and(|text| text.contains("128")),
            "toggle" => changed["quest"] == "Quest description" && changed["overflow"] == 0.0 && changed["top"] == 0.0,
            "dropdown" => changed["dropdown"][0] == "RETRY" || changed["dropdown"][0] == "CONFIRM ORDER",
            _ => unreachable!(),
        };
        let single = editor.transaction_depths() == [before[0] + 1, 0];
        let cycle = if single { history_cycle(editor, &original, &changed)? } else { Value::Null };
        let pass = single && cancel && changed_ok && cycle_pass(&cycle);
        expect(failures, &format!("UE-LC-04 {name} single transaction and same-frame Undo/Redo"), pass);
        cases.insert(name.into(), json!({"single": single, "cancel_preserved_frame": cancel, "changed": changed_ok, "cycle": cycle}));
        if single { editor.state.undo(&mut editor.app); }
    }
    report["UE-LC-04"] = Value::Object(cases);
    Ok(())
}

fn narrow_inspector(editor: &mut Editor, project: &Path, report: &mut Value, failures: &mut Vec<String>) -> Result {
    const WINDOW: [f32; 2] = [880.0, 640.0];
    const CAPTION_ACTIONS: [&str; 2] = ["Btn_DropdownCaptionImagePing", "Btn_DropdownCaptionImageClear"];
    let tabs = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
    let dock = editor.state.dock.clone();
    let activity = editor.state.show_activity_bar;
    editor.state.show_activity_bar = false;
    editor.state.dock.maximized = None;
    editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (WINDOW[0] - crate::dock_host::DOCK_SPLIT_PX - 200.0 + 0.25) / (WINDOW[0] - crate::dock_host::DOCK_SPLIT_PX),
        first: tabs("game_view", "Game"), second: tabs("inspector", "Inspector") };
    let build = |editor: &mut Editor| crate::workspace::build_live_editor_ui_tree(&mut editor.app, &editor.state, WINDOW[0], WINDOW[1]);
    let mut layouts = serde_json::Map::new();
    for (name, roots, required, bound) in [
        ("StringTable", &["StringTableInspector"][..], "LocTableAddEntryBtn", false),
        ("Content", &["Fold_UiText", "Fold_UiTextBody"][..], "Pick_UiTextLocKey", false),
        ("LocaleDropdown", &["Fold_UiDropdown", "Fold_UiDropdown::Body"][..], "Pick_DropdownOptLocKey_0", false),
        ("LocaleDropdown", &["Fold_UiDropdown", "Fold_UiDropdown::Body"][..], "Pick_DropdownOptLocKey_0", true),
    ] {
        if name == "StringTable" {
            editor.state.selected_asset = Some(project.join("assets/tables/UiQuest.loctable.ron"));
            editor.state.focus_panel = crate::state::FocusPanel::Project;
            table::command("LocTablePrevBtn", &mut editor.state, &mut editor.app);
        } else {
            editor.state.selected_asset = None;
            let entity = editor.entity(name)?;
            editor.state.select_entity(Some(entity), &editor.app);
            editor.state.focus_panel = crate::state::FocusPanel::Inspector;
        }
        let temporary_binding = if bound {
            let owner = editor.entity(name)?;
            let caption = editor.entity("DropdownCaption")?;
            editor.app.world.entity_mut(caption).insert(UiImage::default());
            let mut dropdown = editor.app.world.get_mut::<UiDropdown>(owner).ok_or("fixture missing dropdown")?;
            let original = std::mem::replace(&mut dropdown.caption_image, RuntimeCanvasEntityBinding::bind(caption));
            Some((owner, caption, original))
        } else { None };
        editor.state.insp_scroll = 0.0;
        let tree = build(editor);
        let bounds = widget(&tree, "InspectorBody").map(|node| node.computed_rect);
        let (mut checks, targets) = audit_surface(&tree, roots, bounds.unwrap_or_default());
        let mut misses = Vec::new();
        let mut caption_bubbles = Vec::new();
        for id in &targets {
            editor.state.insp_scroll = 0.0;
            let mut tree = build(editor);
            if let (Some(node), Some(body)) = (widget(&tree, id), widget(&tree, "InspectorBody")) {
                let point = node.computed_rect.y + node.computed_rect.height * 0.5;
                let body = body.computed_rect;
                if point >= body.y + body.height {
                    editor.state.insp_scroll = (point - body.y - body.height * 0.5).max(0.0);
                    tree = build(editor);
                }
            }
            if !hit_control(&tree, id) { misses.push(id); }
            if bound && CAPTION_ACTIONS.contains(&id.as_str()) && let Some(icon) = widget(&tree, &format!("{id}::ic")) {
                let rect = icon.computed_rect;
                let hit = tree.hit_test(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
                if hit.and_then(|hit| tree.get(hit)).is_some_and(|node| node.name == icon.name)
                    && hit.and_then(|hit| crate::controls_ctx::resolve_hit(&tree, hit)).is_some_and(|(name, _)| name == *id)
                { caption_bubbles.push(id); }
            }
        }
        let width = if name == "StringTable" { widget(&tree, "StringTableInspector").map_or(0.0, |node| node.computed_rect.width) }
            else { bounds.map_or(0.0, |rect| rect.width) };
        let inner = if name == "StringTable" { "InspectorContent" } else { roots[1] };
        let inner_width = widget(&tree, inner).map_or(0.0, |node| {
            let pad = node.style.pad.unwrap_or([node.style.padding; 4]);
            node.computed_rect.width - pad[0] - pad[2]
        });
        let mut pass = checks["pass"] == true && (width - 200.0).abs() <= 0.05 && (inner_width - 184.0).abs() <= 0.05 && targets.iter().any(|id| id == required) && misses.is_empty();
        if name == "LocaleDropdown" {
            if bound {
                pass &= caption_bubbles.len() == CAPTION_ACTIONS.len();
                checks["caption_icon_bubbles"] = json!(caption_bubbles);
            } else {
                let disabled_names = CAPTION_ACTIONS.map(|id| format!("{id}::Disabled"));
                pass &= disabled_names.iter().all(|id| widget(&tree, id).is_some_and(|node| node.style.hit_test_transparent));
                checks["caption_disabled_display_names"] = json!(disabled_names.iter().filter(|id| widget(&tree, id).is_some()).collect::<Vec<_>>());
            }
        }
        checks["inspector_width"] = json!(width);
        checks["inspector_inner_width"] = json!(inner_width);
        checks["hit_misses"] = json!(misses);
        checks["required_control_present"] = json!(targets.iter().any(|id| id == required));
        checks["pass"] = json!(pass);
        let name = if bound { "LocaleDropdownBound" } else { name };
        expect(failures, &format!("UE-LC-06 880x640 {name} geometry and hit bubbling"), pass);
        layouts.insert(name.into(), checks);
        if let Some((owner, caption, original)) = temporary_binding {
            editor.app.world.get_mut::<UiDropdown>(owner).unwrap().caption_image = original;
            editor.app.world.entity_mut(caption).remove::<UiImage>();
        }
    }
    editor.state.dock = dock;
    editor.state.show_activity_bar = activity;
    editor.state.insp_scroll = 0.0;
    report["UE-LC-06-inspector"] = Value::Object(layouts);
    Ok(())
}

fn belongs_to(tree: &UiTree, mut id: UiNodeId, predicate: impl Fn(&me_ui::UiNode) -> bool) -> bool {
    while let Some(node) = tree.get(id) {
        if predicate(node) { return true; }
        let Some(parent) = node.parent else { break; };
        id = parent;
    }
    false
}

fn interactive(node: &me_ui::UiNode) -> bool {
    (matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::TextInput { .. } | WidgetKind::Toggle { .. } | WidgetKind::Slider { .. })
        || (matches!(node.kind, WidgetKind::Panel) && node.name.starts_with("Slot_") && !node.name.contains("::")))
        && !node.style.hit_test_transparent
}

pub(super) fn audit_surface(tree: &UiTree, roots: &[&str], bounds: UiRect) -> (Value, Vec<String>) {
    let nodes = tree.iter().filter(|(id, _)| belongs_to(tree, *id, |node| roots.contains(&node.name.as_str()))).collect::<Vec<_>>();
    let actions = nodes.iter().filter(|(_, node)| interactive(node) && node.computed_rect.width > 0.0 && node.computed_rect.height > 0.0).collect::<Vec<_>>();
    let mut overlaps = Vec::new();
    for (index, (id, a)) in actions.iter().enumerate() {
        for (other, b) in &actions[index + 1..] {
            if belongs_to(tree, *other, |node| node.name == a.name) || belongs_to(tree, *id, |node| node.name == b.name) { continue; }
            let (x, y) = (a.computed_rect, b.computed_rect);
            let overlap_x = (x.x + x.width).min(y.x + y.width) - x.x.max(y.x);
            let overlap_y = (x.y + x.height).min(y.y + y.height) - x.y.max(y.y);
            if overlap_x > 0.05 && overlap_y > 0.05 { overlaps.push([&a.name, &b.name]); }
        }
    }
    let mut overflow = 0.0_f32;
    let mut square_strips = 0;
    let mut rounded_strips = Vec::new();
    let mut unnamed_children = Vec::new();
    for (_, node) in &nodes {
        let rect = node.computed_rect;
        if rect.width > 0.0 {
            overflow = overflow.max(bounds.x - rect.x).max(rect.x + rect.width - bounds.x - bounds.width);
        }
        if rect.width > 0.0 && rect.height > 0.0 && rect.width.min(rect.height) <= 4.0 && node.style.fill_color[3] != 0.0 {
            if node.style.corner_radius == 0.0 { square_strips += 1; } else { rounded_strips.push(&node.name); }
        }
        let decoration = matches!(node.kind, WidgetKind::Label { .. } | WidgetKind::Icon { .. } | WidgetKind::Panel);
        if decoration && !node.name.contains("::") && let Some(parent) = node.parent
            && belongs_to(tree, parent, |owner| interactive(owner) || owner.name.starts_with("Slot_"))
        { unnamed_children.push(&node.name); }
    }
    let pass = roots.iter().all(|root| widget(tree, root).is_some()) && !actions.is_empty()
        && overflow <= 0.05 && overlaps.is_empty() && rounded_strips.is_empty() && unnamed_children.is_empty();
    let checks = json!({"pass": pass, "nodes": nodes.len(), "controls": actions.len(), "overflow_x": overflow, "overlaps": overlaps,
        "square_strips": square_strips, "rounded_strips": rounded_strips, "unnamed_display_descendants": unnamed_children});
    (checks, actions.into_iter().map(|(_, node)| node.name.clone()).collect())
}

pub(super) fn hit_control(tree: &UiTree, id: &str) -> bool {
    let Some(node) = widget(tree, id) else { return false; };
    let rect = node.computed_rect;
    tree.hit_test(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5)
        .and_then(|hit| tree.get(hit)).is_some_and(|hit| hit.name == id || hit.name.strip_prefix(id).is_some_and(|suffix| suffix.starts_with("::")))
}

fn preference(editor: &mut Editor, project: &Path, report: &mut Value, failures: &mut Vec<String>) -> Result {
    let path = project.join(PROJECT_LOCALIZATION_REL_PATH);
    let settings = ProjectLocalizationSettings::load(project)?;
    let original = fs::read(&path)?;
    fs::remove_file(&path)?;
    localization_preview::sync(&mut editor.state, &mut editor.app.world);
    localization_settings_ui::open(&mut editor.state);
    let opened = localization_settings_ui::active(&editor.state) && !path.exists();
    crate::workspace::build_live_editor_ui_tree(&mut editor.app, &editor.state, 880.0, 640.0);
    crate::tool_actions::handle_tool_command("CloseModalBtn", &mut editor.state, &mut editor.app);
    let closed = editor.state.active_modal == crate::state::ActiveModal::None && !path.exists();
    let old_project = opened && closed;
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
    report["UE-LC-05"] = json!({"no_file_on_open": opened, "no_file_after_close": closed, "saved_policy_startup": startup, "editor_play_preserved_files": untouched});
    Ok(())
}

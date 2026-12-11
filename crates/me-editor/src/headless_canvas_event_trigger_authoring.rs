//! ET-06 authoring replay through the offscreen Editor Inspector.

use crate::{controls_ctx::{find_named_rect, hover_name}, headless_canvas::{Verification, author_key}, inspector_event_trigger::GROUPS, state::{FocusPanel, OpenMenu}};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneRecordId};
use me_project::{Project, ProjectManifest};
use me_scene::{CanvasEntityBinding, CanvasScaler, CanvasTriggerKind, RectTransform, SceneName, TransactionLog, UiCanvas, UiEventTrigger, UiImage, capture_scene_document, load_scene_ron, save_scene_ron, scene_record_id};
use me_script::{ScriptComponents, ScriptSlot};
use me_ui::{FontKind, UiRect, UiTree, WidgetKind, dock::{DockNode, DockTab, SplitAxis}};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const WINDOW: [u32; 2] = [1200, 900];
const RECEIVER: &str = "EventTrigger Authoring Receiver With A Long Hierarchy Name";
const METHOD: &str = "onPointerClick";
const SCRIPT: &str = "assets/et-authoring-receiver.js";
const SAVED: &str = "assets/ET-06.mscene.ron";
const OWNER_ID: u64 = 101;
const RECEIVER_ID: u64 = 201;

/// All edits target the project copy in the output directory.
pub(crate) fn verify(output: &Path, fixture: Option<(&Project, &Path)>) -> std::result::Result<(), String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new().name("canvas-event-trigger-authoring".into()).stack_size(8 * 1024 * 1024)
            .spawn_scoped(scope, || run(output, fixture).map_err(|error| error.to_string())).map_err(|error| error.to_string())?
            .join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn prepare_fixture(project: &Path, source: &Project, scene: &Path) -> Result {
    let doc = load_scene_ron(scene)?;
    let paths: std::collections::BTreeSet<_> = doc.entities.iter().flat_map(|record| record.scripts.iter().map(|slot| slot.script_path.as_str()))
        .chain(std::iter::once(source.manifest.script_entry.as_str())).filter(|path| !path.is_empty()).collect();
    for path in paths {
        let relative = me_project::relative_path(Path::new(path))?;
        let input = me_project::contained_file(&source.root, &relative, "FixtureScriptMissing")?;
        let output = project.join(relative);
        fs::create_dir_all(output.parent().unwrap())?;
        fs::copy(&input, &output)?;
        let meta = me_asset::AssetMeta::sidecar_path(&input);
        if meta.is_file() { fs::copy(meta, me_asset::AssetMeta::sidecar_path(&output))?; }
    }
    save_scene_ron(&project.join(SAVED), &doc)?;
    Ok(())
}

fn generate_fixture(editor: &mut Verification, project: &Path) -> Result {
    fs::write(project.join(SCRIPT), format!("export default {{ {METHOD}() {{ console.log('ET-author-callback'); }} }};"))?;
    let canvas = editor.app.world.spawn((SceneName("Canvas".into()), LocalTransform::default(), UiCanvas::default(), CanvasScaler {
        reference_resolution: [320.0, 180.0], ..Default::default()
    })).id();
    editor.app.world.spawn((SceneRecordId(OWNER_ID), SceneName("A".into()), LocalTransform::default(), ParentEntity(canvas), RectTransform {
        anchor_min: [0.0; 2], anchor_max: [0.0; 2], pivot: [0.0; 2], anchored_position: [20.0, 20.0], size_delta: [140.0, 80.0], ..Default::default()
    }, UiImage::default()));
    let parent = editor.app.world.spawn((SceneName("Receivers".into()), LocalTransform::default())).id();
    editor.app.world.spawn((SceneRecordId(RECEIVER_ID), SceneName(RECEIVER.into()), LocalTransform::default(), ParentEntity(parent), ScriptComponents {
        next_slot_id: 4,
        slots: [1, 3].map(|slot_id| ScriptSlot { slot_id, script_path: SCRIPT.into(), ..Default::default() }).into(),
    }));
    let scene = capture_scene_document(&mut editor.app.world, "ET-06 Inspector");
    save_scene_ron(&project.join(SAVED), &scene)?;
    editor.state.refresh_assets();
    Ok(())
}

fn run(output: &Path, fixture: Option<(&Project, &Path)>) -> Result {
    let output = std::env::current_dir()?.join(output);
    let project = output.join("project");
    fs::create_dir_all(project.join("assets"))?;
    let project = fs::canonicalize(project)?;
    let path = project.join(SAVED);
    let manifest = if let Some((source, scene)) = fixture {
        if project == source.root || scene.canonicalize()?.starts_with(&project) { return Err("authoring output project must be separate from its inputs".into()); }
        prepare_fixture(&project, source, scene)?;
        ProjectManifest { startup_scene: SAVED.into(), scenes: None, ..source.manifest.clone() }
    } else {
        ProjectManifest { schema_version: 1, name: "ET-06 Inspector".into(), engine_version: env!("CARGO_PKG_VERSION").into(),
            engine_build: None, template: None, startup_scene: SAVED.into(), script_entry: String::new(), scenes: None }
    };
    me_project::atomic_ron(&project.join(me_project::PROJECT_FILE), &manifest, true)?;
    let mut editor = Verification::with_dimensions(&project, WINDOW)?;
    if fixture.is_none() { generate_fixture(&mut editor, &project)?; }
    let receiver_name = if fixture.is_some() { "Receiver" } else { RECEIVER };
    editor.state.open_scene_document(&path, &mut editor.app)?;
    set_width(&mut editor, 640.0);
    let owner = select(&mut editor, "A");
    let receiver = editor.entity(receiver_name);
    assert_eq!(scene_record_id(&editor.app.world, owner), Some(OWNER_ID));
    assert_eq!(scene_record_id(&editor.app.world, receiver), Some(RECEIVER_ID));
    let script = scripts(&editor, receiver).slots.iter().find(|slot| slot.slot_id == 3).expect("fixture S3").script_path.clone();
    click(&mut editor, "Fold_Rect", true);
    click(&mut editor, "Fold_UiImage", true);

    let initial = history(&editor);
    click(&mut editor, "OpenAddCompBtn", true);
    click(&mut editor, "MenuSub_comp-ui", false);
    click(&mut editor, "Add2D_EventTrigger", false);
    assert_eq!(history(&editor), initial + 1);
    click(&mut editor, "EventTriggerFocus", true);
    assert!(trigger(&editor, owner).click_to_focus);
    assert_eq!(history(&editor), initial + 2);
    for (index, slot) in [1, 3].into_iter().enumerate() {
        edit_click(&mut editor, "EventTriggerAdd_2");
        bind(&mut editor, 2, index, receiver, slot, METHOD);
    }
    if fixture.is_some() {
        for (group, slot, method) in [(0, 11, "onPointerEnter"), (3, 14, "onFocusGained")] {
            edit_click(&mut editor, &format!("EventTriggerAdd_{group}"));
            bind(&mut editor, group, 0, receiver, slot, method);
            click(&mut editor, GROUPS[group].0, true);
        }
    }
    assert_eq!(order(&editor, owner), [1, 3]);
    let before_noops = history(&editor);
    pick(&mut editor, 0, "Target", &receiver.to_bits().to_string(), false);
    pick(&mut editor, 0, "Slot", "1", false);
    pick(&mut editor, 0, "Method", &format!("method:{METHOD}"), false);
    click(&mut editor, "EventTriggerRow_2_0_Target", true);
    click(&mut editor, "EventTriggerCancel", false);
    assert_eq!(history(&editor), before_noops);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    assert_eq!(trigger(&editor, owner).pointer_click[0].method, METHOD);

    pick(&mut editor, 0, "Target", &owner.to_bits().to_string(), true);
    let changed = &trigger(&editor, owner).pointer_click[0];
    assert_eq!(changed.target.resolve(&editor.app.world), Some(owner));
    assert!(changed.slot_id.is_none() && changed.method.is_empty());
    undo(&mut editor);
    assert_eq!(order(&editor, owner), [1, 3]);
    edit_click(&mut editor, "EventTriggerRow_2_1_Up");
    assert_eq!(order(&editor, owner), [3, 1]);
    undo(&mut editor);
    assert_eq!(order(&editor, owner), [1, 3]);
    author_key(&mut editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(order(&editor, owner), [3, 1]);
    edit_click(&mut editor, "EventTriggerRow_2_0_Delete");
    assert_eq!(order(&editor, owner), [1]);
    undo(&mut editor);
    assert_eq!(order(&editor, owner), [3, 1]);
    edit_click(&mut editor, "EventTriggerRemove");
    assert!(editor.app.world.get::<UiEventTrigger>(owner).is_none());
    undo(&mut editor);
    assert_eq!(order(&editor, owner), [3, 1]);

    let mut receipts = Vec::new();
    capture_states(&mut editor, &output, owner, receiver_name, &script, "available", &mut receipts)?;
    set_width(&mut editor, 640.0);
    select(&mut editor, receiver_name);
    click(&mut editor, "ScriptMenu_3", true);
    let before_remove = history(&editor);
    click(&mut editor, "ScriptCtx_Remove", false);
    assert_eq!(history(&editor), before_remove + 1);
    select(&mut editor, "A");
    assert_eq!(order(&editor, owner), [3, 1]);
    assert_eq!(trigger(&editor, owner).pointer_click[0].method, METHOD);
    assert!(!scripts(&editor, receiver).slots.iter().any(|slot| slot.slot_id == 3));
    capture_states(&mut editor, &output, owner, receiver_name, &script, "missing", &mut receipts)?;

    author_key(&mut editor, KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty);
    let missing_path = path.with_file_name("ET-06-missing.mscene.ron");
    let replaced_path = path.with_file_name("ET-06-replaced.mscene.ron");
    let missing = load_scene_ron(&path)?;
    crate::scene_document::save_scene_document(&missing_path, &editor.state.rel_path(&missing_path), &missing)?;
    undo(&mut editor);
    select(&mut editor, "A");
    assert_eq!(order(&editor, owner), [3, 1]);
    assert_eq!(text(&editor.tree(), "EventTriggerRow_2_0_Status"), "Available");
    author_key(&mut editor, KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty);
    let saved = load_scene_ron(&path)?;
    reopen(&mut editor, &missing_path, "Missing slot")?;
    fs::copy(&missing_path, &replaced_path)?;
    reopen(&mut editor, &replaced_path, "Missing slot")?;
    let receiver = select(&mut editor, receiver_name);
    let before_attach = scripts(&editor, receiver).clone();
    let before = history(&editor);
    click(&mut editor, "OpenAddCompBtn", true);
    click(&mut editor, "ScriptAddMenu", false);
    crate::inspector_panel::script_input::update_search(&mut editor.state, &script);
    let tree = editor.tree();
    let asset = tree.iter().find(|(_, node)| node.name.starts_with("AddScript_Asset_") && !node.name.contains("::")).expect("same-path asset picker row").1.name.clone();
    click(&mut editor, &asset, false);
    assert_eq!(history(&editor), before + 1);
    let after_attach = scripts(&editor, receiver);
    let new_slot = after_attach.slots.last().unwrap();
    let new_slot_id = new_slot.slot_id;
    assert_eq!(after_attach.slots.len(), before_attach.slots.len() + 1);
    assert_eq!(new_slot_id, before_attach.next_slot_id.max(ScriptComponents::inferred_next_slot_id(&before_attach.slots)));
    assert_ne!(new_slot_id, 3);
    assert_eq!(new_slot.script_path, script);
    author_key(&mut editor, KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty);
    reopen(&mut editor, &replaced_path, "Missing slot")?;
    let receiver = editor.entity(receiver_name);
    assert!(scripts(&editor, receiver).slots.iter().any(|slot| slot.slot_id == new_slot_id && slot.script_path == script));
    assert!(!scripts(&editor, receiver).slots.iter().any(|slot| slot.slot_id == 3));
    let rebind = rebind_missing_slot(&mut editor, new_slot_id);
    reopen(&mut editor, &path, "Available")?;
    assert!(editor.state.console_logs.iter().all(|log| !["ET-author-callback", "PointerEnter:", "PointerClick:", "FocusGained:"].iter().any(|marker| log.message.contains(marker))));
    assert_eq!(capture_scene_document(&mut editor.app.world, &saved.name), saved);
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    select(&mut editor, "A");
    set_width(&mut editor, 200.0);
    let tree = editor.tree();
    assert_eq!(text(&tree, "EventTriggerReadOnly"), "Read-only while playing");
    for id in ["EventTriggerFocus", "EventTriggerRow_2_0_Target", "EventTriggerRow_2_0_Slot", "EventTriggerRow_2_0_Method"] {
        assert!(tree.iter().any(|(_, node)| node.name == id && matches!(node.kind, WidgetKind::Panel)), "{id} is editable in Play");
    }
    for id in ["EventTriggerRemove", "EventTriggerAdd_2", "EventTriggerRow_2_0_Delete", "EventTriggerRow_2_0_Down"] {
        assert!(find_named_rect(&tree, id).is_none(), "{id} is visible in Play");
    }
    let before_play_clicks = history(&editor);
    click(&mut editor, "EventTriggerFocus", true);
    click(&mut editor, "EventTriggerRow_2_0_Method", true);
    assert_eq!(history(&editor), before_play_clicks);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(capture_scene_document(&mut editor.app.world, &saved.name), saved);
    fs::write(output.join("inspector-authoring.json"), serde_json::to_vec_pretty(&json!({
        "case": "ET-06", "groups": GROUPS.map(|(_, label)| label), "captures": receipts, "playReadOnly": true,
        "moveUndo": [1, 3], "moveRedo": [3, 1], "deleteUndo": [3, 1], "slotRestored": 3, "noOpTransactions": 0,
        "componentRemoveUndo": true, "targetChangeClearsChildren": true,
        "inputScene": fixture.map(|(_, scene)| scene), "project": project,
        "saved": path, "missing": missing_path, "replacement": replaced_path, "editCallbacks": 0,
        "originalBinding": {"ownerId": OWNER_ID, "targetId": RECEIVER_ID, "slotId": 3, "method": METHOD},
        "replacementSlot": {"slotId": new_slot_id, "scriptPath": script, "oldBindingStatus": "Missing slot"},
        "missingSlotRebind": rebind,
        "reopenedOrder": [3, 1]
    }))?)?;
    Ok(())
}

fn reopen(editor: &mut Verification, path: &Path, status: &str) -> Result {
    editor.state.open_scene_document(path, &mut editor.app)?;
    let owner = select(editor, "A");
    assert!(trigger(editor, owner).click_to_focus);
    assert_eq!(order(editor, owner), [3, 1]);
    for row in &trigger(editor, owner).pointer_click {
        assert_eq!(row.target.status(&editor.app.world), CanvasEntityBinding::Entity(RECEIVER_ID));
        assert_eq!(row.method, METHOD);
    }
    assert_eq!(text(&editor.tree(), "EventTriggerRow_2_0_Status"), status);
    assert_eq!(text(&editor.tree(), "EventTriggerRow_2_1_Status"), "Available");
    Ok(())
}

fn rebind_missing_slot(editor: &mut Verification, slot: u32) -> Value {
    set_width(editor, 200.0);
    let owner = editor.entity("A");
    let missing = trigger(editor, owner).clone();
    let before = history(editor);
    let status = |editor: &mut Verification| text(&editor.tree(), "EventTriggerRow_2_0_Status");
    let before_status = status(editor);
    assert_eq!(before_status, "Missing slot");
    pick(editor, 0, "Slot", &slot.to_string(), true);
    let mut rebound = missing.clone();
    rebound.pointer_click[0].slot_id = Some(slot);
    assert_eq!(trigger(editor, owner), &rebound);
    let transactions = history(editor) - before;
    let after_status = status(editor);
    let after_order = order(editor, owner);
    assert_eq!(after_status, "Available");

    undo(editor);
    assert_eq!(history(editor), before);
    assert_eq!(trigger(editor, owner), &missing);
    let undo_status = status(editor);
    let undo_order = order(editor, owner);
    assert_eq!(undo_status, "Missing slot");

    author_key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(history(editor), before + 1);
    assert_eq!(trigger(editor, owner), &rebound);
    let redo_status = status(editor);
    let redo_order = order(editor, owner);
    assert_eq!(redo_status, "Available");
    assert_eq!(text(&editor.tree(), "EventTriggerRow_2_1_Status"), "Available");
    json!({"slotId": slot, "transactions": transactions, "method": rebound.pointer_click[0].method,
        "beforeStatus": before_status, "status": after_status, "order": after_order,
        "undoStatus": undo_status, "undoOrder": undo_order, "redoStatus": redo_status, "redoOrder": redo_order})
}

fn capture_states(editor: &mut Verification, output: &Path, owner: Entity, receiver_name: &str, script: &str, state: &str, receipts: &mut Vec<Value>) -> Result {
    for (label, width) in [("wide", 640.0), ("200px", 200.0)] {
        set_width(editor, width);
        editor.state.canvas_controls.focus = None;
        move_cursor(editor, [20.0, 80.0]);
        editor.state.insp_scroll = 0.0;
        let tree = editor.tree();
        editor.state.insp_scroll = (rect(&tree, "Fold_EventTrigger").y - rect(&tree, "InspectorBody").y - 8.0).max(0.0);
        let tree = editor.tree();
        let body = rect(&tree, "InspectorBody");
        assert!((body.width - width).abs() <= 1.0, "{label} content width is {}", body.width);
        for ((id, title), kind) in GROUPS.into_iter().zip(CanvasTriggerKind::ALL) {
            let id = format!("{id}::lbl");
            let expected = format!("{title} ({})", trigger(editor, owner).bindings(kind).len());
            assert_eq!(text(&tree, &id), expected);
            let title = rect(&tree, &id);
            assert!(title.width >= crate::kit::measure(&expected, 12.0, FontKind::SansSemibold));
            assert!(title.y >= body.y && title.y + title.height <= body.y + body.height, "{id} is outside the capture");
        }
        assert_eq!(text(&tree, "EventTriggerRow_2_0_Status"), if state == "available" { "Available" } else { "Missing slot" });
        let mut rows = Vec::new();
        for id in ["Target", "Slot", "Method", "Down", "Delete"].map(|field| format!("EventTriggerRow_2_0_{field}")).into_iter()
            .chain(["EventTriggerRow_2_1_Up".into(), "EventTriggerFocus".into(), "EventTriggerAdd_2".into()]) {
            let bounds = rect(&tree, &id);
            assert!(bounds.width >= 16.0 && bounds.x >= body.x && bounds.x + bounds.width <= body.x + body.width + 0.5, "{id} clipped in {label}: {bounds:?}");
            rows.push(json!({"id": id, "width": bounds.width, "height": bounds.height}));
        }
        let (target, slot, method, action) = (rect(&tree, "EventTriggerRow_2_0_Target"), rect(&tree, "EventTriggerRow_2_0_Slot"), rect(&tree, "EventTriggerRow_2_0_Method"), rect(&tree, "EventTriggerRow_2_0_Down"));
        let caption_id = if label == "200px" { "EventTriggerRow_2_0_MethodCaption" } else { "EventTriggerGroupClickMethodColumn" };
        assert_eq!(text(&tree, caption_id), "Method");
        let method_caption_width = rect(&tree, caption_id).width;
        assert!(method_caption_width >= crate::kit::measure("Method", 11.0, FontKind::Sans) + 2.0);
        if label == "200px" {
            assert!(target.y + target.height <= slot.y && slot.y + slot.height <= method.y && method.y + method.height <= action.y);
        } else {
            assert!(target.x + target.width <= slot.x && slot.x + slot.width <= method.x && method.x + method.width <= action.x);
            assert!((target.y - action.y).abs() <= 1.0);
        }
        let path = format!("inspector-{label}-{state}.png");
        editor.capture(&output.join(&path))?;
        let actions = ["EventTriggerRow_2_0_Down", "EventTriggerRow_2_0_Delete", "EventTriggerRow_2_1_Up", "EventTriggerRow_2_1_Delete"];
        for id in ["EventTriggerRow_2_0_Target", "EventTriggerRow_2_0_Slot", "EventTriggerRow_2_0_Method"].into_iter().chain(actions) {
            let point = reveal(editor, id);
            assert_eq!(hover_name(&editor.tree(), point[0], point[1]), id, "{label} hit test");
        }
        let receiver_path = if receiver_name == RECEIVER { format!("Receivers/{receiver_name}") } else { receiver_name.into() };
        for (field, expected) in [("Target", format!("{receiver_path} #")), ("Slot", "#3".into()), ("Method", METHOD.into())] {
            let field = reveal(editor, &format!("EventTriggerRow_2_0_{field}"));
            move_cursor(editor, field);
            let tip = text(&editor.tree(), "CanvasControls::Tooltip");
            assert!(tip.starts_with(&expected), "{label} full binding name {tip}");
            if expected == "#3" && state == "available" { assert_eq!(tip, format!("#3 {script}")); }
        }
        click(editor, "EventTriggerRow_2_0_Slot", true);
        click(editor, "EventTriggerCancel", false);
        move_cursor(editor, [20.0, 80.0]);
        author_key(editor, KeyCode::Tab, ModifiersState::empty());
        assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some("EventTriggerRow_2_0_Method"));
        let focused = editor.tree();
        assert_eq!(text(&focused, "CanvasControls::Tooltip"), METHOD);
        let tip = rect(&focused, "CanvasControls::Tooltip");
        assert!(tip.width >= crate::kit::measure(METHOD, 11.0, FontKind::Sans) + 10.0);
        let methods_and_actions = ["EventTriggerRow_2_0_Method", "EventTriggerRow_2_0_Up", "EventTriggerRow_2_1_Down"].into_iter().chain(actions);
        for id in methods_and_actions {
            let control = rect(&focused, id);
            assert!(tip.x + tip.width <= control.x || control.x + control.width <= tip.x || tip.y + tip.height <= control.y || control.y + control.height <= tip.y, "{label} {state} focus tip overlaps {id}");
        }
        let viewport = rect(&focused, "InspectorBody");
        for id in &actions[..2] {
            let control = rect(&focused, id);
            assert!(control.y >= viewport.y && control.y + control.height <= viewport.y + viewport.height, "{label} {state} {id} is outside the focused frame");
            let [x, y] = center(control);
            assert_eq!(hover_name(&focused, x, y), *id);
        }
        let focused_path = format!("inspector-{label}-{state}-method-focused.png");
        editor.capture(&output.join(&focused_path))?;
        for id in actions {
            let [x, y] = reveal(editor, id);
            assert_eq!(hover_name(&editor.tree(), x, y), id, "{label} {state} action hit test with method focus");
        }
        receipts.push(json!({"path": path, "focusedPath": focused_path, "contentWidth": body.width, "status": state, "controls": rows,
            "methodCaptionWidth": method_caption_width, "focusedMethod": METHOD, "focusOverlap": false, "actionsHit": true}));
    }
    Ok(())
}

fn set_width(editor: &mut Verification, width: f32) {
    let tabs = |id| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
    let desktop = WINDOW[0] as f32 - 3.0;
    editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (desktop - width) / desktop, first: tabs("scene_view"), second: tabs("inspector") };
    editor.state.dock.maximized = None;
}

fn select(editor: &mut Verification, name: &str) -> Entity {
    let entity = editor.entity(name);
    editor.state.select_entity(Some(entity), &editor.app);
    editor.state.focus_panel = FocusPanel::Inspector;
    editor.state.canvas_controls.focus = None;
    editor.state.insp_scroll = 0.0;
    entity
}

fn pick(editor: &mut Verification, row: usize, field: &str, value: &str, changed: bool) {
    pick_in_group(editor, 2, row, field, value, changed);
}

fn bind(editor: &mut Verification, group: usize, row: usize, target: Entity, slot: u32, method: &str) {
    pick_in_group(editor, group, row, "Target", &target.to_bits().to_string(), true);
    pick_in_group(editor, group, row, "Slot", &slot.to_string(), true);
    pick_in_group(editor, group, row, "Method", &format!("method:{method}"), true);
}

fn pick_in_group(editor: &mut Verification, group: usize, row: usize, field: &str, value: &str, changed: bool) {
    let before = history(editor);
    click(editor, &format!("EventTriggerRow_{group}_{row}_{field}"), true);
    let choice = format!("EventTriggerPick_{value}");
    while find_named_rect(&editor.tree(), &choice).is_none() {
        let page = editor.state.canvas_picker_page;
        click(editor, "EventTriggerNext", false);
        assert_eq!(editor.state.canvas_picker_page, page + 1);
    }
    click(editor, &choice, false);
    assert_eq!(history(editor), before + usize::from(changed), "{field} {value}");
}

fn edit_click(editor: &mut Verification, id: &str) {
    let before = history(editor);
    click(editor, id, true);
    assert_eq!(history(editor), before + 1, "{id}");
}

fn trigger(editor: &Verification, entity: Entity) -> &UiEventTrigger { editor.app.world.get::<UiEventTrigger>(entity).unwrap() }
fn scripts(editor: &Verification, entity: Entity) -> &ScriptComponents { editor.app.world.get::<ScriptComponents>(entity).unwrap() }
fn history(editor: &Verification) -> usize { editor.app.world.resource::<TransactionLog>().undo_len() }
fn undo(editor: &mut Verification) {
    let before = history(editor);
    author_key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(history(editor) + 1, before, "Ctrl+Z");
}
fn order(editor: &Verification, entity: Entity) -> Vec<u32> { trigger(editor, entity).pointer_click.iter().map(|row| row.slot_id.unwrap()).collect() }
fn rect(tree: &UiTree, id: &str) -> UiRect { find_named_rect(tree, id).unwrap_or_else(|| panic!("missing Inspector node {id}")) }
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn text(tree: &UiTree, id: &str) -> String {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == id => Some(text.clone()),
        _ => None,
    }).unwrap_or_else(|| panic!("missing Inspector label {id}"))
}

fn reveal(editor: &mut Verification, id: &str) -> [f32; 2] {
    let tree = editor.tree();
    let item = rect(&tree, id);
    let body = rect(&tree, "InspectorBody");
    let y = center(item)[1];
    if !(body.y + 14.0..=body.y + body.height - 14.0).contains(&y) {
        editor.state.insp_scroll = (editor.state.insp_scroll + y - center(body)[1]).max(0.0);
    }
    center(rect(&editor.tree(), id))
}

fn click(editor: &mut Verification, id: &str, inspector: bool) {
    let point = if inspector { reveal(editor, id) } else { center(rect(&editor.tree(), id)) };
    assert_eq!(hover_name(&editor.tree(), point[0], point[1]), id);
    editor.click_position(point);
}

fn move_cursor(editor: &mut Verification, [x, y]: [f32; 2]) {
    editor.move_cursor([x, y]);
    editor.state.hovered = hover_name(&editor.tree(), x, y);
}

#[test]
#[ignore = "requires a headless GPU"]
fn canvas_event_trigger_inspector_offscreen() -> std::result::Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project_root = root.join("assets/canvas-event-trigger");
    let project = Project::open(&project_root).map_err(|error| error.to_string())?;
    let scene = project_root.join("assets/scenes/ET-06-authoring.mscene.ron");
    let output = root.join("tmp/docs-artifacts/task_04451284");
    verify(&output.join("author"), Some((&project, &scene)))?;
    verify(&output.join("long-name"), None)
}

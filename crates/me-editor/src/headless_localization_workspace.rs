use super::{Editor, Result, SCENE_LOCALE, audit_locale_menu, authoring::{audit_surface, widget}, expect, label_text};
use crate::{controls::EditorInputController, controls_ctx::{find_named_rect, hover_name}, localization_actions as actions, localization_ui};
use me_asset::string_table::StringTableIndex;
use me_gpu::OffscreenCaptureTarget;
use me_scene::LocalizedTextBinding;
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};

const SIZE: [u32; 2] = [880, 640];
const CARD: &str = "UiTextMissingKeyCard";
const REPAIR: [&str; 3] = ["Btn_LocRelinkExistingKey", "Btn_LocOpenTargetTable", "Btn_LocCreateMissingEntry"];

pub(super) fn verify(project: &Path, output: &Path, report: &mut Value, failures: &mut Vec<String>) -> Result {
    fs::create_dir(project)?;
    crate::headless_canvas::copy_fixture(Path::new(super::FIXTURE), project)?;
    let mut editor = Editor::open(project)?;
    let mut input = EditorInputController::default();
    let tabs = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
    let split = crate::dock_host::DOCK_SPLIT_PX;
    let left = 172.0;
    let rest = SIZE[0] as f32 - left - 2.0 * split;
    editor.state.show_activity_bar = false;
    editor.state.dock.maximized = None;
    editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (left + 0.25) / (SIZE[0] as f32 - split), first: tabs("hierarchy", "Hierarchy"),
        second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (rest - 200.0 + 0.25) / rest, first: tabs("scene_view", "Scene"), second: tabs("inspector", "Inspector") }) };
    editor.state.scene_is_2d = true;
    editor.state.gpu_label = crate::gpu_label(&editor.gpu);

    let menu = (|| -> Result<Value> {
        let frame = "editor_scene_locale_menu.png";
        let initial = tree(&mut editor);
        let opened = click(&mut editor, &mut input, &initial, SCENE_LOCALE)?;
        let menu_tree = capture(&mut editor, &output.join(frame))?;
        let audit = audit_locale_menu(&menu_tree, SIZE[0] as f32, SIZE[1] as f32);
        let picked = click(&mut editor, &mut input, &menu_tree, "Btn_LocalePick_1");
        let locale = editor.state.tools.localization.preview_locale.as_deref();
        Ok(json!({"pass": audit["pass"] == true && picked.is_ok() && locale == Some("fr-FR"), "menu": audit, "open_click": opened,
            "pick_click": input_receipt(picked), "picked_locale": locale, "frame": frame, "size": SIZE}))
    })();
    record(report, failures, "scene_menu", menu);
    editor.state.close_menus();
    editor.locale(&[])?;
    let owner = editor.entity("MissingKeyLabel")?;
    let binding = editor.app.world.get::<LocalizedTextBinding>(owner).cloned().ok_or("missing fixture binding")?;
    let controls = actions::catalog(&editor.app.world).ok_or("missing fixture catalog")?.settings.tables.get(1).cloned().ok_or("missing Controls table")?;
    for (name, filename, expected_scope, specified) in [
        ("project_order", "UiQuest", &["Searched: Project table order", "1. UiQuest", "2. Controls"][..], None),
        ("specified_table", "Controls", &["Searched: Specified table", "1. Controls"][..], Some(controls)),
    ] {
        let result = (|| -> Result<Value> {
            let mut binding = binding.clone();
            binding.table = specified;
            *editor.app.world.get_mut::<LocalizedTextBinding>(owner).ok_or("missing fixture binding")? = binding;
            let frame = format!("editor_missing_{name}.png");
            missing_card(&mut editor, &mut input, owner, expected_scope, filename, &output.join(frame))
        })();
        record(report, failures, name, result);
        editor.state.close_menus();
    }
    Ok(())
}

fn record(report: &mut Value, failures: &mut Vec<String>, case: &str, result: Result<Value>) {
    let row = match result {
        Ok(row) => row,
        Err(error) => json!({"pass": false, "error": error.to_string()}),
    };
    expect(failures, &format!("UE-LC-03/06 production workspace {case}: {}", row["error"].as_str().unwrap_or("see workspace report")), row["pass"] == true);
    report["localization_workspace"][case] = row;
}

fn missing_card(editor: &mut Editor, input: &mut EditorInputController, owner: me_ecs::Entity, expected_scope: &[&str], filename: &str, path: &Path) -> Result<Value> {
    let relative = format!("assets/tables/{filename}.loctable.ron");
    let table_path = editor.state.project_root.join(&relative);
    select_missing(editor, owner);
    reveal_card(editor, input)?;
    let frame_tree = capture(editor, path)?;
    let pane = rect(&frame_tree, "InspectorBody")?;
    let card = rect(&frame_tree, CARD)?;
    let (geometry, targets) = audit_surface(&frame_tree, &[CARD], pane);
    let scope = frame_tree.iter().filter(|(_, node)| node.name == "UiTextMissingKeyCard::scope" || node.name.starts_with("UiTextMissingKeyCard::table"))
        .filter_map(|(_, node)| label_text(node)).collect::<Vec<_>>();
    let visible = card.y >= pane.y && card.y + card.height <= pane.y + pane.height;
    let button_rects = REPAIR.map(|id| find_named_rect(&frame_tree, id));
    let buttons = button_rects.map(|r| r.map(rect_value));
    let layout = (pane.width - 200.0).abs() <= 0.05 && visible && geometry["pass"] == true
        && geometry["square_strips"] == 1 && targets.len() == REPAIR.len()
        && button_rects.iter().all(|r| r.is_some_and(|r| (r.width - 172.0).abs() <= 0.05 && r.height >= 24.0
            && r.x - card.x >= 6.0 && card.x + card.width - r.x - r.width >= 6.0));
    let before = editor.transaction_depths()[0];
    let open_hit = click(editor, input, &frame_tree, REPAIR[1]);
    let opened = open_hit.is_ok() && editor.state.selected_asset.as_ref() == Some(&table_path) && editor.transaction_depths()[0] == before;
    select_missing(editor, owner);
    let relink_hit = reveal_card(editor, input).and_then(|tree| click(editor, input, &tree, REPAIR[0]));
    let picker = tree(editor);
    let picker_opened = relink_hit.is_ok() && widget(&picker, "EntryKeyPickerPopover").is_some()
        && editor.state.localization_authoring.picker.as_ref().is_some_and(|picker| picker.owner == owner);
    let choice_hit = click(editor, input, &picker, "LocPickerChoice_0");
    let relinked = choice_hit.is_ok() && editor.transaction_depths()[0] == before + 1
        && localization_ui::resolution(&editor.app.world, owner).is_some_and(|result| (1..=4).contains(&result.level));
    let relink_undo = relinked && editor.state.undo(&mut editor.app).is_some()
        && localization_ui::resolution(&editor.app.world, owner).is_some_and(|result| result.level == 5);
    editor.state.close_menus();
    let create_hit = reveal_card(editor, input).and_then(|tree| click(editor, input, &tree, REPAIR[2]));
    let new_entry = editor.app.world.get::<LocalizedTextBinding>(owner).and_then(|binding| binding.entry_id);
    let created = create_hit.is_ok() && editor.transaction_depths()[0] == before + 1
        && new_entry.is_some_and(|id| StringTableIndex::read(&relative, &table_path).is_ok_and(|source| {
            source.table.entries.iter().any(|entry| entry.entry_id == id && entry.key == "hud.missing_key")
        })) && localization_ui::resolution(&editor.app.world, owner).is_some_and(|result| result.text == "Missing key");
    Ok(json!({"pass": layout && scope == expected_scope && opened && picker_opened && relinked && relink_undo && created, "scope": scope, "expected_scope": expected_scope,
        "inspector": rect_value(pane), "card": rect_value(card), "fully_visible": visible, "layout_pass": layout, "button_rects": buttons, "geometry": geometry,
        "open_table": {"input": input_receipt(open_hit), "pass": opened, "target": relative},
        "relink": {"input": input_receipt(relink_hit), "picker_opened": picker_opened, "choice_input": input_receipt(choice_hit), "undo": relink_undo, "pass": relinked},
        "create": {"input": input_receipt(create_hit), "pass": created, "entry_id": new_entry}, "frame": path.file_name().and_then(|name| name.to_str()), "size": SIZE}))
}

fn select_missing(editor: &mut Editor, owner: me_ecs::Entity) {
    editor.state.selected_asset = None;
    editor.state.select_entity(Some(owner), &editor.app);
    editor.state.insp_scroll = 0.0;
}

fn input_receipt(result: Result<Value>) -> Value {
    result.unwrap_or_else(|error| json!({"error": error.to_string()}))
}

fn tree(editor: &mut Editor) -> UiTree {
    crate::workspace::layout_published_workspace(&mut editor.app, &editor.state, SIZE[0] as f32, SIZE[1] as f32)
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    find_named_rect(tree, id).ok_or_else(|| format!("missing workspace control {id}").into())
}

fn rect_value(r: UiRect) -> [f32; 4] { [r.x, r.y, r.width, r.height] }

fn center(r: UiRect) -> [f32; 2] { [r.x + r.width * 0.5, r.y + r.height * 0.5] }

fn reveal_card(editor: &mut Editor, input: &mut EditorInputController) -> Result<UiTree> {
    let initial = tree(editor);
    let [x, y] = center(rect(&initial, "InspectorBody")?);
    let card_y = center(rect(&initial, CARD)?)[1];
    input.handle_cursor_moved(x, y, Some(&initial), &mut editor.state, &mut editor.app);
    input.handle_wheel(MouseScrollDelta::LineDelta(0.0, (y - card_y) / 66.0), Some(&initial), &mut editor.state, &mut editor.app);
    Ok(tree(editor))
}

fn click(editor: &mut Editor, input: &mut EditorInputController, tree: &UiTree, id: &str) -> Result<Value> {
    let [x, y] = center(rect(tree, id)?);
    let hit = hover_name(tree, x, y);
    if hit != id { return Err(format!("{id} at ({x}, {y}) hit {hit:?}").into()); }
    input.handle_cursor_moved(x, y, Some(tree), &mut editor.state, &mut editor.app);
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, tree, &mut editor.state, &mut editor.app, None);
    }
    Ok(json!({"hit": hit, "point": [x, y]}))
}

fn capture(editor: &mut Editor, path: &Path) -> Result<UiTree> {
    let [w, h] = SIZE;
    let target = OffscreenCaptureTarget::try_new(&editor.gpu, w, h)?;
    let (tree, paint) = editor.state.build_live_viewport_tree(&mut editor.app, SIZE, |tree| editor.compositor.collect_ui_paint(tree));
    let (scene, preview, game) = editor.compositor.prepare_viewports(&mut editor.app, &mut editor.state, &paint);
    if scene.is_none() { return Err("missing Scene offscreen slot".into()); }
    let slots = [scene.as_ref(), preview.as_ref(), game.as_ref()];
    let views: Vec<_> = slots.into_iter().enumerate().filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
    let overlay = crate::overlay_cfg(&editor.app, &editor.state);
    let lod = editor.compositor.plan_lod_views(&views, &mut editor.state);
    editor.compositor.render_frame_with_view_plans(&views, overlay, &mut editor.state, &paint, &target.view, SIZE, &lod);
    let rgba = target.readback_rgba8(&editor.gpu)?;
    image::RgbaImage::from_raw(w, h, rgba).ok_or("invalid offscreen image size")?.save(path)?;
    Ok(tree)
}

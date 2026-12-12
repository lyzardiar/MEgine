use super::{Result, SCENE, replay, require};
use crate::{headless_canvas::Verification, keyboard::EditorKeyInput};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive};
use me_scene::{DropdownOption, LayoutGroupKind, RectTransform, SceneName, UiDropdown, UiInputField, UiLayoutGroup};
use me_ui::{UiRect, WidgetKind};
use me_ui_bridge::{CanvasRuntime, CanvasVirtualListScroll, canvas_replay::{CanvasEvent, ImeEvent, KeyPhase}};
use std::path::Path;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

type Case = (&'static str, fn(&Path) -> Result);
pub(super) const CASES: &[Case] = &[
    ("VL-02", fields),
    ("UE-VL-01", creation),
    ("UE-VL-02", templates),
    ("UE-VL-03", cancel_and_reconnect),
    ("UE-VL-04", conflicts),
    ("UE-VL-05", row_focus),
    ("UE-VL-06", narrow),
];

fn open(project: &Path) -> Result<Verification> {
    let mut editor = Verification::with_dimensions(project, [1280, 720])?;
    editor.state.open_scene_document(Path::new(SCENE), &mut editor.app)?;
    select(&mut editor, "Scroll_Root")?;
    Ok(editor)
}

fn select(editor: &mut Verification, name: &str) -> Result<Entity> {
    let entity = replay::named(&mut editor.app.world, name)?;
    editor.state.select_entity(Some(entity), &editor.app);
    Ok(entity)
}

fn rect(editor: &mut Verification, id: &str) -> Result<UiRect> {
    let tree = editor.tree();
    tree.iter().find_map(|(_, node)| (node.name == id).then_some(node.computed_rect))
        .ok_or_else(|| format!("missing Editor control {id}").into())
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn inspector_rect(editor: &mut Verification, id: &str) -> Result<UiRect> {
    rect(editor, id)?;
    let tree = crate::headless_canvas::author_reveal(editor, id);
    let control = crate::controls_ctx::find_named_rect(&tree, id).ok_or_else(|| format!("missing Editor control {id} after scrolling"))?;
    let [x, y] = center(control);
    let hit = crate::controls::hover_name(&tree, x, y);
    require(hit == id, format!("Inspector control {id} is covered by {hit:?}"))?;
    Ok(control)
}

fn click(editor: &mut Verification, id: &str) -> Result {
    let control = if id.starts_with("Btn_VList") { inspector_rect(editor, id)? } else { rect(editor, id)? };
    let point = center(control);
    editor.click_position(point);
    Ok(())
}

fn depth(editor: &Verification) -> Result<usize> {
    Ok(editor.app.world.get_resource::<me_scene::TransactionLog>().ok_or("missing Editor transaction log")?.undo_len())
}

fn undo(editor: &mut Verification) -> Result { require(editor.state.undo(&mut editor.app).is_some(), "Editor Undo failed") }

fn snapshot(editor: &mut Verification) -> me_scene::SceneAsset { me_scene::capture_scene_document(&mut editor.app.world, "") }

#[test]
#[ignore = "targeted Virtual List empty-state offscreen and Inspector replay"]
fn canvas_virtual_list_empty_state_offscreen() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = root.join("tmp/docs-artifacts/task_89c7c74e").join(me_project::unique_id().unwrap());
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(move || verify_empty_state(&root, &output).expect("Virtual List empty-state replay")).unwrap().join().unwrap();
}

#[test]
#[ignore = "requires an explicit Virtual List fixture and fresh output directory"]
fn canvas_virtual_list_empty_state_isolated() -> Result {
    use std::{env, fs, path::PathBuf};

    let fixture = PathBuf::from(env::var_os("ME_VLIST_EMPTY_FIXTURE").ok_or("missing ME_VLIST_EMPTY_FIXTURE")?).canonicalize()?;
    let output = PathBuf::from(env::var_os("ME_VLIST_EMPTY_OUTPUT").ok_or("missing ME_VLIST_EMPTY_OUTPUT")?);
    let parent = output.parent().ok_or("output requires an existing parent")?.canonicalize()?;
    require(output.is_absolute() && !parent.starts_with(&fixture), "output must be an absolute path outside the fixture")?;
    let manifest = fs::read(fixture.join("meproject.ron"))?;
    require(me_project::ProjectManifest::from_ron_bytes(&manifest)?.startup_scene == SCENE, "unexpected Virtual List fixture")?;
    fs::create_dir(&output)?;
    let project = output.join("project");
    let staged = project.join(super::PACK);
    // Stage only the known fixture files, including their original GUIDs.
    for (relative, _, _) in super::SIDECARS {
        let relative = Path::new(relative);
        let destination = staged.join(relative);
        fs::create_dir_all(destination.parent().unwrap())?;
        fs::copy(fixture.join(relative), &destination)?;
        let sidecar = me_asset::AssetMeta::sidecar_path(relative);
        fs::copy(fixture.join(&sidecar), staged.join(&sidecar))?;
    }
    fs::write(project.join("meproject.ron"), manifest)?;
    std::thread::Builder::new().stack_size(8 * 1024 * 1024)
        .spawn(move || verify_empty_state(&project, &output).map_err(|error| error.to_string()))?
        .join().unwrap()?;
    Ok(())
}

#[cfg(test)]
fn verify_empty_state(project: &Path, output: &Path) -> Result {
    const TAG: &str = "scene_view::vl_empty_tag";
    const BUTTON: &str = "Btn_VListSetDemoRows";
    std::fs::create_dir_all(output)?;
    let mut editor = open(project)?;
    editor.state.dock.focus_or_open_tab(me_ui::DockTab::new("scene_view", "Scene", true), &["game_view"]);
    editor.state.scene_is_2d = true;
    let owner = replay::named(&mut editor.app.world, "Scroll_Root")?;
    let viewport = replay::named(&mut editor.app.world, "Viewport")?;
    let mut tree = editor.tree();
    let (scene_id, scene) = tree.iter().find(|(_, node)| node.name == "scene_view").ok_or("missing Scene viewport")?;
    let (tag_id, tag) = tree.iter().find(|(_, node)| node.name == TAG).ok_or("missing Scene empty-state tag")?;
    let bounds = tag.computed_rect;
    let slot = scene.computed_rect;
    require(scene.children.contains(&tag_id) && tag.style.overlay && tag.style.hit_test_transparent, "empty-state tag must overlay Scene without taking input")?;
    let frame = crate::rect_tool::viewport_frame(&mut editor.app, slot, &editor.state);
    let local = frame.node(viewport).ok_or("missing list Viewport layout")?.local_rect;
    let local_center = std::array::from_fn(|axis| (local.min[axis] + local.max[axis]) * 0.5);
    let expected = crate::rect_tool_projection::node_point(&frame, viewport, local_center, None).ok_or("list Viewport center did not project")?;
    require((expected - me_base::Vec2::from_array(center(bounds))).length() <= 1.0, format!("tag center {:?} differs from Viewport center {expected:?}", center(bounds)))?;

    let scene_with = editor.capture_tree(&tree, None, &output.join("scene-with-capsule.png"))?;
    tree.get_mut(scene_id).unwrap().children.retain(|id| *id != tag_id);
    let scene_without = editor.capture_tree(&tree, None, &output.join("scene-without-capsule.png"))?;
    let changed = scene_with.enumerate_pixels().filter(|&(x, y, pixel)| pixel != scene_without.get_pixel(x, y) && bounds.contains(x as f32 + 0.5, y as f32 + 0.5)).count();
    require(changed > 100, format!("Scene capsule produced only {changed} changed pixels"))?;

    let tree = crate::headless_canvas::author_reveal(&mut editor, BUTTON);
    let banner = tree.iter().find_map(|(_, node)| (node.name == "Lbl_VListEmptyBanner").then_some(node)).ok_or("missing empty-state summary")?;
    let WidgetKind::Label { text, .. } = &banner.kind else { return Err("empty-state summary is not text".into()); };
    require(text.split_whitespace().collect::<Vec<_>>().join(" ") == "Empty State (N = 0) · Content H = 0.0 px · 0 Active / 0 Free Pooled" && banner.computed_rect.height > 0.0, "incorrect empty-state summary")?;
    let initial = depth(&editor)?;
    click(&mut editor, BUTTON)?;
    require(editor.app.world.get::<me_scene::UiVirtualList>(owner).unwrap().item_count == 20 && depth(&editor)? == initial + 1, "demo button did not set 20 rows in one transaction")?;
    require(rect(&mut editor, BUTTON).is_err(), "empty-state button persisted with 20 rows")?;
    undo(&mut editor)?;
    require(editor.app.world.get::<me_scene::UiVirtualList>(owner).unwrap().item_count == 0 && depth(&editor)? == initial, "one undo did not restore zero rows")?;
    inspector_rect(&mut editor, BUTTON)?;

    editor.state.dock.maximized = Some(me_ui::DockTab::new("game_view", "Game", true));
    let game_bounds = rect(&mut editor, "game_view")?;
    require(rect(&mut editor, TAG).is_err(), "Scene capsule exists in the Game view")?;
    let game_selected = editor.capture(&output.join("game-selected.png"))?;
    editor.state.select_entity(None, &editor.app);
    let game_unselected = editor.capture(&output.join("game-unselected.png"))?;
    let game_changed = game_selected.enumerate_pixels().filter(|&(x, y, pixel)| pixel != game_unselected.get_pixel(x, y) && game_bounds.contains(x as f32 + 0.5, y as f32 + 0.5)).count();
    require(game_changed == 0, format!("Game selection changed {game_changed} viewport pixels"))?;

    editor.state.select_entity(Some(owner), &editor.app);
    crate::headless_canvas::set_narrow_inspector(&mut editor);
    let button = rect(&mut editor, BUTTON)?;
    let body = rect(&mut editor, "InspectorBody")?;
    require(button.x >= body.x && button.x + button.width <= body.x + body.width, "demo button overflows the 200 px Inspector")?;
    editor.state.insp_scroll = (editor.state.insp_scroll + center(button)[1] - center(body)[1]).max(0.0);
    let tree = editor.tree();
    let button = crate::controls_ctx::find_named_rect(&tree, BUTTON).ok_or("missing narrow demo button")?;
    let [x, y] = center(button);
    let hit = crate::controls::hover_name(&tree, x, y);
    require(hit == BUTTON, format!("200 px Inspector demo button at ({x}, {y}) is covered by {hit:?}"))?;
    println!("Scene capsule: {changed} changed pixels; Game: {game_changed}; Inspector click/undo: 0 -> 20 -> 0; demo button fits 200 px");
    Ok(())
}

fn drag(editor: &mut Verification, field: &str, cancel: bool) -> Result {
    let point = center(inspector_rect(editor, field)?);
    editor.pointer(point, ElementState::Pressed);
    for delta in [8.0, 16.0, 24.0] { editor.move_cursor([point[0] + delta, point[1]]); }
    if cancel {
        editor.controls.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
    }
    editor.pointer([point[0] + 24.0, point[1]], ElementState::Released);
    Ok(())
}

fn fields(project: &Path) -> Result {
    let mut editor = open(project)?;
    let content = replay::named(&mut editor.app.world, "Content")?;
    let authored = *editor.app.world.get::<RectTransform>(content).ok_or("missing authored Content.RectTransform")?;
    for field in ["Input_VListRowHeight", "Input_VListOverscan", "Input_VListMaxPoolExtra"] {
        let before = snapshot(&mut editor);
        let history = depth(&editor)?;
        drag(&mut editor, field, false)?;
        let after = snapshot(&mut editor);
        require(depth(&editor)? == history + 1 && before != after, format!("{field} did not commit one edit"))?;
        require(editor.app.world.get::<RectTransform>(content) == Some(&authored), format!("{field} changed authored Content geometry"))?;
        undo(&mut editor)?;
        require(snapshot(&mut editor) == before, format!("{field} Undo was lossy"))?;
        require(editor.state.redo(&mut editor.app).is_some() && snapshot(&mut editor) == after, format!("{field} Redo was lossy"))?;
    }
    Ok(())
}

fn creation(project: &Path) -> Result {
    for entry in ["Menu_GameObject", "Hier_Create", "Hierarchy context", "Scene context"] {
        create_from(project, entry).map_err(|error| format!("{entry}: {error}"))?;
    }
    Ok(())
}

fn create_from(project: &Path, entry: &str) -> Result {
    let mut editor = open(project)?;
    let canvas = select(&mut editor, "Root_Canvas")?;
    editor.app.world.spawn((SceneName("EventSystem".into()), LocalTransform::default()));
    let before = snapshot(&mut editor);
    let history = depth(&editor)?;
    if matches!(entry, "Hierarchy context" | "Scene context") {
        let target = if entry == "Hierarchy context" { format!("EntityRow_{}", canvas.to_bits()) } else { "scene_view".into() };
        let point = center(rect(&mut editor, &target)?);
        editor.move_cursor(point);
        let tree = editor.tree();
        for action in [ElementState::Pressed, ElementState::Released] {
            editor.controls.handle_mouse_button(MouseButton::Right, action, &tree, &mut editor.state, &mut editor.app, None);
        }
        if entry == "Scene context" { click(&mut editor, "MenuSub_scene-create")?; }
    } else { click(&mut editor, entry)?; }
    click(&mut editor, if entry == "Scene context" { "MenuNestedSub_go-ui" } else { "MenuSub_go-ui" })?;
    click(&mut editor, "Menu_CreateUiVirtualList")?;
    let root = editor.state.selected.ok_or("creation did not select the preset root")?;
    let world = &mut editor.app.world;
    let content = me_scene::CanvasBindingSlot::ScrollContent.resolve(world, root).map_err(|_| "preset has no ScrollRect Content binding")?;
    let template = world.query::<(Entity, &ParentEntity, &me_scene::SceneName, &SceneActive)>().iter(world)
        .find_map(|(entity, parent, name, active)| (parent.0 == root && name.0 == "RowTemplate" && !active.0).then_some(entity))
        .ok_or("preset is missing a hidden RowTemplate outside Content")?;
    require(world.get::<me_scene::UiVirtualList>(root).is_some_and(|list| list.item_count == 20), "preset did not configure twenty static rows")?;
    require(template != content && depth(&editor)? == history + 1, "creation did not use one transaction")?;
    editor.state.sync_game_slot(&mut editor.app, UiRect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 });
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    require(runtime.virtual_list_state(root).is_some_and(|state| state.active_count > 0 && state.visible_keys.first().is_some_and(|key| key.0 == "row_0000")), "preset did not show its static rows in the viewport")?;
    require(snapshot(&mut editor).entities.len() == before.entities.len() + 5, "creation did not add exactly five authored entities")?;
    undo(&mut editor)?;
    require(snapshot(&mut editor) == before, "single Undo did not restore the original scene")
}

fn templates(project: &Path) -> Result {
    let mut editor = open(project)?;
    require(!template_active(&mut editor)?, "author source template should start hidden")?;
    click(&mut editor, "Btn_VListEditTemplate")?;
    require(template_active(&mut editor)?, "Edit Template did not reveal the source")?;
    click(&mut editor, "Btn_VListHideTemplate")?;
    require(!template_active(&mut editor)?, "Hide Template did not conceal the source")?;
    click(&mut editor, "Btn_VListEditTemplate")?;
    let baseline_dirty = editor.state.scene_dirty;
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.sync_game_slot(&mut editor.app, UiRect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 });
    require(!template_active(&mut editor)?, "Play rendered the authored source while editing")?;
    editor.state.exit_play_mode(&mut editor.app);
    require(template_active(&mut editor)? && editor.state.scene_dirty == baseline_dirty, "Stop failed to restore the source edit state")?;
    let mut editor = open(project)?;
    let root = replay::named(&mut editor.app.world, "Scroll_Root")?;
    let old_template = me_scene::CanvasBindingSlot::VirtualListRowTemplate.resolve(&editor.app.world, root).ok();
    let original = snapshot(&mut editor);
    let history = depth(&editor)?;
    let prefab = project.join(super::PACK).join("prefabs/VirtualRowItem.prefab.ron");
    editor.state.open_folder(prefab.parent().unwrap().to_owned());
    let index = editor.state.project_items().iter().position(|asset| asset.path == prefab).ok_or("missing row Prefab in Project panel")?;
    let from = center(rect(&mut editor, &format!("ProjItem_{index}"))?);
    let to = center(inspector_rect(&mut editor, "Slot_VListRowTemplate")?);
    editor.pointer(from, ElementState::Pressed);
    editor.pointer(to, ElementState::Released);
    let world = &editor.app.world;
    let bound = me_scene::CanvasBindingSlot::VirtualListRowTemplate.resolve(world, root).map_err(|_| "Prefab drop did not bind a template")?;
    require(Some(bound) != old_template, format!("Prefab drop kept the original binding; last Editor log: {:?}", editor.state.console_logs.back().map(|entry| &entry.message)))?;
    require(world.get::<ParentEntity>(bound).is_some_and(|parent| parent.0 == root) && world.get::<SceneActive>(bound).is_some_and(|active| !active.0), "Prefab drop did not attach a hidden template outside Content")?;
    require(depth(&editor)? == history + 1 && snapshot(&mut editor).entities.len() > original.entities.len(), "Prefab drop did not instantiate and bind in one transaction")?;
    undo(&mut editor)?;
    require(snapshot(&mut editor) == original, "Undo did not undo the Prefab drop")
}

fn template_active(editor: &mut Verification) -> Result<bool> {
    let template = replay::named(&mut editor.app.world, "RowTemplate")?;
    Ok(editor.app.world.get::<SceneActive>(template).is_none_or(|active| active.0))
}

fn cancel_and_reconnect(project: &Path) -> Result {
    let mut editor = open(project)?;
    click(&mut editor, "Btn_VListCount3")?;
    let original = snapshot(&mut editor);
    let history = depth(&editor)?;
    drag(&mut editor, "Input_VListRowHeight", true)?;
    require(depth(&editor)? == history && snapshot(&mut editor) == original, "Esc committed or changed a field drag")?;
    select(&mut editor, "RowTemplate")?;
    editor.state.delete_selected(&mut editor.app);
    select(&mut editor, "Scroll_Root")?;
    let missing = editor.tree().iter().any(|(_, node)| node.name == "Slot_VListRowTemplate::lbl"
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Missing (#33)"));
    require(missing, "deleted template did not show Missing (#33)")?;
    undo(&mut editor)?;
    require(snapshot(&mut editor) == original, "single Undo did not restore the deleted template binding")?;
    let root = replay::named(&mut editor.app.world, "Scroll_Root")?;
    editor.state.sync_game_slot(&mut editor.app, UiRect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 });
    require(editor.app.world.resource::<CanvasRuntime>().virtual_list_state(root).is_some_and(|state| state.active_count == 3),
        "Undo restored the template binding without restoring the three rendered rows")
}

fn conflict_badge(editor: &mut Verification) -> Result {
    require(editor.tree().iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if matches!(text.as_str(), "!VList" | "!VL"))),
        "Hierarchy did not flag the virtual-list topology conflict")
}

fn conflicts(project: &Path) -> Result {
    let mut editor = open(project)?;
    let content = replay::named(&mut editor.app.world, "Content")?;
    let root = replay::named(&mut editor.app.world, "Scroll_Root")?;
    let template = replay::named(&mut editor.app.world, "RowTemplate")?;
    editor.app.world.entity_mut(content).insert(UiLayoutGroup { kind: LayoutGroupKind::Vertical(Default::default()), ..Default::default() });
    conflict_badge(&mut editor)?;
    let history = depth(&editor)?;
    click(&mut editor, "Btn_VListDisableContentLayout")?;
    require(depth(&editor)? == history + 1 && editor.app.world.get::<UiLayoutGroup>(content).is_some_and(|layout| !layout.enabled), "layout conflict repair did not commit one edit")?;
    undo(&mut editor)?;
    require(editor.app.world.get::<UiLayoutGroup>(content).is_some_and(|layout| layout.enabled), "Undo did not restore conflicting layout")?;
    editor.app.world.entity_mut(content).remove::<UiLayoutGroup>();
    editor.state.reparent_entity(template, Some(content), &mut editor.app);
    select(&mut editor, "Scroll_Root")?;
    conflict_badge(&mut editor)?;
    let history = depth(&editor)?;
    click(&mut editor, "Btn_VListMoveTplOut")?;
    require(depth(&editor)? == history + 1 && editor.app.world.get::<ParentEntity>(template).is_some_and(|parent| parent.0 == root) && !template_active(&mut editor)?, "template topology repair failed")?;
    undo(&mut editor)?;
    require(editor.app.world.get::<ParentEntity>(template).is_some_and(|parent| parent.0 == content), "Undo did not restore the topology conflict")
}

fn row_focus(project: &Path) -> Result {
    let mut editor = crate::headless_input_actions::Replay::new(project, [1280, 720]);
    editor.state.open_scene_document(Path::new(SCENE), &mut editor.app)?;
    let template = replay::named(&mut editor.app.world, "RowTemplate")?;
    let rect = |x| RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0],
        anchored_position: [x, -10.0], size_delta: [100.0, 30.0], ..Default::default() };
    editor.app.world.spawn((SceneName("FocusProbeInput".into()), LocalTransform::default(), ParentEntity(template), rect(100.0), UiInputField::default()));
    let dropdown = UiDropdown { options: vec![DropdownOption { text: "Probe".into(), ..Default::default() }], ..Default::default() };
    editor.app.world.spawn((SceneName("FocusProbeDropdown".into()), LocalTransform::default(), ParentEntity(template), rect(220.0), dropdown));
    editor.play();
    editor.tick()?;
    editor.click([700.0, 200.0]);
    editor.tick()?;
    editor.state.sync_game_slot(&mut editor.app, editor.slot);
    let owner = replay::named(&mut editor.app.world, "Scroll_Root")?;

    let (input, point) = focus_control::<UiInputField>(&mut editor, "FocusProbeInput", 0)?;
    editor.click(point);
    editor.event(CanvasEvent::Ime(ImeEvent::Commit("committed".into())))?;
    editor.tick()?;
    editor.event(CanvasEvent::Ime(ImeEvent::Preedit("draft".into(), Some((0, 5)))))?;
    editor.tick()?;
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    require(runtime.focused_input() == Some(input) && runtime.input_is_composing(), "row input did not receive IME preedit")?;
    focus_scroll(&mut editor, owner, 600.0)?;
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    require(!runtime.input_is_composing() && runtime.focused_input().is_none() && !runtime.nav_ime_request(&editor.app.world).allowed, "scrolling away did not release row IME")?;
    focus_scroll(&mut editor, owner, 0.0)?;
    let (input, _) = focus_control::<UiInputField>(&mut editor, "FocusProbeInput", 0)?;
    require(editor.app.world.get::<UiInputField>(input).is_some_and(|field| field.text == "committed"), "row input lost committed text or saved preedit")?;

    let (dropdown, point) = focus_control::<UiDropdown>(&mut editor, "FocusProbeDropdown", 0)?;
    editor.click(point);
    require(editor.app.world.resource::<CanvasRuntime>().open_dropdown().is_some_and(|popup| popup.host.entity == dropdown), "row dropdown did not open")?;
    focus_scroll(&mut editor, owner, 600.0)?;
    require(editor.app.world.resource::<CanvasRuntime>().open_dropdown().is_none(), "recycled row left a dropdown popup")?;

    focus_scroll(&mut editor, owner, 0.0)?;
    let (input, point) = focus_control::<UiInputField>(&mut editor, "FocusProbeInput", 4)?;
    editor.click(point);
    require(editor.app.world.resource::<CanvasRuntime>().focused_entity() == Some(input), "bottom visible input did not receive focus")?;
    editor.event(CanvasEvent::Key { key: me_platform::KeyCode::ArrowDown, phase: KeyPhase::Tap, modifiers: Default::default() })?;
    editor.tick()?;
    editor.state.sync_game_slot(&mut editor.app, editor.slot);
    let (next, _) = focus_control::<UiInputField>(&mut editor, "FocusProbeInput", 5)?;
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    require(runtime.focused_input() == Some(next) && runtime.virtual_list_state(owner).is_some_and(|state| state.scroll_offset_y == 50.0), "ArrowDown failed to focus the same slot in the next row with minimum scroll")
}

fn focus_scroll(editor: &mut crate::headless_input_actions::Replay, owner: Entity, offset: f32) -> Result {
    editor.app.world.resource_mut::<CanvasRuntime>().request_virtual_list_scroll(owner, CanvasVirtualListScroll::Offset(offset));
    editor.state.sync_game_slot(&mut editor.app, editor.slot);
    editor.state.sync_replay_ime(&mut editor.app);
    require(editor.app.world.resource::<CanvasRuntime>().virtual_list_state(owner).is_some_and(|state| state.scroll_offset_y == offset),
        format!("row focus changed requested scroll offset {offset}"))
}

fn focus_control<C: me_ecs::Component>(editor: &mut crate::headless_input_actions::Replay, name: &str, index: usize) -> Result<(Entity, [f32; 2])> {
    let world = &mut editor.app.world;
    let mut query = world.query_filtered::<(Entity, &SceneName), me_ecs::With<C>>();
    let frame = world.resource::<CanvasRuntime>().frame();
    let entity = query.iter(world).find_map(|(entity, target)| (target.0 == name
        && frame.virtual_row_identity(world, entity).is_some_and(|row| row.index == index)).then_some(entity))
        .ok_or_else(|| format!("missing {name} in row {index}"))?;
    let point = frame.clipped_screen_rect(entity).map(center).ok_or_else(|| format!("{name} in row {index} is clipped"))?;
    Ok((entity, point))
}

fn narrow(project: &Path) -> Result {
    let mut editor = open(project)?;
    rect(&mut editor, "Input_VListRowHeight")?;
    crate::headless_canvas::set_narrow_inspector(&mut editor);
    let body = rect(&mut editor, "InspectorBody")?;
    require((body.width - 200.0).abs() <= 1.0, format!("Inspector body width is {}", body.width))?;
    let content = replay::named(&mut editor.app.world, "Content")?;
    editor.app.world.entity_mut(content).insert(UiLayoutGroup { kind: LayoutGroupKind::Vertical(Default::default()), ..Default::default() });
    let tree = editor.tree();
    let ids = ["Input_VListPadLeft", "Input_VListPadRight", "Input_VListPadTop", "Input_VListPadBottom",
        "Btn_VListCount0", "Btn_VListCount3", "Btn_VListCount20", "Btn_VListCount10k", "Slot_VListRowTemplate", "Btn_VListDisableContentLayout"];
    let mut controls = Vec::new();
    for id in ids {
        let node = tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).ok_or_else(|| format!("missing narrow control {id}"))?;
        let rect = node.computed_rect;
        require(rect.width > 0.0 && rect.x >= body.x && rect.x + rect.width <= body.x + body.width, format!("{id} overflows Inspector"))?;
        if id.starts_with("Btn_") || id.starts_with("Slot_") {
            require(node.children.iter().filter_map(|id| tree.get(*id)).all(|child| child.name.contains("::")), format!("{id} has a child that blocks hit bubbling"))?;
        }
        for other in &controls {
            let other: &UiRect = other;
            require(rect.x >= other.x + other.width || other.x >= rect.x + rect.width
                || rect.y >= other.y + other.height || other.y >= rect.y + rect.height, format!("{id} overlaps another control"))?;
        }
        controls.push(rect);
    }
    for (_, node) in tree.iter().filter(|(_, node)| node.name.contains("VList")) {
        let rect = node.computed_rect;
        if rect.width > 0.0 && rect.height > 0.0 && rect.width.min(rect.height) <= 4.0 {
            require(node.style.corner_radius == 0.0, format!("{} has a rounded fine edge", node.name))?;
        }
    }
    Ok(())
}

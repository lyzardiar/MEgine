use super::*;
use crate::{controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput};
use me_audio::{AudioListener, AudioSource};
use me_base::Vec3;
use me_render::Camera3D;
use me_scene::resolve_scene_audio_listener;
use me_ui::{UiRect, UiTree, WidgetKind, dock::{DockNode, DockTab, SplitAxis}};
use winit::{event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

const WIDE: [u32; 2] = [1440, 900];
const NARROW: [u32; 2] = [880, 640];

#[path = "visual.rs"]
pub(super) mod visual;

pub(super) fn dock(state: &mut EditorState, width: u32, inspector: f32, view: &str) {
    let tabs = |id, label| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, label, true)], active: 0 });
    let split = crate::dock_host::DOCK_SPLIT_PX;
    let left = 172.0;
    let rest = width as f32 - left - 2.0 * split;
    state.show_activity_bar = false;
    state.dock.maximized = None;
    state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (left + 0.25) / (width as f32 - split), first: tabs("hierarchy", "Hierarchy"),
        second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (rest - inspector + 0.25) / rest,
            first: tabs(view, if view == "scene_view" { "Scene" } else { "Game" }), second: tabs("inspector", "Inspector") }) };
}

impl Editor {
    pub(super) fn tree(&mut self, [width, height]: [u32; 2]) -> UiTree {
        crate::workspace::layout_published_workspace(&mut self.app, &mut self.state, width as f32, height as f32)
    }
    pub(super) fn pose(&mut self) {
        self.state.scene_is_2d = true;
        self.state.cam_target = Vec3::new(-6.0, 0.0, 0.0);
        self.state.cam_distance = 75.0;
        self.state.show_gizmos = true;
        self.state.selected_asset = None;
    }
    fn setup_ui(&mut self, id: u64) -> Result {
        dock(&mut self.state, WIDE[0], 380.0, "scene_view");
        self.pose();
        self.select(id)?;
        Ok(())
    }
    fn move_to(&mut self, tree: &UiTree, [x, y]: [f32; 2]) {
        self.controls.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
    }
    fn edge(&mut self, tree: &UiTree, button: MouseButton, edge: ElementState) {
        self.controls.handle_mouse_button(button, edge, tree, &mut self.state, &mut self.app, None);
    }
    fn key(&mut self, code: KeyCode, mods: ModifiersState, text: Option<&str>) {
        self.controls.modifiers = mods;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: if pressed { text } else { None } }, &mut self.state, &mut self.app, None);
        }
        self.controls.modifiers = ModifiersState::empty();
    }
    pub(super) fn reveal(&mut self, size: [u32; 2], id: &str) -> Result<(UiTree, [f32; 2])> {
        for _ in 0..4 {
            let tree = self.tree(size);
            let point = center(rect(&tree, id)?);
            if hover_name(&tree, point[0], point[1]) == id { return Ok((tree, point)); }
            let pane = rect(&tree, "InspectorBody")?;
            let [x, y] = center(pane);
            if pane.contains(point[0], point[1]) { break; }
            let offset = self.state.insp_scroll;
            self.move_to(&tree, [x, y]);
            self.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, (y - point[1]) / 66.0), Some(&tree), &mut self.state, &mut self.app);
            if self.state.insp_scroll == offset { break; }
        }
        Err(format!("could not hit {id}"))
    }
    fn click_at_size(&mut self, size: [u32; 2], id: &str) -> Result {
        let (tree, point) = self.reveal(size, id)?;
        self.move_to(&tree, point);
        self.edge(&tree, MouseButton::Left, ElementState::Pressed);
        self.edge(&tree, MouseButton::Left, ElementState::Released);
        Ok(())
    }
    fn click(&mut self, id: &str) -> Result { self.click_at_size(WIDE, id) }
    fn number(&mut self, id: &str, text: &str, confirm: bool) -> Result {
        self.click(id)?;
        self.key(KeyCode::Digit1, ModifiersState::empty(), Some(text));
        require(self.state.audio.number.as_ref().is_some_and(|draft| draft.id == id && draft.text == text), format!("{id} did not receive text {text}"))?;
        if confirm { self.key(KeyCode::Enter, ModifiersState::empty(), None); }
        Ok(())
    }
    fn undo(&mut self) { self.key(KeyCode::KeyZ, ModifiersState::CONTROL, None); }
    fn distances(&mut self) -> Result<[f32; 2]> {
        let entity = self.entity(100)?;
        let source = self.app.world.get::<AudioSource>(entity).ok_or("missing beacon AudioSource")?;
        Ok([source.min_distance, source.max_distance])
    }
    pub(super) fn set_cameras(&mut self, west: bool, east: bool) -> Result {
        for (id, active) in [(10, west), (20, east)] {
            let entity = self.entity(id)?;
            self.app.world.get_mut::<Camera3D>(entity).ok_or("fixture camera missing")?.active = active;
        }
        self.app.tick_edit_only();
        Ok(())
    }
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> { find_named_rect(tree, id).ok_or_else(|| format!("missing control {id}")) }
fn center(r: UiRect) -> [f32; 2] { [r.x + r.width / 2.0, r.y + r.height / 2.0] }
fn contains(tree: &UiTree, id: &str) -> bool { tree.iter().any(|(_, node)| node.name == id) }
fn label_text(tree: &UiTree, pattern: &str) -> bool {
    tree.iter().any(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } => text.contains(pattern),
        WidgetKind::Button { label, .. } => label.contains(pattern),
        _ => false,
    })
}
pub(super) fn readout(tree: &UiTree) -> Result<String> {
    let labels: Vec<_> = tree.iter().filter(|(_, node)| node.name.starts_with("AudioSpatialReadout")).filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()), _ => None,
    }).collect();
    require(!labels.is_empty(), "missing AudioSpatialReadout label")?;
    Ok(labels.join(" "))
}

pub(super) fn entrypoints(editor: &mut Editor) -> Result<Value> {
    editor.setup_ui(100)?;
    rect(&editor.tree(WIDE), "Fold_Audio")?;
    let original = editor.state.selected;
    let history = editor.history();
    editor.click("Menu_Component")?;
    editor.click("MenuSub_audio")?;
    let menu = editor.tree(WIDE);
    let disabled = menu.iter().filter(|(_, node)| node.name.contains("_Disabled_")).any(|(_, node)| {
        let labels: Vec<_> = node.children.iter().filter_map(|&id| match &menu.get(id)?.kind {
            WidgetKind::Label { text, .. } => Some(text.as_str()), _ => None,
        }).collect();
        labels.contains(&"Audio Source") && labels.contains(&"Already added")
    });
    require(disabled && !contains(&menu, "AddComp_AudioSrc"), "duplicate source did not show its disabled entry")?;
    editor.state.close_menus();
    editor.command("AddComp_AudioSrc")?;
    require(editor.history() == history, "duplicate Add Component changed the scene")?;
    editor.select(10)?;
    rect(&editor.tree(WIDE), "Fold_AudioLst")?;
    editor.command("CreateCameraBtn")?;
    let camera = editor.state.selected.ok_or("CreateCameraBtn did not select camera")?;
    require(editor.app.world.get::<Camera3D>(camera).is_some() && editor.app.world.get::<AudioListener>(camera).is_none(), "auxiliary camera acquired a listener")?;
    editor.command("AddComp_AudioLst")?;
    require(editor.app.world.get::<AudioListener>(camera).is_some(), "AddComp_AudioLst did not attach")?;
    editor.undo();
    require(editor.app.world.get::<AudioListener>(camera).is_none(), "listener attachment did not undo")?;
    let tree = editor.tree(WIDE);
    let path = editor.root.join("audio/sfx_beacon_tone.wav");
    let point = center(rect(&tree, &format!("EntityRow_{}", camera.to_bits()))?);
    let before_drop = editor.history()[0];
    require(crate::state::audio::input::drop_asset(&tree, point, &mut editor.state, &mut editor.app, &path)
        && editor.app.world.get::<AudioSource>(camera).is_some() && editor.history()[0] == before_drop + 1, "audio drop did not attach in one transaction")?;
    editor.undo();
    require(editor.app.world.get::<AudioSource>(camera).is_none() && editor.history()[0] == before_drop, "one undo did not revert the drop")?;
    editor.select(10)?;
    editor.command("AddComp_AudioSrc")?;
    let selected = editor.state.selected.ok_or("missing camera selection")?;
    require(editor.app.world.get::<AudioSource>(selected).is_some(), "AddComp_AudioSrc did not attach")?;
    for (id, listener) in [("CreateAudioBtn", false), ("CreateAudioListenerBtn", true)] {
        editor.command(id)?;
        let new = editor.state.selected.ok_or("creation did not select")?;
        require(Some(new) != original && if listener { editor.app.world.get::<AudioListener>(new).is_some() } else { editor.app.world.get::<AudioSource>(new).is_some() }, format!("{id} did not create its component"))?;
    }
    Ok(json!({"creation": ["CreateAudioBtn", "CreateAudioListenerBtn"], "attachment": ["AddComp_AudioSrc", "AddComp_AudioLst"], "duplicate_undo_delta": 0, "drop_undo_delta": 1, "auxiliary_camera_listener": false}))
}

pub(super) fn range(editor: &mut Editor) -> Result<Value> {
    editor.setup_ui(100)?;
    let initial = editor.distances()?;
    let history = editor.history()[0];
    editor.number("AudioEdit_MinDist", "25", true)?;
    require(editor.distances()? == [25.0, 25.01] && editor.history()[0] == history + 1, "min did not push max in one transaction")?;
    editor.undo();
    require(editor.distances()? == initial && editor.history()[0] == history, "distance pair did not undo atomically")?;
    editor.number("AudioEdit_MaxDist", "1", true)?;
    require(editor.distances()? == [2.0, 2.01], "max did not clamp to min + 0.01")?;
    editor.undo();
    editor.number("AudioEdit_MinDist", "abc", false)?;
    let invalid_tree = editor.tree(WIDE);
    require(invalid_tree.iter().any(|(_, node)| node.name == "AudioEdit_MinDist" && node.style.border_color == crate::theme_ext::pk::ERR), "invalid input lacks its error border")?;
    editor.key(KeyCode::Enter, ModifiersState::empty(), None);
    require(editor.distances()? == initial && editor.history()[0] == history, "invalid text wrote distances")?;
    editor.key(KeyCode::Escape, ModifiersState::empty(), None);
    require(editor.state.audio.number.is_none() && editor.distances()? == initial && editor.history()[0] == history, "Escape changed range or history")?;

    let file = editor.root.join("scenes/DirtyRange.mscene.ron");
    let original = fs::read_to_string(editor.root.join(SCENE)).map_err(err)?;
    let invalid = original.replacen("min_distance: 2.0, max_distance: 22.0", "min_distance: 15.0, max_distance: 5.0", 1);
    require(invalid != original, "dirty range fixture substitution failed")?;
    fs::write(&file, invalid).map_err(err)?;
    editor.state.open_scene_document(&file, &mut editor.app)?;
    editor.select(100)?;
    require(!editor.state.scene_dirty, "opening reverse range marked the scene dirty")?;
    rect(&editor.tree(WIDE), "AudioInvalidRangeBanner")?;
    let before = editor.history()[0];
    editor.click("AudioFixRangeBtn")?;
    require(editor.distances()? == [15.0, 15.01] && editor.history()[0] == before + 1, "Normalize Range did not persist one valid transaction")?;
    Ok(json!({"min_pushes_max": [25.0, 25.01], "max_clamp": [2.0, 2.01], "invalid_escape_undo_delta": 0, "normalized": [15.0, 15.01]}))
}

pub(super) fn bypass(editor: &mut Editor) -> Result<Value> {
    editor.setup_ui(100)?;
    let initial = editor.distances()?;
    editor.click("AudioSpatialToggle")?;
    let tree = editor.tree(WIDE);
    require(!contains(&tree, "AudioEdit_MinDist") && !contains(&tree, "AudioEdit_MaxDist"), "bypass retained distance controls")?;
    require(editor.distances()? == initial, "bypass changed authoring distance")?;
    editor.click("AudioSpatialToggle")?;
    require(editor.distances()? == initial, "re-enabling spatial changed authoring distance")?;
    rect(&editor.tree(WIDE), "AudioEdit_MinDist")?;
    Ok(json!({"retained": initial, "fixed_step_reference": "SP-03g"}))
}

pub(super) fn arbitration(editor: &mut Editor) -> Result<Value> {
    editor.setup_ui(10)?;
    require(label_text(&editor.tree(WIDE), "Tier 0"), "primary badge missing")?;
    editor.select(20)?;
    require(label_text(&editor.tree(WIDE), "Standby on Inactive Camera"), "standby badge missing")?;
    let warnings = editor.audio().stats().listener_conflict_warnings;
    editor.command("PlayButton")?;
    editor.app.tick_fixed_once();
    editor.set_cameras(false, true)?;
    editor.app.tick_fixed_once();
    let standby_warnings = editor.audio().stats().listener_conflict_warnings - warnings;
    require(editor.audio().listener_telemetry().active_record_id == Some(20) && standby_warnings == 0, "standby switch misreported")?;
    editor.command("StopButton")?;
    editor.set_cameras(false, false)?;
    editor.select(10)?;
    let tied = resolve_scene_audio_listener(&editor.app.world);
    require(tied.tier == Some(1) && tied.conflict_record_ids == [10, 20] && label_text(&editor.tree(WIDE), "Active Winner"), "Tier 1 tie did not show the winner")?;
    editor.select(20)?;
    require(label_text(&editor.tree(WIDE), "Shadowed"), "Tier 1 tie did not show the shadowed listener")?;
    editor.click("AudioLstEnabledToggle")?;
    editor.select(10)?;
    require(label_text(&editor.tree(WIDE), "Tier 1") && resolve_scene_audio_listener(&editor.app.world).tier == Some(1), "Tier 1 fallback missing")?;
    editor.select(20)?;
    require(label_text(&editor.tree(WIDE), "Listener Disabled"), "disabled badge missing")?;
    let west = editor.select(10)?;
    let parent = editor.app.world.spawn(me_ecs::SceneActive(false)).id();
    editor.app.world.entity_mut(west).insert(me_ecs::ParentEntity(parent));
    require(label_text(&editor.tree(WIDE), "Inactive in Hierarchy") && resolve_scene_audio_listener(&editor.app.world).active.is_none(), "inactive ancestor did not suppress listener")?;
    editor.app.world.entity_mut(west).remove::<me_ecs::ParentEntity>();
    editor.set_cameras(true, false)?;
    editor.select(30)?;
    editor.click("AudioLstEnabledToggle")?;
    let same_tier = resolve_scene_audio_listener(&editor.app.world);
    require(same_tier.tier == Some(0) && same_tier.conflict_record_ids == [10, 30] && label_text(&editor.tree(WIDE), "Shadowed"),
        "independent listener and primary camera did not share Tier 0")?;
    Ok(json!({"standby_conflicts": standby_warnings, "tier_1_tie": tied.conflict_record_ids, "independent_conflict": same_tier.conflict_record_ids,
        "badges": ["Tier 0", "Standby", "Tier 1", "Disabled", "Inactive"]}))
}

pub(super) fn conflict(editor: &mut Editor) -> Result<Value> {
    editor.setup_ui(20)?;
    editor.set_cameras(true, true)?;
    require(label_text(&editor.tree(WIDE), "Shadowed"), "shadowed conflict badge missing")?;
    editor.select(10)?;
    require(label_text(&editor.tree(WIDE), "Active Winner"), "winner conflict badge missing")?;
    let before_play = editor.audio().stats().listener_conflict_warnings;
    editor.command("PlayButton")?;
    for _ in 0..3 { editor.app.tick_fixed_once(); }
    let warnings = editor.audio().stats().listener_conflict_warnings - before_play;
    require(warnings == 1, format!("expected one deduplicated conflict, got {warnings}"))?;
    editor.command("StopButton")?;
    editor.select(20)?;
    let before = editor.history()[0];
    editor.click("AudioLstMakeOnlyActiveBtn")?;
    let resolved = resolve_scene_audio_listener(&editor.app.world);
    require(resolved.active_record_id == Some(20) && resolved.conflict_record_ids.is_empty() && editor.history()[0] == before + 1, "Make Primary did not resolve in one transaction")?;
    editor.undo();
    let restored = resolve_scene_audio_listener(&editor.app.world);
    require(restored.active_record_id == Some(10) && restored.conflict_record_ids == [10, 20] && editor.history()[0] == before, "undo did not restore conflict")?;
    editor.select(10)?;
    editor.click("AudioLstDisableOthersBtn")?;
    let resolved = resolve_scene_audio_listener(&editor.app.world);
    require(resolved.active_record_id == Some(10) && resolved.conflict_record_ids.is_empty() && editor.history()[0] == before + 1, "Disable Other Listeners did not resolve in one transaction")?;
    editor.undo();
    require(resolve_scene_audio_listener(&editor.app.world) == restored && editor.history()[0] == before, "undo did not restore conflicts after disabling other listeners")?;
    Ok(json!({"warnings": warnings, "make_primary_winner": 20, "disable_others_winner": 10, "winner_after_undo": 10, "undo_transactions_per_action": 1}))
}

pub(super) fn fallback(editor: &mut Editor) -> Result<Value> {
    editor.setup_ui(100)?;
    for id in [10, 20, 30] {
        let entity = editor.entity(id)?;
        editor.app.world.get_mut::<AudioListener>(entity).ok_or("fixture listener missing")?.enabled = false;
    }
    editor.app.tick_edit_only();
    rect(&editor.tree(WIDE), "AudioNoListenerBanner")?;
    let before_play = editor.audio().stats().no_active_listener_warnings;
    editor.command("PlayButton")?;
    for _ in 0..3 { editor.app.tick_fixed_once(); }
    let warnings = editor.audio().stats().no_active_listener_warnings - before_play;
    let listener = editor.audio().listener_telemetry();
    require(warnings == 1 && listener.active.is_none() && listener.position == Vec3::ZERO && listener.right == Vec3::X, "fallback pose or warning count mismatch")?;
    require(editor.voice(100)?.cursor == (3 * STEP_FRAMES) as u64, "voice did not advance in fallback")?;
    editor.command("StopButton")?;
    editor.select(100)?;
    let before = editor.history()[0];
    editor.click("AudioFixEnableExistingLstBtn")?;
    require(resolve_scene_audio_listener(&editor.app.world).active.is_some() && !contains(&editor.tree(WIDE), "AudioNoListenerBanner")
        && editor.history()[0] == before + 1, "recovery did not take over in one transaction")?;
    editor.undo();
    let west = editor.entity(10)?;
    editor.app.world.entity_mut(west).remove::<AudioListener>();
    editor.app.tick_edit_only();
    editor.click("AudioFixAttachToCamBtn")?;
    require(resolve_scene_audio_listener(&editor.app.world).active_record_id == Some(10) && editor.history()[0] == before + 1,
        "attachment recovery did not take over in one transaction")?;
    Ok(json!({"fallback": {"position": [0, 0, 0], "right": [1, 0, 0], "warnings": warnings}, "enable_recovery": true, "attach_recovery": 10}))
}

pub(super) fn scene_handles(editor: &mut Editor) -> Result<Value> {
    scene_handles_at(editor, WIDE, 380.0)
}

fn scene_handles_at(editor: &mut Editor, size: [u32; 2], inspector: f32) -> Result<Value> {
    dock(&mut editor.state, size[0], inspector, "scene_view");
    editor.pose();
    editor.select(100)?;
    let entity = editor.entity(100)?;
    let position = editor.app.world.get::<me_ecs::WorldTransform>(entity).ok_or("missing source transform")?.translation();
    let initial = editor.distances()?;
    let history = editor.history()[0];
    let audio_geometry = |node: &str| node.starts_with("SceneAudio") || node.starts_with("scene_view::audio_");
    for (field, handle_id, expected, commit) in [
        (1, "SceneAudioMaxHandle_0", [2.0, 30.0], false),
        (1, "SceneAudioMaxHandle_0", [2.0, 30.0], true),
        (0, "SceneAudioMinHandle_0", [25.0, 25.01], true),
    ] {
        let dirty = editor.state.scene_dirty;
        let tree = editor.tree(size);
        for id in ["scene_view::audio_ranges::stroke", "scene_view::audio_listener_axes::stroke", "SceneAudioLinkLine::readout", "SceneAudioMinHandle_0"] {
            require(contains(&tree, id), format!("Scene audio geometry missing {id}"))?;
        }
        visual::check_capsule(&tree)?;
        let handle = center(rect(&tree, handle_id)?);
        let viewport = rect(&tree, "scene_view")?;
        let camera = editor.state.build_scene_camera(viewport.width / viewport.height);
        let (_, rotation) = editor.state.scene_camera_pose();
        let project = |radius| (camera.proj * camera.view).project_point3(position + rotation * Vec3::X * radius);
        let delta = project(expected[field]) - project(initial[field]);
        let drag = [handle[0] + delta.x * viewport.width * 0.5, handle[1] - delta.y * viewport.height * 0.5];
        editor.move_to(&tree, handle);
        editor.edge(&tree, MouseButton::Left, ElementState::Pressed);
        editor.move_to(&tree, drag);
        let preview = editor.distances()?;
        require(preview.into_iter().zip(expected).all(|(a, b)| (a - b).abs() <= 0.05) && editor.history()[0] == history && editor.state.scene_dirty == dirty,
            format!("drag preview was {preview:?}, expected {expected:?} with no transaction or dirty flag"))?;
        visual::check_capsule(&editor.tree(size))?;
        if !commit { editor.key(KeyCode::Escape, ModifiersState::empty(), None); }
        editor.edge(&tree, MouseButton::Left, ElementState::Released);
        if commit {
            require(editor.history()[0] == history + 1 && editor.distances()? == preview, "drag release did not commit the preview exactly once")?;
            editor.undo();
        } else {
            require(editor.history()[0] == history && editor.state.scene_dirty == dirty, "Escape committed a transaction")?;
        }
        require(editor.distances()? == initial && editor.history()[0] == history, "range rollback failed")?;
    }
    dock(&mut editor.state, size[0], inspector, "game_view");
    let game = editor.tree(size);
    rect(&game, "GamePane")?;
    require(!game.iter().any(|(_, node)| audio_geometry(&node.name)), "Scene authoring geometry leaked into Game")?;
    Ok(json!({"outer_target": 30.0, "inner_coupled_target": [25.0, 25.01], "escape_undo_delta": 0, "drag_undo_delta": 1, "restored": initial, "game_audio_gizmos": 0}))
}

pub(super) fn roam(editor: &mut Editor) -> Result<Value> {
    editor.setup_ui(100)?;
    editor.state.scene_is_2d = false;
    let authored = resolve_scene_audio_listener(&editor.app.world);
    let initial = readout(&editor.tree(WIDE))?;
    roam_camera(editor)?;
    require(resolve_scene_audio_listener(&editor.app.world) == authored && readout(&editor.tree(WIDE))? == initial, "editing Scene camera changed listener or readout")?;
    editor.state.game_maximize_on_play = false;
    editor.command("PlayButton")?;
    editor.command("VpTab_Scene")?;
    editor.audio_mut().set_mock_capture_capacity(STEP_FRAMES + 1);
    editor.app.tick_fixed_once();
    let _ = editor.drain_step()?;
    editor.app.tick_fixed_once();
    let pcm = editor.drain_step()?;
    let listener = editor.audio().listener_telemetry().clone();
    let read_before = readout(&editor.tree(WIDE))?;
    roam_camera(editor)?;
    editor.app.tick_fixed_once();
    let after = editor.drain_step()?;
    let (peak, rms) = me_scene::spatial_audio_replay::window_metrics(&pcm);
    let (peak_after, rms_after) = me_scene::spatial_audio_replay::window_metrics(&after);
    require(*editor.audio().listener_telemetry() == listener && readout(&editor.tree(WIDE))? == read_before
        && peak.into_iter().zip(peak_after).all(|(a, b)| (a - b).abs() <= runtime::TOLERANCE as f32)
        && rms.into_iter().zip(rms_after).all(|(a, b)| (a - b).abs() <= runtime::TOLERANCE), "Play Scene roam changed active listener, readout or audio")?;
    Ok(json!({"listener_record_id": listener.active_record_id, "readout": read_before, "before": {"peak": peak, "rms": rms}, "after": {"peak": peak_after, "rms": rms_after}}))
}

fn roam_camera(editor: &mut Editor) -> Result {
    let pose = editor.state.scene_camera_pose();
    let game_camera = crate::build_viewport_scene(&editor.app, &editor.state, false, 1.0).camera;
    let tree = editor.tree(WIDE);
    let [x, y] = center(rect(&tree, "scene_view")?);
    for button in [MouseButton::Middle, MouseButton::Right] {
        editor.move_to(&tree, [x, y]);
        editor.edge(&tree, button, ElementState::Pressed);
        editor.move_to(&tree, [x + 73.0, y + 37.0]);
        editor.edge(&tree, button, ElementState::Released);
    }
    let after = editor.state.scene_camera_pose();
    require(pose.0 != after.0 && pose.1 != after.1, "Scene input did not translate and rotate the camera")?;
    let game_after = crate::build_viewport_scene(&editor.app, &editor.state, false, 1.0).camera;
    require(game_after.position == game_camera.position && game_after.view == game_camera.view, "Scene camera input changed the Game camera")
}

pub(super) fn narrow(editor: &mut Editor) -> Result<Value> {
    dock(&mut editor.state, NARROW[0], 200.0, "scene_view");
    editor.select(100)?;
    let source = geometry(editor, &["AudioClipPickBtn", "AudioClipPingBtn", "AudioClipClearBtn", "AudioOutputGroupPickBtn",
        "AudioPlayOnAwakeToggle", "AudioLoopToggle", "AudioLoopRegionCustomToggle", "AudioEdit_Priority", "AudioEdit_Volume",
        "AudioEdit_Pitch", "AudioSpatialToggle", "AudioEdit_MinDist", "AudioEdit_MaxDist", "AudioAttenCurveBox",
        "AudioSrcPreviewSpatialToggle", "AudioSrcPreviewPlayPauseBtn", "AudioSrcPreviewStopBtn"])?;
    let tree = editor.tree(NARROW);
    require(rect(&tree, "AudioEdit_MinDist")?.y < rect(&tree, "AudioEdit_MaxDist")?.y, "distance controls were not stacked at 200px")?;
    editor.click_at_size(NARROW, "AudioEdit_MinDist")?;
    let history = editor.history();
    let tool = editor.state.rect_tool;
    editor.key(KeyCode::KeyT, ModifiersState::empty(), Some("t"));
    require(editor.state.audio.number.as_ref().is_some_and(|draft| draft.text == "t") && editor.state.rect_tool == tool && editor.history() == history,
        "focused number did not suppress the global T shortcut")?;
    editor.key(KeyCode::Escape, ModifiersState::empty(), None);
    require(editor.state.audio.number.is_none() && editor.history() == history, "Escape left an active edit or transaction")?;
    editor.set_cameras(true, true)?;
    editor.select(20)?;
    let listener = geometry(editor, &["AudioLstEnabledToggle", "AudioLstSelectWinnerBtn", "AudioLstMakeOnlyActiveBtn", "AudioLstDisableSelfBtn", "AudioLstRemoveSelfBtn"])?;
    editor.select(10)?;
    let winner = geometry(editor, &["AudioLstEnabledToggle", "AudioLstSelectConflictBtn", "AudioLstDisableOthersBtn"])?;
    Ok(json!({"window": NARROW, "inspector_px": 200, "source": source, "listener": listener, "winner": winner, "focus_blocks_global_shortcut": true}))
}

fn geometry(editor: &mut Editor, ids: &[&str]) -> Result<Value> {
    let tree = editor.tree(NARROW);
    let pane = rect(&tree, "InspectorBody")?;
    require((pane.width - 200.0).abs() <= 0.5, format!("InspectorBody width was {}", pane.width))?;
    let mut items: Vec<(&str, UiRect)> = Vec::new();
    for &id in ids {
        let r = rect(&tree, id)?;
        let min_width = if id.starts_with("AudioEdit_") { 64.0 } else { 20.0 };
        require(r.width >= min_width && r.height >= 20.0 && r.x >= pane.x - 0.5 && r.x + r.width <= pane.x + pane.width + 0.5, format!("{id} below minimum or horizontally clipped: {r:?}"))?;
        for &(other, b) in &items {
            require(r.x + r.width <= b.x + 0.5 || b.x + b.width <= r.x + 0.5 || r.y + r.height <= b.y + 0.5 || b.y + b.height <= r.y + 0.5, format!("{id} overlaps {other}"))?;
        }
        items.push((id, r));
    }
    for &id in ids.iter().filter(|&&id| id != "AudioAttenCurveBox") { editor.reveal(NARROW, id)?; }
    Ok(json!(items.iter().map(|&(id, r)| json!({"id": id, "rect": [r.x, r.y, r.width, r.height]})).collect::<Vec<_>>()))
}

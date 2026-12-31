use super::*;
use crate::{control_actions::handle_unity_command, controls::EditorInputController, inspector_anim2d as doc, keyboard::EditorKeyInput, workspace::find_rect};
use me_anim::anim2d::ControllerRef;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D, AnimationPlayer2D, AnimationPlugin2D, AnimationRuntime2D};
use me_ui::{UiRect, UiTree, WidgetKind};
use std::{fs, path::{Path, PathBuf}};
use winit::event::MouseScrollDelta;

#[path = "draft_recovery_tests.rs"]
mod recovery;
#[path = "tests/cartesian.rs"]
mod cartesian;

const FIXTURES: &str = "assets/sprite-canvas-animation/Animations";
const GRAPH: &str = "Animation.controller.ron";

struct Fixture {
    state: EditorState,
    app: App,
    input: EditorInputController,
    graph: PathBuf,
    _project: me_project::StagingDir,
}

#[test]
fn animator_2d_int_parameter_add_and_edit_fit_the_compact_sidebar() {
    let mut fx = Fixture::new();
    fx.state.tools.anim_sidebar = crate::tool_state::AnimatorSidebarTab::Parameters;
    let tree = fx.layout();
    let sidebar = find_rect(&tree, "AnimatorSidebar").unwrap();
    for id in ["AnimAddParam_Float", "AnimAddParam_Bool", "AnimAddParam_Int", "AnimAddParam_Trig"] {
        let button = find_rect(&tree, id).unwrap();
        assert!(button.width > 0.0 && button.x >= sidebar.x && button.x + button.width <= sidebar.x + sidebar.width, "{id}");
    }
    let count = controller(&fx.state, &fx.app).unwrap().parameters.len();
    fx.click("AnimAddParam_Int");
    let value = |fx: &Fixture| controller(&fx.state, &fx.app).unwrap().parameters.get(count).map(|param| param.value.clone());
    assert_eq!(value(&fx), Some(AnimatorParamValue::Int(0)));
    fx.field(&format!("Input_AnimBtDefault_{count}"), "-2147483648");
    assert_eq!(value(&fx), Some(AnimatorParamValue::Int(i32::MIN)));
    fx.history(false);
    assert_eq!(value(&fx), Some(AnimatorParamValue::Int(0)));
    fx.history(false);
    assert_eq!(value(&fx), None);
}

impl Fixture {
    fn new() -> Self {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let scratch = repo.join("tmp/docs-artifacts/subtask_86b7bbc6");
        fs::create_dir_all(&scratch).unwrap();
        let project = me_project::StagingDir::new(&scratch).unwrap();
        let fixtures = project.path().join(FIXTURES);
        fs::create_dir_all(&fixtures).unwrap();
        for name in [GRAPH, "Loop.anim2d.ron", "Alert.anim2d.ron", "Once.anim2d.ron"] {
            for name in [name.to_owned(), format!("{name}.meta")] {
                fs::copy(repo.join(FIXTURES).join(&name), fixtures.join(name)).unwrap();
            }
        }
        let graph = fixtures.join(GRAPH);
        let mut authored: AnimatorController = ron::from_str(&fs::read_to_string(&graph).unwrap()).unwrap();
        for name in ["MoveX", "Speed"] { authored.parameters.push(AnimatorParam { name: name.into(), value: AnimatorParamValue::Float(0.0) }); }
        fs::write(&graph, format!("// Preserve original bytes on cancelled edits\n{}", doc::serialize(&authored).unwrap())).unwrap();
        let guid = crate::canvas_preview::asset_meta(&graph).unwrap().guid;
        let mut app = App::new();
        let mut player = AnimationPlayer2D::default();
        player.driver = AnimationDriver2D::Animator(ControllerRef { guid, path: format!("{FIXTURES}/{GRAPH}") });
        let owner = app.world.spawn((player, me_scene::SceneName("Animator fixture".into()))).id();
        let mut state = EditorState::for_project(project.path().into(), project.path().join("assets"));
        state.refresh_assets();
        state.selected = Some(owner);
        doc::sync_controller(&mut state, &app);
        state.tools.anim_selected = AnimatorSelection::State(0);
        state.focus_panel = FocusPanel::Animator;
        Self { state, app, graph, input: EditorInputController::default(), _project: project }
    }

    fn node(&self) -> &AnimatorStateNode { &controller(&self.state, &self.app).unwrap().states[0] }
    fn tree(&self) -> Option<&BlendTree1D> { self.node().blend_tree_1d.as_ref() }
    fn directional_draft(&self) -> &me_anim::controller::BlendTree2DDirectional {
        let Some(directional::Draft::Directional(tree)) = &self.state.animator2d.blend.directional.draft else { panic!("Expected a 2D Directional draft") };
        tree
    }
    fn click(&mut self, id: &str) { assert!(handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}"); }
    fn clip(&mut self, row: usize, asset: &str) {
        self.click(&format!("AnimBtClip_{row}"));
        let index = self.state.asset_index.iter().position(|entry| entry.name == asset).unwrap();
        let anchor = self.state.canvas_picker.as_deref().unwrap();
        assert!(picker(&self.state, &self.app, anchor).is_some());
        self.state.close_menus();
        self.click(&format!("AnimBtSetClip_{row}_{index}@{}", clip_stamp(&self.state).unwrap()));
    }
    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
    }
    fn field(&mut self, id: &str, value: &str) {
        self.click(id);
        self.state.numeric_draft = value.into();
        self.key(KeyCode::Enter);
    }
    fn history(&mut self, redo: bool) {
        assert!(doc::key(if redo { KeyCode::KeyY } else { KeyCode::KeyZ }, true, &mut self.state, &mut self.app));
    }
    fn enable(&mut self) {
        self.click("AnimBtEnable");
        self.clip(1, "Alert.anim2d.ron");
        self.click("AnimBtApply");
        assert!(self.tree().is_some());
    }
    fn layout(&self) -> UiTree { self.layout_at(200.0) }

    fn layout_at(&self, sidebar_width: f32) -> UiTree {
        let mut tree = UiTree::new();
        // The compact layout shows the sidebar or graph in the full panel.
        let width = if sidebar_width < 200.0 { sidebar_width } else { sidebar_width + 181.0 };
        let root = crate::animator_panel::build_animator_body(&mut tree, &self.app, &self.state, width, 290.0);
        tree.set_root(root);
        tree.compute_layout(width, 290.0);
        if layout(&mut tree, &self.state) { tree.compute_layout(width, 290.0); }
        tree
    }
}

#[test]
fn checkpoints_preserve_pairs_and_reject_invalid_or_cancelled_edits() {
    let mut fx = Fixture::new();
    let original_bytes = fs::read(&fx.graph).unwrap();
    let fallback = fx.node().motion_2d.clone();
    fx.click("AnimBtEnable");
    fx.click("AnimBtApply");
    assert!(fx.tree().is_none());
    assert!(fx.state.animator2d.blend.error.is_some());
    fx.key(KeyCode::Escape);
    assert!(fx.state.animator2d.blend.draft.is_none());
    fx.history(false);
    fx.click("AnimSaveAssetBtn");
    assert_eq!(fs::read(&fx.graph).unwrap(), original_bytes);

    fx.enable();
    let enabled = fx.tree().unwrap().clone();
    assert_eq!(fx.node().motion_2d, fallback);
    fx.field("Input_AnimBtThreshold_0", "2");
    let sorted = fx.tree().unwrap().clone();
    assert_eq!(sorted.children[1].clip, enabled.children[0].clip);
    assert_eq!(sorted.children[0].clip, enabled.children[1].clip);
    assert_eq!(fx.state.animator2d.blend.focus.as_deref(), Some("Input_AnimBtThreshold_1"));
    let wide = fx.layout_at(228.0);
    let threshold = find_rect(&wide, "Input_AnimBtThreshold_1").unwrap();
    let clip = find_rect(&wide, "AnimBtClip_1").unwrap();
    let remove = find_rect(&wide, "AnimBtRemove_1").unwrap();
    assert!((threshold.width - 56.0).abs() < 0.02 && (remove.width - 24.0).abs() < 0.02);
    assert!(threshold.x < clip.x && clip.x < remove.x && (clip.y - remove.y).abs() < 0.02);
    fx.layout();
    fx.key(KeyCode::Tab);
    assert_eq!(fx.state.animator2d.blend.focus.as_deref(), Some("AnimBtClip_1"));
    fx.history(false);
    assert_eq!(fx.tree(), Some(&enabled));
    fx.field("Input_AnimBtThreshold_0", "-0");
    fx.field("Input_AnimBtThreshold_0", "1");
    fx.field("Input_AnimBtThreshold_0", "NaN");
    fx.click("AnimBtRemove_0");
    fx.click("Input_AnimBtThreshold_0");
    fx.state.numeric_draft = "99".into();
    fx.key(KeyCode::Escape);
    assert_eq!(fx.tree(), Some(&enabled));
    fx.history(true);
    assert_eq!(fx.tree(), Some(&sorted));

    fx.click("AnimBtBind_1");
    fx.clip(0, "Once.anim2d.ron");
    let changed = fx.tree().unwrap().clone();
    assert_eq!(changed.parameter, "Speed");
    assert_ne!(changed.children[0].clip, sorted.children[0].clip);
    fx.history(false);
    assert_eq!(fx.tree().unwrap().children, sorted.children);
    assert_eq!(fx.tree().unwrap().parameter, "Speed");
    fx.history(false);
    assert_eq!(fx.tree(), Some(&sorted));
    fx.history(true);
    fx.history(true);
    assert_eq!(fx.tree(), Some(&changed));
    fx.field("Input_AnimBtName_1", "Renamed");
    fx.click("AnimBtSetType_1_2");
    fx.click("AnimBtDelete_1");
    fx.field("Input_AnimBtDefault_1", "inf");
    assert_eq!(controller(&fx.state, &fx.app).unwrap().parameters[1].value, AnimatorParamValue::Float(0.0));
    assert_eq!(fx.tree(), Some(&changed));

    fx.click("AnimBtDisable");
    assert!(fx.tree().is_none());
    assert_eq!(fx.node().motion_2d, fallback);
    fx.history(false);
    assert_eq!(fx.tree(), Some(&changed));
    fx.history(false);
    assert_eq!(fx.tree().unwrap().children, sorted.children);
    fx.history(true);
    fx.click("AnimSaveAssetBtn");
    let saved = fs::read(&fx.graph).unwrap();
    fx.field("Input_AnimBtThreshold_0", &changed.children[0].threshold.to_string());
    fx.click("AnimSaveAssetBtn");
    assert_eq!(fs::read(&fx.graph).unwrap(), saved);
    fx.history(false);
    assert_eq!(fx.tree().unwrap().children, sorted.children);
    fx.history(true);

    let owner = fx.state.selected;
    let root = fx.state.project_root.clone();
    fx.state = EditorState::for_project(root.clone(), root.join("assets"));
    fx.state.selected = owner;
    doc::sync_controller(&mut fx.state, &fx.app);
    assert_eq!(fx.tree(), Some(&changed));
    assert_eq!(fx.node().motion_2d, fallback);
}

fn contains(view: UiRect, rect: UiRect) -> bool {
    rect.x >= view.x && rect.y >= view.y && rect.x + rect.width <= view.x + view.width + 0.02 && rect.y + rect.height <= view.y + view.height + 0.02
}

#[test]
fn narrow_sidebar_reveals_controls_errors_and_fixed_play_readout() {
    let mut fx = Fixture::new();
    fx.click("AnimBtMotion");
    fx.key(KeyCode::ArrowDown);
    fx.key(KeyCode::ArrowDown);
    fx.key(KeyCode::Enter);
    assert!(fx.state.animator2d.blend.draft.is_some());
    for _ in 0..6 { fx.click("AnimBtAdd"); }
    fx.click("AnimBtApply");
    let ui = fx.layout();
    let rect = |name| find_rect(&ui, name).unwrap_or_else(|| panic!("missing {name}"));
    let view = rect("AnimatorSidebar");
    assert!((view.width - 200.0).abs() < 0.02, "{view:?}");
    let canvas = rect("AnimatorCanvas");
    assert_eq!((canvas.x, canvas.width), (201.0, 180.0));
    let bad = rect("AnimBtClip_1");
    assert!(contains(view, bad), "{view:?} / {bad:?}");
    assert!(contains(view, rect("AnimBt::error")));
    assert_eq!(crate::controls_ctx::hover_name(&ui, bad.x + bad.width * 0.5, bad.y + bad.height * 0.5), "AnimBtClip_1");
    fx.key(KeyCode::Tab);
    assert_eq!(fx.state.animator2d.blend.focus.as_deref(), Some("AnimBtRemove_1"));
    let ui = fx.layout();
    let cancel = find_rect(&ui, "AnimBtCancel").unwrap();
    let previous_scroll = fx.state.animator2d.blend.scroll.get();
    let lines = (view.y + view.height * 0.5 - cancel.y) / 66.0;
    crate::controls_ctx::route_wheel_scroll([view.x + 40.0, view.y + 50.0], MouseScrollDelta::LineDelta(0.0, lines), Some(&ui), &mut fx.state, &mut fx.app);
    assert!(fx.state.animator2d.blend.scroll.get() > previous_scroll);
    let ui = fx.layout();
    let cancel = find_rect(&ui, "AnimBtCancel").unwrap();
    assert!(contains(view, cancel), "view {view:?}, Cancel {cancel:?}, scroll {} / {}", fx.state.animator2d.blend.scroll.get(), fx.state.animator2d.blend.scroll_max.get());
    assert_eq!(crate::controls_ctx::hover_name(&ui, cancel.x + cancel.width * 0.5, cancel.y + cancel.height * 0.5), "AnimBtCancel");

    fx.key(KeyCode::Escape);
    fx.enable();
    fx.field("Input_AnimBtThreshold_0", "1");
    let ui = fx.layout();
    let threshold = find_rect(&ui, "Input_AnimBtThreshold_0").unwrap();
    let error = find_rect(&ui, "AnimBt::error").unwrap();
    let clip = find_rect(&ui, "AnimBtClip_0").unwrap();
    assert!(contains(view, threshold) && contains(view, error));
    assert!(threshold.y + threshold.height <= error.y && error.y + error.height <= clip.y);
    assert!(ui.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains("Duplicate threshold 1"))));
    fx.key(KeyCode::Escape);
    assert!(fx.state.animator2d.blend.error.is_none());
    fx.click("AnimBtClip_0");
    fx.key(KeyCode::ArrowDown);
    assert!(fx.state.animator2d.blend.picker_focus.is_some());
    fx.key(KeyCode::Escape);
    assert_eq!(fx.state.animator2d.blend.focus.as_deref(), Some("AnimBtClip_0"));
    assert_eq!(fx.state.open_menu, OpenMenu::None);
    fx.click("AnimSaveAssetBtn");
    let before = fs::read(&fx.graph).unwrap();
    fx.app.add_plugin(AnimationPlugin2D);
    let assets = AnimationAssets2D::load(&mut fx.app.world, &fx.state.project_root).unwrap();
    AnimationRuntime2D::begin(&mut fx.app.world, assets);
    fx.state.is_playing = true;
    let ui = fx.layout();
    let rows = ui.iter().filter(|(_, node)| node.name.starts_with("AnimBtSample_Target_")).count();
    assert_eq!(rows, 2);
    assert!(ui.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains("100.0%"))));
    for sample in ["Play · Read Only", "F0 · MoveX = 0", "Weight 0.0%", "Threshold 0 · tick 0"] {
        assert!(ui.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == sample)), "{sample}");
    }
    assert!(!ui.iter().any(|(_, node)| node.name.starts_with("AnimBt") && matches!(node.kind, WidgetKind::Button { .. })));
    let owner = fx.state.inspected_entity().unwrap();
    fx.app.world.resource_mut::<AnimationRuntime2D>().animator_mut(owner).unwrap().set_float("MoveX", 0.5);
    fx.app.tick_fixed_once();
    fx.state.is_paused = true;
    let ui = fx.layout();
    for sample in ["F1 · MoveX = 0.5", "Weight 50.0% · Dominant", "Dominant Alert"] {
        assert!(ui.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == sample)), "{sample}");
    }
    fx.click("AnimBtDisable");
    fx.click("AnimSaveAssetBtn");
    assert!(fx.tree().is_some());
    assert_eq!(fs::read(&fx.graph).unwrap(), before);
    AnimationRuntime2D::stop(&mut fx.app.world);
    fx.state.is_playing = false;
    fx.state.is_paused = false;
    assert!(find_rect(&fx.layout(), "AnimBtMotion").is_some());
}

#[test]
fn adding_and_removing_children_each_commit_once() {
    let mut fx = Fixture::new();
    fx.enable();
    let before = fx.tree().unwrap().clone();
    fx.click("AnimBtAdd");
    assert_eq!(fx.state.animator2d.blend.focus.as_deref(), Some("Input_AnimBtThreshold_2"));
    fx.clip(2, "Once.anim2d.ron");
    assert_eq!(fx.tree(), Some(&before));
    fx.field("Input_AnimBtThreshold_2", "-2");
    let added = fx.tree().unwrap().clone();
    assert_eq!(added.children[0].threshold, -2.0);
    assert_eq!(fx.state.animator2d.blend.focus.as_deref(), Some("Input_AnimBtThreshold_0"));
    fx.history(false);
    assert_eq!(fx.tree(), Some(&before));
    fx.history(true);
    assert_eq!(fx.tree(), Some(&added));
    fx.click("AnimBtRemove_0");
    assert_eq!(fx.tree(), Some(&before));
    assert_eq!(fx.state.animator2d.blend.focus.as_deref(), Some("Input_AnimBtThreshold_0"));
    fx.history(false);
    assert_eq!(fx.tree(), Some(&added));
}

fn choose_animation_blend_row(fx: &mut Fixture, anchor: &str, id: &str) {
    use crate::menu_engine::MenuEntry;

    fx.click(anchor);
    assert_eq!(fx.state.open_menu, OpenMenu::CanvasPicker);
    assert_eq!(fx.state.canvas_picker.as_deref(), Some(anchor));
    // A short picker shows one asset or parameter per page. Follow the actual
    // Next command until the requested enabled item is visible.
    size_picker(&fx.state, 100.0);
    loop {
        let entries = tl::pick_entries(&fx.state, &fx.app, anchor).unwrap();
        let enabled = |name: &str| entries.iter().any(|entry| matches!(entry,
            MenuEntry::Item { id: candidate, enabled: true, .. } if candidate == name));
        if enabled(id) { break; }
        assert!(enabled("CanvasPickerNext"), "{id} missing from {anchor}");
        let page = fx.state.canvas_picker_page;
        fx.click("CanvasPickerNext");
        assert_eq!(fx.state.canvas_picker_page, page + 1);
        assert_eq!(fx.state.canvas_picker.as_deref(), Some(anchor));
    }
    fx.state.close_menus();
    fx.click(id);
}

fn directional_clip_choice(fx: &mut Fixture, anchor: &str, target: &str, name: &str) {
    let index = fx.state.asset_index.iter().position(|asset| asset.name == name).unwrap();
    let stamp = clip_stamp(&fx.state).unwrap();
    choose_animation_blend_row(fx, anchor, &format!("{target}_{index}@{stamp}"));
}

#[test]
fn animator_directional_menu_replaces_a_linear_tree_and_keeps_axes_center_and_rows_independent() {
    let mut fx = Fixture::new();
    fx.enable();
    let linear = fx.tree().unwrap().clone();
    let fallback = fx.node().motion_2d.clone().unwrap();
    let previous = doc::controller_history_lengths(&fx.state).unwrap();
    let previous_disk = fs::read(&fx.graph).unwrap();
    let sidecar_path = me_asset::AssetMeta::sidecar_path(&fx.graph);
    let previous_meta = fs::read(&sidecar_path).unwrap();

    choose_animation_blend_row(&mut fx, "AnimBtMotion", "AnimBtDirEnable");
    let draft = fx.directional_draft();
    assert_eq!((draft.parameter_x.as_str(), draft.parameter_y.as_str()), ("MoveX", "Speed"));
    assert_eq!(draft.directions.iter().map(|row| [row.x, row.y]).collect::<Vec<_>>(), [[1.0, 0.0], [0.0, 1.0]]);
    assert!(draft.center.is_none() && draft.directions.iter().all(|row| row.clip == fallback));
    assert!(fx.node().blend_tree_2d_directional.is_none());
    assert_eq!(fx.tree(), Some(&linear));
    fx.click("AnimBtCancel");
    assert!(fx.state.animator2d.blend.directional.draft.is_none());
    assert_eq!(fx.tree(), Some(&linear));
    assert_eq!(doc::controller_history_lengths(&fx.state), Some(previous));
    assert_eq!(fs::read(&fx.graph).unwrap(), previous_disk);

    choose_animation_blend_row(&mut fx, "AnimBtMotion", "AnimBtDirEnable");
    choose_animation_blend_row(&mut fx, "AnimBtDirAxis_0", "AnimBtDirSetAxis_0_1");
    let draft = fx.directional_draft();
    assert_eq!((draft.parameter_x.as_str(), draft.parameter_y.as_str()), ("Speed", "MoveX"));

    directional_clip_choice(&mut fx, "AnimBtDirClip_0", "AnimBtDirSetClip_0", "Alert.anim2d.ron");
    directional_clip_choice(&mut fx, "AnimBtDirCenter", "AnimBtDirSetCenter", "Once.anim2d.ron");
    let before_center_change = fx.directional_draft().clone();
    assert!(before_center_change.center.as_ref().unwrap().path.ends_with("/Once.anim2d.ron"));
    directional_clip_choice(&mut fx, "AnimBtDirCenter", "AnimBtDirSetCenter", "Loop.anim2d.ron");
    let before_row_change = fx.directional_draft().clone();
    assert_eq!(before_row_change.center.as_ref(), Some(&fallback));
    assert_eq!(before_row_change.directions, before_center_change.directions);

    directional_clip_choice(&mut fx, "AnimBtDirClip_1", "AnimBtDirSetClip_1", "Once.anim2d.ron");
    let authored = fx.directional_draft().clone();
    assert_eq!(authored.center, before_row_change.center);
    assert_eq!(authored.directions[0], before_row_change.directions[0]);
    assert!(authored.directions[0].clip.path.ends_with("/Alert.anim2d.ron"));
    assert!(authored.directions[1].clip.path.ends_with("/Once.anim2d.ron"));
    assert_eq!([authored.directions[1].x, authored.directions[1].y], [0.0, 1.0]);
    assert_eq!(fx.tree(), Some(&linear));
    assert_eq!(doc::controller_history_lengths(&fx.state), Some(previous));

    fx.click("AnimBtDirApply");
    assert!(fx.tree().is_none());
    assert_eq!(fx.node().blend_tree_2d_directional.as_ref(), Some(&authored));
    assert_eq!(doc::controller_history_lengths(&fx.state), Some((previous.0 + 1, 0)));
    fx.history(false);
    assert_eq!(fx.tree(), Some(&linear));
    assert!(fx.node().blend_tree_2d_directional.is_none());
    fx.history(true);
    assert_eq!(fx.node().blend_tree_2d_directional.as_ref(), Some(&authored));
    fx.click("AnimSaveAssetBtn");
    let on_disk: AnimatorController = ron::from_str(&fs::read_to_string(&fx.graph).unwrap()).unwrap();
    assert_eq!(on_disk.states[0].blend_tree_2d_directional.as_ref(), Some(&authored));
    assert_eq!(on_disk.states[0].motion_2d.as_ref(), Some(&fallback));
    assert!(on_disk.states[0].blend_tree_1d.is_none());
    assert_eq!(fs::read(&sidecar_path).unwrap(), previous_meta);

    let stale_center = fx.state.asset_index.iter().position(|asset| asset.name == "Once.anim2d.ron").unwrap();
    let stamp = clip_stamp(&fx.state).unwrap();
    fx.click("AnimLayerAdd");
    fx.click("AnimAddStateBtn");
    assert!(fx.state.animator2d.layer.override_selected);
    assert_eq!(fx.state.tools.anim_selected, AnimatorSelection::State(0));
    assert!(picker(&fx.state, &fx.app, "AnimBtDirCenter").is_none());
    let override_history = doc::controller_history_lengths(&fx.state);
    fx.click(&format!("AnimBtDirSetCenter_{stale_center}@{stamp}"));
    assert_eq!(fx.node().blend_tree_2d_directional.as_ref(), Some(&authored));
    assert_eq!(doc::controller_history_lengths(&fx.state), override_history);
}

#[test]
fn animator_blend_empty_picker_rows_are_disabled_for_keyboard_and_command_replay() {
    use crate::menu_engine::MenuEntry;

    let mut fx = Fixture::new();
    doc::edit_controller(&mut fx.state, &mut fx.app, |_, ctrl| {
        ctrl.parameters = vec![AnimatorParam { name: "Counter".into(), value: AnimatorParamValue::Int(2) }];
        ctrl.states[0].motion_2d = None;
    }).unwrap();
    for name in ["Loop.anim2d.ron", "Alert.anim2d.ron", "Once.anim2d.ron"] {
        let path = fx.graph.parent().unwrap().join(name);
        fs::remove_file(me_asset::AssetMeta::sidecar_path(&path)).unwrap();
        fs::remove_file(&path).unwrap();
    }
    fx.state.refresh_assets();
    let snapshot = fs::read(&fx.graph).unwrap();
    let history = doc::controller_history_lengths(&fx.state);
    let assert_placeholder = |fx: &mut Fixture, popup: &str, id: &str, expected: &str| {
        fx.click(popup);
        assert_eq!(fx.state.canvas_picker.as_deref(), Some(popup));
        let choices = tl::pick_entries(&fx.state, &fx.app, popup).unwrap();
        assert!(matches!(choices.as_slice(), [MenuEntry::Item { id: candidate, label, enabled: false, .. }]
            if candidate == id && label == expected));
        fx.key(KeyCode::ArrowDown);
        fx.key(KeyCode::Enter);
        assert_eq!(fx.state.open_menu, OpenMenu::CanvasPicker);
        assert!(!picker_focused(&fx.state, id));
        fx.key(KeyCode::Escape);
        assert_eq!(fx.state.open_menu, OpenMenu::None);
        fx.click(id);
    };

    fx.click("AnimBtEnable");
    let linear = fx.state.animator2d.blend.draft.clone().unwrap();
    assert!(linear.parameter.is_empty());
    assert_placeholder(&mut fx, "AnimBtParam", "AnimBtNoFloat", "No valid Float parameters");
    assert_placeholder(&mut fx, "AnimBtClip_0", "AnimBtNoClips", "No 2D clips");
    fx.click("AnimBtBind_0");
    assert_eq!(fx.state.animator2d.blend.draft.as_ref(), Some(&linear));
    assert!(fx.tree().is_none());
    fx.click("AnimBtCancel");

    choose_animation_blend_row(&mut fx, "AnimBtMotion", "AnimBtDirEnable");
    let directional = fx.state.animator2d.blend.directional.draft.clone().unwrap();
    for anchor in ["AnimBtDirAxis_0", "AnimBtDirCenter", "AnimBtDirClip_1"] {
        assert_placeholder(&mut fx, anchor, "AnimBtDirNone", "No matching assets or parameters");
    }
    fx.click("AnimBtDirSetAxis_0_0");
    assert_eq!(fx.state.animator2d.blend.directional.draft.as_ref(), Some(&directional));
    assert!(fx.node().blend_tree_2d_directional.is_none());
    assert_eq!(doc::controller_history_lengths(&fx.state), history);
    assert_eq!(fs::read(&fx.graph).unwrap(), snapshot);
}

#[test]
fn animator_blend_commands_reject_invalid_axis_clip_row_parameter_and_state() {
    let mut fx = Fixture::new();
    doc::edit_controller(&mut fx.state, &mut fx.app, |_, ctrl| {
        ctrl.parameters.extend([
            AnimatorParam { name: "Drift".into(), value: AnimatorParamValue::Float(0.0) },
            AnimatorParam { name: "Steps".into(), value: AnimatorParamValue::Int(1) },
        ]);
    }).unwrap();
    let history = doc::controller_history_lengths(&fx.state);
    let bytes = fs::read(&fx.graph).unwrap();

    choose_animation_blend_row(&mut fx, "AnimBtMotion", "AnimBtDirEnable");
    let draft = fx.state.animator2d.blend.directional.draft.clone().unwrap();
    assert!(picker(&fx.state, &fx.app, "AnimBtDirAxis_2").is_none());
    assert!(picker(&fx.state, &fx.app, "AnimBtDirClip_99").is_none());
    let clip = fx.state.asset_index.iter().position(|asset| asset.name == "Once.anim2d.ron").unwrap();
    for command in ["AnimBtDirAxis_2".into(), "AnimBtDirSetAxis_2_2".into(), "AnimBtDirSetAxis_1_3".into(),
        "AnimBtDirClip_99".into(), format!("AnimBtDirSetClip_99_{clip}@{}", clip_stamp(&fx.state).unwrap()), "AnimBtDirSetCenter_9999".into()] {
        fx.click(&command);
        assert_eq!(fx.state.open_menu, OpenMenu::None);
        assert_eq!(fx.state.animator2d.blend.directional.draft.as_ref(), Some(&draft));
    }
    fx.state.tools.anim_selected = AnimatorSelection::State(99);
    fx.click("AnimBtDirApply");
    assert!(fx.node().blend_tree_2d_directional.is_none());
    assert_eq!(fx.state.animator2d.blend.directional.draft.as_ref(), Some(&draft));
    fx.state.tools.anim_selected = AnimatorSelection::State(0);
    fx.click("AnimBtCancel");

    fx.click("AnimBtEnable");
    fx.clip(1, "Alert.anim2d.ron");
    let draft = fx.state.animator2d.blend.draft.clone().unwrap();
    fx.state.tools.anim_selected = AnimatorSelection::State(99);
    fx.click("AnimBtApply");
    assert!(fx.node().blend_tree_1d.is_none());
    assert_eq!(fx.state.animator2d.blend.draft.as_ref(), Some(&draft));
    fx.click("AnimState_1");
    assert!(fx.state.animator2d.blend.draft.is_none());
    assert_eq!(doc::controller_history_lengths(&fx.state), history);
    assert_eq!(fs::read(&fx.graph).unwrap(), bytes);
}

#[test]
fn blend_clip_rows_expire_when_files_shift_or_the_controller_changes() {
    use crate::menu_engine::MenuEntry;
    let mut fx = Fixture::new();
    fx.enable();
    let history = doc::controller_history_lengths(&fx.state);
    let before = fx.tree().unwrap().clone();
    let name = "Once.anim2d.ron";
    let index = fx.state.asset_index.iter().position(|asset| asset.name == name).unwrap();
    let path = fx.state.asset_index[index].path.clone();
    fx.click("AnimBtClip_1");
    size_picker(&fx.state, 540.0);
    let stale = picker(&fx.state, &fx.app, "AnimBtClip_1").unwrap().into_iter().find_map(|row| match row {
        MenuEntry::Item { id, enabled: true, .. } if id.starts_with(&format!("AnimBtSetClip_1_{index}@")) => Some(id),
        _ => None,
    }).unwrap();
    fx.state.close_menus();
    fs::copy(&path, path.with_file_name("Aardvark.anim2d.ron")).unwrap();
    fx.state.refresh_assets();
    assert_eq!(fx.state.asset_index[index].name, "Loop.anim2d.ron");
    fx.click(&stale);
    assert_eq!(fx.tree(), Some(&before));
    assert_eq!(doc::controller_history_lengths(&fx.state), history);

    // The same row still resolves after a controller edit, but is no longer authorized.
    let old = format!("AnimBtSetClip_1_{index}@{}", clip_stamp(&fx.state).unwrap());
    fx.clip(1, name);
    let changed = fx.tree().unwrap().clone();
    assert!(changed.children[1].clip.path.ends_with(name));
    let edited = doc::controller_history_lengths(&fx.state);
    fx.click(&old);
    assert_eq!(fx.tree(), Some(&changed));
    assert_eq!(doc::controller_history_lengths(&fx.state), edited);
}

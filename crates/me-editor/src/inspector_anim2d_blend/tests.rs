use super::*;
use crate::{control_actions::handle_unity_command, controls::EditorInputController, inspector_anim2d as doc, keyboard::EditorKeyInput, workspace::find_rect};
use me_anim::anim2d::ControllerRef;
use me_scene::animation_2d::{AnimationAssets2D, AnimationDriver2D, AnimationPlayer2D, AnimationPlugin2D, AnimationRuntime2D};
use me_ui::{UiRect, UiTree, WidgetKind};
use std::{fs, path::{Path, PathBuf}};
use winit::event::MouseScrollDelta;

const FIXTURES: &str = "assets/sprite-canvas-animation/Animations";
const GRAPH: &str = "Animation.controller.ron";

struct Fixture {
    state: EditorState,
    app: App,
    input: EditorInputController,
    graph: PathBuf,
    _project: me_project::StagingDir,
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
    fn click(&mut self, id: &str) { assert!(handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}"); }
    fn clip(&mut self, row: usize, asset: &str) {
        self.click(&format!("AnimBtClip_{row}"));
        let index = self.state.asset_index.iter().position(|entry| entry.name == asset).unwrap();
        let anchor = self.state.canvas_picker.as_deref().unwrap();
        assert!(picker(&self.state, &self.app, anchor).is_some());
        self.state.close_menus();
        self.click(&format!("AnimBtSetClip_{row}_{index}"));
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
        // The animator reserves 180 px for the graph and one for the separator.
        let width = sidebar_width + 181.0;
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

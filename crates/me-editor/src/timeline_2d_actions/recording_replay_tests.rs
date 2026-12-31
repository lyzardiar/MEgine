use super::*;
use crate::{control_actions::{handle_unity_command, route_dynamic_click}, controls::EditorInputController,
    controls_ctx::hover_name, inspector_image_fill_actions as fill, workspace::find_rect};
use me_scene::{SceneName, TransactionLog, UiImage};
use me_ui::{UiRect, UiTree, WidgetKind};
use std::fs;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

struct Replay {
    state: EditorState,
    app: App,
    input: EditorInputController,
    _project: me_project::StagingDir,
}

impl Replay {
    fn new() -> Self {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let scratch = repo.join("tmp/docs-artifacts/editor-wave2/last/anim/runtime");
        fs::create_dir_all(&scratch).unwrap();
        let project = me_project::StagingDir::new(&scratch).unwrap();
        let pack = Path::new("assets/sprite-canvas-animation");
        for asset in ["scenes/Loop.mscene.ron", "Textures/AnimationFrames.png", "Animations/Loop.anim2d.ron"] {
            let path = pack.join(asset);
            for file in [path.clone(), AssetMeta::sidecar_path(&path)] {
                let target = project.path().join(&file);
                fs::create_dir_all(target.parent().unwrap()).unwrap();
                fs::copy(repo.join(&file), target).unwrap();
            }
        }
        let mut state = EditorState::for_project(project.path().to_owned(), project.path().join("assets"));
        let mut app = crate::build_editor_app(true);
        state.open_scene_document(&pack.join("scenes/Loop.mscene.ron"), &mut app).unwrap();
        Self { state, app, input: Default::default(), _project: project }
    }

    fn entity(&self, name: &str) -> Entity {
        self.app.world.iter_entities().find(|entity| entity.get::<SceneName>().is_some_and(|n| n.0 == name)).unwrap().id()
    }

    fn select(&mut self, name: &str) {
        self.state.focus_panel = FocusPanel::Hierarchy;
        self.state.select_by_name(&mut self.app, name);
    }

    fn command(&mut self, id: &str) {
        assert!(handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn timeline(&self) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::timeline_2d_panel::build(&mut tree, &self.app, &self.state, 1100.0, 600.0);
        tree.set_root(root);
        tree.compute_layout(1100.0, 600.0);
        tree
    }

    fn button(&mut self, tree: &UiTree, [x, y]: [f32; 2], edge: ElementState) {
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        self.input.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.state, &mut self.app, None);
    }

    fn bind_child(&mut self) {
        let mut tree = UiTree::new();
        let root = crate::panels::build_hierarchy_pane(&mut tree, &mut self.app, &self.state, 380.0, 700.0);
        tree.set_root(root);
        tree.compute_layout(380.0, 700.0);
        let id = format!("EntityRow_{}", self.entity("Panel").to_bits());
        let row = find_rect(&tree, &id).unwrap();
        let p = [row.x + row.width * 0.55, row.y + row.height * 0.5];
        assert_eq!(hover_name(&tree, p[0], p[1]), id);
        self.button(&tree, p, ElementState::Pressed);
        let timeline = self.timeline();
        let row = find_rect(&timeline, "Tl2dSlot_1").unwrap();
        let p = [row.x + 25.0, row.y + row.height * 0.5];
        assert_eq!(hover_name(&timeline, p[0], p[1]), "Tl2dSlot_1");
        self.button(&timeline, p, ElementState::Released);
        assert_eq!(slot_target(&self.app.world, self.entity("Animation"), 1), Some(self.entity("Panel")));
    }

    fn record(&mut self, value: &str) {
        self.command(fill::NUMBER);
        assert!(fill::insert_text(&mut self.state, value));
        assert!(fill::key(KeyCode::Enter, false, false, false, &mut self.state, &mut self.app));
    }

    fn create_and_bind(&mut self) -> PathBuf {
        self.select("Panel");
        self.command("CanvasPick_UiImgDrawModePickBtn_3");
        self.select("Animation");
        self.command("Btn_Anim2dClearSlot_2");
        self.command("Seg_Anim2dDriver");
        self.state.close_menus();
        self.command("Anim2dDriver_None");
        assert!(find_rect(&self.timeline(), "Btn_Tl2dCreateClip").is_some());
        self.command("Btn_Tl2dCreateClip");
        self.bind_child();
        let reference = self.state.anim2d.active.as_ref().unwrap();
        self.state.project_root.join(&reference.path)
    }

    fn history(&self) -> (usize, usize) {
        let guid = self.state.anim2d.active.as_ref().unwrap().guid;
        self.state.anim2d.documents[&guid].lengths()
    }

    fn amount(&self) -> f32 { self.app.world.get::<UiImage>(self.entity("Panel")).unwrap().fill.amount }

    fn preview(&self) -> Option<f32> { image_fill_amount(&self.state, &self.app, self.entity("Panel")) }

    fn undo(&mut self, redo: bool) {
        self.state.focus_panel = FocusPanel::Timeline;
        assert!(key(if redo { KeyCode::KeyY } else { KeyCode::KeyZ }, true, &mut self.state, &mut self.app));
    }
}

#[test]
fn timeline_recording_scene_save_play_and_clip_reopen_use_their_own_values() {
    let mut r = Replay::new();
    let path = r.create_and_bind();
    let initial_clip = fs::read(&path).unwrap();
    let sidecar = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    r.command("Btn_Tl2dAutoKey");
    r.select("Panel");
    assert!(r.timeline().iter().any(|(_, n)| n.name == "Tl2dPreviewOwner::names"
        && matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains("Animation") && text.contains("Panel"))));
    r.record("0.25");
    assert_eq!((r.amount(), r.preview(), r.history()), (1.0, Some(0.25), (1, 0)));
    assert!(r.state.try_save_current_scene(&mut r.app));
    let scene = r.state.active_scene_path.clone().unwrap();
    let scene_bytes = fs::read(&scene).unwrap();
    assert_eq!(fs::read(&path).unwrap(), initial_clip);
    r.command("PlayButton");
    assert!(r.state.is_playing && r.state.anim2d.preview.is_none());
    assert!(r.timeline().iter().any(|(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains("Saved Clip"))));
    assert_eq!(r.amount(), 1.0);
    r.command("StopButton");
    assert_eq!((r.amount(), r.preview()), (1.0, Some(0.25)));
    r.command("Btn_Tl2dSave");
    assert_eq!(fs::read(&scene).unwrap(), scene_bytes);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), sidecar);
    assert_ne!(fs::read(&path).unwrap(), initial_clip);

    let mut fresh = EditorState::for_project(r.state.project_root.clone(), r.state.assets_root.clone());
    let mut app = crate::build_editor_app(true);
    fresh.open_scene_document(&scene, &mut app).unwrap();
    fresh.focus_panel = FocusPanel::Hierarchy;
    fresh.select_by_name(&mut app, "Animation");
    let owner = fresh.selected.unwrap();
    let child = slot_target(&app.world, owner, 1).unwrap();
    assert_eq!(entity_name(&app.world, child), "Panel");
    assert_eq!(app.world.get::<UiImage>(child).unwrap().fill.amount, 1.0);
    fresh.open_folder(path.parent().unwrap().to_owned());
    let i = fresh.project_items().iter().position(|a| a.path == path).unwrap();
    route_dynamic_click(&format!("ProjItem_{i}"), true, &mut fresh, &mut app, None);
    assert_eq!(fresh.anim2d.owner, Some(owner));
    assert_eq!(clip(&fresh).unwrap().tracks[0].slot, 1);
    assert!(handle_unity_command("PlayButton", &mut fresh, &mut app, None));
    assert_eq!(app.world.get::<UiImage>(child).unwrap().fill.amount, 0.25);
    assert!(handle_unity_command("StopButton", &mut fresh, &mut app, None));
}

#[test]
fn timeline_recording_slider_cancel_and_same_tick_drop_preserve_undo() {
    let mut r = Replay::new();
    r.create_and_bind();
    r.command("Btn_Tl2dAutoKey");
    r.select("Panel");
    r.record("0.25");
    let scene_history = r.app.world.resource::<TransactionLog>().undo_len();
    r.command("Btn_Tl2dNext");
    let rect = UiRect { x: 0.0, y: 0.0, width: 112.0, height: 20.0 };
    r.command("Btn_Tl2dPlay");
    for commit in [false, true] {
        assert!(fill::begin_drag(&r.state, &r.app, rect));
        advance(&mut r.state, 1.0);
        assert_eq!(r.state.anim2d.cursor, 1);
        for x in [31.0, 56.0, 81.0] { fill::update_drag(&r.state, &mut r.app, x, false); }
        assert_eq!((r.amount(), r.preview(), r.history()), (1.0, Some(0.75), (1, 0)));
        fill::finish_drag(&mut r.state, &mut r.app, 81.0, false, commit);
        if !commit { assert_eq!((r.preview(), r.history()), (Some(0.25), (1, 0))); }
    }
    assert_eq!((r.preview(), r.history()), (Some(0.75), (2, 0)));
    r.undo(false);
    assert_eq!(r.preview(), Some(0.25));
    r.undo(true);
    let tree = r.timeline();
    let key = find_rect(&tree, "Tl2dDiamond_0_1").unwrap();
    let lane = find_rect(&tree, "Tl2dLane_0").unwrap();
    let x = key.x + key.width * 0.5;
    let drag = begin_pointer("Tl2dDiamond_0_1", &tree, [x, key.y], false, &mut r.state, &r.app).unwrap();
    move_pointer(drag, [x - (lane.width - crate::timeline_2d_panel::END_GUTTER) / 60.0, key.y], &mut r.state);
    finish_pointer(drag, &mut r.state);
    assert_eq!(clip(&r.state).unwrap().tracks[0].kind.key_ticks(), [0]);
    assert_eq!((r.preview(), r.history()), (Some(0.75), (3, 0)));
    // Undo between pointer move and release restores both keys. The stale release
    // must not write its old track index into the restored Clip.
    let tree = r.timeline();
    let stale = begin_pointer("Tl2dDiamond_0_0", &tree, [x, key.y], false, &mut r.state, &r.app).unwrap();
    move_pointer(stale, [x + lane.width / 3.0, key.y], &mut r.state);
    r.undo(false);
    finish_pointer(stale, &mut r.state);
    assert_eq!(r.history(), (2, 1));
    assert_eq!(clip(&r.state).unwrap().tracks[0].kind.key_ticks(), [0, 1]);
    let kind = &clip(&r.state).unwrap().tracks[0].kind;
    assert_eq!(kind.sample_at_tick(0.0), Some(TrackValue2D::ImageFillAmount(0.25)));
    assert_eq!(kind.sample_at_tick(1.0), Some(TrackValue2D::ImageFillAmount(0.75)));
    assert_eq!(r.state.anim2d.dragged_tick, None);
    assert_eq!(r.app.world.resource::<TransactionLog>().undo_len(), scene_history);
    assert_eq!(r.amount(), 1.0);
}

#[test]
fn timeline_2d_curve_drag_previews_and_commits_once() {
    let mut r = Replay::new();
    r.create_and_bind();
    r.command("Btn_Tl2dAutoKey");
    r.select("Panel");
    r.record("0.25");
    r.command("Btn_Tl2dNext");
    r.record("0.5");
    r.command("Btn_Tl2dView");
    let tree = r.timeline();
    let id = "Tl2dCurveKey_0_0_0";
    let key_rect = find_rect(&tree, id).unwrap();
    let lane = find_rect(&tree, "Tl2dLane_0").unwrap();
    let start = [key_rect.x + key_rect.width * 0.5, key_rect.y + key_rect.height * 0.5];
    assert_eq!(hover_name(&tree, start[0], start[1]), id);
    let history = r.history().0;
    let authored = clip(&r.state).unwrap().clone();
    r.button(&tree, start, ElementState::Pressed);
    let dx = (lane.width - crate::timeline_2d_panel::END_GUTTER) / authored.duration_ticks as f32;
    r.input.handle_cursor_moved(start[0] + dx, start[1] - 9.0, Some(&tree), &mut r.state, &mut r.app);
    assert_eq!(r.preview(), Some(0.25));
    assert_eq!(clip(&r.state), Some(&authored));
    r.input.handle_cursor_moved(start[0], start[1] - 9.0, Some(&tree), &mut r.state, &mut r.app);
    assert_eq!((r.amount(), r.preview(), r.history()), (1.0, Some(0.75), (history, 0)));
    assert_eq!(clip(&r.state), Some(&authored));
    assert_eq!(display_clip(&r.state).unwrap().tracks[0].kind.sample_at_tick(0.0), Some(TrackValue2D::ImageFillAmount(0.75)));
    r.button(&tree, [start[0], start[1] - 9.0], ElementState::Released);
    assert_eq!((r.preview(), r.history()), (Some(0.75), (history + 1, 0)));
    r.undo(false);
    assert_eq!(clip(&r.state), Some(&authored));
    assert_eq!(r.history(), (history, 1));
    r.undo(true);
    assert_eq!(clip(&r.state).unwrap().tracks[0].kind.sample_at_tick(0.0), Some(TrackValue2D::ImageFillAmount(0.75)));
}

#[test]
fn timeline_recording_create_attaches_to_pinned_timeline_owner() {
    let mut r = Replay::new();
    r.select("Overlay");
    let owner = r.state.selected.unwrap();
    r.command("InspLockBtn");
    r.select("Panel");
    assert_eq!(r.state.inspected_entity(), Some(owner));
    assert!(find_rect(&r.timeline(), "Btn_Tl2dCreateClip").is_some());
    r.command("Btn_Tl2dCreateClip");
    assert_eq!(r.state.anim2d.owner, Some(owner));
    assert!(matches!(r.app.world.get::<AnimationPlayer2D>(owner).unwrap().driver, AnimationDriver2D::Timeline(_)));
    assert!(r.app.world.get::<AnimationPlayer2D>(r.entity("Panel")).is_none());
}

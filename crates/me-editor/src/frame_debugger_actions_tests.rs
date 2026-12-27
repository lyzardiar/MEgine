use super::*;
use me_ui::WidgetKind;

#[path = "frame_debugger_graph_panel_tests.rs"]
mod graph_panel;
#[path = "frame_debugger_graph_input_tests.rs"]
mod graph_input;

struct Fixture(Report, Option<me_render::FrameCaptureReport>);
impl FrozenCapture for Fixture {
    fn report(&self) -> &Report { &self.0 }
    fn shared_report(&self) -> Option<&me_render::FrameCaptureReport> { self.1.as_ref() }
    fn resources_valid(&self, _: &SceneRenderer) -> bool { true }
    fn replay(&mut self, _: &GpuDevice, _: &mut SceneRenderer, _: &mut EditorOverlayRenderer, _: usize, _: PreviewOptions) -> Result<wgpu::TextureView, String> {
        unreachable!("test only exercises Editor state and layout")
    }
}

fn fixture() -> Box<dyn FrozenCapture> { fixture_with_graph(None) }

fn fixture_with_graph(shared: Option<me_render::FrameCaptureReport>) -> Box<dyn FrozenCapture> {
    fn attachment(kind: &str) -> AttachmentInfo {
        AttachmentInfo { name: kind.into(), size: [640, 360], format: "Rgba8UnormSrgb".into(), color_note: "sRGB" }
    }
    let mut passes = Vec::new();
    let mut events = Vec::new();
    for (index, label) in ["shadow_csm_pass", "forward_pbr_pass", "canvas_overlay_2d"].into_iter().enumerate() {
        passes.push(Pass {
            submit: usize::from(index == 2), label: label.into(), graph: None, range: index..index+1,
            attachments: [(index > 0).then(|| attachment("Color0")), (index < 2).then(|| attachment("Depth")), None, None, None, None],
            gpu_ms: None, reads: vec![], writes: vec![],
        });
        events.push(Event { pass: index, kind: "DrawIndexed".into(), short_name: label.into(), stage: "pbr_opaque".into(),
            pipeline: "test".into(), cpu_us: 1.0, entity: None, source_name: "test".into(), source: vec![], pipeline_state: vec![], bindings: vec![] });
    }
    Box::new(Fixture(Report {
        target_size: [640, 360], adapter: "test".into(), backend: "test".into(), timing: Timing::Unsupported, cpu_us: 3.0,
        culled: 0, slots_per_page: 1, submits: vec!["urp".into(), "2d".into()], passes, events,
    }, shared))
}

#[test]
fn frame_debugger_pause_override_and_unavailable_restore_play_intent() {
    let mut state = EditorState::default();
    state.is_playing = true;
    state.arm_frame_debugger();
    assert!(state.is_paused && state.tools.frame_dbg.auto_paused);
    state.frame_debug_missed();
    state.frame_debug_missed();
    assert!(state.tools.frame_dbg.status == Status::Armed);
    state.frame_debug_missed();
    assert!(state.tools.frame_dbg.status == Status::Unavailable && !state.is_paused);
    state.arm_frame_debugger();
    state.toggle_pause();
    state.toggle_pause();
    state.close_frame_debugger(Some("Scene changed"));
    assert!(state.is_paused && state.tools.frame_dbg.session.is_none());
    assert_eq!(state.tools.frame_dbg.notice.as_deref(), Some("Scene changed"));
}

#[test]
fn frame_debugger_preserves_preferred_attachment_and_recapture_offset() {
    let mut state = EditorState::default();
    state.arm_frame_debugger();
    state.tools.frame_dbg.accept(fixture()).unwrap();
    assert_eq!(state.tools.frame_dbg.selected, 2);
    key(KeyCode::Home, &mut state, false, false, false);
    assert!(state.tools.frame_dbg.options.attachment == Attachment::Depth);
    assert!(state.tools.frame_dbg.preferred == Attachment::Color);
    key(KeyCode::PageDown, &mut state, false, false, false);
    assert_eq!(state.tools.frame_dbg.selected, 1);
    assert!(state.tools.frame_dbg.options.attachment == Attachment::Color);
    key(KeyCode::KeyD, &mut state, false, false, false);
    assert!(state.tools.frame_dbg.preferred == Attachment::Depth);
    state.arm_frame_debugger();
    state.tools.frame_dbg.accept(fixture()).unwrap();
    assert_eq!(state.tools.frame_dbg.selected, 1);
    assert!(state.tools.frame_dbg.options.attachment == Attachment::Depth);
    state.focused_input = FocusedInput::FrameDebugSearch;
    state.tools.frame_dbg.insert_search("伦A");
    search_key(Some(KeyCode::ArrowLeft), &mut state);
    search_key(Some(KeyCode::Backspace), &mut state);
    assert_eq!(state.tools.frame_dbg.search, "A");
    search_key(Some(KeyCode::Escape), &mut state);
    assert!(state.tools.frame_dbg.search.is_empty() && state.tools.frame_dbg.status == Status::Frozen);
}

#[test]
fn frame_debugger_frozen_scene_hides_interactive_tools_but_keeps_resume_and_geometry() {
    use crate::controls::EditorInputController;
    use crate::controls_ctx::{find_named_rect, hover_name};
    use winit::event::{ElementState, MouseButton};

    fn scene(state: &EditorState, app: &mut App, width: f32) -> me_ui::UiTree {
        let mut tree = me_ui::UiTree::new();
        let root = crate::viewport_tabs::build_scene_pane(&mut tree, app, state, width, 640.0);
        tree.set_root(root);
        tree.compute_layout(width, 640.0);
        tree
    }
    let mut app = crate::build_editor_app(true);
    for (width, two_d) in [(350.0, true), (480.0, false), (560.0, false), (1024.0, false)] {
        let mut state = EditorState::default();
        state.scene_is_2d = two_d;
        let live = scene(&state, &mut app, width);
        let viewport = find_named_rect(&live, "scene_view").unwrap();
        let toggle = find_named_rect(&live, "ToggleGridBtn").unwrap();
        let grid = state.show_grid;
        state.tools.frame_dbg.target = Target::Scene;
        state.tools.frame_dbg.accept(fixture()).unwrap();
        let frozen = scene(&state, &mut app, width);
        let current = find_named_rect(&frozen, "scene_view").unwrap();
        assert_eq!([current.y, current.height], [viewport.y, viewport.height]);
        assert!(find_named_rect(&frozen, "ToggleGridBtn").is_none());
        assert!(find_named_rect(&frozen, "SceneToolRail").is_none());
        let resume = find_named_rect(&frozen, "Btn_FrozenResumeLive").unwrap();
        let x = resume.x + resume.width * 0.5;
        let y = resume.y + resume.height * 0.5;
        assert_eq!(hover_name(&frozen, x, y), "Btn_FrozenResumeLive", "{width}px");
        let mut input = EditorInputController::default();
        let mut click = |x, y, state: &mut EditorState| {
            input.handle_cursor_moved(x, y, Some(&frozen), state, &mut app);
            for edge in [ElementState::Pressed, ElementState::Released] {
                input.handle_mouse_button(MouseButton::Left, edge, &frozen, state, &mut app, None);
            }
        };
        if toggle.y < viewport.y {
            click(toggle.x + toggle.width * 0.5, toggle.y + toggle.height * 0.5, &mut state);
            assert_eq!(state.show_grid, grid);
            assert!(state.tools.frame_dbg.frozen(0));
        }
        click(x, y, &mut state);
        assert!(!state.tools.frame_dbg.frozen(0));
        assert!(find_named_rect(&scene(&state, &mut app, width), "ToggleGridBtn").is_some());
    }
}

#[test]
fn frame_debugger_widget_layout_and_hit_targets_at_all_breakpoints() {
    let mut state = EditorState::default();
    state.tools.frame_dbg.accept(fixture()).unwrap();
    let app = App::new();
    for (width, stacked, columns) in [(900.0, false, true), (650.0, false, false), (340.0, true, false)] {
        let mut tree = me_ui::UiTree::new();
        let root = super::super::frame_debugger_panel::build(&mut tree, &app, &state, width, 450.0);
        tree.set_root(root);
        tree.compute_layout(width, 450.0);
        let rect = |id| crate::workspace::find_rect(&tree, id).unwrap();
        let (toolbar, event_tree, preview) = (rect("FdToolbar"), rect("FdTreePane"), rect("FdPreviewPane"));
        assert_eq!(toolbar.height, if stacked { 26.0 } else { 32.0 });
        if stacked { assert!(preview.y >= event_tree.y + event_tree.height); }
        else { assert!(preview.x >= event_tree.x + event_tree.width); }
        assert_eq!(crate::workspace::find_rect(&tree, "FdStatePane").is_some(), columns);
        let label = rect("Btn_FdStepPrev::Label");
        assert_eq!(crate::controls::hover_name(&tree, label.x + label.width * 0.5, label.y + label.height * 0.5), "Btn_FdStepPrev");
        assert!(tree.iter().any(|(_, n)| matches!(n.kind, WidgetKind::ViewportSlot { view_id: PREVIEW_VIEW_ID, .. })));
        assert!(!tree.iter().any(|(_, n)| n.name.ends_with("::TimingFill")));
    }
}

#[test]
fn frame_debugger_target_options_follow_the_button_inside_short_and_offset_docks() {
    use super::super::frame_debugger_panel;
    use crate::{controls::EditorInputController, controls_ctx::{find_named_rect, hover_name}};
    use me_ui::{UiStyle, UiTree};
    use winit::event::{ElementState, MouseButton};

    let mut app = crate::build_editor_app(true);
    let (x, y) = (119.0, 41.0);
    for (w, h, visible, scale, trigger) in [(448.0, 110.0, 110.0, 1.0, "Drop_FdEmptyTarget"), (880.0, 360.0, 360.0, 1.5, "Drop_FdEmptyTarget"),
        (260.0, 138.0, 138.0, 2.0, "Drop_FdTargetViewport"), (198.0, 64.0, 64.0, 1.5, "Drop_FdTargetViewport"),
        (260.0, 48.0, 39.0, 1.5, "Drop_FdTargetViewport"), (164.0, 48.0, 39.0, 1.0, "Drop_FdTargetViewport")] {
        let mut state = EditorState::default();
        let mut input = EditorInputController::default();
        let build = |state: &EditorState, app: &App| {
            let mut tree = UiTree::new();
            tree.set_scale_factor(scale);
            let root = tree.spawn("Window", WidgetKind::Panel, UiStyle { width: Some(x + w), height: Some(y + h), ..Default::default() });
            tree.set_root(root);
            let dock = tree.spawn("DockPane", WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(w), height: Some(visible), clip_children: true, ..Default::default() });
            tree.add_child(root, dock);
            let panel = frame_debugger_panel::build(&mut tree, app, state, w, h);
            tree.add_child(dock, panel);
            tree.compute_layout(w + x, h + y);
            if frame_debugger_panel::attach_target_menu(&mut tree, state) { tree.compute_layout(w + x, h + y); }
            tree
        };
        let center = |tree: &UiTree, id: &str| {
            let r = find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id} at {w}×{h}"));
            assert!(r.x >= x && r.y >= y && r.x + r.width <= x + w && r.y + r.height <= y + visible, "{id} {w}×{visible}: {r:?}");
            let point = [r.x + r.width * 0.5, r.y + r.height * 0.5];
            assert_eq!(hover_name(tree, point[0], point[1]), id, "{w}×{visible}");
            point
        };
        let mut click = |tree: &UiTree, id: &str, state: &mut EditorState, app: &mut App| {
            let [x, y] = center(tree, id);
            input.handle_cursor_moved(x, y, Some(tree), state, app);
            for edge in [ElementState::Pressed, ElementState::Released] {
                input.handle_mouse_button(MouseButton::Left, edge, tree, state, app, None);
            }
        };
        for (id, target) in [("FdTargetScene", Target::Scene), ("FdTargetGame", Target::Game)] {
            let closed = build(&state, &app);
            click(&closed, trigger, &mut state, &mut app);
            let open = build(&state, &app);
            let button = find_named_rect(&open, trigger).unwrap();
            let menu = find_named_rect(&open, "FdTarget::Menu").unwrap();
            if visible == 39.0 { assert!(menu.x > button.x + button.width || menu.x + menu.width < button.x); }
            else { assert_eq!(menu.x, button.x.min(x + w - menu.width)); }
            if h == 110.0 { assert!(menu.y + menu.height < button.y); }
            if h >= 138.0 { assert!(menu.y > button.y + button.height); }
            center(&open, "FdTargetGame");
            center(&open, "FdTargetScene");
            click(&open, id, &mut state, &mut app);
            assert_eq!(state.tools.frame_dbg.target, target);
            assert!(state.tools.frame_dbg.menu.is_none() && state.tools.frame_dbg.status == Status::Disabled);
            click(&build(&state, &app), trigger, &mut state, &mut app);
            assert!(state.tools.frame_dbg.menu.is_some());
            click(&build(&state, &app), trigger, &mut state, &mut app);
            assert!(state.tools.frame_dbg.menu.is_none() && state.tools.frame_dbg.target == target);
        }
        click(&build(&state, &app), trigger, &mut state, &mut app);
        assert!(state.tools.frame_dbg.menu.is_some());
        assert!(key(KeyCode::Escape, &mut state, false, false, false));
        assert!(state.tools.frame_dbg.menu.is_none() && state.tools.frame_dbg.status == Status::Disabled);
    }
}

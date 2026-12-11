use super::*;
use crate::{controls_ctx, state::{EditorState, FocusPanel}, tool_state::{frame_debugger_actions::{AttachmentInfo, Event, FrozenCapture, Pass, PreviewOptions, Report, Stage, Timing}, frame_debugger_panel}};
use me_app::App;
use me_gpu::wgpu;
use me_render::frame_debugger::{PixelHistoryStatus, PixelHistoryValue};
use me_ui::{UiTree, WidgetKind};

struct Capture { id: u64, report: Report }

impl FrozenCapture for Capture {
    fn report(&self) -> &Report { &self.report }
    fn capture_id(&self) -> Option<u64> { Some(self.id) }
    fn resources_valid(&self, _: &SceneRenderer) -> bool { true }
    fn replay(&mut self, _: &GpuDevice, _: &mut SceneRenderer, _: &mut EditorOverlayRenderer, _: usize, _: PreviewOptions) -> Result<wgpu::TextureView, String> {
        unreachable!("tests exercise history state and layout without a GPU")
    }
}

fn capture(id: u64) -> Box<dyn FrozenCapture> {
    let passes = [(0, 0..2), (1, 2..2), (1, 2..3)].into_iter().map(|(submit, range)| Pass {
        submit, label: "Same name".into(), graph: None, range, gpu_ms: None, reads: vec![], writes: vec![],
        attachments: [Some(AttachmentInfo { name: "Color0".into(), size: [8, 6], format: "Rgba8Unorm".into(), color_note: "Linear" }), None, None, None, None, None],
    }).collect();
    let events = [0, 0, 2].into_iter().map(|pass| Event {
        pass, kind: "Draw".into(), short_name: "Draw".into(), stage: "pbr_opaque".into(), pipeline: "test".into(), cpu_us: 0.0, entity: None,
        source_name: "test".into(), source: vec![], pipeline_state: vec![], bindings: vec![],
    }).collect();
    Box::new(Capture { id, report: Report { target_size: [8, 6], adapter: "test".into(), backend: "test".into(), timing: Timing::Disabled,
        cpu_us: 0.0, culled: 0, slots_per_page: 0, submits: vec!["S0".into(), "S1".into()], passes, events } })
}

fn target() -> PixelHistoryTarget { PixelHistoryTarget { id: 1, name: "Color0".into(), size: [8, 6] } }

fn row(pass: u32, submit: u32, last_event: Option<u32>, status: PixelHistoryStatus) -> PixelHistoryRow {
    PixelHistoryRow { submit_index: submit, pass_index: pass, pass_name: "Same name".into(), last_event, size: [8, 6], format: "Rgba8Unorm".into(), pixel: Some([5, 1]), status }
}

fn result(query: PixelHistoryQuery, rows: Vec<PixelHistoryRow>) -> PixelHistoryResult { PixelHistoryResult { query, rows, stats: Default::default() } }

#[test]
fn frame_debugger_pixel_history_rejects_old_results_and_keeps_latest_queued_point() {
    let mut state = EditorState::default();
    state.tools.frame_dbg.accept(capture(1)).unwrap();
    let history = &mut state.tools.frame_dbg.pixel_history;
    history.activate(1, target(), [5, 1]);
    let first = history.next_query().unwrap();
    history.running = Some(first);
    assert_eq!(history.status(), "Reading pixel history…");
    history.activate(1, target(), [5, 1]);
    assert!(history.next_query().is_none());
    history.activate(1, target(), [2, 3]);
    let replaced = history.selected.unwrap();
    history.activate(1, target(), [3, 4]);
    let last = history.selected.unwrap();
    assert_eq!(history.status(), "Waiting to read pixel…");
    assert_eq!((last.pixel, history.next_query()), ([3, 4], Some(last)));
    let fd = &mut state.tools.frame_dbg;
    fd.accept_pixel_result(result(first, vec![]));
    fd.accept_pixel_result(result(replaced, vec![]));
    assert!(fd.pixel_history.result.is_none());
    fd.accept_pixel_result(result(last, vec![]));
    assert_eq!(fd.pixel_history.result.as_ref().unwrap().query, last);

    state.arm_frame_debugger();
    let fd = &mut state.tools.frame_dbg;
    assert!(fd.status == Status::Armed);
    assert!(!fd.pixel_history.page && fd.pixel_history.selected.is_none() && fd.pixel_history.result.is_none());
    fd.accept(capture(2)).unwrap();
    fd.pixel_history.activate(2, target(), [3, 4]);
    let new = fd.pixel_history.selected.unwrap();
    fd.accept_pixel_result(result(last, vec![]));
    assert!(fd.pixel_history.result.is_none());
    fd.accept_pixel_result(result(new, vec![]));
    fd.accept_pixel_result(result(last, vec![]));
    assert_eq!(fd.pixel_history.result.as_ref().unwrap().query, new);
    state.close_frame_debugger(None);
    state.tools.frame_dbg.accept_pixel_result(result(new, vec![]));
    assert!(state.tools.frame_dbg.pixel_history.result.is_none());
}

#[test]
fn frame_debugger_pixel_history_locates_exact_pass_without_replacing_filter_or_step_for_empty_pass() {
    let mut state = EditorState::default();
    state.focus_panel = FocusPanel::FrameDebugger;
    let fd = &mut state.tools.frame_dbg;
    fd.accept(capture(8)).unwrap();
    fd.stage = Stage::Post;
    fd.insert_search("hidden");
    fd.collapsed.insert(0);
    fd.collapsed_submits.insert(0);
    fd.collapsed_submits.insert(1);
    fd.pixel_history.activate(8, target(), [5, 1]);
    let query = fd.pixel_history.selected.unwrap();
    fd.accept_pixel_result(result(query, vec![row(0, 0, Some(1), PixelHistoryStatus::ReadbackFailed), row(1, 1, None, PixelHistoryStatus::Discarded)]));
    assert!(fd.jump_pixel_history(0));
    assert_eq!(fd.selected, 1);
    assert_eq!(fd.pixel_history.reveal_pass, Some(0));
    assert_eq!(fd.pixel_history.reveal_event, Some(1));
    assert!(!fd.collapsed.contains(&0) && !fd.collapsed_submits.contains(&0));
    assert!(fd.jump_pixel_history(1));
    assert_eq!(fd.selected, 1);
    assert_eq!(fd.pixel_history.reveal_pass, Some(1));
    assert_eq!(fd.pixel_history.reveal_event, None);
    assert!(!fd.collapsed_submits.contains(&1));
    assert_eq!(fd.search, "hidden");
    assert!(fd.stage == Stage::Post && fd.pixel_history.focus == PixelFocus::Rows);
    assert_eq!(fd.pixel_history.selected, Some(query));
    let tree = build(&state, 860.0);
    assert!(controls_ctx::find_named_rect(&tree, "FdPassRow_1").is_some());
    assert!(controls_ctx::find_named_rect(&tree, "FdEventRow_1").is_none());
    assert!(contains_label(&tree, "No captured event"));
    state.tools.frame_dbg.insert_search("pass");
    assert!(state.tools.frame_dbg.pixel_history.reveal_pass.is_none());
}

#[test]
fn frame_debugger_pixel_history_narrow_rows_scroll_and_expose_all_statuses() {
    let mut state = EditorState::default();
    state.focus_panel = FocusPanel::FrameDebugger;
    let fd = &mut state.tools.frame_dbg;
    fd.accept(capture(3)).unwrap();
    fd.pixel_history.activate(3, target(), [5, 1]);
    let query = fd.pixel_history.selected.unwrap();
    let values = [
        (PixelHistoryStatus::InvalidAttachment, "Invalid attachment view or size"),
        (PixelHistoryStatus::Discarded, "Output discarded at Pass end"),
        (PixelHistoryStatus::UndefinedContents, "Pixel contents undefined"),
        (PixelHistoryStatus::UnresolvedMsaa, "Selected output is unresolved MSAA"),
        (PixelHistoryStatus::UnsupportedFormat, "Unsupported color format"),
        (PixelHistoryStatus::ReadbackUnavailable, "Attachment cannot be copied for readback"),
        (PixelHistoryStatus::BudgetExceeded, "Readback limit reached"),
        (PixelHistoryStatus::ReadbackFailed, "Pixel readback failed"),
        (PixelHistoryStatus::Value(PixelHistoryValue::Unorm { rgba: [0; 4], linear: [0.0; 4], srgb: false }), "RGBA 0, 0, 0, 0"),
        (PixelHistoryStatus::Value(PixelHistoryValue::Float16 { bits: [0x7E00, 0x7C00, 0xFC00, 0x4400], linear: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 4.0] }), "RGBA NaN, +Inf, -Inf, 4"),
    ];
    let rows = (0..132).map(|index| {
        let mut row = row(0, 0, Some(1), values[index % values.len()].0.clone());
        if index == 7 { row.pass_name = "UnbrokenLongPassName".repeat(9); }
        row
    }).collect();
    fd.accept_pixel_result(result(query, rows));
    let width = 300.0;
    let tree = build(&state, width);
    assert!(controls_ctx::find_named_rect(&tree, "Btn_FdPickPixel").is_some());
    let fd = &mut state.tools.frame_dbg;
    assert!(fd.pixel_key(KeyCode::Tab, false, false, false));
    assert!(fd.pixel_key(KeyCode::End, false, false, false));
    assert_eq!(fd.pixel_history.focused_row, 131);
    let tree = build(&state, width);
    let history = controls_ctx::find_named_rect(&tree, "FdPixelHistoryScroll").unwrap();
    let last = controls_ctx::find_named_rect(&tree, "FdPixelHistoryRow_131").unwrap();
    assert!(last.x >= history.x && last.x + last.width <= history.x + history.width);
    assert!(last.y >= history.y && last.y + last.height <= history.y + history.height + 1.0);
    assert!(controls_ctx::find_named_rect(&tree, "FdPixelHistoryRow_0").is_none());

    for (index, (_, text)) in values.iter().enumerate() {
        let fd = &mut state.tools.frame_dbg;
        assert!(fd.jump_pixel_history(index));
        let tree = build(&state, width);
        assert!(contains_label(&tree, text), "missing {text}");
    }
    assert_eq!(state.tools.frame_dbg.pixel_history.selected, Some(query));
}

fn build(state: &EditorState, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = frame_debugger_panel::build(&mut tree, &App::new(), state, width, 560.0);
    tree.set_root(root);
    tree.compute_layout(width, 560.0);
    tree
}

fn contains_label(tree: &UiTree, query: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains(query)))
}

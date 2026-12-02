use super::{Replay, Report};
use crate::{compositor::EditorCompositor, workspace};
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_ui::{DockNode, DockTab};
use serde_json::json;

pub(super) fn rejection(report: &mut Report, replay: &mut Replay, entity: Entity, slot: u32) {
    let size = [1280, 1080];
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("HR-02 offscreen GPU");
    let target = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
    let mut compositor = EditorCompositor::new(gpu.clone(), target.format);
    let theme = crate::theme_ext::build_ide_theme();
    let selected = replay.state.selected.replace(entity);
    let main = replay.state.dock.main.clone();
    let maximized = replay.state.dock.maximized.take();
    for (panel, title, action) in [
        ("inspector", "Inspector", format!("ScriptReloadSource_{slot}")),
        ("console", "Console", "ConsoleOpenIdeBtn".into()),
    ] {
        replay.state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new(panel, title, true)], active: 0 };
        let tree = workspace::build_editor_ui_tree(&theme, &mut replay.app, &replay.state, size[0] as f32, size[1] as f32);
        let bounds = workspace::find_rect(&tree, &action).map(|r| [r.x, r.y, r.width, r.height]);
        let visible = bounds.is_some_and(|[x, y, w, h]| x >= 0.0 && y >= 0.0 && w > 0.0 && h > 0.0 && x + w <= size[0] as f32 && y + h <= size[1] as f32);
        let paint = compositor.collect_ui_paint(&tree);
        compositor.render_frame(&[], crate::overlay_cfg(&replay.app, &replay.state), false, &paint, &target.view, size);
        let frame = report.run.join(format!("hr02-rejected-{panel}.png"));
        let rgba = target.readback_rgba8(&gpu).expect("read HR-02 capture");
        image::RgbaImage::from_raw(size[0], size[1], rgba).expect("HR-02 capture dimensions").save(&frame).expect("save HR-02 capture");
        report.check(replay.case, "rejected-capture", visible, json!({"panel":panel,"action":action,"bounds":bounds,"size":size,"frame":frame}));
    }
    replay.state.dock.main = main;
    replay.state.dock.maximized = maximized;
    replay.state.selected = selected;
}

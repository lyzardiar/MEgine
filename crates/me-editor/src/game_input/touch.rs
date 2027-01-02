//! Native touch admission for Game View and editor widgets.

use crate::NativeEditorRunner;
use me_ui_bridge::{CanvasTouchKey, CanvasTouchPhase};
#[cfg(any(test, feature = "qa-harness"))]
use std::{ffi::OsString, path::Path};
use winit::{event::{ElementState, MouseButton, Touch, TouchPhase}, event_loop::ActiveEventLoop};

impl NativeEditorRunner {
    pub(crate) fn handle_touch(&mut self, event_loop: &ActiveEventLoop, touch: Touch) {
        let Some(window) = self.docks.window(self.docks.source).or(self.window.as_deref()) else { return; };
        let Some(tree) = &self.last_tree else {
            if self.editor_state.game_input.captured { self.sync_game_layout([0; 2]); }
            return;
        };
        let key = CanvasTouchKey { window: window.id().into(), device: touch.device_id, raw_id: touch.id.into() };
        let phase = match touch.phase {
            TouchPhase::Started => CanvasTouchPhase::Down,
            TouchPhase::Moved => CanvasTouchPhase::Move,
            TouchPhase::Ended => CanvasTouchPhase::Up,
            TouchPhase::Cancelled => CanvasTouchPhase::Cancel,
        };
        let point = crate::native_dock::logical_point([touch.location.x, touch.location.y], self.editor_state.ui_scale_factor);
        let finite = point.into_iter().all(f32::is_finite);
        let continuing = self.editor_touch.is_some_and(|(active, _)| active == key);
        if continuing && (phase == CanvasTouchPhase::Down || phase == CanvasTouchPhase::Move && !finite) { return; }
        if !continuing {
            if self.editor_state.game_touch(&mut self.app, tree, key, phase, point) { return; }
            if phase != CanvasTouchPhase::Down || self.editor_touch.is_some() || self.controls.active_drag.is_some()
                || !finite || super::game_view_hit(tree, point) { return; }
        }
        // Editor widgets keep their single contact interaction, separate from the Game mouse.
        if phase == CanvasTouchPhase::Cancel {
            self.editor_touch = None;
            crate::nav_actions::link::input::finish_drag(&mut self.editor_state, &mut self.app, false);
            self.controls.cancel_canvas_drag(&mut self.editor_state, &mut self.app);
            self.controls.active_drag = None;
            return;
        }
        let previous = self.editor_touch.map_or(point, |(_, point)| point);
        let point = if finite { point } else { previous };
        let mouse = std::mem::replace(&mut self.controls.cursor_px, previous);
        self.controls.editor_touch = true;
        self.controls.handle_cursor_moved(point[0], point[1], Some(tree), &mut self.editor_state, &mut self.app);
        if matches!(phase, CanvasTouchPhase::Down | CanvasTouchPhase::Up) {
            let edge = if phase == CanvasTouchPhase::Down { ElementState::Pressed } else { ElementState::Released };
            let renderer = self.compositor.as_mut().map(|comp| &mut comp.scene_renderer);
            self.controls.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.editor_state, &mut self.app, renderer);
        }
        self.controls.editor_touch = false;
        self.controls.cursor_px = mouse;
        self.editor_touch = (phase != CanvasTouchPhase::Up).then_some((key, point));
        self.editor_state.flush_game_pointer(&mut self.app);
        self.apply_window_action(event_loop);
    }
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn verify_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    let index = args.iter().position(|arg| arg == "--verify-canvas-multi-touch")?;
    Some(match args.get(index + 1..index + 3) {
        Some([fixture, report]) if args.iter().any(|arg| arg == "--nographics") && ![fixture, report].iter().any(|arg| arg.to_string_lossy().starts_with("--")) =>
            me_ui_bridge::canvas_multi_touch_replay::write_canvas_multi_touch_report(Path::new(fixture), Path::new(report)),
        _ => Err("expected --nographics --verify-canvas-multi-touch <fixture.json> <report-dir>".into()),
    })
}

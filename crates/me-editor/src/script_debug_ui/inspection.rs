use super::{DebugService, InspectionReply, view};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_script::{DebugResponse, DebugVariable, ScriptDebugCommand};
use me_ui::{FontKind, UiNodeId, UiTree};
use std::sync::mpsc;
use winit::keyboard::KeyCode;

const PAGE: usize = 6;

type Request = Option<mpsc::Receiver<InspectionReply>>;

#[derive(Default)]
pub(super) struct Panel {
    pause_id: u64,
    frame: Option<u64>,
    scope: Option<u64>,
    offset: usize,
    locals: Vec<DebugVariable>,
    locals_error: Option<String>,
    locals_request: Request,
    pub(super) editing: bool,
    pub(super) open: bool,
    expression: String,
    submitted: String,
    result: Option<Result<DebugVariable, String>>,
    watch_request: Request,
}

impl Panel {
    pub(super) fn clear_pause(&mut self) {
        let expression = std::mem::take(&mut self.expression);
        *self = Self { expression, ..Self::default() };
    }

    pub(super) fn begin_pause(&mut self, service: Option<&dyn DebugService>, pause_id: u64) {
        self.clear_pause();
        self.pause_id = pause_id;
        self.locals_request = self.request(service, ScriptDebugCommand::StackTrace { start: 0, count: Some(1) });
    }

    fn request(&self, service: Option<&dyn DebugService>, command: ScriptDebugCommand) -> Request { service?.inspect(self.pause_id, command) }

    fn fetch_locals(&mut self, service: Option<&dyn DebugService>) {
        if let Some(reference) = self.scope {
            self.locals_request = self.request(service, ScriptDebugCommand::Variables { reference, start: self.offset, count: Some(PAGE + 1) });
        }
    }

    fn evaluate(&mut self, service: Option<&dyn DebugService>) {
        let expression = self.expression.trim();
        if expression.is_empty() || self.watch_request.is_some() { return; }
        self.submitted = expression.into();
        self.result = None;
        self.watch_request = self.request(service, ScriptDebugCommand::Evaluate { frame: self.frame.unwrap_or(0), expression: self.submitted.clone() });
        if self.watch_request.is_none() { self.result = Some(Err("Watch requires a paused script".into())); }
    }

    pub(super) fn poll(&mut self, service: Option<&dyn DebugService>) -> bool {
        let locals = receive(&mut self.locals_request);
        let watch = receive(&mut self.watch_request);
        let changed = locals.is_some() || watch.is_some();
        if let Some(locals) = locals {
            match locals {
                Ok(DebugResponse::StackTrace { frames, .. }) => if let Some(frame) = frames.first() {
                    self.frame = Some(frame.id);
                    self.locals_request = self.request(service, ScriptDebugCommand::Scopes { frame: frame.id });
                },
                Ok(DebugResponse::Scopes(scopes)) => {
                    self.scope = scopes.iter().find(|scope| scope.name == "Locals").map(|scope| scope.variables_reference);
                    self.fetch_locals(service);
                }
                Ok(DebugResponse::Variables(variables)) => self.locals = variables,
                Err(error) => self.locals_error = Some(error),
                _ => self.locals_error = Some("Unexpected VM response".into()),
            }
        }
        if let Some(watch) = watch {
            self.result = Some(watch.and_then(|response| match response {
                DebugResponse::Evaluated(value) => Ok(value),
                _ => Err("Unexpected Watch response".into()),
            }));
        }
        changed
    }

    pub(super) fn click(&mut self, service: Option<&dyn DebugService>, name: &str) -> bool {
        match name {
            "DbgWatchInput" => self.editing = true,
            "DbgWatchEvaluate" => self.evaluate(service),
            "DbgLocalsPrev" | "DbgLocalsNext" => {
                if self.locals_request.is_none() {
                    let offset = if name == "DbgLocalsPrev" { self.offset.saturating_sub(PAGE) }
                        else if self.locals.len() > PAGE { self.offset + PAGE } else { self.offset };
                    if offset != self.offset { self.offset = offset; self.fetch_locals(service); }
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn key(&mut self, service: Option<&dyn DebugService>, key: Option<KeyCode>, text: Option<&str>, ctrl: bool, alt: bool, repeat: bool) {
        match key {
            Some(KeyCode::Escape) => self.editing = false,
            Some(KeyCode::Enter | KeyCode::NumpadEnter) if !repeat => self.evaluate(service),
            Some(KeyCode::Backspace) => { self.expression.pop(); }
            _ if !ctrl && !alt => if let Some(text) = text {
                self.expression.extend(text.chars().filter(|ch| !ch.is_control()).take(1024usize.saturating_sub(self.expression.chars().count())));
            },
            _ => {}
        }
    }
}

fn receive(request: &mut Request) -> Option<InspectionReply> {
    let result = match request.as_ref()?.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => return None,
        Err(mpsc::TryRecvError::Disconnected) => Err("Script pause ended".into()),
    };
    *request = None;
    Some(result)
}

pub(super) fn build(tree: &mut UiTree, menu: UiNodeId, state: &EditorState, width: f32) {
    let panel = &state.code.debugger.inspection;
    let add = |tree: &mut UiTree, id, text: &str, tint| {
        let node = kit::text(tree, id, text, 11.0, tint, FontKind::Mono, Some(width));
        tree.add_child(menu, node);
    };
    let row = kit::row(tree, "DbgLocalsHeader", 22.0, 4.0, [0.0; 2]);
    let title = kit::text_grow(tree, "DbgLocalsTitle", "Locals", 12.0, pk::TEXT, FontKind::SansSemibold);
    tree.add_child(row, title);
    for (id, label, enabled) in [("DbgLocalsPrev", "Prev", panel.offset > 0), ("DbgLocalsNext", "Next", panel.locals.len() > PAGE)] {
        let btn = view::button(tree, state, id, None, label, 44.0, 22.0, pk::TEXT, pk::INPUT, enabled && panel.locals_request.is_none());
        tree.add_child(row, btn);
    }
    if state.code.debugger.native_breakpoints() {
        let entry = super::breakpoints::entry(tree, state, (width - 128.0).clamp(22.0, 96.0));
        tree.add_child(row, entry);
    }
    tree.add_child(menu, row);
    if let Some(error) = &panel.locals_error { add(tree, "DbgLocalsError", error, pk::ERR); }
    else if panel.locals_request.is_some() { add(tree, "DbgLocalsLoading", "Reading paused frame…", pk::MUTED); }
    else if panel.locals.is_empty() { add(tree, "DbgLocalsEmpty", "No locals in this frame", pk::MUTED); }
    else {
        for (index, value) in panel.locals.iter().take(PAGE).enumerate() {
            let text = format!("{}: {} = {}", value.name, value.type_name, value.value.replace(['\r', '\n'], " "));
            let node = kit::text(tree, format!("DbgLocal{index}"), &text, 11.0, pk::TEXT, FontKind::Mono, Some(width));
            tree.add_child(menu, node);
        }
    }
    let row = kit::row(tree, "DbgWatchRow", 22.0, 4.0, [0.0; 2]);
    let label = if panel.expression.is_empty() { "Watch expression".into() }
        else { format!("{}{}", panel.expression, if panel.editing { "▏" } else { "" }) };
    let input = view::button(tree, state, "DbgWatchInput", None, &label, (width - 76.0).max(40.0), 22.0, pk::TEXT, if panel.editing { pk::HOVER } else { pk::INPUT }, true);
    tree.get_mut(input).unwrap().accessible_label = Some("Watch expression".into());
    let eval = view::button(tree, state, "DbgWatchEvaluate", None, "Evaluate", 72.0, 22.0, pk::TEXT, pk::INPUT, !panel.expression.trim().is_empty() && panel.watch_request.is_none());
    tree.add_child(row, input);
    tree.add_child(row, eval);
    tree.add_child(menu, row);
    if panel.watch_request.is_some() { add(tree, "DbgWatchWorking", "Evaluating…", pk::MUTED); }
    else if let Some(result) = &panel.result {
        let (value, color) = match result {
            Ok(value) => (format!("{}: {} = {}", panel.submitted, value.type_name, value.value.replace(['\r', '\n'], " ")), pk::TEXT),
            Err(error) => (error.replace(['\r', '\n'], " "), pk::ERR),
        };
        add(tree, "DbgWatchResult", &value, color);
    }
}

#[cfg(test)]
#[test]
fn native_script_breakpoint_reads_locals_and_evaluates_watch() {
    use crate::{script_debug_ui::{DebugAction, keep_alive_with, paused_click, paused_key, tests::Fixture, with_pause_callback}, workspace::find_rect};
    use me_script::{ScriptComponents, ScriptSessionOptions, ScriptSlot, script_update_system};
    use std::{fs, time::{Duration, Instant}};

    let fixture = Fixture::new();
    let mut state = fixture.state();
    let mut app = crate::build_editor_app(true);
    let relative = "assets/Watch.ts";
    let path = fixture.0.join(relative);
    fs::write(&path, "export default {
  onUpdate() {
    const answer: number = 21;
    this.last = answer;
  }
};
").unwrap();
    state.code.debugger.native = true;
    crate::code_editor::open(&mut state, &path);
    let tree = crate::workspace::build_editor_ui_tree(&me_ui::Theme::default(), &mut app, &state, 1280.0, 720.0);
    let point = find_rect(&tree, "CodeBreakpoint_4").unwrap();
    let cursor = [point.x + point.width * 0.5, point.y + point.height * 0.5];
    let target = crate::controls_ctx::hover_name(&tree, cursor[0], cursor[1]);
    assert_eq!(target, "CodeBreakpoint_4");
    assert!(crate::code_editor::press(&mut state, &mut app, &tree, &target, cursor, false, false));
    assert!(state.code.debugger.local_breakpoint(relative, 4).is_some());
    state.select_by_name(&mut app, "HeroSphere");
    let entity = state.selected.unwrap();
    app.world.entity_mut(entity).insert(ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: relative.into(), ..Default::default() }], 2));
    let options = state.code.debugger.configure(ScriptSessionOptions::editor(&fixture.0, None));
    me_script::begin_play_session(&mut app.world, options).unwrap();
    state.code.debugger.play_changed(true);
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut verified = false;
    let mut submitted = false;
    let mut shell = crate::build_editor_shell_app(true);
    with_pause_callback(|site| keep_alive_with(&mut state, site, |state| {
        assert!(Instant::now() < deadline, "Timed out reading native script inspection");
        assert_eq!((site.location.script_path.as_str(), site.location.line), (relative, 4));
        state.code.debugger.inspection.poll(state.code.debugger.service.as_deref());
        if !submitted && state.code.debugger.inspection.locals.iter().any(|var| var.name == "answer" && var.value == "21") {
            paused_key(state, Some(KeyCode::Space), None, false, true, false, false);
            assert_eq!(state.dock.maximized.as_ref().map(|tab| tab.id.as_str()), Some("code_editor"));
            paused_key(state, Some(KeyCode::Space), None, false, true, false, false);
            assert!(state.dock.maximized.is_none());
            let tree = crate::workspace::build_editor_ui_tree(&me_ui::Theme::default(), &mut shell, state, 1280.0, 720.0);
            assert!(find_rect(&tree, "DbgLocal0").is_some());
            paused_click(state, "DbgWatchInput", false);
            paused_key(state, None, Some("answer * 2"), false, false, false, false);
            paused_key(state, Some(KeyCode::Enter), None, false, false, false, false);
            submitted = true;
        }
        if let Some(watch) = &state.code.debugger.inspection.result {
            assert_eq!(watch.as_ref().unwrap().value, "42");
            verified = true;
            state.code.debugger.action = Some(DebugAction::Continue);
        }
    }), || script_update_system(&mut app.world));
    assert!(verified, "Native debugger did not reach the configured breakpoint");
    assert!(state.code.debugger.inspection.locals.is_empty());
    state.code.debugger.play_changed(false);
}

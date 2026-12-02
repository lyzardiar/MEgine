use super::{CLEAR, CONTROLS, EDIT_ALT, EDIT_HEIGHT, EDIT_WIDTH, LOCATE, REBIND, Report, TARGET, Verification, VerifyResult, WIDTH, WINDOW};
use crate::{controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput, menu_engine::MenuEntry, state::{FocusedInput, OpenMenu}};
use me_render::sprite_assets::InlineSpriteState;
use me_scene::{InlineSpriteRef, TransactionLog, UiText};
use me_ui::{DockNode, DockTab, FontKind, SplitAxis, UiRect, UiTree, WidgetKind};
use me_ui_bridge::CanvasInlineSpriteAssets;
use serde_json::{Value, json};
use std::path::Path;
use winit::{event::MouseScrollDelta, keyboard::{KeyCode, ModifiersState}};

pub(super) struct Replay<'a> {
    editor: Verification,
    report: &'a mut Report,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct History {
    undo: usize,
    pub redo: usize,
    dirty: bool,
}

pub(super) fn expect(condition: bool, message: impl Into<String>) -> VerifyResult {
    if condition { Ok(()) } else { Err(message.into().into()) }
}

impl<'a> Replay<'a> {
    pub(super) fn new(mut editor: Verification, report: &'a mut Report) -> Self {
        let tabs = |names: &[&str]| Box::new(DockNode::Tabs { tabs: names.iter().map(|name| DockTab::new(*name, *name, true)).collect(), active: 0 });
        let left = 180.0;
        let available = WINDOW[0] as f32 - left - 6.0;
        editor.state.show_activity_bar = false;
        editor.state.game_maximize_on_play = false;
        editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: left / (WINDOW[0] as f32 - 3.0), first: tabs(&["hierarchy"]),
            second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (available - WIDTH) / available,
                first: Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.70, first: tabs(&["scene_view", "game_view"]), second: tabs(&["project"]) }),
                second: tabs(&["inspector"]) }) };
        editor.state.dock.maximized = None;
        editor.state.refresh_assets();
        Self { editor, report }
    }

    pub(super) fn phase(&mut self, phase: &'static str) { self.report.phase = phase; }

    pub(super) fn checkpoint(&mut self, id: &str, detail: Value) {
        let history = self.history();
        self.report.checks.push(json!({"id": id, "detail": detail, "undo": history.undo, "redo": history.redo, "dirty": history.dirty}));
    }

    pub(super) fn select(&mut self) -> VerifyResult {
        let target = self.editor.entity(TARGET);
        self.click(&format!("EntityRow_{}", target.to_bits()))?;
        expect(self.editor.state.inspected_entity() == Some(target), "Hierarchy did not select ProbeText")
    }

    pub(super) fn check_width(&mut self) -> VerifyResult {
        let tree = self.editor.tree();
        let width = rect(&tree, "InspectorBody")?.width;
        expect((width - WIDTH).abs() < 0.01, format!("Inspector measured {width} px, expected {WIDTH} px"))?;
        let vertical = [EDIT_WIDTH, EDIT_HEIGHT, EDIT_ALT, LOCATE, REBIND, CLEAR];
        let slots = vertical.iter().map(|id| rect(&tree, id)).collect::<Result<Vec<_>, _>>()?;
        expect(slots.windows(2).all(|pair| bottom(pair[0]) <= pair[1].y + 0.01), "binding fields and actions are not stacked vertically")?;
        self.checkpoint("inspector_layout", json!({"measured_px": width, "vertical_order": vertical}));
        Ok(())
    }

    pub(super) fn read(&mut self) -> Result<UiText, Box<dyn std::error::Error>> {
        let target = self.editor.entity(TARGET);
        self.editor.app.world.get::<UiText>(target).cloned().ok_or("ProbeText has no UiText".into())
    }

    pub(super) fn history(&self) -> History {
        let log = self.editor.app.world.resource::<TransactionLog>();
        History { undo: log.undo_len(), redo: log.redo_len(), dirty: self.editor.state.scene_dirty }
    }

    pub(super) fn unchanged(&mut self, text: &UiText, history: History) -> VerifyResult {
        expect(self.read()? == *text, "UiText differs from the expected author snapshot")?;
        let actual = self.history();
        expect(actual == history, format!("expected history {history:?}, got {actual:?}"))
    }

    pub(super) fn one_edit(&mut self, after: &UiText, action: impl FnOnce(&mut Self) -> VerifyResult) -> VerifyResult {
        let before = self.read()?;
        let history = self.history();
        action(self)?;
        self.verify_one_edit(&before, history, after)
    }

    pub(super) fn verify_one_edit(&mut self, before: &UiText, history: History, after: &UiText) -> VerifyResult {
        let committed = History { undo: history.undo + 1, redo: 0, dirty: true };
        expect(before != after, "test error: expected an actual UiText edit")?;
        self.unchanged(after, committed)?;
        self.undo();
        self.unchanged(before, History { undo: history.undo, redo: 1, dirty: true })?;
        self.redo();
        self.unchanged(after, committed)
    }

    pub(super) fn undo(&mut self) { self.key(KeyCode::KeyZ, true); }
    pub(super) fn redo(&mut self) { self.key(KeyCode::KeyY, true); }

    pub(super) fn key(&mut self, code: KeyCode, ctrl: bool) {
        let editor = &mut self.editor;
        editor.controls.modifiers = if ctrl { ModifiersState::CONTROL } else { ModifiersState::empty() };
        for pressed in [true, false] {
            editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
        }
        editor.controls.modifiers = ModifiersState::empty();
        editor.app.tick_edit_only();
    }

    pub(super) fn field(&mut self, id: &str, value: &str) -> VerifyResult {
        self.click(id)?;
        expect(self.editor.state.focused_input == FocusedInput::InspectorCanvas, format!("{id} did not receive input focus"))?;
        self.key(KeyCode::KeyA, true);
        self.editor.controls.handle_ime_commit(value, &mut self.editor.state);
        self.key(KeyCode::Enter, false);
        Ok(())
    }

    fn reveal(&mut self, id: &str) -> Result<UiTree, Box<dyn std::error::Error>> {
        let tree = self.editor.tree();
        let target = rect(&tree, id)?;
        if !CONTROLS.contains(&id) && !id.starts_with("InlineSpriteDiagnostic_") { return Ok(tree); }
        let body = rect(&tree, "InspectorBody")?;
        let offset = if target.y < body.y { target.y - body.y - 4.0 } else { (bottom(target) - bottom(body) + 4.0).max(0.0) };
        if offset == 0.0 { return Ok(tree); }
        self.editor.move_cursor(center(body));
        self.editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -offset / 66.0), Some(&tree), &mut self.editor.state, &mut self.editor.app);
        Ok(self.editor.tree())
    }

    pub(super) fn click(&mut self, id: &str) -> VerifyResult {
        let tree = self.reveal(id)?;
        let bounds = rect(&tree, id)?;
        let at = center(bounds);
        if CONTROLS.contains(&id) {
            let body = rect(&tree, "InspectorBody")?;
            expect(bounds.width > 0.0 && bounds.height > 0.0 && bounds.x >= body.x - 0.01 && bounds.x + bounds.width <= body.x + body.width + 0.01
                && body.contains(at[0], at[1]), format!("{id} outside the Inspector body: {bounds:?} vs {body:?}"))?;
        }
        let hit = hover_name(&tree, at[0], at[1]);
        expect(hit == id, format!("{id} center {at:?} hit {hit:?}"))?;
        self.report.hits.push(json!({"phase": self.report.phase, "control": id, "point": at, "rect": [bounds.x, bounds.y, bounds.width, bounds.height]}));
        self.editor.click_position(at);
        Ok(())
    }

    pub(super) fn choose(&mut self, path: &Path, slice: u32, label: &str) -> VerifyResult {
        let state = &self.editor.state;
        expect(state.open_menu == OpenMenu::CanvasPicker, "inline Sprite action did not open the slice menu")?;
        let sprite = state.project_sprite_sources.get(path).ok_or("fixture Sprite absent from Project index")?;
        expect(sprite.slices.iter().any(|entry| entry.id == slice && entry.name == label), format!("fixture does not contain {label} #{slice}"))?;
        let entries = crate::inspector_2d_actions::picker_entries(state, &self.editor.app);
        let candidates: Vec<_> = entries.into_iter().filter_map(|entry| match entry {
            MenuEntry::Item { id, label: title, enabled: true, .. } if title.contains(label) => Some(id),
            _ => None,
        }).collect();
        let [id] = candidates.as_slice() else { return Err(format!("expected one visible choice for {label} #{slice}, found {}", candidates.len()).into()); };
        self.click(id)?;
        expect(self.editor.state.open_menu != OpenMenu::CanvasPicker, "slice choice did not close the picker")
    }

    pub(super) fn verify_location(&self, path: &Path, slice: u32) -> VerifyResult {
        let state = &self.editor.state;
        expect(state.selected_asset.as_deref() == Some(path) && state.project_sprite_slice == slice, "Locate did not select the authored Sprite slice in Project")
    }

    pub(super) fn refresh_assets(&mut self) { self.editor.state.refresh_assets(); }

    pub(super) fn sample(&mut self, reference: &InlineSpriteRef, missing: bool) -> VerifyResult {
        let editor = &mut self.editor;
        let tree = editor.tree();
        let paint = editor.compositor.collect_ui_paint(&tree);
        editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
        let reference = reference.into();
        let sample = editor.app.world.get_resource::<CanvasInlineSpriteAssets>().and_then(|assets| assets.sample(&reference));
        expect(sample.is_some_and(|sample| matches!(sample.state, InlineSpriteState::Missing { .. }) == missing),
            format!("unexpected published sample for {reference:?}, expected missing={missing}: {sample:?}"))
    }

    pub(super) fn missing_label(&mut self) -> VerifyResult {
        let tree = self.reveal("InlineSpriteDiagnostic_0")?;
        let body = rect(&tree, "InspectorBody")?;
        expect(tree.iter().any(|(_, node)| node.name == "InlineSpriteStatus_0" && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Missing")),
            "Inspector did not show Missing for binding 0")?;
        let (_, detail) = tree.iter().find(|(_, node)| node.name == "InlineSpriteDiagnostic_0").ok_or("missing reference diagnostic")?;
        let WidgetKind::Label { text, font_size } = &detail.kind else { return Err("reference diagnostic is not a label".into()); };
        let bounds = detail.computed_rect;
        expect(text.contains("GUID") && text.lines().count() > 1 && !detail.style.ellipsis && bounds.x >= body.x && bounds.x + bounds.width <= body.x + body.width + 0.01
            && text.lines().all(|line| crate::kit::measure(line, *font_size, FontKind::Sans) <= bounds.width + 0.01),
            "missing reference text must wrap and fit the 200 px Inspector")
    }

    pub(super) fn play_stop(&mut self, authored: &UiText) -> VerifyResult {
        let history = self.history();
        self.click("PlayButton")?;
        expect(self.editor.state.is_playing, "Play button did not enter Play")?;
        expect(self.read()? == *authored, "Play did not start with the author values")?;
        self.read_only()?;
        self.click("PauseButton")?;
        expect(self.editor.state.is_playing && self.editor.state.is_paused, "Pause button did not pause Play")?;
        self.read_only()?;
        expect(self.read()? == *authored, "read-only input changed runtime UiText")?;
        let target = self.editor.entity(TARGET);
        // Give Stop a different runtime value to restore through the normal snapshot path.
        self.editor.app.world.get_mut::<UiText>(target).ok_or("missing runtime UiText")?.inline_sprite_bindings[0].alt = "Runtime only".into();
        self.click("PlayButton")?;
        expect(!self.editor.state.is_playing, "Play button did not stop Play")?;
        self.unchanged(authored, history)
    }

    fn read_only(&mut self) -> VerifyResult {
        let initial = self.history();
        for id in CONTROLS {
            let tree = self.reveal(id)?;
            let point = center(rect(&tree, id)?);
            let body = rect(&tree, "InspectorBody")?;
            let hit = hover_name(&tree, point[0], point[1]);
            expect(body.contains(point[0], point[1]) && hit != id, format!("{id} at {point:?} is outside the Play test area or still interactive"))?;
            self.report.hits.push(json!({"phase": self.report.phase, "control": id, "point": point, "resolved": hit, "read_only": true, "paused": self.editor.state.is_paused}));
            self.editor.click_position(point);
        }
        expect(self.history() == initial && self.editor.state.open_menu != OpenMenu::CanvasPicker && self.editor.state.focused_input != FocusedInput::InspectorCanvas,
            "read-only input generated a transaction, draft, or picker")
    }
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect, Box<dyn std::error::Error>> {
    find_named_rect(tree, id).ok_or_else(|| format!("missing layout node {id}").into())
}
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }
fn bottom(rect: UiRect) -> f32 { rect.y + rect.height }

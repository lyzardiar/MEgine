//! Deterministic focus and callback observations for headless Canvas replay.

use me_ecs::{Entity, World};
use me_scene::{SceneName, ScrollRect, UiButton, UiInputField, UiText};
use me_ui::SelectableVisualState;
use crate::{CanvasClick, CanvasFocusDiagnostic, CanvasFocusIssue, CanvasFocusState, CanvasRuntime};
use std::{cell::Cell, collections::HashMap};

#[derive(Default)]
pub struct CanvasTrace {
    focus: Cell<Option<(Option<Entity>, CanvasFocusState)>>,
    input_counts: HashMap<Entity, (u32, u32)>,
    echoes: HashMap<Entity, String>,
    visuals: HashMap<Entity, SelectableVisualState>,
    clicks: u32,
    values: u32,
    submits: u32,
    missing: u32,
    drag_sequence: u64,
}

impl CanvasTrace {
    pub fn link_click_line(world: &World, click: &crate::CanvasLinkClick) -> String {
        format!("Canvas link-click: entity={:?} link_id={:?} span={} count={}", name(world, click.entity), click.link_id, click.span_index, click.count)
    }

    pub fn link_cancel_line(world: &World, cancel: &crate::CanvasLinkCancel) -> String {
        format!("Canvas link-cancel: entity={:?} link_id={:?} span={} reason={:?}", name(world, cancel.entity), cancel.link_id, cancel.span_index, cancel.reason)
    }

    pub fn focus(&self, world: &World) {
        let runtime = world.resource::<CanvasRuntime>();
        let state = (runtime.focused_entity(), runtime.focus_state());
        if self.focus.replace(Some(state)) == Some(state) { return; }
        let entity = focus_label(world, state.0);
        println!("Canvas focus: entity={entity} mode={:?}", state.1);
    }

    pub fn click(&mut self, world: &World, click: CanvasClick) {
        self.clicks += 1;
        let button = name(world, click.button);
        println!("Canvas click: button={button:?} count={}", click.count);
    }

    pub fn diagnostic(&mut self, world: &World, diagnostic: CanvasFocusDiagnostic) {
        if diagnostic.issue != CanvasFocusIssue::FocusExplicitTargetMissing { return; }
        let Some(direction) = diagnostic.direction else { return; };
        self.missing += 1;
        let entity = name(world, diagnostic.entity);
        println!("Canvas nav-missing: entity={entity:?} dir={direction:?} target_id={}", diagnostic.stable_id);
    }

    pub fn input_callbacks(&mut self, world: &World, entity: Entity) {
        let history = world.resource::<CanvasRuntime>().input_history(world, entity);
        let previous = self.input_counts.get(&entity).copied().unwrap_or_default();
        let current = (history.value_changed, history.submitted);
        if current == previous { return; }
        self.input_counts.insert(entity, current);
        let input = name(world, entity);
        let text = history.last_value.as_deref().unwrap_or("<redacted>");
        if current.0 > previous.0 {
            self.values += current.0 - previous.0;
            println!("Canvas value-changed: input={input:?} text={text:?} count={}", current.0);
        }
        if current.1 > previous.1 {
            self.submits += current.1 - previous.1;
            println!("Canvas submit: input={input:?} text={text:?}");
        }
    }

    pub fn missing_count(&self) -> u32 { self.missing }

    pub fn observe_editor_history(&mut self, world: &World, missing: u32) {
        let runtime = world.resource::<CanvasRuntime>();
        (self.clicks, self.values, self.submits) = runtime.frame().nodes.iter().fold((0, 0, 0), |(clicks, values, submits), node| {
            let history = runtime.input_history(world, node.entity);
            (clicks + runtime.click_count(node.entity), values + history.value_changed, submits + history.submitted)
        });
        self.missing = missing;
    }

    pub fn step(&mut self, world: &World, [width, height]: [u32; 2], index: usize) {
        let runtime = world.resource::<CanvasRuntime>();
        for line in runtime.canvas_drag_trace_after(&mut self.drag_sequence) { println!("{line}"); }
        for line in runtime.canvas_drag_trace_step(world, index, crate::MOUSE_POINTER_ID) { println!("{line}"); }
        let focus = runtime.focused_entity();
        let entity = focus_label(world, focus);
        let mode = runtime.focus_state();
        let bounds = focus.and_then(|entity| runtime.frame().clipped_screen_rect(entity))
            .map(|rect| [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height]);
        println!("Canvas step: index={index} entity={entity} mode={mode:?} size={width}x{height} bounds={bounds:?} clicks={} value_changes={} submits={} missing_diagnostics={}",
            self.clicks, self.values, self.submits, self.missing);
        for node in &runtime.frame().nodes {
            let entity = node.entity;
            let label = name(world, entity);
            if world.get::<UiButton>(entity).is_some() || world.get::<UiInputField>(entity).is_some() {
                let state = runtime.selectable_visual_state(world, entity);
                let previous = self.visuals.insert(entity, state).unwrap_or_default();
                if state != previous {
                    println!("Canvas visual: step={index} entity={label:?} state={state:?}");
                }
            }
            if let Some(button) = world.get::<UiButton>(entity) {
                println!("Canvas button: step={index} entity={label:?} enabled={} clicks={}", button.interactable, runtime.click_count(entity));
            }
            if let Some(field) = world.get::<UiInputField>(entity).filter(|field| field.content_type != me_scene::InputContentType::Password) {
                let (caret, preedit) = runtime.inputs.replay_edit_state(entity, &field.text);
                let history = runtime.input_history(world, entity);
                println!("Canvas input: step={index} entity={label:?} text={:?} caret={caret:?} preedit={preedit:?} submits={}", field.text, history.submitted);
            }
            if let Some(rect) = runtime.frame().clipped_screen_rect(entity) && (world.get::<UiButton>(entity).is_some() || world.get::<UiInputField>(entity).is_some()) {
                println!("Canvas rect: step={index} entity={label:?} bounds={:?}", [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height]);
            }
            if world.get::<ScrollRect>(entity).is_some() && let Some(status) = runtime.scroll_status(world, entity) {
                println!("Canvas scroll: step={index} entity={label:?} normalized={:?}", status.normalized_position);
            }
            if let Some(text) = world.get::<UiText>(entity).filter(|_| !label.is_empty())
                && self.echoes.get(&entity) != Some(&text.text)
            {
                println!("Canvas text: step={index} entity={label:?} text={:?}", text.text);
                self.echoes.insert(entity, text.text.clone());
            }
        }
    }
}

fn name(world: &World, entity: Entity) -> &str {
    world.get::<SceneName>(entity).map_or("", |name| name.0.as_str())
}

fn focus_label(world: &World, entity: Option<Entity>) -> String {
    entity.map_or_else(|| "None".to_owned(), |entity| format!("{:?}", name(world, entity)))
}

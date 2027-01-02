use crate::{action_input, canvas_events::{CanvasEvent, KeyPhase}};
use crate::canvas_input::{CanvasInput, GameInputState};
#[cfg(any(test, feature = "qa-harness"))]
use me_ui_bridge::canvas_replay_trace::CanvasTrace;
use me_app::App;
use me_base::Vec2;
use me_ecs::{Mut, World, bevy_ecs};
#[cfg(any(test, feature = "qa-harness"))]
use me_platform::GamepadButton;
use me_platform::{GamepadId, GamepadState, KeyCode};
use me_render::{CameraStackTarget2D, ExtractedScene};
#[cfg(any(test, feature = "qa-harness"))]
use me_scene::{UiDropdown, UiSlider, UiToggle};
use me_ui_bridge::{CanvasA11yHostState, CanvasCancelReason, CanvasGameTouches, CanvasPointerEvent, CanvasPointerSample, CanvasRuntime, CanvasScreenPresentation, CanvasView, CanvasViewport, CanvasWheelDelta, CanvasWheelResult, CanvasWheelSample, MOUSE_POINTER_ID, PointerAction};
use me_ui_bridge::input_actions::{CanvasActionFeedback, GameActionRuntime};
use std::{cell::Cell, collections::HashSet, sync::Arc, time::Duration};

#[derive(Default, me_ecs::Resource)]
pub(crate) struct PlayerScreenPlan(pub Option<Arc<CanvasScreenPresentation>>);

pub(crate) fn layout_canvas(world: &mut World, canvas: &mut CanvasRuntime, view: CanvasView) {
    if let Some(screen) = world.get_resource::<PlayerScreenPlan>().and_then(|plan| plan.0.as_ref()) {
        let plan = screen.canvas_plan();
        canvas.layout_screen_view(world, view, plan);
    } else { canvas.layout_frame(world, view); }
}

pub fn screen_reader_state(runtime: &CanvasRuntime, view_available: bool, focused: bool) -> CanvasA11yHostState {
    if !view_available || runtime.frame().view().is_none_or(|view| !view.viewport.is_valid()) { CanvasA11yHostState::Withdrawn }
    else if focused { CanvasA11yHostState::OPERABLE }
    else { CanvasA11yHostState::READABLE }
}

pub struct PlayerCanvas {
    viewport: CanvasViewport,
    view_id: u64,
    max_texture_side: u32,
    sample_time: u64,
    input: CanvasInput,
    focused: bool,
    actions: GameActionRuntime,
    action_frame: u64,
    action_frame_open: Cell<bool>,
    action_time: Duration,
    routed_keys: HashSet<KeyCode>,
    consumed_keys: HashSet<KeyCode>,
    #[cfg(any(test, feature = "qa-harness"))]
    trace: CanvasTrace,
    #[cfg(any(test, feature = "qa-harness"))]
    replay_input: ([f32; 2], bool, bool),
    #[cfg(any(test, feature = "qa-harness"))]
    replay_standard: bool,
    #[cfg(any(test, feature = "qa-harness"))]
    trace_input_callbacks: bool,
    #[cfg(any(test, feature = "qa-harness"))]
    inline_link_trace: Option<std::cell::RefCell<Vec<String>>>,
}

#[cfg_attr(not(any(test, feature = "qa-harness")), allow(dead_code))]
pub(crate) enum RoutedCanvasInput<'a> {
    Pointer(&'a CanvasPointerEvent),
    Wheel(CanvasWheelSample, CanvasWheelResult),
}

impl PlayerCanvas {
    pub fn new(app: &mut App, width: u32, height: u32, dpi: f32, max_texture_side: u32) -> Result<Self, String> {
        let mut canvas = Self { viewport: CanvasViewport::from_target(0, 0, dpi), view_id: 1, max_texture_side, sample_time: 0,
            input: CanvasInput::default(), focused: true, actions: GameActionRuntime::default(), action_frame: 0, action_frame_open: Cell::new(false), action_time: Duration::ZERO,
            routed_keys: HashSet::new(), consumed_keys: HashSet::new(),
            #[cfg(any(test, feature = "qa-harness"))]
            trace: CanvasTrace::default(),
            #[cfg(any(test, feature = "qa-harness"))]
            replay_input: Default::default(),
            #[cfg(any(test, feature = "qa-harness"))]
            replay_standard: false,
            #[cfg(any(test, feature = "qa-harness"))]
            trace_input_callbacks: true,
            #[cfg(any(test, feature = "qa-harness"))]
            inline_link_trace: None,
        };
        canvas.set_size(app, width, height)?;
        app.world.init_resource::<GameInputState>();
        app.world.init_resource::<CanvasGameTouches>();
        if canvas.viewport.is_valid() { app.tick_edit_only(); }
        canvas.prepare_script_layout(app);
        Ok(canvas)
    }

    pub fn target_size(&self) -> [u32; 2] { self.viewport.target_size }
    pub(crate) fn view_id(&self) -> u64 { self.view_id }

    pub fn invalidate_view(&mut self, world: &mut World) {
        self.view_id = self.view_id.checked_add(1).expect("Player Canvas view ID exhausted");
        me_script::ScriptCanvasLayoutSource::invalidate(world);
        me_ui_bridge::cancel_game_touches(world, self.sample_time);
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn redact_input_trace(&mut self) { self.trace_input_callbacks = false; }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn trace_inline_links(&mut self) { self.inline_link_trace = Some(Default::default()); }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn take_inline_links(&mut self) -> Vec<String> {
        self.inline_link_trace.as_mut().map(|trace| std::mem::take(trace.get_mut())).unwrap_or_default()
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn set_replay_viewport(&mut self, app: &mut App, size: [u32; 2], dpi: f32, content_origin: [f32; 2]) -> Result<(), String> {
        if !dpi.is_finite() || dpi <= 0.0 || !content_origin.into_iter().all(f32::is_finite) {
            return Err("invalid Canvas screen reader viewport".into());
        }
        self.set_size(app, size[0], size[1])?;
        self.viewport.dpi_scale = dpi;
        self.viewport.window_slot.x = content_origin[0];
        self.viewport.window_slot.y = content_origin[1];
        self.refresh(app);
        Ok(())
    }

    fn set_size(&mut self, app: &mut App, width: u32, height: u32) -> Result<(), String> {
        if width > 0 && height > 0 && (width > self.max_texture_side || height > self.max_texture_side) {
            return Err(format!("requested Canvas target {width}x{height} exceeds GPU limit {}", self.max_texture_side));
        }
        let viewport = CanvasViewport::from_target(width, height, self.viewport.dpi_scale);
        if viewport != self.viewport { me_script::ScriptCanvasLayoutSource::invalidate(&mut app.world); }
        if viewport.is_valid() != self.viewport.is_valid() { self.invalidate_view(&mut app.world); }
        self.viewport = viewport;
        crate::sync_camera_follow_viewport(app, self.viewport.target_size, self.max_texture_side);
        if self.viewport.is_valid() {
            app.world.resource_mut::<ExtractedScene>().aspect = width as f32 / height as f32;
        }
        Ok(())
    }

    #[cfg(feature = "canvas-layout-replay")]
    pub(crate) fn prepare_replay_view(&mut self, app: &mut App, [width, height]: [u32; 2]) -> Result<(), String> {
        self.set_size(app, width, height)?;
        self.prepare_script_layout(app);
        Ok(())
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn apply_frame(&mut self, app: &mut App, events: Vec<CanvasEvent>, dt: f32, pads: &[(GamepadId, GamepadState)], clipboard: Option<String>) -> Result<Option<String>, String> {
        self.apply_frame_with_a11y(app, events, dt, pads, clipboard, |_, _| {})
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn apply_frame_with_a11y(&mut self, app: &mut App, events: Vec<CanvasEvent>, dt: f32, pads: &[(GamepadId, GamepadState)], clipboard: Option<String>,
        dispatch: impl FnOnce(&mut CanvasRuntime, &mut World)) -> Result<Option<String>, String>
    {
        self.apply_native_frame(app, events.into_iter().map(|event| (event, None)).collect(), dt, pads, clipboard, dispatch)
    }

    pub(crate) fn apply_native_frame(&mut self, app: &mut App, events: Vec<(CanvasEvent, Option<String>)>, dt: f32, pads: &[(GamepadId, GamepadState)], clipboard: Option<String>,
        dispatch: impl FnOnce(&mut CanvasRuntime, &mut World)) -> Result<Option<String>, String>
    {
        self.route_frame(app, events, dt, pads, clipboard, (dispatch, |_, _| {}))
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn apply_observed_frame(&mut self, app: &mut App, events: Vec<CanvasEvent>, observe: impl FnMut(&World, RoutedCanvasInput<'_>)) -> Result<(), String> {
        let samples = events.into_iter().map(|event| (event, None)).collect();
        self.route_frame(app, samples, 0.0, &[], None, (|_, _| {}, observe)).map(|_| ())
    }

    fn route_frame(&mut self, app: &mut App, events: Vec<(CanvasEvent, Option<String>)>, mut dt: f32, pads: &[(GamepadId, GamepadState)], clipboard: Option<String>,
        (dispatch, mut observe): (impl FnOnce(&mut CanvasRuntime, &mut World), impl FnMut(&World, RoutedCanvasInput<'_>))) -> Result<Option<String>, String>
    {
        self.sample_time = self.sample_time.wrapping_add(1);
        let tooltip_dt = dt;
        let frame_anim_dt = dt;
        app.world.resource_mut::<CanvasRuntime>().begin_nav_frame();
        let elapsed = events.iter().filter_map(|(event, _)| match event { CanvasEvent::StepMs(ms) => Some(u64::from(*ms)), _ => None }).sum();
        let frame_dt = if dt == 0.0 && !self.action_frame_open.get() { app.world.resource::<me_app::Time>().fixed_dt } else { dt };
        self.action_time = self.action_time.saturating_add(Duration::try_from_secs_f32(frame_dt).unwrap_or_default()).saturating_add(Duration::from_millis(elapsed));
        self.actions.set_enabled(&mut app.world, action_input::evaluator, true, |_| {});
        if !self.action_frame_open.replace(true) {
            self.action_frame = self.action_frame.wrapping_add(1);
            self.actions.begin_frame(&mut app.world, action_input::evaluator, self.action_frame, self.action_time);
        }
        let action_session = app.world.contains_resource::<me_script::ScriptActionState>();
        let ordered_nav = action_session || events.iter().any(|(event, _)| matches!(event, CanvasEvent::Touch(touch) if touch.view_id.is_some()));
        let mut refresh = false;
        let mut routed_keys = std::mem::take(&mut self.routed_keys);
        routed_keys.clear();
        let mut consumed_keys = std::mem::take(&mut self.consumed_keys);
        consumed_keys.clear();
        for (event, mut text) in events {
            match event {
                CanvasEvent::Resize(width, height) => {
                    self.set_size(app, width, height)?;
                    self.refresh(app);
                }
                CanvasEvent::Dpi(dpi) => {
                    if self.viewport.dpi_scale != dpi { me_script::ScriptCanvasLayoutSource::invalidate(&mut app.world); }
                    self.viewport.dpi_scale = dpi;
                    self.sync_layout(app);
                }
                event @ (CanvasEvent::Pointer(..) | CanvasEvent::Touch(_) | CanvasEvent::MouseButton(..) | CanvasEvent::Wheel { .. } | CanvasEvent::Key { .. }
                    | CanvasEvent::Modifiers(_) | CanvasEvent::Text(_) | CanvasEvent::Ime(_) | CanvasEvent::GamepadButton(..) | CanvasEvent::GamepadStick(_)) => {
                    if !self.focused { continue; }
                    let mut actions = std::mem::take(&mut self.actions);
                    let mut clicked = false;
                    let result = actions.route_event(&mut app.world, action_input::evaluator, event, false, |world, event| {
                        let (feedback, change, click) = self.route_canvas_event(world, event, action_session, ordered_nav, &mut observe, &mut routed_keys, &mut consumed_keys);
                        if let Some(text) = text.take() { self.input.text(&text); }
                        refresh |= change;
                        clicked |= click;
                        Ok::<_, String>(feedback)
                    });
                    self.actions = actions;
                    result?;
                    if clicked { self.refresh(app); }
                }
                CanvasEvent::StepMs(ms) => {
                    app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
                        canvas.advance_tooltip(world, ms as f32);
                        refresh |= canvas.advance_ui_animations(world, ms as f32 * 0.001);
                    });
                    dt += ms as f32 * 0.001;
                }
                CanvasEvent::FocusLost => self.focus_lost(app),
                CanvasEvent::FocusGained => self.focus_gained(app),
            }
        }
        if frame_anim_dt > 0.0 {
            app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
                refresh |= canvas.advance_ui_animations(world, frame_anim_dt);
            });
        }
        if !self.focused || !self.actions.is_active() {
            if refresh { self.refresh(app); }
            // The host must still reject semantic requests without routing physical input.
            app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
                dispatch(&mut canvas, world);
                canvas.end_nav_frame();
            });
            self.routed_keys = routed_keys;
            self.consumed_keys = consumed_keys;
            return Ok(None);
        }
        let input = self.input.nav_input(dt, pads, clipboard);
        let (output, _previous, feedback) = app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
            let previous = canvas.focused_input().or_else(|| canvas.focused_entity());
            let mut output = if routed_keys.is_empty() {
                canvas.route_nav_samples_with_tooltip_dt(world, &input, tooltip_dt, |runtime, world, _| dispatch(runtime, world))
            } else {
                let mut nav = input.clone();
                nav.keys_just_pressed.retain(|key| !routed_keys.contains(key));
                nav.keys_just_released.retain(|key| !routed_keys.contains(key));
                canvas.route_nav_samples_with_tooltip_dt(world, &nav, tooltip_dt, |runtime, world, _| dispatch(runtime, world))
            };
            canvas.end_nav_frame();
            let consumption = std::mem::take(&mut output.consumption);
            let feedback = CanvasActionFeedback::from_canvas(&canvas, false, consumption);
            (output, previous, feedback)
        });
        self.actions.sync_canvas(&mut app.world, action_input::evaluator, &feedback);
        let mut consumption = feedback.nav;
        consumption.keys.extend(consumed_keys.drain());
        self.routed_keys = routed_keys;
        self.consumed_keys = consumed_keys;
        let published = self.input.publish(input, &consumption);
        #[cfg(any(test, feature = "qa-harness"))]
        {
            self.replay_input = (published.keyboard_pointer.scroll_delta.to_array(),
                published.gamepads.iter().any(|(_, pad)| pad.pressed.contains(GamepadButton::East) || pad.just_pressed.contains(GamepadButton::East)),
                published.keyboard_pointer.is_key_down(KeyCode::Escape) || published.keyboard_pointer.is_key_just_pressed(KeyCode::Escape));
        }
        *app.world.resource_mut::<GameInputState>() = published;
        report_standard_logs(&mut app.world);
        #[cfg(any(test, feature = "qa-harness"))]
        {
            for click in output.clicks { self.trace.click(&app.world, click); }
            for diagnostic in output.diagnostics { self.trace.diagnostic(&app.world, diagnostic); }
            if self.trace_input_callbacks && output.layout_changed {
                if let Some(entity) = _previous { self.trace.input_callbacks(&app.world, entity); }
                if let Some(entity) = output.focused_entity.filter(|&entity| Some(entity) != _previous) {
                    self.trace.input_callbacks(&app.world, entity);
                }
            }
        }
        if let Some(source) = output.canvas_cancel { println!("Canvas navigation cancel: source={source:?}"); }
        if refresh || output.layout_changed { self.refresh(app); }
        self.report_focus(app);
        Ok(output.clipboard)
    }

    fn route_canvas_event(&mut self, world: &mut World, event: CanvasEvent, action_session: bool, ordered_nav: bool,
        observe: &mut impl FnMut(&World, RoutedCanvasInput<'_>), routed_keys: &mut HashSet<KeyCode>, consumed_keys: &mut HashSet<KeyCode>) -> (CanvasActionFeedback, bool, bool)
    {
        let time = self.sample_time;
        let mut refresh = false;
        let mut clicked = false;
        let mut pointer_consumed = false;
        let mut nav = me_ui_bridge::CanvasNavConsumption::default();
        match event {
            CanvasEvent::Pointer(action, position) => {
                let sample = CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time };
                let result = self.route_pointer_sample(world, sample, observe);
                pointer_consumed = result.consumed;
                self.input.pointer(position, result.consumed);
                match action {
                    PointerAction::Press(button) => self.input.mouse_button(button, true, result.consumed),
                    PointerAction::Release(button) => self.input.mouse_button(button, false, result.consumed),
                    _ => {}
                }
                clicked = result.click.is_some();
                refresh = result.layout_changed;
            }
            CanvasEvent::Touch(contact) if contact.view_id == Some(self.view_id) && self.viewport.is_valid() => {
                let result = self.route_pointer_sample(world, me_ui_bridge::CanvasPointerSample { time, ..contact.sample }, observe);
                me_ui_bridge::publish_game_touch(world, contact, result.consumed);
                clicked = result.click.is_some();
                refresh = result.layout_changed;
            }
            CanvasEvent::Touch(mut contact) if contact.view_id.is_none() => {
                contact.sample.time = time;
                me_ui_bridge::publish_game_touch(world, contact, false);
            }
            CanvasEvent::Touch(_) => {}
            CanvasEvent::MouseButton(button, pressed) => self.input.mouse_button(button, pressed, false),
            CanvasEvent::Wheel { position, delta, shift } => {
                let sample = CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position, delta, shift, time };
                let result = world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_wheel(world, sample));
                observe(world, RoutedCanvasInput::Wheel(sample, result));
                #[cfg(any(test, feature = "qa-harness"))]
                me_ui_bridge::canvas_text_overflow_report::TextOverflowEventTrace::record_wheel(world, sample, result);
                if !result.consumed {
                    let axes = match delta { CanvasWheelDelta::Lines(axes) | CanvasWheelDelta::PhysicalPixels(axes) => axes };
                    self.input.wheel(Vec2::from_array(axes));
                }
                self.report_canvas_cancels(world);
                refresh |= result.layout_changed;
            }
            CanvasEvent::Key { key, phase, modifiers } => {
                let canvas = world.resource::<CanvasRuntime>();
                let editing = canvas.focused_input().is_some() || canvas.input_is_composing();
                let route_nav_edge = if editing { ordered_nav && key == KeyCode::Escape } else { key == KeyCode::Escape || ordered_nav && is_nav_key(key) };
                let text_selected = canvas.focused_entity().is_some_and(|entity| world.get::<me_scene::UiInputField>(entity).is_some());
                let was_down = self.input.key_down(key);
                let exit_after_commit = action_session && editing && key == KeyCode::Escape && phase == KeyPhase::Down && !was_down && self.input.has_ime_commit();
                if exit_after_commit {
                    // Match Editor: flush the earlier commit, then leave text focus without rolling it back.
                    let mut input = self.input.nav_input(0.0, &[], None);
                    input.keys_just_pressed.retain(|key| !routed_keys.contains(key));
                    input.keys_just_released.retain(|key| !routed_keys.contains(key));
                    routed_keys.extend(input.keys_just_pressed.iter().chain(&input.keys_just_released).copied());
                    let output = self.route_keyboard_nav(world, &input);
                    self.input.clear_text_samples();
                    world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.set_input_focus(world, None));
                    refresh |= output.layout_changed;
                    consumed_keys.extend(output.consumption.keys);
                }
                self.input.key(key, phase, modifiers);
                if exit_after_commit {
                    routed_keys.insert(key);
                    consumed_keys.insert(key);
                    nav.keys.insert(key);
                } else if action_session && !editing && text_selected && matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) {
                    // Keep the text activation and the native character in the same Canvas batch.
                    nav.keys.insert(key);
                } else if route_nav_edge && phase != KeyPhase::Repeat {
                    routed_keys.insert(key);
                    let mut input = me_ui_bridge::CanvasNavInput { modifiers, keys_down: self.input.keys_down(), ..Default::default() };
                    if editing {
                        let pending = self.input.nav_input(0.0, &[], None);
                        input.ime_preedit = pending.ime_preedit;
                        self.input.clear_text_samples();
                    }
                    if phase == KeyPhase::Down && !was_down { input.keys_just_pressed.push(key); }
                    if phase == KeyPhase::Up && was_down { input.keys_just_released.push(key); }
                    let output = self.route_keyboard_nav(world, &input);
                    refresh |= output.layout_changed;
                    nav = output.consumption;
                    consumed_keys.extend(nav.keys.iter().copied());
                }
            }
            CanvasEvent::Modifiers(modifiers) => self.input.modifiers(modifiers),
            CanvasEvent::Text(text) => self.input.text(&text),
            CanvasEvent::Ime(event) => self.input.ime(event),
            CanvasEvent::GamepadButton(button, pressed) => self.input.gamepad_button(button, pressed),
            CanvasEvent::GamepadStick(axes) => self.input.gamepad_stick(axes),
            CanvasEvent::FocusLost | CanvasEvent::FocusGained | CanvasEvent::StepMs(_) | CanvasEvent::Dpi(_) | CanvasEvent::Resize(_, _) => unreachable!("host event routed before Canvas dispatch"),
        }
        (CanvasActionFeedback::from_canvas(world.resource::<CanvasRuntime>(), pointer_consumed, nav), refresh, clicked)
    }

    fn route_pointer_sample(&mut self, world: &mut World, sample: CanvasPointerSample, observe: &mut impl FnMut(&World, RoutedCanvasInput<'_>)) -> CanvasPointerEvent {
        let overrides = |world: &World| world.get_resource::<me_script::ScriptActionState>().map(|state| state.evaluator().bindings().overrides());
        let before = matches!(sample.action, PointerAction::Release(me_platform::MouseButton::Left)).then(|| overrides(world)).flatten();
        let result = world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_pointer(world, sample));
        if result.click.is_some() && world.get_resource::<me_script::ScriptActionState>().is_some_and(|state| state.evaluator().rebind_owns_input() || before != overrides(world)) {
            // Match Editor: binding controls hand the next physical edge back to the action router.
            world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.focus_lost(world));
        }
        observe(world, RoutedCanvasInput::Pointer(&result));
        #[cfg(any(test, feature = "qa-harness"))]
        me_ui_bridge::canvas_text_overflow_report::TextOverflowEventTrace::record(world, &result, false);
        me_ui_bridge::canvas_a11y::replay::scrollbar::ScrollbarReplayTrace::record(world, &result, false);
        self.report_canvas_cancels(world);
        self.report_cancel(world, &result);
        #[cfg(any(test, feature = "qa-harness"))]
        if let (Some(trace), Some(click)) = (&mut self.inline_link_trace, &result.link_click) {
            trace.get_mut().push(CanvasTrace::link_click_line(world, click));
        }
        report_standard_logs(world);
        #[cfg(any(test, feature = "qa-harness"))]
        if let Some(click) = result.click { self.trace.click(world, click); }
        result
    }

    fn route_keyboard_nav(&mut self, world: &mut World, input: &me_ui_bridge::CanvasNavInput) -> me_ui_bridge::CanvasNavOutput {
        let output = world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.route_nav_samples(world, input, |_, _, _| {}));
        #[cfg(any(test, feature = "qa-harness"))]
        {
            for &click in &output.clicks { self.trace.click(world, click); }
            for diagnostic in &output.diagnostics { self.trace.diagnostic(world, diagnostic.clone()); }
        }
        if let Some(source) = output.canvas_cancel { println!("Canvas navigation cancel: source={source:?}"); }
        output
    }

    pub fn focus_lost(&mut self, app: &mut App) {
        if !std::mem::replace(&mut self.focused, false) { return; }
        let _ = self.actions.route_event(&mut app.world, action_input::evaluator, CanvasEvent::FocusLost, false,
            |_, _| Ok::<_, std::convert::Infallible>(CanvasActionFeedback::default()));
        self.input = CanvasInput::default();
        if let Some(mut input) = app.world.get_resource_mut::<me_script::ScriptGameInput>() { *input = Default::default(); }
        *app.world.resource_mut::<GameInputState>() = GameInputState::default();
        me_ui_bridge::cancel_game_touches(&mut app.world, self.sample_time);
        app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.set_canvas_event_trigger_input_active(world, false));
        #[cfg(any(test, feature = "qa-harness"))]
        { self.replay_input = Default::default(); }
        report_standard_logs(&mut app.world);
        self.report_canvas_cancels(&mut app.world);
        self.report_focus(app);
    }

    pub(crate) fn focus_gained(&mut self, app: &mut App) {
        if std::mem::replace(&mut self.focused, true) { return; }
        app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.set_canvas_event_trigger_input_active(world, true));
        let _ = self.actions.route_event(&mut app.world, action_input::evaluator, CanvasEvent::FocusGained, false,
            |_, _| Ok::<_, std::convert::Infallible>(CanvasActionFeedback::default()));
    }

    pub fn tick(&self, app: &mut App, delta_seconds: f32, prepare_canvas: impl FnOnce(&mut App)) {
        self.prepare_script_layout_if_needed(app);
        if self.viewport.is_valid() { app.tick(delta_seconds); }
        prepare_canvas(app);
        self.finish_frame(app);
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn tick_fixed(&self, app: &mut App) -> bool {
        self.tick_fixed_preparing_canvas(app, |_| {})
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn tick_fixed_preparing_canvas(&self, app: &mut App, prepare_canvas: impl FnOnce(&mut App)) -> bool {
        self.prepare_script_layout_if_needed(app);
        let stepped = self.viewport.is_valid();
        if stepped { app.tick_fixed_once(); }
        prepare_canvas(app);
        self.finish_frame(app);
        stepped
    }

    fn finish_frame(&self, app: &mut App) {
        self.action_frame_open.set(false);
        let mut game = app.world.resource_mut::<GameInputState>();
        game.keyboard_pointer.begin_frame();
        for (_, pad) in &mut game.gamepads { pad.begin_frame(); }
        me_ui_bridge::begin_game_touches(&mut app.world);
        self.sync_layout(app);
        #[cfg(any(test, feature = "qa-harness"))]
        self.trace.focus(&app.world);
    }

    pub fn refresh(&self, app: &mut App) {
        if self.viewport.is_valid() { app.tick_edit_only(); }
        self.sync_layout(app);
    }

    pub fn report_focus(&mut self, app: &App) {
        #[cfg(any(test, feature = "qa-harness"))]
        self.trace.focus(&app.world);
        #[cfg(not(any(test, feature = "qa-harness")))]
        let _ = app;
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub fn report_step(&mut self, app: &mut App, index: usize) {
        report_standard_logs(&mut app.world);
        self.report_focus(app);
        self.trace.step(&app.world, self.target_size(), index);
        self.report_standard_state(app, index);
    }

    #[cfg(any(test, feature = "qa-harness"))]
    fn report_standard_state(&mut self, app: &App, index: usize) {
        let world = &app.world;
        let runtime = world.resource::<CanvasRuntime>();
        let mut sliders = Vec::new();
        let mut toggles = Vec::new();
        let mut dropdowns = Vec::new();
        let mut captions = Vec::new();
        let mut popup = None;
        for node in &runtime.frame().nodes {
            let entity = node.entity;
            if let Some(slider) = world.get::<UiSlider>(entity) { sliders.push(slider.value); }
            if let Some(toggle) = world.get::<UiToggle>(entity) { toggles.push(toggle.is_on); }
            if let Some(dropdown) = world.get::<UiDropdown>(entity) {
                if let Some(state) = runtime.open_dropdown().filter(|state| state.host.entity == entity) {
                    popup = Some((dropdowns.len(), format!("{:?}", state.layout.placement), state.layout.visible_items(state.scroll_offset).len(), state.highlighted_index, state.scroll_offset));
                }
                dropdowns.push(dropdown.value);
                captions.push(dropdown.options.get(dropdown.effective_value() as usize).map_or(dropdown.placeholder_text.as_str(), |option| &option.text));
            }
        }
        self.replay_standard |= !sliders.is_empty() || !toggles.is_empty() || !dropdowns.is_empty();
        if !self.replay_standard { return; }
        println!("Canvas standard state: {}", serde_json::json!({"frame": index, "sliders": sliders, "toggles": toggles,
            "dropdowns": dropdowns, "captions": captions, "popup": popup}));
        let (wheel, east, escape) = self.replay_input;
        println!("Canvas standard input: {}", serde_json::json!({"frame": index, "wheel": wheel, "east": east, "escape": escape}));
    }

    fn prepare_script_layout_if_needed(&self, app: &mut App) {
        if self.viewport.is_valid() && !app.world.contains_resource::<me_script::ScriptCanvasLayoutSource>() { self.prepare_script_layout(app); }
    }

    fn prepare_script_layout(&self, app: &mut App) {
        let (view, plan) = self.screen_view(app);
        let screen = plan.as_ref().map(|screen| screen.canvas_plan());
        app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| canvas.prepare_script_view(world, view, screen));
    }

    fn screen_view(&self, app: &mut App) -> (CanvasView, Option<Arc<CanvasScreenPresentation>>) {
        let view = CanvasView::from_extracted(self.view_id, self.viewport, app.world.resource::<ExtractedScene>(), self.max_texture_side);
        let target = CameraStackTarget2D { size: self.target_size(), max_texture_side: self.max_texture_side, has_depth: false };
        let plan = app.world.resource_scope(|world, scene: Mut<ExtractedScene>| CanvasScreenPresentation::build(world, &scene, target));
        (view, plan)
    }

    pub(crate) fn sync_layout(&self, app: &mut App) {
        let (view, plan) = self.screen_view(app);
        if self.viewport.is_valid() { CanvasScreenPresentation::report_diagnostics(&mut app.world, plan.as_deref()); }
        let script_plan = plan.as_ref().map(|screen| screen.canvas_plan());
        app.world.insert_resource(PlayerScreenPlan(plan));
        app.world.resource_scope(|world, mut canvas: Mut<CanvasRuntime>| {
            canvas.prepare_script_view(world, view, script_plan);
            layout_canvas(world, &mut canvas, view);
            canvas.take_content_fit_diagnostics();
            canvas.take_diagnostics();
        });
        self.report_cancels(app);
        report_standard_logs(&mut app.world);
    }

    pub(crate) fn report_cancels(&self, app: &mut App) { self.report_canvas_cancels(&mut app.world); }

    fn report_canvas_cancels(&self, world: &mut World) {
        for event in world.resource_mut::<CanvasRuntime>().take_pointer_cancels() {
            #[cfg(any(test, feature = "qa-harness"))]
            me_ui_bridge::canvas_text_overflow_report::TextOverflowEventTrace::record(world, &event, true);
            me_ui_bridge::canvas_a11y::replay::scrollbar::ScrollbarReplayTrace::record(world, &event, true);
            self.report_cancel(world, &event);
        }
    }

    fn report_cancel(&self, world: &mut World, event: &CanvasPointerEvent) {
        #[cfg(any(test, feature = "qa-harness"))]
        me_ui_bridge::canvas_virtual_list_replay::record_cancel(world, event);
        #[cfg(any(test, feature = "qa-harness"))]
        if let Some(cancel) = &event.link_cancel {
            let line = CanvasTrace::link_cancel_line(world, cancel);
            if let Some(trace) = &self.inline_link_trace { trace.borrow_mut().push(line.clone()); }
            println!("{line}");
            return;
        }
        #[cfg(not(any(test, feature = "qa-harness")))]
        let _ = world;
        match event.cancel_reason {
            Some(CanvasCancelReason::ViewUnavailable) if self.target_size().contains(&0) => println!("Canvas cancel: reason=ZeroViewport"),
            Some(reason) => println!("Canvas cancel: reason={reason:?}"),
            None => {}
        }
    }
}

fn is_nav_key(key: KeyCode) -> bool {
    matches!(key, KeyCode::Tab | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space | KeyCode::Escape |
        KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End)
}

fn report_standard_logs(world: &mut World) {
    for message in world.resource_mut::<CanvasRuntime>().take_standard_control_logs() { println!("{message}"); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::{ParentEntity, SiblingIndex};
    use me_scene::{ButtonClickBinding, CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, LayoutGroupKind,
        LinearLayout, RectMask2D, RectTransform, RuntimeCanvasEntityBinding, ScrollRect, UiButton, UiCanvas, UiImage, UiLayoutGroup};
    use std::path::Path;

    fn top_left(size_delta: [f32; 2], anchored_position: [f32; 2]) -> RectTransform {
        RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta, anchored_position, ..Default::default() }
    }

    #[test]
    fn input_actions_resume_after_ime_commit_and_escape() {
        use me_scene::{format::SceneName, UiInputField};
        use me_ui_bridge::canvas_replay::{ActionObservation, load_action_acceptance};

        let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let fixture = project.join("assets/input-action-bindings");
        let scene = Path::new("assets/input-action-bindings/scenes/ActionArena.mscene.ron");
        for (width, height) in [(1280, 720), (1024, 768)] {
            let mut app = crate::build_app(&project, Some(scene), None).unwrap();
            action_input::begin(&mut app.world, &fixture).unwrap();
            let mut canvas = PlayerCanvas::new(&mut app, width, height, 1.0, 4096).unwrap();
            canvas.refresh(&mut app);
            let chat = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world)
                .find_map(|(entity, name)| (name.0 == "ChatInput").then_some(entity)).unwrap();
            let frames = load_action_acceptance(&fixture.join("repros/action-truth.ron")).unwrap();
            for frame in frames.into_iter().skip(8).take(5) {
                canvas.apply_frame(&mut app, frame.input, 0.0, &[], None).unwrap();
                let runtime = app.world.resource::<CanvasRuntime>();
                for check in frame.checks {
                    let actions = app.world.resource::<me_script::ScriptActionState>();
                    check.assert_matches(&ActionObservation::read(actions.evaluator(), check.binding_slots())).unwrap();
                    match check.id.as_str() {
                        "F10" => assert_eq!(runtime.focused_input(), Some(chat)),
                        "F11" | "F12" | "F13" => {
                            assert_eq!(runtime.focused_entity(), None, "{} {width}x{height}", check.id);
                            assert_eq!(runtime.focused_input(), None);
                            assert!(!runtime.input_is_composing());
                            assert_eq!(app.world.get::<UiInputField>(chat).unwrap().text, " 你好");
                        }
                        _ => {}
                    }
                    println!("Player {width}x{height} {} PASS", check.id);
                }
                assert!(canvas.tick_fixed(&mut app));
            }
            // The D release in F12 must also allow a later physical D down.
            let press_d = CanvasEvent::Key { key: KeyCode::D, phase: KeyPhase::Down, modifiers: me_platform::Modifiers::default() };
            canvas.apply_frame(&mut app, vec![CanvasEvent::FocusGained, press_d], 0.0, &[], None).unwrap();
            let actions = app.world.resource::<me_script::ScriptActionState>();
            let observation = ActionObservation::read(actions.evaluator(), []);
            assert_eq!(observation.action_events, [("Gameplay/MoveRight".to_owned(), "Started".to_owned())]);
        }
    }

    #[test]
    fn focus_lost_discards_queued_and_late_text_and_keys_but_applies_geometry() {
        use me_scene::UiInputField;
        use me_ui_bridge::canvas_replay::parse_event_script;

        let mut app = crate::build_app(Path::new("."), None, None).unwrap();
        let root = app.world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let field = app.world.spawn((ParentEntity(root), top_left([100.0, 40.0], [0.0; 2]), UiInputField { text: "kept".into(), ..Default::default() })).id();
        let mut canvas = PlayerCanvas::new(&mut app, 300, 180, 1.0, 4096).unwrap();
        canvas.refresh(&mut app);
        let replay = |canvas: &mut PlayerCanvas, app: &mut App, script| {
            for events in parse_event_script(script, Path::new("focus-loss.ron")).unwrap() {
                canvas.apply_frame(app, events, 0.0, &[], None).unwrap();
            }
        };
        replay(&mut canvas, &mut app, r#"[Frame([Press(30,20), Release(30,20)]), ImePreedit("old",None)]"#);
        assert!(app.world.resource::<CanvasRuntime>().input_is_composing());
        let source = r#"[Frame([ImeCommit("before"), Text("queued"), KeyDown(A), FocusLost, ImeCommit("after"), Text("late"), KeyDown(Enter), Resize(320,200)])]"#;
        let mut events = parse_event_script(source, Path::new("focus-loss.ron")).unwrap().pop().unwrap();
        events.push(CanvasEvent::Dpi(1.5));
        canvas.apply_frame(&mut app, events, 0.0, &[], None).unwrap();
        replay(&mut canvas, &mut app, r#"[Frame([Press(30,20), Release(30,20), Text("later"), KeyDown(Enter)])]"#);

        let runtime = app.world.resource::<CanvasRuntime>();
        assert_eq!(runtime.focused_input(), None);
        assert!(!runtime.input_is_composing());
        assert_eq!(runtime.input_history(&app.world, field).value_changed, 0);
        assert_eq!(app.world.get::<UiInputField>(field).unwrap().text, "kept");
        assert_eq!(canvas.target_size(), [320, 200]);
        assert_eq!(runtime.frame().view().unwrap().viewport.dpi_scale, 1.5);
        let game = &app.world.resource::<GameInputState>().keyboard_pointer;
        assert_eq!(game.keys_down().count(), 0);
        assert_eq!(game.keys_just_pressed().count(), 0);
        assert!(game.typed_chars.is_empty() && game.ime.committed.is_empty());

        replay(&mut canvas, &mut app, r#"[Frame([FocusGained, Release(30,20), Press(30,20), Release(30,20)])]"#);
        assert_eq!(app.world.resource::<CanvasRuntime>().focused_input(), Some(field));
    }

    struct ScreenReaderProbe {
        app: App,
        canvas: PlayerCanvas,
        reader: me_ui_bridge::CanvasA11y,
        replay: me_ui_bridge::canvas_replay::CanvasA11yReplay,
    }

    impl ScreenReaderProbe {
        fn new() -> Self {
            use me_platform::action_eval::ActionEvaluator;
            use me_platform::action_model::{ActionBindings, InputActionAsset};
            use me_ui_bridge::canvas_a11y::replay::CanvasA11yCallbackTrace;

            let mut app = crate::build_app(Path::new("."), None, None).unwrap();
            let root = app.world.spawn(UiCanvas::default()).id();
            let button = app.world.spawn((ParentEntity(root), top_left([100.0, 40.0], [0.0; 2]), UiImage::default(), UiButton::default())).id();
            // Enter and the semantic click must address the same focused control.
            app.world.get_mut::<UiCanvas>(root).unwrap().first_selected = RuntimeCanvasEntityBinding::bind(button);
            let evaluator = ActionEvaluator::new(ActionBindings::new(InputActionAsset::builtin_default()).unwrap());
            app.world.insert_resource(me_script::ScriptActionState::new(evaluator, None));
            app.world.init_resource::<CanvasA11yCallbackTrace>();
            app.world.resource_scope(|world, mut runtime: Mut<CanvasRuntime>| runtime.begin_play(world));
            let canvas = PlayerCanvas::new(&mut app, 300, 180, 1.0, 4096).unwrap();
            canvas.refresh(&mut app);
            assert_eq!(app.world.resource::<CanvasRuntime>().focused_entity(), Some(button));
            Self { app, canvas, reader: Default::default(), replay: Default::default() }
        }

        fn frame(&mut self, script: &str, open: bool) -> me_ui_bridge::canvas_a11y::replay::CanvasA11yReplayReport {
            use me_ui_bridge::canvas_replay::{CanvasA11yReplayFrame, parse_a11y_event_script};
            let mut frames = parse_a11y_event_script(script, Path::new("screen-reader.ron")).unwrap();
            assert_eq!(frames.len(), 1);
            let CanvasA11yReplayFrame { input, accessibility } = frames.pop().unwrap();
            let focused = self.canvas.focused;
            let (reader, replay) = (&mut self.reader, &mut self.replay);
            self.canvas.apply_frame_with_a11y(&mut self.app, input, 0.0, &[], None, |runtime, world| {
                let state = screen_reader_state(runtime, open, focused);
                replay.apply(reader, runtime, world, state, accessibility);
            }).unwrap();
            let runtime = self.app.world.resource::<CanvasRuntime>();
            let snapshot = reader.sync(runtime, &self.app.world, screen_reader_state(runtime, open, focused));
            replay.finish_frame(snapshot, runtime)
        }

        fn click_callbacks(&mut self) -> serde_json::Value {
            use me_ui_bridge::canvas_a11y::replay::CanvasA11yCallbackTrace;
            serde_json::to_value(self.app.world.resource_mut::<CanvasA11yCallbackTrace>().take()).unwrap()
        }
    }

    #[test]
    fn screen_reader_click_defers_to_ordered_keyboard_confirmation_in_the_same_frame() {
        use me_ui_bridge::canvas_a11y::CanvasA11yDispatch::{Applied, NoChange};
        use me_ui_bridge::canvas_a11y::replay::CanvasA11yReplayOutcome::Dispatched;

        let mut probe = ScreenReaderProbe::new();
        let first = probe.frame("[Frame([A11y(Queue(1, Index(0), Click)), A11y(Dispatch)])]", true);
        assert_eq!((first.events.clicks, first.receipts[1].outcome), (1, Dispatched(Applied)));
        assert_eq!(probe.click_callbacks().as_array().unwrap().len(), 1);

        let same_frame = probe.frame("[Frame([A11y(Queue(2, Index(0), Click)), Key(Enter), A11y(Dispatch)])]", true);
        assert_eq!((same_frame.events.clicks, same_frame.receipts[1].outcome), (2, Dispatched(NoChange)));
        let callbacks = probe.click_callbacks();
        assert_eq!(callbacks.as_array().unwrap().len(), 1);
        assert_eq!(callbacks[0]["kind"], "click");
        assert_eq!(callbacks[0]["count"], 2);

        let next = probe.frame("[Frame([A11y(Queue(3, Index(0), Click)), A11y(Dispatch)])]", true);
        assert_eq!((next.events.clicks, next.receipts[1].outcome), (3, Dispatched(Applied)));
    }

    #[test]
    fn screen_reader_rejects_requests_when_player_input_is_inactive() {
        use me_ui_bridge::canvas_a11y::{CanvasA11yDispatch, CanvasA11yPrepareError};
        use me_ui_bridge::canvas_a11y::replay::{CanvasA11yReplayOutcome::*, CanvasA11yReplayReceipt};

        let mut probe = ScreenReaderProbe::new();
        let queued = probe.frame("[A11y(Queue(2, Index(0), Click))]", true);
        assert_eq!(queued.receipts[0].outcome, Queued);
        probe.canvas.focus_lost(&mut probe.app);
        let unfocused = probe.frame("[A11y(Queue(7, Index(0), Click))]", true);
        assert_eq!(unfocused.receipts, [CanvasA11yReplayReceipt {
            request_id: 7, outcome: Rejected(CanvasA11yPrepareError::Blocked),
        }]);
        assert!(unfocused.focus.is_none() && !unfocused.nodes.is_empty());
        assert!(unfocused.nodes.iter().all(|node| node.actions.is_empty()));
        assert_eq!(unfocused.events.clicks, 0);

        probe.canvas.focus_gained(&mut probe.app);
        let recovered = probe.frame("[A11y(Dispatch)]", true);
        assert_eq!(recovered.receipts[0].outcome, Dispatched(CanvasA11yDispatch::Stale));
        let queued = probe.frame("[A11y(Queue(8, Index(0), Click))]", true);
        assert_eq!(queued.receipts[0].outcome, Queued);
        probe.canvas.focus_lost(&mut probe.app);
        probe.canvas.invalidate_view(&mut probe.app.world);
        probe.canvas.refresh(&mut probe.app);
        let destroyed = probe.frame("[A11y(Dispatch)]", false);
        assert_eq!(destroyed.receipts, [CanvasA11yReplayReceipt {
            request_id: 8, outcome: Dispatched(CanvasA11yDispatch::Blocked),
        }]);
        assert!(destroyed.nodes.is_empty());
        assert_eq!(destroyed.events.clicks, 0);
        assert_eq!(probe.click_callbacks().as_array().unwrap().len(), 0);
    }

    #[test]
    fn content_fit_replay_clamps_before_the_next_pointer_sample() {
        let mut app = crate::build_app(Path::new("."), None, None).unwrap();
        let world = &mut app.world;
        let root = world.spawn((UiCanvas { pixel_perfect: true, ..Default::default() }, CanvasScaler {
            scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default()
        })).id();
        let scroll = world.spawn((ParentEntity(root), top_left([280.0, 160.0], [20.0, -50.0]), RectMask2D::default())).id();
        let authored = top_left([280.0, 300.0], [0.0; 2]);
        let content = world.spawn((ParentEntity(scroll), authored, ContentSizeFitter { vertical_fit: ContentFitMode::PreferredSize, ..Default::default() },
            UiLayoutGroup { kind: LayoutGroupKind::Vertical(LinearLayout { spacing: 10.0, ..Default::default() }), ..Default::default() })).id();
        world.entity_mut(scroll).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), ..Default::default() });
        let items: Vec<_> = [130.0, 60.0, 60.0].into_iter().enumerate().map(|(index, height)| world.spawn((
            ParentEntity(content), SiblingIndex(index as u32), top_left([280.0, height], [0.0; 2]), UiButton::default(), UiImage::default(),
        )).id()).collect();
        world.spawn((ParentEntity(root), top_left([80.0, 30.0], [0.0; 2]), UiImage::default(), UiButton {
            on_click: ButtonClickBinding::ScriptCallback { fn_name: "shorten".into() }, ..Default::default()
        }));
        let bits = items[2].to_bits();
        world.non_send_mut::<me_script::ScriptHost>().load_module(&format!("globalThis.shorten = () => ME.setActive({{lo: {}, hi: {}}}, false);",
            bits as u32, bits >> 32)).unwrap();

        let mut canvas = PlayerCanvas::new(&mut app, 320, 240, 1.0, 4096).unwrap();
        canvas.refresh(&mut app);
        let events = me_ui_bridge::canvas_replay::parse_event_script(
            "[Frame([Wheel(160,160,0,-10),Press(20,10),Release(20,10),Press(160,170),Release(160,170)])]",
            Path::new("content-fit.ron"),
        ).unwrap().pop().unwrap();
        canvas.apply_frame(&mut app, events, 0.0, &[], None).unwrap();

        let runtime = app.world.resource::<CanvasRuntime>();
        let status = runtime.scroll_status(&app.world, scroll).unwrap();
        assert_eq!((status.offset[1], status.overflow[1]), (40.0, 40.0));
        assert_eq!(runtime.click_count(items[1]), 1);
        assert_eq!(runtime.click_count(items[2]), 0);
        assert_eq!(app.world.get::<RectTransform>(content), Some(&authored));
    }

    #[test]
    fn player_canvas_reuses_key_sets_across_idle_frames() {
        let mut app = crate::build_app(Path::new("."), None, None).unwrap();
        let mut canvas = PlayerCanvas::new(&mut app, 320, 180, 1.0, 4096).unwrap();
        canvas.refresh(&mut app);
        // Idle frames must leave reusable key sets empty without allocating.
        for _ in 0..3 {
            assert!(canvas.apply_frame(&mut app, Vec::new(), 1.0 / 60.0, &[], None).unwrap().is_none());
            assert!(canvas.routed_keys.is_empty());
            assert!(canvas.consumed_keys.is_empty());
            assert_eq!(canvas.routed_keys.capacity(), 0);
            assert_eq!(canvas.consumed_keys.capacity(), 0);
            canvas.finish_frame(&mut app);
        }
        // After routing a key edge, capacity is retained and cleared on subsequent idle frames.
        let esc_down = CanvasEvent::Key {
            key: KeyCode::Escape,
            phase: KeyPhase::Down,
            modifiers: me_platform::Modifiers::default(),
        };
        canvas.apply_frame(&mut app, vec![esc_down], 1.0 / 60.0, &[], None).unwrap();
        let routed_cap = canvas.routed_keys.capacity();
        assert!(routed_cap > 0);
        assert!(canvas.apply_frame(&mut app, Vec::new(), 1.0 / 60.0, &[], None).unwrap().is_none());
        assert!(canvas.routed_keys.is_empty());
        assert!(canvas.consumed_keys.is_empty());
        assert_eq!(canvas.routed_keys.capacity(), routed_cap);
    }
}

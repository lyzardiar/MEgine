//! Browser implementations of the shared slot callback operations.

use crate::{CanvasControlValue, LoadedScriptModule, ScriptFault, ScriptFaultKind, ScriptFieldValue, ScriptInputSample, ScriptSchema, ScriptSessionMode, WebJsVm};
use crate::callback::{FieldTarget, Hook, ResolvedField, SlotArgs, SlotCallback};
use crate::runtime_api::PAD_BUTTONS;
use crate::web_value::*;
use js_sys::{Array, Function, Object, Promise, Reflect};
use me_ecs::Entity;
use wasm_bindgen::{JsCast, JsValue};

#[derive(Clone)]
pub(crate) struct Behavior {
    template: JsValue,
    is_class: bool,
    hooks: [Option<Function>; Hook::ALL.len()],
    pub schema: ScriptSchema,
}

impl Behavior {
    pub fn has_hook(&self, hook: Hook) -> bool { self.hooks[hook as usize].is_some() }
}

pub(crate) type Instance = JsValue;

impl WebJsVm {
    pub(crate) fn eval_loaded_entry(&mut self, source: &LoadedScriptModule) -> Result<(), ScriptFault> {
        self.entry = Some(self.modules.resolve(source)?);
        Ok(())
    }

    pub(crate) fn load_behavior(&mut self, source: LoadedScriptModule) -> (Result<Behavior, ScriptFault>, bool) {
        let path = source.module_specifier.clone();
        let result = (|| {
            let namespace = self.modules.resolve(&source)?;
            behavior(&namespace, source, &self.inspect_behavior).map_err(|error| fault(error, &path, ScriptFaultKind::ModuleEval))
        })();
        (result, false)
    }

    pub(crate) fn instantiate(&self, behavior: &Behavior) -> Result<Instance, ScriptFault> {
        self.clone_behavior.call1(&JsValue::UNDEFINED, &behavior.template)
            .map_err(|error| fault(error, &behavior.schema.module_specifier, ScriptFaultKind::ModuleEval))
    }

    pub(crate) fn attach_component(&self, behavior: &Behavior, instance: &Instance, target: Entity, slot_id: u32) -> Result<(), ScriptFault> {
        if !behavior.is_class { return Ok(()); }
        self.attach_component_instance.call4(&JsValue::UNDEFINED, instance, &behavior.template, &entity(target), &slot_id.into())
            .map(|_| ()).map_err(|error| fault(error, &behavior.schema.module_specifier, ScriptFaultKind::RuntimeException))
    }

    pub(crate) fn detach_component(&self, behavior: &Behavior, instance: &Instance, target: Entity, slot_id: u32) -> Result<(), ScriptFault> {
        if !behavior.is_class { return Ok(()); }
        self.detach_component_instance.call3(&JsValue::UNDEFINED, instance, &entity(target), &slot_id.into())
            .map(|_| ()).map_err(|error| fault(error, &behavior.schema.module_specifier, ScriptFaultKind::RuntimeException))
    }

    pub(crate) fn inject_fields(&self, instance: &Instance, path: &str, fields: &[ResolvedField]) -> Result<(), ScriptFault> {
        let run = || {
            for field in fields {
                let value = match field.target {
                    FieldTarget::Component { entity: target, attached: Some(kind) } => {
                        let resolve = get(&self.clone_behavior, "componentField")?.dyn_into::<Function>()?;
                        resolve.call3(&JsValue::UNDEFINED, instance, &entity(target), &kind.as_str().into())?
                    }
                    FieldTarget::Entity(target) => frozen(entity(target)),
                    FieldTarget::Entities(ref targets) => targets.iter().map(|target| target.map_or(JsValue::NULL, |target| frozen(entity(target)))).collect::<Array>().into(),
                    _ => field_value(&field.field.value)?,
                };
                // Own data properties match the native runtime even for behavior accessors.
                let descriptor = object([("value", value), ("writable", true.into()), ("configurable", true.into()), ("enumerable", true.into())])?;
                if !Reflect::define_property(instance.unchecked_ref::<Object>(), &field.field.name.as_str().into(), descriptor.unchecked_ref())? {
                    return Err(type_error("cannot set script field"));
                }
            }
            Ok(())
        };
        run().map_err(|error| fault(error, path, ScriptFaultKind::RuntimeException))
    }

    pub(crate) fn call_behavior(&self, instance: &Instance, behavior: &Behavior, callback: SlotCallback<'_>) -> Result<bool, ScriptFault> {
        let run = || {
            let function = if let SlotArgs::Asset(completion) = callback.args {
                completion.callback.clone()
            } else if let SlotArgs::TimerCallback(handler) = callback.args {
                handler.clone()
            } else if let Some(name) = callback.args.named_function() {
                let exists = if behavior.is_class {
                    self.has_component_method.call2(&JsValue::UNDEFINED, instance, &name.into())?
                } else { self.has_own.call2(&self.bridge, instance, &name.into())? };
                if exists.as_bool() != Some(true) { return Ok(false); }
                let handler = get(instance, name)?;
                if handler.is_null() || handler.is_undefined() { return Ok(false); }
                if matches!(callback.args, SlotArgs::CanvasTrigger { .. }) && !handler.is_function() { return Ok(false); }
                handler.dyn_into().map_err(|_| type_error(&format!("script event handler {name} must be a function")))?
            } else {
                let Some(function) = &behavior.hooks[callback.args.hook().unwrap() as usize] else { return Ok(false); };
                function.clone()
            };
            let time = time_object(callback.time)?;
            let context = self.context.call4(&self.bridge, &callback.token.into(), &entity(callback.entity), &callback.slot_id.into(), &time)?;
            let function = if behavior.is_class { self.scope_component_handler.call2(&JsValue::UNDEFINED, &function, &context)?.dyn_into()? } else { function };
            if let SlotArgs::Animation { param, context: event, .. } = callback.args {
                let param = animation_param(param);
                let player = self.freeze.call1(&self.bridge, &entity(event.player))?;
                let event = object([
                    ("clipName", event.clip_name.into()),
                    ("stateName", event.state_name.map_or(JsValue::NULL, JsValue::from_str)),
                    ("tick", event.tick.into()), ("slot", event.slot.into()), ("playerEntityId", player),
                ])?;
                let event = self.freeze.call1(&self.bridge, &event)?;
                self.call(&function, instance, &Array::of3(&param, &event, &context))?;
                return Ok(true);
            }
            let args = Array::of1(&context);
            let mut entry = None;
            match callback.args {
                SlotArgs::Lifecycle(Hook::Update) => { args.push(&callback.time.dt.into()); }
                SlotArgs::Lifecycle(Hook::FixedUpdate) => { args.push(&callback.time.fixed_dt.into()); }
                SlotArgs::Lifecycle(_) | SlotArgs::TimerCallback(_) => {}
                SlotArgs::Event(event) => {
                    let source = self.freeze.call1(&self.bridge, &entity(event.source.key.0))?;
                    let payload = object([("source", source), ("sourceSlotId", event.source.key.1.into()), ("name", event.name.as_str().into()),
                        ("data", js_sys::JSON::parse(&event.data)?)])?;
                    args.push(&self.freeze.call1(&self.bridge, &payload)?);
                }
                SlotArgs::Timer(id, data) => {
                    let payload = object([("id", id.into()), ("data", js_sys::JSON::parse(data)?)])?;
                    args.push(&self.freeze.call1(&self.bridge, &payload)?);
                }
                SlotArgs::Asset(completion) => {
                    let (code, message, text) = completion.arguments();
                    for value in [code, &message, text] { args.push(&value.into()); }
                }
                SlotArgs::Click(count) => { args.push(&count.into()); }
                SlotArgs::LinkClick { link_id, span_index, count, .. } => { args.push(&link_id.into()); args.push(&span_index.into()); args.push(&count.into()); }
                SlotArgs::Canvas(value) => push_canvas(&args, value),
                SlotArgs::Physics2D(crate::ScriptPhysicsEvent2D::Trigger { sensor, other, .. }) => {
                    args.push(&entity(sensor)); args.push(&entity(other));
                }
                SlotArgs::Physics2D(event) => { args.push(&event.collision_web()?); }
                SlotArgs::Physics3D(event, sequence) => { args.push(&physics_event(event, sequence)?); }
                SlotArgs::CanvasAction(action, source, count) => { args.push(&action.into()); args.push(&entity(source)); args.push(&count.into()); }
                SlotArgs::CanvasTrigger { event, entered, .. } => {
                    let freeze = |value| self.freeze.call1(&self.bridge, &value);
                    let event = freeze(object([
                        ("kind", event.kind.as_str().into()),
                        ("source", freeze(entity(event.source))?),
                        ("canvas", freeze(entity(event.canvas))?),
                        ("pointerId", event.pointer_id.map_or(JsValue::NULL, |id| (id as f64).into())),
                        ("targetPx", event.target_px.map_or(Ok(JsValue::NULL), |px| freeze(array(px)))?),
                    ])?)?;
                    args.push(&event);
                    entry = Some(entered);
                }
                SlotArgs::DragDrop(event, route) => {
                    if let Some(name) = route { args.push(&name.into()); }
                    args.push(&drag_event(event)?);
                }
                SlotArgs::CanvasInput(input, mode, focused) => {
                    let mode = match mode { ScriptSessionMode::Editor => "editor", ScriptSessionMode::Player => "player" };
                    args.push(&input_value(input)?);
                    args.push(&mode.into());
                    args.push(&optional_entity(focused));
                }
                SlotArgs::Animation { .. } => unreachable!(),
            }
            let result = self.call_with_entry(&function, instance, &args, entry)?;
            if callback.args.is_drop() && result.as_bool() == Some(false) {
                return Err(type_error("Canvas drop rejected by script"));
            }
            Ok(true)
        };
        run().map_err(|error| fault(error, &behavior.schema.module_specifier, ScriptFaultKind::RuntimeException))
    }

    pub(crate) fn invoke_global_click(&self, name: &str, target: me_ecs::Entity, count: u32, path: &str) -> Result<(), ScriptFault> {
        self.invoke_global(name, path, &Array::of2(&frozen(entity(target)), &count.into()))
    }

    pub(crate) fn invoke_global_input(&self, name: &str, target: me_ecs::Entity, text: &str, count: u32, path: &str) -> Result<(), ScriptFault> {
        self.invoke_global(name, path, &Array::of3(&frozen(entity(target)), &text.into(), &count.into()))
    }

    pub(crate) fn invoke_global_value(&self, name: &str, target: me_ecs::Entity, value: &CanvasControlValue, path: &str) -> Result<(), ScriptFault> {
        let args = Array::of1(&frozen(entity(target)));
        push_canvas(&args, value);
        self.invoke_global(name, path, &args)
    }

    fn invoke_global(&self, name: &str, path: &str, args: &Array) -> Result<(), ScriptFault> {
        let result = self.global_function(name).and_then(|function| {
            let function = function.ok_or_else(|| type_error("missing Canvas callback"))?;
            self.call(&function, &js_sys::global(), args).map(|_| ())
        });
        result.map_err(|error| fault(error, path, ScriptFaultKind::RuntimeException))
    }

    pub(crate) fn global_function(&self, name: &str) -> JsResult<Option<Function>> {
        let Some(entry) = &self.entry else { return Ok(None); };
        let exported = get(entry, name)?;
        if !exported.is_undefined() { return function(exported); }
        function(get(&js_sys::global(), name)?)
    }

    pub(crate) fn call(&self, function: &Function, receiver: &JsValue, args: &Array) -> JsResult<JsValue> {
        self.call_with_entry(function, receiver, args, None)
    }

    fn call_with_entry(&self, function: &Function, receiver: &JsValue, args: &Array, entered: Option<&std::cell::Cell<bool>>) -> JsResult<JsValue> {
        // A prelinked classic entry may define helpers on globalThis.
        let global = js_sys::global();
        let key = JsValue::from_str("ME");
        let previous = get(&global, "ME")?;
        let had_property = Reflect::has(&global, &key)?;
        set(&global, "ME", self.global_api.clone())?;
        if let Some(entered) = entered { entered.set(true); }
        me_base::canvas_layout_probe::script_callback();
        let result = Reflect::apply(function, receiver, args);
        if had_property { set(&global, "ME", previous)?; }
        else { Reflect::delete_property(&global, &key)?; }
        let result = result?;
        if result.is_instance_of::<Promise>() {
            self.ignore_promise.call1(&self.bridge, &result)?;
            return Err(type_error("callbacks must complete synchronously"));
        }
        Ok(result)
    }
}

fn animation_param(param: &crate::ScriptAnimationEventParam) -> JsValue {
    use crate::ScriptAnimationEventParam::*;
    match param {
        None => JsValue::UNDEFINED,
        Int(value) => (*value).into(),
        Float(value) => (*value).into(),
        Bool(value) => (*value).into(),
        String(value) => value.as_str().into(),
    }
}

fn function(value: JsValue) -> JsResult<Option<Function>> {
    if value.is_undefined() { Ok(None) } else {
        value.dyn_into().map(Some).map_err(|_| type_error("callback must be a function"))
    }
}

fn behavior(namespace: &JsValue, source: LoadedScriptModule, inspect: &Function) -> JsResult<Behavior> {
    let template = get(namespace, "default")?;
    let is_class = template.is_function();
    let hooks_source = inspect.call1(&JsValue::UNDEFINED, &template)?;
    let mut hooks = std::array::from_fn(|_| None);
    for hook in Hook::ALL { hooks[hook as usize] = function(get(&hooks_source, hook.name())?)?; }
    let schema = crate::web_schema::extract(&template, source)?;
    Ok(Behavior { template, is_class, hooks, schema })
}

pub(crate) fn fault(error: JsValue, path: &str, phase: ScriptFaultKind) -> ScriptFault {
    let message = error.as_string().or_else(|| get(&error, "message").ok()?.as_string()).unwrap_or_else(|| "JavaScript exception".into());
    let stack_trace = get(&error, "stack").ok().and_then(|stack| stack.as_string()).unwrap_or_default();
    ScriptFault { stack_trace, ..ScriptFault::new(phase, path, message) }
}

fn physics_event(event: crate::ScriptPhysicsEvent3D, sequence: usize) -> JsResult<JsValue> {
    use crate::{ScriptPhysicsEvent3D, ScriptPhysicsEventKind3D};
    let (first, second) = event.endpoints();
    let kind = match event.kind() { ScriptPhysicsEventKind3D::Enter => "enter", ScriptPhysicsEventKind3D::Exit => "exit" };
    let value = object([("sequence", (sequence as f64).into()), ("kind", kind.into())])?;
    let first = frozen(entity(first));
    let second = frozen(entity(second));
    match event {
        ScriptPhysicsEvent3D::Collision { point, normal_a_to_b, .. } => {
            set(&value, "entityA", first)?;
            set(&value, "entityB", second)?;
            set(&value, "point", frozen(array(point)))?;
            set(&value, "normalAToB", frozen(array(normal_a_to_b)))?;
        }
        ScriptPhysicsEvent3D::Trigger { .. } => { set(&value, "sensor", first)?; set(&value, "other", second)?; }
    }
    Ok(frozen(value))
}

fn drag_event(ev: &crate::CanvasDragEvent<'_>) -> JsResult<JsValue> {
    Ok(frozen(object([
        ("pointerId", (ev.pointer_id as f64).into()), ("phase", ev.phase.as_str().into()),
        ("sourceEntity", frozen(entity(ev.source_entity))),
        ("dropZoneEntity", ev.drop_zone_entity.map_or(JsValue::NULL, |zone| frozen(entity(zone)))),
        ("channel", ev.channel.into()), ("payloadTag", ev.payload_tag.into()), ("payloadQuantity", ev.payload_quantity.into()),
        ("windowPos", frozen(array(ev.window_pos))), ("sourceLocalPos", frozen(array(ev.source_local_pos))),
        ("dropLocalPos", ev.drop_local_pos.map_or(JsValue::NULL, |pos| frozen(array(pos)))),
        ("dropCount", ev.drop_count.into()), ("outcome", ev.outcome.as_str().into()),
        ("cancelReason", ev.cancel_reason.map_or(JsValue::NULL, |reason| reason.as_str().into())),
    ])?))
}

fn push_canvas(args: &Array, value: &CanvasControlValue) {
    match value {
        CanvasControlValue::Slider(value) => { args.push(&(*value).into()); }
        CanvasControlValue::Toggle(value) => { args.push(&(*value).into()); }
        CanvasControlValue::Dropdown { index, option_text } => { args.push(&(*index).into()); args.push(&option_text.as_str().into()); }
    }
}

pub(crate) fn frozen(value: JsValue) -> JsValue {
    Object::freeze(value.unchecked_ref::<Object>());
    value
}

fn field_value(field: &ScriptFieldValue) -> JsResult<JsValue> {
    Ok(match field {
        ScriptFieldValue::Bool(value) => (*value).into(),
        ScriptFieldValue::I32(value) => (*value).into(),
        ScriptFieldValue::F32(value) => (*value).into(),
        ScriptFieldValue::Vec2(value) => array(*value),
        ScriptFieldValue::Vec3(value) => array(*value),
        ScriptFieldValue::Color(value) => array(*value),
        ScriptFieldValue::Str(value) => value.as_str().into(),
        ScriptFieldValue::EntityRef(_) => JsValue::NULL,
        ScriptFieldValue::AssetRef { guid, path } if guid.is_none() && path.is_empty() => JsValue::NULL,
        ScriptFieldValue::AssetRef { guid, path } => frozen(object([
            ("guid", guid.map_or(JsValue::NULL, |guid| guid.to_string().into())),
            ("path", path.as_str().into()),
        ])?),
        list => {
            let array = Array::new();
            for i in 0..list.list_len().unwrap() {
                array.push(&field_value(&list.list_get(i).unwrap())?);
            }
            array.into()
        }
    })
}

pub(crate) fn input_value(input: &ScriptInputSample) -> JsResult<JsValue> {
    let keys = |keys: &[me_platform::KeyCode]| {
        let mut names = keys.iter().map(|key| format!("{key:?}")).collect::<Vec<_>>();
        names.sort_unstable();
        names.into_iter().map(JsValue::from).collect::<Array>().into()
    };
    let mut pads = input.gamepads.iter().filter(|(_, state)| state.connected).collect::<Vec<_>>();
    pads.sort_unstable_by_key(|(id, _)| *id);
    let gamepads = Array::new();
    for (id, state) in pads {
        let buttons = |pressed: &dyn Fn(me_platform::GamepadButton) -> bool| {
            PAD_BUTTONS.into_iter().filter(|&button| pressed(button)).map(|button| JsValue::from(format!("{button:?}"))).collect::<Array>().into()
        };
        gamepads.push(&object([
            ("id", id.0.into()), ("leftStick", array(state.left_stick.to_array())), ("rightStick", array(state.right_stick.to_array())),
            ("leftTrigger", state.left_trigger.into()), ("rightTrigger", state.right_trigger.into()), ("canVibrate", state.can_vibrate.into()),
            ("buttonsDown", buttons(&|button| state.pressed.contains(button))),
            ("buttonsPressed", buttons(&|button| state.just_pressed.contains(button))),
            ("buttonsReleased", buttons(&|button| state.just_released.contains(button))),
        ])?);
    }
    let empty = crate::ScriptPointerInput::default();
    let pointer = input.pointer.as_ref().unwrap_or(&empty);
    let buttons = |buttons: &[me_platform::MouseButton]| buttons.iter().map(|button| JsValue::from(format!("{button:?}"))).collect::<Array>().into();
    let empty = crate::ScriptTouchInput::default();
    let touch = input.touch.as_ref().unwrap_or(&empty);
    let contacts = |touches: &[crate::ScriptTouch]| -> JsResult<JsValue> {
        let result = Array::new();
        for touch in touches {
            result.push(&object([
                ("id", (touch.id as f64).into()), ("position", array(touch.position)), ("phase", touch.phase.as_str().into()),
            ])?);
        }
        Ok(result.into())
    };
    let gestures = Array::new();
    for gesture in &touch.gestures {
        use crate::ScriptTouchGesture::*;
        gestures.push(&match *gesture {
            Tap { id, position } => object([("kind", "tap".into()), ("id", (id as f64).into()), ("position", array(position))])?,
            Swipe { id, delta } => object([("kind", "swipe".into()), ("id", (id as f64).into()), ("delta", array(delta))])?,
            Transform { ids: [a, b], center, scale, rotation } => object([
                ("kind", "transform".into()), ("ids", Array::of2(&(a as f64).into(), &(b as f64).into()).into()),
                ("center", array(center)), ("scale", scale.into()), ("rotation", rotation.into()),
            ])?,
        });
    }
    object([("keysDown", keys(&input.keys_down)), ("keysPressed", keys(&input.keys_pressed)), ("gamepads", gamepads.into()),
        ("cursorDelta", array(input.cursor_delta)), ("cursorPosition", pointer.position.map_or(JsValue::NULL, array)), ("wheelDelta", array(pointer.wheel)),
        ("mouseButtonsDown", buttons(&pointer.buttons_down)), ("mouseButtonsPressed", buttons(&pointer.buttons_pressed)), ("mouseButtonsReleased", buttons(&pointer.buttons_released)),
        ("touches", contacts(&touch.touches)?), ("touchEvents", contacts(&touch.touch_events)?), ("gestures", gestures.into())])
}

impl crate::WebJsVm {
    pub(crate) fn call_async_load(
        &self,
        callback: &js_sys::Function,
        event: &crate::async_load::LoadEventKind,
        token: u32,
        owner: Option<(Entity, u32)>,
        time: crate::host_api::ScriptTime,
        path: &str,
    ) -> Result<(), ScriptFault> {
        let run = || {
            let (kind, payload) = crate::async_load::bridge::event_to_web(event)?;
            let context = if let Some((target, slot_id)) = owner {
                let time = time_object(time)?;
                self.context.call4(&self.bridge, &token.into(), &entity(target), &slot_id.into(), &time)?
            } else {
                self.global_api.clone()
            };
            self.call(callback, &JsValue::UNDEFINED, &Array::of3(&JsValue::from_str(kind), &payload, &context))?;
            Ok(())
        };
        run().map_err(|error| fault(error, path, ScriptFaultKind::RuntimeException))
    }
}

fn time_object(time: crate::host_api::ScriptTime) -> Result<JsValue, JsValue> {
    object([("dt", time.dt.into()), ("fixedDt", time.fixed_dt.into()), ("elapsed", time.elapsed.into()), ("frame", (time.frame as f64).into()),
        ("unscaledDt", time.unscaled_dt.into()), ("unscaledElapsed", time.unscaled_elapsed.into()), ("timeScale", time.scale.into())])
}

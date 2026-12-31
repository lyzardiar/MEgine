//! macOS GameController polling with stable IDs for each retained controller.

use super::{GamepadButton, GamepadButtonSet, GamepadId, GamepadState};
use me_base::Vec2;
use std::{collections::BTreeMap, ffi::{CStr, c_char, c_void}, mem::transmute};

type Object = *mut c_void;
type Selector = *const c_void;

#[link(name = "GameController", kind = "framework")]
unsafe extern "C" {
    #[link_name = "OBJC_CLASS_$_GCController"]
    static GC_CONTROLLER_CLASS: c_void;
}

#[link(name = "objc")]
unsafe extern "C" {
    fn sel_registerName(name: *const c_char) -> Selector;
    fn objc_msgSend();
    fn objc_retain(object: Object) -> Object;
    fn objc_release(object: Object);
    fn objc_autoreleasePoolPush() -> Object;
    fn objc_autoreleasePoolPop(pool: Object);
}

#[derive(Default)]
pub struct NativeGamepads {
    controllers: BTreeMap<usize, Controller>,
    next_id: u32,
    snapshots: Vec<(GamepadId, GamepadState)>,
}

impl NativeGamepads {
    pub fn new() -> Self { Self::default() }

    pub fn poll(&mut self) -> &[(GamepadId, GamepadState)] {
        let _pool = AutoreleasePool::new();
        self.snapshots.clear();
        for controller in self.controllers.values_mut() { controller.seen = false; }
        // GameController and its profiles are sampled on the host's window thread.
        let list = unsafe { object((&raw const GC_CONTROLLER_CLASS).cast_mut(), c"controllers") };
        for index in 0..unsafe { count(list) } {
            let raw = unsafe { at(list, index) };
            let pad = unsafe { object(raw, c"extendedGamepad") };
            if pad.is_null() { continue; }
            let controller = self.controllers.entry(raw as usize).or_insert_with(|| {
                let id = GamepadId(self.next_id);
                self.next_id += 1;
                // Keep the controller identity alive until it is absent from the framework list.
                Controller { raw: unsafe { objc_retain(raw) }, id, state: GamepadState::default(), seen: false }
            });
            controller.seen = true;
            controller.state.begin_frame();
            unsafe { update(&mut controller.state, pad); }
        }
        self.controllers.retain(|_, controller| {
            if !controller.seen {
                controller.state.begin_frame();
                controller.state.disconnect();
            }
            self.snapshots.push((controller.id, controller.state));
            controller.seen
        });
        self.snapshots.sort_unstable_by_key(|(id, _)| *id);
        &self.snapshots
    }
}

struct Controller { raw: Object, id: GamepadId, state: GamepadState, seen: bool }

impl Drop for Controller {
    fn drop(&mut self) { unsafe { objc_release(self.raw); } }
}

struct AutoreleasePool(Object);

impl AutoreleasePool {
    fn new() -> Self { Self(unsafe { objc_autoreleasePoolPush() }) }
}

impl Drop for AutoreleasePool {
    fn drop(&mut self) { unsafe { objc_autoreleasePoolPop(self.0); } }
}

unsafe fn update(state: &mut GamepadState, pad: Object) {
    use GamepadButton::*;
    let mut buttons = GamepadButtonSet::EMPTY;
    // GCExtendedGamepad uses position-based A/B/X/Y and positive-up axes.
    unsafe {
        let dpad = object(pad, c"dpad");
        for (receiver, property, button) in [
            (pad, c"buttonA", South), (pad, c"buttonB", East), (pad, c"buttonX", West), (pad, c"buttonY", North),
            (pad, c"leftShoulder", LeftShoulder), (pad, c"rightShoulder", RightShoulder),
            (dpad, c"up", DPadUp), (dpad, c"down", DPadDown), (dpad, c"left", DPadLeft), (dpad, c"right", DPadRight),
        ] {
            if pressed(object(receiver, property)) { buttons.insert(button); }
        }
        for (property, button) in [(c"buttonMenu", Start), (c"buttonOptions", Select)] {
            if responds(pad, property) && pressed(object(pad, property)) { buttons.insert(button); }
        }
        let left = stick(object(pad, c"leftThumbstick"));
        let right = stick(object(pad, c"rightThumbstick"));
        let triggers = [value(object(pad, c"leftTrigger")), value(object(pad, c"rightTrigger"))];
        state.update_with_axes(buttons, left, right, triggers);
    }
}

unsafe fn object(receiver: Object, name: &CStr) -> Object {
    // Selector signatures below match the Objective-C methods used by this backend.
    unsafe {
        let send: unsafe extern "C" fn(Object, Selector) -> Object = transmute(objc_msgSend as *const ());
        send(receiver, sel_registerName(name.as_ptr()))
    }
}

unsafe fn count(array: Object) -> usize {
    unsafe {
        let send: unsafe extern "C" fn(Object, Selector) -> usize = transmute(objc_msgSend as *const ());
        send(array, sel_registerName(c"count".as_ptr()))
    }
}

unsafe fn at(array: Object, index: usize) -> Object {
    unsafe {
        let send: unsafe extern "C" fn(Object, Selector, usize) -> Object = transmute(objc_msgSend as *const ());
        send(array, sel_registerName(c"objectAtIndex:".as_ptr()), index)
    }
}

unsafe fn responds(receiver: Object, name: &CStr) -> bool {
    unsafe {
        let send: unsafe extern "C" fn(Object, Selector, Selector) -> u8 = transmute(objc_msgSend as *const ());
        send(receiver, sel_registerName(c"respondsToSelector:".as_ptr()), sel_registerName(name.as_ptr())) != 0
    }
}

unsafe fn pressed(button: Object) -> bool {
    unsafe {
        let send: unsafe extern "C" fn(Object, Selector) -> u8 = transmute(objc_msgSend as *const ());
        send(button, sel_registerName(c"isPressed".as_ptr())) != 0
    }
}

unsafe fn value(axis: Object) -> f32 {
    unsafe {
        let send: unsafe extern "C" fn(Object, Selector) -> f32 = transmute(objc_msgSend as *const ());
        send(axis, sel_registerName(c"value".as_ptr()))
    }
}

unsafe fn stick(pad: Object) -> Vec2 {
    unsafe { Vec2::new(value(object(pad, c"xAxis")), value(object(pad, c"yAxis"))) }
}

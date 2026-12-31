//! Windows XInput and DualSense HID polling. Neither backend needs a window or a message hook.

use super::{GamepadButton, GamepadButtonSet, GamepadId, GamepadState};
use me_base::Vec2;
use std::cell::UnsafeCell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

const XINPUT_SLOTS: usize = 4;
const RIM_TYPEHID: u32 = 2;
const RIDI_DEVICENAME: u32 = 0x2000_0007;
const RIDI_DEVICEINFO: u32 = 0x2000_000b;
const ERROR_IO_INCOMPLETE: i32 = 996;
const ERROR_IO_PENDING: i32 = 997;
const MAX_REPORT_LEN: usize = 128;

#[repr(C)]
#[derive(Default)]
struct XInputState {
    packet: u32,
    buttons: u16,
    triggers: [u8; 2],
    left_x: i16,
    left_y: i16,
    right_x: i16,
    right_y: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RawDevice {
    handle: isize,
    kind: u32,
}

#[repr(C)]
struct RawHidInfo {
    size: u32,
    kind: u32,
    vendor: u32,
    product: u32,
    version: u32,
    usage_page: u16,
    usage: u16,
    // Tail padding for the larger keyboard member of RID_DEVICE_INFO's union.
    tail: [u32; 2],
}

#[repr(C)]
#[derive(Default)]
struct HidCaps {
    usage: u16,
    usage_page: u16,
    input_report_len: u16,
    rest: [u16; 29],
}

#[repr(C)]
#[derive(Default)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: [u32; 2],
    event: isize,
}

#[repr(C)]
struct XInputVibration { low: u16, high: u16 }

fn set_motors(slot: u32, low: f32, high: f32) -> bool {
    let speed = |strength: f32| (strength.clamp(0.0, 1.0) * f32::from(u16::MAX)).round() as u16;
    let mut vibration = XInputVibration { low: speed(low), high: speed(high) };
    // XInput reads one SDK-layout motor value during the call.
    unsafe { XInputSetState(slot, &mut vibration) == 0 }
}

#[link(name = "xinput")]
unsafe extern "system" {
    fn XInputGetState(slot: u32, state: *mut XInputState) -> u32;
    fn XInputSetState(slot: u32, vibration: *mut XInputVibration) -> u32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetRawInputDeviceList(list: *mut RawDevice, count: *mut u32, element_size: u32) -> u32;
    fn GetRawInputDeviceInfoW(device: isize, command: u32, data: *mut c_void, size: *mut u32) -> u32;
}

#[link(name = "hid")]
unsafe extern "system" {
    fn HidD_GetPreparsedData(file: RawHandle, data: *mut *mut c_void) -> u8;
    fn HidD_FreePreparsedData(data: *mut c_void) -> u8;
    fn HidP_GetCaps(data: *mut c_void, caps: *mut HidCaps) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, creation: u32, flags: u32, template: RawHandle) -> RawHandle;
    fn CreateEventW(security: *const c_void, manual_reset: i32, initial_state: i32, name: *const u16) -> RawHandle;
    fn ReadFile(file: RawHandle, buffer: *mut c_void, size: u32, read: *mut u32, operation: *mut Overlapped) -> i32;
    fn GetOverlappedResult(file: RawHandle, operation: *mut Overlapped, bytes: *mut u32, wait: i32) -> i32;
    fn CancelIoEx(file: RawHandle, operation: *mut Overlapped) -> i32;
}

/// Own one poller per host. Poll once per input frame and consume in ID order.
/// A disconnected pad is returned for one frame with zero holds and release edges.
pub struct NativeGamepads {
    xinput: [GamepadState; XINPUT_SLOTS],
    vibration_until: [Option<Instant>; XINPUT_SLOTS],
    hid: BTreeMap<isize, HidDevice>,
    next_hid_id: u32,
    snapshots: Vec<(GamepadId, GamepadState)>,
}

impl Drop for NativeGamepads {
    fn drop(&mut self) { self.stop_vibration(); }
}

impl Default for NativeGamepads {
    fn default() -> Self {
        Self { xinput: Default::default(), vibration_until: [None; XINPUT_SLOTS], hid: BTreeMap::new(), next_hid_id: XINPUT_SLOTS as u32, snapshots: Vec::new() }
    }
}

impl NativeGamepads {
    pub fn new() -> Self { Self::default() }

    pub fn vibrate(&mut self, id: GamepadId, low: f32, high: f32, duration: Duration) -> bool {
        let slot = id.0 as usize;
        if !self.xinput.get(slot).is_some_and(|state| state.connected) { return false; }
        let duration = duration.min(Duration::from_secs(5));
        if duration.is_zero() || low == 0.0 && high == 0.0 {
            self.vibration_until[slot] = None;
            return set_motors(id.0, 0.0, 0.0);
        }
        if !set_motors(id.0, low, high) { return false; }
        self.vibration_until[slot] = Some(Instant::now() + duration);
        true
    }

    pub fn stop_vibration(&mut self) {
        for (slot, deadline) in self.vibration_until.iter_mut().enumerate() {
            if deadline.take().is_some() { set_motors(slot as u32, 0.0, 0.0); }
        }
    }

    pub fn poll(&mut self) -> &[(GamepadId, GamepadState)] {
        self.snapshots.clear();
        let now = Instant::now();
        for (slot, deadline) in self.vibration_until.iter_mut().enumerate() {
            if deadline.is_some_and(|deadline| now >= deadline) {
                *deadline = None;
                set_motors(slot as u32, 0.0, 0.0);
            }
        }
        for (slot, state) in self.xinput.iter_mut().enumerate() {
            state.begin_frame();
            let mut sample = XInputState::default();
            // The output is a writable XINPUT_STATE with the SDK layout.
            if unsafe { XInputGetState(slot as u32, &mut sample) } == 0 {
                let left = Vec2::new(signed_axis(sample.left_x), signed_axis(sample.left_y));
                let right = Vec2::new(signed_axis(sample.right_x), signed_axis(sample.right_y));
                state.update_with_axes(xinput_buttons(sample.buttons), left, right, sample.triggers.map(|value| f32::from(value) / 255.0));
                state.can_vibrate = true;
            } else if state.connected {
                self.vibration_until[slot] = None;
                state.disconnect();
            } else {
                continue;
            }
            self.snapshots.push((GamepadId(slot as u32), *state));
        }
        let devices = raw_devices();
        if let Some(devices) = &devices {
            for raw in devices.iter().filter(|raw| raw.kind == RIM_TYPEHID) {
                if self.hid.contains_key(&raw.handle) { continue; }
                let Some(path) = dualsense_path(raw.handle) else { continue; };
                // Raw Input may list the same interface more than once. Keep one reader.
                if self.hid.iter().any(|(handle, device)| device.path == path && devices.iter().any(|listed| listed.handle == *handle)) { continue; }
                let id = GamepadId(self.next_hid_id);
                if let Some(device) = HidDevice::open(id, path) {
                    self.hid.insert(raw.handle, device);
                    self.next_hid_id += 1;
                }
            }
        }
        self.hid.retain(|handle, device| {
            device.state.begin_frame();
            let present = devices.as_ref().is_none_or(|list| list.iter().any(|raw| raw.handle == *handle));
            if present && device.sample().is_ok() {
                if device.state.connected { self.snapshots.push((device.id, device.state)); }
                return true;
            }
            if device.state.connected {
                device.state.disconnect();
                self.snapshots.push((device.id, device.state));
            }
            false
        });
        self.snapshots.sort_unstable_by_key(|(id, _)| *id);
        &self.snapshots
    }
}

fn raw_devices() -> Option<Vec<RawDevice>> {
    let size = size_of::<RawDevice>() as u32;
    let mut count = 0;
    // Query the required element count, then supply a matching writable buffer.
    if unsafe { GetRawInputDeviceList(null_mut(), &mut count, size) } == u32::MAX { return None; }
    if count == 0 { return Some(Vec::new()); }
    let mut devices = vec![RawDevice::default(); count as usize];
    let written = unsafe { GetRawInputDeviceList(devices.as_mut_ptr(), &mut count, size) };
    if written == u32::MAX { return None; }
    devices.truncate(written as usize);
    Some(devices)
}

fn dualsense_path(handle: isize) -> Option<Vec<u16>> {
    let mut size = size_of::<RawHidInfo>() as u32;
    let mut info = RawHidInfo { size, kind: 0, vendor: 0, product: 0, version: 0, usage_page: 0, usage: 0, tail: [0; 2] };
    // RID_DEVICE_INFO includes the size field and storage for its largest union member.
    if unsafe { GetRawInputDeviceInfoW(handle, RIDI_DEVICEINFO, (&mut info as *mut RawHidInfo).cast(), &mut size) } == u32::MAX { return None; }
    if info.kind != RIM_TYPEHID || !is_dualsense(info.vendor, info.product, info.usage_page, info.usage) { return None; }
    let mut chars = 0;
    // RIDI_DEVICENAME measures its buffer in UTF-16 code units.
    if unsafe { GetRawInputDeviceInfoW(handle, RIDI_DEVICENAME, null_mut(), &mut chars) } == u32::MAX || chars == 0 { return None; }
    let mut path = vec![0u16; chars as usize + 1];
    if unsafe { GetRawInputDeviceInfoW(handle, RIDI_DEVICENAME, path.as_mut_ptr().cast(), &mut chars) } == u32::MAX { return None; }
    let end = path.iter().position(|&unit| unit == 0)?;
    path.truncate(end + 1);
    let device_path = String::from_utf16_lossy(&path[..end]);
    (!is_xinput_interface(&device_path)).then_some(path)
}

fn is_dualsense(vendor: u32, product: u32, usage_page: u16, usage: u16) -> bool {
    vendor == 0x054c && matches!(product, 0x0ce6 | 0x0df2) && usage_page == 1 && matches!(usage, 4 | 5)
}

fn is_xinput_interface(path: &str) -> bool {
    // Windows marks XInput's legacy HID interfaces with the IG_ device identifier.
    path.split(['#', '&', '\\']).any(|part| part.get(..3).is_some_and(|prefix| prefix.eq_ignore_ascii_case("IG_")))
}

struct HidDevice {
    id: GamepadId,
    path: Vec<u16>,
    file: OwnedHandle,
    event: OwnedHandle,
    // Windows can write to this allocation until the overlapped read completes.
    io: Box<UnsafeCell<HidRead>>,
    report_len: usize,
    pending: bool,
    bluetooth: bool,
    state: GamepadState,
}

struct HidRead {
    operation: Overlapped,
    report: [u8; MAX_REPORT_LEN],
}

impl HidDevice {
    fn open(id: GamepadId, path: Vec<u16>) -> Option<Self> {
        const GENERIC_READ: u32 = 0x8000_0000;
        const FILE_SHARE_READ_WRITE: u32 = 3;
        const OPEN_EXISTING: u32 = 3;
        const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
        // The device name is NUL-terminated. Ownership begins only on success.
        let file = unsafe { CreateFileW(path.as_ptr(), GENERIC_READ, FILE_SHARE_READ_WRITE, null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, null_mut()) };
        if file as isize == -1 { return None; }
        let file = unsafe { OwnedHandle::from_raw_handle(file) };
        let mut data = null_mut();
        let mut caps = HidCaps::default();
        // HID owns the preparsed data until HidD_FreePreparsedData.
        if unsafe { HidD_GetPreparsedData(file.as_raw_handle(), &mut data) } == 0 { return None; }
        let status = unsafe {
            let status = HidP_GetCaps(data, &mut caps);
            HidD_FreePreparsedData(data);
            status
        };
        let report_len = usize::from(caps.input_report_len);
        if status != 0x0011_0000 || !(1..=MAX_REPORT_LEN).contains(&report_len) { return None; }
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() { return None; }
        let event = unsafe { OwnedHandle::from_raw_handle(event) };
        let io = Box::new(UnsafeCell::new(HidRead { operation: Overlapped::default(), report: [0; MAX_REPORT_LEN] }));
        Some(Self { id, path, file, event, io, report_len, pending: false, bluetooth: report_len >= 78, state: GamepadState::default() })
    }

    fn sample(&mut self) -> io::Result<()> {
        let io = self.io.get();
        // Compute raw field addresses without borrowing storage concurrently with Windows.
        let operation = unsafe { &raw mut (*io).operation };
        let report = unsafe { (&raw mut (*io).report).cast::<u8>() };
        // Drain queued reports up to a fixed budget, preserving short button taps.
        for _ in 0..32 {
            if !self.pending {
                let ok = unsafe {
                    operation.write(Overlapped { event: self.event.as_raw_handle() as isize, ..Default::default() });
                    ReadFile(self.file.as_raw_handle(), report.cast(), self.report_len as u32, null_mut(), operation)
                };
                if ok == 0 {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() != Some(ERROR_IO_PENDING) { return Err(error); }
                }
                self.pending = true;
            }
            let mut bytes = 0;
            let ok = unsafe { GetOverlappedResult(self.file.as_raw_handle(), operation, &mut bytes, 0) };
            if ok == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(ERROR_IO_INCOMPLETE) { return Ok(()); }
                self.pending = false;
                return Err(error);
            }
            self.pending = false;
            if bytes as usize <= self.report_len {
                // A successful completion gives Rust access to the initialized report.
                let report = unsafe { std::slice::from_raw_parts(report, bytes as usize) };
                if let Some((buttons, left, right, triggers)) = dualsense_report(report, self.bluetooth) {
                    self.state.update_with_axes(buttons, left, right, triggers);
                }
            }
        }
        Ok(())
    }
}

impl Drop for HidDevice {
    fn drop(&mut self) {
        if self.pending {
            // A cancelled read can still access its buffers until completion.
            unsafe {
                let operation = &raw mut (*self.io.get()).operation;
                CancelIoEx(self.file.as_raw_handle(), operation);
                let mut bytes = 0;
                GetOverlappedResult(self.file.as_raw_handle(), operation, &mut bytes, 1);
            }
        }
    }
}

fn signed_axis(value: i16) -> f32 {
    f32::from(value) / if value < 0 { 32768.0 } else { 32767.0 }
}

fn byte_axis(value: u8) -> f32 {
    let centered = i16::from(value) - 128;
    f32::from(centered) / if centered < 0 { 128.0 } else { 127.0 }
}

fn xinput_buttons(bits: u16) -> GamepadButtonSet {
    use GamepadButton::*;
    [
        (0x1000, South), (0x2000, East), (0x4000, West), (0x8000, North),
        (0x0001, DPadUp), (0x0002, DPadDown), (0x0004, DPadLeft), (0x0008, DPadRight),
        (0x0100, LeftShoulder), (0x0200, RightShoulder), (0x0010, Start), (0x0020, Select),
    ].into_iter().filter_map(|(bit, button)| (bits & bit != 0).then_some(button)).collect()
}

fn dualsense_report(report: &[u8], bluetooth: bool) -> Option<(GamepadButtonSet, Vec2, Vec2, [f32; 2])> {
    use GamepadButton::*;
    let (axes, buttons) = match *report.first()? {
        0x01 if bluetooth => (1, 5), // Bluetooth's initial, abbreviated report.
        0x01 => (1, 8),             // USB.
        0x31 => (2, 9),             // Bluetooth extended report.
        _ => return None,
    };
    let left = Vec2::new(byte_axis(*report.get(axes)?), -byte_axis(*report.get(axes + 1)?));
    let right = Vec2::new(byte_axis(*report.get(axes + 2)?), -byte_axis(*report.get(axes + 3)?));
    let face = *report.get(buttons)?;
    let misc = *report.get(buttons + 1)?;
    let hat = face & 0x0f;
    let mut pressed: GamepadButtonSet = [
        (face & 0x20 != 0, South), (face & 0x40 != 0, East), (face & 0x10 != 0, West), (face & 0x80 != 0, North),
        (misc & 0x01 != 0, LeftShoulder), (misc & 0x02 != 0, RightShoulder), (misc & 0x20 != 0, Start), (misc & 0x10 != 0, Select),
    ].into_iter().filter_map(|(down, button)| down.then_some(button)).collect();
    for (down, button) in [
        (matches!(hat, 0 | 1 | 7), DPadUp), (matches!(hat, 3..=5), DPadDown),
        (matches!(hat, 5..=7), DPadLeft), (matches!(hat, 1..=3), DPadRight),
    ] {
        if down { pressed.insert(button); }
    }
    let trigger_offset = if bluetooth && report[0] == 0x01 { buttons + 3 } else { axes + 4 };
    let triggers = [trigger_offset, trigger_offset + 1].map(|index| f32::from(report.get(index).copied().unwrap_or(0)) / 255.0);
    Some((pressed, left, right, triggers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use GamepadButton::*;

    #[test]
    fn native_structs_match_windows_sdk_layout() {
        assert_eq!(size_of::<XInputState>(), 16);
        assert_eq!(size_of::<RawDevice>(), 2 * size_of::<isize>());
        assert_eq!(size_of::<RawHidInfo>(), 32);
        assert_eq!(size_of::<HidCaps>(), 64);
        assert_eq!(size_of::<Overlapped>(), 3 * size_of::<isize>() + 8);
    }

    #[test]
    fn xinput_and_dualsense_map_physical_positions_and_y_up() {
        let expected = [South, West, DPadUp, DPadRight, RightShoulder, Select].into_iter().collect();
        assert_eq!(xinput_buttons(0x5229), expected);
        assert_eq!(signed_axis(i16::MIN), -1.0);
        assert_eq!(signed_axis(i16::MAX), 1.0);
        for (bluetooth, id, axes, buttons) in [(false, 0x01, 1, 8), (true, 0x01, 1, 5), (true, 0x31, 2, 9)] {
            let mut report = [0; 78];
            report[0] = id;
            report[axes] = 128;
            report[axes + 1] = 0;
            report[axes + 2] = 255;
            report[axes + 3] = 128;
            report[buttons] = 0x31;
            report[buttons + 1] = 0x12;
            let trigger_offset = if bluetooth && id == 0x01 { buttons + 3 } else { axes + 4 };
            report[trigger_offset + 1] = 255;
            assert_eq!(dualsense_report(&report, bluetooth), Some((expected, Vec2::Y, Vec2::X, [0.0, 1.0])));
        }
        assert_eq!(dualsense_report(&[0x01], false), None);
    }

    #[test]
    fn legacy_xinput_identity_is_excluded_without_matching_distinct_pads_by_vendor() {
        assert!(is_xinput_interface(r"\\?\HID#VID_045E&PID_028E&ig_00#instance"));
        assert!(!is_xinput_interface(r"\\?\HID#VID_054C&PID_0CE6&COL01#instance"));
        assert!(is_dualsense(0x054c, 0x0ce6, 1, 5));
        assert!(is_dualsense(0x054c, 0x0df2, 1, 4));
        assert!(!is_dualsense(0x054c, 0x0ce6, 1, 2));
    }
}

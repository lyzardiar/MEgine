//! Linux evdev gamepads. Device access follows the current desktop session's input permissions.

use super::{GamepadButton, GamepadButtonSet, GamepadId, GamepadState};
use me_base::Vec2;
use std::{collections::BTreeMap, ffi::{c_int, c_long, c_short, c_ulong}, fs::{self, File}, io::{self, Read}, os::fd::AsRawFd, time::{Duration, Instant}};

const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const SYN_REPORT: u16 = 0;
const SYN_DROPPED: u16 = 3;
const BTN_GAMEPAD: u16 = 0x130;
const TRIGGER_BUTTONS: [u16; 2] = [0x138, 0x139];
const WORD_BITS: usize = c_ulong::BITS as usize;
const KEY_WORDS: usize = 0x300 / WORD_BITS;
const ABS_WORDS: usize = 0x40 / WORD_BITS;
const EVENT_SIZE: usize = 2 * size_of::<c_long>() + 8;

#[repr(C)]
struct PollFd { fd: c_int, events: c_short, revents: c_short }

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Axis { value: i32, min: i32, max: i32, fuzz: i32, flat: i32, resolution: i32 }

impl Axis {
    fn fraction(self) -> f32 {
        let span = f64::from(self.max) - f64::from(self.min);
        ((f64::from(self.value) - f64::from(self.min)) / span.max(1.0)).clamp(0.0, 1.0) as f32
    }
}

unsafe extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn poll(fds: *mut PollFd, count: c_ulong, timeout: c_int) -> c_int;
}

#[derive(Default)]
pub struct NativeGamepads {
    devices: BTreeMap<u32, Device>,
    next_scan: Option<Instant>,
    next_id: u32,
    snapshots: Vec<(GamepadId, GamepadState)>,
}

impl NativeGamepads {
    pub fn new() -> Self { Self::default() }

    pub fn poll(&mut self) -> &[(GamepadId, GamepadState)] {
        let now = Instant::now();
        if self.next_scan.is_none_or(|next| now >= next) {
            self.next_scan = Some(now + Duration::from_secs(1));
            if let Ok(entries) = fs::read_dir("/dev/input") {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    let Some(node) = name.to_str().and_then(|name| name.strip_prefix("event")).and_then(|index| index.parse::<u32>().ok()) else { continue; };
                    if let std::collections::btree_map::Entry::Vacant(slot) = self.devices.entry(node)
                        && let Ok(file) = File::open(entry.path())
                        && let Some(device) = Device::open(GamepadId(self.next_id), file, node)
                    {
                        slot.insert(device);
                        self.next_id += 1;
                    }
                }
            }
        }
        self.snapshots.clear();
        self.devices.retain(|_, device| {
            let connected = device.sample().unwrap_or(false);
            if !connected { device.state.disconnect(); }
            self.snapshots.push((device.id, device.state));
            connected
        });
        self.snapshots.sort_unstable_by_key(|(id, _)| *id);
        &self.snapshots
    }
}

struct Device {
    id: GamepadId,
    file: File,
    buttons: GamepadButtonSet,
    digital_triggers: [bool; 2],
    axes: [Option<Axis>; 0x40],
    state: GamepadState,
    dropped: bool,
    initial: bool,
    xpad: bool,
}

impl Device {
    fn open(id: GamepadId, file: File, node: u32) -> Option<Self> {
        let mut keys = [0; KEY_WORDS];
        read_ioctl(&file, 0x20 + EV_KEY as u8, &mut keys).ok()?;
        if !has_bit(&keys, BTN_GAMEPAD) { return None; }
        let mut axes = [0; ABS_WORDS];
        read_ioctl(&file, 0x20 + EV_ABS as u8, &mut axes).ok()?;
        let axes = std::array::from_fn(|code| has_bit(&axes, code as u16).then(Axis::default));
        // xpad reports the older BTN_X/BTN_Y codes in reverse physical order.
        let xpad = fs::read_link(format!("/sys/class/input/event{node}/device/device/driver")).is_ok_and(|path| path.file_name().is_some_and(|name| name == "xpad"));
        let mut device = Self { id, file, buttons: GamepadButtonSet::EMPTY, digital_triggers: [false; 2], axes, state: GamepadState::default(), dropped: false, initial: true, xpad };
        device.refresh().ok()?;
        Some(device)
    }

    fn refresh(&mut self) -> io::Result<()> {
        let mut keys = [0; KEY_WORDS];
        read_ioctl(&self.file, 0x18, &mut keys)?;
        for (code, _) in BUTTONS { self.set_key(code, has_bit(&keys, code)); }
        for code in TRIGGER_BUTTONS { self.set_key(code, has_bit(&keys, code)); }
        for (code, axis) in self.axes.iter_mut().enumerate() {
            if let Some(axis) = axis { read_ioctl(&self.file, 0x40 + code as u8, axis)?; }
        }
        self.publish();
        Ok(())
    }

    fn sample(&mut self) -> io::Result<bool> {
        if !std::mem::take(&mut self.initial) { self.state.begin_frame(); }
        let mut buffer = [0u8; EVENT_SIZE * 32];
        for _ in 0..8 {
            let mut ready = PollFd { fd: self.file.as_raw_fd(), events: 1, revents: 0 };
            // One descriptor, zero timeout. Only this device owns and reads its event queue.
            let count = unsafe { poll(&mut ready, 1, 0) };
            if count < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted { continue; }
                return Err(error);
            }
            if count == 0 { break; }
            if ready.revents & (8 | 16 | 32) != 0 { return Ok(false); }
            let bytes = self.file.read(&mut buffer)?;
            if bytes == 0 || bytes % EVENT_SIZE != 0 { return Ok(false); }
            for event in buffer[..bytes].chunks_exact(EVENT_SIZE) {
                let [a, b, c, d, w, x, y, z] = event[EVENT_SIZE - 8..] else { unreachable!() };
                let kind = u16::from_ne_bytes([a, b]);
                let code = u16::from_ne_bytes([c, d]);
                let value = i32::from_ne_bytes([w, x, y, z]);
                if kind == 0 && code == SYN_DROPPED { self.dropped = true; }
                if self.dropped {
                    if kind == 0 && code == SYN_REPORT {
                        self.dropped = false;
                        self.refresh()?;
                        break;
                    }
                    continue;
                }
                if kind == EV_KEY {
                    self.set_key(code, value != 0);
                    self.publish();
                } else if kind == EV_ABS && let Some(Some(axis)) = self.axes.get_mut(usize::from(code)) {
                    axis.value = value;
                    self.publish();
                }
            }
        }
        Ok(true)
    }

    fn set_key(&mut self, code: u16, down: bool) {
        if let Some(button) = physical_button(code, self.xpad) {
            if down { self.buttons.insert(button); } else { self.buttons.remove(button); }
        } else if let Some(index) = TRIGGER_BUTTONS.into_iter().position(|key| key == code) {
            self.digital_triggers[index] = down;
        }
    }

    fn publish(&mut self) {
        use GamepadButton::*;
        let mut buttons = self.buttons;
        let hat = |axis: usize| self.axes[axis].map_or(0, |axis| axis.value);
        for (down, button) in [(hat(0x10) < 0, DPadLeft), (hat(0x10) > 0, DPadRight), (hat(0x11) < 0, DPadUp), (hat(0x11) > 0, DPadDown)] {
            if down { buttons.insert(button); }
        }
        let axis = |code: usize| self.axes[code].map_or(0.0, |axis| axis.fraction() * 2.0 - 1.0);
        let left = Vec2::new(axis(0), -axis(1));
        let right = Vec2::new(axis(3), -axis(4));
        let triggers = [(2, 10), (5, 9)].map(|(primary, alternate)| self.axes[primary].or(self.axes[alternate]).map(Axis::fraction));
        let triggers = std::array::from_fn(|index| triggers[index].unwrap_or(f32::from(u8::from(self.digital_triggers[index]))));
        self.state.update_with_axes(buttons, left, right, triggers);
    }
}

const BUTTONS: [(u16, GamepadButton); 12] = {
    use GamepadButton::*;
    [(0x130, South), (0x131, East), (0x133, North), (0x134, West), (0x136, LeftShoulder), (0x137, RightShoulder),
        (0x13a, Select), (0x13b, Start), (0x220, DPadUp), (0x221, DPadDown), (0x222, DPadLeft), (0x223, DPadRight)]
};

fn physical_button(code: u16, xpad: bool) -> Option<GamepadButton> {
    let code = match (code, xpad) { (0x133, true) => 0x134, (0x134, true) => 0x133, _ => code };
    BUTTONS.into_iter().find_map(|(key, button)| (key == code).then_some(button))
}

fn has_bit(words: &[c_ulong], code: u16) -> bool {
    let code = usize::from(code);
    words[code / WORD_BITS] & (1 << (code % WORD_BITS)) != 0
}

fn read_ioctl<T>(file: &File, number: u8, value: &mut T) -> io::Result<()> {
    const DIR_SHIFT: u32 = if cfg!(any(target_arch = "powerpc", target_arch = "powerpc64", target_arch = "mips", target_arch = "mips64", target_arch = "mips32r6", target_arch = "mips64r6", target_arch = "sparc", target_arch = "sparc64")) { 29 } else { 30 };
    let request = (2 << DIR_SHIFT) | ((size_of::<T>() as c_ulong) << 16) | (c_ulong::from(b'E') << 8) | c_ulong::from(number);
    // EVIOCGBIT, EVIOCGKEY and EVIOCGABS write up to the encoded size into this buffer.
    if unsafe { ioctl(file.as_raw_fd(), request, std::ptr::from_mut(value)) } < 0 { return Err(io::Error::last_os_error()); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evdev_axes_normalize_signed_and_unsigned_ranges() {
        assert_eq!(Axis { value: 0, min: -32_767, max: 32_767, ..Axis::default() }.fraction(), 0.5);
        assert_eq!(Axis { value: 255, min: 0, max: 255, ..Axis::default() }.fraction(), 1.0);
        assert_eq!(Axis { value: -1, min: 0, max: 255, ..Axis::default() }.fraction(), 0.0);
    }

    #[test]
    fn evdev_maps_xpad_and_standard_face_buttons_by_position() {
        assert_eq!(physical_button(0x133, false), Some(GamepadButton::North));
        assert_eq!(physical_button(0x134, false), Some(GamepadButton::West));
        assert_eq!(physical_button(0x133, true), Some(GamepadButton::West));
        assert_eq!(physical_button(0x134, true), Some(GamepadButton::North));
    }
}

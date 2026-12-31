use me_platform::{KeyCode as K, MouseButton as M};
use super::*;

const MOUSE: &[M] = &[M::Left, M::Right, M::Middle, M::Back, M::Forward];
const LETTERS: &[K] = &[K::A, K::B, K::C, K::D, K::E, K::F, K::G, K::H, K::I, K::J, K::K, K::L, K::M, K::N, K::O, K::P, K::Q, K::R, K::S, K::T, K::U, K::V, K::W, K::X, K::Y, K::Z];
const DIGITS: &[K] = &[K::Digit0, K::Digit1, K::Digit2, K::Digit3, K::Digit4, K::Digit5, K::Digit6, K::Digit7, K::Digit8, K::Digit9];
const NAV: &[K] = &[K::Escape, K::Space, K::Enter, K::NumpadEnter, K::Tab, K::Backspace, K::Delete, K::Home, K::End, K::ArrowUp, K::ArrowDown, K::ArrowLeft, K::ArrowRight];
const FUNCTION: &[K] = &[K::F1, K::F2, K::F3, K::F4, K::F5, K::F6, K::F7, K::F8, K::F9, K::F10, K::F11, K::F12];
const MODIFIERS: &[K] = &[K::ControlLeft, K::ControlRight, K::ShiftLeft, K::ShiftRight, K::AltLeft, K::AltRight];

pub(super) struct OptionItem { pub index: usize, pub category: &'static str, pub trigger: InputTrigger, pub name: String }

pub(super) fn options(query: &str) -> Vec<OptionItem> {
    let mut triggers = vec![("Clear", InputTrigger::Unbound)];
    triggers.extend(MOUSE.iter().map(|button| ("Mouse (5 Buttons)", InputTrigger::Mouse(*button))));
    for (category, keys) in [("Letters A–Z", LETTERS), ("Digits 0–9", DIGITS), ("Navigation & Editing", NAV), ("Function Keys F1–F12", FUNCTION), ("Modifiers", MODIFIERS)] {
        triggers.extend(keys.iter().map(|key| (category, InputTrigger::Key(*key))));
    }
    triggers.extend(InputTrigger::gamepad_triggers().map(|trigger| ("Gamepad", trigger)));
    let query = query.trim().to_lowercase();
    triggers.into_iter().enumerate().filter_map(|(index, (category, trigger))| {
        let name = if trigger == InputTrigger::Unbound { "Unbound (Clear)".into() } else { trigger_label(trigger) };
        let matches = name.to_lowercase().contains(&query) || format!("{trigger:?}").to_lowercase().contains(&query) || category.to_lowercase().contains(&query);
        matches.then_some(OptionItem { index, category, trigger, name })
    }).collect()
}

pub(super) fn prefix(mods: ModifierMask) -> String {
    [(mods.ctrl, "Ctrl + "), (mods.shift, "Shift + "), (mods.alt, "Alt + ")].into_iter().filter_map(|(set, label)| set.then_some(label)).collect()
}

pub(super) fn label(binding: InputBinding) -> String {
    format!("{}{}", prefix(binding.modifiers), trigger_label(binding.trigger))
}

fn trigger_label(trigger: InputTrigger) -> String {
    let key = match trigger {
        InputTrigger::Unbound => return "Unbound".into(),
        InputTrigger::Mouse(button) => return format!("Mouse {button:?}"),
        InputTrigger::Key(key) => key,
        trigger => return InputBinding::new(trigger).label(),
    };
    match key {
        K::ArrowUp => "Up Arrow",
        K::ArrowDown => "Down Arrow",
        K::ArrowLeft => "Left Arrow",
        K::ArrowRight => "Right Arrow",
        K::ShiftLeft => "Left Shift",
        K::ShiftRight => "Right Shift",
        K::ControlLeft => "Left Ctrl",
        K::ControlRight => "Right Ctrl",
        K::AltLeft => "Left Alt",
        K::AltRight => "Right Alt",
        K::NumpadEnter => "Numpad Enter",
        _ => return format!("{key:?}").trim_start_matches("Digit").into(),
    }.into()
}

pub(super) fn host_key(binding: InputBinding) -> bool {
    let ModifierMask { ctrl, shift, alt } = binding.modifiers;
    match binding.trigger {
        InputTrigger::Key(K::P | K::Digit1 | K::Digit2 | K::Digit3 | K::Digit4 | K::Digit5 | K::Digit8) => ctrl && !shift && !alt,
        InputTrigger::Key(K::Space) => shift && !ctrl && !alt,
        _ => false,
    }
}

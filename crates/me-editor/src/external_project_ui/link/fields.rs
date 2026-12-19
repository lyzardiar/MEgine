use super::super::{Effect, State};
use winit::keyboard::KeyCode;

const FIELDS: &[&str] = &[
    "LinkField_name",
    "LinkField_pos_x",
    "LinkField_pos_y",
    "LinkField_pos_z",
    "LinkField_rot_x",
    "LinkField_rot_y",
    "LinkField_rot_z",
    "LinkField_scale_x",
    "LinkField_scale_y",
    "LinkField_scale_z",
    "LinkField_width",
    "LinkField_height",
    "LinkField_anchor_x",
    "LinkField_anchor_y",
    "LinkField_color",
    "LinkField_text",
    "LinkField_font_size",
];

impl State {
    pub(in crate::external_project_ui) fn link_field(&self) -> Option<&'static str> {
        if !self.active() || self.dialog.is_some() || !self.editing_link() || self.link_busy() {
            return None;
        }
        let id = FIELDS.iter().copied().find(|id| *id == self.focus)?;
        self.link
            .as_ref()?
            .form
            .as_ref()?
            .value(&id["LinkField_".len()..])?;
        Some(id)
    }
    pub(in crate::external_project_ui) fn reset_link_caret(&mut self) {
        let Some(id) = self.link_field() else {
            return;
        };
        let link = self.link.as_mut().unwrap();
        let value = link
            .form
            .as_ref()
            .unwrap()
            .value(&id["LinkField_".len()..])
            .unwrap();
        link.caret.reset(value, true);
    }
    pub(super) fn select_link_field(&mut self, name: &str) {
        if name == "LinkField_active" {
            if let Some(form) = self.link.as_mut().and_then(|l| l.form.as_mut()) {
                form.set("active", (form.value("active") != Some("true")).to_string());
            }
        } else {
            self.focus(name);
        }
    }
    pub(in crate::external_project_ui) fn link_text(&mut self, text: &str) -> bool {
        let Some(id) = self.link_field() else {
            return false;
        };
        let key = &id["LinkField_".len()..];
        let link = self.link.as_mut().unwrap();
        let form = link.form.as_mut().unwrap();
        let mut value = form.value(key).unwrap().to_owned();
        let filtered = text
            .chars()
            .filter(|c| !c.is_control() || key == "text" && matches!(c, '\r' | '\n' | '\t'))
            .collect::<String>();
        if !filtered.is_empty() {
            link.caret.insert(&mut value, &filtered);
            form.set(key, value);
        }
        self.ime_preedit.clear();
        true
    }
    pub(in crate::external_project_ui) fn link_key(
        &mut self,
        code: Option<KeyCode>,
        ctrl: bool,
        shift: bool,
        repeat: bool,
    ) -> bool {
        use KeyCode::*;
        if ctrl && !shift && code == Some(KeyP) && self.opening_creator() {
            if !repeat {
                self.link_command("LinkQueuePlay");
            }
            return true;
        }
        if self.link.is_none() || self.dialog.is_some() {
            return false;
        }
        let Some(code) = code else { return false };
        if ctrl {
            let command = match code {
                KeyS => Some("LinkSave"),
                KeyZ if self.link.as_ref().is_some_and(|l| l.dirty()) => Some("LinkRevert"),
                KeyZ if !shift => Some("LinkUndo"),
                KeyZ | KeyY => Some("LinkRedo"),
                KeyP if shift => Some("LinkPlayCurrent"),
                KeyP => Some("LinkPlay"),
                Period if !shift => Some("LinkStop"),
                _ => None,
            };
            if let Some(name) = command {
                if !repeat {
                    self.focus(name);
                    self.link_command(name);
                }
                return true;
            }
        }
        let Some(id) = self.link_field() else {
            return false;
        };
        if code == Escape {
            self.focus("LinkRevert");
            return true;
        }
        let key = &id["LinkField_".len()..];
        if matches!(code, Enter | NumpadEnter) {
            if shift && key == "text" {
                self.link_text("\n");
            } else if !repeat {
                self.focus("LinkApply");
                self.link_command("LinkApply");
            }
            return true;
        }
        let link = self.link.as_mut().unwrap();
        let form = link.form.as_mut().unwrap();
        let mut value = form.value(key).unwrap().to_owned();
        if ctrl && matches!(code, KeyC | KeyX) {
            let selected = link.caret.selected(&value);
            if !selected.is_empty() {
                self.effect = Some(Effect::Copy(selected.to_owned()));
                if code == KeyX {
                    link.caret.insert(&mut value, "");
                    form.set(key, value);
                }
            }
            return true;
        }
        if link.caret.key(&mut value, code, shift, ctrl) {
            form.set(key, value);
            return true;
        }
        false
    }
}

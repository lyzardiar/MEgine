use me_ui::text_edit::{TextEdit, TextMove};
use serde_json::{Number, Value, json};
use std::ops::Range;
use winit::keyboard::KeyCode;

// Keep edited values in Creator's practical numeric range without rounding the
// values returned by an inspection or resending untouched vector components.
pub(super) const MAX_MAGNITUDE: f64 = 1e12;

#[derive(Clone, Copy)]
enum Kind {
    Name,
    Active,
    Coordinate,
    Size,
    Color,
    Text,
    FontSize,
}

impl Kind {
    fn optional(self) -> bool {
        matches!(self, Self::Size | Self::Color | Self::Text | Self::FontSize)
    }

    fn read(self, field: &str, value: &Value) -> Result<String, String> {
        match self {
            Self::Name | Self::Text => value.as_str().map(str::to_owned),
            Self::Active => value.as_bool().map(|value| value.to_string()),
            Self::Color => value
                .as_str()
                .filter(|hex| hex.len() == 8 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_ascii_uppercase),
            Self::Coordinate | Self::Size | Self::FontSize => {
                value.as_number().map(Number::to_string)
            }
        }
        .ok_or_else(|| format!("Invalid inspected value for {field}."))
    }

    fn parse(self, field: &str, input: &str, original: &str) -> Result<Value, String> {
        match self {
            Self::Name => {
                if input.trim().is_empty() || input.contains(['/', '\r', '\n', '\0']) {
                    return Err(
                        "Node name must be nonempty and contain no slash, line break, or NUL."
                            .into(),
                    );
                }
                Ok(json!(input))
            }
            Self::Text => {
                if input.contains('\0') {
                    return Err("Label text must not contain NUL.".into());
                }
                Ok(json!(input))
            }
            Self::Active => match input {
                "true" => Ok(json!(true)),
                "false" => Ok(json!(false)),
                _ => Err("Active must be true or false.".into()),
            },
            Self::Color => {
                let hex = input.strip_prefix('#').unwrap_or(input);
                if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("Color must contain six or eight hexadecimal digits, with an optional # prefix.".into());
                }
                let mut color = hex.to_ascii_uppercase();
                if color.len() == 6 {
                    // Inspection always supplies an eight-digit RRGGBBAA value.
                    color.push_str(&original[6..]);
                }
                Ok(json!(color))
            }
            Self::Coordinate | Self::Size | Self::FontSize => {
                let value: f64 = input
                    .trim()
                    .parse()
                    .map_err(|_| format!("{field} must be a number."))?;
                if !value.is_finite() || value.abs() > MAX_MAGNITUDE {
                    return Err(format!(
                        "{field} must be finite with magnitude at most {MAX_MAGNITUDE}."
                    ));
                }
                if matches!(self, Self::Size) && value < 0.0 {
                    return Err(format!("{field} must be nonnegative."));
                }
                if matches!(self, Self::FontSize) && value <= 0.0 {
                    return Err("Font size must be positive.".into());
                }
                Number::from_f64(value)
                    .map(Value::Number)
                    .ok_or_else(|| format!("{field} must be finite."))
            }
        }
    }
}

// Form key, Creator property, optional component of a vector, and value kind.
const FIELDS: &[(&str, &str, Option<&str>, Kind)] = &[
    ("name", "name", None, Kind::Name),
    ("active", "active", None, Kind::Active),
    ("pos_x", "position", Some("x"), Kind::Coordinate),
    ("pos_y", "position", Some("y"), Kind::Coordinate),
    ("pos_z", "position", Some("z"), Kind::Coordinate),
    ("rot_x", "rotation", Some("x"), Kind::Coordinate),
    ("rot_y", "rotation", Some("y"), Kind::Coordinate),
    ("rot_z", "rotation", Some("z"), Kind::Coordinate),
    ("scale_x", "scale", Some("x"), Kind::Coordinate),
    ("scale_y", "scale", Some("y"), Kind::Coordinate),
    ("scale_z", "scale", Some("z"), Kind::Coordinate),
    ("width", "size", Some("width"), Kind::Size),
    ("height", "size", Some("height"), Kind::Size),
    ("anchor_x", "anchor", Some("x"), Kind::Coordinate),
    ("anchor_y", "anchor", Some("y"), Kind::Coordinate),
    ("color", "color", None, Kind::Color),
    ("text", "text", None, Kind::Text),
    ("font_size", "fontSize", None, Kind::FontSize),
];

struct Field {
    key: &'static str,
    property: &'static str,
    axis: Option<&'static str>,
    kind: Kind,
    original: String,
    current: String,
}

pub(in crate::external_project_ui) struct Form {
    pub path: String,
    pub uuid: String,
    pub file_id: Option<String>,
    pub precondition: String,
    fields: Vec<Field>,
}

impl Form {
    pub fn from_inspection(value: &Value) -> Result<Self, String> {
        let required_string = |value: &Value, name: &str| {
            value[name]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| format!("Missing or invalid Creator inspection {name}."))
        };
        let path = required_string(value, "path")?;
        let precondition = required_string(value, "precondition")?;
        let node = value
            .get("node")
            .filter(|node| node.is_object())
            .ok_or("Missing Creator inspection node.")?;
        let uuid = required_string(node, "uuid")?;
        let file_id = value["fileId"]
            .as_str()
            .filter(|id| !id.is_empty())
            .map(str::to_owned);

        let mut fields = Vec::new();
        for &(key, property, axis, kind) in FIELDS {
            let mut inspected = node.get(property).filter(|value| !value.is_null());
            if let Some(axis) = axis {
                // Creator omits unsupported vector properties entirely. A
                // present transform or anchor must have all its components.
                let Some(vector) = inspected else {
                    continue;
                };
                if !vector.is_object() {
                    return Err(format!("Invalid inspected value for {property}."));
                }
                inspected = vector.get(axis);
            }
            let Some(inspected) = inspected.filter(|value| !value.is_null()) else {
                if kind.optional() {
                    continue;
                }
                return Err(format!("Missing inspected value for {key}."));
            };
            let original = kind.read(key, inspected)?;
            fields.push(Field {
                key,
                property,
                axis,
                kind,
                current: original.clone(),
                original,
            });
        }
        Ok(Self {
            path,
            uuid,
            file_id,
            precondition,
            fields,
        })
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|field| field.key == key)
            .map(|field| field.current.as_str())
    }

    pub fn color_preview(&self) -> Option<u32> {
        let field = self.fields.iter().find(|field| field.key == "color")?;
        let rgba = field
            .kind
            .parse("color", &field.current, &field.original)
            .ok()?;
        u32::from_str_radix(rgba.as_str()?, 16).ok()
    }

    pub fn set(&mut self, key: &str, value: String) {
        if let Some(field) = self.fields.iter_mut().find(|field| field.key == key) {
            field.current = value;
        }
    }

    pub fn dirty(&self) -> bool {
        self.fields
            .iter()
            .any(|field| field.current != field.original)
    }

    pub fn revert(&mut self) {
        for field in &mut self.fields {
            field.current.clone_from(&field.original);
        }
    }

    pub fn patch(&self) -> Result<Value, String> {
        let mut edits = json!({});
        for field in self
            .fields
            .iter()
            .filter(|field| field.current != field.original)
        {
            let label = field.key.replace('_', " ");
            let edited = field.kind.parse(&label, &field.current, &field.original)?;
            if let Some(axis) = field.axis {
                edits[field.property][axis] = edited;
            } else {
                edits[field.property] = edited;
            }
        }
        Ok(edits)
    }
}

#[derive(Default)]
pub(in crate::external_project_ui) struct Caret {
    edit: TextEdit,
}

impl Caret {
    pub fn reset(&mut self, value: &str, select_all: bool) {
        self.edit = TextEdit::new(value.chars().count());
        if select_all {
            self.edit.select_all(value);
        }
    }

    pub fn insert(&mut self, value: &mut String, text: &str) {
        let selection = self.selection_bytes(value);
        let next = value[..selection.start].chars().count() + text.chars().count();
        // Creator owns field validation. Preserve pasted and committed label
        // text verbatim, including line endings and an empty replacement.
        value.replace_range(selection, text);
        self.edit.move_to(value, next, false);
    }

    pub fn key(&mut self, value: &mut String, code: KeyCode, shift: bool, ctrl: bool) -> bool {
        match code {
            KeyCode::KeyA if ctrl => self.edit.select_all(value),
            KeyCode::ArrowLeft => self.edit.move_caret(value, TextMove::Left, shift),
            KeyCode::ArrowRight => self.edit.move_caret(value, TextMove::Right, shift),
            KeyCode::Home => self.edit.move_to(value, 0, shift),
            KeyCode::End => self.edit.move_to(value, value.chars().count(), shift),
            KeyCode::Backspace | KeyCode::Delete => {
                self.edit
                    .delete(value, code == KeyCode::Backspace, Default::default());
            }
            _ => return false,
        }
        true
    }

    fn selection_bytes(&self, value: &str) -> Range<usize> {
        let selection = self.edit.selection();
        let byte_at = |index| {
            value
                .char_indices()
                .nth(index)
                .map_or(value.len(), |(byte, _)| byte)
        };
        byte_at(selection.start)..byte_at(selection.end)
    }

    pub fn selected<'a>(&self, value: &'a str) -> &'a str {
        &value[self.selection_bytes(value)]
    }

    // Return the UTF-8 boundary following the active edge. A literal "|" or
    // bracket in the text must not be confused with a cursor marker.
    pub fn marked_text(&self, value: &str, preedit: &str) -> (String, usize) {
        let selection = self.selection_bytes(value);
        let prefix = &value[..selection.start];
        let suffix = &value[selection.end..];
        if !preedit.is_empty() {
            (
                format!("{prefix}[{preedit}]|{suffix}"),
                prefix.len() + preedit.len() + 3,
            )
        } else if selection.is_empty() {
            (format!("{prefix}|{suffix}"), prefix.len() + 1)
        } else {
            let active = if self.edit.caret() == self.edit.selection().start {
                prefix.len() + 1
            } else {
                selection.end + 2
            };
            (format!("{prefix}[{}]{suffix}", &value[selection]), active)
        }
    }

    #[cfg(test)]
    fn display(&self, value: &str, preedit: &str) -> String {
        self.marked_text(value, preedit).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_cursor_edge_with_unicode_punctuation_and_composition() {
        let mut caret = Caret::default();
        let mut value = String::from("长|文本[一]\r\n最后一行");
        caret.reset(&value, false);
        caret.key(&mut value, KeyCode::Home, false, false);
        let (s, at) = caret.marked_text(&value, "");
        assert_eq!(&s[..at], "|");
        caret.key(&mut value, KeyCode::ArrowRight, false, false);
        let (s, at) = caret.marked_text(&value, "输入");
        assert_eq!(&s[..at], "长[输入]|");
        caret.key(&mut value, KeyCode::ArrowLeft, true, false);
        let (s, at) = caret.marked_text(&value, "");
        assert_eq!(&s[..at], "[");
        assert!(s[at..].starts_with("长]|文本"));
    }

    fn inspection() -> Value {
        json!({
            "path": "assets/Scenes/Main.scene",
            "uuid": "document-id",
            "dirty": false,
            "precondition": "inspection-id",
            "node": {
                "uuid": "node-id",
                "name": "Title",
                "active": true,
                "position": {"x": 0.12345678901234567, "y": 2.5, "z": 3},
                "rotation": {"x": 0.12345678901234567, "y": -10.1, "z": 42.5},
                "scale": {"x": 1, "y": 1.1234567890123457, "z": 1},
                "size": {"width": 320, "height": 128},
                "anchor": {"x": 0.5, "y": 0.12345678901234567},
                "color": "ABCDEF7F",
                "text": "Hello\nworld",
                "fontSize": 32
            }
        })
    }

    #[test]
    fn reads_node_identity_and_preserves_unedited_numeric_precision() {
        let inspection = inspection();
        let form = Form::from_inspection(&inspection).unwrap();
        assert_eq!(form.path, "assets/Scenes/Main.scene");
        assert_eq!(form.uuid, "node-id");
        assert_eq!(form.file_id, None);
        assert_eq!(form.precondition, "inspection-id");
        assert_eq!(form.value("name"), Some("Title"));
        assert_eq!(form.value("active"), Some("true"));
        assert_eq!(form.value("text"), Some("Hello\nworld"));
        let expected = inspection["node"]["position"]["x"].to_string();
        assert_eq!(form.value("pos_x"), Some(expected.as_str()));
        let expected = inspection["node"]["scale"]["y"].to_string();
        assert_eq!(form.value("scale_y"), Some(expected.as_str()));
        assert!(!form.dirty());
        assert_eq!(form.patch().unwrap(), json!({}));
        let mut prefab = inspection;
        prefab["fileId"] = json!("prefab-file-id");
        assert_eq!(
            Form::from_inspection(&prefab).unwrap().file_id.as_deref(),
            Some("prefab-file-id")
        );
    }

    #[test]
    fn patches_only_edited_properties_and_axes_and_reverts() {
        let mut form = Form::from_inspection(&inspection()).unwrap();
        for (key, value) in [
            ("name", "New Title"),
            ("active", "false"),
            ("pos_y", "-7.25"),
            ("scale_z", "0"),
            ("width", "640"),
            ("height", "0"),
            ("text", ""),
            ("font_size", "18.5"),
        ] {
            form.set(key, value.into());
        }
        assert!(form.dirty());
        assert_eq!(
            form.patch().unwrap(),
            json!({
                "name": "New Title", "active": false,
                "position": {"y": -7.25}, "scale": {"z": 0.0},
                "size": {"width": 640.0, "height": 0.0}, "text": "", "fontSize": 18.5,
            })
        );
        form.set("text", "多行\nLabel\r\n text".into());
        assert_eq!(form.patch().unwrap()["text"], "多行\nLabel\r\n text");
        form.revert();
        assert_eq!(form.value("text"), Some("Hello\nworld"));
        assert!(!form.dirty());
        assert_eq!(form.patch().unwrap(), json!({}));
    }

    #[test]
    fn omitted_optional_properties_cannot_be_edited() {
        let mut inspection = inspection();
        let node = inspection["node"].as_object_mut().unwrap();
        node.remove("size");
        node.remove("text");
        node.remove("rotation");
        node.remove("anchor");
        node.remove("color");
        node.insert("fontSize".into(), Value::Null);
        let mut form = Form::from_inspection(&inspection).unwrap();
        for key in [
            "width",
            "height",
            "text",
            "font_size",
            "rot_x",
            "rot_y",
            "rot_z",
            "anchor_x",
            "anchor_y",
            "color",
            "unknown",
        ] {
            assert_eq!(form.value(key), None);
            form.set(key, "5".into());
        }
        assert!(!form.dirty());
        assert_eq!(form.patch().unwrap(), json!({}));
    }

    #[test]
    fn scene_root_can_omit_both_transform_vectors() {
        let mut inspection = inspection();
        inspection["node"] = json!({"uuid": "root", "name": "Scene", "active": true});
        let mut form = Form::from_inspection(&inspection).unwrap();
        for key in [
            "pos_x", "pos_y", "pos_z", "rot_x", "rot_y", "rot_z", "scale_x", "scale_y", "scale_z",
            "anchor_x", "anchor_y", "color",
        ] {
            assert_eq!(form.value(key), None);
            form.set(key, "100".into());
        }
        assert!(!form.dirty());
        form.set("name", "New Scene".into());
        assert_eq!(form.patch().unwrap(), json!({"name": "New Scene"}));
    }

    #[test]
    fn invalid_input_cannot_be_patched() {
        let mut form = Form::from_inspection(&inspection()).unwrap();
        for (key, value) in [
            ("name", "  "),
            ("name", "node/name"),
            ("name", "node\r\nname"),
            ("name", "node\0name"),
            ("active", "1"),
            ("pos_x", "not a number"),
            ("pos_x", "NaN"),
            ("pos_x", "inf"),
            ("pos_x", "-1e20"),
            ("scale_x", "1e20"),
            ("rot_x", "inf"),
            ("anchor_x", "NaN"),
            ("color", ""),
            ("color", "0xABCDEF"),
            ("color", "##ABCDEF"),
            ("color", "#ABCDEF0"),
            ("color", "ABCZEF"),
            ("color", "ABCDEF7F "),
            ("color", "＃ＡＢＣＤＥＦ"),
            ("width", "-1"),
            ("font_size", "0"),
            ("text", "abc\0def"),
        ] {
            form.set(key, value.into());
            assert!(form.dirty());
            assert!(form.patch().is_err(), "{key}: {value}");
            form.revert();
        }
    }

    #[test]
    fn rejects_incomplete_or_malformed_inspections() {
        let mut value = inspection();
        value["precondition"] = Value::Null;
        assert!(Form::from_inspection(&value).is_err());

        let mut value = inspection();
        value["node"]["active"] = json!("true");
        assert!(Form::from_inspection(&value).is_err());

        let mut value = inspection();
        value["node"]["scale"].as_object_mut().unwrap().remove("z");
        assert!(Form::from_inspection(&value).is_err());

        let mut value = inspection();
        value["node"]["position"]["y"] = Value::Null;
        assert!(Form::from_inspection(&value).is_err());

        let mut value = inspection();
        value["node"]["rotation"]["z"] = Value::Null;
        assert!(Form::from_inspection(&value).is_err());

        let mut value = inspection();
        value["node"]["anchor"].as_object_mut().unwrap().remove("y");
        assert!(Form::from_inspection(&value).is_err());

        let mut value = inspection();
        value["node"]["color"] = json!("ABCDEF");
        assert!(Form::from_inspection(&value).is_err());
    }

    #[test]
    fn rotation_and_anchor_patch_only_edited_axes() {
        let inspection = inspection();
        let mut form = Form::from_inspection(&inspection).unwrap();
        let rotation = inspection["node"]["rotation"]["x"].to_string();
        let anchor = inspection["node"]["anchor"]["y"].to_string();
        assert_eq!(form.value("rot_x"), Some(rotation.as_str()));
        assert_eq!(form.value("anchor_y"), Some(anchor.as_str()));
        form.set("rot_z", "-45.125".into());
        form.set("anchor_x", "1.25".into());
        assert_eq!(
            form.patch().unwrap(),
            json!({"rotation": {"z": -45.125}, "anchor": {"x": 1.25}})
        );
        assert_eq!(form.value("rot_x"), Some(rotation.as_str()));
        assert_eq!(form.value("anchor_y"), Some(anchor.as_str()));
        form.revert();
        assert!(!form.dirty());
    }

    #[test]
    fn color_patches_uppercase_and_preserves_original_alpha_for_rgb_input() {
        let mut form = Form::from_inspection(&inspection()).unwrap();
        assert_eq!(form.value("color"), Some("ABCDEF7F"));
        for (input, expected) in [
            ("#fF0000", "FF00007F"),
            ("c0ffee", "C0FFEE7F"),
            ("#fF000020", "FF000020"),
            ("00aaff00", "00AAFF00"),
            ("a1b2c3", "A1B2C37F"),
        ] {
            form.set("color", input.into());
            assert_eq!(form.patch().unwrap(), json!({"color": expected}));
            assert_eq!(form.color_preview(), u32::from_str_radix(expected, 16).ok());
        }
        form.revert();
        assert_eq!(form.value("color"), Some("ABCDEF7F"));
        assert!(!form.dirty());
    }

    #[test]
    fn new_properties_support_selection_and_committed_input() {
        let mut form = Form::from_inspection(&inspection()).unwrap();
        let mut caret = Caret::default();
        for (key, preedit) in [("rot_y", "-90"), ("anchor_y", "0.75"), ("color", "#ff00ff")] {
            let mut value = form.value(key).unwrap().to_owned();
            caret.reset(&value, true);
            let (marked, at) = caret.marked_text(&value, preedit);
            assert_eq!(&marked[..at], format!("[{preedit}]|"));
            caret.insert(&mut value, preedit);
            form.set(key, value);
        }
        assert_eq!(
            form.patch().unwrap(),
            json!({"rotation": {"y": -90.0}, "anchor": {"y": 0.75}, "color": "FF00FF7F"})
        );
    }

    #[test]
    fn caret_navigates_and_replaces_a_chinese_selection() {
        let mut caret = Caret::default();
        let mut value = String::from("你好!🌲");
        caret.reset(&value, false);
        assert_eq!(caret.display(&value, ""), "你好!🌲|");
        assert!(caret.key(&mut value, KeyCode::ArrowLeft, false, false));
        assert_eq!(caret.display(&value, ""), "你好!|🌲");
        assert!(caret.key(&mut value, KeyCode::ArrowLeft, true, false));
        assert!(caret.key(&mut value, KeyCode::ArrowLeft, true, false));
        assert_eq!(caret.selected(&value), "好!");
        assert_eq!(caret.display(&value, ""), "你[好!]🌲");
        assert_eq!(caret.display(&value, "世界"), "你[世界]|🌲");
        assert_eq!(value, "你好!🌲");
        caret.insert(&mut value, "世界");
        assert_eq!(value, "你世界🌲");
        assert_eq!(caret.display(&value, ""), "你世界|🌲");
        assert!(caret.key(&mut value, KeyCode::Backspace, false, false));
        assert_eq!(value, "你世🌲");
        assert!(caret.key(&mut value, KeyCode::Delete, false, false));
        assert_eq!(value, "你世");
    }

    #[test]
    fn caret_handles_field_boundaries_selection_and_clipboard_replacement() {
        let mut caret = Caret::default();
        let mut value = String::from("首行\n尾行");
        caret.reset(&value, true);
        assert_eq!(caret.selected(&value), value);
        assert!(caret.key(&mut value, KeyCode::ArrowLeft, false, false));
        assert_eq!(caret.display(&value, ""), "|首行\n尾行");
        assert!(caret.key(&mut value, KeyCode::End, true, false));
        assert_eq!(caret.selected(&value), value);
        assert!(caret.key(&mut value, KeyCode::ArrowRight, false, false));
        assert_eq!(caret.display(&value, ""), "首行\n尾行|");
        assert!(caret.key(&mut value, KeyCode::Home, false, false));
        assert!(caret.key(&mut value, KeyCode::Backspace, false, false));
        assert_eq!(value, "首行\n尾行");
        assert!(caret.key(&mut value, KeyCode::KeyA, false, true));
        assert_eq!(caret.selected(&value), value);
        for code in [KeyCode::KeyC, KeyCode::KeyV, KeyCode::KeyX] {
            assert!(!caret.key(&mut value, code, false, true));
        }
        caret.insert(&mut value, "");
        assert_eq!(value, "");
        let pasted = "字符\r\n\t".repeat(2000);
        caret.insert(&mut value, &pasted);
        assert_eq!(value, pasted);
        assert_eq!(caret.selected(&value), "");
    }
}

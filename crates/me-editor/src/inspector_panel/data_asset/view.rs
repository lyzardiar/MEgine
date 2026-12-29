use super::*;
use crate::{kit, theme_ext::pk};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

struct Panel<'a> {
    tree: &'a mut UiTree,
    state: &'a EditorState,
    body: UiNodeId,
    width: f32,
    editable: bool,
}

impl Panel<'_> {
    fn line(&mut self, id: &str, label: &str, color: [f32; 4]) {
        let label = kit::text(self.tree, id, label, 12.0, color, FontKind::Sans, Some(self.width));
        self.tree.add_child(self.body, label);
    }

    fn detail(&mut self, id: &str, label: &str, color: [f32; 4]) {
        crate::inspector_panel::script::wrapped(self.tree, self.body, id, label, color, self.width - 2.0);
    }

    fn row(&mut self, id: &str) -> UiNodeId {
        let row = kit::row(self.tree, id, 24.0, 4.0, [0.0; 2]);
        self.tree.add_child(self.body, row);
        row
    }

    fn button(&mut self, row: UiNodeId, id: &str, label: &str, width: f32, enabled: bool, active: bool) -> UiNodeId {
        let enabled = self.editable && enabled;
        let disabled;
        let id = if enabled { id } else { disabled = format!("{id}::disabled"); &disabled };
        let button = kit::text_btn(self.tree, self.state, id, None, label, false, 24.0, true, active && enabled, if enabled { pk::TEXT } else { pk::MUTED });
        let style = &mut self.tree.get_mut(button).unwrap().style;
        style.width = Some(width);
        style.clip_children = true;
        self.tree.add_child(row, button);
        button
    }

    fn input(&mut self, row: UiNodeId, target: Target, path: &Path, label: &str, value: &str, width: f32) {
        let id = target.id();
        let focus = self.state.script_ui.data_asset.focus.as_ref().filter(|edit| edit.path == path && edit.target == target && active(self.state));
        let button = if let Some(focus) = focus {
            let button = self.tree.spawn(&id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
                direction: FlexDir::Row, align_items: Some(Align::Center), width: Some(width), height: Some(24.0), flex_shrink: 0.0,
                pad: Some([8.0, 0.0, 6.0, 0.0]), corner_radius: 3.0, border_width: 1.0, border_color: pk::PINK, fill_color: pk::INPUT,
                clip_children: true, ..Default::default()
            });
            let display = focus.edit.display(value, Default::default(), true);
            let line = kit::editable_line(self.tree, &focus.line_id(), label, &display, (width - 16.0).max(1.0), &focus.scroll, true);
            self.tree.get_mut(line).unwrap().style.hit_test_transparent = true;
            self.tree.add_child(button, line);
            self.tree.add_child(row, button);
            button
        } else {
            let text = if value.is_empty() { label.into() } else { value.chars().take(128).collect::<String>() };
            self.button(row, &id, &text, width, true, false)
        };
        self.tree.get_mut(button).unwrap().accessible_label = Some(format!("{label}: {value}"));
    }

    fn fields(&mut self, path: &Path, form: &Form) {
        self.line("DataAssetSchemaLabel", "Schema", pk::TEXT);
        self.input(self.body, Target::Schema, path, "Schema name", &form.schema, self.width);
        self.line("DataAssetFieldsLabel", "Fields", pk::TEXT);
        let wide = self.width >= 270.0;
        let kind_width = 62.0;
        let remove_width = 64.0;
        for (index, field) in form.fields.iter().enumerate() {
            let kind = TYPES.iter().find(|(kind, _)| *kind == field.kind).unwrap().1;
            let row = self.row(&format!("DataAssetFieldRow_{index}"));
            let name_width = if wide { (self.width - kind_width - remove_width - 12.0) * 0.5 } else { self.width - remove_width - 4.0 };
            self.input(row, Target::Name(index), path, "Field name", &field.name, name_width);
            let value_row = if wide { row } else {
                self.button(row, &format!("DataAssetFieldRemove_{index}"), "Remove", remove_width, form.fields.len() > 1, false);
                self.row(&format!("DataAssetValueRow_{index}"))
            };
            let menu = self.editable && self.state.script_ui.data_asset.kind_menu.as_ref().is_some_and(|(owner, field)| owner == path && *field == index);
            self.button(value_row, &format!("DataAssetFieldKind_{index}"), kind, kind_width, true, menu);
            let value_width = if wide { name_width } else { self.width - kind_width - 4.0 };
            if field.kind == DataKind::Bool {
                self.button(value_row, &format!("DataAssetFieldBool_{index}"), &field.value, value_width, true, field.value == "true");
            } else {
                self.input(value_row, Target::Value(index), path, "Value", &field.value, value_width);
            }
            if wide { self.button(row, &format!("DataAssetFieldRemove_{index}"), "Remove", remove_width, form.fields.len() > 1, false); }
            if menu {
                let options = self.row(&format!("DataAssetTypeOptions_{index}"));
                for (choice, label) in TYPES {
                    self.button(options, &format!("DataAssetFieldType_{index}_{label}"), label, (self.width - 12.0) * 0.25, true, choice == field.kind);
                }
            }
        }
        self.button(self.body, "DataAssetAdd", "Add Field", self.width, form.fields.len() < MAX_FIELDS, false);
    }
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, w: f32, h: f32) -> UiNodeId {
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(h), fill_color: crate::inspector_style::SURFACE, clip_children: true, ..Default::default()
    });
    let width = (w - 16.0).max(1.0);
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([8.0, 8.0 - state.insp_scroll.max(0.0)]), width: Some(width), direction: FlexDir::Column, gap: 4.0, ..Default::default()
    });
    tree.add_child(body, content);
    let editable = !state.is_playing && selected(state) == Some(path);
    let mut panel = Panel { tree, state, body: content, width, editable };
    let editor = &state.script_ui.data_asset;
    let disk = current(state, path);
    let draft = editor.drafts.get(path);
    let dirty = draft.is_some_and(|draft| draft.form != draft.base.form);
    let discard = editor.reload.as_deref() == Some(path) && dirty;
    panel.line(&owner_marker(state, path), "Data Asset", pk::HI);
    panel.detail("DataAssetPath", &state.rel_path(path), pk::MUTED);
    if state.is_playing { panel.line("DataAssetReadOnly", "Read-only while playing", pk::MUTED); }
    let actions = panel.row("DataAssetActions");
    panel.button(actions, "DataAssetSave", "Save", 56.0, dirty, false);
    panel.button(actions, "DataAssetReload", if discard { "Discard & Reload" } else { "Reload" }, width - 60.0, true, discard);
    if dirty {
        panel.line("DataAssetDirty", "Unsaved changes", pk::PINK);
        if draft.is_some_and(|draft| disk.as_ref().map_or(true, |disk| !Rc::ptr_eq(&draft.base, disk) && !same_revision(&draft.base, disk))) {
            panel.detail("DataAssetConflict", "The file or its metadata changed. Reload to accept the disk version.", pk::ERR);
        }
    }
    if let Some((_, message, error)) = editor.notice.as_ref().filter(|(owner, ..)| owner == path) {
        panel.detail("DataAssetNotice", message, if *error { pk::ERR } else { pk::TEXT });
    }
    if let Some(form) = draft.map(|draft| &draft.form).or_else(|| disk.as_ref().ok().map(|revision| &revision.form)) {
        panel.fields(path, form);
    } else if let Err(error) = &disk {
        panel.detail("DataAssetLoadError", error, pk::ERR);
    }
    body
}

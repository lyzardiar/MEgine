use super::*;

pub(super) fn toolbar(
    ui: &mut Ui<'_>,
    bar: UiNodeId,
    width: f32,
    name: &str,
    root_text: &str,
    stale: bool,
    busy: bool,
) {
    let state = &ui.state.external_projects;
    let link = state.link.as_ref().unwrap();
    let compact = width < 1050.;
    let label = if link.connected {
        "Creator 3.8.5"
    } else {
        "Creator Link"
    };
    let title = format!("{}   ·   {label}", name);
    let title_w = (width * 0.26).min(360.);
    ui.label(
        bar,
        "ExternalTitle",
        title,
        [12., 4., title_w - 16., 24.],
        pk::HI,
        13.,
    );
    let badge = if link.dirty() {
        "Draft"
    } else if link.remote_dirty {
        "Unsaved"
    } else if link.connected {
        "Linked"
    } else {
        "Offline"
    };
    let warning = link.dirty() || link.remote_dirty || !link.connected;
    ui.label(
        bar,
        "LinkState",
        badge,
        [title_w, 4., 68., 24.],
        if warning { pk::WARN } else { pk::INFO },
        12.,
    );
    let room = if compact { 155. } else { 262. };
    let status = if link.play_queued() {
        "Play queued · waiting for Creator and layout…".into()
    } else if busy {
        state
            .registry
            .scan_status()
            .unwrap_or_else(|| "Syncing layout…".into())
    } else if stale {
        "Snapshot out of date · Refresh".to_owned()
    } else if let Some(message) = &state.notice {
        message.clone()
    } else {
        link.status.clone()
    };
    ui.copy_values_status(
        bar,
        &status,
        [title_w + 70., 3., width - title_w - 74. - room, 25.],
        link.error || stale,
    );
    ui.copy_path(
        bar,
        "ExternalRootPath",
        "",
        root_text,
        [width - room, 3., room - 6., 25.],
        false,
    );
    let mut x = 8.;
    let y = 33.;
    let entry = Path::new(&link.entry)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let running = link.game_running();
    let verb = if running { "Restart" } else { "Play" };
    let play_w = if compact { 65. } else { 148. };
    if link.startup_play_available() || !(state.link_busy() || busy) {
        let play = ui.button(
            bar,
            "LinkPlay",
            if compact {
                verb.to_string()
            } else {
                format!("{verb}   {entry}")
            },
            [x, y, play_w, 27.],
            true,
        );
        if let Some(node) = ui.tree.get_mut(play) {
            node.accessible_label = Some(format!("{verb} {} (Ctrl+P)", link.entry));
        }
    } else {
        ui.label(
            bar,
            "LinkPlayInactive",
            verb,
            [x + 8., y, play_w - 8., 27.],
            pk::MUTED,
            12.,
        );
    }
    x += play_w + 6.;
    let stop_w = if compact { 39. } else { 57. };
    let rect = [x, y, stop_w, 27.];
    if running && !state.link_busy() {
        let stop = ui.button_style(bar, "LinkStop", "Stop", rect, false, false, pk::HI);
        if let Some(node) = ui.tree.get_mut(stop) {
            node.accessible_label = Some("Stop game (Ctrl+.)".into());
        }
    } else {
        ui.label(
            bar,
            "LinkStopInactive",
            "Stop",
            [x + (stop_w - 25.) * 0.5, y, 33., 27.],
            pk::MUTED,
            12.,
        );
    }
    x += stop_w + 6.;
    let (id, title) = if link.committing() {
        ("LinkWriting", "Writing…")
    } else if link.play_queued() {
        ("LinkCancelQueuedPlay", "Cancel Play")
    } else if state.link_busy() {
        ("LinkCancel", "Cancel wait")
    } else if link.connected {
        ("LinkOpen", "Open in Creator")
    } else {
        ("LinkConnect", "Connect")
    };
    let w = if compact { 99. } else { 129. };
    if link.committing() {
        ui.label(bar, id, title, [x, y, w, 27.], pk::WARN, 12.);
    } else {
        ui.button(bar, id, title, [x, y, w, 27.], false);
    }
    x += w + 6.;
    for (id, label, icon) in [
        ("LinkSave", "Save", ic::SAVE),
        ("LinkUndo", "Undo", ic::UNDO_2),
        ("LinkRedo", "Redo", ic::REDO_2),
        ("LinkSync", "Sync", ic::REFRESH_CW),
    ] {
        let w = if compact { 31. } else { 61. };
        if compact {
            ui.icon_button(bar, id, icon, [x, y, w, 27.], false, label);
        } else {
            ui.button(
                bar,
                id,
                label,
                [x, y, w, 27.],
                id == "LinkSave" && (link.dirty() || link.remote_dirty),
            );
        }
        x += w + 4.;
    }
    if let Some(scene) = state
        .scene()
        .filter(|s| s.path.ends_with(".scene") && s.path != link.entry)
    {
        let room = width - x - 178.;
        if room >= 64. {
            let width = room.min(if compact { 90. } else { 172. });
            let title = if compact {
                "Play Scene".into()
            } else {
                format!("Play  {}", scene.name)
            };
            let button = ui.button(
                bar,
                "LinkPlayCurrent",
                title,
                [x + 2., y, width - 2., 27.],
                false,
            );
            if let Some(node) = ui.tree.get_mut(button) {
                node.accessible_label =
                    Some(format!("Play current scene {} (Ctrl+Shift+P)", scene.path));
            }
            x += width + 4.;
        }
    }
    let script = state.link_script();
    let available = (width - x - 178.).max(0.);
    if available > 54. {
        let w = available.min(215.);
        let title = script.map_or_else(
            || "Edit Script".to_owned(),
            |s| format!("Edit  {}", s.rsplit('/').next().unwrap_or(s)),
        );
        ui.button_style(
            bar,
            "LinkScript",
            title,
            [x + 3., y, w - 3., 27.],
            false,
            false,
            if script.is_some() { pk::HI } else { pk::MUTED },
        );
    }
    let (id, refresh) = if busy {
        ("ExternalCancelRefresh", "Cancel")
    } else {
        ("ExternalRefresh", "Refresh")
    };
    let right = (width - 167.).max(x);
    ui.button(bar, id, refresh, [right, y, 75., 27.], false);
    ui.button(
        bar,
        "ExternalClosePreview",
        "Close Link",
        [right + 80., y, 79., 27.],
        false,
    );
}

impl Ui<'_> {
    fn copy_values_status(&mut self, bar: UiNodeId, status: &str, rect: Rect, error: bool) {
        self.ui()
            .copy_values
            .borrow_mut()
            .insert("ExternalSnapshotStatus".into(), status.into());
        self.row(
            bar,
            "ExternalSnapshotStatus",
            status,
            rect,
            false,
            if error { pk::WARN } else { pk::TEXT },
        );
    }
}

fn field(ui: &mut Ui<'_>, panel: UiNodeId, key: &str, [x, y, w, h]: Rect) {
    let state = &ui.state.external_projects;
    let link = state.link.as_ref().unwrap();
    let Some(value) = link.form.as_ref().and_then(|f| f.value(key)) else {
        return;
    };
    let id = format!("LinkField_{key}");
    let focused = state.focus == id;
    let flat = |s: &str| s.replace("\r\n", "↵").replace(['\n', '\r'], "↵");
    let display = if key == "active" {
        if value == "true" {
            "On".to_owned()
        } else {
            "Off".to_owned()
        }
    } else if focused {
        let (marked, at) = link.caret.marked_text(value, &state.ime_preedit);
        let (before, after) = marked.split_at(at);
        // Scroll the active edge into view. Keep some trailing context when
        // editing in the middle of a long string, including IME composition.
        let available = (w - 13.).max(0.);
        let trailing = if after.is_empty() {
            0.
        } else {
            (available * 0.23).min(55.)
        };
        let mut visible = fit_tail(&flat(before), available - trailing);
        let mut remaining = available - crate::kit::measure(&visible, 12., FontKind::Sans);
        for ch in flat(after).chars() {
            remaining -= crate::kit::measure(ch.encode_utf8(&mut [0; 4]), 12., FontKind::Sans);
            if remaining < 0. {
                break;
            }
            visible.push(ch);
        }
        visible
    } else if !matches!(key, "name" | "text" | "color")
        && crate::kit::measure(value, 12., FontKind::Sans) > w - 10.
        && let Ok(number) = value.parse::<f64>()
        && number.is_finite()
    {
        // Compact only the display. Focusing or saving keeps the exact source value.
        let compact = format!("{number:.3}");
        let compact = compact.trim_end_matches('0').trim_end_matches('.');
        if (number != 0. && number.abs() < 0.001)
            || crate::kit::measure(compact, 12., FontKind::Sans) > w - 10.
        {
            format!("{number:.2e}")
        } else {
            compact.into()
        }
    } else {
        flat(value)
    };
    let control = ui.button(
        panel,
        &id,
        display,
        [x, y, w, h],
        key == "active" && value == "true",
    );
    if let Some(node) = ui.tree.get_mut(control) {
        node.accessible_label = Some(format!("{key}  {value}"));
        node.style.text_align_left = key != "active";
        node.style.padding = if key == "active" { 0. } else { 5. };
        if !focused && key != "active" {
            node.style.border_width = 1.;
            node.style.border_color = pk::LINE;
        }
    }
}

pub(super) fn inspector(ui: &mut Ui<'_>, list: UiNodeId, width: f32, height: f32) {
    let state = &ui.state.external_projects;
    let link = state.link.as_ref().unwrap();
    let w = width - 2. * PAD;
    let Some(form) = &link.form else {
        let message = if state.link_busy() {
            "Reading from Creator…"
        } else if link.error {
            &link.status
        } else {
            "Select a node in Hierarchy."
        };
        ui.label(
            list,
            "LinkEmpty",
            message,
            [PAD, 8., w, 28.],
            if link.error { pk::WARN } else { pk::MUTED },
            12.,
        );
        ui.button(
            list,
            "LinkInspect",
            "Inspect Selection",
            [PAD, 40., w, 27.],
            false,
        );
        return;
    };
    let has = |key| form.value(key).is_some();
    let compact = height < 462.;
    let row = if compact { 26. } else { 31. };
    let h = row - 4.;
    let label_w = if width < 285. { 64. } else { 72. };
    let input_w = w - label_w;
    let label = |ui: &mut Ui<'_>, name: &str, y: f32| {
        ui.label(
            list,
            &format!("LinkLabel_{name}"),
            name,
            [PAD, y, label_w, h],
            pk::TEXT,
            12.,
        );
    };
    let mut y = 6.;
    let state_label = if link.dirty() {
        "Local draft"
    } else if link.remote_dirty {
        "Unsaved in Creator"
    } else {
        "Creator Inspector"
    };
    ui.label(
        list,
        "LinkInspectorTitle",
        state_label,
        [PAD, y, w - 65., h],
        if link.dirty() || link.remote_dirty {
            pk::WARN
        } else {
            pk::INFO
        },
        12.,
    );
    ui.button(
        list,
        "LinkInspect",
        "Reload",
        [width - PAD - 61., y, 61., h],
        false,
    );
    y += row;
    field(ui, list, "name", [PAD, y, w - 49., h]);
    field(ui, list, "active", [width - PAD - 45., y, 45., h]);
    y += row + 4.;
    for (title, axis) in [
        ("Position", "pos"),
        ("Rotation", "rot"),
        ("Scale", "scale"),
        ("Size", "size"),
        ("Anchor", "anchor"),
    ] {
        let names: &[&str] = match axis {
            "pos" => &["pos_x", "pos_y", "pos_z"],
            "rot" => &["rot_x", "rot_y", "rot_z"],
            "scale" => &["scale_x", "scale_y", "scale_z"],
            "anchor" => &["anchor_x", "anchor_y"],
            _ => &["width", "height"],
        };
        if !has(names[0]) {
            continue;
        }
        label(ui, title, y);
        let each = (input_w + 4.) / names.len() as f32;
        for (n, key) in names.iter().enumerate() {
            let x = PAD + label_w + n as f32 * each;
            let axis = if axis == "size" {
                ["W", "H"][n]
            } else {
                ["X", "Y", "Z"][n]
            };
            ui.label(
                list,
                &format!("LinkAxis_{key}"),
                axis,
                [x, y, 13., h],
                pk::MUTED,
                11.,
            );
            field(ui, list, key, [x + 13., y, each - 17., h]);
        }
        y += row;
    }
    if has("text") {
        y += 4.;
        ui.label(list, "LinkLabelText", "Label", [PAD, y, w, h], pk::HI, 12.);
        y += row;
        field(ui, list, "text", [PAD, y, w, h]);
        y += row;
    }
    if has("font_size") {
        label(ui, "Font Size", y);
        field(ui, list, "font_size", [PAD + label_w, y, input_w, h]);
        y += row;
    }
    if has("color") {
        label(ui, "RGBA", y);
        field(ui, list, "color", [PAD + label_w, y, input_w - 42., h]);
        let rect = [width - PAD - 38., y, 38., h];
        if let Some(rgba) = form.color_preview() {
            use crate::theme_ext::{hex, with_alpha};
            let swatch = ui.panel(list, "LinkSwatch", rect, hex(0x8A8A8A), true);
            for i in 0..4 {
                ui.panel(
                    swatch,
                    &format!("LinkTile_{i}"),
                    [i as f32 * 9.5, (i % 2) as f32 * h * 0.5, 9.5, h * 0.5],
                    hex(0xDEDEDE),
                    false,
                );
            }
            ui.panel(
                swatch,
                "LinkColor",
                [0., 0., 38., h],
                with_alpha(hex(rgba >> 8), (rgba & 255) as f32 / 255.),
                false,
            );
            let pick = ui.button(list, "LinkPickColor", "", rect, false);
            if let Some(node) = ui.tree.get_mut(pick) {
                node.accessible_label = Some("Choose RGBA color".into());
                node.style.fill_color = pk::CLEAR;
                node.style.border_width = 1.;
                if ui.state.hovered == "LinkPickColor" {
                    node.style.border_color = pk::HI;
                }
            }
        } else {
            ui.label(list, "LinkBadColor", "Hex?", rect, pk::WARN, 11.);
        }
        y += row;
    }
    y += 5.;
    let each = (w - 8.) / 3.;
    for (i, (id, title)) in [
        ("LinkApply", "Apply"),
        ("LinkRevert", "Revert"),
        ("LinkSaveForm", "Save"),
    ]
    .iter()
    .enumerate()
    {
        ui.button(
            list,
            id,
            *title,
            [PAD + i as f32 * (each + 4.), y, each, h],
            *id == "LinkSaveForm" && (link.dirty() || link.remote_dirty),
        );
    }
    y += row + 4.;
    let message = if link.error {
        &link.status
    } else if link.dirty() {
        "Apply updates Creator · Ctrl+S saves"
    } else if link.remote_dirty {
        "Save to update the layout"
    } else {
        "Ctrl+S  Save     Ctrl+P  Play"
    };
    ui.label(
        list,
        "LinkHint",
        message,
        [PAD, y, w, 24.],
        if link.error { pk::WARN } else { pk::MUTED },
        12.,
    );
    if height > y + 61. {
        ui.copy_path(
            list,
            "LinkDocument",
            "",
            &form.path,
            [0., y + 28., width - 5., 24.],
            false,
        );
    }
}

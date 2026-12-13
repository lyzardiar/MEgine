use super::*;
use crate::{kit, theme_ext::pk};
use me_physics::ComputedTileColliderChunks2D;
use me_ui::{FlexDir, FontKind, UiStyle, WidgetKind};

pub(super) fn button(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, text: &str, grow: bool) -> UiNodeId {
    let id = kit::text_btn(tree, state, id, None, text, false, 24.0, true, false, pk::TEXT);
    let node = tree.get_mut(id).unwrap();
    node.accessible_label = Some(text.into());
    if grow { node.style.width = Some(0.0); node.style.flex_grow = 1.0; }
    node.style.clip_children = true;
    tree.add_child(row, id);
    id
}

fn row(tree: &mut UiTree, panel: UiNodeId, id: &str) -> UiNodeId {
    let row = kit::row(tree, id, 24.0, 4.0, [0.0; 2]);
    tree.add_child(panel, row);
    row
}

fn number(v: f32) -> String {
    let text = v.to_string();
    if text.contains('.') || !v.is_finite() { text } else { format!("{v:.2}") }
}

fn short_name<'a>(path: &'a str, fallback: &'a str) -> &'a str {
    Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or(fallback)
}

fn fault_label(error: &str) -> &'static str {
    let lower = error.to_ascii_lowercase();
    if lower.contains("duplicate") { "Duplicate GUID" }
    else if lower.contains("unsupported") || lower.contains("version") { "Unsupported" }
    else if lower.contains("missing") || lower.contains("not found") { "Missing" }
    else { "Invalid" }
}

fn card_line(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: f32, color: [f32; 4]) {
    // Long unbroken filenames, GUIDs and diagnostic paths also wrap inside a 200 px Inspector.
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let proposed = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if kit::measure(&proposed, 11.0, FontKind::Sans) <= width { line = proposed; continue; }
        if !line.is_empty() { lines.push(std::mem::take(&mut line)); }
        for ch in word.chars() {
            line.push(ch);
            if line.len() > ch.len_utf8() && kit::measure(&line, 11.0, FontKind::Sans) > width {
                line.pop();
                lines.push(std::mem::take(&mut line));
                line.push(ch);
            }
        }
    }
    if !line.is_empty() { lines.push(line); }
    for (n, text) in lines.into_iter().enumerate() {
        let name = if n == 0 { id.to_owned() } else { format!("{id}::{n}") };
        crate::inspector_2d::label(tree, parent, &name, &text, color);
    }
}

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, panel: UiNodeId, entity: Entity, tilemap: bool, slot: Slot<'_>) {
    let world = &form.app.world;
    let state = form.state;
    let p = prefix(tilemap);
    let bound = slot.bound();
    let inspected = bound.then(|| inspection(state, slot));
    let asset = inspected.as_ref().and_then(|(result, _)| result.as_ref().ok());
    let path = inspected.as_ref().and_then(|(_, path)| path.as_deref());
    let uuid = slot.guid.map(|g| g.to_string()).unwrap_or_default();
    let filename = path.map(|path| short_name(path, &uuid)).unwrap_or_else(|| {
        if uuid.is_empty() { short_name(slot.hint, "(no file)") } else { &uuid }
    });
    let registry = world.get_resource::<PhysicsMaterial2DRegistry>();
    let shared = slot.guid.is_some_and(|guid| registry.and_then(|r| r.get(guid)).is_some());
    let runtime = state.is_playing && slot.guid.is_some_and(|guid| registry.is_some_and(|r| r.has_play_override(guid)));
    let problem = inspected.as_ref().and_then(|(result, _)| result.as_ref().err()).map(String::as_str);
    let fault = problem.map(fault_label).unwrap_or("Unavailable");
    let color = if runtime { pk::PINK } else if shared { pk::IC_PHYSICS }
        else if bound && fault == "Missing" { pk::WARN } else if bound { pk::ERR } else { pk::MUTED };
    let display = if !bound { "None (Inline Surface)".to_owned() }
        else if shared { asset.map(|(_, _, a)| a.name.as_str()).filter(|name| !name.is_empty())
            .unwrap_or_else(|| filename.strip_suffix(".pmat2d.ron").unwrap_or(filename)).to_owned() }
        else { format!("{fault} ({filename})") };

    let allowed = editable(state, form.app, entity, tilemap);
    let wide = form.width >= 300.0;
    let controls = form.row(tree, panel, &format!("{p}MatRow"), "Material");
    let pick = anchor(tilemap);
    let slot_id = if allowed { pick.into() } else { format!("{pick}::readonly") };
    let space = if wide { form.width - 164.0 - if bound && allowed { 84.0 } else { 0.0 } }
        else if form.width >= 260.0 { form.width - 146.0 } else { form.width - 50.0 };
    let shown = super::super::joints::fit_label(&display, space.max(18.0));
    let field = crate::insp_widgets::picker_field(tree, state, &slot_id, None, &shown, picker::is_open_for(state, entity, tilemap));
    let field_node = tree.get_mut(field).unwrap();
    field_node.accessible_label = Some(display);
    field_node.style.clip_children = true;
    if !allowed { field_node.kind = WidgetKind::Panel; field_node.style.hit_test_transparent = true; }
    let hot = state.physics_ui.material_hover.filter(|&(owner, kind, _)| owner == entity && tilemap == kind);
    if let Some((_, _, valid)) = hot { field_node.style.border_width = 2.0; field_node.style.border_color = if valid { super::super::SOLID } else { pk::ERR }; }
    else if bound { field_node.style.border_color = color; }
    tree.add_child(controls, field);
    if shared && allowed {
        let r = if wide { controls } else { row(tree, panel, &format!("{p}MatActions")) };
        if path.is_some() { button(tree, state, r, &format!("{p}MatLocate"), "Locate", !wide); }
        button(tree, state, r, &format!("{p}MatClear"), "×", false);
    }

    let card_id = format!("{p}EffCard");
    let card = tree.spawn(&card_id, WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, padding: 5.0, gap: 2.0, border_width: 1.0, corner_radius: 0.0,
        border_color: if bound { color } else { pk::LINE }, fill_color: pk::INPUT, clip_children: true, ..Default::default()
    });
    tree.add_child(panel, card);
    let inner_width = form.width - 44.0;
    let mut source = if runtime { "L2 · Source: Runtime Material Override (Play Clone · reverts on Stop)".to_owned() }
        else if shared { format!("L2 · Source: Shared Material · {filename}") }
        else if bound { "L3 · Source: Fallback to Inline Component".into() }
        else { "L1 · Source: Inline Component".into() };
    if tilemap {
        let chunks = world.get::<ComputedTileColliderChunks2D>(entity).map_or(0, |c| c.chunks.len());
        source.push_str(&format!(" · {chunks} chunk(s)"));
    }
    card_line(tree, card, &format!("{card_id}::source"), &source, inner_width, color);
    let eff = slot.effective(world, tilemap);
    let values = format!("Effective: μ = {} ({:?}) · e = {} ({:?})",
        number(eff.friction), eff.friction_combine, number(eff.restitution), eff.restitution_combine);
    card_line(tree, card, &format!("{card_id}::values"), &values, inner_width, if slot.sensor { pk::MUTED } else { pk::HI });
    if shared {
        let preserved = format!("Stored inline: μ = {}, e = {}", number(slot.friction), number(slot.restitution));
        card_line(tree, card, &format!("{p}PreservedInline"), &preserved, inner_width, pk::MUTED);
        if allowed && path.is_some() {
            let r = row(tree, panel, &format!("{p}MatEditRow"));
            button(tree, state, r, &format!("{p}MatEdit"), "Edit Asset", false);
        }
    } else if bound {
        let diagnostic = format!("{} · GUID {} · Saved path hint {}",
            problem.unwrap_or("Material unavailable in the physics world"),
            if uuid.is_empty() { "(none)" } else { &uuid }, if slot.hint.is_empty() { "(none)" } else { slot.hint });
        card_line(tree, card, &format!("{card_id}::diagnostic"), &diagnostic, inner_width, color);
        if allowed {
            let inspect = path.and_then(|path| safe_asset_path(state, path)).is_some();
            for (action, caption) in [("Rebind", "Rebind Material…"), ("Clear", "Clear (Use Inline)"), ("Locate", "Inspect Broken File")] {
                if action == "Locate" && !inspect { continue; }
                let r = row(tree, panel, &format!("{p}Mat{action}Row"));
                button(tree, state, r, &format!("{p}Mat{action}"), caption, true);
            }
        }
    }
    if slot.sensor { card_line(tree, card, &format!("{p}MatSensor"), "Sensor mode active · contacts do not generate impulses", inner_width, pk::MUTED); }
}

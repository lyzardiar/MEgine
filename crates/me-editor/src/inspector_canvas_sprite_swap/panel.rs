use super::*;
use crate::inspector_canvas_controls::{AMBER, Form};
use crate::kit;
use crate::theme_ext::pk;
use me_render::sprite_assets::{CanvasSwapAssetIssue as Issue, LoadedSprite};
use me_scene::{CanvasBindingError, SceneName};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiStyle, WidgetKind};
use me_ui_bridge::canvas_sprite_swap::{CanvasSpriteSwap, CanvasSpriteSwapAssets, SpriteSwapSource as Source};

pub(super) fn swap(world: &World, owner: Entity, kind: Control, on: bool) -> Option<CanvasSpriteSwap<'_>> {
    match kind {
        Control::Button => CanvasSpriteSwap::for_button(world, owner, world.get::<UiButton>(owner)?),
        Control::Toggle => CanvasSpriteSwap::for_toggle_binding(world, owner, world.get::<UiToggle>(owner)?, on),
    }
}

pub(crate) fn target_issue(world: &World, owner: Entity) -> Option<&'static str> {
    match CanvasBindingSlot::ToggleTargetGraphic.resolve(world, owner) {
        Ok(_) => None,
        Err(CanvasBindingError::Unassigned) => Some("No Target · Assign Target Graphic"),
        Err(_) => Some("Invalid Target Graphic"),
    }
}

fn hidden(world: &World, owner: Entity, kind: Control, on: bool, target: Entity) -> bool {
    kind == Control::Toggle && !on && CanvasBindingSlot::ToggleGraphic.resolve(world, owner) == Ok(target)
}

pub(crate) fn build(form: &mut Form<'_>, kind: Control) -> bool {
    let world = &form.app.world;
    let Some((mode, shared, on_slots)) = kind.read(world, form.e) else { return false; };
    let editable = !form.state.is_playing && !form.state.locked_entities.contains(&form.e.to_bits());
    let field = id(kind, Field::Mode);
    let row = form.row(&field, "Transition", 24.0, form.narrow());
    pick(form, row, &field, MODES[mode as usize], None, editable);
    if mode == Mode::ColorTint {
        if form.state.inspected_entities() == [form.e] {
            for (bank, _) in std::iter::once(shared).chain(on_slots).enumerate() {
                if crate::inspector_panel::prefab::field_overridden(world, form.e, kind.bank_key(bank)) { bank_header(form, kind, bank); }
            }
        }
        return false;
    }

    let (on, index) = preview(form.state, world, form.e, kind);
    let swap = swap(world, form.e, kind, on);
    let issue = match kind {
        Control::Button => swap.is_none().then_some("No Target · Add UI Image to this object"),
        Control::Toggle => target_issue(world, form.e),
    };
    let target = swap.map(|swap| match kind {
        Control::Button => "Self / UI Image".into(),
        Control::Toggle => format!("{} / UI Image", world.get::<SceneName>(swap.target).map_or("Target", |name| &name.0)),
    });
    let target_id = format!("{PREFIX}{}Target", kind.key());
    form.caption(&target_id, &format!("Target · {}", issue.or(target.as_deref()).unwrap_or("No Target")), if target.is_some() { pk::MUTED } else { AMBER });

    let assets = world.get_resource::<CanvasSpriteSwapAssets>();
    for (bank, entries) in std::iter::once(shared).chain(on_slots).enumerate() {
        bank_header(form, kind, bank);
        for (i, (slot, (_, title))) in slots(entries).into_iter().zip(STATES).enumerate() {
            let i = bank * STATES.len() + i;
            let field = id(kind, Field::Slot(i));
            let row = form.row(&field, title, 24.0, form.narrow());
            let reference = slot.as_ref().map(SpriteReference::from).filter(|reference| !reference.is_empty());
            let problem = reference.as_ref().and_then(|reference| slot_issue(assets, reference));
            let label = if let Some(problem) = &problem { problem.clone() }
                else { reference.as_ref().map_or_else(|| "None (Empty)".into(), |reference| reference_label(form.state, reference, false)) };
            pick(form, row, &field, &label, problem.as_ref().map(|_| (ic::TRIANGLE_ALERT, AMBER)), editable);
            if problem.as_deref() == Some("Not Ready") && let Some(reference) = &reference {
                form.caption(&format!("{field}::PendingReference"), &reference_label(form.state, reference, true), pk::MUTED);
            }
            if problem.is_none() && let Some(reference) = reference.as_ref().filter(|reference| reference.slice_id != 0) {
                let slice = kit::text(form.tree, format!("{field}::Slice"), &format!("#{}", reference.slice_id), 11.0, pk::MUTED, FontKind::Sans, None);
                form.tree.add_child(row, slice);
            }
            let has_sprite = reference.is_some();
            let ping = crate::insp_widgets::ping_icon_btn(form.tree, form.state, &format!("SpriteSwapPing_{}_{i}", kind.key()), has_sprite,
                if has_sprite { "Locate Sprite in Project" } else { "No sprite assigned" });
            form.tree.add_child(row, ping);
            button(form, row, &id(kind, Field::Clear(i)), "×", false, editable && slot.is_some());
        }
    }

    let field = id(kind, Field::State);
    let row = form.row(&field, "Preview", 24.0, form.narrow());
    if kind == Control::Toggle {
        button(form, row, &id(kind, Field::Off), "Off", !on, true);
        button(form, row, &id(kind, Field::On), "On", on, true);
    }
    let row = if kind == Control::Toggle && form.narrow() { form.row(&format!("{field}::Narrow"), "", 24.0, false) } else { row };
    pick(form, row, &field, STATES[index].1, None, true);
    actual(form, kind, on, index, swap, assets);
    true
}

fn bank_header(form: &mut Form<'_>, kind: Control, bank: usize) {
    let id = kind.bank_header(bank);
    let title = match kind { Control::Button => "Sprite Slots", Control::Toggle if bank == 0 => "Off Slots (Shared)", Control::Toggle => "On Slots" };
    let row = kit::row(form.tree, &id, 22.0, 4.0, [0.0; 2]);
    let label = kit::text_grow(form.tree, format!("{id}::lbl"), title, 11.0, pk::MUTED, FontKind::Sans);
    form.tree.add_child(row, label);
    form.tree.add_child(form.body, row);
}

fn pick(form: &mut Form<'_>, row: UiNodeId, id: &str, value: &str, lead: Option<(char, [f32; 4])>, enabled: bool) {
    let field = crate::insp_widgets::picker_field(form.tree, form.state, id, lead, value, active_picker(form.state) == Some(id));
    let style = form.tree.get(field).unwrap().style;
    let focused = form.state.canvas_controls.focus.as_deref() == Some(id);
    let border = if focused { pk::PINK } else { lead.map_or(style.border_color, |(_, color)| color) };
    form.tree.set_style(field, UiStyle { clip_children: true, hit_test_transparent: !enabled, border_color: border, ..style });
    if !enabled { form.tree.get_mut(field).unwrap().kind = WidgetKind::Panel; }
    form.tree.add_child(row, field);
}

fn button(form: &mut Form<'_>, row: UiNodeId, id: &str, label: &str, selected: bool, enabled: bool) {
    let node = kit::text_btn(form.tree, form.state, id, None, label, false, 24.0, true, selected, if enabled { pk::TEXT } else { pk::MUTED });
    let style = form.tree.get(node).unwrap().style;
    let focused = form.state.canvas_controls.focus.as_deref() == Some(id);
    form.tree.set_style(node, UiStyle { width: Some(if label == "×" { 24.0 } else { 40.0 }), flex_grow: 0.0, flex_shrink: 0.0,
        hit_test_transparent: !enabled, border_width: if focused { 1.0 } else { style.border_width },
        border_color: if focused { pk::PINK } else { style.border_color }, ..style });
    if !enabled { form.tree.get_mut(node).unwrap().kind = WidgetKind::Panel; }
    form.tree.add_child(row, node);
}

fn reference_label(state: &EditorState, reference: &SpriteReference, include_id: bool) -> String {
    let source = crate::canvas_preview::resolve_sprite_source(state, reference.guid, &reference.path);
    let mut label = source.as_ref().and_then(|path| path.file_name()).map_or_else(
        || crate::canvas_preview::sprite_reference_label(reference.guid, &reference.path), |name| name.to_string_lossy().into_owned());
    if reference.slice_id != 0 {
        if let Some(slice) = source.as_deref().and_then(crate::canvas_preview::asset_meta).and_then(|meta| meta.sprite.slices.into_iter().find(|slice| slice.id == reference.slice_id)) {
            label.push_str(&format!(" / {}", slice.name));
        }
        if include_id { label.push_str(&format!(" #{}", reference.slice_id)); }
    }
    label
}

pub(crate) fn reference_tip(world: &World, owner: Entity, id: &str) -> Option<String> {
    let (kind, Field::Slot(i)) = field(id)? else { return None; };
    let (_, shared, on) = kind.read(world, owner)?;
    let reference = slots(if i < 5 { shared } else { on? })[i % 5].as_ref()?;
    Some(format!("{} #{} · {}", reference.path, reference.slice_id, reference.guid.map_or_else(|| "Path reference".into(), |guid| guid.to_string())))
}

fn slot_issue(assets: Option<&CanvasSpriteSwapAssets>, reference: &SpriteReference) -> Option<String> {
    Some(match assets.and_then(|assets| assets.sample(reference)) {
        Some(Ok(_)) => return None,
        Some(Err(Issue::AtlasUnavailable)) => "Atlas Unavailable".into(),
        Some(Err(Issue::MissingSlice)) => format!("Missing Slice #{}", reference.slice_id),
        Some(Err(Issue::MissingSprite)) => "Missing Sprite".into(),
        Some(Err(_)) | None => "Not Ready".into(),
    })
}

type ResultSprite = (SpriteReference, LoadedSprite);
enum Actual { NoTarget, Hidden, Image(ResultSprite), Solid([f32; 4]), Missing }

fn result(state: &EditorState, world: &World, e: Entity, kind: Control, on: bool, index: usize, swap: Option<CanvasSpriteSwap<'_>>, assets: Option<&CanvasSpriteSwapAssets>) -> (Actual, Vec<String>) {
    let Some(swap) = swap else { return (Actual::NoTarget, Vec::new()); };
    if hidden(world, e, kind, on, swap.target) { return (Actual::Hidden, Vec::new()); }
    let (visual, label) = STATES[index];
    let source_name = |source| match source {
        Source::Authored => "Author Sprite".into(),
        Source::On => format!("On {label}"),
        Source::Shared if kind == Control::Toggle => format!("Off {label}"),
        Source::Shared => label.into(),
    };
    let resolution = swap.resolve(visual, |source, reference| match source {
        Source::Authored => state.canvas_swap.authored[kind as usize].as_ref().filter(|(current, _)| current == reference).and_then(|(_, sample)| *sample),
        _ => assets.and_then(|assets| assets.sample(reference)).and_then(Result::ok),
    });
    let mut reasons: Vec<_> = swap.slots(visual).zip(resolution.failed.iter())
        .map(|(slot, _)| {
            let issue = slot.reference.map(SpriteReference::from).filter(|reference| !reference.is_empty())
                .and_then(|reference| slot_issue(assets, &reference)).unwrap_or_else(|| "Empty".into());
            format!("{} · {issue}", source_name(slot.source))
        }).collect();
    let (source, actual) = match resolution.selected {
        Some((source, reference, sprite)) => (source, Actual::Image((reference, sprite))),
        None if swap.authored_reference().is_empty() => (Source::Authored, Actual::Solid(swap.image.color)),
        None => (Source::Authored, Actual::Missing),
    };
    if !reasons.is_empty() { reasons.push(source_name(source)); }
    (actual, reasons)
}

fn actual(form: &mut Form<'_>, kind: Control, on: bool, index: usize, swap: Option<CanvasSpriteSwap<'_>>, assets: Option<&CanvasSpriteSwapAssets>) {
    let (actual, reasons) = result(form.state, &form.app.world, form.e, kind, on, index, swap, assets);
    let id = format!("{PREFIX}{}Actual", kind.key());
    let row = form.row(&id, "Actual Sprite", 32.0, form.narrow());
    let label = match &actual {
        Actual::Image((reference, sprite)) => {
            let [width, height] = sprite.texture.size().map(|axis| axis.max(1) as f32);
            let scale = 30.0 / width.max(height);
            let image = form.tree.spawn(format!("{id}::Thumbnail"), WidgetKind::ViewportSlot { view_id: kind.view_id(), title: String::new() },
                UiStyle { width: Some(width * scale), height: Some(height * scale), hit_test_transparent: true, flex_shrink: 0.0, ..Default::default() });
            form.tree.add_child(row, image);
            reference_label(form.state, &reference, false)
        }
        Actual::Solid(color) => {
            let image = form.tree.spawn(format!("{id}::Solid"), WidgetKind::Panel, UiStyle { width: Some(28.0), height: Some(28.0),
                flex_shrink: 0.0, fill_color: *color, hit_test_transparent: true, ..Default::default() });
            form.tree.add_child(row, image);
            "Author Sprite · None (Solid Quad)".into()
        }
        Actual::Missing => "Author Sprite · Missing".into(),
        Actual::Hidden => "Hidden · Graphic is Off".into(),
        Actual::NoTarget => "No Target".into(),
    };
    let node = kit::text_grow(form.tree, &format!("{id}::Value"), &label, 11.0, pk::TEXT, FontKind::Sans);
    form.tree.add_child(row, node);
    if let Actual::Image((reference, _)) = &actual && reference.slice_id != 0 {
        let slice = kit::text(form.tree, format!("{id}::Slice"), &format!("#{}", reference.slice_id), 11.0, pk::MUTED, FontKind::Sans, None);
        form.tree.add_child(row, slice);
    }
    if !reasons.is_empty() { form.caption(&format!("{PREFIX}{}Fallback", kind.key()), &format!("Fallback · {}", reasons.join(" → ")), AMBER); }
}

pub(crate) fn thumbnail(state: &EditorState, app: &App, kind: Control) -> Option<(LoadedSprite, [f32; 4])> {
    let e = state.inspected_entity()?;
    let world = &app.world;
    let assets = world.get_resource::<CanvasSpriteSwapAssets>();
    if kind.read(world, e)?.0 != Mode::SpriteSwap { return None; }
    let (on, index) = preview(state, world, e, kind);
    let swap = swap(world, e, kind, on)?;
    let Actual::Image((_, sprite)) = result(state, world, e, kind, on, index, Some(swap), assets).0 else { return None; };
    Some((sprite, swap.image.color))
}

//! UiText font authoring and shared font stack widgets.

mod input;
pub(crate) mod picker;
pub(crate) mod widgets;

pub(crate) use input::{key, register_focus, text, wheel};
pub(crate) use picker::open as open_picker;
use crate::{font_settings_ui, font_watcher::{self as bridge, FontRef, FontStack, MAX_FALLBACKS}, state::{EditorState, FocusPanel}, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, ParentEntity};
use me_scene::{CanvasBindingSlot, ContentSizeFitter, UiButton, UiDropdown, UiInputField, UiText};
use me_ui::{FlexDir, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::cell::{Cell, RefCell};
use widgets::*;

#[derive(Default)]
pub(crate) struct FontUi {
    pub picker: Option<picker::Picker>,
    pub focus: Option<String>,
    pub focus_order: RefCell<Vec<(String, UiRect)>>,
    pub local_folded: bool,
    pub viewport: Cell<Option<UiRect>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placement { Primary, Add, Replace(usize), Rebind }

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target { Project(Placement), Text(Entity, Placement) }

impl Placement {
    pub fn apply(self, stack: &mut FontStack, reference: Option<FontRef>) -> bool {
        match self {
            Self::Primary | Self::Rebind => {
                if stack.primary == reference || stack.primary.as_ref().zip(reference.as_ref()).is_some_and(|(old, new)| same_font(old, new)) { return false; }
                stack.primary = reference;
            }
            Self::Add => {
                let Some(reference) = reference.filter(|_| stack.fallback.len() < MAX_FALLBACKS) else { return false; };
                stack.fallback.push(reference);
            }
            Self::Replace(index) if index < stack.fallback.len() => {
                if let Some(reference) = reference {
                    if same_font(&stack.fallback[index], &reference) { return false; }
                    stack.fallback[index] = reference;
                }
                else { stack.fallback.remove(index); }
            }
            Self::Replace(_) => return false,
        }
        true
    }
}

fn same_font(old: &FontRef, new: &FontRef) -> bool {
    old == new || old.guid.is_some_and(|guid| !guid.is_zero() && new.guid == Some(guid))
}

pub(crate) fn primary(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, entity: Entity) {
    let stack = bridge::text_stack(app, entity).unwrap_or_default();
    let editable = bridge::backend(app).is_some() && !state.is_playing && !state.locked_entities.contains(&entity.to_bits());
    let width = crate::insp_widgets::inspector_available_width(tree, parent);
    let [left, _, right, _] = tree.get(parent).unwrap().style.padding_sides();
    primary_row(tree, parent, app, state, &stack, false, width - left - right, editable);
}

fn font_caption(app: &App, reference: &FontRef) -> (String, Option<&'static str>) {
    match bridge::backend(app).map(|bridge| bridge.resolve(app, reference)) {
        Some(Ok(face)) => (face.label(), None),
        Some(Err(issue)) => (reference.path.clone(), Some(issue.code)),
        None => (reference.path.clone(), None),
    }
}

fn primary_row(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, stack: &FontStack, project: bool, width: f32, editable: bool) {
    let bridge = bridge::backend(app);
    let caption = |reference: &FontRef| font_caption(app, reference);
    let primary = if project { ["ProjFontPrimaryPickBtn", "ProjFontPrimaryPingBtn", "ProjFontPrimaryClearBtn"] }
        else { ["UiTextFontPickBtn", "UiTextFontPingBtn", "UiTextFontResetBtn"] };
    let default = if project { stack.fallback.first().map(|font| format!("None · Promotes {}", caption(font).0)).unwrap_or_else(|| "None · EngineBuiltinSans".into()) }
        else { project_primary(app, state) };
    let (title, issue) = stack.primary.as_ref().map(caption).unwrap_or((default, None));
    let line = if project {
        let hdr = row(tree, parent, "FontPrimaryTitle", 20.0, 4.0);
        label(tree, hdr, "FontPrimaryTitle::label", "Primary Font", pk::TEXT);
        row(tree, parent, "UiTextFontRow", 24.0, 4.0)
    } else {
        crate::insp_widgets::property_rows(tree, parent, "UiTextFontRow", "Font Asset", 150.0, 4.0).1
    };
    if !project && stack.primary.is_some() {
        let stripe = tree.spawn("UiTextFontRow::override_bar", WidgetKind::Panel,
            UiStyle { width: Some(3.0), height: Some(24.0), absolute_pos: Some([-5.0, 0.0]), corner_radius: 0.0, fill_color: pk::IC_CANVAS, hit_test_transparent: true, ..Default::default() });
        tree.add_child(line, stripe);
    }
    button(tree, state, line, primary[0], &title, None, editable, issue.is_some());
    button(tree, state, line, primary[1], "⌖", Some(22.0), stack.primary.is_some() && bridge.is_some(), false);
    button(tree, state, line, primary[2], if project { "×" } else { "↺" }, Some(22.0), editable && stack.primary.is_some(), false);
    if let Some(issue) = issue {
        font_issue(tree, parent, state, issue, project, width, editable);
    }
}

pub(crate) fn stack_controls(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, stack: &FontStack, project: bool, width: f32, editable: bool) {
    if project { primary_row(tree, parent, app, state, stack, true, width, editable); }
    let bridge = bridge::backend(app);
    let caption = |reference: &FontRef| font_caption(app, reference);
    let toggle = if project { "ProjFontStackCountBadge" } else { "Fold_UiTextFallbacks" };
    let text = format!("{}  {} / 16", if project { "Fallback Fonts" } else { "Fallback Overrides" }, stack.fallback.len());
    let header = row(tree, parent, "FontStackHeader", 24.0, 4.0);
    if project { label(tree, header, toggle, &text, pk::HI); }
    else { button(tree, state, header, toggle, &text, None, true, false); }
    if !project && state.font_ui.local_folded { return; }
    for (i, reference) in stack.fallback.iter().enumerate() {
        let (title, issue) = caption(reference);
        let prefix = if project { "ProjFont" } else { "UiTextFb" };
        if project && width >= 460.0 {
            project_row(tree, parent, state, i, stack.fallback.len(), reference, &title, issue, editable, bridge.is_some());
            continue;
        }
        let group = tree.spawn(format!("{prefix}Row_{i}"), WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 3.0, padding: 4.0, fill_color: pk::TITLE, ..Default::default() });
        tree.add_child(parent, group);
        let first = row(tree, group, "FontStackRow::choice", 24.0, 4.0);
        let index = crate::kit::text(tree, format!("{prefix}Row_{i}::index"), &format!("#{i}"), 11.0, pk::MUTED, me_ui::FontKind::Sans, Some(22.0));
        tree.add_child(first, index);
        button(tree, state, first, &format!("{prefix}Pick_{i}"), &title, None, editable, issue.is_some());
        let second = row(tree, group, "FontStackRow::ops", 24.0, 3.0);
        label(tree, second, "FontStackRow::path", issue.unwrap_or(&reference.path), if issue.is_some() { pk::ERR } else { pk::MUTED });
        for (suffix, glyph, enabled) in [("Ping", "⌖", bridge.is_some()), ("Up", "↑", editable && i > 0),
            ("Down", "↓", editable && i + 1 < stack.fallback.len()), ("Remove", "×", editable)] {
            button(tree, state, second, &format!("{prefix}{suffix}_{i}"), glyph, Some(22.0), enabled, false);
        }
    }
    let actions = row(tree, parent, "FontStackActions", 24.0, 4.0);
    button(tree, state, actions, if project { "ProjFontAddFallbackBtn" } else { "UiTextFbAddBtn" }, "+ Add Fallback Font", None, editable && stack.fallback.len() < MAX_FALLBACKS, false);
    let broken = stack.primary.iter().chain(&stack.fallback).filter(|item| caption(item).1.is_some()).count();
    if project && broken != 0 { button(tree, state, actions, "ProjFontPurgeBrokenBtn", &format!("Remove Broken ({broken})"), None, editable, false); }
    if !project && !stack.fallback.is_empty() { button(tree, state, actions, "UiTextFbClearAllBtn", "Clear All", Some(60.0), editable, false); }
}

fn project_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, index: usize, count: usize, reference: &FontRef, title: &str, issue: Option<&str>, editable: bool, locate: bool) {
    let id = format!("ProjFontPick_{index}");
    let row = row(tree, parent, &format!("ProjFontRow_{index}"), 40.0, 5.0);
    let seq = crate::kit::text(tree, format!("{id}::index"), &format!("#{index}"), 11.0, pk::MUTED, me_ui::FontKind::Sans, Some(22.0));
    tree.add_child(row, seq);
    let hit = tree.spawn(&id, if editable { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel },
        UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(36.0), gap: 0.0, direction: FlexDir::Column, pad: Some([4.0, 0.0, 4.0, 0.0]),
            corner_radius: 3.0, fill_color: pk::INPUT, border_color: if state.font_ui.focus.as_deref() == Some(&id) { pk::PINK } else { pk::INPUT_BORDER },
            border_width: if state.font_ui.focus.as_deref() == Some(&id) { 1.5 } else { 1.0 }, clip_children: true, ..Default::default() });
    label(tree, hit, &format!("{id}::label"), title, pk::HI);
    label(tree, hit, &format!("{id}::path"), issue.unwrap_or(&reference.path), if issue.is_some() { pk::ERR } else { pk::MUTED });
    tree.add_child(row, hit);
    for (action, glyph, enabled) in [("Ping", "⌖", locate), ("Up", "↑", editable && index > 0),
        ("Down", "↓", editable && index + 1 < count), ("Remove", "×", editable)] {
        button(tree, state, row, &format!("ProjFont{action}_{index}"), glyph, Some(22.0), enabled, false);
    }
}

fn font_issue(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, issue: &str, project: bool, width: f32, editable: bool) {
    let id = if project { "ProjFontBrokenCard" } else { "UiTextBrokenFontCard" };
    let warn = matches!(issue, "FaceIndexOutOfBounds" | "SidecarMissing" | "SidecarInvalid");
    let card = card(tree, parent, id, if warn { pk::WARN } else { pk::ERR }, if warn { WARN_BG } else { ERROR_BG });
    label(tree, card, &format!("{id}::issue"), issue, if warn { pk::WARN } else { pk::ERR });
    if !project {
        button(tree, state, card, "UiTextFontRestoreDefaultBtn", "Restore Project Default", Some(width - 16.0), editable, false);
    }
    if issue == "GuidConflict" {
        button(tree, state, card, if project { "ProjFontRebindBtn" } else { "UiTextFontRebindBtn" }, "Rebind to Current File", Some(width - 16.0), editable, true);
    }
}

fn project_primary(app: &App, state: &EditorState) -> String {
    let font_settings_ui::Disk::Saved(settings) = &state.font_settings.disk else { return "Project Default".into(); };
    let stack = font_settings_ui::stack(settings);
    let Some(bridge) = bridge::backend(app) else { return "Project Default".into(); };
    stack.primary.iter().chain(&stack.fallback).find_map(|item| bridge.resolve(app, item).ok())
        .map_or_else(|| "Project Default".into(), |font| format!("Project Default ({})", font.label()))
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, entity: Entity, outer_width: f32) {
    let [left, _, right, _] = tree.get(parent).unwrap().style.padding_sides();
    let width = (outer_width - left - right).max(70.0);
    let block = tree.spawn("UiTextFontBlock", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 4.0, width: Some(width), ..Default::default() });
    tree.add_child(parent, block);
    let bridge = bridge::backend(app);
    let stack = bridge::text_stack(app, entity).unwrap_or_default();
    let editable = bridge.is_some() && !state.is_playing && !state.locked_entities.contains(&entity.to_bits());
    stack_controls(tree, block, app, state, &stack, false, width, editable);
    if let Some(bridge) = &bridge {
        let glyphs = bridge.missing_glyphs(app, entity);
        if !glyphs.is_empty() {
            let card = card(tree, block, "UiTextMissingGlyphBanner", pk::WARN, WARN_BG);
            let codes = glyphs.iter().take(6).map(|&glyph| format!("U+{:04X}", glyph as u32)).collect::<Vec<_>>().join(" ");
            label(tree, card, "UiTextMissingGlyphBanner::codes", &format!("Missing glyphs · {codes}"), pk::WARN);
            button(tree, state, card, "UiTextMissingGlyphAddBtn", "+ Add Local Fallback", Some(width - 16.0), editable && stack.fallback.len() < MAX_FALLBACKS, false);
        }
        let project = match &state.font_settings.disk { font_settings_ui::Disk::Saved(settings) => font_settings_ui::stack(settings), _ => FontStack::default() };
        let mut effective = stack.primary.iter().chain(&stack.fallback).chain(project.primary.iter()).chain(&project.fallback)
            .filter_map(|reference| bridge.resolve(app, reference).ok()).collect::<Vec<_>>();
        let mut seen = std::collections::BTreeSet::new();
        effective.retain(|font| font.key().is_some_and(|key| seen.insert(key)));
        let names = effective.iter().map(|font| font.label()).collect::<Vec<_>>().join(" → ");
        label(tree, block, "UiTextEffectiveChainHint", if names.is_empty() { "Engine fallback" } else { &names }, pk::MUTED);
    }
    let line = row(tree, block, "UiTextOpenProjectRow", 24.0, 0.0);
    button(tree, state, line, "UiTextOpenProjFontsBtn", "Open Project Fonts", None, true, false);
}

pub(crate) fn ime_field(state: &EditorState) -> Option<&'static str> {
    if picker::active(state) { Some(picker::SEARCH) }
    else { crate::font_importer::editing_text(state).then_some(crate::font_importer::SPECIMEN) }
}

pub(crate) fn picker_action(id: &str, project: bool) -> Option<Placement> {
    if id == if project { "ProjFontPrimaryPickBtn" } else { "UiTextFontPickBtn" } { return Some(Placement::Primary); }
    if id == if project { "ProjFontRebindBtn" } else { "UiTextFontRebindBtn" } { return Some(Placement::Rebind); }
    if id == if project { "ProjFontAddFallbackBtn" } else { "UiTextFbAddBtn" } || id == "UiTextMissingGlyphAddBtn" { return Some(Placement::Add); }
    id.strip_prefix(if project { "ProjFontPick_" } else { "UiTextFbPick_" })?.parse().ok().map(Placement::Replace)
}

pub(crate) fn locate(id: &str, state: &mut EditorState, app: &App, stack: &FontStack) -> bool {
    let reference = if matches!(id, "UiTextFontPingBtn" | "ProjFontPrimaryPingBtn") { stack.primary.as_ref() }
        else if let Some(index) = id.strip_prefix("ProjFontPing_").or_else(|| id.strip_prefix("UiTextFbPing_")).and_then(|index| index.parse::<usize>().ok()) { stack.fallback.get(index) }
        else { return false; };
    if let Some(reference) = reference {
        let path = bridge::backend(app).and_then(|bridge| bridge.resolve(app, reference).ok()).map_or_else(|| reference.path.clone(), |font| font.reference.path);
        if let Ok(path) = me_project::contained_file(&state.project_root, std::path::Path::new(&path), "FontMissing") {
            if let Some(parent) = path.parent() { state.open_folder(parent.to_owned()); }
            state.focus_panel = FocusPanel::Project;
            crate::control_actions::inspect_asset(state, path);
        }
    }
    true
}

fn indexed(id: &str, project: bool) -> Option<(&str, usize)> {
    let (action, index) = id.strip_prefix(if project { "ProjFont" } else { "UiTextFb" })?.split_once('_')?;
    Some((action, index.parse().ok()?))
}

pub(crate) fn change_stack(id: &str, stack: &mut FontStack, project: bool, app: &App) -> bool {
    match id {
        "ProjFontPrimaryClearBtn" | "UiTextFontResetBtn" | "UiTextFontRestoreDefaultBtn" => { if stack.primary.take().is_none() { return false; } }
        "UiTextFbClearAllBtn" => stack.fallback.clear(),
        "ProjFontPurgeBrokenBtn" => {
            let Some(bridge) = bridge::backend(app) else { return false; };
            if stack.primary.as_ref().is_some_and(|font| bridge.resolve(app, font).is_err()) { stack.primary = None; }
            stack.fallback.retain(|font| bridge.resolve(app, font).is_ok());
        }
        _ => match indexed(id, project) {
            Some(("Up", index)) if index > 0 && index < stack.fallback.len() => stack.fallback.swap(index - 1, index),
            Some(("Down", index)) if index < stack.fallback.len().saturating_sub(1) => stack.fallback.swap(index, index + 1),
            Some(("Remove", index)) if index < stack.fallback.len() => { stack.fallback.remove(index); }
            _ => return false,
        },
    }
    true
}

pub(crate) fn choose(state: &mut EditorState, app: &mut App, target: Target, reference: Option<FontRef>) {
    if state.is_playing { return; }
    match target {
        Target::Project(place) => {
            if font_settings_ui::active(state) { font_settings_ui::pick(state, app, place, reference); }
        }
        Target::Text(entity, place) => {
            let Some(backend) = bridge::backend(app) else { return; };
            let Some(mut stack) = bridge::text_stack(app, entity) else { return; };
            let removing = reference.is_none();
            if !place.apply(&mut stack, reference) { return; }
            bridge::deduplicate(&mut stack, |font| backend.resolve(app, font).ok()?.key());
            let label = match place {
                Placement::Primary if removing => "Reset UI Text Font",
                Placement::Primary => "Set UI Text Font",
                Placement::Add => "Add UI Text Fallback Font",
                Placement::Replace(_) if removing => "Remove UI Text Fallback Font",
                Placement::Replace(_) => "Set UI Text Fallback Font",
                Placement::Rebind => "Rebind UI Text Font GUID",
            };
            commit(state, app, entity, stack, label);
        }
    }
}

fn commit(state: &mut EditorState, app: &mut App, entity: Entity, stack: FontStack, label: &str) {
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) || state.inspected_entity() != Some(entity) { return; }
    if bridge::text_stack(app, entity).is_none_or(|old| old == stack) { return; }
    if let Some(edit) = bridge::text_edit(app, entity, stack) { crate::canvas_ops::edit_components(state, app, entity, label, [edit]); }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if picker::command(id, state, app) { return true; }
    if id == "Fold_UiTextFallbacks" { state.font_ui.local_folded = !state.font_ui.local_folded; return true; }
    let Some(entity) = state.inspected_entity() else { return false; };
    if id.starts_with("Btn_FontSourceSelect") {
        if let Some(target) = sources(app, entity).into_iter().find_map(|(key, _, target)| (key == id).then_some(target)).flatten() {
            state.select_entity(Some(target), app);
        }
        return true;
    }
    if !id.starts_with("UiTextFont") && !id.starts_with("UiTextFb") && id != "UiTextMissingGlyphAddBtn" { return false; }
    state.font_ui.focus = Some(id.into());
    let Some(mut stack) = bridge::text_stack(app, entity) else { return true; };
    if locate(id, state, app, &stack) { return true; }
    if state.is_playing || state.locked_entities.contains(&entity.to_bits()) { return true; }
    if let Some(place) = picker_action(id, false) { return open_picker(state, Target::Text(entity, place), id); }
    if change_stack(id, &mut stack, false, app) {
        commit(state, app, entity, stack, match id {
            "UiTextFbClearAllBtn" => "Clear UI Text Fallback Fonts",
            _ if id.starts_with("UiTextFbRemove_") => "Remove UI Text Fallback Font",
            _ if id.starts_with("UiTextFb") => "Reorder UI Text Fallback Fonts",
            _ => "Reset UI Text Font",
        });
    }
    true
}

fn sources(app: &App, entity: Entity) -> Vec<(&'static str, &'static str, Option<Entity>)> {
    let mut rows = Vec::new();
    if app.world.get::<UiInputField>(entity).is_some() {
        rows.push(("Btn_FontSourceSelectInputText", "Input Text · IME and caret", CanvasBindingSlot::InputText.resolve(&app.world, entity).ok()));
        rows.push(("Btn_FontSourceSelectPlaceholder", "Placeholder", CanvasBindingSlot::InputPlaceholder.resolve(&app.world, entity).ok()));
    }
    if app.world.get::<UiDropdown>(entity).is_some() {
        rows.push(("Btn_FontSourceSelectDropdownCaption", "Caption · Options inherit this chain", CanvasBindingSlot::DropdownCaptionText.resolve(&app.world, entity).ok()));
    }
    if app.world.get::<UiButton>(entity).is_some() && app.world.get::<UiInputField>(entity).is_none() {
        let label = app.world.get::<UiText>(entity).map(|_| entity).or_else(|| {
            #[allow(deprecated)]
            app.world.iter_entities().filter(|child| child.get::<ParentEntity>().is_some_and(|parent| parent.0 == entity) && child.get::<UiText>().is_some())
                .min_by_key(|child| (child.get::<me_ecs::HierarchyOrder>().map(|order| order.0).unwrap_or(u32::MAX), child.id())).map(|child| child.id())
        });
        rows.push(("Btn_FontSourceSelectBtnLabel", "Button Label", label));
    }
    rows
}

pub(crate) fn build_sources(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    for (index, (id, title, target)) in sources(app, entity).into_iter().enumerate() {
        let name = match id { "Btn_FontSourceSelectBtnLabel" => "UiBtnFontSourceRow", "Btn_FontSourceSelectDropdownCaption" => "DropdownFontSourceCard", _ => "InputFontSourceCard" };
        let line = row(tree, parent, &format!("{name}::{index}"), 24.0, 0.0);
        let display = target.and_then(|target| bridge::text_stack(app, target)?.primary)
            .map_or_else(|| title.to_owned(), |font| format!("{title} · {}", font.path));
        button(tree, state, line, id, &display, None, target.is_some(), false);
    }
    if app.world.get::<ContentSizeFitter>(entity).is_some() && app.world.get::<UiText>(entity).is_some() {
        label(tree, parent, "FitterFontMetricsHint", "Font metrics drive preferred width and height", pk::MUTED);
    }
}

pub(crate) fn drop_asset(state: &mut EditorState, app: &mut App, id: &str, path: &std::path::Path) -> bool {
    if !crate::font_importer::recognizes(path) { return false; }
    let target = match id {
        "UiTextFontPickBtn" => state.inspected_entity().map(|entity| Target::Text(entity, Placement::Primary)),
        "ProjFontPrimaryPickBtn" if font_settings_ui::active(state) => Some(Target::Project(Placement::Primary)),
        _ => None,
    };
    let Some(target) = target else { return false; };
    let Some(backend) = bridge::backend(app) else { return true; };
    let relative = state.rel_path(path);
    if let Some(face) = backend.choices(app).into_iter().find(|face| face.reference.path == relative) {
        choose(state, app, target, Some(face.reference));
    }
    true
}

pub(crate) fn hierarchy_issue(app: &App, entity: Entity) -> bool {
    bridge::backend(app).is_some_and(|backend| bridge::text_stack(app, entity).is_some_and(|stack|
        stack.primary.iter().chain(&stack.fallback).any(|item| backend.resolve(app, item).is_err())))
}

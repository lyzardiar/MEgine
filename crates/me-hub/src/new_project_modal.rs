use crate::{diagnostics_view::WrappedLabel, path_fmt::{clean_error_text, middle_elide_path, text_width}, shell::*, state::{Draft, Modal, Prompt}, templates::{self, Card, GRID_WIDTH, TemplatePage}};
use me_project::{Role, same_directory};
use me_ui::{Align, FlexDir, TextAlign, UiNodeId, UiStyle, WidgetKind};
use std::path::Path;

struct Metrics {
    grid: bool,
    compact: bool,
    padding: f32,
    gap: f32,
    title: f32,
    card: f32,
    card_gap: f32,
    field_label: f32,
    field: f32,
    engine: f32,
    choices: f32,
    preview: f32,
    actions: f32,
}

impl Metrics {
    fn new(width: f32, height: f32) -> Self {
        if width >= GRID_WIDTH {
            Self { grid: true, compact: false, padding: 12.0, gap: 4.0, title: 26.0, card: 52.0, card_gap: 5.0,
                field_label: 18.0, field: 30.0, engine: 27.0, choices: 25.0, preview: 20.0, actions: 30.0 }
        } else if height >= 540.0 {
            Self { grid: false, compact: false, padding: 10.0, gap: 4.0, title: 24.0, card: 44.0, card_gap: 4.0,
                field_label: 15.0, field: 28.0, engine: 26.0, choices: 26.0, preview: 20.0, actions: 30.0 }
        } else {
            Self { grid: false, compact: true, padding: 6.0, gap: 3.0, title: 22.0, card: 37.0, card_gap: 3.0,
                field_label: 14.0, field: 26.0, engine: 24.0, choices: 24.0, preview: 18.0, actions: 27.0 }
        }
    }
}

pub fn build(ui: &mut Ui<'_>, root: UiNodeId, width: f32, height: f32) {
    let Some(modal) = &ui.state.modal else { return; };
    let overlay = ui.panel(root, "HubModalBackdrop", UiStyle { width: Some(width), height: Some(height), absolute_pos: Some([0.0, 0.0]),
        popup: true, fill_color: [0.0, 0.0, 0.0, 0.58], align_items: Some(Align::Center), justify: Some(Align::Center), corner_radius: 0.0, ..Default::default() });
    let metrics = Metrics::new(width, height);
    let is_new = matches!(modal, Modal::New(_));
    let (pane_width, padding, gap) = if is_new { ((width - 32.0).clamp(320.0, 680.0), metrics.padding, metrics.gap) }
        else { ((width - 48.0).min(560.0), 12.0, 4.0) };
    let id = match modal { Modal::New(_) => "NewProjectModal", Modal::Path { .. } => "HubPathModal", Modal::Binding { .. } => "HubBindingModal" };
    let pane = ui.panel(overlay, id, UiStyle {
        width: Some(pane_width), padding, gap, border_width: 1.0, border_color: EDGE, corner_radius: 5.0, shadow_blur: 4.0, fill_color: DETAIL, ..Default::default()
    });
    let content_width = pane_width - 2.0 * padding;
    match modal {
        Modal::New(draft) => new_project(ui, pane, draft, &metrics, content_width),
        Modal::Path { kind, value, duplicate } => path_prompt(ui, pane, *kind, value, *duplicate, content_width),
        Modal::Binding { draft, .. } => crate::binding_view::confirmation(ui, pane, draft, content_width),
    }
}

fn new_project(ui: &mut Ui<'_>, pane: UiNodeId, draft: &Draft, metrics: &Metrics, content_width: f32) {
    template_picker(ui, pane, draft, metrics);

    let target = draft.target();
    let enabled = !draft.busy;
    let blank_name = draft.name.trim().is_empty();
    let field = |grow, invalid| FieldStyle { grow, invalid: enabled && invalid, enabled };
    ui.label(pane, "NewProjNameInput::label", "Project Name", MUTED, 11.0, metrics.field_label);
    ui.input_sized(pane, "NewProjNameInput", &draft.name, "Enter a name", field(false, blank_name), metrics.field);
    ui.label(pane, "NewProjParentInput::label", "Parent Folder", MUTED, 11.0, metrics.field_label);
    let parent = ui.row(pane, "NewProjParent", Some(metrics.field), CLEAR);
    let state = ui.state;
    let preedit_width = |id| if state.focus == id { text_width(&state.ime.preedit, 12.0) + 6.0 } else { 0.0 };
    let parent_text = middle_elide_path(draft.parent_path(), content_width - 108.0 - preedit_width("NewProjParentInput"), 12.0);
    ui.input_sized(parent, "NewProjParentInput", &parent_text, "Absolute folder path", field(true, false), metrics.field);
    ui.button(parent, "NewProjBrowseBtn", "Browse…", (Some(86.0), metrics.field), CARD, enabled);
    ui.label(pane, "NewProjFolderInput::label", "Folder Name", MUTED, 11.0, metrics.field_label);
    let folder_text = middle_elide_path(Path::new(&draft.folder), content_width - 16.0 - preedit_width("NewProjFolderInput"), 12.0);
    ui.input_sized(pane, "NewProjFolderInput", &folder_text, "Folder name", field(false, !blank_name && target.is_err()), metrics.field);

    let choices = ui.state.snapshot.engines(Role::Cli);
    let engine = choices.iter().find(|engine| draft.engine.as_ref().is_some_and(|selected| same_directory(selected, &engine.root)));
    let label = engine.map_or_else(|| "Select Engine Installation ▾".into(), |engine| format!("Engine: {} [{}] ▾", engine.manifest.engine_version, engine.manifest.build_id));
    ui.button(pane, "NewProjEnginePickBtn", &label, (None, metrics.engine), CARD, enabled);
    if draft.engine_menu && !choices.is_empty() {
        let row = ui.row(pane, "NewProjEngineChoices", Some(metrics.choices), CLEAR);
        for (index, engine) in choices.iter().enumerate().skip(draft.engine_offset).take(3) {
            ui.button(row, &format!("NewProjEngineChoice_{index}"), &engine.manifest.build_id, (Some(137.0), metrics.choices), CARD, enabled);
        }
        if choices.len() > 3 { ui.button(row, "NewProjEngineNext", "More…", (Some(65.0), metrics.choices), CARD, enabled); }
    }
    preview(ui, pane, draft, &target, metrics, content_width);

    let actions = ui.panel(pane, "NewProjectModal::actions", UiStyle { direction: FlexDir::Row, height: Some(metrics.actions), flex_shrink: 0.0,
        gap: 6.0, align_items: Some(Align::Center), justify: Some(Align::End), ..Default::default() });
    let can_create = enabled && target.is_ok() && engine.is_some();
    ui.button(actions, "HubModalCancel", "Cancel", (Some(74.0), metrics.actions), CARD, enabled);
    ui.button(actions, "NewProjCreateOnlyBtn", "Create Only", (Some(111.0), metrics.actions), CARD, can_create);
    ui.button(actions, "NewProjCreateOpenBtn", "Create & Open", (Some(122.0), metrics.actions), PINK, can_create);
}

fn template_picker(ui: &mut Ui<'_>, pane: UiNodeId, draft: &Draft, metrics: &Metrics) {
    let header = ui.row(pane, "NewProjectModal::header", Some(metrics.title), CLEAR);
    ui.label_box(header, "NewProjectModal::title", "New Project", UiStyle { height: Some(metrics.title), flex_grow: 1.0, text_color: TEXT, ..Default::default() }, 18.0);
    let selected_page = draft.template_page();
    for page in TemplatePage::ALL {
        let selected = selected_page == page;
        ui.action(header, page.id(), UiStyle { width: Some(78.0), height: Some(metrics.title), flex_shrink: 0.0, border_width: 1.0,
            border_color: if selected { CYAN } else { EDGE }, fill_color: if selected { SELECTED } else { CARD }, corner_radius: 3.0,
            text_color: TEXT, text_align: TextAlign::Center, ..Default::default() }, !draft.busy, WidgetKind::Button { label: page.label().into(), hovered: false, pressed: false });
    }
    let cards = ui.panel(pane, "NewProjectTemplates", UiStyle { gap: metrics.card_gap, flex_shrink: 0.0, ..Default::default() });
    if metrics.grid {
        for (index, items) in selected_page.cards().chunks(2).enumerate() {
            let row = ui.panel(cards, &format!("NewProjectTemplates::row_{index}"), UiStyle { direction: FlexDir::Row,
                height: Some(metrics.card), gap: metrics.card_gap, flex_shrink: 0.0, ..Default::default() });
            for card in items { template_card(ui, row, card, draft, metrics); }
        }
    } else {
        for card in selected_page.cards() { template_card(ui, cards, card, draft, metrics); }
    }
    if draft.template == me_project::ProjectTemplate::CavernLantern {
        let gameplay = ui.panel(pane, "NewProjSampleGameplay", UiStyle { padding: 5.0, gap: 0.0, flex_shrink: 0.0,
            border_width: 1.0, border_color: EDGE, corner_radius: 3.0, fill_color: CARD, ..Default::default() });
        ui.label(gameplay, "NewProjSampleGameplay::title", "Gameplay", TEXT, 12.0, 18.0);
        ui.label(gameplay, "NewProjSampleGameplay::goal", "Collect two Lumite crystals, choose Infuse Lantern in the Bag, then jump to the altar on the right.", TEXT, 11.0, 18.0);
        ui.label(gameplay, "NewProjSampleGameplay::keyboard", "Move A / D or ← / →   ·   Jump W / Space   ·   Bag I / B   ·   Pause P", MUTED, 11.0, 18.0);
        ui.label(gameplay, "NewProjSampleGameplay::gamepad", "Gamepad   ·   Move Stick / D-pad   ·   Jump South   ·   Bag North   ·   Pause Start", MUTED, 11.0, 18.0);
    }
}

fn template_card(ui: &mut Ui<'_>, parent: UiNodeId, item: &Card, draft: &Draft, metrics: &Metrics) {
    let Card { template, id, summary } = *item;
    let (badge, tint) = templates::badge(Some(template));
    let selected = template == draft.template;
    let card = ui.action(parent, id, UiStyle { width: metrics.grid.then_some(0.0), height: Some(metrics.card), flex_grow: if metrics.grid { 1.0 } else { 0.0 },
        flex_shrink: 0.0, padding: 4.0, gap: 0.0, justify: Some(Align::Center), corner_radius: 3.0, border_width: 1.0,
        border_color: if selected { tint } else { EDGE }, fill_color: if selected { SELECTED } else { CARD }, ..Default::default() }, !draft.busy, WidgetKind::Panel);
    let header = ui.row(card, &format!("{id}::header"), Some(16.0), CLEAR);
    ui.styled_label(header, &format!("{id}::badge"), badge, UiStyle { width: Some(34.0), height: Some(16.0),
        flex_shrink: 0.0, fill_color: SURFACE, border_width: 1.0, border_color: tint, corner_radius: 3.0,
        text_align: TextAlign::Center, text_color: if draft.busy { MUTED } else { tint }, ..Default::default() }, 10.0);
    ui.styled_label(header, &format!("{id}::title"), template.display_name(), UiStyle { flex_grow: 1.0, height: Some(16.0),
        text_align: TextAlign::Left, ellipsis: true, text_color: if draft.busy { MUTED } else { TEXT }, ..Default::default() }, if metrics.compact { 12.0 } else { 13.0 });
    ui.styled_label(card, &format!("{id}::summary"), summary, UiStyle { height: Some(if metrics.compact { 13.0 } else { 16.0 }),
        text_align: TextAlign::Left, ellipsis: true, text_color: MUTED, flex_shrink: 0.0, ..Default::default() }, if metrics.compact { 10.5 } else { 11.0 });
}

fn preview(ui: &mut Ui<'_>, pane: UiNodeId, draft: &Draft, target: &me_project::Result<std::path::PathBuf>, metrics: &Metrics, width: f32) {
    let id = "NewProjTargetPreview";
    if draft.busy {
        ui.label(pane, id, "Creating project via me-cli…", MUTED, 11.0, metrics.preview);
    } else if let Some(error) = target.as_ref().err().or(ui.state.modal_error.as_ref()) {
        let label = WrappedLabel::for_error_with_limit(error, None, width, 11.0, 2);
        preview_lines(ui, pane, id, &label, RED, metrics.compact);
    } else if let Ok(target) = target {
        let path_width = width - 8.0 - text_width("Target: ", 11.0);
        let path = middle_elide_path(&target.join(me_project::PROJECT_FILE), path_width, 11.0);
        let folder = target.file_name().map(|name| name.to_string_lossy());
        if folder.as_deref() == path.rsplit(['/', '\\']).nth(1) {
            ui.label(pane, id, &format!("Target: {path}"), MUTED, 11.0, metrics.preview);
        } else {
            let path = middle_elide_path(target, path_width, 11.0);
            let label = WrappedLabel::new(&format!("Target: {path}\n{}", me_project::PROJECT_FILE), width, 11.0, 2);
            preview_lines(ui, pane, id, &label, MUTED, metrics.compact);
        }
    }
}

fn preview_lines(ui: &mut Ui<'_>, pane: UiNodeId, id: &str, label: &WrappedLabel, color: Color, compact: bool) {
    let row = ui.panel(pane, "NewProjectModal::preview", UiStyle { gap: 0.0, flex_shrink: 0.0, ..Default::default() });
    ui.wrapped_label_sized(row, id, label, color, if compact { 16.0 } else { 17.0 });
}

fn path_prompt(ui: &mut Ui<'_>, pane: UiNodeId, kind: Prompt, value: &str, duplicate: bool, content_width: f32) {
    ui.label(pane, "HubPathModal::title", kind.title(), TEXT, 17.0, 27.0);
    if kind == Prompt::Remove {
        ui.label(pane, "HubRemoveRecord::confirm", "Remove the selected project from your Hub list?", TEXT, 12.0, 26.0);
    } else {
        let row = ui.row(pane, "HubPathField", Some(32.0), CLEAR);
        let placeholder = match kind { Prompt::Scene => "Project-relative scene path", Prompt::OfflinePackage => "Path to a .me-engine.zip package", _ => "Enter path" };
        ui.input(row, "HubPathInput", &clean_error_text(value), placeholder, FieldStyle { grow: true, invalid: ui.state.modal_error.is_some(), enabled: true });
        ui.button(row, "HubPathBrowse", "Browse…", (Some(85.0), 28.0), CARD, true);
    }
    let mut detected = None;
    if let Some(err) = &ui.state.modal_error {
        let select_root = err.code == "SelectProjectRoot";
        if select_root { detected = detected_root(value); }
        let label = WrappedLabel::for_error(err, detected.as_deref(), content_width, 11.0);
        ui.wrapped_label(pane, "HubPathModal::error", &label, if select_root { AMBER } else { RED });
    }
    let buttons = ui.row(pane, "HubPathModal::actions", Some(30.0), CLEAR);
    ui.button(buttons, "HubModalCancel", "Cancel", (Some(72.0), 28.0), CARD, true);
    if duplicate { ui.button(buttons, "HubRelocateMerge", "Focus Existing & Remove Old Missing Row", (Some(253.0), 28.0), PINK, true); }
    else {
        let label = match kind { Prompt::Remove => "Remove Record", Prompt::OfflinePackage => "Preview", _ => "Confirm" };
        ui.button(buttons, "ConfirmPath", label, (Some(115.0), 28.0), PINK, kind == Prompt::Remove || !value.trim().is_empty());
    }
    if detected.is_some() {
        ui.button(buttons, "HubImportDetected", "Import Detected Root", (Some(150.0), 28.0), CARD, true);
    }
}

pub fn detected_root(value: &str) -> Option<std::path::PathBuf> {
    let root = std::path::Path::new(value.trim()).ancestors().skip(1).find(|path| path.join(me_project::PROJECT_FILE).is_file())?;
    me_project::Project::open(root).ok().map(|project| project.root)
}

use crate::{shell::*, state::{Draft, Modal, Prompt}};
use me_project::{ProjectTemplate, Role, same_directory};
use me_ui::{Align, FlexDir, UiNodeId, UiStyle, WidgetKind};

pub fn build(ui: &mut Ui<'_>, root: UiNodeId, width: f32, height: f32) {
    let Some(modal) = &ui.state.modal else { return; };
    let overlay = ui.panel(root, "HubModalBackdrop", UiStyle { width: Some(width), height: Some(height), absolute_pos: Some([0.0, 0.0]),
        popup: true, fill_color: [0.0, 0.0, 0.0, 0.58], align_items: Some(Align::Center), justify: Some(Align::Center), corner_radius: 0.0, ..Default::default() });
    let narrow = width < 760.0;
    let pane = ui.panel(overlay, if matches!(modal, Modal::New(_)) { "NewProjectModal" } else { "HubPathModal" }, UiStyle {
        width: Some((width - 48.0).min(if matches!(modal, Modal::New(_)) { 680.0 } else { 560.0 })), padding: 12.0, gap: 4.0,
        border_width: 1.0, border_color: EDGE, corner_radius: 5.0, shadow_blur: 4.0, fill_color: DETAIL, ..Default::default()
    });
    match modal {
        Modal::New(draft) => new_project(ui, pane, draft, narrow, height),
        Modal::Path { kind, value, duplicate } => path_prompt(ui, pane, *kind, value, *duplicate),
    }
}

fn new_project(ui: &mut Ui<'_>, pane: UiNodeId, draft: &Draft, narrow: bool, height: f32) {
    ui.label(pane, "NewProjectModal::title", "New Project", TEXT, 18.0, 28.0);
    let cards = ui.panel(pane, "NewProjectTemplates", UiStyle { direction: if narrow { FlexDir::Column } else { FlexDir::Row }, gap: 5.0, ..Default::default() });
    for (template, id, title, summary, tint) in [
        (ProjectTemplate::Canvas2D, "TemplateCard_2D", "Canvas 2D Starter", "Orthographic camera, 4 Sprites, Canvas HUD and script SDK", CYAN),
        (ProjectTemplate::Basic3D, "TemplateCard_3D", "Basic 3D", "Perspective camera, directional light, ground and HeroCube", PURPLE),
    ] {
        let card_height = if narrow && height < 520.0 { 43.0 } else { 53.0 };
        let card = ui.action(cards, id, UiStyle { height: Some(card_height), flex_grow: if narrow { 0.0 } else { 1.0 },
            padding: 4.0, gap: 0.0, border_width: 1.0, border_color: if template == draft.template { tint } else { EDGE },
            fill_color: if template == draft.template { SELECTED } else { CARD }, ..Default::default() }, !draft.busy, WidgetKind::Panel);
        ui.label(card, &format!("{id}::label"), title, tint, 13.0, 20.0);
        ui.label(card, &format!("{id}::summary"), summary, TEXT, 11.0, 16.0);
    }
    ui.label(pane, "NewProjNameInput::label", "Project Name", MUTED, 11.0, 15.0);
    ui.input(pane, "NewProjNameInput", &draft.name, "Enter a name", FieldStyle { grow: false, invalid: false, enabled: !draft.busy });
    ui.label(pane, "NewProjParentInput::label", "Parent Folder", MUTED, 11.0, 15.0);
    let parent = ui.row(pane, "NewProjParent", Some(30.0), CLEAR);
    ui.input(parent, "NewProjParentInput", &draft.parent, "Absolute folder path", FieldStyle { grow: true, invalid: false, enabled: !draft.busy });
    ui.button(parent, "NewProjBrowseBtn", "Browse…", (Some(86.0), 29.0), CARD, !draft.busy);
    ui.label(pane, "NewProjFolderInput::label", "Folder Name", MUTED, 11.0, 15.0);
    let target = draft.target();
    let exists = target.as_ref().is_err_and(|err| err.code == "DestinationExists");
    ui.input(pane, "NewProjFolderInput", &draft.folder, "Folder name", FieldStyle { grow: false, invalid: exists, enabled: !draft.busy });
    let engine = ui.state.snapshot.engines(Role::Cli).into_iter()
        .find(|engine| draft.engine.as_ref().is_some_and(|selected| same_directory(selected, &engine.root)));
    let label = engine.map_or_else(|| "Select Engine Installation ▾".into(), |engine| format!("{} [{}] ▾", engine.manifest.engine_version, engine.manifest.build_id));
    ui.button(pane, "NewProjEnginePickBtn", &label, (None, 26.0), CARD, !draft.busy);
    if draft.engine_menu {
        let choices = ui.state.snapshot.engines(Role::Cli);
        let row = ui.row(pane, "NewProjEngineChoices", Some(27.0), CLEAR);
        for (index, engine) in choices.iter().enumerate().skip(draft.engine_offset).take(3) {
            ui.button(row, &format!("NewProjEngineChoice_{index}"), &engine.manifest.build_id, (Some(137.0), 25.0), CARD, !draft.busy);
        }
        if choices.len() > 3 { ui.button(row, "NewProjEngineNext", "More…", (Some(65.0), 25.0), CARD, !draft.busy); }
    }
    let text = if draft.busy { "Creating project via me-cli…".into() }
        else if let Some(error) = &ui.state.modal_error { error.to_string() }
        else if let Ok(target) = &target { target.join("meproject.ron").display().to_string() }
        else if draft.name.is_empty() && draft.folder.is_empty() { "Project destination".into() }
        else { target.as_ref().expect_err("invalid target").to_string() };
    ui.label(pane, "NewProjTargetPreview", &text, if ui.state.modal_error.is_some() || exists { RED } else { MUTED }, 11.0, 23.0);
    let actions = ui.row(pane, "NewProjectModal::actions", Some(31.0), CLEAR);
    let enabled = target.is_ok() && engine.is_some() && !draft.busy;
    ui.button(actions, "HubModalCancel", "Cancel", (Some(74.0), 29.0), CARD, !draft.busy);
    ui.button(actions, "NewProjCreateOnlyBtn", "Create Only", (Some(111.0), 29.0), CARD, enabled);
    ui.button(actions, "NewProjCreateOpenBtn", "Create & Open", (Some(122.0), 29.0), PINK, enabled);
}

fn path_prompt(ui: &mut Ui<'_>, pane: UiNodeId, kind: Prompt, value: &str, duplicate: bool) {
    ui.label(pane, "HubPathModal::title", kind.title(), TEXT, 17.0, 27.0);
    if kind == Prompt::Remove {
        ui.label(pane, "HubRemoveRecord::confirm", "Remove the selected project from your Hub list?", TEXT, 12.0, 26.0);
    } else {
        let row = ui.row(pane, "HubPathField", Some(32.0), CLEAR);
        ui.input(row, "HubPathInput", value, if kind == Prompt::Scene { "Project-relative scene path" } else { "Enter path" }, FieldStyle { grow: true, invalid: ui.state.modal_error.is_some(), enabled: true });
        ui.button(row, "HubPathBrowse", "Browse…", (Some(85.0), 28.0), CARD, true);
    }
    if let Some(err) = &ui.state.modal_error {
        ui.label(pane, "HubPathModal::error", &err.to_string(), if err.code == "SelectProjectRoot" { AMBER } else { RED }, 11.0, 22.0);
    }
    let buttons = ui.row(pane, "HubPathModal::actions", Some(30.0), CLEAR);
    ui.button(buttons, "HubModalCancel", "Cancel", (Some(72.0), 28.0), CARD, true);
    if duplicate { ui.button(buttons, "HubRelocateMerge", "Focus Existing & Remove Old Missing Row", (Some(253.0), 28.0), PINK, true); }
    else { ui.button(buttons, "ConfirmPath", if kind == Prompt::Remove { "Remove Record" } else { "Confirm" }, (Some(115.0), 28.0), PINK, kind == Prompt::Remove || !value.trim().is_empty()); }
    if ui.state.modal_error.as_ref().is_some_and(|err| err.code == "SelectProjectRoot") && detected_root(value).is_some() {
        ui.button(buttons, "HubImportDetected", "Import Detected Root", (Some(150.0), 28.0), CARD, true);
    }
}

pub fn detected_root(value: &str) -> Option<std::path::PathBuf> {
    std::path::Path::new(value.trim()).ancestors().skip(1).take(2).find_map(|path| {
        me_project::Project::open(path).ok().map(|project| project.root)
    })
}

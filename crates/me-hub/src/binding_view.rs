use crate::{binding::{Draft, Target}, path_fmt::{display_path, middle_elide_path, text_width, wrap_text}, shell::{AMBER, CARD, CLEAR, MUTED, PINK, ProjectBinding, RED, TEXT, Ui}, state::{BindingIntent, ProjectRow}};
use me_project::Project;
use me_ui::UiNodeId;

pub(crate) fn details(ui: &mut Ui<'_>, parent: UiNodeId, row: &ProjectRow, project: &Project, width: f32) {
    if ui.state.binding_locked(&row.entry.root) {
        let status = if ui.state.binding_committing() { "Verifying project engine binding…" } else { "Refreshing project details…" };
        ui.label(parent, "HubBindingProgress", status, AMBER, 12.0, 24.0);
        return;
    }
    if let Some(error) = ui.state.binding_error(&row.entry.root) {
        lines(ui, parent, "HubBindingError", &crate::path_fmt::clean_error_text(&error.to_string()), width, RED, 3);
    }
    let Some(observed) = ui.state.observed_binding(row) else { return; };
    let mut targets = ui.state.binding_targets(project).peekable();
    if targets.peek().is_some() {
        let open = ui.state.binding_menu_open();
        ui.button(parent, "HubSwitchEngineBtn", if open { "Switch Engine ▴" } else { "Switch Engine ▾" }, (None, 27.0), CARD, true);
        ui.bind_engine_action("HubSwitchEngineBtn", ProjectBinding::SwitchMenu(observed.clone()));
        if open {
            for (index, target) in targets.enumerate() {
                let id = format!("HubSwitchEngineChoice_{index}");
                let build = identity(&target);
                let path = middle_elide_path(&target.root, width - text_width(&build, 12.0) - 25.0, 12.0);
                let label = if path.is_empty() { build.clone() } else { format!("{build} · {path}") };
                let button = ui.button(parent, &id, &label, (None, 27.0), CARD, true);
                ui.accessible_label(button, &format!("{build} · {}", display_path(&target.root)));
                ui.bind_engine_action(&id, ProjectBinding::ChangeEngine(BindingIntent { project: observed.clone(), target, rollback: false }));
            }
        }
    }
    if let Some(target) = ui.state.binding_rollback_target(row, project) {
        ui.button(parent, "HubRollbackEngineBtn", "Roll Back Engine…", (None, 27.0), CARD, true);
        ui.bind_engine_action("HubRollbackEngineBtn", ProjectBinding::ChangeEngine(BindingIntent { project: observed, target, rollback: true }));
    }
}

pub(crate) fn confirmation(ui: &mut Ui<'_>, parent: UiNodeId, draft: &Draft, width: f32) {
    let action = if draft.rollback { "Roll Back Engine" } else { "Switch Engine" };
    ui.label(parent, "HubBindingTitle", action, TEXT, 17.0, 27.0);
    lines(ui, parent, "HubBindingProject", &display_path(&draft.root), width, MUTED, 2);
    target_lines(ui, parent, "HubBindingFrom", "From", &draft.from, width);
    target_lines(ui, parent, "HubBindingTo", "To", &draft.to, width);
    let requirement = if draft.pinned { "The project will require this exact engine build." } else { "Restore the version requirement and the previous installation preference." };
    lines(ui, parent, "HubBindingRequirement", requirement, width, MUTED, 2);
    let buttons = ui.row(parent, "HubBindingActions", Some(32.0), CLEAR);
    ui.button(buttons, "HubBindingCancel", "Cancel", (Some(88.0), 28.0), CARD, true);
    ui.button(buttons, "HubBindingConfirm", action, (Some(142.0), 28.0), PINK, true);
    if let Some((id, token)) = ui.state.binding_confirmation_stamp() {
        ui.bind_engine_action("HubBindingCancel", ProjectBinding::BindingConfirmation(id, token));
        ui.bind_engine_action("HubBindingConfirm", ProjectBinding::BindingConfirmation(id, token));
    }
}

fn identity(target: &Target) -> String { format!("{} [{}]", target.version, target.build) }

fn target_lines(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, heading: &str, target: &Target, width: f32) {
    lines(ui, parent, id, &format!("{heading} · {}", identity(target)), width, TEXT, 2);
    lines(ui, parent, &format!("{id}Path"), &display_path(&target.root), width, MUTED, 2);
}

fn lines(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, text: &str, width: f32, color: [f32; 4], max: usize) {
    for (index, line) in wrap_text(text, width - 12.0, 12.0, max).iter().enumerate() {
        let name = if index == 0 { id.to_owned() } else { format!("{id}::{index}") };
        ui.label(parent, &name, line, color, 12.0, 18.0);
    }
}

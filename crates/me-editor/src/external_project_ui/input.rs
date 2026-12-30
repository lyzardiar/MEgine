use super::*;
use crate::keyboard::EditorKeyInput;
use me_ui::UiTree;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) {
    use Folder::*;
    let ui = &mut state.external_projects;
    if let Some(Dialog::CreatorColor(picker)) = &ui.dialog {
        match name {
            "ExternalColorConfirm" => {
                let color = picker.hex();
                if let Some(form) = ui.link.as_mut().and_then(|link| link.form.as_mut())
                    && let Some(original) = form.color_preview()
                    && format!("{original:08X}") != color
                {
                    form.set("color", color);
                }
            }
            "ExternalCancel" => {}
            _ => return,
        }
        ui.dialog = None;
        ui.focus("LinkPickColor");
        return;
    }
    if name == "LinkPickColor" {
        if ui.dialog.is_none() && ui.editing_link() && !ui.link_busy() && !ui.registry.busy()
            && let Some(rgba) = ui.link.as_ref().and_then(|link| link.form.as_ref())
                .and_then(|form| form.color_preview())
        {
            ui.release_pointer();
            ui.show(Dialog::CreatorColor(view::color::Picker::new(rgba)), "ExternalCancel");
        }
        return;
    }
    if state.external_projects.link_navigation_blocked(name) { return; }
    if matches!(name, "WinCloseBtn" | "ExternalExit") {
        state.window_action = Some(crate::state::WindowAction::Close);
        state.close_menus();
        return;
    }
    let ui = &mut state.external_projects;
    if matches!(name, "Menu_File" | "Menu_Edit") && ui.dialog.is_none() {
        let menu = if name == "Menu_File" { OpenMenu::File } else { OpenMenu::Edit };
        let toggle = state.open_menu == menu;
        state.close_menus();
        if !toggle { state.open_menu = menu; }
        state.external_projects.focus(name);
        return;
    }
    if crate::controls_ctx::press_submenu(name, state) { return; }
    if preferences::command(name, state) { return; }
    if matches!(name, OPEN_NATIVE | OPEN_EXTERNAL | PREFERENCES) { state.close_menus(); }
    let ui = &mut state.external_projects;
    if let Some(value) = ui.copy_values.borrow().get(name).cloned() {
        ui.focus = name.to_owned();
        ui.focused_value = Some(value.clone());
        if name.ends_with("_Copy") { ui.effect = Some(Effect::Copy(value)); }
        return;
    }
    if !name.is_empty() && name != "ExternalOverlay" { ui.focus(name); }
    if name.starts_with("Link") { ui.link_command(name); return; }
    if matches!(name,"ExternalDetailMode"|"ExternalDetailsTab"|"ExternalReferenceMode"|"ExternalReferencesTab")
        && let Some(link)=&mut ui.link {link.editing=false;}
    match name {
        PREFERENCES => {
            ui.preferences();
            ui.focus(PREFETCH);
        }
        OPEN_NATIVE => ui.choose_folder(Native),
        OPEN_EXTERNAL if ui.enabled() => ui.choose_folder(External),
        OPEN_EXTERNAL => ui.preferences(),
        "ExternalCancel" => {
            let restores = !matches!(ui.dialog, Some(Dialog::ProbeReport | Dialog::Disable { .. } | Dialog::Settings | Dialog::Folder(Export)));
            ui.cancel_dialog();
            if restores { focus_file(state); }
        }
        "ExternalBrowse" => {
            if let Some(Dialog::Folder(kind)) = ui.dialog { ui.effect = Some(Effect::Browse(kind)); }
        }
        "ExternalPath" => {}
        "ExternalUseNativeFolderHint" => ui.use_native_folder_hint(),
        "ExternalCreatorLink" => ui.show_read_only_link(),
        "ExternalCreatorLinkConfirm" => ui.confirm_read_only_link(),
        "ExternalCreatorPrev" => ui.creator_scene_page(-1),
        "ExternalCreatorNext" => ui.creator_scene_page(1),
        name if index(name, "ExternalCreatorEntry_").is_some() => {
            ui.choose_creator_scene(index(name, "ExternalCreatorEntry_").unwrap());
        }
        "ExternalSubmit" => {
            let Some(Dialog::Folder(kind)) = ui.dialog else { return; };
            ui.clear_folder_error();
            let entered = ui.path.trim();
            let path = PathBuf::from(entered.strip_prefix('"').and_then(|value| value.strip_suffix('"')).unwrap_or(entered));
            if !path.is_absolute() {
                ui.error = Some("Enter an absolute path.".into());
                ui.focus("ExternalPath");
                return;
            }
            match kind {
                External if ui.enabled() => ui.start_open(path),
                External => {
                    ui.registry.cancel();
                    ui.blocked = None;
                    ui.preferences();
                    ui.error = Some("ADAPTER_DISABLED · Enable an adapter before selecting a project.".into());
                }
                Native => native_preflight(&path, state, app),
                Export => {
                    let result = if ui.is_probe_report() {
                        ui.blocked.as_ref().ok_or_else(|| "The probe report is no longer available.".to_owned()).and_then(|(_, probe)| probe.export_report(&path))
                    } else {
                        ui.session().ok_or_else(|| "The session report is no longer available.".to_owned()).and_then(|session| session.export_report(&path))
                    };
                    match result {
                        Ok(()) => {
                            ui.cancel_dialog();
                            ui.notice = Some(format!("Report saved to {}", path.display()));
                            ui.focus("ExternalExport");
                        }
                        Err(error) => ui.error = Some(error),
                    }
                }
            }
        }
        "ExternalChooseAgain" => ui.choose_folder(External),
        "ExternalRetry" => {
            if let Some((path, _)) = &ui.blocked { ui.start_open(path.clone()); }
            else { ui.refresh(); }
        }
        "ExternalProbeReport" => {
            ui.pages.report = 0;
            ui.report_index = None;
            ui.show(Dialog::ProbeReport, "ExternalExport");
        }
        PREFETCH if matches!(ui.dialog, Some(Dialog::Settings)) => ui.apply_prefetch(!ui.thumbnail_prefetch()),
        "ExternalSettingsRetry" => match ui.retry_setting {
            Some(RetrySetting::Adapter(id, enabled)) => ui.apply_enabled(id, enabled),
            Some(RetrySetting::Prefetch(enabled)) => ui.apply_prefetch(enabled),
            None => {}
        },
        "ExternalDisableConfirm" => {
            if let Some(Dialog::Disable { id }) = ui.dialog { ui.apply_enabled(id, false); }
        }
        "ExternalContinue" => {
            if let Some(Dialog::Choice { root, matches, selected: Some(index) }) = &ui.dialog
                && let Some((declaration, _)) = matches.get(*index) {
                let root = root.clone();
                ui.registry.start_with(root.clone(), declaration.id);
                ui.pending = Some(root);
                ui.show(Dialog::Pending, "ExternalCancel");
            }
        }
        "ExternalClosePreview" => { ui.close(); focus_file(state); }
        "ExternalRefresh" => ui.refresh(),
        "ExternalCancelRefresh" => { ui.registry.cancel(); ui.startup_scene_path = None; ui.reject_link_refresh(); }
        "ExternalExport" => ui.start_export(),
        "ExternalProjectTab" => ui.left_tab = LeftTab::Project,
        "ExternalHierarchyTab" => ui.left_tab = LeftTab::Hierarchy,
        "ExternalDetailsTab" => { ui.content = Content::Details; ui.references = false; ui.pages.details = 0; }
        "ExternalReferencesTab" => { ui.content = Content::Details; ui.references = true; ui.pages.details = 0; }
        "ExternalDetailMode" => { ui.references = false; ui.pages.details = 0; }
        "ExternalReferenceMode" => { ui.references = true; ui.pages.details = 0; }
        "ExternalPreviewTab" => ui.content = Content::Preview,
        "ExternalReportTab" | "ExternalOpenReport" | "ExternalViewReport" => { ui.content = Content::Report; ui.focus("ExternalReportTab"); }
        "ExternalShowAll" => ui.toggle_visibility(None),
        name if index(name, "ExternalNodeVisibility_").is_some() => ui.toggle_visibility(index(name, "ExternalNodeVisibility_")),
        "ExternalFit" => { ui.preview.zoom = None; ui.preview.pan = [0.0, 0.0]; }
        "ExternalActualSize" => { ui.preview.zoom = Some(1.0); ui.preview.pan = [0.0, 0.0]; }
        "ExternalAssetRoot" => {
            if !ui.project_open.remove("assets") { ui.project_open.insert("assets".into()); }
            ui.update_asset_rows();
            ui.pages.assets = 0;
        }
        "ExternalScenesMode" => { ui.project_scenes = true; ui.pages.scenes = 0; }
        "ExternalAssetsMode" => ui.project_scenes = false,
        "ExternalClearAssetSearch" => { ui.asset_query.clear(); ui.search_assets(); ui.focus("ExternalAssetSearch"); }
        "ExternalAssetMore" => {
            let window = ui.project_scroll.get();
            set_project_page(ui, window.step(window.count.max(1) as isize));
        }
        "ExternalHierarchyMore" => {
            let window = ui.hierarchy_scroll.get();
            ui.pages.nodes = window.step(window.count.max(1) as isize);
        }
        "ExternalDetailsMore" => ui.pages.details += 1,
        "ExternalReportMore" => ui.pages.report += 1,
        "ExternalLocate" => {
            if let Some(index) = ui.report_index { locate_issue(ui, index); }
        }
        name if name.starts_with("ExternalSeverity_") => {
            ui.report_filter = ["all", "info", "warning", "error"].into_iter().find(|filter| name.ends_with(filter)).unwrap_or("all");
            ui.pages.report = 0;
            ui.report_index = None;
        }
        name if index(name, "ExternalAdapter_").is_some() => {
            if let Some((declaration, enabled)) = ui.registry.list().get(index(name, "ExternalAdapter_").unwrap()).copied() {
                if enabled && (ui.active() || ui.registry.busy()) {
                    ui.show(Dialog::Disable { id: declaration.id }, "ExternalCancel");
                } else {
                    ui.apply_enabled(declaration.id, !enabled);
                }
            }
        }
        name if index(name, "ExternalChoice_").is_some() => {
            if let Some(Dialog::Choice { selected, .. }) = &mut ui.dialog { *selected = index(name, "ExternalChoice_"); }
        }
        name if index(name, "ExternalAsset_").is_some() => asset_click(ui, index(name, "ExternalAsset_").unwrap(), false),
        name if index(name, "ExternalScene_").is_some() => {
            if let Some(path) = ui.session().and_then(|session| session.data.scenes.get(index(name, "ExternalScene_").unwrap())).map(|scene| scene.path.clone()) {
                ui.open_scene_path(path);
            }
        }
        name if index(name, "ExternalAssetToggle_").is_some() => toggle_asset(ui, index(name, "ExternalAssetToggle_").unwrap(), None),
        name if index(name, "ExternalNode_").is_some() => {
            if let Some(node) = ui.scene().and_then(|scene| scene.node(index(name, "ExternalNode_").unwrap())) {
                ui.selected = Some(Selection::Node(node.id.clone()));
                ui.targeted_field = None;
                ui.pages.details = 0;
                if ui.link.is_some() {ui.link_command("LinkInspect");}
            }
        }
        name if index(name, "ExternalNodeToggle_").is_some() => toggle_node(ui, index(name, "ExternalNodeToggle_").unwrap(), None),
        name if index(name, "ExternalComponent_").is_some() => {
            if let Some(component) = ui.scene().and_then(|scene| scene.component(index(name, "ExternalComponent_").unwrap())) {
                ui.selected = Some(Selection::Component(component.id.clone()));
                ui.targeted_field = None;
                ui.pages.details = 0;
                if let Some(link)=&mut ui.link { link.form=None;link.editing=false; }
            }
        }
        name if index(name, "ExternalIssue_").is_some() => ui.report_index = index(name, "ExternalIssue_"),
        name if index(name, "ExternalSource_").is_some() => locate_reference(ui, index(name, "ExternalSource_").unwrap(), false),
        name if index(name, "ExternalTarget_").is_some() => locate_reference(ui, index(name, "ExternalTarget_").unwrap(), true),
        _ => {}
    }
}

pub(super) fn index(name: &str, prefix: &str) -> Option<usize> { name.strip_prefix(prefix)?.parse().ok() }

fn toggle_asset(ui: &mut State, index: usize, open: Option<bool>) {
    let Some(asset) = ui.session().and_then(|session| session.data.assets.entries().get(index)).filter(|asset| asset.directory) else { return; };
    let path = asset.path.clone();
    if open.unwrap_or(!ui.project_open.contains(&path)) { ui.project_open.insert(path); } else { ui.project_open.remove(&path); }
    ui.update_asset_rows();
}

fn toggle_node(ui: &mut State, index: usize, open: Option<bool>) {
    let Some(node) = ui.scene().and_then(|scene| scene.node(index)).filter(|node| !node.children.is_empty()) else { return; };
    let id = node.id.clone();
    if open.unwrap_or(ui.hierarchy_closed.contains(&id)) { ui.hierarchy_closed.remove(&id); } else { ui.hierarchy_closed.insert(id); }
}

fn asset_click(ui: &mut State, index: usize, enter: bool) {
    if ui.link_navigation_blocked("ExternalAsset_") {return;}
    let Some(asset) = ui.session().and_then(|session| session.data.assets.entries().get(index)) else { return; };
    let (id, folder, path, usable_scene) = (asset.id.clone(), asset.directory, asset.path.clone(), matches!(asset.kind.as_str(), "scene" | "prefab") || asset.path.ends_with(".prefab"));
    ui.selected = Some(Selection::Asset(id.clone()));
    if let Some(link)=&mut ui.link {link.form=None;link.editing=false;}
    ui.targeted_field = None;
    ui.pages.details = 0;
    let now = std::time::Instant::now();
    let double = ui.last_asset_click.is_some_and(|(previous, time)| previous == index && now.duration_since(time).as_millis() <= 400);
    ui.last_asset_click = Some((index, now));
    if enter || double {
        if folder { toggle_asset(ui, index, None); }
        else if usable_scene { ui.open_scene_path(path); }
        else if ui.link.is_some() && ui.link_script().is_some() {ui.link_command("LinkScript");}
    }
}

fn locate_issue(ui: &mut State, index: usize) {
    let Some(issue) = ui.report_issues().get(index) else { return; };
    if ui.is_probe_report() { return; }
    let (path, owner, field) = (issue.path.clone(), issue.object_id.clone(), issue.property_path.clone());
    if !locate(ui, &path, owner.as_deref(), field.as_deref()) {
        ui.notice = Some("The source object is unavailable in this snapshot.".into());
    }
}

fn locate_reference(ui: &mut State, index: usize, target: bool) {
    let Some(reference) = view::references(ui, index).and_then(|references| references.items.into_iter().next()) else { return; };
    let (path, owner, field) = if target {
        if reference.status != "resolved" { return; }
        (reference.target_path.clone().unwrap_or_default(), reference.target_id.clone(), None)
    } else {
        (ui.scene().map_or_else(String::new, |scene| scene.path.clone()), Some(reference.owner_id.clone()), Some(reference.property_path.clone()))
    };
    if !locate(ui, &path, owner.as_deref(), field.as_deref()) {
        ui.notice = Some("The reference could not be located in this snapshot.".into());
    }
}

fn locate(ui: &mut State, path: &str, owner: Option<&str>, field: Option<&str>) -> bool {
    if ui.link_navigation_blocked("ExternalLocate") {return false;}
    if (path.ends_with(".scene") || path.ends_with(".prefab")) && ui.block_link_switch(path) {return false;}
    if let Some(link)=&mut ui.link { link.form=None;link.editing=false; }
    let Some(session) = ui.session() else { return false; };
    let scene_id = if path.is_empty() { ui.selected_scene.as_deref() } else { session.data.scenes.iter().find(|scene| scene.path == path).map(|scene| scene.id.as_str()) };
    let scene_id = scene_id.map(str::to_owned);
    if let Some(scene) = session.data.scenes.iter().find(|scene| Some(scene.id.as_str()) == scene_id.as_deref()) && let Some(owner) = owner {
        let component = scene.components.iter().find(|component| component.id == owner);
        let node = component.and_then(|component| scene.node(component.node_index)).or_else(|| scene.nodes.iter().find(|node| node.id == owner));
        if let Some(mut node) = node {
            let index = node.object_index;
            let mut ancestors = vec![node.id.clone()];
            while let Some(parent) = node.parent.and_then(|parent| scene.node(parent)) {
                ancestors.push(parent.id.clone());
                node = parent;
            }
            let selection = component.map_or_else(|| Selection::Node(owner.into()), |component| Selection::Component(component.id.clone()));
            let focus = field.map_or_else(
                || component.map_or_else(|| format!("ExternalNode_{index}"), |component| format!("ExternalComponent_{}", component.object_index)),
                |field| format!("ExternalField_{field}"),
            );
            let change_scene = ui.selected_scene != scene_id;
            ui.selected_scene = scene_id;
            ui.selected = Some(selection);
            ui.hierarchy_closed.retain(|id| !ancestors.contains(id));
            ui.targeted_field = field.map(str::to_owned);
            ui.left_tab = LeftTab::Hierarchy;
            ui.content = Content::Details;
            ui.references = false;
            ui.pages.details = 0;
            ui.pages.nodes = view::node_rows(ui).iter().position(|(node, _)| node.object_index == index).unwrap_or_default();
            ui.focus(focus);
            if change_scene { ui.render_preview(); }
            return true;
        }
    }
    let asset = session.data.assets.entries().iter().enumerate()
        .find(|(_, asset)| owner == Some(asset.id.as_str()) || !path.is_empty() && path == asset.path);
    if let Some((index, asset)) = asset {
        let mut folder = asset.path.as_str();
        let mut ancestors = Vec::new();
        while let Some((parent, _)) = folder.rsplit_once('/') { ancestors.push(parent.to_owned()); folder = parent; }
        ui.selected = Some(Selection::Asset(asset.id.clone()));
        ui.targeted_field = field.map(str::to_owned);
        ui.left_tab = LeftTab::Project;
        ui.project_scenes = false;
        ui.asset_query.clear();
        ui.search_assets();
        ui.content = Content::Details;
        ui.references = false;
        ui.pages.details = 0;
        ui.project_open.extend(ancestors);
        ui.update_asset_rows();
        ui.pages.assets = view::asset_rows(ui).iter().position(|(row, _)| *row == index).unwrap_or_default();
        ui.focus(format!("ExternalAsset_{index}"));
        return true;
    }
    false
}

pub(crate) fn text(state: &mut EditorState, text: &str) -> bool {
    let ui = &mut state.external_projects;
    if !ui.routed() { return false; }
    if ui.preview.moving.is_some() || ui.link_text(text) {return true;}
    if let Some(id) = ui.preference_field() && let Some((value, limit)) = ui.preferences.field(id) {
        if std::mem::take(&mut ui.select_path) { value.clear(); }
        for ch in text.chars().filter(|ch| !ch.is_control()) {
            if value.len() + ch.len_utf8() > limit { break; }
            value.push(ch);
        }
        ui.ime_preedit.clear();
        ui.error = None;
    } else if ui.path_focused() {
        if ui.select_path { ui.path.clear(); ui.select_path = false; }
        ui.path.extend(text.chars().filter(|ch| !ch.is_control()));
        ui.ime_preedit.clear();
        ui.clear_folder_error();
    } else if ui.search_focused() {
        if ui.select_path { ui.asset_query.clear(); ui.select_path = false; }
        ui.asset_query.extend(text.chars().filter(|ch| !ch.is_control()));
        ui.ime_preedit.clear();
        ui.search_assets();
    }
    true
}

pub(crate) fn key(input: EditorKeyInput<'_>, modifiers: ModifiersState, state: &mut EditorState, app: &mut App) -> bool {
    if !state.external_projects.routed() { return false; }
    let ui = &mut state.external_projects;
    if !input.pressed { return true; }
    if matches!(ui.dialog, Some(Dialog::Settings)) && preferences::capture(ui, input.code, modifiers, input.repeat) { return true; }
    if ui.preview.moving.is_some() {
        if input.code == Some(KeyCode::Escape) { ui.release_pointer(); }
        return true;
    }
    let ctrl = modifiers.control_key() || modifiers.super_key();
    if !modifiers.alt_key() && state.open_menu == OpenMenu::None && ui.link_key(input.code,ctrl,modifiers.shift_key(),input.repeat) {return true;}
    let action = match input.code {
        Some(KeyCode::F4) if modifiers.alt_key() && !ctrl && !input.repeat => Some("WinCloseBtn".to_owned()),
        Some(KeyCode::Escape) if state.open_menu != OpenMenu::None => { state.close_menus(); focus_file(state); return true; }
        Some(KeyCode::Escape) if ui.dialog.is_some() => Some("ExternalCancel".to_owned()),
        Some(KeyCode::Escape) if ui.search_focused() => Some("ExternalClearAssetSearch".to_owned()),
        Some(KeyCode::Escape) if ui.content != Content::Preview => Some("ExternalPreviewTab".to_owned()),
        Some(KeyCode::Tab) => {
            let next = {
                let order = ui.focus_order.borrow();
                let index = order.iter().position(|name| name == &ui.focus);
                match (index, modifiers.shift_key()) {
                    (Some(0) | None, true) => order.last().cloned(),
                    (Some(index), true) => order.get(index - 1).cloned(),
                    (Some(index), false) => order.get(index + 1).or_else(|| order.first()).cloned(),
                    (None, false) => order.first().cloned(),
                }
            };
            if let Some(name) = next { ui.focus(name); }
            None
        }
        Some(KeyCode::ArrowUp | KeyCode::ArrowDown) => {
            let step = if input.code == Some(KeyCode::ArrowUp) { -1 } else { 1 };
            if ui.search_focused() && step > 0 {
                if let Some((index, _)) = view::asset_rows(ui).first() { ui.focus(format!("ExternalAsset_{index}")); }
            } else { move_tree(ui, step); }
            None
        }
        Some(KeyCode::ArrowLeft | KeyCode::ArrowRight) => {
            let open = input.code == Some(KeyCode::ArrowRight);
            if let Some(index) = index(&ui.focus, "ExternalAsset_") { toggle_asset(ui, index, Some(open)); }
            if let Some(index) = index(&ui.focus, "ExternalNode_") { toggle_node(ui, index, Some(open)); }
            if ui.focus == "ExternalAssetRoot" {
                if open { ui.project_open.insert("assets".into()); } else { ui.project_open.remove("assets"); }
                ui.update_asset_rows();
                ui.pages.assets = 0;
            }
            None
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) if !ctrl => {
            if let Some(index) = index(&ui.focus, "ExternalAsset_") { asset_click(ui, index, true); None }
            else if let Some(index) = index(&ui.focus, "ExternalIssue_") { ui.report_index = Some(index); locate_issue(ui, index); None }
            else if ui.focus == "ExternalPath" { Some("ExternalSubmit".to_owned()) }
            else if ui.search_focused() {
                if let Some((index, _)) = view::asset_rows(ui).first() { ui.focus(format!("ExternalAsset_{index}")); }
                None
            }
            else { Some(ui.focus.clone()) }
        }
        Some(KeyCode::KeyC) if ctrl => {
            let value = if ui.path_focused() && ui.select_path { Some(ui.path.clone()) }
                else if ui.search_focused() && ui.select_path { Some(ui.asset_query.clone()) }
                else { ui.focused_value.clone().or_else(|| ui.copy_values.borrow().get(&ui.focus).cloned()) };
            if let Some(value) = value { ui.effect = Some(Effect::Copy(value)); }
            None
        }
        Some(KeyCode::KeyA) if ctrl && (ui.ime_active() || ui.preference_field().is_some()) => { ui.select_path = true; None }
        Some(KeyCode::KeyV) if ctrl && (ui.ime_active() || ui.preference_field().is_some()) => { ui.effect = Some(Effect::Paste); None }
        Some(KeyCode::Backspace | KeyCode::Delete) if ui.preference_field().is_some() => {
            if let Some(id) = ui.preference_field() && let Some((value, _)) = ui.preferences.field(id) {
                if std::mem::take(&mut ui.select_path) { value.clear(); }
                else if input.code == Some(KeyCode::Backspace) { value.pop(); }
            }
            None
        }
        Some(KeyCode::Backspace | KeyCode::Delete) if ui.path_focused() => {
            if std::mem::take(&mut ui.select_path) {
                ui.path.clear();
                ui.clear_folder_error();
            } else if input.code == Some(KeyCode::Backspace) && ui.path.pop().is_some() {
                ui.clear_folder_error();
            }
            None
        }
        Some(KeyCode::Backspace | KeyCode::Delete) if ui.search_focused() => {
            if ui.select_path { ui.asset_query.clear(); ui.select_path = false; }
            else if input.code == Some(KeyCode::Backspace) { ui.asset_query.pop(); }
            ui.search_assets();
            None
        }
        _ => {
            if !ctrl && !modifiers.alt_key() && let Some(value) = input.text { text(state, value); }
            None
        }
    };
    if let Some(action) = action { command(&action, state, app); }
    true
}

fn move_tree(ui: &mut State, step: isize) {
    let focus = &ui.focus;
    let assets = focus == "ExternalAssetRoot" || focus.starts_with("ExternalAsset_");
    let nodes = focus.starts_with("ExternalNode_");
    if !assets && !nodes { return; }
    let prefix = if assets { "ExternalAsset_" } else { "ExternalNode_" };
    let rows = if assets { view::asset_rows(ui).iter().map(|&(index, _)| index).collect::<Vec<_>>() }
        else { view::node_rows(ui).into_iter().map(|(node, _)| node.object_index).collect() };
    if rows.is_empty() { return; }
    let index = index(focus, prefix).and_then(|index| rows.iter().position(|row| *row == index));
    if assets && index == Some(0) && step < 0 {
        ui.pages.assets = 0;
        ui.focus("ExternalAssetRoot");
        return;
    }
    let index = index.map_or(0, |index| index.saturating_add_signed(step).min(rows.len() - 1));
    if assets { ui.pages.assets = index; } else { ui.pages.nodes = index; }
    ui.focus(format!("{prefix}{}", rows[index]));
}

fn set_project_page(ui: &mut State, start: usize) {
    if ui.project_scenes { ui.pages.scenes = start; } else { ui.pages.assets = start; }
}

fn start_tree_scroll(ui: &mut State, tree: &UiTree, point: [f32; 2]) -> bool {
    let group = crate::controls_ctx::region_at(tree, point[0], point[1], &["ExternalAssetScroll::track", "ExternalNodeScroll::track"]);
    let Some(group) = group else { return false; };
    let (id, window) = if group == "ExternalAssetScroll::track" {
        ("ExternalAssetScroll", ui.project_scroll.get())
    } else {
        ("ExternalNodeScroll", ui.hierarchy_scroll.get())
    };
    let Some(track) = crate::workspace::find_rect(tree, &group) else { return false; };
    let Some(thumb) = crate::workspace::find_rect(tree, &format!("{id}::thumb")) else { return false; };
    let travel = track.height - thumb.height;
    if travel <= 0.0 || window.max_start() == 0 { return false; }
    let start = if thumb.contains(point[0], point[1]) {
        window.start
    } else {
        (((point[1] - track.y - thumb.height * 0.5) / travel).clamp(0.0, 1.0) * window.max_start() as f32).round() as usize
    };
    if id == "ExternalAssetScroll" { set_project_page(ui, start); } else { ui.pages.nodes = start; }
    ui.drag = Some(Drag { id, from: point, start: [start as f32, travel] });
    true
}

pub(crate) fn motion(tree: Option<&UiTree>, point: [f32; 2], state: &mut EditorState) -> bool {
    if !state.external_projects.routed() { return false; }
    if let Some(tree) = tree {
        crate::controls_ctx::update_menu_hover(tree, point[0], point[1], state);
        state.hovered = crate::controls_ctx::hover_name(tree, point[0], point[1]);
    }
    let ui = &mut state.external_projects;
    if let Some(Dialog::CreatorColor(picker)) = &mut ui.dialog {
        picker.motion(point);
        return true;
    }
    if let Some(drag) = &ui.drag {
        let delta = [point[0] - drag.from[0], point[1] - drag.from[1]];
        if drag.id == "ExternalLayoutClick" {
            if within_click(point, drag.from) { return true; }
            ui.preview.moving = tree.and_then(|layout| ui.begin_move(layout, drag.from));
            ui.drag.as_mut().unwrap().id = if ui.preview.moving.is_some() { "ExternalMoveNode" } else { "ExternalPreviewViewport" };
        }
        if let Some(movement) = &mut ui.preview.moving {
            movement.offset = delta;
            return true;
        }
        let drag = ui.drag.as_ref().unwrap();
        match drag.id {
            "ExternalSplitLeft" => ui.left_width = (drag.start[0] + delta[0]).max(200.0),
            "ExternalSplitRight" => ui.right_width = (drag.start[0] - delta[0]).max(200.0),
            "ExternalSplitVertical" => ui.top_ratio = (drag.start[0] + delta[1] / drag.start[1]).clamp(0.2, 0.8),
            "ExternalAssetScroll" | "ExternalNodeScroll" => {
                let project = drag.id == "ExternalAssetScroll";
                let window = if project { ui.project_scroll.get() } else { ui.hierarchy_scroll.get() };
                let max = window.max_start();
                let start = (drag.start[0] + delta[1] / drag.start[1] * max as f32).round().clamp(0.0, max as f32) as usize;
                if project { set_project_page(ui, start); } else { ui.pages.nodes = start; }
            }
            _ => ui.preview.pan = [drag.start[0] + delta[0], drag.start[1] + delta[1]],
        }
    }
    true
}

// Only a click selects. Panning, letterboxing and partially clipped layers
// must not target a different node or discard a pending Inspector draft.
fn pick_layout(tree: &UiTree, ui: &mut State, [x,y]: [f32;2]) -> Option<()> {
    let index = ui.layout_hit(tree, [x,y])?;
    if ui.link_navigation_blocked("ExternalNode_") { return None; }
    ui.reveal_node(index)?;
    if ui.link.is_some() { ui.link_command("LinkInspect"); }
    Some(())
}

fn within_click(a: [f32;2], b: [f32;2]) -> bool {
    (a[0]-b[0]).hypot(a[1]-b[1]) <= 3.
}

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    if !state.external_projects.routed() {
        if button != MouseButton::Left || !event.is_pressed() || state.open_menu == OpenMenu::None { return false; }
        let name = crate::controls_ctx::hover_name(tree, point[0], point[1]);
        return super::command(&name, state, app);
    }
    let ui = &mut state.external_projects;
    if let Some(Dialog::CreatorColor(picker)) = &mut ui.dialog {
        if button != MouseButton::Left { return true; }
        if !event.is_pressed() {
            picker.motion(point);
            picker.release();
            return true;
        }
        if picker.press(tree, point) { return true; }
    }
    if ui.preview.moving.is_some() {
        if button == MouseButton::Right && event.is_pressed() {
            ui.release_pointer();
        } else if button == MouseButton::Left && !event.is_pressed()
            && let (Some(drag), Some(mut movement)) = (ui.drag.take(), ui.preview.moving.take())
            && !within_click(point, drag.from)
        {
            movement.offset = [point[0] - drag.from[0], point[1] - drag.from[1]];
            let _ = ui.stage_move(tree, point, movement);
        }
        return true;
    }
    if !event.is_pressed() {
        if let Some(drag) = ui.drag.take()
            && drag.id == "ExternalLayoutClick"
            && button == MouseButton::Left
            && within_click(point, drag.from)
        {
            let _ = pick_layout(tree, ui, point);
        }
        return true;
    }
    let name = crate::controls_ctx::hover_name(tree, point[0], point[1]);
    tracing::trace!(target: "me_editor::external_project", control = %name, ?point, modal = ui.dialog.is_some(), "Project pointer press");
    let drag = match name.as_str() {
        "ExternalSplitLeft" => Some(("ExternalSplitLeft", [ui.left_width, 0.0])),
        "ExternalSplitRight" => Some(("ExternalSplitRight", [ui.right_width, 0.0])),
        "ExternalSplitVertical" => Some(("ExternalSplitVertical", [ui.top_ratio, tree.root().and_then(|root| tree.get(root)).map_or(1.0, |node| node.computed_rect.height.max(1.0))])),
        "ExternalPreviewViewport" | "ExternalFrame" => Some((
            if button == MouseButton::Left { "ExternalLayoutClick" } else { "ExternalPreviewViewport" },
            ui.preview.pan,
        )),
        _ => None,
    };
    let modal = ui.dialog.is_some();
    if !modal && button == MouseButton::Left && start_tree_scroll(ui, tree, point) { return true; }
    if !modal && matches!(button, MouseButton::Left | MouseButton::Middle) && let Some((id, start)) = drag {
        ui.drag = Some(Drag { id, from: point, start });
        return true;
    }
    if button == MouseButton::Left {
        if !modal && state.open_menu != OpenMenu::None
            && !matches!(name.as_str(), "Menu_File" | "Menu_Edit" | OPEN_NATIVE | OPEN_EXTERNAL | PREFERENCES | "WinCloseBtn" | "ExternalExit")
            && !crate::controls_ctx::press_submenu(&name, state)
        {
            state.close_menus();
        }
        if !modal && let Some(action) = match name.as_str() {
            "WinMinBtn" => Some(crate::state::WindowAction::Minimize),
            "WinMaxBtn" => Some(crate::state::WindowAction::ToggleMaximize),
            "WinCloseBtn" => Some(crate::state::WindowAction::Close),
            "TitleDragArea" => Some(crate::state::WindowAction::Drag),
            _ => None,
        } {
            state.window_action = Some(action);
        } else if !name.is_empty() {
            command(&name, state, app);
        } else if state.open_menu != OpenMenu::None {
            state.close_menus();
        }
    }
    true
}

pub(crate) fn wheel(delta: MouseScrollDelta, tree: Option<&UiTree>, point: [f32; 2], state: &mut EditorState) -> bool {
    let ui = &mut state.external_projects;
    if !ui.routed() { return false; }
    let Some(tree) = tree else { return true; };
    let step = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(p) => p.y as f32 / 36.0 };
    if ui.preview.moving.is_some() { return true; }
    if ui.dialog.is_some() {
        if step != 0.0 && matches!(ui.dialog, Some(Dialog::CreatorScenes { .. })) {
            ui.creator_scene_page(if step > 0.0 { -1 } else { 1 });
        }
        return true;
    }
    let [x, y] = point;
    let group = crate::controls_ctx::region_at(tree, x, y, &["ExternalProjectList", "ExternalHierarchyList", "ExternalDetailsList", "ExternalReportList", "ExternalPreviewViewport"]);
    let rows = -(step.round() as isize).clamp(-12, 12) * 3;
    let apply = |offset: &mut usize| *offset = offset.saturating_add_signed(rows);
    match group.as_deref() {
        Some("ExternalProjectList") => {
            let window = ui.project_scroll.get();
            let page = if ui.project_scenes { ui.pages.scenes } else { ui.pages.assets };
            set_project_page(ui, page.min(window.max_start()).saturating_add_signed(rows).min(window.max_start()));
        }
        Some("ExternalHierarchyList") => {
            let max = ui.hierarchy_scroll.get().max_start();
            ui.pages.nodes = ui.pages.nodes.min(max).saturating_add_signed(rows).min(max);
        }
        Some("ExternalDetailsList") if rows < 0 || crate::workspace::find_rect(tree, "ExternalDetailsMore").is_some() => apply(&mut ui.pages.details),
        Some("ExternalReportList") => apply(&mut ui.pages.report),
        Some("ExternalPreviewViewport") if step != 0.0 => {
            let scale = ui.preview.zoom.or_else(|| view::fit_zoom(tree, ui)).unwrap_or(1.0);
            ui.preview.zoom = Some((scale * (1.15f32).powf(step)).clamp(0.125, 8.0));
        }
        _ => {}
    }
    true
}

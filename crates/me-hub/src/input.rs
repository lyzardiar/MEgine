use crate::{new_project_modal::detected_root, projects_view, shell::{Layout, ProjectBinding}, state::{Effect, Modal, Page, Prompt, State}, templates::TemplatePage};
use me_project::{Role, same_directory};
use std::path::PathBuf;
use winit::keyboard::{Key, ModifiersState, NamedKey};

pub fn activate_in_layout(state: &mut State, layout: &Layout, id: &str) -> Option<Effect> {
    activate_bound(state, layout, id, None)
}

fn activate_bound(state: &mut State, layout: &Layout, id: &str, row_primary: Option<bool>) -> Option<Effect> {
    if !layout.actionable(id) { return None; }
    let binding = layout.project_binding(id);
    if let Some(ProjectBinding::BindingConfirmation(generation, token)) = &binding {
        if state.binding_confirmation_stamp() == Some((*generation, *token)) {
            match id {
                "HubBindingCancel" => state.cancel_binding(),
                "HubBindingConfirm" => state.confirm_binding(),
                _ => {}
            }
        }
        return None;
    }
    if binding.is_some() && (state.page != Page::Projects || state.modal.is_some()) { return None; }
    if id.starts_with("Proj") && binding.is_none() { return None; }
    match binding {
        Some(ProjectBinding::Pin(root, pinned)) => {
            if state.row_menu.as_ref() != Some(&root) { return None; }
            let index = state.visible_rows().position(|(_, row)| row.entry.root == root);
            if let Some(index) = index {
                state.set_focus(&format!("ProjMenuPin_{index}"));
            }
            if state.set_project_pinned(&root, pinned).is_ok() {
                let index = state.visible_rows().position(|(_, row)| row.entry.root == root);
                if let Some(index) = index {
                    state.offset = index;
                    state.set_focus(&format!("ProjMenu_{index}"));
                } else {
                    state.offset = 0;
                    state.set_focus("HubPinnedOnly");
                }
            }
            None
        }
        Some(ProjectBinding::Filter(pinned_only)) => {
            state.row_menu = None;
            state.set_focus("HubPinnedOnly");
            let _ = state.set_pinned_only(pinned_only);
            None
        }
        Some(ProjectBinding::Row(root)) => {
            let (action, _) = indexed_id(id)?;
            let index = state.visible_rows().position(|(_, row)| row.entry.root == root)?;
            let id = format!("{action}_{index}");
            if action == "ProjRow" && let Some(prefer_player) = row_primary {
                state.row_menu = None;
                state.set_focus(&id);
                trigger_project_primary(state, index, prefer_player);
                return None;
            }
            activate(state, &id)
        }
        Some(ProjectBinding::Details(root)) if state.selected_row().map(|row| &row.entry.root) != root.as_ref() => None,
        Some(ProjectBinding::SwitchMenu(observed)) => { state.toggle_binding_menu(&observed); None }
        Some(ProjectBinding::ChangeEngine(intent)) => { state.prepare_binding(&intent); None }
        _ => activate(state, id),
    }
}

fn activate_focus(state: &mut State, layout: &Layout, row_primary: Option<bool>) -> Option<Effect> {
    let focus = state.focus.clone();
    // A refresh can remap focus before the layout containing the new index is drawn.
    if let Some((action, index)) = indexed_id(&focus) && action.starts_with("Proj")
        && layout.project_root(index) != state.visible_rows().nth(index).map(|(_, row)| &row.entry.root) {
        return None;
    }
    activate_bound(state, layout, &focus, row_primary)
}

pub fn activate(state: &mut State, id: &str) -> Option<Effect> {
    if state.binding_confirmation().is_some() {
        if matches!(id, "HubModalCancel" | "HubBindingCancel") { state.cancel_binding(); }
        return None;
    }
    if id.starts_with("HubCache") && state.selected.as_deref().is_some_and(|root| state.binding_locked(root)) { return None; }
    if let Some(Modal::New(draft)) = &state.modal {
        if draft.busy || !(id == "HubModalCancel" || id.starts_with("NewProj") || draft.template_page().cards().iter().any(|card| card.id == id)) { return None; }
    }
    let row_menu = state.row_menu.take();
    state.set_focus(id);
    if id.starts_with("HubCache") { return state.cache_action(id); }
    if id.starts_with("HubOffline") { return state.offline_action(id); }
    if id.starts_with("HubOnline") { return state.online_action(id); }
    if let Some(Modal::New(draft)) = &mut state.modal {
        if let Some(page) = TemplatePage::ALL.into_iter().find(|page| page.id() == id) {
            if page != draft.template_page() {
                draft.show_template_page(page);
                state.modal_error = None;
            }
            return None;
        }
        if let Some(card) = draft.template_page().cards().iter().find(|card| card.id == id) {
            draft.select_template(card.template);
            state.modal_error = None;
            return None;
        }
    }
    match id {
        "HubMinimize" => return Some(Effect::Minimize),
        "HubMaximize" => return Some(Effect::Maximize),
        "HubClose" => return (!state.binding_committing()).then_some(Effect::Close),
        "HubDragTitle" => return Some(Effect::Drag),
        "Nav_Projects" => page(state, Page::Projects),
        "Nav_Installs" => page(state, Page::Installs),
        "Nav_ScanDirs" => page(state, Page::Scans),
        "HubRefreshBtn" | "HubReverifyEnginesBtn" | "HubScanRefresh" => state.refresh(),
        "HubAddBtn" => state.add_menu = !state.add_menu,
        "HubAddFolder" | "HubEmptyAddBtn" => state.open_prompt(Prompt::ImportFolder),
        "HubAddManifest" => state.open_prompt(Prompt::ImportManifest),
        "HubEmptyScanBtn" => page(state, Page::Scans),
        "HubAddScanDir" => state.open_prompt(Prompt::Scan),
        "HubAddEngineBtn" | "HubLocateMatching" => state.open_prompt(Prompt::Engine),
        "HubImportOfflinePackage" if state.page == Page::Installs && state.modal.is_none() && state.state_error.is_none() => state.open_prompt(Prompt::OfflinePackage),
        "HubRelocateBtn" => state.open_prompt(Prompt::Relocate),
        "HubSceneOverridePickBtn" | "HubPickCompatibleScene" => state.open_prompt(Prompt::Scene),
        "HubRemoveRecordBtn" => state.open_prompt(Prompt::Remove),
        "HubNewProjectBtn" | "HubEmptyNewBtn" => state.new_project(),
        "HubOpenEditorBtn" | "HubOpenInEditorInstead" => state.launch(Role::Editor),
        "HubRunPlayerBtn" => state.launch(Role::Player),
        "HubRetryLaunch" => state.retry(),
        "HubKeepWaiting" => state.wait_more(),
        "HubCancelLaunch" => state.cancel(),
        "HubDetailsToggle" => state.detail = !state.detail,
        "HubProjEnginePickBtn" => {
            if state.selected.as_deref().is_none_or(|root| !state.binding_locked(root)) {
                state.close_binding_menu();
                state.engine_menu = !state.engine_menu;
            }
        }
        "HubClearSearch" => state.set_query(String::new()),
        "HubModalCancel" => {
            if matches!(&state.modal, Some(Modal::New(_))) { state.set_focus("HubNewProjectBtn"); }
            if matches!(&state.modal, Some(Modal::Path { kind: Prompt::OfflinePackage, .. })) { state.set_focus("HubImportOfflinePackage"); }
            state.modal = None;
            state.modal_error = None;
        }
        "ConfirmPath" => state.submit_prompt(false),
        "HubRelocateMerge" => state.submit_prompt(true),
        "HubImportDetected" => {
            if let Some(Modal::Path { value, .. }) = &state.modal && let Some(path) = detected_root(value) {
                match state.import_path(&path) {
                    Ok(()) => { state.modal = None; state.refresh(); }
                    Err(err) => state.modal_error = Some(err),
                }
            }
        }
        "NewProjCreateOnlyBtn" => state.create(false),
        "NewProjCreateOpenBtn" => state.create(true),
        "NewProjBrowseBtn" => return Some(Effect::Browse(true)),
        "HubPathBrowse" => {
            if let Some(Modal::Path { kind, .. }) = state.modal.as_ref() {
                return Some(if *kind == Prompt::OfflinePackage { Effect::BrowseOfflinePackage } else { Effect::Browse(kind.picks_folder()) });
            }
        }
        "NewProjEngineNext" => {
            let count = state.snapshot.engines(Role::Cli).len().max(1);
            if let Some(Modal::New(draft)) = &mut state.modal { draft.engine_offset = if draft.engine_offset + 3 < count { draft.engine_offset + 3 } else { 0 }; }
        }
        "NewProjEnginePickBtn" => {
            if let Some(Modal::New(draft)) = &mut state.modal { draft.engine_menu = !draft.engine_menu; }
        }
        "HubRevealBtn" => return state.selected.clone().map(Effect::Reveal),
        "HubOpenLogs" => return state.selected.as_ref().and_then(|key| state.diagnostics.get(key)).and_then(|failure| failure.attempt_dir.clone()).map(Effect::Reveal),
        "HubBackupResetStateBtn" => {
            match state.store.reset_corrupt() {
                Ok(path) => { state.notice = format!("Backed up state to {}", path.display()); state.refresh(); }
                Err(err) => state.notice = err.to_string(),
            }
        }
        _ => return indexed_action(state, id, row_menu),
    }
    None
}

fn indexed_action(state: &mut State, id: &str, row_menu: Option<PathBuf>) -> Option<Effect> {
    let (name, index) = indexed_id(id)?;
    if name == "HubRemoveEngine" && state.engine_change_busy() { return None; }
    match name {
        "HubProjectEngine" => { state.choose_project_engine(index); state.set_focus("HubProjEnginePickBtn"); return None; }
        "NewProjEngineChoice" => {
            let engines = state.snapshot.engines(Role::Cli);
            if let Some(Modal::New(draft)) = &mut state.modal && let Some(engine) = engines.get(index) {
                draft.engine = Some(engine.root.clone());
                draft.engine_menu = false;
                state.modal_error = None;
                state.set_focus("NewProjEnginePickBtn");
            }
            return None;
        }
        _ => {}
    }
    if let Some(path) = match name {
        "HubRemoveScan" => state.snapshot.catalog.scan_dirs.get(index).cloned(),
        "HubRemoveEngine" => state.snapshot.installs.get(index).map(|item| item.root.clone()),
        _ => None,
    } {
        if let Err(err) = state.store.update(|catalog| {
            let paths = if name == "HubRemoveScan" { &mut catalog.scan_dirs } else { &mut catalog.engines };
            paths.retain(|root| !same_directory(root, &path));
            Ok(())
        }) { state.notice = err.to_string(); }
        state.offset = 0;
        state.refresh();
        return None;
    }
    if name == "ProjQuick" {
        trigger_project_primary(state, index, false);
        return None;
    }
    if !matches!(name, "ProjRow" | "ProjImport" | "ProjMenu" | "ProjMenuPlayer" | "ProjMenuCache" | "ProjMenuReveal" | "ProjMenuRemove") { return None; }
    let (recent, row) = state.visible_rows().nth(index)?;
    let path = row.entry.root.clone();
    let maintenance = state.cache.is_running(&path);
    let manageable = row.project.is_ok() && !maintenance && !state.binding_locked(&path);
    let playable = manageable && !state.active.contains(&path);
    if matches!(name, "ProjMenuPlayer" | "ProjMenuCache" | "ProjMenuReveal" | "ProjMenuRemove") && row_menu.as_ref() != Some(&path) { return None; }
    let detail = state.detail;
    state.select(path.clone());
    match name {
        "ProjImport" => {
            if let Err(err) = state.import_path(&path) { state.notice = err.to_string(); }
            state.refresh();
        }
        "ProjMenu" => {
            state.detail = detail;
            state.add_menu = false;
            if row_menu.as_ref() != Some(&path) { state.row_menu = Some(path); }
        }
        "ProjMenuPlayer" if playable => state.launch(Role::Player),
        "ProjMenuCache" if manageable => state.cache_manage(),
        "ProjMenuReveal" if path.exists() => return Some(Effect::Reveal(path)),
        "ProjMenuRemove" if recent => state.open_prompt(Prompt::Remove),
        _ => {}
    }
    None
}

fn indexed_id(id: &str) -> Option<(&str, usize)> {
    let (name, index) = id.rsplit_once('_')?;
    Some((name, index.parse().ok()?))
}

pub fn trigger_project_primary(state: &mut State, index: usize, prefer_player: bool) {
    let Some((_, row)) = state.visible_rows().nth(index) else { return; };
    let path = row.entry.root.clone();
    if state.active.contains(&path) || state.cache.is_running(&path) { return; }
    let (status, _) = projects_view::action_status(state, row);
    let has_choices = projects_view::has_engine_choices(state, row);
    state.select(path);
    match status.as_str() {
        "ProjectMissing" | "ProjectUnreadable" => state.open_prompt(Prompt::Relocate),
        "SelectEngine" | "VersionMismatch" | "EngineUnavailable" | "EngineIdentityMismatch" => {
            if has_choices {
                state.engine_menu = true;
                state.set_focus("HubProjEnginePickBtn");
            } else {
                page(state, Page::Installs);
                state.set_focus("HubAddEngineBtn");
            }
        }
        "StartupSceneMissing" => state.open_prompt(Prompt::Scene),
        _ => state.launch(if prefer_player { Role::Player } else { Role::Editor }),
    }
}

fn page(state: &mut State, page: Page) {
    state.offset = 0;
    state.add_menu = false;
    state.row_menu = None;
    state.engine_menu = false;
    state.close_binding_menu();
    state.page = page;
}

fn dismiss_menu(state: &mut State) -> bool {
    if state.focus == "HubSearchInput" { return false; }
    if let Some(root) = state.row_menu.take() {
        let index = state.visible_rows().position(|(_, row)| row.entry.root == root);
        if let Some(index) = index {
            state.offset = index;
            state.set_focus(&format!("ProjMenu_{index}"));
        } else { state.set_focus("HubPinnedOnly"); }
    } else if state.offline_escape() || state.online_escape() || state.cache_escape() {}
    else if state.add_menu { state.add_menu = false; state.set_focus("HubAddBtn"); }
    else if state.engine_menu { state.engine_menu = false; state.set_focus("HubProjEnginePickBtn"); }
    else if state.close_binding_menu() { state.set_focus("HubSwitchEngineBtn"); }
    else { return false; }
    true
}

pub fn key(state: &mut State, layout: &Layout, key: &Key, mods: ModifiersState, text: Option<&str>) -> Option<Effect> {
    let allowed = |id: &str| layout.actionable(id);
    if state.ime.composing || matches!(&state.modal, Some(Modal::New(draft)) if draft.busy) { return None; }
    let confirmation = state.binding_confirmation_stamp().map(|(generation, token)| ProjectBinding::BindingConfirmation(generation, token));
    if confirmation.is_some() && *key == Key::Named(NamedKey::Escape) {
        state.cancel_binding();
        return None;
    }
    if confirmation != layout.project_binding("HubBindingCancel") { return None; }
    if let Key::Character(character) = key && mods.control_key() {
        match character.to_lowercase().as_str() {
            "a" if state.accepts_text() => state.replace_text = true,
            "f" if state.modal.is_none() => { page(state, Page::Projects); state.set_focus("HubSearchInput"); }
            "n" if state.modal.is_none() => { state.row_menu = None; state.new_project(); }
            "o" if state.modal.is_none() && state.state_error.is_none() => { state.row_menu = None; state.open_prompt(Prompt::ImportFolder); }
            _ => {}
        }
        return None;
    }
    match key {
        Key::Named(NamedKey::Tab) if !layout.focus.is_empty() => {
            let count = layout.focus.len();
            let index = layout.focus.iter().position(|id| id == &state.focus);
            let next = if mods.shift_key() { index.map_or(count - 1, |index| (index + count - 1) % count) } else { index.map_or(0, |index| (index + 1) % count) };
            let id = &layout.focus[next];
            if let Some(offset) = layout.detail_scroll.as_ref().and_then(|scroll| scroll.reveal(id, state.detail_offset)) { state.detail_offset = offset; }
            state.set_focus(id);
        }
        Key::Named(NamedKey::Escape) => {
            if state.modal.is_some() {
                if let Some(Modal::New(draft)) = &mut state.modal && draft.engine_menu {
                    draft.engine_menu = false;
                    state.set_focus("NewProjEnginePickBtn");
                } else {
                    return activate(state, "HubModalCancel");
                }
            } else if dismiss_menu(state) {}
            else if state.focus == "HubSearchInput" { state.set_query(String::new()); }
        }
        Key::Named(NamedKey::F5) if state.modal.is_none() => { state.row_menu = None; state.refresh(); }
        Key::Named(NamedKey::Delete) if state.modal.is_none() && state.focus != "HubSearchInput" => return activate_in_layout(state, layout, "HubRemoveRecordBtn"),
        Key::Named(NamedKey::Backspace) => state.edit_text(None),
        Key::Named(arrow @ (NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown))
            if matches!(&state.modal, Some(Modal::New(_))) => return template_arrow(state, layout, arrow),
        Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown) if state.modal.is_none() => {
            let forward = *key == Key::Named(NamedKey::ArrowDown);
            if state.focus.starts_with("Nav_") {
                let current = match state.page { Page::Projects => 0, Page::Installs => 1, Page::Scans => 2 };
                let next = (current + if forward { 1 } else { 2 }) % 3;
                return activate(state, ["Nav_Projects", "Nav_Installs", "Nav_ScanDirs"][next]);
            }
            if state.page == Page::Projects && state.focus != "HubSearchInput" {
                let roots = state.visible_rows().map(|(_, row)| row.entry.root.clone()).collect::<Vec<_>>();
                let index = roots.iter().position(|path| state.selected.as_ref() == Some(path));
                let next = index.map_or(0, |index| if forward { index.saturating_add(1) } else { index.saturating_sub(1) }).min(roots.len().saturating_sub(1));
                if let Some(path) = roots.get(next) {
                    state.row_menu = None;
                    state.select(path.clone());
                    let id = format!("ProjRow_{next}");
                    if !allowed(&id) { state.offset = next; }
                    state.set_focus(&id);
                }
            }
        }
        Key::Named(NamedKey::Enter) => {
            if state.modal.is_some() && state.focus == "HubPathInput" && allowed("ConfirmPath") {
                state.submit_prompt(false);
            } else {
                return activate_focus(state, layout, Some(mods.shift_key()));
            }
        }
        Key::Named(NamedKey::Space) => return space(state, layout),
        Key::Character(value) if value == " " => return space(state, layout),
        _ if let Some(text) = text && !mods.super_key() => state.edit_text(Some(text)),
        _ => {}
    }
    None
}

fn template_arrow(state: &mut State, layout: &Layout, arrow: &NamedKey) -> Option<Effect> {
    let horizontal = matches!(arrow, NamedKey::ArrowLeft | NamedKey::ArrowRight);
    let previous = matches!(arrow, NamedKey::ArrowUp | NamedKey::ArrowLeft);
    if horizontal && let Some(page) = TemplatePage::ALL.into_iter().find(|page| page.id() == state.focus) {
        let other = match page { TemplatePage::Starters => TemplatePage::Samples, TemplatePage::Samples => TemplatePage::Starters };
        return activate_in_layout(state, layout, other.id());
    }
    let Some(Modal::New(draft)) = &state.modal else { return None; };
    let cards = draft.template_page().cards();
    if cards.len() < 2 { return None; }
    let index = cards.iter().position(|card| card.id == state.focus)?;
    let next = if layout.new_project_grid != Some(true) {
        (index + if previous { cards.len() - 1 } else { 1 }) % cards.len()
    } else if horizontal {
        if index % 2 == 0 { index + 1 } else { index - 1 }
    } else {
        let rows = cards.len().div_ceil(2);
        let row = (index / 2 + if previous { rows - 1 } else { 1 }) % rows;
        row * 2 + index % 2
    };
    let card = cards.get(next)?;
    if next == index { return None; }
    activate_in_layout(state, layout, card.id)
}

fn space(state: &mut State, layout: &Layout) -> Option<Effect> {
    if state.accepts_text() { state.edit_text(Some(" ")); }
    else { return activate_focus(state, layout, None); }
    None
}

pub fn scroll(state: &mut State, layout: &Layout, detail: bool, down: bool) {
    if state.modal.is_some() { return; }
    let count = match state.page {
        Page::Projects if detail => {
            if let Some(scroll) = &layout.detail_scroll {
                let current = state.detail_offset.min(scroll.max_offset);
                state.detail_offset = if down { (current + 1).min(scroll.max_offset) } else { current.saturating_sub(1) };
            }
            return;
        }
        Page::Projects => state.visible_rows().count(),
        Page::Installs => state.snapshot.installs.len(),
        Page::Scans => state.snapshot.catalog.scan_dirs.len(),
    };
    state.row_menu = None;
    state.offset = if down { (state.offset + 1).min(count.saturating_sub(1)) } else { state.offset.saturating_sub(1) };
}

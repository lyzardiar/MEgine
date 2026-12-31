use super::{EditorState, Field, Tab, WindowMode, writable};
use crate::{kit, theme_ext::pk};
use me_ui::{FontKind, UiNodeId, UiTree};

fn row(tree: &mut UiTree, pane: UiNodeId, name: &str) -> UiNodeId {
    let line = kit::row(tree, format!("Player::{name}"), 24.0, 5.0, [0.0; 2]);
    tree.add_child(pane, line);
    line
}

fn button(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, label: &str, active: bool) {
    let node = kit::text_btn(tree, state, id, None, label, false, 24.0, true, active, pk::TEXT);
    tree.add_child(parent, node);
}

fn caption(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str) {
    let label = kit::text(tree, format!("Player::{id}"), value, 12.0, pk::TEXT, FontKind::Sans, None);
    tree.add_child(parent, label);
}

fn input(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, field: Field, hint: &str) {
    let ui = &state.player_settings;
    let node = kit::search_box(tree, field.id(), &ui.text[field as usize], hint, ui.focus == Some(field) && writable(state), &state.ime_preedit);
    tree.add_child(parent, node);
}

pub(crate) fn build(tree: &mut UiTree, pane: UiNodeId, state: &EditorState, w: f32, h: f32) {
    let ui = &state.player_settings;
    let narrow = w < 290.0;
    let tabs = row(tree, pane, "tabs");
    for (tab, id, label) in [
        (Tab::Window, "PlayerSetWindow", if narrow { "Win" } else { "Window" }),
        (Tab::Identity, "PlayerSetIdentity", if narrow { "ID" } else { "Identity" }),
        (Tab::Pacing, "PlayerSetPacing", if w < 380.0 { "FPS" } else { "Frame Pacing" }),
        (Tab::Scripts, "PlayerSetScripts", if w < 240.0 { "Run" } else { "Scripts" }),
    ] {
        let title = if ui.dirty(tab) { format!("{label}*") } else { label.to_owned() };
        button(tree, tabs, state, id, &title, ui.tab == tab);
    }
    match ui.tab {
        Tab::Window => {
            let title = row(tree, pane, "title");
            caption(tree, title, "titleLabel", "Title");
            input(tree, title, state, Field::Title, "Window title");
            let mode = row(tree, pane, "mode");
            for (kind, id, label, short) in [
                (WindowMode::Windowed, "PlayerSetWindowed", "Windowed", "Window"),
                (WindowMode::Maximized, "PlayerSetMaximized", "Maximized", "Max"),
                (WindowMode::Borderless, "PlayerSetBorderless", "Borderless", "Full"),
            ] {
                button(tree, mode, state, id, if narrow { short } else { label }, ui.mode == kind);
            }
            let size = row(tree, pane, "size");
            button(tree, size, state, "PlayerSetFixed", if ui.fixed_size { "Custom" } else { "Auto size" }, ui.fixed_size);
            if ui.fixed_size {
                input(tree, size, state, Field::Width, "Width");
                caption(tree, size, "by", "×");
                input(tree, size, state, Field::Height, "Height");
                if !narrow { caption(tree, size, "px", "px"); }
            }
            let flags = row(tree, pane, "flags");
            button(tree, flags, state, "PlayerSetResizable", if ui.resizable { "Resizable" } else { "Fixed window" }, ui.resizable);
            if !narrow && ui.mode != WindowMode::Windowed { caption(tree, flags, "restore", "Size applies in windowed mode"); }
        }
        Tab::Identity => {
            let id = row(tree, pane, "application");
            caption(tree, id, "applicationLabel", if narrow { "App ID" } else { "Application ID" });
            input(tree, id, state, Field::ApplicationId, "com.studio.game");
            let version = row(tree, pane, "version");
            caption(tree, version, "versionLabel", "Version");
            input(tree, version, state, Field::Version, "1.0.0");
            let icon = row(tree, pane, "icon");
            caption(tree, icon, "iconLabel", "Window icon");
            let (name, color) = match ui.window_icon {
                None => ("Default", pk::MUTED),
                Some(guid) => state.asset_refresh.preview_paths.get(&guid).and_then(Option::as_deref)
                    .and_then(|path| path.file_name()?.to_str()).map_or(("Missing or duplicate", pk::ERR), |name| (name, pk::TEXT)),
            };
            let value = kit::text_grow(tree, "Player::iconName", name, 12.0, color, FontKind::Sans);
            tree.add_child(icon, value);
            let bind = row(tree, pane, "iconActions");
            button(tree, bind, state, "PlayerSetUseIcon", "Use selected", false);
            if ui.window_icon.is_some() { button(tree, bind, state, "PlayerSetClearIcon", "Clear", false); }
        }
        Tab::Pacing => {
            let rate = row(tree, pane, "limit");
            button(tree, rate, state, "PlayerSetLimit", if ui.limited { "FPS cap" } else { "Uncapped" }, ui.limited);
            if ui.limited { input(tree, rate, state, Field::Rate, "1–1000"); }
            let sync = row(tree, pane, "sync");
            button(tree, sync, state, "PlayerSetVsync", if ui.vsync { "VSync on" } else { "VSync off" }, ui.vsync);
        }
        Tab::Scripts => {
            if h >= 295.0 {
                let title = row(tree, pane, "scriptTitle");
                caption(tree, title, "scriptHeading", "Script execution order");
            }
            let find = row(tree, pane, "findScript");
            input(tree, find, state, Field::Search, "Find script");
            let scripts = &ui.scripts;
            if scripts.count() > 1 {
                button(tree, find, state, "PlayerSetScriptPrev", "‹", false);
                if !narrow { caption(tree, find, "scriptCount", &format!("{} / {}", scripts.number(), scripts.count())); }
                button(tree, find, state, "PlayerSetScriptNext", "›", false);
            }
            let script = row(tree, pane, "script");
            let (label, color) = match scripts.current() {
                Some(choice) => (choice.path.as_str(), if choice.missing { pk::ERR } else { pk::TEXT }),
                None => ("No matching script with a unique GUID", pk::MUTED),
            };
            let name = kit::text_grow(tree, "Player::scriptName", label, 12.0, color, FontKind::Sans);
            tree.add_child(script, name);
            if scripts.current().is_some() {
                let priority = row(tree, pane, "priority");
                caption(tree, priority, "priorityLabel", if narrow { "Order" } else { "Default priority" });
                input(tree, priority, state, Field::Priority, "0");
                button(tree, priority, state, "PlayerSetScriptReset", "Reset", false);
            }
            if h >= 330.0 && !narrow {
                let note = row(tree, pane, "orderHelp");
                caption(tree, note, "orderRule", "Lower values run first. Nonzero slot values override this order.");
            }
        }
    }
    let editable = writable(state);
    let changed = ui.dirty(ui.tab);
    let (message, color) = if let Some(error) = ui.read_error() { (format!("Read only · {error}"), pk::ERR) }
        else if !editable { ("Read only · Stop Play to edit".to_owned(), pk::WARN) }
        else { match &ui.feedback {
            Some(Err(error)) => (error.clone(), pk::ERR),
            Some(Ok(())) if ui.tab == Tab::Scripts => ("Saved · Applies on next Play".to_owned(), pk::OK),
            Some(Ok(())) => ("Saved · Applies on next Player launch".to_owned(), pk::OK),
            None if changed && matches!(ui.tab, Tab::Window | Tab::Identity) => ("Apply saves Window and Identity".to_owned(), pk::WARN),
            None if changed => ("Unapplied changes".to_owned(), pk::WARN),
            None if ui.tab == Tab::Scripts => ("Applies on next Play".to_owned(), pk::MUTED),
            None => ("Applies on next Player launch".to_owned(), pk::MUTED),
        }};
    if h > 295.0 {
        let file = match ui.tab {
            Tab::Pacing => super::FRAME_PACING_PATH, Tab::Scripts => me_project::script_order::SCRIPT_ORDER_PATH,
            _ => super::PLAYER_SETTINGS_PATH,
        };
        let path = row(tree, pane, "file");
        caption(tree, path, "path", file);
    }
    let status = row(tree, pane, "status");
    let label = kit::text_grow(tree, "Player::feedback", &message, 12.0, color, FontKind::Sans);
    tree.add_child(status, label);
    let actions = row(tree, pane, "actions");
    button(tree, actions, state, "PlayerSetRevert", "Revert", false);
    if editable && changed { button(tree, actions, state, "PlayerSetApply", "Apply", true); }
}

use super::{EditorState, Entity, Target, active, collect, script_assets};
use crate::{kit, state::FocusPanel, theme_ext::pk};
use me_app::App;
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};

const REFRESH: &str = "SceneRefsRefreshBtn";
const LOCATE: &str = "SceneRefsLocateBtn";
const DETAILS: &str = "SceneRefsDetailsBtn";

pub(crate) fn fields(state: &EditorState, entity: Entity) -> Option<&str> {
    let fields = active(state)?.fields.get(&entity)?;
    fields.first()?.split(" · ").next()
}

pub(crate) fn toolbar(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, width: f32) -> f32 {
    let Some(results) = active(state) else {
        return 0.0;
    };
    let row = kit::row(tree, "SceneRefsToolbar", 26.0, 2.0, [6.0; 2]);
    let count = results.order.iter().filter(|&&e| collect::visible_owner(app, e)).count();
    let title = if width < 230.0 { count.to_string() } else { format!("{count} objects") };
    let color = if results.target.is_none() && count > 0 { pk::WARN } else { pk::HI };
    let label = kit::text_grow(tree, "SceneRefsCount", &title, 11.0, color, FontKind::SansSemibold);
    tree.add_child(row, label);
    if results.target.is_some() {
        let locate = kit::text_btn(tree, state, LOCATE, None, "Asset", false, 20.0, true, false, pk::TEXT);
        tree.add_child(row, locate);
    }
    if state.selected.is_some_and(|e| results.fields.contains_key(&e) && collect::visible_owner(app, e)) {
        let details = kit::text_btn(tree, state, DETAILS, None, "Details", false, 20.0, true, false, pk::TEXT);
        tree.add_child(row, details);
    }
    let refresh = kit::icon_btn(tree, state, REFRESH, ic::REFRESH_CW, 21.0, 13.0, false, pk::TEXT);
    tree.get_mut(refresh).unwrap().accessible_label = Some("Refresh scene references".into());
    tree.add_child(row, refresh);
    tree.add_child(parent, row);
    26.0
}

fn resolve(state: &EditorState, target: &Target) -> Option<Target> {
    let path = script_assets::resolve_asset(state, target.guid, &target.path)?;
    let resolved = Target::read(state, &path, target.slice);
    if target.slice != 0
        && !resolved.guid.is_some_and(|guid| state.project_slice_is_current(&path, me_asset::SpriteKey { guid, slice_id: target.slice }))
    {
        return None;
    }
    Some(resolved)
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(name, REFRESH | LOCATE | DETAILS) {
        return false;
    }
    let Some(results) = active(state) else {
        return true;
    };
    if name == DETAILS {
        let Some(entity) = state.selected.filter(|&e| collect::visible_owner(app, e)) else {
            return true;
        };
        let Some(fields) = results.fields.get(&entity) else {
            return true;
        };
        let owner = app.world.get::<me_scene::SceneName>(entity).map_or("Entity", |name| name.0.as_str());
        let text = format!("{owner} · {} field(s) · {}\n{}", fields.len(), results.query, fields.join("\n"));
        state.log("INFO", text);
        state.open_dock_panel("console", "Console", &["project", "profiler"]);
        state.focus_panel = FocusPanel::Console;
        state.console_search.clear();
        state.console_show_info = true;
        state.script_ui.console_detail_scroll = 0;
        let index = state.console_logs.len().checked_sub(1);
        crate::console_panel::reveal_record(state, index);
        return true;
    }
    let Some(target) = &results.target else {
        if name == REFRESH {
            state.find_unresolved_in_scene(app);
        }
        return true;
    };
    let Some(target) = resolve(state, target) else {
        state.log("WARN", "Asset or sprite slice unavailable. Refresh the Project and check its GUID.");
        return true;
    };
    if name == LOCATE {
        let path = state.project_root.join(&target.path);
        crate::control_actions::click_asset(state, path.clone(), false, false, app, None);
        if state.selected_asset.as_ref() != Some(&path) {
            return true;
        }
        state.open_dock_panel("project", "Project", &["console", "profiler"]);
        state.project_search.clear();
        state.project_type_filter = crate::state::AssetTypeFilter::All;
        if let Some(parent) = path.parent() {
            state.open_folder(parent.to_owned());
        }
        state.script_ui.project_reveal.set(true);
        state.focus_panel = FocusPanel::Project;
        if target.slice != 0
            && let Some(guid) = target.guid
        {
            state.expanded_project_sprites.insert(guid);
            state.project_sprite_slice = target.slice;
        }
    } else {
        state.show_scene_references(app, Some(target));
    }
    true
}

//! Scene and Game share an editor-only locale selection. Play has its own runtime.

use std::path::PathBuf;

use me_app::App;
use me_ecs::{Resource, World, bevy_ecs};
use me_project::localization_settings::ProjectLocalizationSettings;
use me_script::localization_api::LocalizationRuntime;
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use me_ui_bridge::canvas_localization;

use crate::{kit, menu_engine::{MenuEntry, item, item_ex}, state::{EditorState, OpenMenu}, theme_ext::pk};

#[cfg(test)]
#[path = "locale_terminal_picker.rs"]
mod locale_terminal_picker;

const GAME: &str = "GameLocalePreviewBtn";
const SCENE: &str = "SceneLocalePreviewBtn";

#[derive(Default)]
pub(crate) struct LocalePreview {
    pub(crate) preview_locale: Option<String>,
    settings: ProjectLocalizationSettings,
    playing_locale: String,
}

impl LocalePreview {
    fn locale(&self, playing: bool) -> &str {
        if playing && !self.playing_locale.is_empty() { &self.playing_locale }
        else { self.preview_locale.as_deref().unwrap_or(&self.settings.default_locale) }
    }
}

#[derive(Resource)]
struct EditorLocalizationProject {
    root: PathBuf,
    asset_revision: u64,
    loaded: bool,
}

fn has_demand(state: &EditorState, world: &mut World) -> bool {
    state.tools.localization.preview_locale.is_some()
        || canvas_localization::has_localization_demand(world, &state.project_root)
}

fn install_loaded(state: &EditorState, world: &mut World) {
    canvas_localization::install(world, &state.project_root, None, true);
    if state.is_playing {
        let catalog = (*world.resource::<LocalizationRuntime>().catalog).clone();
        world.insert_resource(LocalizationRuntime::for_preview_play(catalog, &state.project_root));
    }
    world.insert_resource(EditorLocalizationProject {
        root: state.project_root.clone(),
        asset_revision: state.asset_index_revision,
        loaded: true,
    });
}

fn ensure_loaded(state: &EditorState, world: &mut World) {
    let loaded = world.get_resource::<EditorLocalizationProject>()
        .is_some_and(|project| project.root == state.project_root && project.loaded)
        && world.contains_resource::<LocalizationRuntime>();
    if !loaded {
        install_loaded(state, world);
    }
}

pub(crate) fn install(state: &mut EditorState, world: &mut World) {
    let same_project = world.get_resource::<EditorLocalizationProject>().is_some_and(|project| {
        if project.root != state.project_root {
            state.tools.localization.preview_locale = None;
            return false;
        }
        project.asset_revision == state.asset_index_revision
    });
    if same_project && world.get_resource::<EditorLocalizationProject>().is_some_and(|project| project.loaded)
        && let Some(catalog) = world.get_resource::<LocalizationRuntime>().map(|runtime| runtime.catalog.clone())
    {
        let runtime = if state.is_playing {
            LocalizationRuntime::for_preview_play((*catalog).clone(), &state.project_root)
        } else {
            LocalizationRuntime::new((*catalog).clone(), None)
        };
        world.insert_resource(runtime);
        world.remove_resource::<canvas_localization::ResolvedCanvasTexts>();
        sync(state, world);
        return;
    }
    if has_demand(state, world) {
        install_loaded(state, world);
    } else {
        canvas_localization::install_empty(world, &state.project_root, None, false);
        world.insert_resource(EditorLocalizationProject {
            root: state.project_root.clone(),
            asset_revision: state.asset_index_revision,
            loaded: false,
        });
    }
    sync(state, world);
}

pub(crate) fn sync(state: &mut EditorState, world: &mut World) {
    let needs_install = match world.get_resource::<EditorLocalizationProject>() {
        None => true,
        Some(project) if project.root != state.project_root => true,
        Some(project) if !project.loaded => has_demand(state, world),
        Some(_) => !world.contains_resource::<LocalizationRuntime>(),
    };
    if needs_install {
        install(state, world);
        return;
    }
    if !state.is_playing {
        let mut runtime = world.resource_mut::<LocalizationRuntime>();
        let selected = state.tools.localization.preview_locale.as_deref();
        let locale = selected.filter(|locale| runtime.catalog.settings.supported_locales.iter().any(|candidate| candidate == locale))
            .unwrap_or(&runtime.catalog.settings.default_locale).to_owned();
        runtime.set_locale(&locale);
    }
    canvas_localization::refresh(world);
    let runtime = world.resource::<LocalizationRuntime>();
    let preview = &mut state.tools.localization;
    if preview.settings != runtime.catalog.settings {
        preview.settings = runtime.catalog.settings.clone();
        if preview.preview_locale.as_ref().is_some_and(|locale| !preview.settings.supported_locales.contains(locale)) { preview.preview_locale = None; }
        if !state.is_playing {
            let locale = preview.locale(false).to_owned();
            world.resource_mut::<LocalizationRuntime>().set_locale(&locale);
            canvas_localization::refresh(world);
        }
    }
    if state.is_playing {
        preview.playing_locale = world.resource::<LocalizationRuntime>().active_locale().to_owned();
    }
}

pub(crate) fn toolbar(tree: &mut UiTree, state: &EditorState, width: f32, game: bool) -> UiNodeId {
    let id = if game { GAME } else { SCENE };
    let preview = &state.tools.localization;
    let locale = preview.locale(state.is_playing);
    let explicit = preview.preview_locale.is_some();
    let accent = if game {
        if explicit { pk::IC_CANVAS } else { pk::TEXT }
    } else if state.is_playing {
        pk::PINK
    } else if explicit {
        pk::IC_CANVAS
    } else {
        pk::TEXT
    };
    let open = state.open_menu == OpenMenu::LocalePreview && state.context_anchor_id == id;
    let cycle = game && width >= 560.0;
    let icon_only = width < 240.0 || game && width < 480.0;
    let button = if icon_only { kit::icon_btn(tree, state, id, ic::GLOBE, 22.0, 13.0, open, accent) }
    else {
        let label = if width >= 560.0 {
            if state.is_playing { format!("▶ Locale: {locale}") }
            else if explicit { format!("Preview: {locale}") }
            else { format!("Default ({locale})") }
        } else { locale.to_owned() };
        kit::text_btn(tree, state, id, (width >= 360.0).then_some(ic::GLOBE), &label, width >= 360.0, 22.0, !game, open, accent)
    };
    if game && !icon_only {
        // Long locale tags must not consume the fixed toolbar actions. The menu and
        // accessible label retain the full locale even when the caption is ellipsized.
        let limit = if width < 560.0 { 90.0 } else { 140.0 };
        let mut style = tree.get(button).unwrap().style.clone();
        if style.width.is_some_and(|value| value > limit) {
            style.width = Some(limit);
            tree.set_style(button, style);
        }
    }
    tree.get_mut(button).unwrap().accessible_label = Some(format!("Preview locale: {locale}"));
    if game {
        let style = &mut tree.get_mut(button).unwrap().style;
        style.corner_radius = 2.0;
        if open {
            style.fill_color = pk::PRESSED;
            style.border_width = 1.0;
            style.border_color = pk::LINE;
        } else if explicit {
            style.border_width = 1.0;
            style.border_color = pk::SEL_BORDER;
        } else {
            style.border_width = 0.0;
            style.border_color = pk::CLEAR;
        }
    } else if state.is_playing || explicit {
        let style = &mut tree.get_mut(button).unwrap().style;
        style.border_width = 1.0;
        style.border_color = accent;
    }
    if !cycle { return button; }
    let prev_color = if state.hovered == "GameLocalePrevBtn" { pk::HI } else { pk::MUTED };
    let next_color = if state.hovered == "GameLocaleNextBtn" { pk::HI } else { pk::MUTED };
    let previous = kit::icon_btn(tree, state, "GameLocalePrevBtn", ic::ARROW_LEFT, 22.0, 13.0, false, prev_color);
    let next = kit::icon_btn(tree, state, "GameLocaleNextBtn", ic::ARROW_RIGHT, 22.0, 13.0, false, next_color);
    let row = kit::row(tree, "GameLocalePreview", 22.0, 2.0, [0.0; 2]);
    let mut group = tree.get(row).unwrap().style.clone();
    group.width = Some(tree.get(button).unwrap().style.width.unwrap_or(100.0) + 48.0);
    tree.set_style(row, group);
    for child in [previous, button, next] { tree.add_child(row, child); }
    row
}

pub(crate) fn entries(state: &EditorState) -> Vec<MenuEntry> {
    let preview = &state.tools.localization;
    let settings = &preview.settings;
    let mut entries = vec![
        item_ex("Btn_LocalePick_Default", None, format!("Follow Project Default ({})", settings.default_locale), "",
            true, !state.is_playing && preview.preview_locale.is_none()),
        MenuEntry::Separator,
    ];
    for (index, tag) in settings.supported_locales.iter().enumerate() {
        let caption = if tag == &settings.default_locale { format!("{tag}   (Project Default)") }
        else if let Some(chain) = settings.fallback_chains.get(tag).filter(|chain| !chain.is_empty()) { format!("{tag}   (Chain → {})", chain.join(" → ")) }
        else { tag.clone() };
        let checked = if state.is_playing { preview.playing_locale == *tag } else { preview.preview_locale.as_ref() == Some(tag) };
        entries.push(item_ex(format!("Btn_LocalePick_{index}"), None, caption, "", true, checked));
    }
    entries.extend([MenuEntry::Separator, item("Btn_LocaleOpenProjSettings", Some(ic::SETTINGS), "Localization Settings…", "")]);
    entries
}

pub(crate) fn click(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if matches!(id, GAME | SCENE) {
        if state.open_menu == OpenMenu::LocalePreview && state.context_anchor_id == id { state.close_menus(); }
        else {
            ensure_loaded(state, &mut app.world);
            sync(state, &mut app.world);
            state.close_menus();
            state.open_menu = OpenMenu::LocalePreview;
            state.context_anchor_id = id.to_owned();
        }
        return true;
    }
    if id == "Btn_LocaleOpenProjSettings" {
        state.close_menus();
        crate::localization_settings_ui::open(state);
        return true;
    }
    if matches!(id, "GameLocalePrevBtn" | "GameLocaleNextBtn") {
        ensure_loaded(state, &mut app.world);
        sync(state, &mut app.world);
    }
    let preview = &state.tools.localization;
    let tags = &preview.settings.supported_locales;
    let target = match id {
        "Btn_LocalePick_Default" => None,
        "GameLocalePrevBtn" | "GameLocaleNextBtn" if !tags.is_empty() => {
            let current = tags.iter().position(|tag| tag == preview.locale(state.is_playing)).unwrap_or(0);
            let step = if id == "GameLocalePrevBtn" { tags.len() - 1 } else { 1 };
            Some(tags[(current + step) % tags.len()].clone())
        },
        _ => {
            let Some(index) = id.strip_prefix("Btn_LocalePick_").and_then(|index| index.parse::<usize>().ok()) else { return false; };
            let Some(tag) = tags.get(index) else { return true; };
            Some(tag.clone())
        }
    };
    state.close_menus();
    if state.is_playing {
        let mut runtime = app.world.resource_mut::<LocalizationRuntime>();
        let tag = target.unwrap_or_else(|| runtime.catalog.settings.default_locale.clone());
        runtime.set_locale(&tag);
    } else { state.tools.localization.preview_locale = target; }
    sync(state, &mut app.world);
    true
}

pub(crate) fn tooltip(tree: &mut UiTree, root: UiNodeId, state: &EditorState, [width, height]: [f32; 2]) -> bool {
    if state.open_menu != OpenMenu::None || !matches!(state.hovered.as_str(), GAME | SCENE) { return false; }
    let Some(rect) = crate::workspace::find_rect(tree, &state.hovered) else { return false; };
    let label = if state.is_playing { "Runtime locale" } else { "Preview locale" };
    let text = format!("{label} · {}", state.tools.localization.locale(state.is_playing));
    let w = (kit::measure(&text, 11.0, FontKind::Sans) + 16.0).min(width);
    let tip = tree.spawn("LocalePreviewTooltip::text", WidgetKind::Label { text, font_size: 11.0 }, UiStyle {
        absolute_pos: Some([rect.x.clamp(0.0, (width - w - 4.0).max(0.0)), (rect.y + rect.height + 5.0).min(height - 23.0)]),
        popup: true, hit_test_transparent: true, width: Some(w), height: Some(22.0), padding: 4.0, fill_color: pk::POPOVER,
        text_color: pk::HI, border_width: 1.0, border_color: pk::INPUT_BORDER, corner_radius: 3.0, ..Default::default()
    });
    tree.add_child(root, tip);
    true
}

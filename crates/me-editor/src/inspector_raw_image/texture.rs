use super::*;
use me_asset::color_texture::ColorTextureIndex;
use me_base::AssetGuid;
use std::{cell::RefMut, collections::HashMap, path::{Path, PathBuf}};

const CHOICE: &str = "RawImageTextureChoice_";
const NONE: &str = "RawImageTextureNone";
const PAGE: usize = 16;

pub(crate) struct Textures {
    root: PathBuf,
    revision: u64,
    index: Result<ColorTextureIndex, String>,
    choices: Vec<(usize, AssetGuid)>,
    last: Option<(RawImageTexture, Result<String, String>)>,
}

impl Textures {
    fn scan(state: &EditorState) -> Self {
        let index = ColorTextureIndex::scan(&state.project_root);
        let mut choices = Vec::new();
        if let Ok(index) = &index {
            let assets: HashMap<_, _> = state.asset_index.iter().enumerate().map(|(i, asset)| (&asset.path, i)).collect();
            choices.extend(index.iter().filter_map(|source| Some((*assets.get(&source.path)?, source.meta.guid))));
        }
        Self { root: state.project_root.clone(), revision: state.asset_index_revision, index, choices, last: None }
    }

    fn get(state: &EditorState) -> RefMut<'_, Self> {
        let mut cache = state.raw_image_textures.borrow_mut();
        if cache.as_ref().is_none_or(|c| c.root != state.project_root || c.revision != state.asset_index_revision) {
            *cache = Some(Self::scan(state));
        }
        RefMut::map(cache, |cache| cache.as_mut().unwrap())
    }

    fn resolve(&mut self, texture: &RawImageTexture) -> Result<String, String> {
        if let Some((key, result)) = &self.last && key == texture { return result.clone(); }
        let result = self.index.as_ref().map_err(Clone::clone).and_then(|index| {
            let source = index.resolve(texture.guid, &texture.path)?;
            source.validate_decode()?;
            Ok(source.relative.clone())
        });
        self.last = Some((texture.clone(), result.clone()));
        result
    }
}

fn common<'a>(state: &EditorState, app: &'a App) -> Option<&'a RawImageTexture> {
    header::common(state, app, |app, e| app.world.get::<UiRawImage>(e).map(|raw| &raw.texture)).flatten()
}

pub(super) fn field(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, enabled: bool, width: f32) {
    let texture = common(state, app);
    let bound = texture.is_none_or(|t| !t.is_empty());
    let available = texture.filter(|t| !t.is_empty()).map(|t| Textures::get(state).resolve(t));
    let display = match &available {
        None if texture.is_none() => MIXED.to_owned(),
        None => "None".to_owned(),
        Some(Ok(path)) => Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned(),
        Some(Err(error)) if error.starts_with("Missing Texture") => "Missing Texture".into(),
        Some(Err(_)) => "Unsupported Texture".into(),
    };
    ui::label(tree, body, "RawImageTextureLabel", "Texture", pk::TEXT);
    if enabled {
        let row = kit::row(tree, "RawImageTextureRow", insp_widgets::FIELD_H, 6.0, [0.0; 2]);
        let picker = insp_widgets::picker_field(tree, state, PICK, None, &display, state.raw_image_texture_picker.is_some());
        tree.add_child(row, picker);
        tree.add_child(body, row);
        if bound {
            let actions = kit::row(tree, "RawImageTextureActions", insp_widgets::FIELD_H, 6.0, [0.0; 2]);
            if matches!(available, Some(Ok(_))) { ui::action(tree, state, actions, LOCATE, "Locate"); }
            ui::action(tree, state, actions, CLEAR, "Clear");
            tree.add_child(body, actions);
        }
    } else {
        ui::label(tree, body, "RawImageTextureReadOnly", &display, pk::TEXT);
    }
    if let (Some(result), Some(texture)) = (&available, texture) {
        let detail = result.as_ref().map_or_else(|_| texture_reference(texture), Clone::clone);
        let height = kit::wrapped_text_height(&detail, 11.0, FontKind::Sans, width).ceil().max(17.0);
        let reference = kit::text(tree, "RawImageTextureReference", &detail, 11.0, pk::MUTED, FontKind::Sans, Some(width));
        tree.set_style(reference, me_ui::UiStyle { height: Some(height), ellipsis: false, flex_shrink: 0.0, ..tree.get(reference).unwrap().style });
        tree.add_child(body, reference);
    }
}

fn texture_reference(texture: &RawImageTexture) -> String {
    if texture.path.is_empty() { texture.guid.map_or_else(String::new, |guid| guid.to_string()) }
    else { texture.path.clone() }
}

pub(crate) fn texture_tip<'a>(app: &App, state: &EditorState, id: &'a str) -> Option<(&'a str, String)> {
    let anchor = id.split("::").next().filter(|&name| name == PICK)?;
    let tip = match common(state, app) {
        None => "Multiple textures".into(),
        Some(texture) if texture.is_empty() => "Select Texture".into(),
        Some(texture) => texture_reference(texture),
    };
    Some((anchor, tip))
}

pub(super) fn keep_menu(state: &EditorState, name: &str) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(PICK)
        && (matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious" | NONE) || name.starts_with(CHOICE))
}

pub(crate) fn picker(state: &EditorState, picker: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    use crate::menu_engine::item;
    if picker != PICK { return None; }
    let mut entries = vec![item(NONE, None, "None", "")];
    let cache = Textures::get(state);
    let page = state.canvas_picker_page.min(cache.choices.len().saturating_sub(1) / PAGE);
    for &(index, _) in cache.choices.iter().skip(page * PAGE).take(PAGE) {
        let path = &state.asset_index[index].path;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        entries.push(item(format!("{CHOICE}{index}"), None, name.as_ref(), &state.rel_path(path)));
    }
    if cache.choices.len() > (page + 1) * PAGE { entries.push(item("CanvasPickerNext", None, "Next", "")); }
    if page > 0 { entries.push(item("CanvasPickerPrevious", None, "Previous", "")); }
    Some(entries)
}

fn current(state: &EditorState, owners: Option<&(Vec<Entity>, u64)>) -> bool {
    owners.is_some_and(|(entities, revision)| *revision == state.asset_index_revision && entities == state.inspected_entities())
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let choice = name.strip_prefix(CHOICE).and_then(|index| index.parse::<usize>().ok());
    if choice.is_some() || name == NONE {
        let valid = keep_menu(state, name) && current(state, state.raw_image_texture_picker.as_ref()) && can_edit(state, app);
        state.close_menus();
        if valid {
            if let Some(i) = choice {
                let guid = Textures::get(state).choices.iter().find(|(index, _)| *index == i).map(|(_, guid)| *guid);
                if let Some(guid) = guid && let Some(asset) = state.asset_index.get(i) { bind(state, app, &asset.path.clone(), Some(guid)); }
            } else { clear(state, app); }
        }
        return true;
    }
    if !matches!(name, PICK | LOCATE | CLEAR) { return false; }
    if !can_edit(state, app) { return true; }
    match name {
        PICK => {
            state.raw_image_texture_picker = Some((state.inspected_entities().to_vec(), state.asset_index_revision));
            state.canvas_picker = Some(PICK.into());
            state.canvas_picker_page = 0;
            state.open_menu = OpenMenu::CanvasPicker;
        }
        LOCATE => {
            if let Some(texture) = common(state, app)
                && let Ok(index) = ColorTextureIndex::scan(&state.project_root)
                && let Ok(source) = index.resolve(texture.guid, &texture.path)
                && let Some(parent) = source.path.parent() {
                state.open_folder(parent.to_owned());
                state.selected_asset = Some(source.path.clone());
                state.focus_panel = FocusPanel::Project;
            }
        }
        CLEAR => { state.close_menus(); clear(state, app); }
        _ => {}
    }
    true
}

fn clear(state: &mut EditorState, app: &mut App) {
    edit_selection(state, app, |raw| raw.texture = RawImageTexture::default());
}

pub(crate) fn drop_project(state: &mut EditorState, app: &mut App, hit: &str, path: &Path, owners: Option<&(Vec<Entity>, u64)>) -> bool {
    if hit.split("::").next() != Some(PICK) { return false; }
    if current(state, owners) && path.is_file() { drop_asset(state, app, hit, path); }
    true
}

pub(crate) fn drop_asset(state: &mut EditorState, app: &mut App, hit: &str, path: &Path) -> bool {
    if hit.split("::").next() != Some(PICK) { return false; }
    if can_edit(state, app) { bind(state, app, path, None); }
    true
}

fn bind(state: &mut EditorState, app: &mut App, path: &Path, expected: Option<AssetGuid>) {
    let mut cache = Textures::scan(state);
    let result = cache.index.as_ref().map_err(Clone::clone).and_then(|index| {
        let source = index.resolve(None, &state.rel_path(path))?;
        if expected.is_some_and(|guid| guid != source.meta.guid) { return Err("Texture changed. Select it again.".into()); }
        source.validate_decode()?;
        Ok(RawImageTexture { guid: Some(source.meta.guid), path: source.relative.clone() })
    });
    match result {
        Ok(texture) => {
            cache.last = Some((texture.clone(), Ok(texture.path.clone())));
            edit_selection(state, app, |raw| raw.texture.clone_from(&texture));
        }
        Err(error) => state.log("WARN", error),
    }
    *state.raw_image_textures.get_mut() = Some(cache);
}

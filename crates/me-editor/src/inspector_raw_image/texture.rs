use super::*;
use crate::asset_db::relocation::MoveSource;
use me_asset::SpriteKey;
use me_base::AssetGuid;
use std::{cell::RefMut, path::{Path, PathBuf}};

pub(crate) struct Textures {
    root: PathBuf,
    revision: u64,
    index: Result<ColorTextureIndex, String>,
    last: Option<(RawImageTexture, Result<String, String>)>,
}

impl Textures {
    fn scan(state: &EditorState) -> Self {
        Self { root: state.project_root.clone(), revision: state.asset_index_revision,
            index: ColorTextureIndex::scan(&state.project_root), last: None }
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
        let picker = insp_widgets::picker_field(tree, state, PICK, None, &display, texture_picker::active(state));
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

pub(crate) fn picker(state: &EditorState, picker: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    (picker == PICK).then(|| texture_picker::entries(state))
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(name, PICK | LOCATE | CLEAR) { return false; }
    if !can_edit(state, app) { return true; }
    match name {
        PICK => {
            texture_picker::open(state);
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

pub(super) fn clear(state: &mut EditorState, app: &mut App) {
    set_texture(state, app, "Clear Raw Image Texture", RawImageTexture::default());
}

pub(crate) fn drop_project(state: &mut EditorState, app: &mut App, hit: &str, path: &Path, owners: Option<&(Vec<Entity>, u64)>, source: Option<&MoveSource>, key: Option<SpriteKey>) -> bool {
    if hit.split("::").next() != Some(PICK) { return false; }
    let current = owners.is_some_and(|(entities, revision)| *revision == state.asset_index_revision && entities == state.inspected_entities());
    if current && can_edit(state, app) && source.map_or_else(|| key.is_some_and(|key| state.project_slice_is_current(path, key)), |source| source.current(state, path)) {
        let relative = state.rel_path(path);
        bind(state, app, &relative, key.map(|key| key.guid));
    }
    true
}

pub(crate) fn drop_asset(state: &mut EditorState, app: &mut App, hit: &str, path: &Path) -> bool {
    if hit.split("::").next() != Some(PICK) { return false; }
    if can_edit(state, app) {
        let relative = state.rel_path(path);
        bind(state, app, &relative, None);
    }
    true
}

pub(super) fn bind(state: &mut EditorState, app: &mut App, path: &str, expected: Option<AssetGuid>) {
    let mut cache = Textures::scan(state);
    let result = cache.index.as_ref().map_err(Clone::clone).and_then(|index| {
        let source = index.resolve(None, path)?;
        if expected.is_some_and(|guid| guid != source.meta.guid) { return Err("Texture changed. Select it again.".into()); }
        source.validate_decode()?;
        Ok(RawImageTexture { guid: Some(source.meta.guid), path: source.relative.clone() })
    });
    match result {
        Ok(texture) => {
            cache.last = Some((texture.clone(), Ok(texture.path.clone())));
            set_texture(state, app, "Bind Raw Image Texture", texture);
        }
        Err(error) => state.log("WARN", error),
    }
    *state.raw_image_textures.get_mut() = Some(cache);
}

fn set_texture(state: &mut EditorState, app: &mut App, label: &str, texture: RawImageTexture) {
    if let &[entity] = state.inspected_entities() {
        let Some(mut raw) = app.world.get::<UiRawImage>(entity).cloned() else { return; };
        if raw.texture == texture { return; }
        raw.texture = texture;
        crate::canvas_ops::edit_components(state, app, entity, label, [me_scene::transaction::CanvasComponentEdit::RawImage(Some(raw))]);
    } else {
        edit_selection(state, app, |raw| raw.texture.clone_from(&texture));
    }
}

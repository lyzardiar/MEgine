//! Derived translations shared by the Canvas layout and paint passes.

use me_asset::{AssetMeta, string_table::StringTableIndex};
use me_ecs::{Entity, Resource, World};
use me_project::localization_settings::{PROJECT_LOCALIZATION_REL_PATH, ProjectLocalizationSettings};
use me_scene::{LocalizedParamValue, LocalizedTextBinding, UiDropdown, UiText};
use me_script::localization_api::{Catalog, LocalizationRuntime, Param, Resolution};
use std::{collections::HashMap, fs, path::{Path, PathBuf}, sync::Arc, time::SystemTime};
#[cfg(not(target_arch = "wasm32"))]
use std::{thread::{self, JoinHandle}, time::{Duration, Instant}};

#[cfg(test)]
mod tests;

#[derive(Default, Resource)]
pub struct ResolvedCanvasTexts {
    texts: HashMap<Entity, TextEntry>,
    options: HashMap<(Entity, usize), Resolution>,
    option_keys: HashMap<Entity, Vec<String>>,
    catalog: Option<Arc<Catalog>>,
    locale: String,
    warning_count: usize,
    locale_publications: u64,
}

struct TextEntry {
    binding: LocalizedTextBinding,
    literal: String,
    result: Resolution,
}

impl ResolvedCanvasTexts {
    pub fn get(&self, entity: Entity) -> Option<&Resolution> { self.texts.get(&entity).map(|entry| &entry.result) }
    pub fn option(&self, entity: Entity, index: usize) -> Option<&Resolution> { self.options.get(&(entity, index)) }
    pub fn locale_publications(&self) -> u64 { self.locale_publications }
    pub fn warning_count(&self) -> usize { self.warning_count }
}


/// Sample the layout used by plain localized Canvas text at its solved width.
pub fn plain_text_layout(world: &World, frame: &crate::CanvasFrame, entity: Entity) -> Option<Arc<me_ui::CachedLayout>> {
    let text = world.get::<UiText>(entity)?;
    let display = effective_ui_text(world, entity)?;
    let width = frame.effective_layout_rect(entity)?.size().x;
    Some(frame.shape_font_text(entity, display, frame.auto_sized_font_size(entity).unwrap_or(text.font_size), crate::canvas_content_fit::canvas_text_layout(text, false), Some(width), false))
}

pub fn plain_text_lines<'a>(display: &'a str, layout: &me_ui::CachedLayout) -> Vec<(&'a str, f32)> {
    layout.lines().map(|(bytes, width, _)| (&display[bytes], width)).collect()
}

pub fn effective_ui_text(world: &World, entity: Entity) -> Option<&str> {
    let text = world.get::<UiText>(entity)?;
    if !world.get::<LocalizedTextBinding>(entity).is_some_and(|binding| binding.enabled) { return Some(&text.text); }
    Some(world.get_resource::<ResolvedCanvasTexts>().and_then(|texts| texts.get(entity)).map_or(text.text.as_str(), |result| result.text.as_str()))
}

pub fn effective_dropdown_caption(world: &World, owner: Entity) -> Option<&str> {
    let dropdown = world.get::<UiDropdown>(owner)?;
    Some(crate::canvas_dropdown::caption_text(world, owner, dropdown))
}

pub(crate) fn option_text<'a>(world: &'a World, entity: Entity, index: usize, literal: &'a str) -> &'a str {
    world.get_resource::<ResolvedCanvasTexts>().and_then(|texts| texts.option(entity, index)).map_or(literal, |result| &result.text)
}

pub fn resolve_binding(catalog: &Catalog, locale: &str, binding: &LocalizedTextBinding, literal: &str) -> Resolution {
    catalog.resolve(locale, binding.table.as_ref(), binding.entry_id, &binding.key, literal, |name| {
        binding.params.get(name).map(|value| match value {
            LocalizedParamValue::Text(text) => Param::Text(text.clone()),
            LocalizedParamValue::Int(value) => Param::Int(*value),
            LocalizedParamValue::Float { value, precision } => Param::Float { value: *value, precision: *precision },
        })
    })
}

#[cfg(feature = "ron-format")]
pub fn load_catalog(project: &Path) -> Result<Catalog, String> {
    Ok(Catalog { settings: ProjectLocalizationSettings::load(project)?, tables: StringTableIndex::scan(project).map_err(|err| err.to_string())? })
}

#[cfg(not(feature = "ron-format"))]
pub fn load_catalog(_project: &Path) -> Result<Catalog, String> {
    Err("RON format disabled in this build".into())
}

fn has_component<T: me_ecs::bevy_ecs::prelude::Component>(world: &World) -> bool {
    let Some(id) = world.components().component_id::<T>() else { return false };
    world.archetypes().iter().any(|arch| !arch.is_empty() && arch.contains(id))
}

pub fn has_localization_demand(world: &mut World, project: &Path) -> bool {
    has_component::<LocalizedTextBinding>(world)
        || has_component::<me_script::ScriptComponents>(world)
        || (has_component::<UiDropdown>(world)
            && world.query::<&UiDropdown>().iter(world).any(|dropdown| {
                dropdown.options.iter().any(|option| !option.localization_key.is_empty())
            }))
        || project.join(PROJECT_LOCALIZATION_REL_PATH).exists()
        || project.join(me_project::PROJECT_FILE).exists()
}

fn relative_path(project: &Path, relative: &str) -> PathBuf {
    let mut path = project.to_path_buf();
    for part in relative.split('/').filter(|part| !part.is_empty()) {
        path.push(part);
    }
    path
}

pub fn install(world: &mut World, project: &Path, writable: Option<&Path>, watch: bool) {
    let (catalog, files) = match load_catalog(project) {
        Ok(catalog) => {
            let files = if watch {
                catalog.tables.sources().iter().map(|source| relative_path(project, &source.path)).collect()
            } else {
                Vec::new()
            };
            (catalog, files)
        }
        Err(error) => {
            tracing::warn!(%error, "Invalid project localization settings");
            (Catalog::default(), Vec::new())
        }
    };
    world.insert_resource(LocalizationRuntime::new(catalog, writable));
    world.remove_resource::<ResolvedCanvasTexts>();
    if watch {
        world.insert_resource(TableWatch::from_files(project, files));
    } else {
        world.remove_resource::<TableWatch>();
    }
}

pub fn install_empty(world: &mut World, project: &Path, writable: Option<&Path>, watch: bool) {
    world.insert_resource(LocalizationRuntime::new(Catalog::default(), writable));
    world.remove_resource::<ResolvedCanvasTexts>();
    if watch {
        world.insert_resource(TableWatch::from_files(project, Vec::new()));
    } else {
        world.remove_resource::<TableWatch>();
    }
}

#[derive(Resource)]
struct TableWatch {
    project: PathBuf,
    stamps: Arc<TableStamps>,
    #[cfg(not(target_arch = "wasm32"))]
    next_scan: Instant,
    #[cfg(not(target_arch = "wasm32"))]
    pending: Option<JoinHandle<Option<TableChange>>>,
}

type TableStamps = Vec<(PathBuf, Option<(SystemTime, u64)>)>;
type TableChange = (TableStamps, Result<Catalog, String>);
#[cfg(not(target_arch = "wasm32"))]
const TABLE_SCAN_INTERVAL: Duration = Duration::from_millis(500);

impl TableWatch {
    fn from_files(project: &Path, files: Vec<PathBuf>) -> Self {
        Self { project: project.to_owned(), stamps: Arc::new(stamps_from_files(project, files)),
            #[cfg(not(target_arch = "wasm32"))]
            next_scan: Instant::now() + TABLE_SCAN_INTERVAL,
            #[cfg(not(target_arch = "wasm32"))]
            pending: None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn poll(&mut self) -> Option<TableChange> {
        if let Some(job) = &self.pending {
            if !job.is_finished() { return None; }
            let result = self.pending.take().unwrap().join();
            self.next_scan = Instant::now() + TABLE_SCAN_INTERVAL;
            return result.unwrap_or_else(|_| { tracing::warn!("Project localization scan panicked"); None });
        }
        if Instant::now() < self.next_scan { return None; }
        let project = self.project.clone();
        let previous = Arc::clone(&self.stamps);
        match thread::Builder::new().name("localization-scan".into()).spawn(move || scan_if_changed(&project, &previous)) {
            Ok(job) => self.pending = Some(job),
            Err(error) => {
                self.next_scan = Instant::now() + TABLE_SCAN_INTERVAL;
                tracing::warn!(%error, "Could not start project localization scan");
            }
        }
        None
    }

    #[cfg(target_arch = "wasm32")]
    fn poll(&mut self) -> Option<TableChange> { scan_if_changed(&self.project, &self.stamps) }
}

fn stamps_from_files(project: &Path, files: Vec<PathBuf>) -> TableStamps {
    let mut paths = files.into_iter().flat_map(|path| [AssetMeta::sidecar_path(&path), path]).collect::<Vec<_>>();
    paths.push(project.join(PROJECT_LOCALIZATION_REL_PATH));
    paths.sort();
    paths.into_iter().map(|path| {
        let stamp = fs::metadata(&path).ok().and_then(|meta| Some((meta.modified().ok()?, meta.len())));
        (path, stamp)
    }).collect()
}

fn stamps(project: &Path) -> TableStamps {
    let files = StringTableIndex::paths(project).unwrap_or_default().into_iter().map(|(_, path)| path).collect();
    stamps_from_files(project, files)
}

fn scan_if_changed(project: &Path, previous: &TableStamps) -> Option<TableChange> {
    let next = stamps(project);
    (&next != previous).then(|| (next, load_catalog(project)))
}

fn apply_catalog_change(world: &mut World, (next, catalog): TableChange) {
    world.resource_mut::<TableWatch>().stamps = Arc::new(next);
    match catalog {
        Ok(catalog) => world.resource_mut::<LocalizationRuntime>().reload(catalog),
        Err(error) => tracing::warn!(%error, "Could not reload project localization"),
    }
}

/// Make a completed authoring write visible to Canvas immediately.
pub fn reload_authored_catalog(world: &mut World) {
    if let Some(mut watch) = world.get_resource_mut::<TableWatch>() {
        // An in-flight scan may have started before the write. Discard its result.
        #[cfg(not(target_arch = "wasm32"))]
        {
            watch.pending = None;
            watch.next_scan = Instant::now() + TABLE_SCAN_INTERVAL;
        }
        if let Some(change) = scan_if_changed(&watch.project, &watch.stamps) { apply_catalog_change(world, change); }
    }
    refresh(world);
}

pub fn refresh(world: &mut World) {
    if let Some(change) = world.get_resource_mut::<TableWatch>().and_then(|mut watch| watch.poll()) { apply_catalog_change(world, change); }
    let Some(mut runtime) = world.remove_resource::<LocalizationRuntime>() else { return; };
    runtime.apply_pending();
    let catalog = runtime.catalog.clone();
    let locale = runtime.active_locale().to_owned();
    let mut texts = world.remove_resource::<ResolvedCanvasTexts>().unwrap_or_default();
    let recalculate = texts.catalog.as_ref().is_none_or(|old| !Arc::ptr_eq(old, &catalog)) || locale != texts.locale;
    texts.catalog = Some(catalog.clone());
    texts.locale_publications += u64::from(locale != texts.locale);
    texts.locale.clone_from(&locale);
    texts.texts.retain(|entity, _| world.get::<UiText>(*entity).is_some() && world.get::<LocalizedTextBinding>(*entity).is_some_and(|binding| binding.enabled));
    for (entity, binding, text) in world.query::<(Entity, &LocalizedTextBinding, &UiText)>().iter(world) {
        if !binding.enabled { continue; }
        let changed = recalculate || texts.texts.get(&entity).is_none_or(|entry| {
            &entry.binding != binding || (binding.key.is_empty() && binding.entry_id.is_none() && entry.literal != text.text)
        });
        if changed {
            let result = resolve_binding(&catalog, &locale, binding, &text.text);
            runtime.warn(&result);
            texts.texts.insert(entity, TextEntry { binding: binding.clone(), literal: text.text.clone(), result });
        }
    }
    texts.options.retain(|(entity, _), _| world.get::<UiDropdown>(*entity).is_some());
    texts.option_keys.retain(|entity, _| world.get::<UiDropdown>(*entity).is_some());
    for (entity, dropdown) in world.query::<(Entity, &UiDropdown)>().iter(world) {
        let keys = dropdown.options.iter().take(me_scene::DROPDOWN_MAX_OPTIONS).map(|option| option.localization_key.as_str());
        if !recalculate && texts.option_keys.get(&entity).is_some_and(|prior| prior.iter().map(String::as_str).eq(keys.clone())) { continue; }
        texts.options.retain(|(owner, _), _| *owner != entity);
        texts.option_keys.insert(entity, keys.clone().map(str::to_owned).collect());
        for (index, key) in keys.enumerate().filter(|(_, key)| !key.is_empty()) {
            let result = catalog.resolve(&locale, None, None, key, "", |_| None);
            runtime.warn(&result);
            texts.options.insert((entity, index), result);
        }
    }
    texts.warning_count = runtime.warning_count();
    world.insert_resource(runtime);
    world.insert_resource(texts);
}

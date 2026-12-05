//! Derived translations shared by the Canvas layout and paint passes.

use me_asset::{AssetMeta, string_table::StringTableIndex};
use me_ecs::{Entity, Resource, World};
use me_project::localization_settings::{PROJECT_LOCALIZATION_REL_PATH, ProjectLocalizationSettings};
use me_scene::{LocalizedParamValue, LocalizedTextBinding, UiDropdown, UiText};
use me_script::localization_api::{Catalog, LocalizationRuntime, Param, Resolution};
use std::{collections::HashMap, fs, path::{Path, PathBuf}, sync::Arc, time::SystemTime};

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
    Some(frame.shape_font_text(entity, display, text.font_size, crate::canvas_content_fit::canvas_text_layout(text, false), Some(width), false))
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

pub fn load_catalog(project: &Path) -> Result<Catalog, String> {
    Ok(Catalog { settings: ProjectLocalizationSettings::load(project)?, tables: StringTableIndex::scan(project).map_err(|err| err.to_string())? })
}

pub fn install(world: &mut World, project: &Path, writable: Option<&Path>, watch: bool) {
    let catalog = load_catalog(project).unwrap_or_else(|error| {
        tracing::warn!(%error, "Invalid project localization settings");
        Catalog::default()
    });
    world.insert_resource(LocalizationRuntime::new(catalog, writable));
    world.remove_resource::<ResolvedCanvasTexts>();
    if watch {
        world.insert_resource(TableWatch { project: project.to_owned(), stamps: stamps(project) });
    } else {
        world.remove_resource::<TableWatch>();
    }
}

#[derive(Resource)]
struct TableWatch {
    project: PathBuf,
    stamps: Vec<(PathBuf, Option<(SystemTime, u64)>)>,
}

fn stamps(project: &Path) -> Vec<(PathBuf, Option<(SystemTime, u64)>)> {
    let files = StringTableIndex::paths(project).unwrap_or_default();
    let mut paths = files.into_iter().flat_map(|(_, path)| [AssetMeta::sidecar_path(&path), path]).collect::<Vec<_>>();
    paths.push(project.join(PROJECT_LOCALIZATION_REL_PATH));
    paths.sort();
    paths.into_iter().map(|path| {
        let stamp = fs::metadata(&path).ok().and_then(|meta| Some((meta.modified().ok()?, meta.len())));
        (path, stamp)
    }).collect()
}

fn reload_if_changed(world: &mut World) {
    let Some(watch) = world.get_resource::<TableWatch>() else { return; };
    let next = stamps(&watch.project);
    if next == watch.stamps { return; }
    match load_catalog(&watch.project) {
        Ok(catalog) => {
            world.resource_mut::<TableWatch>().stamps = next;
            world.resource_mut::<LocalizationRuntime>().reload(catalog);
        }
        Err(error) => {
            world.resource_mut::<TableWatch>().stamps = next;
            tracing::warn!(%error, "Could not reload project localization");
        }
    }
}

pub fn refresh(world: &mut World) {
    reload_if_changed(world);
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

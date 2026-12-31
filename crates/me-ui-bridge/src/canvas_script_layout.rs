//! Callback-local Canvas geometry built with the normal frame solver.

use crate::canvas_fit_scroll::FittedScrolls;
use crate::canvas_font::{LayoutTextInputs, layout_text_inputs};
use crate::canvas_input_field::CanvasInputFields;
use crate::canvas_scrollbar::ScrollbarBindings;
use crate::{CanvasFrame, CanvasRoot, CanvasScreenPlan, CanvasView};
use bevy_ecs::{prelude::*, world::WorldId};
use me_ecs::ParentEntity;
use me_scene::{AspectRatioFitter, ContentSizeFitter, LocalizedTextBinding, RectTransform, ScrollRect, UiDropdown, UiInputField, UiLayoutElement, UiLayoutGroup, UiScrollbar, UiText};
use me_script::{ScriptCanvasCoordinates, ScriptCanvasLayoutSource, localization_api::{LanguageSnapshot, LocalizationRuntime}};
use me_ui::{CanvasTextLayout, ShapedTextMetrics, text_edit::TextEdit};
use std::{borrow::Cow, collections::HashMap, sync::Arc};

type TextMeasure = dyn Fn(Entity, &str, Option<f32>) -> Result<Option<ShapedTextMetrics>, ()> + Send + Sync;

/// Optional deterministic measurement and failure injection for headless replays.
#[derive(Clone, Resource)]
pub struct CanvasLayoutMeasure(Arc<TextMeasure>);

impl CanvasLayoutMeasure {
    pub fn new(measure: impl Fn(Entity, &str, Option<f32>) -> Result<Option<ShapedTextMetrics>, ()> + Send + Sync + 'static) -> Self {
        Self(Arc::new(measure))
    }

    pub(crate) fn text(&self, entity: Entity, display: &str, width: Option<f32>) -> Result<Option<ShapedTextMetrics>, ()> {
        (self.0)(entity, display, width)
    }
}

impl PartialEq for CanvasLayoutMeasure {
    fn eq(&self, other: &Self) -> bool { Arc::ptr_eq(&self.0, &other.0) }
}

pub(crate) struct LayoutPreview<'a> {
    text: HashMap<Entity, &'a str>,
    edit: Option<&'a (Entity, TextEdit)>,
    language: Option<LanguageSnapshot>,
}

impl<'a> LayoutPreview<'a> {
    pub(crate) fn effective_text(&self, world: &'a World, entity: Entity) -> Cow<'a, str> {
        let Some(label) = world.get::<UiText>(entity) else { return "".into(); };
        // The committed setText path replaces the literal and disables its binding.
        if let Some(&literal) = self.text.get(&entity) { return literal.into(); }
        if let Some(language) = &self.language
            && let Some(binding) = world.get::<LocalizedTextBinding>(entity).filter(|binding| binding.enabled)
        {
            return crate::canvas_localization::resolve_binding(&language.catalog, &language.locale, binding, &label.text).text.into();
        }
        crate::canvas_localization::effective_ui_text(world, entity).unwrap_or_default().into()
    }

    pub(crate) fn caption_text(&self, world: &'a World, owner: Entity, control: &'a UiDropdown) -> Cow<'a, str> {
        if let Some(language) = &self.language {
            let index = control.effective_value() as usize;
            if let Some(option) = control.options.get(index).filter(|_| index < me_scene::DROPDOWN_MAX_OPTIONS) {
                if option.localization_key.is_empty() { return option.text.as_str().into(); }
                return language.catalog.resolve(&language.locale, None, None, &option.localization_key, "", |_| None).text.into();
            }
        }
        crate::canvas_dropdown::caption_text(world, owner, control).into()
    }

    pub(crate) fn edit(&self, owner: Entity, field: &UiInputField) -> Option<&TextEdit> {
        self.edit.filter(|(focused, _)| *focused == owner && field.interactable && !field.read_only).map(|(_, edit)| edit)
    }
}

#[derive(PartialEq)]
struct NodeLayoutInput {
    entity: Entity,
    parent: Option<Entity>,
    rect: Option<RectTransform>,
    scale: me_base::Vec2,
    group: Option<UiLayoutGroup>,
    element: Option<UiLayoutElement>,
    content_fit: Option<ContentSizeFitter>,
    aspect_fit: Option<AspectRatioFitter>,
    safe_area: Option<me_scene::UiSafeArea>,
    scroll: Option<ScrollRect>,
    scrollbar: Option<UiScrollbar>,
    text: Option<UiText>,
    text_override: Option<(CanvasTextLayout, bool)>,
    rich_text: bool,
}

#[derive(PartialEq)]
struct LayoutInput {
    world: WorldId,
    view: CanvasView,
    roots: Vec<CanvasRoot>,
    nodes: Vec<NodeLayoutInput>,
    virtual_contents: HashMap<Entity, (Entity, f32)>,
    fonts: (u64, usize),
    measure: Option<CanvasLayoutMeasure>,
}

#[derive(Clone)]
pub(crate) struct CanvasGeometryKey {
    input: Arc<LayoutInput>,
    scrolls: FittedScrolls,
}

impl PartialEq for CanvasGeometryKey {
    fn eq(&self, other: &Self) -> bool {
        self.input == other.input && self.scrolls.same_layout_input(&other.scrolls)
    }
}

impl CanvasGeometryKey {
    pub(crate) fn new(world: &World, view: CanvasView, roots: &[CanvasRoot], entities: &[Entity], text: &LayoutTextInputs<'_>, slider_rects: &HashMap<Entity, RectTransform>, virtual_contents: &HashMap<Entity, (Entity, f32)>, fonts: (u64, usize)) -> Self {
        let nodes = entities.iter().map(|&entity| {
            let text_override = text.overrides.get(&entity).map(|value| value.parts());
            let label = world.get::<UiText>(entity).cloned().map(|mut label| {
                label.text = text_override.map_or_else(|| text.displays.get(&entity).map_or("", |display| display.as_ref()), |(display, _, _)| display).to_owned();
                label.raycast_target = false;
                label
            });
            let rect = slider_rects.get(&entity).or_else(|| world.get::<RectTransform>(entity)).copied();
            let scale = if rect.is_some() && world.get::<me_scene::UiCanvas>(entity).is_none() {
                crate::canvas::rect_local_scale(world, entity)
            } else { me_base::Vec2::ONE };
            NodeLayoutInput {
                entity, parent: world.get::<ParentEntity>(entity).map(|parent| parent.0),
                rect, scale,
                group: world.get::<UiLayoutGroup>(entity).copied(), element: world.get::<UiLayoutElement>(entity).copied(),
                content_fit: world.get::<ContentSizeFitter>(entity).copied(), aspect_fit: world.get::<AspectRatioFitter>(entity).copied(),
                safe_area: world.get::<me_scene::UiSafeArea>(entity).copied(),
                scroll: world.get::<ScrollRect>(entity).copied(), scrollbar: world.get::<UiScrollbar>(entity).copied(),
                text: label, text_override: text_override.map(|(_, layout, edit)| (layout, edit)), rich_text: text.markup.contains_key(&entity),
            }
        }).collect();
        Self { input: Arc::new(LayoutInput { world: world.id(), view, roots: roots.to_vec(), nodes, virtual_contents: virtual_contents.clone(), fonts,
            measure: world.get_resource::<CanvasLayoutMeasure>().cloned() }), scrolls: FittedScrolls::default() }
    }

    pub(crate) fn with_scrolls(mut self, scrolls: &FittedScrolls) -> Self {
        self.scrolls = scrolls.clone();
        self
    }
}

pub(crate) fn layout_source(frame: &CanvasFrame, view: CanvasView, screen: Option<Arc<CanvasScreenPlan>>, inputs: &CanvasInputFields) -> ScriptCanvasLayoutSource {
    let fitted_scrolls = frame.view().filter(|last| last.id == view.id).map_or_else(FittedScrolls::default, |_| frame.fitted_scrolls.clone());
    let virtual_contents = frame.virtual_contents.clone();
    let edit = inputs.layout_edit();
    let legacy = frame.scrollbar_legacy_layouts.clone();
    let solve = move |world: &World, writes: &[(Entity, String)], previous: Option<&ScriptCanvasCoordinates>| -> Result<_, ()> {
        let mut candidate = CanvasFrame::default();
        candidate.screen = screen.clone();
        candidate.fitted_scrolls = fitted_scrolls.clone();
        candidate.virtual_contents = virtual_contents.clone();
        if let Some(pending) = world.get_resource::<crate::canvas_script_scroll::PendingScriptScrolls>() {
            pending.seed_fitted(view.id, &mut candidate.fitted_scrolls);
        }
        let hierarchy = candidate.prepare_geometry(world, view, None);
        let sliders = crate::canvas_slider::slider_rects(world, &hierarchy);
        let entities = hierarchy.canvas_entities(world, &candidate.roots);
        candidate.fonts.begin(world);
        candidate.fonts.resolve_nodes(world, &entities, false);
        let preview = LayoutPreview { text: writes.iter().map(|(entity, value)| (*entity, value.as_str())).collect(), edit: edit.as_ref(),
            language: world.get_resource::<LocalizationRuntime>().map(LocalizationRuntime::snapshot) };
        let text = layout_text_inputs(world, &entities, None, &candidate.fonts, Some(&preview));
        let key = CanvasGeometryKey::new(world, view, &candidate.roots, &entities, &text, &sliders, &candidate.virtual_contents, candidate.fonts.identity())
            .with_scrolls(&candidate.fitted_scrolls);
        if previous.and_then(ScriptCanvasCoordinates::layout_key) == Some(&key) { return Ok(None); }
        let scrollbars = ScrollbarBindings::collect(world);
        candidate.solve_geometry(world, view, &hierarchy, &scrollbars, &sliders, &text, true)?;
        Ok(Some((candidate, key, scrollbars)))
    };
    let solve = Arc::new(solve);
    let refresh = solve.clone();
    ScriptCanvasLayoutSource::new(move |world, writes, previous| {
        Ok(refresh(world, writes, previous)?.map(|(candidate, key, _)| candidate.script_coordinates(world, view.viewport, Some(key))))
    }).with_scroll(crate::canvas_script_scroll::valid_binding, move |world, binding, value| {
        let Ok(Some((mut candidate, _, bars))) = solve(world, &[], None) else { return false; };
        candidate.rebuild_scrollbars(world, bars);
        crate::canvas_script_scroll::commit(&mut candidate, world, binding, value, legacy.get(&binding.owner).copied())
    })
}

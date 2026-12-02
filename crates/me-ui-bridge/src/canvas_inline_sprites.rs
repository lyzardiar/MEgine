//! Native host publication of Sprite samples for Canvas text.

use bevy_ecs::prelude::*;
use me_render::{SceneRenderer, sprite_assets::{InlineSpriteSample, InlineSpriteState, SpriteAssets, SpriteReference, SpriteSampling}};
use me_scene::UiText;
use parking_lot::Mutex;
use std::{collections::{BTreeSet, HashMap, HashSet}, ops::Range, path::{Path, PathBuf}, time::Duration};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasInlineSpriteBox {
    pub key: String,
    pub source_range: Range<usize>,
    pub logical_index: usize,
    pub line_index: usize,
    /// Target pixels for legacy Overlay nodes, top-down node-local coordinates otherwise.
    pub rect: me_ui::UiRect,
}

#[derive(Clone, Copy, Debug)]
pub struct CanvasInlineSpriteProbe<'a> {
    pub placement: &'a CanvasInlineSpriteBox,
    pub reference: &'a SpriteReference,
    pub sample: Option<&'a InlineSpriteSample>,
    pub resource_epoch: u64,
}

impl crate::CanvasFrame {
    /// Observe authored geometry and the published sample independently, including missing references.
    pub fn inline_sprite_probes<'a>(&'a self, world: &'a World, entity: Entity) -> impl Iterator<Item = CanvasInlineSpriteProbe<'a>> {
        let assets = world.get_resource::<CanvasInlineSpriteAssets>();
        self.text_links.get(&entity).into_iter().flat_map(move |layout| layout.inline_boxes.iter().filter_map(move |placement| {
            let reference = layout.sprites.get(&placement.key)?;
            Some(CanvasInlineSpriteProbe { placement, reference, sample: assets.and_then(|assets| assets.sample(reference)), resource_epoch: assets.map_or(0, CanvasInlineSpriteAssets::epoch) })
        }))
    }
}

#[derive(Resource)]
pub struct CanvasInlineSpriteAssets {
    project: PathBuf,
    host_epoch: Option<u64>,
    references: BTreeSet<SpriteReference>,
    samples: HashMap<SpriteReference, InlineSpriteSample>,
    last_scan: Instant,
    epoch: u64,
    reported: Mutex<HashSet<(Entity, String, u64)>>,
}

impl CanvasInlineSpriteAssets {
    /// Publish textures independently of layout. Pass the host's asset epoch when it owns catalog refresh.
    pub fn sync(world: &mut World, renderer: &mut SceneRenderer, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path, host_epoch: Option<u64>) {
        let references: BTreeSet<_> = world.query::<&UiText>().iter(world).filter(|text| text.inline_sprites_enabled)
            .flat_map(|text| text.inline_sprite_bindings.iter().take(me_scene::MAX_INLINE_SPRITE_BINDINGS).map(me_scene::InlineSpriteBinding::sprite_reference)).collect();
        if references.is_empty() { world.remove_resource::<Self>(); return; }
        let current = world.get_resource::<Self>();
        let now = Instant::now();
        let sources_changed = host_epoch.is_none() && assets.as_ref().and_then(|assets| assets.as_ref().ok()).is_some_and(SpriteAssets::inline_sprite_sources_changed);
        // A missing GUID can be restored at a new path that has never been watched.
        let retry = host_epoch.is_none() && current.is_some_and(|current| now.duration_since(current.last_scan) >= Duration::from_secs(1)
            && current.samples.iter().any(|(reference, sample)| reference.guid.is_some() && matches!(sample.state, InlineSpriteState::Missing { .. })));
        let same_inputs = current.is_some_and(|current| current.project == project && current.host_epoch == host_epoch && current.references == references);
        if same_inputs && !sources_changed && !retry { return; }
        if sources_changed || retry {
            let refreshed = assets.as_mut().and_then(|assets| assets.as_mut().ok()).is_some_and(|assets| assets.refresh().is_ok());
            if !refreshed { *assets = Some(SpriteAssets::open(project)); }
        }
        let assets = assets.get_or_insert_with(|| SpriteAssets::open(project));
        let samples: HashMap<_, _> = references.iter().map(|reference| {
            let sample = match assets {
                Ok(assets) => assets.resolve_inline_sprite(renderer, reference),
                Err(reason) => InlineSpriteSample { generation: 0, state: InlineSpriteState::Missing { reason: reason.clone() } },
            };
            (reference.clone(), sample)
        }).collect();
        if same_inputs && current.is_some_and(|current| current.samples == samples) {
            world.resource_mut::<Self>().last_scan = now;
            return;
        }
        let epoch = current.map_or(1, |current| current.epoch + 1);
        let mut reported = HashSet::new();
        if let Some(current) = current.filter(|current| current.project == project) {
            let retained: HashSet<_> = current.samples.iter().filter(|(key, sample)| samples.get(*key) == Some(*sample)).map(|(_, sample)| sample.generation).collect();
            reported.extend(current.reported.lock().iter().filter(|(_, _, generation)| retained.contains(generation)).cloned());
        }
        world.insert_resource(Self { project: project.to_owned(), host_epoch, references, samples, last_scan: now, epoch, reported: Mutex::new(reported) });
    }

    pub fn epoch(&self) -> u64 { self.epoch }

    pub fn sample(&self, reference: &SpriteReference) -> Option<&InlineSpriteSample> { self.samples.get(reference) }

    pub(crate) fn report(&self, entity: Entity, key: &str, sample: &InlineSpriteSample) {
        let (status, reason) = match &sample.state {
            InlineSpriteState::Ready { sampling: SpriteSampling::SourceFallback { reason, .. }, .. } => ("SourceFallback", reason),
            InlineSpriteState::Missing { reason } => ("Missing", reason),
            _ => return,
        };
        if self.reported.lock().insert((entity, key.to_owned(), sample.generation)) {
            tracing::warn!(?entity, key, epoch = self.epoch, generation = sample.generation, status, %reason, "Canvas inline Sprite");
        }
    }
}

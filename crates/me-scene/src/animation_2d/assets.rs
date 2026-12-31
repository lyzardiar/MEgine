//! Frozen motion data and shared future-frame Sprite preflight.

use super::{AnimationDriver2D, AnimationPlayer2D};
use bevy_ecs::prelude::*;
use me_anim::{anim2d::{AnimationClip2D, ClipRef, ControllerRef, SpriteFrameRef}, controller::{AnimatorController, AnimatorStateNode, AnimatorTransition, BlendTree1D, OverrideLayer2D}};
use me_anim::controller::legacy::{decode_controller_bin, is_controller_binary};
pub use me_anim::controller::legacy::encode_controller_bin;
use me_asset::{AnimationAssetIndex, ImporterKind};
use me_base::AssetGuid;
use me_platform::Vfs;
use me_render::{SceneRenderer, sprite_assets::{LoadedSprite, SpriteAssets, SpriteReference}};
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

#[cfg(test)]
mod binary_tests;

#[derive(Clone, Default)]
struct Motions<T> {
    by_guid: BTreeMap<AssetGuid, Result<T, String>>,
    reference_errors: BTreeMap<AssetGuid, BTreeMap<String, String>>,
}

impl<T> Motions<T> {
    fn extend(&mut self, added: Self) {
        for (guid, motion) in added.by_guid { self.by_guid.entry(guid).or_insert(motion); }
        for (guid, errors) in added.reference_errors { self.reference_errors.entry(guid).or_default().extend(errors); }
    }

    fn load(&mut self, index: &AnimationAssetIndex, guid: AssetGuid, hint: &str, importer: ImporterKind, read: impl FnOnce(&Path) -> Result<Vec<u8>, String>, parse: impl FnOnce(&[u8]) -> Result<T, String>) {
        match index.resolve(guid, hint, importer) {
            Ok(path) => {
                self.by_guid.entry(guid).or_insert_with(|| {
                    let source = read(path).map_err(|error| format!("{}: {error}", path.display()))?;
                    parse(&source)
                });
            }
            Err(error) => { self.reference_errors.entry(guid).or_default().insert(hint.to_owned(), error); }
        }
    }

    fn get(&self, guid: AssetGuid, hint: &str) -> Result<&T, &str> {
        if let Some(error) = self.reference_errors.get(&guid).and_then(|errors| errors.get(hint)) { return Err(error); }
        self.by_guid.get(&guid).ok_or("motion is not configured in this session")?.as_ref().map_err(String::as_str)
    }
}

#[derive(Clone, Default)]
pub struct AnimationAssets2D {
    clips: Motions<AnimationClip2D>,
    controllers: Motions<LoadedController2D>,
    sprite_references: BTreeSet<SpriteReference>,
    sprite_faults: SpriteFaults2D,
    motion_sprite_origins: BTreeMap<SpriteReference, String>,
}

#[derive(Clone, Default)]
struct LoadedController2D {
    value: AnimatorController,
    override_error: Option<String>,
}

pub fn encode_motion_bin(clip: &AnimationClip2D) -> Result<Vec<u8>, String> {
    clip.encode_bin().map_err(|error| error.to_string())
}

impl LoadedController2D {
    fn parse_bytes(bytes: &[u8]) -> Result<Self, String> {
        if is_controller_binary(bytes) {
            return decode_controller_bin(bytes).map(|value| Self { value, override_error: None });
        }
        #[cfg(feature = "ron-format")]
        {
            let source = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
            return Self::parse(source);
        }
        #[cfg(not(feature = "ron-format"))]
        {
            Err("RON format support is disabled; expected a MEBIN01 or MEBIN02 binary controller".into())
        }
    }

    #[cfg(feature = "ron-format")]
    fn parse(source: &str) -> Result<Self, String> {
        match ron::from_str(source) {
            Ok(value) => Ok(Self { value, override_error: None }),
            Err(error) => {
                let value = controller_with_ignored_override(source).ok_or_else(|| error.to_string())?;
                Ok(Self { value, override_error: Some(error.to_string()) })
            }
        }
    }
}

/// Recover a readable base Controller when only the extension has the wrong RON type.
#[cfg(feature = "ron-format")]
fn controller_with_ignored_override(source: &str) -> Option<AnimatorController> {
    #[derive(serde::Deserialize)]
    #[serde(rename = "AnimatorController")]
    struct RawOverride<'a> {
        #[serde(borrow)]
        override_layer_2d: &'a ron::value::RawValue,
    }
    let value = ron::from_str::<RawOverride<'_>>(source).ok()?.override_layer_2d.get_ron();
    // RawValue borrows exactly the extension's source range, including its Option tag.
    let start = (value.as_ptr() as usize).checked_sub(source.as_ptr() as usize)?;
    let end = start.checked_add(value.len())?;
    let base = [source.get(..start)?, "None", source.get(end..)?].concat();
    ron::from_str(&base).ok()
}

pub type SpriteFaults2D = BTreeMap<SpriteReference, String>;

pub fn sprite_reference_2d(frame: &SpriteFrameRef) -> SpriteReference {
    SpriteReference { guid: Some(frame.sprite_guid), path: frame.sprite_path.clone(), slice_id: frame.sprite_slice_id }
}

impl AnimationAssets2D {
    pub(super) fn extend(&mut self, added: Self) {
        self.clips.extend(added.clips);
        self.controllers.extend(added.controllers);
        self.sprite_references.extend(added.sprite_references);
        self.sprite_faults.extend(added.sprite_faults);
        self.motion_sprite_origins.extend(added.motion_sprite_origins);
    }

    pub(super) fn retain_scene_motions(&mut self, world: &mut World) {
        let mut controllers = BTreeSet::new();
        let mut clips = BTreeSet::new();
        for player in world.query::<&AnimationPlayer2D>().iter(world) {
            match &player.driver {
                AnimationDriver2D::Timeline(reference) => { clips.insert(reference.guid); }
                AnimationDriver2D::Animator(reference) => {
                    controllers.insert(reference.guid);
                    if let Ok(controller) = self.controller(reference) { clips.extend(reachable_clips(controller).into_iter().map(|clip| clip.guid)); }
                }
                AnimationDriver2D::Unassigned => {}
            }
        }
        self.clips.by_guid.retain(|guid, _| clips.contains(guid));
        self.clips.reference_errors.retain(|guid, _| clips.contains(guid));
        self.controllers.by_guid.retain(|guid, _| controllers.contains(guid));
        self.controllers.reference_errors.retain(|guid, _| controllers.contains(guid));
        self.sprite_references = self.clips.by_guid.values().filter_map(|clip| clip.as_ref().ok())
            .flat_map(|clip| clip.sprite_frames()).map(sprite_reference_2d).collect();
        self.sprite_faults.retain(|reference, _| self.sprite_references.contains(reference));
        self.motion_sprite_origins.clear();
        self.collect_motion_sprite_origins();
    }

    /// Load every configured motion and all states reachable from the default state. Asset
    /// failures remain attached to the frozen session so other motions can still run.
    pub fn load(world: &mut World, project: &Path) -> Result<Self, String> {
        Self::load_with_controller_overrides(world, project, &[])
    }

    /// Load a preview from the in-memory document without changing the on-disk Controller.
    pub fn load_with_controller_override(world: &mut World, project: &Path, guid: AssetGuid, controller: &AnimatorController) -> Result<Self, String> {
        Self::load_with_controller_overrides(world, project, &[(guid, controller)])
    }

    /// Apply unsaved authoring documents to the 2D Animator bindings in this Play session.
    pub fn load_with_controller_overrides(world: &mut World, project: &Path, candidates: &[(AssetGuid, &AnimatorController)]) -> Result<Self, String> {
        let mut assets = Self::load_with(world, candidates, || AnimationAssetIndex::scan(project), |path| std::fs::read(path).map_err(|error| error.to_string()))?;
        let overlay_frames = assets.controllers.by_guid.values().filter_map(|controller| controller.as_ref().ok())
            .flat_map(|controller| override_states(&controller.value)).filter_map(|state| state.motion_2d.as_ref())
            .filter_map(|clip| assets.clip(clip).ok()).flat_map(AnimationClip2D::sprite_frames).map(sprite_reference_2d).collect::<BTreeSet<_>>();
        assets.validate_local_sprite_sources(project, overlay_frames);
        Ok(assets)
    }

    /// Read Timeline clips and reachable Animator clips from a mounted payload.
    /// Use sprite_references to preflight all current and future frame Sprites with the host resolver.
    pub fn load_from_vfs(world: &mut World, vfs: &Vfs, mounted_paths: &[String]) -> Result<Self, String> {
        Self::load_with(world, &[], || AnimationAssetIndex::from_vfs(vfs, mounted_paths), |path| {
            let path = path.to_str().ok_or("VFS 2D motion path is not UTF-8")?;
            vfs.read_bytes(path).map_err(|error| error.to_string())
        })
    }

    fn load_with(world: &mut World, candidates: &[(AssetGuid, &AnimatorController)], index: impl FnOnce() -> Result<AnimationAssetIndex, String>, read: impl Fn(&Path) -> Result<Vec<u8>, String>) -> Result<Self, String> {
        let drivers: Vec<_> = world.query::<&AnimationPlayer2D>().iter(world).map(|player| &player.driver)
            .filter(|driver| **driver != AnimationDriver2D::Unassigned).cloned().collect();
        if drivers.is_empty() { return Ok(Self::default()); }
        let index = index()?;
        let mut assets = Self::default();
        for driver in drivers {
            match driver {
                AnimationDriver2D::Unassigned => {}
                AnimationDriver2D::Timeline(reference) => assets.load_clip(&index, &reference, &read),
                AnimationDriver2D::Animator(reference) => {
                    if let Some(&(guid, controller)) = candidates.iter().find(|(guid, _)| *guid == reference.guid) {
                        assets.controllers.by_guid.entry(guid).or_insert_with(|| Ok(LoadedController2D { value: controller.clone(), override_error: None }));
                    } else {
                        assets.controllers.load(&index, reference.guid, &reference.path, ImporterKind::AnimatorController, &read, LoadedController2D::parse_bytes);
                    }
                    if let Ok(controller) = assets.controller(&reference) {
                        for clip in reachable_clips(controller) { assets.load_clip(&index, &clip, &read); }
                    }
                }
            }
        }
        assets.collect_motion_sprite_origins();
        Ok(assets)
    }

    fn load_clip(&mut self, index: &AnimationAssetIndex, reference: &ClipRef, read: impl FnOnce(&Path) -> Result<Vec<u8>, String>) {
        self.clips.load(index, reference.guid, &reference.path, ImporterKind::Animation2DClip, read, |bytes| {
            let (clip, diagnostics) = AnimationClip2D::from_bytes(bytes).map_err(|error| error.to_string())?;
            for diagnostic in diagnostics {
                tracing::warn!(guid = %reference.guid, path = %reference.path, %diagnostic, "Ignored 2D animation clip entry");
            }
            Ok(clip)
        });
        if let Ok(clip) = self.clips.get(reference.guid, &reference.path) {
            self.sprite_references.extend(clip.sprite_frames().map(sprite_reference_2d));
        }
    }

    pub fn clip(&self, reference: &ClipRef) -> Result<&AnimationClip2D, &str> {
        self.clips.get(reference.guid, &reference.path)
    }

    pub fn controller(&self, reference: &ControllerRef) -> Result<&AnimatorController, &str> {
        self.controllers.get(reference.guid, &reference.path).map(|controller| &controller.value)
    }

    pub(super) fn has_events(&self) -> bool {
        self.clips.by_guid.values().any(|clip| clip.as_ref().is_ok_and(|clip| !clip.events.is_empty()))
    }

    pub fn sprite_references(&self) -> &BTreeSet<SpriteReference> { &self.sprite_references }

    /// Player preflight skips SpriteFrame tracks whose scene slot is a shared part member.
    pub fn scene_sprite_references(&self, world: &mut World) -> BTreeSet<SpriteReference> {
        let mut references = BTreeSet::new();
        for (owner, player) in world.query::<(Entity, &AnimationPlayer2D)>().iter(world) {
            let clips = match &player.driver {
                AnimationDriver2D::Timeline(reference) => vec![reference.clone()],
                AnimationDriver2D::Animator(reference) => self.controller(reference).map_or_else(|_| Vec::new(), |controller| {
                    let valid_override = self.validate_override_layer_graph(reference.guid, controller).is_ok();
                    motion_references(controller, valid_override)
                }),
                AnimationDriver2D::Unassigned => continue,
            };
            for clip in clips.iter().filter_map(|reference| self.clip(reference).ok()) {
                for track in &clip.tracks {
                    if matches!(track.kind, me_anim::anim2d::TrackKind2D::SpriteFrame { .. }) {
                        let target = if track.slot == 0 { Some(owner) } else { player.bindings().get(&track.slot).and_then(|target| target.target(world)) };
                        if target.and_then(|entity| world.get::<me_render::SpriteSkin2D>(entity)).is_some_and(|skin| skin.shared_member.is_some()) { continue; }
                    }
                    references.extend(track.kind.sprite_frames().map(sprite_reference_2d));
                }
            }
        }
        references
    }

    pub fn sprite_faults(&self) -> &SpriteFaults2D { &self.sprite_faults }

    fn collect_motion_sprite_origins(&mut self) {
        for (&guid, controller) in &self.controllers.by_guid {
            let Ok(LoadedController2D { value: controller, .. }) = controller else { continue };
            for state in reachable_states(controller) {
                if !has_blend_tree(state) { continue; }
                for (field, clip) in tree_references(state).chain(state.motion_2d.iter().map(|clip| ("motion_2d fallback".into(), clip))) {
                    let Ok(loaded) = self.clips.get(clip.guid, &clip.path) else { continue };
                    for frame in loaded.sprite_frames().map(sprite_reference_2d) {
                        self.motion_sprite_origins.entry(frame).or_insert_with(|| tree_clip_origin(guid, controller, state, &field, clip));
                    }
                }
            }
        }
        for (&guid, controller) in &self.controllers.by_guid {
            let Ok(LoadedController2D { value: controller, .. }) = controller else { continue };
            for state in override_states(controller) {
                let Some(clip) = &state.motion_2d else { continue };
                let Ok(loaded) = self.clips.get(clip.guid, &clip.path) else { continue };
                for frame in loaded.sprite_frames().map(sprite_reference_2d) {
                    self.motion_sprite_origins.entry(frame).or_insert_with(|| override_clip_origin(guid, controller, state, clip));
                }
            }
        }
    }

    pub fn sprite_preflight_error(&self, reference: &SpriteReference, error: impl std::fmt::Display) -> String {
        let detail = format!("2D animation Sprite {:?} #{} ({}): {error}", reference.guid, reference.slice_id, reference.path);
        match self.motion_sprite_origins.get(reference) {
            Some(origin) => format!("{origin}: {detail}"),
            None => detail,
        }
    }

    /// Packaged Player startup requires all referenced motion data to be usable.
    pub fn validate_packaged_motions(&self) -> Result<(), String> {
        fn first_error<T>(motions: &Motions<T>) -> Option<&String> {
            motions.reference_errors.values().flat_map(BTreeMap::values).next()
                .or_else(|| motions.by_guid.values().find_map(|motion| motion.as_ref().err()))
        }
        for (&guid, controller) in &self.controllers.by_guid {
            if let Ok(LoadedController2D { value: controller, .. }) = controller {
                self.validate_controller_blend_trees(guid, controller)?;
                self.validate_override_layer(guid, controller)?;
            }
        }
        first_error(&self.clips).or_else(|| first_error(&self.controllers)).map_or(Ok(()), |error| Err(error.clone()))
    }

    pub fn validate_controller_blend_trees(&self, guid: AssetGuid, controller: &AnimatorController) -> Result<(), String> {
        if let Some(graph) = &controller.sub_state_machine_2d {
            graph.validate(controller).map_err(|error| format!("Animator {guid} ({:?}): {error}", controller.controller_name))?;
        }
        for state in reachable_states(controller) {
            if !has_blend_tree(state) { continue; }
            if let Some(tree) = &state.blend_tree_1d { self.blend_tree_default(guid, controller, state, tree)?; }
            if state.blend_tree_2d_directional.is_some() { self.directional_defaults(guid, controller, state)?; }
            if state.blend_tree_2d_cartesian.is_some() { self.cartesian_defaults(guid, controller, state)?; }
            if let Some(fallback) = &state.motion_2d {
                self.clip(fallback).map_err(|error| format!("Animator {guid} ({:?}) state {:?} motion_2d {} ({}): {error}",
                    controller.controller_name, state.name, fallback.guid, fallback.path))?;
            }
        }
        Ok(())
    }

    /// Validate the graph and its reachable data. Runtime checks the author weight separately.
    pub fn validate_override_layer_graph(&self, guid: AssetGuid, controller: &AnimatorController) -> Result<(), String> {
        if let Some(error) = self.controllers.by_guid.get(&guid).and_then(|entry| entry.as_ref().ok()).and_then(|entry| entry.override_error.as_ref()) {
            return Err(format!("{}: {error}", override_origin(guid, controller)));
        }
        let Some(layer) = &controller.override_layer_2d else { return Ok(()) };
        layer.validate_graph(&controller.parameters).map_err(|error| format!("{}.{error}", override_origin(guid, controller)))?;
        for state in reachable_flat_states(&layer.states, &layer.default_state, &layer.transitions) {
            let Some(clip) = &state.motion_2d else { continue };
            let context = || override_clip_origin(guid, controller, state, clip);
            let loaded = self.clip(clip).map_err(|error| format!("{}: {error}", context()))?;
            for frame in loaded.sprite_frames().map(sprite_reference_2d) {
                if let Some(error) = self.sprite_faults.get(&frame) {
                    return Err(format!("{} Sprite {:?} #{} ({}): {error}", context(), frame.guid, frame.slice_id, frame.path));
                }
            }
        }
        Ok(())
    }

    pub fn validate_override_layer(&self, guid: AssetGuid, controller: &AnimatorController) -> Result<(), String> {
        if let Some(layer) = &controller.override_layer_2d {
            OverrideLayer2D::validate_weight(layer.weight).map_err(|error| format!("{}.weight: {error}", override_origin(guid, controller)))?;
        }
        self.validate_override_layer_graph(guid, controller)
    }

    /// Validate the proposed document before saving it, including references absent from the saved graph.
    pub fn validate_authored_override_layer(project: &Path, guid: AssetGuid, controller: &AnimatorController) -> Result<(), String> {
        let Some(layer) = &controller.override_layer_2d else { return Ok(()) };
        OverrideLayer2D::validate_weight(layer.weight).map_err(|error| format!("{}.weight: {error}", override_origin(guid, controller)))?;
        layer.validate_graph(&controller.parameters).map_err(|error| format!("{}.{error}", override_origin(guid, controller)))?;
        let references: Vec<_> = reachable_flat_states(&layer.states, &layer.default_state, &layer.transitions).into_iter().filter_map(|state| state.motion_2d.as_ref()).collect();
        if references.is_empty() { return Ok(()); }
        let index = AnimationAssetIndex::scan(project).map_err(|error| format!("{}.motion_2d: {error}", override_origin(guid, controller)))?;
        let mut assets = Self::default();
        for clip in references { assets.load_clip(&index, clip, |path| std::fs::read(path).map_err(|error| error.to_string())); }
        assets.validate_local_sprite_sources(project, assets.sprite_references.clone());
        assets.validate_override_layer_graph(guid, controller)
    }

    pub(super) fn blend_tree_default(&self, guid: AssetGuid, controller: &AnimatorController, state: &AnimatorStateNode, tree: &BlendTree1D) -> Result<f32, String> {
        let context = |detail| format!("Animator {guid} ({:?}) state {:?} blend_tree_1d: {detail}", controller.controller_name, state.name);
        if state.blend_tree_2d_directional.is_some() { return Err(context("conflicts with blend_tree_2d_directional".into())); }
        if state.blend_tree_2d_cartesian.is_some() { return Err(context("conflicts with blend_tree_2d_cartesian".into())); }
        let default = tree.validate(&controller.parameters).map_err(|error| context(error.to_string()))?;
        for (row, child) in tree.children.iter().enumerate() {
            self.clip(&child.clip).map_err(|error| context(format!("children[{row}].clip {} ({}): {error}", child.clip.guid, child.clip.path)))?;
        }
        Ok(default)
    }

    pub(super) fn directional_defaults(&self, guid: AssetGuid, controller: &AnimatorController, state: &AnimatorStateNode) -> Result<[f32; 2], String> {
        let context = |detail| format!("Animator {guid} ({:?}) state {:?} blend_tree_2d_directional: {detail}", controller.controller_name, state.name);
        let tree = state.blend_tree_2d_directional.as_ref().expect("directional state");
        if state.blend_tree_1d.is_some() { return Err(context("conflicts with blend_tree_1d".into())); }
        if state.blend_tree_2d_cartesian.is_some() { return Err(context("conflicts with blend_tree_2d_cartesian".into())); }
        let defaults = tree.validate(&controller.parameters).map_err(context)?;
        for (field, clip) in tree.references() {
            self.clip(clip).map_err(|error| context(format!("{field} {} ({}): {error}", clip.guid, clip.path)))?;
        }
        Ok(defaults)
    }

    pub(super) fn cartesian_defaults(&self, guid: AssetGuid, controller: &AnimatorController, state: &AnimatorStateNode) -> Result<[f32; 2], String> {
        let context = |detail| format!("Animator {guid} ({:?}) state {:?} blend_tree_2d_cartesian: {detail}", controller.controller_name, state.name);
        let tree = state.blend_tree_2d_cartesian.as_ref().expect("Cartesian state");
        if state.blend_tree_1d.is_some() { return Err(context("conflicts with blend_tree_1d".into())); }
        if state.blend_tree_2d_directional.is_some() { return Err(context("conflicts with blend_tree_2d_directional".into())); }
        if state.has_motion_3d() { return Err(context("conflicts with 3D motion".into())); }
        let defaults = tree.validate(&controller.parameters).map_err(context)?;
        for (field, clip) in tree.references() {
            self.clip(clip).map_err(|error| context(format!("{field} {} ({}): {error}", clip.guid, clip.path)))?;
        }
        Ok(defaults)
    }

    /// Refresh source validation at the host's asset generation boundary. Motion data stays frozen.
    pub fn validate_sprites(&mut self, sprites: &mut SpriteAssets) {
        self.sprite_faults = validate_sprite_references_2d(sprites, self.sprite_references.iter().cloned());
    }

    fn validate_local_sprite_sources(&mut self, project: &Path, references: BTreeSet<SpriteReference>) {
        if references.is_empty() { return; }
        self.sprite_faults = match SpriteAssets::open(project) {
            Ok(mut sprites) => validate_sprite_references_2d(&mut sprites, references),
            Err(error) => references.into_iter().map(|reference| (reference, error.clone())).collect(),
        };
    }

    /// Strict Player startup path. Every configured future frame uses the same GPU resolver
    /// as static Sprites, including atlas page fallback. The host retains the resulting textures.
    pub fn preflight_sprites(&self, sprites: &mut SpriteAssets, renderer: &mut SceneRenderer) -> Result<Vec<(SpriteReference, LoadedSprite)>, String> {
        self.sprite_references.iter().map(|reference| {
            sprites.resolve(renderer, reference).map(|loaded| (reference.clone(), loaded))
                .map_err(|error| self.sprite_preflight_error(reference, error))
        }).collect()
    }
}

fn tree_clip_origin(guid: AssetGuid, controller: &AnimatorController, state: &AnimatorStateNode, field: &str, clip: &ClipRef) -> String {
    format!("Animator {guid} ({:?}) state {:?} {field} {} ({})", controller.controller_name, state.name, clip.guid, clip.path)
}

fn override_origin(guid: AssetGuid, controller: &AnimatorController) -> String {
    format!("Animator {guid} ({:?}) Override Layer override_layer_2d", controller.controller_name)
}

fn override_clip_origin(guid: AssetGuid, controller: &AnimatorController, state: &AnimatorStateNode, clip: &ClipRef) -> String {
    format!("{}.states[{:?}].motion_2d {} ({})", override_origin(guid, controller), state.name, clip.guid, clip.path)
}

fn has_blend_tree(state: &AnimatorStateNode) -> bool {
    state.blend_tree_1d.is_some() || state.blend_tree_2d_directional.is_some() || state.blend_tree_2d_cartesian.is_some()
}

fn tree_references(state: &AnimatorStateNode) -> impl Iterator<Item = (String, &ClipRef)> {
    state.blend_tree_1d.iter().flat_map(|tree| tree.children.iter().enumerate().map(|(row, child)| (format!("blend_tree_1d.children[{row}].clip"), &child.clip)))
        .chain(state.blend_tree_2d_directional.iter().flat_map(|tree| tree.references().map(|(field, clip)| (format!("blend_tree_2d_directional.{field}"), clip))))
        .chain(state.blend_tree_2d_cartesian.iter().flat_map(|tree| tree.references().map(|(field, clip)| (format!("blend_tree_2d_cartesian.{field}"), clip))))
}

pub fn validate_sprite_references_2d(sprites: &mut SpriteAssets, references: impl IntoIterator<Item = SpriteReference>) -> SpriteFaults2D {
    references.into_iter().filter_map(|reference| sprites.validate_source(&reference).err().map(|error| (reference, error))).collect()
}

/// Enumerate clip references reachable from the default state by ordinary or Any State links.
/// Path hints stay attached to each reference so build and runtime resolve the same inputs.
pub fn reachable_clips(controller: &AnimatorController) -> Vec<ClipRef> {
    motion_references(controller, true)
}

fn motion_references(controller: &AnimatorController, include_override: bool) -> Vec<ClipRef> {
    let base = reachable_states(controller).into_iter().flat_map(|state| {
        state.motion_2d.iter().chain(tree_references(state).map(|(_, clip)| clip))
    });
    if !include_override || controller.override_layer_2d.is_none() { return base.cloned().collect(); }
    let mut references = BTreeSet::new();
    let overlay = override_states(controller).into_iter().filter_map(|state| state.motion_2d.as_ref());
    base.chain(overlay).filter(|clip| references.insert((clip.guid, clip.path.as_str()))).cloned().collect()
}

fn reachable_states(controller: &AnimatorController) -> Vec<&AnimatorStateNode> {
    if let Some(graph) = &controller.sub_state_machine_2d {
        return graph.resolve(controller).reachable().into_iter().map(|index| &controller.states[index]).collect();
    }
    reachable_flat_states(&controller.states, &controller.default_state, &controller.transitions)
}

fn override_states(controller: &AnimatorController) -> Vec<&AnimatorStateNode> {
    controller.override_layer_2d.as_ref().filter(|layer| layer.validate_graph(&controller.parameters).is_ok())
        .map_or_else(Vec::new, |layer| reachable_flat_states(&layer.states, &layer.default_state, &layer.transitions))
}

fn reachable_flat_states<'a>(nodes: &'a [AnimatorStateNode], entry: &'a str, transitions: &'a [AnimatorTransition]) -> Vec<&'a AnimatorStateNode> {
    let mut stack = vec![entry];
    let mut reached = BTreeSet::new();
    let mut states = Vec::new();
    while let Some(name) = stack.pop() {
        if !reached.insert(name) { continue; }
        let Some(state) = nodes.iter().find(|state| state.name == name) else { continue };
        states.push(state);
        stack.extend(transitions.iter().filter(|link| link.from_state == name || link.from_state == "Any State").map(|link| link.to_state.as_str()));
    }
    states
}

#[cfg(all(test, feature = "ron-format"))]
mod vfs_tests;

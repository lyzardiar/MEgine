//! Project Sprite Slice choices and published Canvas sampling for the inline Sprite Inspector.

use crate::{canvas_ops::image_asset, canvas_preview::asset_meta, state::{EditorState, FocusPanel}};
use me_app::App;
use me_asset::{ImporterKind, SpriteAssetIndex, SpriteKey, SpriteMode, SpriteSlice};
use me_render::sprite_assets::{InlineSpriteState, SpriteSampling};
use me_scene::InlineSpriteRef;
use me_ui_bridge::CanvasInlineSpriteAssets;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SpriteChoice {
    pub(crate) reference: InlineSpriteRef,
    pub(crate) name: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SpriteStatus { Atlas, Source, SourceFallback, Missing, NotSampled }

impl SpriteStatus {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Atlas => "Atlas",
            Self::Source => "Source",
            Self::SourceFallback => "SourceFallback",
            Self::Missing => "Missing",
            Self::NotSampled => "Not yet sampled",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SpriteFeedback {
    pub(crate) name: String,
    pub(crate) status: SpriteStatus,
    pub(crate) detail: Option<String>,
}

/// Multiple Sprites expose their applied Project slices. Single Sprites expose their implicit slice #0.
pub(crate) fn entries(state: &EditorState) -> Vec<SpriteChoice> {
    let mut choices = Vec::new();
    for asset in state.asset_index.iter().filter(|asset| !asset.is_dir && image_asset(&asset.path)) {
        let path = state.rel_path(&asset.path);
        if let Some(source) = state.project_sprite_sources.get(&asset.path) {
            for slice in &source.slices {
                choices.push(SpriteChoice { reference: InlineSpriteRef { guid: Some(source.guid), path: path.clone(), slice_id: slice.id },
                    name: format!("{path} / {} #{}", slice.name, slice.id) });
            }
        } else if let Some(meta) = asset_meta(&asset.path).filter(|meta| meta.importer == ImporterKind::Sprite && meta.sprite.mode == SpriteMode::Single) {
            choices.push(SpriteChoice { reference: InlineSpriteRef { guid: Some(meta.guid), path: path.clone(), slice_id: 0 }, name: path });
        }
    }
    choices.sort_by(|a, b| a.reference.path.cmp(&b.reference.path).then(a.reference.slice_id.cmp(&b.reference.slice_id)));
    choices
}

/// Re-read the live identity and region before accepting a possibly stale picker row.
pub(crate) fn resolve_choice(state: &EditorState, reference: &InlineSpriteRef) -> Result<InlineSpriteRef, String> {
    let index = SpriteAssetIndex::scan(&state.project_root).map_err(|error| error.to_string())?;
    let source = index.resolve(reference.guid, &reference.path).map_err(|error| error.to_string())?;
    if reference.slice_id != 0 && (source.meta.sprite.mode != SpriteMode::Multiple || slice_by_id(&source.meta.sprite.slices, reference.slice_id).is_none()) {
        return Err(format!("{}: missing or ambiguous Sprite slice #{}", source.relative, reference.slice_id));
    }
    let size = source.dimensions().map_err(|error| format!("{}: {error}", source.relative))?;
    source.meta.sprite.region(size, reference.slice_id).map_err(|error| format!("{}: {error}", source.relative))?;
    Ok(InlineSpriteRef { guid: Some(source.meta.guid), path: source.relative.clone(), slice_id: reference.slice_id })
}

/// A missing slice can still be repaired by revealing its owning Sprite.
pub(crate) fn locate(state: &mut EditorState, reference: &InlineSpriteRef) -> Result<(), String> {
    let index = SpriteAssetIndex::scan(&state.project_root).map_err(|error| error.to_string())?;
    let source = index.resolve(reference.guid, &reference.path).map_err(|error| error.to_string())?;
    let parent = source.path.parent().ok_or_else(|| format!("{} has no Project folder", source.relative))?.to_owned();
    let key = SpriteKey { guid: source.meta.guid, slice_id: reference.slice_id };
    let has_slice = source.meta.sprite.mode == SpriteMode::Multiple && slice_by_id(&source.meta.sprite.slices, key.slice_id).is_some();
    let cached_slice = state.project_sprite_sources.get(&source.path).is_some_and(|known| known.guid == key.guid && slice_by_id(&known.slices, key.slice_id).is_some());
    if !state.asset_index.iter().any(|asset| asset.path == source.path) || has_slice != cached_slice { state.refresh_assets(); }
    state.project_search.clear();
    state.open_folder(parent);
    state.selected_asset = Some(source.path.clone());
    state.project_sprite_slice = if has_slice && state.project_slice_is_current(&source.path, key) {
        state.expanded_project_sprites.insert(key.guid);
        key.slice_id
    } else { 0 };
    state.focus_panel = FocusPanel::Project;
    state.script_ui.project_reveal.set(true);
    Ok(())
}

pub(crate) fn feedback(app: &App, state: &EditorState, reference: &InlineSpriteRef) -> SpriteFeedback {
    let name = display_name(state, reference);
    let sample = app.world.get_resource::<CanvasInlineSpriteAssets>().and_then(|assets| assets.sample(&reference.into()));
    let (status, detail) = match sample.map(|sample| &sample.state) {
        Some(InlineSpriteState::Ready { sampling: SpriteSampling::Atlas(atlas), .. }) => (SpriteStatus::Atlas, Some(format!("Atlas page {}", atlas.page))),
        Some(InlineSpriteState::Ready { sampling: SpriteSampling::SourceFallback { reason, .. }, .. }) => (SpriteStatus::SourceFallback, Some(reason.clone())),
        Some(InlineSpriteState::Ready { sampling: SpriteSampling::Source { .. }, .. }) => (SpriteStatus::Source, None),
        Some(InlineSpriteState::Missing { reason }) => {
            let guid = reference.guid.map_or_else(|| "None".to_owned(), |guid| guid.to_string());
            (SpriteStatus::Missing, Some(format!("{reason}\n{} #{} · GUID {guid}", reference.path, reference.slice_id)))
        }
        None => (SpriteStatus::NotSampled, None),
    };
    SpriteFeedback { name, status, detail }
}

fn slice_by_id(slices: &[SpriteSlice], id: u32) -> Option<&SpriteSlice> {
    let mut matches = slices.iter().filter(|slice| slice.id == id);
    let slice = matches.next()?;
    matches.next().is_none().then_some(slice)
}

fn display_name(state: &EditorState, reference: &InlineSpriteRef) -> String {
    let hint = state.project_root.join(&reference.path);
    let mut sources = state.project_sprite_sources.iter().filter(|(path, source)| {
        reference.guid.map_or_else(|| **path == hint, |guid| source.guid == guid)
    });
    if let Some((path, source)) = sources.next() && sources.next().is_none()
        && let Some(slice) = slice_by_id(&source.slices, reference.slice_id)
    {
        return format!("{} / {} #{}", state.rel_path(path), slice.name, slice.id);
    }
    if !reference.path.is_empty() { return format!("{} #{}", reference.path, reference.slice_id); }
    reference.guid.map_or_else(|| "Unassigned Sprite".to_owned(), |guid| format!("{guid} #{}", reference.slice_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::{AssetMeta, SpriteAtlasCatalog, bake_sprite_atlases};
    use me_gpu::{GpuDevice, wgpu};
    use me_render::SceneRenderer;
    use me_scene::{InlineSpriteBinding, UiText};
    use std::{fs, path::{Path, PathBuf}};

    const SPRITE: &str = "assets/Sprites/Geometry.png";
    const MOVED: &str = "assets/Moved/Geometry.png";

    fn artifact_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/canvas-inline-inspector-assets")
    }

    struct Project(PathBuf);

    impl Project {
        fn new(name: &str) -> Self {
            let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-text-inline-sprites");
            let project = Self(artifact_root().join(format!("{name}-{}", std::process::id())));
            for relative in ["meproject.ron", SPRITE, "assets/Sprites/Geometry.png.meta", "assets/Sprites/Inline.spriteatlas.ron", "assets/Sprites/Inline.spriteatlas.ron.meta"] {
                let target = project.0.join(relative);
                fs::create_dir_all(target.parent().unwrap()).unwrap();
                fs::copy(fixture.join(relative), target).unwrap();
            }
            project
        }

        fn state(&self) -> EditorState {
            let mut state = EditorState::for_project(self.0.clone(), self.0.join("assets"));
            state.refresh_assets();
            state
        }

        fn delete_coin(&self, relative: &str) {
            let path = self.0.join(relative);
            let mut meta = asset_meta(&path).unwrap();
            meta.sprite.slices.retain(|slice| slice.id != 1);
            meta.write(&path).unwrap();
        }
    }

    impl Drop for Project {
        fn drop(&mut self) {
            if let (Ok(root), Ok(path)) = (artifact_root().canonicalize(), self.0.canonicalize()) && path.parent() == Some(root.as_path()) {
                let _ = fs::remove_dir_all(path);
            }
        }
    }

    #[test]
    fn inline_sprite_assets_revalidate_stable_slice_after_move_and_replacement() {
        let project = Project::new("picker");
        let old = project.0.join(SPRITE);
        let moved = project.0.join(MOVED);
        let single = "assets/Sprites/Single.png";
        fs::copy(&old, project.0.join(single)).unwrap();
        AssetMeta::for_path(single, ImporterKind::Sprite).write(&project.0.join(single)).unwrap();
        let mut state = project.state();
        let rows = entries(&state);
        assert_eq!(rows.iter().map(|choice| (choice.reference.path.as_str(), choice.reference.slice_id)).collect::<Vec<_>>(), [(SPRITE, 1), (SPRITE, 2), (single, 0)]);
        assert_eq!(rows[0].name, "assets/Sprites/Geometry.png / Coin #1");
        assert_eq!(resolve_choice(&state, &rows[2].reference).unwrap(), rows[2].reference);
        let reference = rows[0].reference.clone();
        assert_eq!(resolve_choice(&state, &reference).unwrap(), reference);

        fs::create_dir_all(moved.parent().unwrap()).unwrap();
        fs::rename(&old, &moved).unwrap();
        fs::rename(AssetMeta::sidecar_path(&old), AssetMeta::sidecar_path(&moved)).unwrap();
        let canonical = resolve_choice(&state, &reference).unwrap();
        assert_eq!((canonical.guid, canonical.path.as_str(), canonical.slice_id), (reference.guid, MOVED, 1));

        // The original hint now refers to a different GUID with the same slice ID.
        fs::copy(&moved, &old).unwrap();
        let mut replacement = AssetMeta::for_path("assets/Replacement.png", ImporterKind::Sprite);
        replacement.sprite = asset_meta(&moved).unwrap().sprite;
        replacement.write(&old).unwrap();
        assert_ne!(Some(replacement.guid), reference.guid);
        assert_eq!(resolve_choice(&state, &reference).unwrap(), canonical);

        state.project_search = "old search".into();
        locate(&mut state, &reference).unwrap();
        assert_eq!(state.selected_asset.as_ref(), Some(&moved));
        assert_eq!(state.project_sprite_slice, 1);
        assert_eq!(state.focus_panel, FocusPanel::Project);
        assert!(state.project_search.is_empty() && state.expanded_project_sprites.contains(&reference.guid.unwrap()));

        project.delete_coin(MOVED);
        assert!(resolve_choice(&state, &reference).unwrap_err().contains("slice #1"));
        locate(&mut state, &reference).unwrap();
        assert_eq!(state.selected_asset.as_ref(), Some(&moved));
        assert_eq!(state.project_sprite_slice, 0);
        assert!(entries(&state).iter().all(|choice| choice.reference.path != MOVED || choice.reference.slice_id != 1));

        fs::remove_file(&moved).unwrap();
        fs::remove_file(AssetMeta::sidecar_path(&moved)).unwrap();
        assert!(resolve_choice(&state, &reference).unwrap_err().contains("identity conflict"));
        assert!(locate(&mut state, &reference).unwrap_err().contains("identity conflict"));
        assert_eq!(state.selected_asset.as_ref(), Some(&moved));
        assert_eq!(reference.path, SPRITE);
    }

    #[test]
    fn inline_sprite_assets_feedback_reads_published_offscreen_samples() {
        let project = Project::new("feedback");
        let mut state = project.state();
        let reference = entries(&state)[0].reference.clone();
        let mut app = App::new();
        app.world.spawn(UiText { inline_sprites_enabled: true,
            inline_sprite_bindings: vec![InlineSpriteBinding { key: "coin".into(), sprite: reference.clone(), ..Default::default() }],
            ..Default::default()
        });

        let before = feedback(&app, &state, &reference);
        assert_eq!(before.status.label(), "Not yet sampled");
        assert_eq!(before.name, "assets/Sprites/Geometry.png / Coin #1");
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut publish = |app: &mut App, epoch| CanvasInlineSpriteAssets::sync(&mut app.world, &mut renderer, &mut None, &project.0, Some(epoch));

        publish(&mut app, 1);
        assert_eq!(feedback(&app, &state, &reference).status, SpriteStatus::Source);
        let manifests = bake_sprite_atlases(&project.0, false).unwrap();
        let index = SpriteAssetIndex::scan(&project.0).unwrap();
        let page = SpriteAtlasCatalog::open(&project.0, &index).unwrap().page_path(&manifests[0], 0).unwrap();
        publish(&mut app, 2);
        assert_eq!(feedback(&app, &state, &reference).status, SpriteStatus::Atlas);

        fs::rename(&page, page.with_extension("held")).unwrap();
        publish(&mut app, 3);
        let fallback = feedback(&app, &state, &reference);
        assert_eq!(fallback.status, SpriteStatus::SourceFallback);
        assert!(fallback.detail.is_some_and(|detail| !detail.is_empty()));

        project.delete_coin(SPRITE);
        state.refresh_assets();
        publish(&mut app, 4);
        let missing = feedback(&app, &state, &reference);
        assert_eq!(missing.status, SpriteStatus::Missing);
        assert_eq!(missing.name, format!("{SPRITE} #1"));
        let detail = missing.detail.unwrap();
        assert!(detail.contains("missing slice ID 1") && detail.contains(SPRITE) && detail.contains(&reference.guid.unwrap().to_string()));
    }
}

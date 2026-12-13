//! UA-06 fault injection through the Editor authoring and Sprite sampling entry points.

use super::{Verification, VerifyResult, select_asset, wait_for_pack};
use crate::control_actions::{handle_unity_command, inspect_asset, route_dynamic_click};
use crate::state::{ActiveModal, EditorState};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteAssetIndex, SpriteMode};
use me_render::sprite_assets::{SpriteAssets, SpriteReference, SpriteSampling};
use me_ui::{UiTree, WidgetKind};
use std::{fs, path::{Path, PathBuf}};

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/ua-06/{}-{nonce}", std::process::id()));
        fs::create_dir_all(root.join("assets")).unwrap();
        Self(root.canonicalize().unwrap())
    }

    fn sprite(&self, name: &str, slices: bool, srgb: bool) -> (PathBuf, AssetMeta) {
        let relative = format!("assets/{name}.png");
        let path = self.0.join(&relative);
        image::RgbaImage::from_pixel(32, 32, image::Rgba([24, 128, 64, 255])).save(&path).unwrap();
        let mut meta = AssetMeta::for_path(&relative, ImporterKind::Sprite);
        meta.sprite.srgb = srgb;
        if slices {
            meta.sprite.mode = SpriteMode::Multiple;
            meta.sprite.add_slice("First".into(), [0, 0, 10, 10]).unwrap();
            meta.sprite.add_slice("Second".into(), [12, 12, 10, 10]).unwrap();
        }
        meta.write(&path).unwrap();
        (path, meta)
    }

    fn atlas(&self, name: &str, entries: Vec<SpriteAtlasEntry>) -> (PathBuf, AssetMeta) {
        let relative = format!("assets/{name}.spriteatlas.ron");
        let path = self.0.join(&relative);
        SpriteAtlas { entries, ..Default::default() }.write(&path).unwrap();
        let meta = AssetMeta::for_path(&relative, ImporterKind::SpriteAtlas);
        meta.write(&path).unwrap();
        (path, meta)
    }

    fn entry(&self, path: &Path, meta: &AssetMeta, slice_id: u32) -> SpriteAtlasEntry {
        SpriteAtlasEntry::Sprite { guid: meta.guid, path: path.strip_prefix(&self.0).unwrap().to_string_lossy().replace('\\', "/"), slice_id }
    }

    fn state(&self) -> (EditorState, App) {
        (EditorState::for_project(self.0.clone(), self.0.join("assets")), crate::build_editor_app(true))
    }

    fn catalog(&self) -> SpriteAtlasCatalog { SpriteAtlasCatalog::open(&self.0, &SpriteAssetIndex::scan(&self.0).unwrap()).unwrap() }
}

impl Drop for Project { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

fn command(state: &mut EditorState, app: &mut App, id: &str) { assert!(handle_unity_command(id, state, app, None), "{id}"); }

fn edit(state: &mut EditorState, app: &mut App, field: &str, raw: &str) {
    command(state, app, &format!("CanvasEdit_{field}"));
    assert_eq!(state.numeric_field.as_deref(), Some(field));
    state.numeric_draft = raw.into();
    crate::inspector_2d_actions::commit_field(state, app);
}

fn has_text(tree: &UiTree, expected: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains(expected)))
}

fn atlas_tree(state: &EditorState, path: &Path) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::sprite_atlas_ui::build(&mut tree, state, path, 420.0, 720.0);
    tree.set_root(root);
    tree.compute_layout(420.0, 720.0);
    tree
}

#[test]
fn sprite_recovery_atlas_draft_validation_and_leave() {
    let project = Project::new();
    let (image, sprite) = project.sprite("source", true, true);
    let member = project.entry(&image, &sprite, 1);
    let (atlas, meta) = project.atlas("test", vec![member.clone()]);
    me_asset::bake_sprite_atlases(&project.0, false).unwrap();
    let catalog = project.catalog();
    let manifest = catalog.manifest(meta.guid).unwrap();
    let page = catalog.page_path(manifest, 0).unwrap();
    let index = SpriteAtlasCatalog::index_path(&project.0);
    let before = [&atlas, &AssetMeta::sidecar_path(&atlas), &index, &page].map(|path| fs::read(path).unwrap());
    let (mut state, mut app) = project.state();
    inspect_asset(&mut state, atlas.clone());

    for raw in ["2.5", "1", "9", "garbage"] {
        edit(&mut state, &mut app, "AtlasPadding", raw);
        command(&mut state, &mut app, "SpriteAtlasApplyBtn");
        command(&mut state, &mut app, "SpriteAtlasPackBtn");
        command(&mut state, &mut app, "CanvasEdit_AtlasPadding");
        assert_eq!(state.numeric_draft, raw);
        assert!(has_text(&atlas_tree(&state, &atlas), "integer from 2 to 8 px"));
        crate::inspector_2d_actions::commit_field(&mut state, &mut app);
    }

    command(&mut state, &mut app, "SpriteAtlasRevertBtn");
    assert!(!crate::sprite_atlas_ui::add_entry(&mut state, project.entry(&image, &sprite, 77)));
    assert!(has_text(&atlas_tree(&state, &atlas), "missing slice ID 77"));
    assert!(!crate::sprite_atlas_ui::add_entry(&mut state, SpriteAtlasEntry::Folder { path: "assets/missing".into() }));
    assert!(has_text(&atlas_tree(&state, &atlas), "assets/missing"));
    assert!(!state.sprite_atlas.as_ref().unwrap().dirty());

    let mut changed = sprite.clone();
    changed.sprite.mode = SpriteMode::Single;
    changed.sprite.slices.clear();
    changed.write(&image).unwrap();
    command(&mut state, &mut app, "SpriteAtlasPackBtn");
    assert!(!state.sprite_atlas.as_ref().unwrap().packing());
    assert!(has_text(&atlas_tree(&state, &atlas), "missing slice ID 1"));
    sprite.write(&image).unwrap();

    command(&mut state, &mut app, "SpriteAtlasRevertBtn");
    let (conflict, _) = project.atlas("conflict", vec![member]);
    edit(&mut state, &mut app, "AtlasPadding", "4");
    command(&mut state, &mut app, "SpriteAtlasPackBtn");
    let tree = atlas_tree(&state, &atlas);
    assert!(has_text(&tree, "Ownership conflict"));
    assert!(has_text(&tree, "assets/conflict.spriteatlas.ron"));
    assert_eq!([&atlas, &AssetMeta::sidecar_path(&atlas), &index, &page].map(|path| fs::read(path).unwrap()), before);
    fs::remove_file(AssetMeta::sidecar_path(&conflict)).unwrap();
    fs::remove_file(conflict).unwrap();

    route_dynamic_click("ProjDir_Root", false, &mut state, &mut app, None);
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    command(&mut state, &mut app, "SpriteDraftStay");
    assert_eq!(state.selected_asset.as_deref(), Some(atlas.as_path()));
    assert!(state.sprite_atlas.as_ref().unwrap().dirty());
    route_dynamic_click("ProjDir_Root", false, &mut state, &mut app, None);
    command(&mut state, &mut app, "SpriteDraftDiscard");
    assert!(state.selected_asset.is_none());
    assert_eq!(fs::read(&atlas).unwrap(), before[0]);

    inspect_asset(&mut state, atlas.clone());
    edit(&mut state, &mut app, "AtlasPadding", "8");
    route_dynamic_click("ProjDir_Root", false, &mut state, &mut app, None);
    command(&mut state, &mut app, "SpriteDraftApply");
    assert!(state.selected_asset.is_none());
    assert_eq!(SpriteAtlas::load(&atlas).unwrap().padding_px, 8);
    assert_eq!(fs::read(index).unwrap(), before[2]);
    assert_eq!(fs::read(page).unwrap(), before[3]);
    println!("A3 draft: invalid padding, missing slice/folder and ownership conflict preserved author/sidecar/index/page bytes; Stay, Discard and Apply verified");
}

#[test]
fn sprite_recovery_slice_rejects_external_changes_and_preserves_geometry() {
    let project = Project::new();
    let (image, meta) = project.sprite("source", true, true);
    let sidecar = AssetMeta::sidecar_path(&image);
    let original = fs::read(&sidecar).unwrap();
    let source = fs::read(&image).unwrap();
    let (mut state, mut app) = project.state();
    inspect_asset(&mut state, image.clone());
    command(&mut state, &mut app, "SpriteEditorOpenBtn");
    command(&mut state, &mut app, "SpriteSliceSelect_1");
    for (field, raw) in [("SliceName", "Second"), ("SliceRectX", "30"), ("SliceRectW", "0"), ("SlicePivotX", "1.2"), ("SliceRight", "11"), ("SliceTop", "-2"), ("ImportPpu", "NaN")] {
        edit(&mut state, &mut app, field, raw);
        let draft = state.sprite_import.as_ref().unwrap();
        assert_eq!(draft.field_raw(field), Some(raw));
        assert_eq!(draft.settings, meta.sprite);
        assert_eq!(draft.selected_slice, 1);
        assert!(!draft.can_apply());
        command(&mut state, &mut app, "SpriteEditorApplyBtn");
        assert_eq!(fs::read(&sidecar).unwrap(), original);
    }
    command(&mut state, &mut app, "SpriteEditorCancelBtn");
    command(&mut state, &mut app, "SpriteEditorOpenBtn");
    command(&mut state, &mut app, "SpriteSliceSelect_1");
    edit(&mut state, &mut app, "SliceName", "Renamed");
    for (fault, expected) in [("changed sidecar", "changed on disk"), ("missing sidecar", "is missing"), ("missing source", "is missing"), ("changed source", "changed on disk")] {
        match fault {
            "changed sidecar" => {
                let mut external = meta.clone();
                external.sprite.pixels_per_unit = 64.0;
                external.write(&image).unwrap();
            }
            "missing sidecar" => fs::remove_file(&sidecar).unwrap(),
            "missing source" => fs::remove_file(&image).unwrap(),
            _ => fs::write(&image, b"changed bytes").unwrap(),
        }
        let before = [fs::read(&image).ok(), fs::read(&sidecar).ok()];
        command(&mut state, &mut app, "SpriteEditorApplyBtn");
        let draft = state.sprite_import.as_ref().unwrap();
        assert!(draft.diagnostics().any(|reason| reason.contains(expected)), "{fault}");
        assert_eq!(draft.settings.slices[0].name, "Renamed");
        assert_eq!(draft.selected_slice, 1);
        assert_eq!([fs::read(&image).ok(), fs::read(&sidecar).ok()], before, "{fault}");
        fs::write(&image, &source).unwrap();
        fs::write(&sidecar, &original).unwrap();
    }
    command(&mut state, &mut app, "SpriteEditorApplyBtn");
    let saved = AssetMeta::read(&image, "", ImporterKind::Sprite).unwrap();
    assert_eq!(saved.guid, meta.guid);
    assert_eq!(saved.sprite.next_slice_id, meta.sprite.next_slice_id);
    assert_eq!(saved.sprite.slices[0].id, 1);
    assert_eq!(saved.sprite.slices[0].name, "Renamed");
    assert_eq!(saved.sprite.slices[0].rect_px, meta.sprite.slices[0].rect_px);

    command(&mut state, &mut app, "SpriteSliceDeleteBtn");
    command(&mut state, &mut app, "SpriteSliceDeleteBtn");
    assert!(state.sprite_import.as_ref().unwrap().diagnostics().any(|reason| reason.contains("Multiple requires")));
    let tree = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut app, &state, 1600.0, 960.0);
    let close = tree.iter().find(|(_, node)| node.name.starts_with("DockClose_") && crate::control_actions::parse_dock_tab_id(&node.name, "DockClose_")
        .and_then(|(path, index)| state.dock.get_tab(&path, index)).is_some_and(|tab| tab.id == "sprite_editor")).unwrap().1.name.clone();
    command(&mut state, &mut app, &close);
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    command(&mut state, &mut app, "SpriteDraftApply");
    assert!(state.dock.is_tab_present("sprite_editor"));
    command(&mut state, &mut app, "SpriteDraftStay");
    assert!(state.sprite_import.as_ref().unwrap().settings.slices.is_empty());
    command(&mut state, &mut app, &close);
    command(&mut state, &mut app, "SpriteDraftDiscard");
    assert!(!state.dock.is_tab_present("sprite_editor"));
    command(&mut state, &mut app, "SpriteEditorOpenBtn");
    assert_eq!(state.sprite_import.as_ref().unwrap().settings, saved.sprite);
    app.world.spawn((me_scene::SceneName("Uses Second".into()), me_render::SpriteRenderer {
        sprite_guid: Some(meta.guid), sprite_path: "assets/source.png".into(), sprite_slice_id: 2, ..Default::default()
    }));
    command(&mut state, &mut app, "SpriteSliceSelect_2");
    command(&mut state, &mut app, "SpriteSliceDeleteBtn");
    command(&mut state, &mut app, "SpriteEditorApplyBtn");
    crate::sprite_slice_editor::removal::wait(&mut state, &mut app);
    assert!(state.sprite_import.as_ref().unwrap().diagnostics().any(|reason| reason.contains("Uses Second (#2)")));
    assert_eq!(AssetMeta::read(&image, "", ImporterKind::Sprite).unwrap().sprite, saved.sprite);
    command(&mut state, &mut app, "SpriteEditorApplyBtn");
    crate::sprite_slice_editor::removal::wait(&mut state, &mut app);
    let mut assets = SpriteAssets::open(&project.0).unwrap();
    let reference = SpriteReference { guid: Some(meta.guid), path: "assets/source.png".into(), slice_id: 2 };
    assert!(assets.validate_source(&reference).unwrap_err().contains("missing slice ID 2"));
    assert_eq!(app.world.query::<&me_render::SpriteRenderer>().iter(&app.world).find(|sprite| sprite.sprite_guid == Some(meta.guid)).unwrap().sprite_slice_id, 2);
    println!("S3 draft: 7 invalid fields, empty Multiple and 4 external file faults preserved bytes and selection; corrected Apply kept GUID, #1 and high-water mark; close/Stay/Discard/reopen verified");
}

#[test]
fn sprite_recovery_bad_page_is_isolated_in_preview_and_runtime() -> VerifyResult {
    let project = Project::new();
    let (bad_source, bad_meta) = project.sprite("srgb", false, true);
    let (good_source, good_meta) = project.sprite("linear", false, false);
    let (atlas, meta) = project.atlas("test", vec![project.entry(&bad_source, &bad_meta, 0), project.entry(&good_source, &good_meta, 0)]);
    me_asset::bake_sprite_atlases(&project.0, false)?;
    let catalog = project.catalog();
    let manifest = catalog.manifest(meta.guid).unwrap();
    assert_eq!(manifest.pages.len(), 2);
    let bad = catalog.page_path(manifest, 0).unwrap();
    let good = catalog.page_path(manifest, 1).unwrap();
    let good_before = fs::read(&good)?;
    let index_path = SpriteAtlasCatalog::index_path(&project.0);
    let index_before = fs::read(&index_path)?;
    fs::write(&bad, b"broken page bytes")?;

    let mut editor = Verification::new(&project.0)?;
    select_asset(&mut editor, &atlas);
    let tree = editor.tree();
    let paint = editor.compositor.collect_ui_paint(&tree);
    editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    assert!(has_text(&editor.tree(), "Source fallback"));
    let mut runtime = SpriteAssets::open(&project.0)?;
    let reference = |name: &str, meta: &AssetMeta| SpriteReference { guid: Some(meta.guid), path: format!("assets/{name}.png"), slice_id: 0 };
    let (source, bad_sampling) = runtime.resolve_with_sampling(&mut editor.compositor.scene_renderer, &reference("srgb", &bad_meta))?;
    assert_eq!(source.key.guid, bad_meta.guid);
    assert!(matches!(bad_sampling, SpriteSampling::SourceFallback { atlas, reason, .. } if atlas.page == 0 && !reason.is_empty()));
    let (_, good_sampling) = runtime.resolve_with_sampling(&mut editor.compositor.scene_renderer, &reference("linear", &good_meta))?;
    assert!(matches!(good_sampling, SpriteSampling::Atlas(sample) if sample.page == 1));

    editor.click(crate::sprite_atlas_ui::PAGE_NEXT);
    let tree = editor.tree();
    let paint = editor.compositor.collect_ui_paint(&tree);
    editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    assert!(!has_text(&editor.tree(), "Source fallback"));
    assert_eq!(fs::read(&good)?, good_before);
    assert_eq!(fs::read(&index_path)?, index_before);

    assert!(crate::sprite_atlas_ui::save(&mut editor.state, true));
    assert!(editor.state.sprite_atlas.as_ref().unwrap().packing());
    assert!(!crate::sprite_atlas_ui::save(&mut editor.state, true));
    wait_for_pack(&mut editor);
    runtime.refresh()?;
    let (_, sampling) = runtime.resolve_with_sampling(&mut editor.compositor.scene_renderer, &reference("srgb", &bad_meta))?;
    assert!(matches!(sampling, SpriteSampling::Atlas(sample) if sample.page == 0));
    let repaired = project.catalog();
    let good_repacked = repaired.page_path(repaired.manifest(meta.guid).unwrap(), 1).unwrap();
    assert_eq!(fs::read(good_repacked)?, good_before);
    println!("A3 page fault: page_index 0 Source fallback, page_index 1 Atlas hit; original valid page/index bytes intact; one Repack restored both hits");
    Ok(())
}

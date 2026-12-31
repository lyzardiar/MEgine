use super::*;
use crate::control_actions::{handle_unity_command, inspect_asset};
use crate::inspector_2d_actions;
use crate::state::ActiveModal;
use me_app::App;
use me_asset::{NeighborCondition, RuleTileAsset, SpriteMode, TileAsset, TilingRule};
use std::fs;
use winit::event::MouseButton;

#[path = "locate_discard_review_tests.rs"]
mod locate_discard_review_tests;
#[path = "sample_preview_tests.rs"]
mod sample_preview_tests;

struct Fixture {
    _stage: me_project::StagingDir,
    state: EditorState,
    app: App,
}

impl Fixture {
    fn new() -> Self {
        let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/docs-artifacts/editor-wave2/last/atlas/runtime");
        fs::create_dir_all(&parent).unwrap();
        let stage = me_project::StagingDir::new(&parent.canonicalize().unwrap()).unwrap();
        let assets = stage.path().join("assets");
        fs::create_dir(&assets).unwrap();
        let state = EditorState::for_project(stage.path().to_owned(), assets);
        Self { _stage: stage, state, app: crate::build_editor_app(true) }
    }

    fn folder(&self, relative: &str) -> PathBuf {
        let path = self.state.project_root.join(relative);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn image(&self, relative: &str, count: u32) -> (PathBuf, AssetMeta) {
        let path = self.state.project_root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbaImage::from_fn(64, 48, |x, y| image::Rgba([x as u8, y as u8, 64, 255]))
            .save(&path).unwrap();
        let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
        if count != 0 {
            meta.sprite.mode = SpriteMode::Multiple;
            meta.sprite.pivot = [0.25, 0.75];
            meta.sprite.border = [1.0; 4];
            for i in 0..count {
                meta.sprite.next_slice_id += 2;
                let rect = [(i % 16) * 4, (i / 16) * 4, 4, 4];
                meta.sprite.add_slice(format!("Slice {i:02}"), rect).unwrap();
            }
        }
        meta.write(&path).unwrap();
        (path, meta)
    }

    fn create_atlas(&self, entries: Vec<SpriteAtlasEntry>) -> PathBuf {
        let relative = "assets/Review.spriteatlas.ron";
        let path = self.state.project_root.join(relative);
        SpriteAtlas { entries, ..Default::default() }.write(&path).unwrap();
        AssetMeta::for_path(relative, ImporterKind::SpriteAtlas).write(&path).unwrap();
        path
    }

    fn inspect(&mut self, path: &Path) {
        self.state.refresh_assets();
        self.state.focus_panel = FocusPanel::Project;
        inspect_asset(&mut self.state, path.to_owned());
    }

    fn cmd(&mut self, id: &str) {
        assert!(handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn press(&mut self, id: &str) {
        if self.state.rule_tile.create.is_some() {
            assert!(crate::rule_tile_actions::press(MouseButton::Left, id, &mut self.state, &mut self.app), "{id}");
        } else {
            self.cmd(id);
        }
    }

    fn entries(&self) -> Vec<MenuEntry> {
        assert_eq!(self.state.open_menu, OpenMenu::CanvasPicker);
        inspector_2d_actions::picker_entries(&self.state, &self.app)
    }

    fn choose(&mut self, label: &str) {
        let id = self.id(label);
        self.press(&id);
    }

    fn id(&self, label: &str) -> String {
        self.entries().into_iter().find_map(|entry| match entry {
            MenuEntry::Item { id, label: name, enabled: true, .. } if name == label => Some(id),
            _ => None,
        }).unwrap_or_else(|| panic!("missing enabled choice {label:?}"))
    }

    fn labels(&self, prefix: &str) -> Vec<String> {
        self.entries().into_iter().filter_map(|entry| match entry {
            MenuEntry::Item { id, label, enabled: true, .. } if id.starts_with(prefix) => Some(label),
            _ => None,
        }).collect()
    }

    fn atlas(&self) -> &AtlasDraft { self.state.sprite_atlas.as_ref().unwrap() }

    fn slice(&self) -> &crate::sprite_importer::SpriteImportDraft {
        self.state.sprite_import.as_ref().unwrap()
    }

    fn rule(&self) -> &RuleTileAsset { &crate::rule_tile_actions::draft(&self.state).unwrap().author }
}

#[path = "importer_review_tests.rs"]
mod importer_review_tests;

fn sprite_member(meta: &AssetMeta, path: &str, slice_id: u32) -> SpriteAtlasEntry {
    SpriteAtlasEntry::Sprite { guid: meta.guid, path: path.into(), slice_id }
}

fn folder_member(path: &str) -> SpriteAtlasEntry {
    SpriteAtlasEntry::Folder { path: path.into() }
}

#[test]
fn unity_wave2_atlas_size_option_history_and_publish() {
    let mut f = Fixture::new();
    let path = f.create_atlas(Vec::new());
    f.inspect(&path);
    let original = fs::read(&path).unwrap();
    f.cmd("SpriteAtlasSizePickBtn");
    assert_eq!(f.labels("SpriteAtlasSize_"), ["2048", "4096"]);
    f.choose("4096");
    assert_eq!(f.atlas().author.max_page_size, 4096);
    assert!(f.atlas().dirty());
    assert_eq!(fs::read(&path).unwrap(), original);
    f.cmd("SpriteAtlasUndoBtn");
    assert_eq!(f.atlas().author.max_page_size, 2048);
    assert!(!f.atlas().dirty());
    f.cmd("SpriteAtlasRedoBtn");
    f.cmd("SpriteAtlasApplyBtn");
    assert_eq!(SpriteAtlas::load(&path).unwrap().max_page_size, 4096);
    assert!(!f.atlas().dirty());
    assert!(f.atlas().packed.is_none());
}

#[test]
fn unity_wave2_atlas_region_menu_pages_select_packed_slice() {
    let mut f = Fixture::new();
    let (_, sprite) = f.image("assets/Source.png", 13);
    let path = f.create_atlas(sprite.sprite.slices.iter().map(|slice|
        sprite_member(&sprite, "assets/Source.png", slice.id)).collect());
    me_asset::bake_sprite_atlases(&f.state.project_root, false).unwrap();
    f.inspect(&path);
    let manifest = f.atlas().packed.as_ref().unwrap();
    assert_eq!(manifest.pages.len(), 1);
    assert_eq!(manifest.entries.len(), 13);
    let last = *manifest.entries.last().unwrap();
    let exact_label = region_name(&f.state, last.key);
    f.cmd("SpriteAtlasInspectEntryBtn");
    let first_page = f.labels("SpriteAtlasEntry_");
    assert_eq!(first_page.len(), 12);
    assert!(!first_page.contains(&exact_label));
    f.choose("Next");
    assert_eq!(f.labels("SpriteAtlasEntry_"), [exact_label.clone()]);
    assert!(f.labels("CanvasPickerNext").is_empty());
    assert_eq!(preview_atlas_page(&f.state), Some((path.clone(), 0)));
    f.choose("Previous");
    assert_eq!(f.labels("SpriteAtlasEntry_"), first_page);
    assert!(f.labels("CanvasPickerPrevious").is_empty());
    f.choose("Next");
    f.choose(&exact_label);
    assert_eq!(f.atlas().selected, Some(last.key));
    assert_eq!(preview_atlas_page(&f.state), Some((path.clone(), last.page_index)));
    let mut tree = UiTree::new();
    build(&mut tree, &f.state, &path, 420.0, 720.0);
    assert!(!tree.iter().any(|(_, node)| node.name == "AssetInspectorPreview"));
    assert!(tree.iter().any(|(_, node)| node.name == "SpriteAtlasPagePreview::region"));
    assert!(tree.iter().any(|(_, node)|
        matches!(&node.kind, WidgetKind::Label { text, .. } if text.starts_with(&exact_label))));
}

#[test]
fn unity_wave2_atlas_folder_pagination_add_and_remove_have_draft_effects() {
    let mut f = Fixture::new();
    for i in 0..14 {
        f.folder(&format!("assets/folder{i:02}"));
    }
    let (source, _) = f.image("assets/folder13/Source.png", 0);
    let path = f.create_atlas(Vec::new());
    f.inspect(&path);
    f.state.open_folder(f.state.assets_root.join("folder03"));
    f.cmd("SpriteAtlasAddBtn");
    assert_eq!(f.labels("SpriteAtlasAdd"), ["Sprite", "Folder"]);
    f.choose("Folder");
    assert_eq!(f.state.canvas_picker.as_deref(), Some("SpriteAtlasAddFolderBtn"));
    assert_eq!(f.state.canvas_picker_page, 0);
    assert!(f.atlas().author.entries.is_empty());
    let first = f.labels("SpriteAtlasFolder_");
    assert_eq!(first.len(), 14);
    assert_eq!(first[0], "Current Folder");
    f.choose("Next");
    assert_eq!(f.labels("SpriteAtlasFolder_"), ["Current Folder", "assets/folder13"]);
    f.choose("Previous");
    assert_eq!(f.labels("SpriteAtlasFolder_"), first);
    f.choose("Current Folder");
    assert_eq!(f.atlas().author.entries, [folder_member("assets/folder03")]);
    f.cmd("SpriteAtlasAddFolderBtn");
    f.choose("Current Folder");
    assert_eq!(f.atlas().author.entries, [folder_member("assets/folder03")]);
    f.cmd("SpriteAtlasAddFolderBtn");
    f.choose("Next");
    f.choose("assets/folder13");
    let added = [folder_member("assets/folder03"), folder_member("assets/folder13")];
    assert_eq!(f.atlas().author.entries, added);
    assert!(SpriteAtlas::load(&path).unwrap().entries.is_empty());
    f.cmd("SpriteAtlasApplyBtn");
    assert_eq!(SpriteAtlas::load(&path).unwrap().entries, added);
    f.cmd("SpriteAtlasFold_1");
    f.cmd("SpriteAtlasMemberMenu_1");
    f.choose("Remove");
    assert_eq!(f.atlas().author.entries, [folder_member("assets/folder03")]);
    assert!(source.is_file());
    f.cmd("SpriteAtlasUndoBtn");
    assert_eq!(f.atlas().author.entries, added);
    assert_eq!(SpriteAtlas::load(&path).unwrap().entries, added);
}

#[test]
fn unity_wave2_atlas_sprite_choices_pin_slice_and_keep_distinct_paths() {
    let mut f = Fixture::new();
    let (_, first) = f.image("assets/z/Same.png", 1);
    let (_, last) = f.image("assets/a/Same.png", 1);
    let slice_id = last.sprite.slices[0].id;
    for i in 0..12 {
        f.image(&format!("assets/filler/Sprite{i:02}.png"), 0);
    }
    let path = f.create_atlas(Vec::new());
    f.inspect(&path);
    f.cmd("SpriteAtlasAddBtn");
    f.choose("Sprite");
    assert_eq!(f.state.canvas_picker.as_deref(), Some("SpriteAtlasAddSpriteBtn"));
    assert_eq!(f.labels("SpriteAtlasSprite_").len(), 14);
    assert!(f.atlas().author.entries.is_empty());
    let caption = format!("Same.png / Slice 00 #{slice_id}");
    assert_eq!(&f.labels("SpriteAtlasSprite_")[..2], ["Same.png / Whole Sprite #0", &caption]);
    f.choose(&caption);
    f.cmd("SpriteAtlasAddSpriteBtn");
    f.choose("Next");
    assert_eq!(f.labels("SpriteAtlasSprite_"), ["Same.png / Whole Sprite #0", &caption]);
    f.choose(&caption);
    f.cmd("SpriteAtlasAddSpriteBtn");
    f.choose("Next");
    f.choose(&caption);
    assert_ne!(first.guid, last.guid);
    assert_eq!(f.atlas().author.entries, [
        sprite_member(&first, "assets/z/Same.png", slice_id),
        sprite_member(&last, "assets/a/Same.png", slice_id),
    ]);
    assert!(SpriteAtlas::load(&path).unwrap().entries.is_empty());
}

#[test]
fn unity_wave2_atlas_source_location_confirms_dirty_draft_and_reveals_slice() {
    let mut f = Fixture::new();
    let (image, sprite) = f.image("assets/source/Sheet.png", 1);
    f.folder("assets/other");
    let slice_id = sprite.sprite.slices[0].id;
    let path = f.create_atlas(vec![folder_member("assets/source")]);
    f.inspect(&path);
    f.cmd("SpriteAtlasAddFolderBtn");
    f.choose("assets/other");
    f.cmd("SpriteAtlasFold_0");
    let menu = format!("SpriteAtlasMemberChild_0-{slice_id}-{}", sprite.guid);
    f.cmd(&menu);
    assert!(f.labels("SpriteAtlasRemove_").is_empty());
    f.choose("Locate Source");
    assert_eq!(f.state.active_modal, ActiveModal::SpriteDraftLeave);
    f.cmd("SpriteDraftStay");
    assert_eq!(f.state.selected_asset.as_ref(), Some(&path));
    assert!(f.atlas().dirty());
    f.cmd(&menu);
    f.choose("Locate Source");
    f.cmd("SpriteDraftApply");
    assert_eq!(f.state.active_modal, ActiveModal::None);
    assert_eq!(f.state.selected_asset.as_ref(), Some(&image));
    assert_eq!(f.state.current_dir, image.parent().unwrap());
    assert_eq!(f.state.project_sprite_slice, slice_id);
    assert!(f.state.expanded_project_sprites.contains(&sprite.guid));
    assert_eq!(SpriteAtlas::load(&path).unwrap().entries.len(), 2);
}

#[test]
fn unity_wave2_atlas_member_info_is_disabled_for_empty_errors_and_overlap() {
    let mut f = Fixture::new();
    let path = f.create_atlas(vec![folder_member("assets/missing")]);
    f.inspect(&path);
    let before = fs::read(&path).unwrap();
    f.cmd("SpriteAtlasAddSpriteBtn");
    assert!(f.entries().iter().any(|entry| matches!(entry,
        MenuEntry::Item { id, label, enabled: false, .. } if id.is_empty() && label == "No imported Sprites")));
    f.cmd("SpriteAtlasMemberMenu_0");
    let entries = f.entries();
    assert!(entries.iter().any(|entry| matches!(entry,
        MenuEntry::Item { id, label, enabled: false, .. } if id.is_empty() && label == "assets/missing")));
    assert!(entries.iter().any(|entry| matches!(entry,
        MenuEntry::Item { id, label, enabled: false, .. } if id.is_empty() && label.contains("assets/missing") && label != "assets/missing")));
    assert!(f.labels("SpriteAtlasLocate_").is_empty());
    assert!(!f.atlas().dirty());
    assert_eq!(fs::read(&path).unwrap(), before);

    let (_, sprite) = f.image("assets/shared/Shared.png", 0);
    let overlap = f.create_atlas(vec![folder_member("assets/shared"), sprite_member(&sprite, "assets/shared/Shared.png", 0)]);
    f.state.sprite_atlas = None;
    f.inspect(&overlap);
    f.cmd("SpriteAtlasMemberMenu_1");
    let disabled: Vec<_> = f.entries().into_iter().filter_map(|entry| match entry {
        MenuEntry::Item { id, label, enabled: false, .. } if id.is_empty() => Some(label),
        _ => None,
    }).collect();
    for label in ["2 author entries share this key", "Folder · assets/shared", "Sprite · assets/shared/Shared.png"] {
        assert!(disabled.iter().any(|item| item == label), "{label}");
    }
    assert!(!f.atlas().dirty());
}

#[test]
fn unity_wave2_slice_lists_page_by_stable_id_and_preserve_selection() {
    let mut f = Fixture::new();
    let (path, meta) = f.image("assets/Sheet.png", 15);
    f.inspect(&path);
    f.cmd("SpriteEditorOpenBtn");
    f.cmd("SpriteSliceListPickBtn");
    let first = f.labels("SpriteSliceSelect_");
    let last = meta.sprite.slices.last().unwrap();
    let caption = format!("{} #{}", last.name, last.id);
    assert_eq!(first.len(), 14);
    assert!(!first.contains(&caption));
    f.choose("Next");
    assert_eq!(f.labels("SpriteSliceSelect_"), [caption.clone()]);
    assert!(f.labels("CanvasPickerNext").is_empty());
    f.state.sprite_ui.properties_scroll = 92.0;
    f.choose(&caption);
    assert_eq!(f.slice().selected_slice, last.id);
    assert_eq!(f.state.sprite_ui.properties_scroll, 0.0);
    f.choose("Previous");
    assert_eq!(f.labels("SpriteSliceSelect_"), first);
    assert!(f.labels("CanvasPickerPrevious").is_empty());
    assert_eq!(f.slice().selected_slice, last.id);

    f.state.canvas_pick_modifiers[0] = true;
    f.choose(&first[0]);
    let ids = &f.state.tile_asset_draft.sprite_selection.as_ref().unwrap().1;
    assert_eq!(ids, &[last.id, meta.sprite.slices[0].id]);
    f.choose(&first[0]);
    assert_eq!(f.slice().selected_slice, last.id);
    assert_eq!(&f.state.tile_asset_draft.sprite_selection.as_ref().unwrap().1, &[last.id]);
    f.cmd("SpriteSliceSelect_4294967295");
    assert_eq!(f.slice().selected_slice, last.id);
    assert_eq!(AssetMeta::read(&path, "", ImporterKind::Sprite).unwrap().sprite, meta.sprite);
}

#[test]
fn unity_wave2_slice_border_menu_toggles_preview_lines_only() {
    let mut f = Fixture::new();
    let (path, meta) = f.image("assets/Sheet.png", 1);
    f.inspect(&path);
    f.cmd("SpriteEditorOpenBtn");
    let guides = |f: &Fixture| {
        let mut tree = UiTree::new();
        crate::sprite_slice_editor::build(&mut tree, &f.app, &f.state, 500.0, 680.0);
        tree.iter().filter(|(_, node)| node.name.starts_with("SpriteSliceCanvas::Border")).count()
    };
    let before = guides(&f);
    assert!(before > 0);
    f.cmd("SpriteSliceMoreBtn");
    f.choose("Hide Border");
    assert!(!f.slice().show_border);
    assert_eq!(guides(&f), 0);
    f.cmd("SpriteSliceMoreBtn");
    f.choose("Show Border");
    assert_eq!(guides(&f), before);
    assert_eq!(f.slice().settings, meta.sprite);
    assert!(!f.slice().dirty());
}

#[test]
fn unity_wave2_slice_grid_and_rectangle_tools_produce_draft_geometry() {
    let mut f = Fixture::new();
    let (path, meta) = f.image("assets/Sheet.png", 1);
    f.inspect(&path);
    let before = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    f.cmd("SpriteEditorOpenBtn");
    f.cmd("SpriteSliceMoreBtn");
    f.choose("Grid Slice…");
    use crate::sprite_slice_editor::generation::Preview;
    assert!(matches!(&f.slice().slice_preview, Some(Preview::Grid(grid)) if grid.values == [16, 12, 0, 0, 0, 0]));
    assert!(!f.slice().create_rect);
    assert_eq!(f.slice().settings, meta.sprite);
    f.cmd("SpriteSliceCancelGridBtn");
    assert!(f.slice().slice_preview.is_none());
    assert_eq!(f.slice().settings, meta.sprite);

    f.cmd("SpriteSliceMoreBtn");
    f.choose("Grid Slice…");
    f.cmd("CanvasEdit_SliceCellW");
    f.state.numeric_draft = "0".into();
    inspector_2d_actions::commit_field(&mut f.state, &mut f.app);
    assert_eq!(f.slice().field_raw("SliceCellW"), Some("0"));
    f.cmd("SpriteSliceMoreBtn");
    f.choose("Create Rect");
    assert!(f.slice().slice_preview.is_none());
    assert!(f.slice().field_raw("SliceCellW").is_none());
    assert!(f.slice().create_rect);
    assert_eq!(f.slice().settings, meta.sprite);
    f.cmd("SpriteSliceOneToOneBtn");
    let view = UiRect { x: 0.0, y: 0.0, width: 64.0, height: 48.0 };
    let drag = crate::sprite_slice_editor::begin_drag(&mut f.state, view, [4.0, 20.0], 1.0).unwrap();
    crate::sprite_slice_editor::finish_drag(&mut f.state, drag, [14.0, 30.0]);
    let slice = f.slice().settings.slices.last().unwrap();
    assert_eq!(slice.rect_px, [4, 20, 10, 10]);
    assert_eq!(f.slice().selected_slice, slice.id);
    assert!(!f.slice().create_rect);

    f.cmd("SpriteSliceMoreBtn");
    f.choose("Create Rect");
    f.cmd("SpriteSliceMoreBtn");
    f.choose("Grid Slice…");
    assert!(!f.slice().create_rect);
    f.cmd("SpriteSliceUseGridBtn");
    let slices = &f.slice().settings.slices;
    assert_eq!(slices.len(), 16);
    assert_eq!(slices[0].rect_px, [0, 0, 16, 12]);
    assert_eq!(slices[15].rect_px, [48, 36, 16, 12]);
    assert!(f.slice().slice_preview.is_none());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), before);
}

#[test]
fn sprite_auto_slice_preview_keeps_stable_ids_and_only_records_effective_changes() {
    let mut f = Fixture::new();
    let (path, meta) = f.image("assets/Sheet.png", 1);
    let pixels = image::RgbaImage::from_fn(64, 48, |x, y| {
        let alpha = if x < 4 && y < 4 { 255 } else if (12..17).contains(&x) && (9..13).contains(&y) { 128 } else { 0 };
        image::Rgba([255, 255, 255, alpha])
    });
    pixels.save(&path).unwrap();
    let bytes = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    f.inspect(&path);
    f.cmd("SpriteEditorOpenBtn");
    f.cmd("SpriteSliceMoreBtn");
    f.choose("Auto Slice…");
    let mut tree = UiTree::new();
    crate::sprite_slice_editor::build(&mut tree, &f.app, &f.state, 960.0, 680.0);
    assert_eq!(tree.iter().filter(|(_, node)| node.name == "SpriteSliceCanvas::Alpha").count(), 2);
    for id in ["SpriteSliceDeleteBtn", "SpriteSliceCreateTileBtn", "SpriteSliceCreateRuleTileBtn", "SpriteSliceCreateAnimTileBtn", "SpriteEditorApplyBtn"] {
        f.cmd(id);
    }
    assert_eq!(f.state.active_modal, ActiveModal::None);
    assert!(f.state.rule_tile.create.is_none() && f.state.tile_asset_draft.creation.is_none());
    assert_eq!(f.slice().settings, meta.sprite);
    assert!(!f.slice().can_apply());
    f.cmd("CanvasEdit_SliceCellMinAlpha");
    f.state.numeric_draft = "256".into();
    inspector_2d_actions::commit_field(&mut f.state, &mut f.app);
    f.cmd("SpriteSliceUseAutoBtn");
    assert_eq!(f.slice().field_raw("SliceCellMinAlpha"), Some("256"));
    assert!(f.slice().slice_preview.is_some() && f.slice().undo.is_empty());
    f.cmd("CanvasEdit_SliceCellMinAlpha");
    f.state.numeric_draft = "200".into();
    inspector_2d_actions::commit_field(&mut f.state, &mut f.app);
    f.cmd("SpriteSliceUseAutoBtn");
    assert!(f.slice().slice_preview.is_none() && f.slice().undo.is_empty());
    assert_eq!(f.slice().settings, meta.sprite);

    f.cmd("SpriteSliceAutoBtn");
    f.cmd("SpriteSliceUseAutoBtn");
    assert_eq!(f.slice().undo.len(), 1);
    assert_eq!(f.slice().settings.slices[0], meta.sprite.slices[0]);
    assert_eq!(f.slice().settings.slices[1].rect_px, [12, 9, 5, 4]);
    let generated = f.slice().settings.clone();
    f.cmd("SpriteSliceAutoBtn");
    f.cmd("SpriteSliceUndoBtn");
    assert_eq!(f.slice().settings, generated);
    f.cmd("SpriteSliceCancelAutoBtn");
    f.cmd("SpriteSliceUndoBtn");
    assert_eq!(f.slice().settings.slices, meta.sprite.slices);
    assert_eq!(f.slice().settings.next_slice_id, generated.next_slice_id);
    f.cmd("SpriteSliceRedoBtn");
    assert_eq!(f.slice().settings, generated);

    f.cmd("SpriteSliceAutoBtn");
    image::RgbaImage::new(64, 48).save(&path).unwrap();
    crate::sprite_importer::poll_disk(&mut f.state);
    f.cmd("SpriteSliceUseAutoBtn");
    assert!(f.slice().slice_preview.is_some());
    assert!(f.slice().diagnostics().any(|message| message.contains("changed on disk")));
    assert_eq!(f.slice().settings, generated);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), bytes);
}

#[test]
fn unity_wave2_slice_undo_redo_restores_grid_and_valid_selection() {
    let mut f = Fixture::new();
    let (path, meta) = f.image("assets/Sheet.png", 1);
    f.inspect(&path);
    f.cmd("SpriteEditorOpenBtn");
    f.cmd("SpriteSliceMoreBtn");
    for label in ["Undo", "Redo"] {
        assert!(f.entries().iter().any(|entry|
            matches!(entry, MenuEntry::Item { label: current, enabled: false, .. } if current == label)));
    }
    f.choose("Grid Slice…");
    f.cmd("SpriteSliceUseGridBtn");
    let after = f.slice().settings.clone();
    assert_eq!(after.slices.len(), 16);
    let selected = after.slices.last().unwrap().id;
    f.cmd(&format!("SpriteSliceSelect_{selected}"));
    f.cmd("SpriteSliceMoreBtn");
    f.choose("Undo");
    assert_eq!(f.slice().settings.slices, meta.sprite.slices);
    assert_eq!(f.slice().settings.next_slice_id, after.next_slice_id);
    assert_eq!(f.slice().selected_slice, meta.sprite.slices[0].id);
    f.cmd("SpriteSliceMoreBtn");
    f.choose("Redo");
    assert_eq!(f.slice().settings, after);
    assert_eq!(f.slice().selected_slice, after.slices[0].id);
    f.cmd("SpriteSliceMoreBtn");
    assert!(f.entries().iter().any(|entry|
        matches!(entry, MenuEntry::Item { label, enabled: false, .. } if label == "Redo")));
    assert_eq!(AssetMeta::read(&path, "", ImporterKind::Sprite).unwrap().sprite, meta.sprite);
}

#[test]
fn unity_wave2_slice_pivot_modes_preserve_other_slice_and_source() {
    let mut f = Fixture::new();
    let (path, meta) = f.image("assets/Sheet.png", 2);
    f.inspect(&path);
    f.cmd("SpriteEditorOpenBtn");
    f.cmd(&format!("SpriteSliceSelect_{}", meta.sprite.slices[1].id));
    for (label, expected) in [
        ("Custom", Some([0.25, 0.75])),
        ("Top Right", Some([1.0, 1.0])),
        ("Custom", Some([1.0, 1.0])),
        ("Inherit", None),
    ] {
        f.cmd("SpriteSlicePivotPickBtn");
        f.choose(label);
        assert_eq!(f.slice().settings.slices[1].pivot, expected);
        assert_eq!(f.slice().settings.pivot, [0.25, 0.75]);
        assert_eq!(f.slice().settings.slices[0], meta.sprite.slices[0]);
    }
    assert_eq!(f.slice().settings, meta.sprite);
    assert_eq!(AssetMeta::read(&path, "", ImporterKind::Sprite).unwrap().sprite, meta.sprite);
}

#[test]
fn unity_wave2_rule_create_picker_pages_keep_root_and_select_folder_and_slice() {
    let mut f = Fixture::new();
    for i in 0..25 {
        f.folder(&format!("assets/folder{i:02}"));
    }
    let sprite_path = "assets/Sheet.png";
    let (image, sprite) = f.image(sprite_path, 13);
    f.inspect(&image);
    f.cmd("AssetCreate_RuleTile");
    f.press("RuleTileCreateFolderPick");
    let first = f.labels("CanvasPick_RuleTileCreateFolderPick_");
    assert_eq!(first.len(), 13);
    assert_eq!(&first[0], "assets");
    assert_eq!(&first[1], "assets/folder00");
    assert_eq!(&first[12], "assets/folder11");
    f.choose("Next");
    let second = f.labels("CanvasPick_RuleTileCreateFolderPick_");
    assert_eq!(second.len(), 13);
    assert_eq!(&second[0], "assets");
    assert_eq!(&second[1], "assets/folder12");
    assert_eq!(&second[12], "assets/folder23");
    f.choose("Next");
    assert_eq!(f.labels("CanvasPick_RuleTileCreateFolderPick_"), ["assets", "assets/folder24"]);
    assert!(f.labels("CanvasPickerNext").is_empty());
    f.choose("Previous");
    assert_eq!(f.labels("CanvasPick_RuleTileCreateFolderPick_"), second);
    f.choose("Previous");
    assert_eq!(f.labels("CanvasPick_RuleTileCreateFolderPick_"), first);
    assert!(f.labels("CanvasPickerPrevious").is_empty());
    f.choose("Next");
    f.choose("assets/folder12");
    assert_eq!(f.state.rule_tile.create.as_ref().unwrap().folder, f.state.assets_root.join("folder12"));
    f.press("RuleTileCreateFolderPick");
    f.choose("Next");
    f.choose("assets");
    assert_eq!(f.state.rule_tile.create.as_ref().unwrap().folder, f.state.assets_root);
    assert_eq!(f.state.focused_input, FocusedInput::RuleTileCreateName);

    f.press("RuleTileCreateSpritePick");
    let last = sprite.sprite.slices.last().unwrap();
    let label = format!("Sheet.png / {} #{}", last.name, last.id);
    assert_eq!(f.labels("CanvasPick_RuleTileCreateSpritePick_").len(), 12);
    f.choose("Next");
    assert_eq!(f.labels("CanvasPick_RuleTileCreateSpritePick_").len(), 2);
    f.choose(&label);
    let expected = SpriteKey { guid: sprite.guid, slice_id: last.id };
    assert_eq!(f.state.rule_tile.create.as_ref().unwrap().sprite.as_ref(), Some(&(expected, sprite_path.into())));
    f.press("RuleTileCreateCancel");
    assert!(f.state.rule_tile.create.is_none());
    assert!(fs::read_dir(&f.state.assets_root).unwrap().all(|r|
        !RuleTileAsset::is_asset_path(&r.unwrap().path())));
}

#[test]
fn unity_wave2_rule_inherit_and_specific_choices_use_second_page_without_publishing() {
    let mut f = Fixture::new();
    let default_path = "assets/source00.png";
    let (_, default) = f.image(default_path, 1);
    let mut override_meta = None;
    for i in 1..13 {
        let (_, sprite) = f.image(&format!("assets/source{i:02}.png"), 0);
        override_meta = Some(sprite);
    }
    let key = SpriteKey { guid: default.guid, slice_id: default.sprite.slices[0].id };
    let mut rule = RuleTileAsset::new(key, default_path);
    let mut left = TilingRule::new(rule.allocate_rule_id().unwrap());
    left.sprite_guid = Some(override_meta.unwrap().guid);
    left.sprite_path = "assets/source12.png".into();
    rule.rules.push(left);
    let source = rule.create(&f.state.project_root, "assets/author.ruletile.ron").unwrap();
    let target_path = "assets/target12.tile.ron";
    for i in 0..13 {
        TileAsset::new(key, default_path)
            .create(&f.state.project_root, &format!("assets/target{i:02}.tile.ron")).unwrap();
    }
    f.inspect(&source.path);
    let before = fs::read(&source.path).unwrap();
    f.cmd("RuleSpriteSourcePick_0");
    f.choose("Next");
    assert_eq!(f.labels("CanvasPick_RuleSpriteSourcePick_0_").len(), 2);
    f.choose("Inherit Default Sprite");
    let output = &f.rule().rules[0];
    assert_eq!(output.sprite_guid, None);
    assert!(output.sprite_path.is_empty());
    assert_eq!(output.sprite_slice_id, key.slice_id);
    assert_eq!(f.rule().sprite_reference(Some(0)).unwrap().sprite, key);

    assert!(crate::rule_tile_actions::right_click("RuleCell_0_0", &mut f.state));
    f.choose("Specific Tile…");
    f.choose("Next");
    assert_eq!(f.labels("CanvasPick_RuleSpecificPicker_").len(), 2);
    let target = f.state.project_root.join(target_path);
    let original = AssetMeta::read(&target, "", ImporterKind::Tile).unwrap();
    let mut invalid = original.clone();
    invalid.importer = ImporterKind::Sprite;
    invalid.write(&target).unwrap();
    f.choose(target_path);
    assert_eq!(f.rule().rules[0].neighbors[0], NeighborCondition::DontCare);
    original.write(&target).unwrap();
    f.choose(target_path);
    assert_eq!(f.rule().rules[0].neighbors[0], NeighborCondition::Specific {
        guid: original.guid, path: target_path.into(),
    });
    assert_eq!(fs::read(&source.path).unwrap(), before);
    assert!(crate::rule_tile_actions::draft(&f.state).unwrap().dirty());
}

#[test]
fn unity_wave2_rule_creation_choices_reject_stale_project_rows_after_refresh() {
    let mut f = Fixture::new();
    let desired = f.folder("assets/folderB");
    let (sheet, sprite) = f.image("assets/b.png", 1);
    let (initial, initial_meta) = f.image("assets/z.png", 0);
    f.inspect(&initial);
    f.cmd("AssetCreate_RuleTile");
    f.press("RuleTileCreateFolderPick");
    let stale_folder = f.id("assets/folderB");
    let row = f.state.asset_index.iter().position(|entry| entry.path == desired).unwrap();
    let replacement = f.folder("assets/folderA");
    f.state.refresh_assets();
    assert_eq!(f.state.asset_index[row].path, replacement);
    f.press(&stale_folder);
    assert_eq!(f.state.rule_tile.create.as_ref().unwrap().folder, f.state.assets_root);
    f.press("RuleTileCreateFolderPick");
    f.choose("assets/folderB");
    assert_eq!(f.state.rule_tile.create.as_ref().unwrap().folder, desired);

    f.press("RuleTileCreateSpritePick");
    let slice = &sprite.sprite.slices[0];
    let desired_caption = format!("b.png / {} #{}", slice.name, slice.id);
    let stale_sprite = f.id(&desired_caption);
    let row = f.state.asset_index.iter().position(|entry| entry.path == sheet).unwrap();
    let (replacement, _) = f.image("assets/a.png", 1);
    f.state.refresh_assets();
    assert_eq!(f.state.asset_index[row].path, replacement);
    f.press(&stale_sprite);
    let expected = Some((SpriteKey { guid: initial_meta.guid, slice_id: 0 }, "assets/z.png".into()));
    assert_eq!(f.state.rule_tile.create.as_ref().unwrap().sprite, expected);
    f.press("RuleTileCreateSpritePick");
    f.choose(&desired_caption);
    let expected = Some((SpriteKey { guid: sprite.guid, slice_id: slice.id }, "assets/b.png".into()));
    assert_eq!(f.state.rule_tile.create.as_ref().unwrap().sprite, expected);
}

#[test]
fn unity_wave2_rule_specific_picker_rejects_stale_project_rows_after_refresh() {
    let mut f = Fixture::new();
    let (_, sprite) = f.image("assets/sprite.png", 0);
    let key = SpriteKey { guid: sprite.guid, slice_id: 0 };
    let mut asset = RuleTileAsset::new(key, "assets/sprite.png");
    let rule_id = asset.allocate_rule_id().unwrap();
    asset.rules.push(TilingRule::new(rule_id));
    let author = asset.create(&f.state.project_root, "assets/author.ruletile.ron").unwrap();
    let tile = TileAsset::new(key, "assets/sprite.png");
    let target = tile.create(&f.state.project_root, "assets/b.tile.ron").unwrap();
    f.inspect(&author.path);
    assert!(crate::rule_tile_actions::right_click("RuleCell_0_0", &mut f.state));
    f.choose("Specific Tile…");
    let stale = f.id(&target.relative);
    let row = f.state.asset_index.iter().position(|entry| entry.path == target.path).unwrap();
    // Sort after author.ruletile.ron and immediately before b.tile.ron.
    let replacement = tile.create(&f.state.project_root, "assets/az.tile.ron").unwrap();
    f.state.refresh_assets();
    assert_eq!(f.state.asset_index[row].path, replacement.path);
    f.cmd(&stale);
    assert_eq!(f.rule().rules[0].neighbors[0], NeighborCondition::DontCare);
    f.choose(&target.relative);
    assert_eq!(f.rule().rules[0].neighbors[0], NeighborCondition::Specific {
        guid: target.meta.guid, path: target.relative,
    });
}

#[test]
fn unity_wave2_atlas_members_reject_stale_project_rows_after_refresh() {
    let mut f = Fixture::new();
    let desired = f.folder("assets/folderB");
    let (sheet, sprite) = f.image("assets/b.png", 1);
    let path = f.create_atlas(Vec::new());
    let slice = &sprite.sprite.slices[0];
    f.inspect(&path);
    f.cmd("SpriteAtlasAddFolderBtn");
    let stale = f.id("assets/folderB");
    let row = f.state.asset_index.iter().position(|entry| entry.path == desired).unwrap();
    let replacement = f.folder("assets/folderA");
    f.state.refresh_assets();
    assert_eq!(f.state.asset_index[row].path, replacement);
    f.cmd(&stale);
    assert!(f.atlas().author.entries.is_empty());
    f.choose("assets/folderB");
    let folder = folder_member("assets/folderB");
    assert_eq!(f.atlas().author.entries, [folder.clone()]);

    f.cmd("SpriteAtlasAddSpriteBtn");
    let caption = format!("b.png / {} #{}", slice.name, slice.id);
    let stale = f.id(&caption);
    let row = f.state.asset_index.iter().position(|entry| entry.path == sheet).unwrap();
    let (replacement, _) = f.image("assets/a.png", 1);
    f.state.refresh_assets();
    assert_eq!(f.state.asset_index[row].path, replacement);
    f.cmd(&stale);
    assert_eq!(f.atlas().author.entries, [folder.clone()]);
    f.choose(&caption);
    assert_eq!(f.atlas().author.entries, [folder, sprite_member(&sprite, "assets/b.png", slice.id)]);
}

#[test]
fn unity_wave2_atlas_region_option_rejects_reordered_packed_entries() {
    let mut f = Fixture::new();
    let (_, sprite) = f.image("assets/Sheet.png", 2);
    let path = f.create_atlas(sprite.sprite.slices.iter().map(|slice|
        sprite_member(&sprite, "assets/Sheet.png", slice.id)).collect());
    me_asset::bake_sprite_atlases(&f.state.project_root, false).unwrap();
    f.inspect(&path);
    f.cmd("SpriteAtlasInspectEntryBtn");
    let mut manifest = f.atlas().packed.as_ref().unwrap().clone();
    assert_eq!(manifest.entries.len(), 2);
    let target = manifest.entries[0].key;
    let caption = region_name(&f.state, target);
    let stale = f.id(&caption);
    manifest.entries.swap(0, 1);
    f.state.sprite_atlas.as_mut().unwrap().set_manifest(Some(manifest));
    f.cmd(&stale);
    assert_eq!(f.atlas().selected, None);
    f.choose(&caption);
    assert_eq!(f.atlas().selected, Some(target));
}

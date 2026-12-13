use super::*;
use crate::{control_actions, controls::EditorInputController, project_panel::hit::Context};
use me_asset::{AssetMeta, ImporterKind};
use std::fs;
use winit::event::{ElementState, MouseButton};

struct Fixture {
    _stage: me_project::StagingDir,
    font: PathBuf,
    other: PathBuf,
    state: EditorState,
    app: App,
}

fn collection() -> Vec<u8> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/canvas-font-assets/assets/Fonts/MeTestCollection.ttc");
    let mut bytes = fs::read(source).unwrap();
    // The fixture has separately packed tables for its narrow and wide faces.
    let second = u32::from_be_bytes(bytes[16..20].try_into().unwrap()) as usize;
    let count = u16::from_be_bytes(bytes[second + 4..second + 6].try_into().unwrap()) as usize;
    let os2 = bytes[second + 12..second + 12 + 16 * count].chunks_exact(16)
        .find(|row| &row[..4] == b"OS/2").unwrap();
    let start = u32::from_be_bytes(os2[8..12].try_into().unwrap()) as usize;
    bytes[start + 8..start + 10].copy_from_slice(&2u16.to_be_bytes());
    bytes
}

impl Fixture {
    fn new() -> Self {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts).unwrap();
        let assets = stage.path().join("assets");
        fs::create_dir(&assets).unwrap();
        let font = assets.join("Faces.ttc");
        let other = assets.join("Other.txt");
        fs::write(&font, collection()).unwrap();
        fs::write(&other, "unchanged").unwrap();
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(stage.path().to_owned(), assets);
        Context::asset(font.clone(), false, [0.0; 2]).select(&mut state, &mut app);
        sync(&mut state, &app);
        Self { _stage: stage, font, other, state, app }
    }

    fn tree(&self) -> UiTree {
        let mut tree = UiTree::new();
        let root = build(&mut tree, &self.app, &self.state, &self.font, 320.0, 900.0);
        tree.set_root(root);
        tree.compute_layout(320.0, 900.0);
        if attach(&mut tree, root, &self.state, 320.0, 900.0) {
            tree.compute_layout(320.0, 900.0);
        }
        tree
    }

    fn press(&mut self, name: &str) {
        let tree = self.tree();
        let rect = find_rect(&tree, name).unwrap_or_else(|| panic!("missing control {name}"));
        let mut input = EditorInputController::default();
        input.cursor_px = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
        assert_eq!(crate::controls_ctx::hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), name);
        for event in [ElementState::Pressed, ElementState::Released] {
            input.handle_mouse_button(MouseButton::Left, event, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn select_other(&mut self) {
        Context::asset(self.other.clone(), false, [11.0, 22.0]).open(&mut self.state, &mut self.app);
        assert!(self.state.font_import.pending.is_some());
        assert_eq!(self.state.selected_asset.as_ref(), Some(&self.font));
    }

    fn reselect(&mut self) {
        self.state.close_menus();
        sync(&mut self.state, &self.app);
        Context::asset(self.font.clone(), false, [0.0; 2]).select(&mut self.state, &mut self.app);
        sync(&mut self.state, &self.app);
    }

    fn metadata(&self) -> AssetMeta {
        AssetMeta::read(&self.font, "assets/Faces.ttc", ImporterKind::Font).unwrap()
    }

    fn bytes(&self) -> Vec<u8> { fs::read(AssetMeta::sidecar_path(&self.font)).unwrap() }

    fn assert_preview(&self, face: u32) {
        let tree = self.tree();
        let request = sample_request(&self.state, &tree).expect("visible draft specimen");
        assert_eq!((request.path, request.face), (self.font.as_path(), face));
        let family = if face == 1 { "MeTestCollectionWide" } else { "MeTestCollectionNarrow" };
        assert!(tree.iter().any(|(_, n)| n.name == "FontSum_Family" &&
            matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains(family))));
        assert_eq!(find_rect(&tree, "FontFsTypeWarnCard").is_some(), face == 1);
    }

    fn command(&mut self, name: &str) {
        assert!(control_actions::handle_unity_command(name, &mut self.state, &mut self.app, None));
    }
}

#[test]
fn collection_pointer_preview_revert_apply_and_reselect() {
    let mut f = Fixture::new();
    let initial = f.bytes();
    let guid = f.metadata().guid;
    f.assert_preview(0);
    f.state.font_import.rendered_metrics = Some(Specimen { covered: 111, ..Specimen::default() });
    f.press(FACE_PICK);
    f.press("FontImportFace_1");
    f.assert_preview(1);
    assert!(find_rect(&f.tree(), "FontSpecimenMetrics").is_none());
    assert!(f.state.font_import.dirty());
    assert_eq!(initial, f.bytes());
    f.press("FontImportRevertBtn");
    f.assert_preview(0);
    assert!(!f.state.font_import.dirty());
    assert_eq!(initial, f.bytes());
    f.press("FontFaceNextBtn");
    f.press("FontImportApplyBtn");
    assert_eq!((f.metadata().font.face_index, f.metadata().guid), (1, guid));
    Context::asset(f.other.clone(), false, [0.0; 2]).select(&mut f.state, &mut f.app);
    f.reselect();
    f.assert_preview(1);
    assert!(!f.state.font_import.dirty() && !f.state.scene_dirty);
}

#[test]
fn collection_leave_stay_discard_apply_resume_only_the_requested_target() {
    let mut f = Fixture::new();
    let original = f.bytes();
    let guid = f.metadata().guid;
    f.press("FontFaceNextBtn");
    f.state.insp_scroll = 500.0;
    control_actions::route_dynamic_click("HierarchyBody", false, &mut f.state, &mut f.app, None);
    assert_eq!(f.state.insp_scroll, 0.0);
    f.press("FontDraftPromptStayBtn");
    f.assert_preview(1);
    // A repeated prompt action (e.g. keyboard activation after Stay) has no destination.
    f.command("FontDraftPromptApplyBtn");
    f.command("FontDraftPromptDiscardBtn");
    assert!(f.state.font_import.dirty());
    assert_eq!(f.bytes(), original);
    control_actions::route_dynamic_click("AssetDir_Root", false, &mut f.state, &mut f.app, None);
    f.press("FontDraftPromptDiscardBtn");
    assert!(f.state.selected_asset.is_none());
    assert_eq!(f.bytes(), original);
    f.reselect();
    f.assert_preview(0);
    f.press("FontFaceNextBtn");
    f.select_other();
    f.press("FontDraftPromptApplyBtn");
    assert_eq!(f.state.selected_asset.as_ref(), Some(&f.other));
    assert_eq!(f.state.open_menu, OpenMenu::ProjectContext);
    assert_eq!(f.state.context_pos, [11.0, 22.0]);
    assert_eq!((f.metadata().font.face_index, f.metadata().guid), (1, guid));
    f.reselect();
    f.assert_preview(1);
    assert!(!f.state.font_import.dirty() && !f.state.scene_dirty);
}

#[test]
fn failed_apply_and_missing_destination_preserve_font_draft_and_disk() {
    let mut f = Fixture::new();
    let original = f.bytes();
    f.press("FontFaceNextBtn");
    f.select_other();
    fs::write(&f.font, b"ttcf").unwrap();
    f.press("FontDraftPromptApplyBtn");
    assert!(find_rect(&f.tree(), "FontDraftLeaveError").is_some());
    assert!(f.state.font_import.dirty());
    assert_eq!(f.state.selected_asset.as_ref(), Some(&f.font));
    assert_eq!(f.bytes(), original);
    fs::write(&f.font, collection()).unwrap();
    f.press("FontDraftPromptStayBtn");
    f.press("FontReimportBtn");
    f.assert_preview(1);
    assert!(f.state.font_import.dirty());
    for choice in ["FontDraftPromptDiscardBtn", "FontDraftPromptApplyBtn"] {
        f.select_other();
        fs::remove_file(&f.other).unwrap();
        f.press(choice);
        assert!(f.state.font_import.pending.is_none() && f.state.font_import.dirty());
        assert_eq!(f.state.selected_asset.as_ref(), Some(&f.font));
        assert_eq!(f.bytes(), original);
        fs::write(&f.other, "restored").unwrap();
    }
    f.select_other();
    f.press("FontDraftPromptApplyBtn");
    assert_eq!(f.state.selected_asset.as_ref(), Some(&f.other));
    assert_eq!(f.metadata().font.face_index, 1);
    assert!(!f.state.scene_dirty);
}

#[test]
fn left_slice_selection_preserves_dirty_font_when_the_sheet_is_replaced() {
    let mut f = Fixture::new();
    let sheet = f.other.with_extension("png");
    image::RgbaImage::new(16, 16).save(&sheet).unwrap();
    let mut meta = AssetMeta::for_path("Other.png", ImporterKind::Sprite);
    meta.sprite.mode = me_asset::SpriteMode::Multiple;
    let slice = meta.sprite.add_slice("Tile".into(), [0, 0, 8, 8]).unwrap();
    meta.write(&sheet).unwrap();
    f.state.refresh_assets();
    f.press("FontFaceNextBtn");
    crate::sprite_draft_leave::select_slice(&mut f.state, sheet.clone(), slice);
    let mut replacement = AssetMeta::for_path("Replacement.png", ImporterKind::Sprite);
    replacement.sprite = meta.sprite.clone();
    replacement.write(&sheet).unwrap();
    f.state.refresh_assets();
    f.press("FontDraftPromptDiscardBtn");
    assert_eq!(f.state.selected_asset.as_ref(), Some(&f.font));
    assert!(f.state.font_import.dirty());
    crate::sprite_draft_leave::select_slice(&mut f.state, sheet.clone(), slice);
    f.press("FontDraftPromptDiscardBtn");
    assert_eq!(f.state.selected_asset.as_ref(), Some(&sheet));
    assert_eq!(f.state.project_sprite_slice, slice);
    assert_eq!(f.state.open_menu, OpenMenu::None);
    assert_eq!(f.metadata().font.face_index, 0);
}

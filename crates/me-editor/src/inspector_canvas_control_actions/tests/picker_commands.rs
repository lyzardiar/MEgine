use super::*;
use crate::menu_engine::MenuEntry;
use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};
use me_ecs::LocalTransform;
use me_render::{Camera3D, CameraProjection};
use me_scene::{
    CanvasRenderMode, SelectableTransition, SiblingIndex, TransactionLog, UiButton, UiRawImage,
    UiTextAlignH, UiTextOverflow,
};
use std::path::{Path, PathBuf};

fn depth(editor: &Editor) -> usize {
    editor.app.world.resource::<TransactionLog>().undo_len()
}

fn entry_rows(editor: &Editor) -> Vec<(String, String, bool, bool)> {
    crate::inspector_2d_actions::picker_entries(&editor.state, &editor.app)
        .into_iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item {
                id,
                label,
                enabled,
                checked,
                ..
            } => Some((id, label, enabled, checked)),
            _ => None,
        })
        .collect()
}

fn imported_png(
    root: &Path,
    relative: &str,
    importer: ImporterKind,
    slices: Vec<SpriteSlice>,
) -> (PathBuf, me_base::AssetGuid) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(16, 16, image::Rgba([225, 130, 75, 255]))
        .save(&path)
        .unwrap();
    let mut meta = AssetMeta::for_path(relative, importer);
    if !slices.is_empty() {
        meta.sprite.mode = SpriteMode::Multiple;
        meta.sprite.slices = slices;
    }
    meta.write(&path).unwrap();
    (path, meta.guid)
}

fn project(editor: &mut Editor) -> me_project::StagingDir {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/last/canvas");
    std::fs::create_dir_all(&scratch).unwrap();
    let project = me_project::StagingDir::new(&scratch).unwrap();
    editor.state.project_root = project.path().canonicalize().unwrap();
    editor.state.assets_root = editor.state.project_root.join("assets");
    std::fs::create_dir(&editor.state.assets_root).unwrap();
    editor.state.current_dir = editor.state.assets_root.clone();
    editor.state.refresh_assets();
    project
}

#[test]
fn wave2_canvas_camera_menu_paginates_binds_exact_camera_and_clears_in_both_modes() {
    let mut editor = Editor::new();
    let presenting = editor.entity("Main Camera 2D");
    let camera = *editor.app.world.get::<Camera3D>(presenting).unwrap();
    editor.click("CamProjPickBtn");
    editor.click("CanvasPick_CamProjPickBtn_0");
    assert_eq!(
        editor.app.world.get::<Camera3D>(presenting),
        Some(&Camera3D {
            projection: CameraProjection::Perspective,
            ..camera
        })
    );
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<Camera3D>(presenting), Some(&camera));
    let others: Vec<_> = (0..16)
        .map(|i| {
            editor
                .app
                .world
                .spawn((
                    LocalTransform::IDENTITY,
                    SiblingIndex(200 + i),
                    SceneName(if i == 15 {
                        "Main Camera 2D".into()
                    } else {
                        format!("Camera {i:02}")
                    }),
                    Camera3D {
                        active: false,
                        projection: CameraProjection::Perspective,
                        ..Default::default()
                    },
                ))
                .id()
        })
        .collect();
    let inactive = others[15];
    editor.command("CreateUiCanvasBtn");
    let canvas = editor.state.selected.unwrap();
    editor.click("CanvasRenderModePickBtn");
    editor.click("CanvasPick_CanvasRenderModePickBtn_1");
    let binding = |editor: &Editor| {
        editor
            .app
            .world
            .get::<UiCanvas>(canvas)
            .unwrap()
            .camera_binding
    };
    let picker = "CanvasCameraPickBtn";
    let none = format!("CanvasPick_{picker}_none");
    let row = |entity: Entity| format!("CanvasPick_{picker}_{}", entity.to_bits());
    let before = depth(&editor);
    editor.click(picker);
    let first = entry_rows(&editor);
    assert_eq!(first.len(), 18);
    assert_eq!(first[0].1, "None (Camera Required)");
    assert!(first.iter().any(|(id, label, _, _)| id == &row(presenting)
        && label.starts_with("Main Camera 2D (#")
        && label.contains("Orthographic")
        && label.contains("Presenting")));
    assert!(
        first
            .iter()
            .all(|(id, _, _, _)| id != &row(inactive) && id != "CanvasPickerPrevious")
    );
    editor.click("CanvasPickerNext");
    let second = entry_rows(&editor);
    assert_eq!(second.len(), 3);
    assert!(second.iter().any(|(id, label, _, _)| id == &row(inactive)
        && label.starts_with("Main Camera 2D (#")
        && label.contains("Perspective")
        && label.contains("Inactive")));
    assert!(second.iter().all(|(id, _, _, _)| id != "CanvasPickerNext"));
    editor.click("CanvasPickerPrevious");
    assert_eq!(entry_rows(&editor), first);
    assert!(binding(&editor).target().is_none());
    assert_eq!(depth(&editor), before);

    editor.click("CanvasPickerNext");
    editor.click(&row(inactive));
    assert_eq!(
        binding(&editor),
        me_scene::RuntimeCanvasEntityBinding::Entity {
            entity: inactive,
            stable_id: inactive.to_bits()
        }
    );
    assert!(!editor.app.world.get::<Camera3D>(inactive).unwrap().active);
    assert_eq!(
        crate::canvas_binding_ui::presented(&editor.app.world),
        Some(presenting)
    );
    assert_eq!(depth(&editor), before + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert!(binding(&editor).target().is_none());
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(binding(&editor).target(), Some(inactive));
    editor.click(picker);
    editor.click(&none);
    assert!(binding(&editor).target().is_none());
    assert!(editor.app.world.get::<Camera3D>(inactive).is_some());
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(binding(&editor).target(), Some(inactive));

    editor.click("CanvasRenderModePickBtn");
    editor.click("CanvasPick_CanvasRenderModePickBtn_2");
    assert_eq!(
        editor
            .app
            .world
            .get::<UiCanvas>(canvas)
            .unwrap()
            .render_mode,
        CanvasRenderMode::WorldSpace
    );
    editor.click(picker);
    assert_eq!(entry_rows(&editor)[0].1, "None (Auto)");
    editor.click(&none);
    assert!(binding(&editor).target().is_none());
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(binding(&editor).target(), Some(inactive));
}

#[test]
fn wave2_canvas_text_overflow_menu_records_and_checks_each_choice() {
    let mut editor = Editor::new();
    editor.command("CreateUiTextBtn");
    let owner = editor.state.selected.unwrap();
    editor
        .app
        .world
        .get_mut::<RectTransform>(owner)
        .unwrap()
        .size_delta = [45.0, 32.0];
    {
        let mut text = editor.app.world.get_mut::<UiText>(owner).unwrap();
        text.text = "An overflowing line of text".into();
        text.wrap = false;
    }
    let author = editor.app.world.get::<UiText>(owner).unwrap().clone();
    let rect = *editor.app.world.get::<RectTransform>(owner).unwrap();
    let start = depth(&editor);
    let picker = crate::inspector_2d::text_overflow::PICK;
    for (index, label, expected) in [
        (1, "Clip", Some(UiTextOverflow::Clip)),
        (2, "Ellipsis", Some(UiTextOverflow::Ellipsis)),
        (0, "Legacy", None),
    ] {
        let row = format!("UiTextOverflowOption_{index}");
        editor.click(picker);
        editor.click(&row);
        assert_eq!(
            editor.app.world.get::<UiTextOverflow>(owner).copied(),
            expected
        );
        assert_eq!(editor.app.world.get::<UiText>(owner), Some(&author));
        assert_eq!(editor.app.world.get::<RectTransform>(owner), Some(&rect));
        let frame = frame(&mut editor.app);
        if let Some(mode) = expected {
            let visible = frame.text_overflow(owner).unwrap();
            assert!(visible.intrinsic_size()[0] > visible.text_rect().width);
            assert_eq!(
                visible.lines().iter().any(|line| line.marker.is_some()),
                mode == UiTextOverflow::Ellipsis
            );
        } else {
            assert!(frame.text_overflow(owner).is_none());
        }
        editor.click(picker);
        assert!(entry_rows(&editor).contains(&(row.clone(), label.into(), true, true)));
        let unchanged = depth(&editor);
        editor.click(&row);
        assert_eq!(depth(&editor), unchanged);
    }
    assert_eq!(depth(&editor), start + 3);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(
        editor.app.world.get::<UiTextOverflow>(owner),
        Some(&UiTextOverflow::Ellipsis)
    );
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert!(editor.app.world.get::<UiTextOverflow>(owner).is_none());

    editor.click("CanvasPick_UiAlignHPickBtn_1");
    let centered = UiText {
        h_align: UiTextAlignH::Center,
        ..author.clone()
    };
    assert_eq!(editor.app.world.get::<UiText>(owner), Some(&centered));
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiText>(owner), Some(&author));

    editor.command("Menu_CreateUiInputField");
    let input = editor.state.selected.unwrap();
    let body = Slot::InputText.resolve(&editor.app.world, input).unwrap();
    editor.select(body);
    let body_tree = editor.tree();
    assert!(find_rect(&body_tree, picker).is_none());
    assert!(find_rect(&body_tree, "UiTextInputOverflow").is_some());
}

#[test]
fn wave2_canvas_sprite_swap_picker_pages_and_restores_a_named_slice() {
    let mut editor = Editor::new();
    let _project = project(&mut editor);
    for i in 0..15 {
        imported_png(
            &editor.state.project_root,
            &format!("assets/icon-{i:02}.png"),
            ImporterKind::Sprite,
            vec![],
        );
    }
    let (sheet, guid) = imported_png(
        &editor.state.project_root,
        "assets/z-sheet.png",
        ImporterKind::Sprite,
        vec![SpriteSlice {
            id: 7,
            name: "Pressed icon".into(),
            rect_px: [2, 3, 6, 7],
            pivot: None,
            border: None,
        }],
    );
    editor.state.refresh_assets();
    let index = editor
        .state
        .asset_index
        .iter()
        .position(|entry| entry.path == sheet)
        .unwrap();
    editor.command("CreateUiButtonBtn");
    let owner = editor.state.selected.unwrap();
    let before = depth(&editor);
    let authored = |editor: &Editor| editor.app.world.get::<UiButton>(owner).unwrap().clone();

    editor.click("SwapButtonMode");
    editor.click("CanvasPick_SwapButtonMode_1");
    assert_eq!(
        authored(&editor).transition,
        SelectableTransition::SpriteSwap
    );
    assert_eq!(depth(&editor), before + 1);
    editor.click("SwapButtonState");
    editor.click("CanvasPick_SwapButtonState_3");
    editor.click("SwapButtonState");
    assert!(entry_rows(&editor).contains(&(
        "CanvasPick_SwapButtonState_3".into(),
        "Pressed".into(),
        true,
        true
    )));
    assert_eq!(depth(&editor), before + 1);
    editor.state.close_menus();

    let slot = "SwapButtonSlot3";
    let whole = format!("CanvasPick_{slot}_{index}");
    let slice = format!("{whole}-7");
    let none = format!("CanvasPick_{slot}_none");
    editor.click(slot);
    let page1 = entry_rows(&editor);
    assert_eq!(page1.len(), 18);
    assert_eq!(page1[0].0, none);
    assert!(
        page1
            .iter()
            .any(|(id, label, _, _)| id == &whole && label.contains("Whole Sprite #0"))
    );
    assert!(
        page1
            .iter()
            .all(|(id, _, _, _)| id != &slice && id != "CanvasPickerPrevious")
    );
    editor.click("CanvasPickerNext");
    let page2 = entry_rows(&editor);
    assert_eq!(page2.len(), 3);
    assert!(
        page2
            .iter()
            .any(|(id, label, _, _)| id == &slice && label.contains("Pressed icon #7"))
    );
    assert!(page2.iter().all(|(id, _, _, _)| id != "CanvasPickerNext"));
    editor.click("CanvasPickerPrevious");
    assert_eq!(entry_rows(&editor), page1);
    assert!(authored(&editor).sprites.pressed.is_none());
    assert_eq!(depth(&editor), before + 1);

    editor.click(&whole);
    let reference = authored(&editor).sprites.pressed.unwrap();
    assert_eq!(
        (reference.guid, reference.path.as_str(), reference.slice_id),
        (Some(guid), "assets/z-sheet.png", 0)
    );
    editor.click(slot);
    editor.click("CanvasPickerNext");
    editor.click(&slice);
    let named = authored(&editor).sprites.pressed.unwrap();
    assert_eq!(
        (named.guid, named.path.as_str(), named.slice_id),
        (Some(guid), "assets/z-sheet.png", 7)
    );
    editor.click(slot);
    editor.click(&none);
    assert!(authored(&editor).sprites.pressed.is_none());
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(authored(&editor).sprites.pressed, Some(named));
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(authored(&editor).sprites.pressed, Some(reference));

    editor.click("SwapButtonMode");
    let first_popup = editor.tree();
    let target = find_rect(&first_popup, "CanvasPick_SwapButtonMode_0").unwrap();
    let new_owner = editor
        .app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            SceneName("Other Button".into()),
            UiImage::default(),
            UiButton {
                transition: SelectableTransition::SpriteSwap,
                ..Default::default()
            },
        ))
        .id();
    editor.select(new_owner);
    let [x, y] = center(target);
    editor.ctrl.cursor_px = [x, y];
    editor.ctrl.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &first_popup,
        &mut editor.state,
        &mut editor.app,
        None,
    );
    editor.ctrl.handle_mouse_button(
        MouseButton::Left,
        ElementState::Released,
        &first_popup,
        &mut editor.state,
        &mut editor.app,
        None,
    );
    assert_eq!(
        editor
            .app
            .world
            .get::<UiButton>(new_owner)
            .unwrap()
            .transition,
        SelectableTransition::SpriteSwap
    );
    assert_eq!(depth(&editor), before + 2);
}

#[test]
fn wave2_canvas_inline_sprite_menu_disables_empty_state_and_pages_without_editing_text() {
    let mut editor = Editor::new();
    let _project = project(&mut editor);
    editor.command("CreateUiTextBtn");
    let owner = editor.state.selected.unwrap();
    {
        let mut text = editor.app.world.get_mut::<UiText>(owner).unwrap();
        text.text = "Health ".into();
        text.inline_sprites_enabled = true;
    }
    let original = editor.app.world.get::<UiText>(owner).unwrap().clone();
    let before = depth(&editor);
    editor.click("InlineSpriteInsert");
    assert_eq!(
        entry_rows(&editor),
        vec![(
            "InlineSpriteNoChoices".into(),
            "No imported Sprite slices".into(),
            false,
            false
        )]
    );
    editor.click("ActivePopoverMenu_Disabled_0");
    assert_eq!(editor.app.world.get::<UiText>(owner), Some(&original));
    assert_eq!(depth(&editor), before);
    editor.state.close_menus();

    for i in 0..9 {
        imported_png(
            &editor.state.project_root,
            &format!("assets/inline-{i:02}.png"),
            ImporterKind::Sprite,
            vec![],
        );
    }
    editor.state.refresh_assets();
    editor.click("InlineSpriteInsert");
    let first = entry_rows(&editor);
    assert_eq!(first.len(), 9);
    assert!(first[0].1.contains("inline-00.png"));
    assert!(first[7].1.contains("inline-07.png"));
    assert_eq!(first[8].0, "CanvasPickerNext");
    editor.click("CanvasPickerNext");
    let last = entry_rows(&editor);
    assert_eq!(last.len(), 2);
    assert!(last[0].1.contains("inline-08.png"));
    assert_eq!(last[1].0, "CanvasPickerPrevious");
    editor.click("CanvasPickerPrevious");
    assert_eq!(entry_rows(&editor), first);
    assert_eq!(editor.app.world.get::<UiText>(owner), Some(&original));
    assert_eq!(depth(&editor), before);

    editor.click("CanvasPickerNext");
    editor.click(&last[0].0);
    let text = editor.app.world.get::<UiText>(owner).unwrap();
    assert_eq!(text.text, "Health <sprite=sprite_1>");
    assert_eq!(
        text.inline_sprite_bindings[0].sprite.path,
        "assets/inline-08.png"
    );
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiText>(owner), Some(&original));
}

#[test]
fn wave2_canvas_raw_texture_picker_distinguishes_same_names_and_retains_uv_on_clear() {
    let mut editor = Editor::new();
    let project = project(&mut editor);
    let imported: Vec<_> = (0..17)
        .map(|i| {
            imported_png(
                &editor.state.project_root,
                &format!("assets/texture-{i:02}/icon.png"),
                ImporterKind::TextureColor,
                vec![],
            )
        })
        .collect();
    editor.state.refresh_assets();
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-ui");
    editor.click("CreateUiCanvasBtn");
    let canvas = editor.state.selected.unwrap();
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-ui");
    editor.click("CreateUiRawImageBtn");
    let owner = editor.state.selected.unwrap();
    assert_eq!(
        editor.app.world.get::<ParentEntity>(owner).unwrap().0,
        canvas
    );
    assert_eq!(
        editor.app.world.get::<UiRawImage>(owner),
        Some(&UiRawImage::default())
    );
    assert!(editor.app.world.get::<UiImage>(owner).is_none());

    let scene = me_scene::capture_scene_document(&mut editor.app.world, "Raw Image fixture");
    let scene_path = project.path().join("raw-image.mscene.ron");
    me_scene::save_scene_ron(&scene_path, &scene).unwrap();
    editor
        .state
        .open_scene_document(&scene_path, &mut editor.app)
        .unwrap();
    let owner = editor.entity("Raw Image");
    assert_eq!(
        editor.app.world.get::<UiRawImage>(owner),
        Some(&UiRawImage::default())
    );
    editor.select(owner);
    let before = depth(&editor);
    let uv = [0.125, 0.25, 0.5, 0.75];
    editor
        .app
        .world
        .get_mut::<UiRawImage>(owner)
        .unwrap()
        .uv_rect = uv;
    let raw = |editor: &Editor| editor.app.world.get::<UiRawImage>(owner).unwrap().clone();
    let picker = "RawImageTexturePick";
    let empty = "RawImageTexturePickNone";
    editor.click(picker);
    let _ = editor.tree();
    let first = entry_rows(&editor);
    assert_eq!(first.len(), 18);
    assert_eq!(first[0].0, empty);
    assert!(first[1..17].iter().all(|row| row.1 == "icon.png"));
    assert_eq!(first[17].0, "CanvasPickerNext");
    editor.click("CanvasPickerNext");
    let _ = editor.tree();
    let last = entry_rows(&editor);
    assert_eq!(last.len(), 3);
    assert_eq!(last[0].0, empty);
    assert_eq!(last[1].1, "icon.png");
    assert_eq!(last[2].0, "CanvasPickerPrevious");
    editor.click("CanvasPickerPrevious");
    let _ = editor.tree();
    assert_eq!(entry_rows(&editor), first);
    assert_eq!(depth(&editor), before);
    assert!(raw(&editor).texture.is_empty());

    editor.click("CanvasPickerNext");
    editor.click(&last[1].0);
    let bound = raw(&editor);
    assert_eq!(bound.texture.path, "assets/texture-16/icon.png");
    assert_eq!(bound.texture.guid, Some(imported[16].1));
    assert_eq!(bound.uv_rect, uv);
    editor.click(picker);
    editor.click(empty);
    assert!(raw(&editor).texture.is_empty());
    assert_eq!(raw(&editor).uv_rect, uv);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(raw(&editor), bound);

    let unchanged = depth(&editor);
    editor.click(picker);
    let _ = editor.tree();
    let damaged = entry_rows(&editor)[1].0.clone();
    std::fs::write(&imported[0].0, b"broken PNG").unwrap();
    editor.click(&damaged);
    assert_eq!(raw(&editor), bound);
    assert_eq!(depth(&editor), unchanged);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    editor.click("RawImageTextureClear");
    assert!(raw(&editor).texture.is_empty());
    assert_eq!(raw(&editor).uv_rect, uv);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(raw(&editor), bound);
}

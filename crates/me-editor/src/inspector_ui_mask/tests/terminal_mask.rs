use super::*;
use crate::menu_engine::MenuEntry;
use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};

fn click(editor: &mut Editor, tree: &UiTree, id: &str) {
    assert_center(tree, id, None);
    let rect = find_rect(tree, id).unwrap();
    let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    for phase in [ElementState::Pressed, ElementState::Released] {
        editor.pointer(tree, x, y, phase);
    }
}

fn popup(editor: &mut Editor, owner: Entity, scroll: f32) -> UiTree {
    let mut tree = editor.form(owner, scroll);
    let root = tree.root().unwrap();
    crate::menus::attach_active_popover(
        &mut tree,
        root,
        &mut editor.app,
        &editor.state,
        880.0,
        640.0,
    );
    tree.compute_layout(880.0, 640.0);
    let menu = find_rect(&tree, "ActivePopoverMenu").unwrap();
    let anchor = find_rect(&tree, "Btn_UiMaskRelinkSlice").unwrap();
    assert!(menu.x >= 0.0 && menu.x + menu.width <= 880.1);
    assert!(menu.y >= anchor.y + anchor.height);
    assert!(menu.y + menu.height <= 640.1);
    assert_center(&tree, "Btn_UiMaskRelinkSlice", Some(170.0));
    tree
}

fn rows(editor: &Editor) -> Vec<(String, String)> {
    actions::picker_entries(&editor.state, &editor.app, "Btn_UiMaskRelinkSlice")
        .unwrap()
        .into_iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item {
                id,
                label,
                enabled: true,
                ..
            } => Some((id, label)),
            _ => None,
        })
        .collect()
}

#[test]
fn wave2_canvas_mask_relink_pages_in_a_narrow_inspector_and_undoes_the_last_slice() {
    let mut editor = Editor::new();
    let scratch = editor
        .state
        .project_root
        .join("tmp/docs-artifacts/editor-wave2/last/canvas");
    std::fs::create_dir_all(&scratch).unwrap();
    let project = me_project::StagingDir::new(&scratch).unwrap();
    editor.state.project_root = project.path().canonicalize().unwrap();
    editor.state.assets_root = editor.state.project_root.join("assets");
    editor.state.current_dir = editor.state.assets_root.clone();
    std::fs::create_dir(&editor.state.assets_root).unwrap();
    let relative = "assets/paged_mask.png";
    let sheet = editor.state.project_root.join(relative);
    image::RgbaImage::from_pixel(17, 2, image::Rgba([255, 255, 255, 255]))
        .save(&sheet)
        .unwrap();
    let mut meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.slices = (1..=17)
        .map(|id| SpriteSlice {
            id,
            name: format!("Slice {id:02}"),
            rect_px: [id - 1, 0, 1, 2],
            pivot: None,
            border: None,
        })
        .collect();
    meta.write(&sheet).unwrap();
    editor.state.asset_index = vec![crate::state::DiskAssetEntry {
        path: sheet,
        name: "paged_mask.png".into(),
        ext: "png".into(),
        is_dir: false,
    }];
    let authored = UiImage {
        sprite_guid: Some(meta.guid),
        sprite_path: relative.into(),
        sprite_slice_id: 9999,
        ..Default::default()
    };
    let owner = editor.entity(editor.canvas, Some(authored.clone()));
    editor.select(owner);
    let initial = editor.form(owner, 0.0);
    let scroll = (find_rect(&initial, "Btn_UiMaskRelinkSlice").unwrap().y - 80.0).max(0.0);
    let form = editor.form(owner, scroll);
    click(&mut editor, &form, "Btn_UiMaskRelinkSlice");
    let first = rows(&editor);
    assert_eq!(first.len(), 17);
    assert!(first[0].1.ends_with("Slice 01 #1"));
    assert!(first[15].1.ends_with("Slice 16 #16"));
    assert_eq!(first[16].0, "CanvasPickerNext");
    let page = popup(&mut editor, owner, scroll);
    click(&mut editor, &page, "CanvasPickerNext");
    let last = rows(&editor);
    assert_eq!(last.len(), 2);
    assert!(last[0].1.ends_with("Slice 17 #17"));
    assert_eq!(last[1].0, "CanvasPickerPrevious");
    let page = popup(&mut editor, owner, scroll);
    click(&mut editor, &page, "CanvasPickerPrevious");
    assert_eq!(rows(&editor), first);
    assert_eq!(editor.state.open_menu, crate::state::OpenMenu::CanvasPicker);
    assert_eq!(editor.state.canvas_picker_page, 0);
    assert_eq!(editor.app.world.get::<UiImage>(owner), Some(&authored));
    assert_eq!(editor.history(), 0);

    let page = popup(&mut editor, owner, scroll);
    click(&mut editor, &page, "CanvasPickerNext");
    let page = popup(&mut editor, owner, scroll);
    click(&mut editor, &page, &last[0].0);
    assert_eq!(
        editor.app.world.get::<UiImage>(owner),
        Some(&UiImage {
            sprite_slice_id: 17,
            ..authored.clone()
        })
    );
    assert_eq!(editor.history(), 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<UiImage>(owner), Some(&authored));
}

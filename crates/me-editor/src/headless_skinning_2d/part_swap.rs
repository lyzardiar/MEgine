use super::*;
use crate::inspector_skin2d::swap::queue_request;
use me_render::sprite_skin::SpriteSkin2D;
use me_scene::sprite_parts_2d::{SpritePartRuntime2D, SpritePartSlot2D};

const FIXTURE: &str = "assets/sprite-skinning-2d-swap";
const SLOT: SpritePartSlot2D = SpritePartSlot2D { group_root_id: 2, category_id: 20 };
const AUTHOR: &str = "SkinSwapAuthorPart";
const REQUEST: &str = "SkinSwapRequestPart";

pub(super) fn verify(output: &Path, capture: bool) -> VerifyResult {
    for (dimensions, width) in [([1600, 900], 340.0), ([880, 640], 200.0)] {
        let output = output.join(format!("inspector-{}", width as u32));
        fs::create_dir_all(&output)?;
        let project = output.canonicalize()?.join("project");
        copy_fixture(&std::env::current_dir()?.join(FIXTURE), &project.join(FIXTURE))?;
        let mut editor = Verification::with_dimensions(&project, dimensions)?;
        layout(&mut editor, width, true, "timeline");
        editor.state.game_maximize_on_play = false;
        let scene = project.join(FIXTURE).join("scenes/Swap.mscene.ron");
        let sidecar = me_asset::AssetMeta::sidecar_path(&scene);
        let original = fs::read(&sidecar)?;
        editor.state.open_scene_document(&scene, &mut editor.app)?;
        select(&mut editor, "Swap Root");
        assert!(find_named_rect(&editor.tree(), "Fold_SkinSwapRoot").is_some());
        if capture { editor.capture(&output.join("edit-root.png"))?; }
        select(&mut editor, "Sleeve");
        check_field(&mut editor, AUTHOR, width);
        check_binding_mode(&mut editor);
        let initial = undo_len(&editor);
        reveal(&mut editor, AUTHOR);
        click(&mut editor, AUTHOR);
        key(&mut editor, KeyCode::ArrowDown, ModifiersState::empty());
        key(&mut editor, KeyCode::Escape, ModifiersState::empty());
        assert_eq!(author(&mut editor), 201);
        assert_eq!(undo_len(&editor), initial);
        key(&mut editor, KeyCode::Enter, ModifiersState::empty());
        key(&mut editor, KeyCode::ArrowDown, ModifiersState::empty());
        key(&mut editor, KeyCode::Enter, ModifiersState::empty());
        assert_eq!(undo_len(&editor), initial + 1);
        check_part(&mut editor, 202);
        key(&mut editor, KeyCode::KeyZ, ModifiersState::CONTROL);
        check_part(&mut editor, 201);
        key(&mut editor, KeyCode::KeyY, ModifiersState::CONTROL);
        check_part(&mut editor, 202);
        editor.state.save_current_scene(&mut editor.app);
        assert_eq!(fs::read(&sidecar)?, original);
        editor.state.open_scene_document(&scene, &mut editor.app)?;
        check_part(&mut editor, 202);
        select(&mut editor, "Sleeve");
        reveal(&mut editor, AUTHOR);
        click(&mut editor, AUTHOR);
        key(&mut editor, KeyCode::ArrowUp, ModifiersState::empty());
        key(&mut editor, KeyCode::Enter, ModifiersState::empty());
        check_part(&mut editor, 201);
        if capture { editor.capture(&output.join("edit-member.png"))?; }

        select(&mut editor, "Swap Root");
        seek(&mut editor, 7);
        select(&mut editor, "Sleeve");
        assert_eq!(editor.state.anim2d.preview.unwrap().tick, 7);
        let history = undo_len(&editor);
        let redo = editor.app.world.resource::<TransactionLog>().redo_len();
        let dirty = editor.state.scene_dirty;
        click(&mut editor, "PlayButton");
        assert_eq!(steps(&editor), 0);
        check_part(&mut editor, 201);
        let tree = editor.tree();
        for id in ["Chk_Skin2dEnabled", "SkinSwapMode", "SkinSwapGroupRoot", "SkinSwapCategory", AUTHOR] {
            assert!(find_named_rect(&tree, id).is_none(), "{id} must be read-only in Play");
        }
        assert!(find_named_rect(&tree, "SkinSwap::Member::Active").is_some());
        click(&mut editor, "PauseButton");
        for expected in 1..=14 {
            click(&mut editor, "StepButton");
            assert_eq!(steps(&editor), expected);
        }
        reveal(&mut editor, REQUEST);
        click(&mut editor, REQUEST);
        key(&mut editor, KeyCode::End, ModifiersState::empty());
        key(&mut editor, KeyCode::Enter, ModifiersState::empty());
        assert_eq!(status(&editor).pending_part_id, Some(202));
        check_part(&mut editor, 201);
        assert!(find_named_rect(&editor.tree(), "SkinSwap::Member::Queued").is_some());
        if capture { editor.capture(&output.join("pause-f14-queued.png"))?; }
        click(&mut editor, "StepButton");
        assert_eq!(steps(&editor), 15);
        assert_eq!(status(&editor).active_part_id, Some(202));
        assert_eq!(author(&mut editor), 201);
        assert!(find_named_rect(&editor.tree(), "SkinSwap::Member::Result").is_some());
        if capture { editor.capture(&output.join("pause-f15-applied.png"))?; }
        assert!(queue_request(&mut editor.state, &mut editor.app, 2, 20, 101));
        click(&mut editor, "StepButton");
        assert_eq!(steps(&editor), 16);
        let read = status(&editor);
        assert_eq!(read.active_part_id, Some(202));
        assert_eq!(read.last_rejection.unwrap().request.part_id, 101);
        if capture { editor.capture(&output.join("pause-f16-rejected.png"))?; }
        assert!(queue_request(&mut editor.state, &mut editor.app, 2, 20, 201));
        assert_eq!(status(&editor).pending_part_id, Some(201));
        select(&mut editor, "Badge");
        click(&mut editor, "PlayButton");
        assert!(!editor.state.is_playing);
        let sleeve = editor.entity("Sleeve");
        assert_eq!(editor.state.selected, Some(sleeve));
        assert_eq!(editor.state.scene_dirty, dirty);
        assert_eq!(undo_len(&editor), history);
        assert_eq!(editor.app.world.resource::<TransactionLog>().redo_len(), redo);
        assert_eq!(editor.state.anim2d.preview.unwrap().tick, 7);
        check_part(&mut editor, 201);
        assert_eq!(status(&editor).pending_part_id, None);
        if capture { editor.capture(&output.join("edit-restored.png"))?; }
        click(&mut editor, "PlayButton");
        assert_eq!(steps(&editor), 0);
        assert_eq!(status(&editor).active_part_id, Some(201));
        assert_eq!(status(&editor).pending_part_id, None);
        assert!(status(&editor).last_rejection.is_none());
        click(&mut editor, "PlayButton");
        check_damaged_part(&mut editor, &project)?;
        println!("Sprite Part Swap Inspector {} px PASS: Edit/Undo/Redo/Save, disabled part, F14 queued, F15 applied, F16 rejected, Stop tick 7, repeat F0", width as u32);
    }
    Ok(())
}

fn steps(editor: &Verification) -> u64 { editor.app.world.resource::<AnimationRuntime2D>().steps() }

fn status(editor: &Verification) -> me_scene::sprite_parts_2d::SpritePartStatus2D {
    editor.app.world.resource::<SpritePartRuntime2D>().status(SLOT).unwrap()
}

fn author(editor: &mut Verification) -> u32 {
    let member = editor.entity("Sleeve");
    editor.app.world.get::<SpriteSkin2D>(member).unwrap().shared_member.unwrap().part_id
}

fn check_part(editor: &mut Verification, expected: u32) {
    editor.tree();
    assert_eq!(author(editor), expected);
    assert_eq!(status(editor).active_part_id, Some(expected));
    assert_eq!(editor.app.world.resource::<SpritePartRuntime2D>().frame(SLOT).unwrap().part_id, expected);
}

fn check_field(editor: &mut Verification, target: &str, expected_width: f32) {
    let tree = editor.tree();
    let body = rect(&tree, "InspectorBody");
    assert!((body.width - expected_width).abs() <= 3.0, "inspector width {}", body.width);
    let control = rect(&tree, target);
    assert!(control.width >= 20.0 && control.x >= body.x && control.x + control.width <= body.x + body.width);
    editor.state.focus_panel = FocusPanel::Inspector;
    editor.state.canvas_controls.focus = Some("SkinSwapCategory".into());
    key(editor, KeyCode::Tab, ModifiersState::empty());
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(target));
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some("SkinSwapCategory"));
}

fn check_binding_mode(editor: &mut Verification) {
    let initial = undo_len(editor);
    reveal(editor, "SkinSwapCategory");
    click(editor, "SkinSwapCategory");
    assert!(find_named_rect(&editor.tree(), "CanvasPick_SkinSwap_0").is_some());
    assert!(find_named_rect(&editor.tree(), "CanvasPick_SkinSwap_1").is_none(), "Badge category is occupied");
    key(editor, KeyCode::Escape, ModifiersState::empty());
    reveal(editor, "SkinSwapMode");
    click(editor, "SkinSwapMode");
    click(editor, "CanvasPick_SkinSwap_0");
    let sleeve = editor.entity("Sleeve");
    assert!(editor.app.world.get::<SpriteSkin2D>(sleeve).unwrap().shared_member.is_none());
    assert_eq!(undo_len(editor), initial + 1);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    check_part(editor, 201);
}

fn check_damaged_part(editor: &mut Verification, project: &Path) -> VerifyResult {
    let path = project.join(FIXTURE).join("Rigs/Swap.spriteparts.ron");
    let mut library = me_asset::SpriteParts2DAsset::read_draft(&path)?;
    let part = library.categories.iter_mut().flat_map(|category| &mut category.parts).find(|part| part.id == 202).unwrap();
    part.mesh.source_sprite_slice_id = u32::MAX;
    fs::write(&path, ron::ser::to_string(&library)?)?;
    editor.state.asset_index_revision = editor.state.asset_index_revision.wrapping_add(1);
    select(editor, "Sleeve");
    check_part(editor, 201);
    let before = undo_len(editor);
    reveal(editor, AUTHOR);
    click(editor, AUTHOR);
    key(editor, KeyCode::ArrowDown, ModifiersState::empty());
    assert!(find_named_rect(&editor.tree(), "CanvasPick_SkinSwap_1::reason").is_some());
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert!(crate::inspector_skin2d::swap::is_open(&editor.state));
    assert_eq!(undo_len(editor), before);
    check_part(editor, 201);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    Ok(())
}

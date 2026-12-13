use super::*;

#[test]
fn unity_wave2_atlas_locate_discard_reveals_original_clicked_source() {
    let mut f = Fixture::new();
    let old_relative = "assets/first/Old.png";
    let chosen_relative = "assets/second/Chosen.png";
    let (_, old) = f.image(old_relative, 1);
    let (chosen_path, chosen) = f.image(chosen_relative, 1);
    let chosen_id = chosen.sprite.slices[0].id;
    let authored = [
        sprite_member(&old, old_relative, old.sprite.slices[0].id),
        sprite_member(&chosen, chosen_relative, chosen_id),
    ];
    let atlas = f.create_atlas(authored.to_vec());
    f.inspect(&atlas);
    f.cmd("SpriteAtlasMemberMenu_0");
    f.choose("Remove");
    assert_eq!(f.atlas().author.entries, [authored[1].clone()]);
    f.cmd("SpriteAtlasMemberMenu_0");
    f.choose("Locate Source");
    assert_eq!(f.state.active_modal, ActiveModal::SpriteDraftLeave);
    f.cmd("SpriteDraftDiscard");
    assert_eq!(f.state.active_modal, ActiveModal::None);
    assert_eq!(f.atlas().author.entries, authored);
    assert!(!f.atlas().dirty());
    assert_eq!(f.state.selected_asset.as_ref(), Some(&chosen_path));
    assert_eq!(f.state.current_dir, chosen_path.parent().unwrap());
    assert_eq!(f.state.project_sprite_slice, chosen_id);
    assert!(f.state.expanded_project_sprites.contains(&chosen.guid));
}

#[test]
fn unity_wave2_atlas_locate_discard_keeps_draft_if_pending_source_disappears() {
    let mut f = Fixture::new();
    let relative = "assets/target/Chosen.png";
    let (target, sprite) = f.image(relative, 1);
    f.folder("assets/other");
    let atlas = f.create_atlas(vec![sprite_member(&sprite, relative, sprite.sprite.slices[0].id)]);
    f.inspect(&atlas);
    f.cmd("SpriteAtlasAddFolderBtn");
    f.choose("assets/other");
    f.cmd("SpriteAtlasMemberMenu_0");
    f.choose("Locate Source");
    assert_eq!(f.state.active_modal, ActiveModal::SpriteDraftLeave);
    fs::rename(&target, target.with_file_name("Moved.png")).unwrap();
    f.cmd("SpriteDraftDiscard");
    assert_eq!(f.state.active_modal, ActiveModal::None);
    assert!(f.state.status_message.contains("Atlas source changed"));
    assert_eq!(f.state.selected_asset.as_ref(), Some(&atlas));
    assert_eq!(f.atlas().author.entries.len(), 2);
    assert!(f.atlas().dirty());
    assert_eq!(SpriteAtlas::load(&atlas).unwrap().entries.len(), 1);
}

use super::{input::*, *};
use me_asset::{ImporterKind, RuleTileAsset, RuleTileAssetSource, RuleTileVariantAssetSource, SpriteKey, SpriteMode};
use me_ui::UiTree;
use winit::keyboard::KeyCode;

struct Fixture {
    state: EditorState,
    app: App,
    a: RuleTileAssetSource,
    b: RuleTileAssetSource,
    variant: RuleTileVariantAssetSource,
    sprite: SpriteKey,
    rule: u32,
}

impl Fixture {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("mengine-variant-inspector-{}-{nonce}", std::process::id()));
        fs::create_dir_all(root.join("assets")).unwrap();
        let mut state = EditorState::for_project(root.clone(), root.join("assets"));
        let sprite_relative = "assets/Sprite.png";
        let sprite_path = root.join(sprite_relative);
        image::RgbaImage::from_pixel(4, 4, image::Rgba([35, 64, 220, 255])).save(&sprite_path).unwrap();
        let mut meta = AssetMeta::for_path(sprite_relative, ImporterKind::Sprite);
        meta.sprite.mode = SpriteMode::Multiple;
        let slice_id = meta.sprite.add_slice("Blue".into(), [0, 0, 2, 2]).unwrap();
        meta.write(&sprite_path).unwrap();
        let sprite = SpriteKey { guid: meta.guid, slice_id };
        let mut asset = RuleTileAsset::new(sprite, sprite_relative);
        let rule = asset.add_rule().unwrap();
        let a = asset.create(&root, "assets/A.ruletile.ron").unwrap();
        let b = asset.create(&root, "assets/B.ruletile.ron").unwrap();
        let mut asset = RuleTileVariantAsset::new(RuleTileBaseRef { guid: a.meta.guid, path: a.relative.clone() });
        asset.default_override = Some(RuleTileOverrideSprite::new(sprite, sprite_relative));
        asset.rule_overrides.push(RuleTileRuleOverride { rule_id: 100, sprite: RuleTileOverrideSprite::new(sprite, sprite_relative) });
        let variant = asset.create(&root, "assets/V.ruletilevariant.ron").unwrap();
        state.refresh_assets();
        crate::rule_tile_actions::edit_rules(&mut state, variant.path.clone());
        Self { state, app: crate::build_editor_app(true), a, b, variant, sprite, rule }
    }

    fn click(&mut self, name: &str) { assert!(crate::control_actions::handle_unity_command(name, &mut self.state, &mut self.app, None), "{name}"); }
    fn key(&mut self, code: KeyCode, ctrl: bool) {
        assert!(picker_key(code, &mut self.state, &mut self.app) || key(code, ctrl, false, &mut self.state, &mut self.app));
    }
    fn draft(&self) -> &Draft { draft(&self.state).unwrap() }
    fn saved(&self) -> RuleTileVariantAsset { RuleTileVariantAsset::load(&self.variant.path).unwrap() }
    fn layout(&self) -> UiTree {
        let mut tree = UiTree::new();
        let root = ui::build(&mut tree, &self.state, &self.variant.path, 200.0, 640.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 640.0);
        tree
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.state.project_root); }
}

#[test]
fn variant_author_history_publishes_snapshots_and_guards_external_changes() {
    let mut fixture = Fixture::new();
    let choose = format!("{CHOOSE}{}", fixture.rule);
    let picked = format!("CanvasPick_{choose}_{}~{}", fixture.sprite.guid, fixture.sprite.slice_id);
    let unknown = format!("CanvasPick_{choose}_{}~999", fixture.sprite.guid);
    let sidecar = fs::read(AssetMeta::sidecar_path(&fixture.variant.path)).unwrap();
    fixture.click(&choose);
    fixture.key(KeyCode::Escape, false);
    assert!(fixture.draft().undo.is_empty());
    fixture.click(&choose);
    fixture.click(&unknown);
    assert!(fixture.draft().undo.is_empty());
    fixture.click(&choose);
    fixture.click(&picked);
    fixture.click(&choose);
    fixture.click(&picked);
    assert_eq!(fixture.draft().undo.len(), 1);
    fixture.click(APPLY);
    assert_eq!(fixture.saved().sprite_override(Some(fixture.rule)).unwrap().key(), fixture.sprite);
    fixture.key(KeyCode::KeyZ, true);
    assert!(fixture.saved().sprite_override(Some(fixture.rule)).is_none());
    fixture.key(KeyCode::KeyY, true);
    assert!(fixture.saved().sprite_override(Some(fixture.rule)).is_some());

    fixture.click(CHANGE_BASE);
    fixture.click(&format!("CanvasPick_{CHANGE_BASE}_{}", fixture.a.meta.guid));
    assert!(fixture.state.rule_tile.variant.pending_base.is_none());
    assert_eq!(fixture.draft().undo.len(), 1);
    fixture.click(CHANGE_BASE);
    fixture.click(&format!("CanvasPick_{CHANGE_BASE}_{}", fixture.b.meta.guid));
    assert_eq!(fixture.draft().author.base.guid, fixture.a.meta.guid);
    fixture.click(CONFIRM_BASE);
    assert_eq!(fixture.draft().author.base.guid, fixture.b.meta.guid);
    assert!(fixture.draft().author.rule_overrides.is_empty());
    assert!(fixture.draft().author.default_override.is_some());
    assert_eq!(fixture.draft().undo.len(), 2);
    fixture.click(APPLY);
    fixture.key(KeyCode::KeyZ, true);
    assert_eq!(fixture.saved().base.guid, fixture.a.meta.guid);
    assert!(fixture.saved().sprite_override(Some(100)).is_some());

    fixture.click(&format!("{CLEAR}{}", fixture.rule));
    assert!(fixture.draft().author.sprite_override(Some(fixture.rule)).is_none());
    let mut external = fixture.saved();
    external.default_override = None;
    external.update(&fixture.state.project_root, &fixture.variant.relative, fixture.variant.meta.guid).unwrap();
    fixture.click(APPLY);
    assert_eq!(fixture.saved(), external);
    assert!(fixture.draft().conflict && fixture.draft().dirty());
    fixture.click(REVERT);
    assert_eq!(fixture.draft().author, external);
    assert!(!fixture.draft().dirty());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&fixture.variant.path)).unwrap(), sidecar);
    fs::remove_file(&fixture.a.path).unwrap();
    let mut reopened = EditorState::for_project(fixture.state.project_root.clone(), fixture.state.assets_root.clone());
    reopened.refresh_assets();
    crate::control_actions::inspect_asset(&mut reopened, fixture.variant.path.clone());
    assert_eq!(draft(&reopened).unwrap().author, external);
    assert!(base(&reopened, &external.base).is_err());
}

#[test]
fn variant_narrow_actions_hit_and_play_pause_skips_focus() {
    let mut fixture = Fixture::new();
    let controls = [format!("{CHOOSE}Default"), format!("{LOCATE}Default"), format!("{CLEAR}Default")];
    for id in &controls {
        let initial = fixture.layout();
        let original = crate::workspace::find_rect(&initial, id).unwrap();
        fixture.state.insp_scroll = (fixture.state.insp_scroll + original.y - 180.0).max(0.0);
        let tree = fixture.layout();
        let rect = crate::workspace::find_rect(&tree, id).unwrap();
        assert!(rect.height >= 24.0 && rect.x >= 8.0 && rect.x + rect.width <= 192.0);
        assert_eq!(crate::controls::hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), *id);
        assert_ne!(crate::controls::hover_name(&tree, rect.x - 1.0, rect.y + rect.height * 0.5), *id);
    }
    fixture.key(KeyCode::Tab, false);
    assert!(fixture.state.rule_tile.variant.focus.is_some());
    fixture.state.is_playing = true;
    fixture.state.is_paused = true;
    let tree = fixture.layout();
    assert!(fixture.state.rule_tile.variant.focus_order.borrow().is_empty());
    assert!(controls.iter().all(|id| crate::workspace::find_rect(&tree, id).is_none()));
    fixture.click(&format!("{CLEAR}Default"));
    assert!(fixture.draft().author.default_override.is_some());
}

#[test]
fn variant_create_menu_uses_a_base_guid_and_opens_the_inspector() {
    let mut fixture = Fixture::new();
    fixture.click("AssetCreate_RuleTileVariant");
    assert!(fixture.state.rule_tile.create.as_ref().is_some_and(|dialog| dialog.variant && dialog.base.is_none()));
    fixture.click(CREATE_BASE);
    fixture.key(KeyCode::Escape, false);
    assert!(fixture.state.rule_tile.create.is_some() && !picker_open(&fixture.state));
    fixture.click(CREATE_BASE);
    fixture.click(&format!("CanvasPick_{CREATE_BASE}_{}", fixture.a.meta.guid));
    assert!(crate::rule_tile_actions::text(&mut fixture.state, "New Variant"));
    fixture.click("RuleTileCreateConfirm");
    assert!(is_selected(&fixture.state));
    let (path, guid) = selected(&fixture.state).unwrap();
    assert!(path.ends_with("New Variant.ruletilevariant.ron"));
    assert_ne!(guid, fixture.a.meta.guid);
    assert_eq!(fixture.draft().author.base.guid, fixture.a.meta.guid);
}

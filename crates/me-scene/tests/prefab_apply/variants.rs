use super::*;
use me_scene::{prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantDocument, PrefabVariantField, PrefabVariantOp, PrefabVariantPatch}, transaction::{preview_prefab_variant_revert, recover_prefab_source_edit}};

struct Variants {
    fixture: Fixture,
    source: PrefabSourceRef,
    sibling_source: PrefabSourceRef,
    variant_path: PathBuf,
    sibling_path: PathBuf,
    left: Vec<Entity>,
    right: Vec<Entity>,
    sibling: Vec<Entity>,
}

impl Variants {
    fn new() -> Self { Self::with_version(PREFAB_VARIANT_SCHEMA_VERSION) }

    fn with_version(schema_version: u32) -> Self {
        let mut fixture = Fixture::new();
        let base = fixture.world.get::<PrefabInstanceNode>(fixture.left[0]).unwrap().source.clone();
        let member = fixture.world.get::<PrefabInstanceNode>(fixture.left[1]).unwrap().source_entity_id;
        let create = |relative, key: &str, value: PrefabFieldValue| {
            let document = PrefabVariantDocument {
                schema_version,
                name: "Variant".into(), base: base.clone(),
                patches: vec![PrefabVariantPatch { source_entity_id: member, fields: vec![PrefabVariantField {
                    key: key.into(), op: PrefabVariantOp::set(&value).unwrap(),
                }] }],
            };
            me_asset::create_prefab_asset(&fixture.project, relative, document.to_ron().unwrap().as_bytes()).unwrap()
        };
        let variant = create("assets/Prefabs/Variant.prefab.ron", "sprite.color", PrefabFieldValue::new(&GREEN).unwrap());
        let sibling = create("assets/Prefabs/Sibling.prefab.ron", "tag", PrefabFieldValue::new(&"Sibling").unwrap());
        let source = PrefabSourceRef::from(&variant);
        let sibling_source = PrefabSourceRef::from(&sibling);
        let mut registry = PrefabSourceRegistry::scan(&fixture.project).unwrap();
        let template = registry.register(&source).template.clone().unwrap();
        let sibling_template = registry.register(&sibling_source).template.clone().unwrap();
        fixture.world.insert_resource(registry);
        let world = &mut fixture.world;
        let left = instantiate_linked_prefab(world, &template, source.clone(), Vec3::X * 6.0).unwrap();
        let right = instantiate_linked_prefab(world, &template, source.clone(), Vec3::X * 10.0).unwrap();
        let sibling_entities = instantiate_linked_prefab(world, &sibling_template, sibling_source.clone(), Vec3::X * 14.0).unwrap();
        world.insert_resource(TransactionLog::default());
        Self { fixture, source, sibling_source, variant_path: variant.path, sibling_path: sibling.path, left, right, sibling: sibling_entities }
    }

    fn color(&self, entity: Entity) -> [f32; 4] { self.fixture.world.get::<SpriteRenderer>(entity).unwrap().color }
    fn document(&self) -> PrefabVariantDocument { PrefabVariantDocument::from_ron(&fs::read_to_string(&self.variant_path).unwrap()).unwrap() }
    fn variant_keys(&self) -> Vec<String> { self.document().patches.into_iter().flat_map(|patch| patch.fields.into_iter().map(|field| field.key)).collect() }
    fn history(&self) -> (usize, usize) {
        let log = self.fixture.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }
    fn replay(&mut self, redo: bool) -> Result<String, me_scene::TxError> {
        self.fixture.world.resource_scope(|world, mut log: Mut<TransactionLog>| if redo { log.redo(world) } else { log.undo(world) })
    }
    fn scene(&mut self) -> me_scene::SceneAsset { capture_scene_document(&mut self.fixture.world, "") }
    fn preview(&mut self, scope: PrefabApplyScope) -> me_scene::transaction::PrefabApplyPreview {
        preview_prefab_apply(&mut self.fixture.world, &self.fixture.project, self.left[1], scope).unwrap()
    }

    fn commit(&mut self, preview: &me_scene::transaction::PrefabApplyPreview) -> Result<usize, PrefabApplyError> {
        commit_prefab_apply(&mut self.fixture.world, &self.fixture.project, preview)
    }
}

#[test]
fn pv04_pv05_variant_apply_revert_and_history_restore_exact_bytes_and_instances() {
    let mut v = Variants::new();
    let sprite = v.left[1];
    let other = v.right[1];
    let base_sprite = v.fixture.left[1];
    let sibling_sprite = v.sibling[1];
    let base_color = v.color(base_sprite);
    let old_bytes = fs::read(&v.variant_path).unwrap();
    let meta = fs::read(AssetMeta::sidecar_path(&v.variant_path)).unwrap();
    v.fixture.field(sprite, "sprite.color", RED);
    v.fixture.field(sprite, "tag", "LocalVariantTag");
    let before = v.scene();
    let preview = v.preview(field("sprite.color"));
    assert_eq!(preview.source(), &v.source);
    assert_eq!(preview.base_source().path, RELATIVE);
    assert_eq!(preview.affected_instances().len(), 2);
    assert_eq!(preview.items()[0].base_value, Some(PrefabFieldValue::new(&base_color).unwrap()));
    assert_eq!(v.commit(&preview).unwrap(), 1);
    let applied = v.scene();
    let applied_bytes = fs::read(&v.variant_path).unwrap();
    assert_ne!(applied_bytes, old_bytes);
    assert_eq!(v.fixture.keys(sprite), vec!["tag"]);
    assert_eq!(v.color(other), RED);
    assert_eq!(v.color(base_sprite), base_color);
    assert_eq!(v.color(sibling_sprite), base_color);
    assert_eq!(v.history(), (1, 0));
    v.replay(false).unwrap();
    assert_eq!(v.scene(), before);
    assert_eq!(fs::read(&v.variant_path).unwrap(), old_bytes);
    v.replay(true).unwrap();
    assert_eq!(v.scene(), applied);
    assert_eq!(fs::read(&v.variant_path).unwrap(), applied_bytes);

    let member = v.fixture.world.get::<PrefabInstanceNode>(sprite).unwrap().source_entity_id;
    let preview = preview_prefab_variant_revert(&mut v.fixture.world, &v.fixture.project, &v.source, Some(member), field("sprite.color")).unwrap();
    assert_eq!(preview.affected_instances().len(), 2);
    assert_eq!(v.commit(&preview).unwrap(), 1);
    let reverted = v.scene();
    let reverted_bytes = fs::read(&v.variant_path).unwrap();
    assert!(v.variant_keys().is_empty());
    assert_eq!(v.color(sprite), base_color);
    assert_eq!(v.color(other), base_color);
    assert_eq!(v.fixture.keys(sprite), vec!["tag"]);
    assert!(matches!(preview_prefab_variant_revert(&mut v.fixture.world, &v.fixture.project, &v.source, None, PrefabApplyScope::Instance), Err(PrefabApplyError::NoOverrides)));
    assert_eq!(v.history(), (2, 0));
    v.replay(false).unwrap();
    assert_eq!(v.scene(), applied);
    assert_eq!(fs::read(&v.variant_path).unwrap(), applied_bytes);
    v.replay(true).unwrap();
    assert_eq!(v.scene(), reverted);
    assert_eq!(fs::read(&v.variant_path).unwrap(), reverted_bytes);
    assert_eq!(fs::read(&v.fixture.path).unwrap(), SOURCE);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&v.variant_path)).unwrap(), meta);
}

#[test]
fn directional_shadow_variant_apply_upgrades_v95_and_preserves_explicit_zero() {
    use me_render::DirectionalLight;

    for edit_field in [true, false] {
        let mut v = Variants::with_version(95);
        let entity = v.left[1];
        let member = v.fixture.world.get::<PrefabInstanceNode>(entity).unwrap().source_entity_id;
        let scope = if edit_field {
            v.fixture.field(entity, "dir_light", DirectionalLight::default());
            let preview = v.preview(component("dir_light"));
            assert_eq!(v.commit(&preview).unwrap(), 1);
            assert_eq!(v.document().schema_version, 95);
            v.fixture.field(entity, "dir_light.shadow_strength", Some(0.0_f32));
            field("dir_light.shadow_strength")
        } else {
            v.fixture.field(entity, "dir_light", DirectionalLight { shadow_strength: Some(0.0), ..Default::default() });
            component("dir_light")
        };

        let old_bytes = fs::read(&v.variant_path).unwrap();
        let preview = v.preview(scope);
        assert_eq!(v.commit(&preview).unwrap(), 1);
        let written = v.document();
        assert_eq!(written.schema_version, 96);
        let reloaded = written.materialize(&v.fixture.disk()).unwrap().template;
        let row = reloaded.entities.iter().find(|row| row.stable_id == member).unwrap();
        assert_eq!(row.dir_light.unwrap().shadow_strength, Some(0.0));
        assert_eq!(v.fixture.world.get::<DirectionalLight>(v.right[1]).unwrap().shadow_strength, Some(0.0));

        v.replay(false).unwrap();
        assert_eq!(fs::read(&v.variant_path).unwrap(), old_bytes);
        assert_eq!(v.document().schema_version, 95);
        v.replay(true).unwrap();
        assert_eq!(v.document(), written);
    }
}

#[test]
fn pv04_variant_apply_component_and_all_consume_only_the_selected_keys() {
    let mut v = Variants::new();
    let sprite = v.left[1];
    let base_color = v.color(v.fixture.left[1]);
    v.fixture.field(sprite, "sprite.color", base_color);
    v.fixture.field(sprite, "sprite.order_in_layer", 7i32);
    v.fixture.field(sprite, "tag", "VariantTag");
    let preview = v.preview(component("sprite"));
    assert_eq!(preview.items().len(), 2);
    assert_eq!(v.commit(&preview).unwrap(), 2);
    assert_eq!(v.variant_keys(), ["sprite.order_in_layer"]);
    assert_eq!(v.fixture.keys(sprite), vec!["tag"]);
    assert_eq!(v.color(v.right[1]), base_color);

    v.fixture.field(v.left[2], "tag", "OtherVariantTag");
    let own_peer = scene_record_id(&v.fixture.world, v.left[2]).unwrap();
    v.fixture.field(v.left[3], "ui_canvas.first_selected", CanvasEntityBinding::Entity(own_peer));
    let preview = v.preview(PrefabApplyScope::Instance);
    assert_eq!(preview.items().len(), 3);
    assert_eq!(v.commit(&preview).unwrap(), 3);
    assert_eq!(v.variant_keys().iter().filter(|key| *key == "tag").count(), 2);
    assert_eq!(v.fixture.world.get::<UiCanvas>(v.left[3]).unwrap().first_selected.target(), Some(v.left[2]));
    assert_eq!(v.fixture.world.get::<UiCanvas>(v.right[3]).unwrap().first_selected.target(), Some(v.right[2]));
    assert_eq!(v.history(), (2, 0));
    assert!(matches!(preview_prefab_apply(&mut v.fixture.world, &v.fixture.project, sprite, PrefabApplyScope::Instance), Err(PrefabApplyError::NoOverrides)));
    assert_eq!(v.history(), (2, 0));
}

#[test]
fn pv04_base_apply_propagates_only_uncovered_variant_keys() {
    let mut v = Variants::new();
    let base_sprite = v.fixture.left[1];
    let variant_before = fs::read(&v.variant_path).unwrap();
    let sibling_before = fs::read(&v.sibling_path).unwrap();
    let sibling_meta = fs::read(AssetMeta::sidecar_path(&v.sibling_path)).unwrap();
    v.fixture.field(base_sprite, "sprite.color", GREEN);
    let preview = preview_prefab_apply(&mut v.fixture.world, &v.fixture.project, base_sprite, field("sprite.color")).unwrap();
    assert_eq!(preview.source(), preview.base_source());
    assert_eq!(preview.affected_instances().len(), 5);
    assert_eq!(v.commit(&preview).unwrap(), 1);
    assert_eq!(v.color(v.sibling[1]), GREEN);
    assert_eq!(v.variant_keys(), ["sprite.color"]);
    v.fixture.field(base_sprite, "sprite.color", BLUE);
    let preview = preview_prefab_apply(&mut v.fixture.world, &v.fixture.project, base_sprite, field("sprite.color")).unwrap();
    assert_eq!(v.commit(&preview).unwrap(), 1);
    assert_eq!(v.color(v.sibling[1]), BLUE);
    assert_eq!(v.color(v.right[1]), GREEN);
    assert_eq!(v.history(), (0, 0));
    assert_eq!(fs::read(&v.variant_path).unwrap(), variant_before);
    assert_eq!(fs::read(&v.sibling_path).unwrap(), sibling_before);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&v.sibling_path)).unwrap(), sibling_meta);
    let registry = v.fixture.world.resource::<PrefabSourceRegistry>();
    assert!(registry.get(&v.sibling_source).unwrap().variant.is_some());
}

#[test]
fn multilevel_apply_refreshes_through_an_uninstantiated_parent_and_reverts_to_it() {
    let mut v = Variants::new();
    let create = |name: &str, base: PrefabSourceRef| {
        let document = PrefabVariantDocument { schema_version: PREFAB_VARIANT_SCHEMA_VERSION, name: name.into(), base, patches: Vec::new() };
        me_asset::create_prefab_asset(&v.fixture.project, &format!("assets/Prefabs/{name}.prefab.ron"), document.to_ron().unwrap().as_bytes()).unwrap()
    };
    let middle = create("Middle", v.source.clone());
    let leaf = create("Leaf", PrefabSourceRef::from(&middle));
    let source = PrefabSourceRef::from(&leaf);
    let mut registry = PrefabSourceRegistry::scan(&v.fixture.project).unwrap();
    registry.register(&v.source);
    registry.register(&v.sibling_source);
    let template = registry.register(&source).template.clone().unwrap();
    v.fixture.world.insert_resource(registry);
    let inheriting = instantiate_linked_prefab(&mut v.fixture.world, &template, source.clone(), Vec3::X * 18.0).unwrap()[1];
    let local = instantiate_linked_prefab(&mut v.fixture.world, &template, source.clone(), Vec3::X * 22.0).unwrap()[1];
    let member = v.fixture.world.get::<PrefabInstanceNode>(inheriting).unwrap().source_entity_id;
    let untouched = [middle.read_revision().unwrap(), leaf.read_revision().unwrap()];
    let unrelated = fs::read(&v.sibling_path).unwrap();
    v.fixture.field(v.left[1], "sprite.color", BLUE);
    v.fixture.field(local, "sprite.color", BLUE);
    let before = v.scene();
    let preview = v.preview(field("sprite.color"));
    assert_eq!(preview.affected_instances().len(), 4);
    assert_eq!(preview.guarded_sources().count(), 4);
    assert!(preview.guarded_sources().any(|item| item == PrefabSourceRef::from(&middle)));
    let mut changed = untouched[0].0.clone();
    changed.push(b'\n');
    fs::write(&middle.path, changed).unwrap();
    assert!(matches!(v.commit(&preview), Err(PrefabApplyError::Changed)));
    assert_eq!(v.scene(), before);
    assert_eq!(v.history(), (0, 0));
    fs::write(&middle.path, &untouched[0].0).unwrap();
    assert_eq!(v.commit(&preview).unwrap(), 1);
    assert_eq!(v.color(inheriting), BLUE);
    assert_eq!(v.fixture.keys(local), ["sprite.color"]);
    assert_eq!([middle.read_revision().unwrap(), leaf.read_revision().unwrap()], untouched);
    let applied = v.scene();
    v.replay(false).unwrap();
    assert_eq!(v.scene(), before);
    v.replay(true).unwrap();
    assert_eq!(v.scene(), applied);

    let ancestor = fs::read(&v.variant_path).unwrap();
    v.fixture.field(inheriting, "sprite.color", GREEN);
    let preview = preview_prefab_apply(&mut v.fixture.world, &v.fixture.project, inheriting, field("sprite.color")).unwrap();
    assert_eq!(preview.base_source(), &PrefabSourceRef::from(&middle));
    assert_eq!(v.commit(&preview).unwrap(), 1);
    let revert = preview_prefab_variant_revert(&mut v.fixture.world, &v.fixture.project, &source, Some(member), field("sprite.color")).unwrap();
    assert_eq!(v.commit(&revert).unwrap(), 1);
    assert_eq!(v.color(inheriting), BLUE);
    assert_eq!(v.fixture.keys(local), ["sprite.color"]);
    assert_eq!(middle.read_revision().unwrap(), untouched[0]);
    assert_eq!(fs::read(&v.variant_path).unwrap(), ancestor);
    assert_eq!(fs::read(&v.sibling_path).unwrap(), unrelated);
}

#[test]
fn pv04_conflicts_keep_scene_source_and_history_position() {
    let mut v = Variants::new();
    let sprite = v.left[1];
    v.fixture.field(sprite, "sprite.color", BLUE);
    let variant_bytes = fs::read(&v.variant_path).unwrap();
    let scene_file = v.fixture.project.join("Author.ron");
    fs::write(&scene_file, b"saved").unwrap();
    let preview = v.preview(field("sprite.color")).with_scene_file(&scene_file).unwrap();
    for path in [v.fixture.path.clone(), v.variant_path.clone(), scene_file.clone()] {
        let old = fs::read(&path).unwrap();
        let changed = [old.as_slice(), b"\n// externally changed\n"].concat();
        fs::write(&path, &changed).unwrap();
        let scene = v.scene();
        assert!(matches!(v.commit(&preview), Err(PrefabApplyError::Changed)));
        assert_eq!(v.scene(), scene);
        assert_eq!(v.history(), (0, 0));
        assert_eq!(fs::read(&path).unwrap(), changed);
        fs::write(&path, old).unwrap();
    }
    v.fixture.field(v.right[1], "tag", "ExternalSceneEdit");
    let scene = v.scene();
    assert!(matches!(v.commit(&preview), Err(PrefabApplyError::Changed)));
    assert_eq!(v.scene(), scene);
    assert_eq!(fs::read(&v.variant_path).unwrap(), variant_bytes);
    let preview = v.preview(field("sprite.color")).with_scene_file(&scene_file).unwrap();
    v.commit(&preview).unwrap();
    for redo in [false, true] {
        let history = v.history();
        for path in [v.fixture.path.clone(), v.variant_path.clone(), scene_file.clone()] {
            let old = fs::read(&path).unwrap();
            let changed = [old.as_slice(), b"\n// external history conflict\n"].concat();
            fs::write(&path, &changed).unwrap();
            let scene = v.scene();
            assert!(matches!(v.replay(redo), Err(me_scene::TxError::PrefabSourceHistory(PrefabApplyError::Changed))));
            assert_eq!(v.history(), history);
            assert_eq!(v.scene(), scene);
            assert_eq!(fs::read(&path).unwrap(), changed);
            fs::write(&path, old).unwrap();
        }
        let sibling = v.right[1];
        v.fixture.field(sibling, "tag", "NewSceneEdit");
        let scene = v.scene();
        assert!(matches!(v.replay(redo), Err(me_scene::TxError::PrefabSourceHistory(PrefabApplyError::Changed))));
        assert_eq!(v.history(), history);
        assert_eq!(v.scene(), scene);
        v.fixture.log.undo(&mut v.fixture.world).unwrap();
        v.replay(redo).unwrap();
    }
}

#[test]
fn pv04_recovery_reconciles_once_without_replacing_written_source() {
    let mut v = Variants::new();
    v.fixture.field(v.left[1], "sprite.color", BLUE);
    let preview = v.preview(field("sprite.color"));
    let before = v.scene();
    let result = commit_prefab_apply_with_refresh(&mut v.fixture.world, &v.fixture.project, &preview, || Err("injected refresh failure".into())).unwrap();
    assert_eq!(result.refresh_error.as_deref(), Some("injected refresh failure"));
    let written = fs::read(&v.variant_path).unwrap();
    let modified = fs::metadata(&v.variant_path).unwrap().modified().unwrap();
    assert_eq!(v.scene(), before);
    assert_eq!(v.history(), (0, 0));
    assert!(matches!(v.commit(&preview), Err(PrefabApplyError::PendingRefresh)));
    v.fixture.world.resource_mut::<PrefabSourceRegistry>().reload(&v.fixture.project).unwrap();
    assert!(!me_scene::transaction::reconcile_live_prefabs(&mut v.fixture.world).unwrap().has_effective_change);
    assert_eq!(v.scene(), before);
    assert!(recover_prefab_source_edit(&mut v.fixture.world, &preview).unwrap().unwrap().has_effective_change);
    assert_eq!(v.history(), (1, 0));
    assert_eq!(v.color(v.right[1]), BLUE);
    assert!(recover_prefab_source_edit(&mut v.fixture.world, &preview).unwrap().is_none());
    assert_eq!(v.history(), (1, 0));
    assert_eq!(fs::read(&v.variant_path).unwrap(), written);
    assert_eq!(fs::metadata(&v.variant_path).unwrap().modified().unwrap(), modified);
}

#[test]
fn pv04_pv05_variant_component_presence_and_base_equal_revert() {
    let mut v = Variants::new();
    let (left, right) = (v.left[4], v.right[4]);
    let member = v.fixture.world.get::<PrefabInstanceNode>(left).unwrap().source_entity_id;
    v.fixture.edit(SceneOp::SetCanvasComponent { entity_bits: left.to_bits(), component: Box::new(CanvasComponentEdit::Text(Some(UiText { text: "Added by variant".into(), ..UiText::default() }))) });
    let preview = preview_prefab_apply(&mut v.fixture.world, &v.fixture.project, left, component("ui_text")).unwrap();
    assert_eq!(preview.items()[0].kind, PrefabDifferenceKind::AddedComponent);
    assert_eq!(v.commit(&preview).unwrap(), 1);
    assert_eq!(v.fixture.world.get::<UiText>(right).unwrap().text, "Added by variant");
    assert!(v.fixture.world.get::<UiText>(v.fixture.left[4]).is_none());

    let preview = preview_prefab_variant_revert(&mut v.fixture.world, &v.fixture.project, &v.source, Some(member), component("ui_text")).unwrap();
    assert_eq!(preview.items()[0].kind, PrefabDifferenceKind::RemovedComponent);
    assert_eq!(v.commit(&preview).unwrap(), 1);
    assert!(v.fixture.world.get::<UiText>(left).is_none());
    assert!(v.fixture.world.get::<UiText>(right).is_none());
    v.replay(false).unwrap();
    assert_eq!(v.fixture.world.get::<UiText>(right).unwrap().text, "Added by variant");

    // Explicitly revert a key whose current effective value already equals the base.
    let base_sprite = v.fixture.left[1];
    v.fixture.field(base_sprite, "sprite.color", GREEN);
    let preview = preview_prefab_apply(&mut v.fixture.world, &v.fixture.project, base_sprite, field("sprite.color")).unwrap();
    v.commit(&preview).unwrap();
    let history = v.history();
    let member = v.fixture.world.get::<PrefabInstanceNode>(v.left[1]).unwrap().source_entity_id;
    let preview = preview_prefab_variant_revert(&mut v.fixture.world, &v.fixture.project, &v.source, Some(member), field("sprite.color")).unwrap();
    assert_eq!(preview.items()[0].before, preview.items()[0].after);
    assert_eq!(v.commit(&preview).unwrap(), 1);
    assert_eq!(v.history(), (history.0 + 1, 0));
    assert_eq!(v.color(v.right[1]), GREEN);
    assert_eq!(v.variant_keys(), ["ui_text"]);
}

#[test]
fn pv04_variant_history_interleaves_with_ordinary_scene_edits() {
    let mut v = Variants::new();
    let entity = v.left[1];
    let initial = v.scene();
    v.fixture.world.resource_scope(|world, mut log: Mut<TransactionLog>| {
        log.apply(world, TransactionBatch {
            label: "Scene field edit".into(),
            ops: vec![SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: "sprite.color".into(), value: Some(PrefabFieldValue::new(&RED).unwrap()) }],
        }).unwrap();
    });
    let local_edit = v.scene();
    let preview = v.preview(field("sprite.color"));
    v.commit(&preview).unwrap();
    let published = v.scene();
    assert_eq!(v.history(), (2, 0));
    v.replay(false).unwrap();
    assert_eq!(v.scene(), local_edit);
    assert_eq!(v.replay(false).unwrap(), "Scene field edit");
    assert_eq!(v.scene(), initial);
    v.replay(true).unwrap();
    assert_eq!(v.scene(), local_edit);
    v.replay(true).unwrap();
    assert_eq!(v.scene(), published);
}

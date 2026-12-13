use bevy_ecs::prelude::*;
use me_asset::{AssetMeta, ImporterKind};
use me_base::{SpriteDrawMode, Vec3};
use me_ecs::{LocalTransform, ParentEntity};
use me_scene::prefab_diff::PrefabFieldValue;
use me_scene::transaction::{
    CanvasSpawn, PrefabApplyScope, commit_prefab_apply, preview_prefab_apply,
};
use me_scene::{
    CanvasComponentEdit, PrefabAsset, PrefabInstanceNode, PrefabSourceRef, SceneOp,
    TransactionBatch, TransactionLog, TxError, UiImage, UiImageGradientDirection,
    UiImageLinearGradient, UiText, capture_scene_subtree, instantiate_linked_prefab,
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const FILL_CENTER: &str = "ui_image.fill_center";
const MULTIPLIER: &str = "ui_image.pixels_per_unit_multiplier";
const GRADIENT: &str = "ui_text.linear_gradient";
const OVERRIDE_TAGS: &str = "ui_text.override_color_tags";
const SOURCE: &[u8] =
    include_bytes!("../../../assets/prefab-instance-overrides/Prefabs/BannerUnit.prefab.ron");
const META: &[u8] =
    include_bytes!("../../../assets/prefab-instance-overrides/Prefabs/BannerUnit.prefab.ron.meta");
const RELATIVE: &str = "assets/Prefabs/BannerUnit.prefab.ron";
const IMAGE_INDEX: usize = 4;
const TEXT_INDEX: usize = 5;

fn gradient() -> UiImageLinearGradient {
    UiImageLinearGradient {
        direction: UiImageGradientDirection::Vertical,
        reverse: true,
        start_color: [-0.0, 0.25, 0.5, 0.75],
        end_color: [0.75, 0.5, 0.25, 1.0],
    }
}

fn prefab() -> PrefabAsset {
    let mut prefab: PrefabAsset = ron::de::from_bytes(SOURCE).unwrap();
    let image = &mut prefab.entities[IMAGE_INDEX];
    image.ui_image.as_mut().unwrap().draw_mode = SpriteDrawMode::Sliced;
    let mut text = image.clone();
    text.stable_id = 15;
    text.name = "Label".into();
    text.sibling_index = 1;
    text.ui_image = None;
    text.ui_button = None;
    text.ui_navigation = None;
    text.ui_text = Some(UiText {
        text: "<color=red>Action</color>".into(),
        rich_text: true,
        ..UiText::default()
    });
    prefab.entities.push(text);
    prefab
}

fn edit(entity: Entity, component: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent {
        entity_bits: entity.to_bits(),
        component: Box::new(component),
    }
}

fn set_field(entity: Entity, key: &str, value: impl serde::Serialize) -> SceneOp {
    SceneOp::SetPrefabField {
        entity_bits: entity.to_bits(),
        field_key: key.into(),
        value: Some(PrefabFieldValue::new(&value).unwrap()),
    }
}

fn revert(entity: Entity, key: &str) -> SceneOp {
    SceneOp::RevertPrefabField {
        entity_bits: entity.to_bits(),
        field_key: key.into(),
    }
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch {
    TransactionBatch {
        label: "Canvas graphic style".into(),
        ops,
    }
}

fn keys(world: &World, entity: Entity) -> Vec<&str> {
    world
        .get::<PrefabInstanceNode>(entity)
        .unwrap()
        .overridden_fields
        .iter()
        .map(String::as_str)
        .collect()
}

#[test]
fn canvas_graphic_style_edit_history_and_subtree_paste() {
    let mut world = World::new();
    let root = world.spawn(LocalTransform::IDENTITY).id();
    let parent = ParentEntity(root);
    let image = world
        .spawn((LocalTransform::IDENTITY, parent, UiImage::default()))
        .id();
    let text = world
        .spawn((LocalTransform::IDENTITY, parent, UiText::default()))
        .id();
    let mut log = TransactionLog::default();
    let image_edit = UiImage {
        draw_mode: SpriteDrawMode::Tiled,
        fill_center: false,
        pixels_per_unit_multiplier: 2.5,
        ..UiImage::default()
    };
    let text_edit = UiText {
        linear_gradient: Some(gradient()),
        override_color_tags: true,
        ..UiText::default()
    };
    log.apply(
        &mut world,
        batch(vec![
            edit(image, CanvasComponentEdit::Image(Some(image_edit.clone()))),
            edit(text, CanvasComponentEdit::Text(Some(text_edit.clone()))),
        ]),
    )
    .unwrap();
    assert_eq!(world.get::<UiImage>(image), Some(&image_edit));
    assert_eq!(world.get::<UiText>(text), Some(&text_edit));
    assert_eq!(
        world
            .get::<UiText>(text)
            .unwrap()
            .linear_gradient
            .unwrap()
            .start_color[0]
            .to_bits(),
        0
    );

    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<UiImage>(image), Some(&UiImage::default()));
    assert_eq!(world.get::<UiText>(text), Some(&UiText::default()));
    log.redo(&mut world).unwrap();

    let subtree = capture_scene_subtree(&mut world, root).unwrap();
    let (_, pasted) = log
        .apply(
            &mut world,
            batch(vec![SceneOp::PasteSubtree {
                subtree: Box::new(subtree),
                parent: None,
                root_offset: [0.0; 3],
            }]),
        )
        .unwrap();
    let pasted_image = pasted
        .iter()
        .copied()
        .find(|&id| world.get::<UiImage>(id).is_some())
        .unwrap();
    let pasted_text = pasted
        .iter()
        .copied()
        .find(|&id| world.get::<UiText>(id).is_some())
        .unwrap();
    assert_eq!(world.get::<UiImage>(pasted_image), Some(&image_edit));
    assert_eq!(world.get::<UiText>(pasted_text), Some(&text_edit));
    log.apply(
        &mut world,
        batch(vec![SceneOp::Despawn {
            entity_bits: pasted_text.to_bits(),
        }]),
    )
    .unwrap();
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    assert_eq!(world.get::<UiText>(restored[0]), Some(&text_edit));
    assert_eq!(world.get::<ParentEntity>(restored[0]).unwrap().0, pasted[0]);
}

#[test]
fn canvas_graphic_style_validates_authored_edits_and_spawn_atomically() {
    let mut world = World::new();
    let image = world
        .spawn((LocalTransform::IDENTITY, UiImage::default()))
        .id();
    let text = world
        .spawn((LocalTransform::IDENTITY, UiText::default()))
        .id();
    let mut log = TransactionLog::default();

    for value in [0.0, 0.009, 100.1, f32::NAN, f32::INFINITY] {
        let replacement = UiImage {
            pixels_per_unit_multiplier: value,
            ..UiImage::default()
        };
        let proposal = batch(vec![edit(
            image,
            CanvasComponentEdit::Image(Some(replacement)),
        )]);
        assert!(!log.dry_run(&world, &proposal).valid);
        let error = log.apply(&mut world, proposal);
        assert!(matches!(
            error,
            Err(TxError::InvalidImagePixelsPerUnitMultiplier)
        ));
    }
    for value in [0.01, 100.0] {
        let replacement = UiImage {
            pixels_per_unit_multiplier: value,
            ..UiImage::default()
        };
        log.apply(
            &mut world,
            batch(vec![edit(
                image,
                CanvasComponentEdit::Image(Some(replacement)),
            )]),
        )
        .unwrap();
        assert_eq!(
            world
                .get::<UiImage>(image)
                .unwrap()
                .pixels_per_unit_multiplier,
            value
        );
    }
    let invalid_gradients = [
        UiImageLinearGradient {
            direction: UiImageGradientDirection::Unknown,
            ..gradient()
        },
        UiImageLinearGradient {
            end_color: [1.0, 1.0, 1.0, 1.5],
            ..gradient()
        },
        UiImageLinearGradient {
            start_color: [f32::NAN, 1.0, 1.0, 1.0],
            ..gradient()
        },
    ];
    for gradient in invalid_gradients {
        let replacement = UiText {
            linear_gradient: Some(gradient),
            ..UiText::default()
        };
        let earlier = UiImage {
            fill_center: false,
            ..UiImage::default()
        };
        let proposal = batch(vec![
            edit(image, CanvasComponentEdit::Image(Some(earlier))),
            edit(text, CanvasComponentEdit::Text(Some(replacement.clone()))),
        ]);
        assert!(!log.dry_run(&world, &proposal).valid);
        let error = log.apply(&mut world, proposal);
        assert!(matches!(error, Err(TxError::InvalidTextLinearGradient)));
        assert_eq!(
            world
                .get::<UiImage>(image)
                .unwrap()
                .pixels_per_unit_multiplier,
            100.0
        );
        assert!(world.get::<UiImage>(image).unwrap().fill_center);
        assert!(world.get::<UiText>(text).unwrap().linear_gradient.is_none());

        let count = world.entities().len();
        let error = log.apply(
            &mut world,
            batch(vec![SceneOp::SpawnCanvas(vec![CanvasSpawn {
                components: vec![CanvasComponentEdit::Text(Some(replacement))],
                ..CanvasSpawn::default()
            }])]),
        );
        assert!(matches!(error, Err(TxError::InvalidTextLinearGradient)));
        assert_eq!(world.entities().len(), count);
    }
    assert_eq!(log.undo_len(), 2);
}

#[test]
fn canvas_graphic_style_prefab_edits_preserve_historical_invalid_bits() {
    let mut prefab = prefab();
    let mut historical_gradient = gradient();
    historical_gradient.start_color[0] = f32::from_bits(0x7fc0_0045);
    let historical_multiplier = f32::from_bits(0x7fc0_0042);
    prefab.entities[IMAGE_INDEX]
        .ui_image
        .as_mut()
        .unwrap()
        .pixels_per_unit_multiplier = historical_multiplier;
    prefab.entities[TEXT_INDEX]
        .ui_text
        .as_mut()
        .unwrap()
        .linear_gradient = Some(historical_gradient);
    let mut world = World::new();
    let linked = instantiate_linked_prefab(
        &mut world,
        &prefab,
        PrefabSourceRef {
            path: RELATIVE.into(),
            guid: None,
        },
        Vec3::ZERO,
    )
    .unwrap();
    let (image, text) = (linked[IMAGE_INDEX], linked[TEXT_INDEX]);
    let mut log = TransactionLog::default();

    let rejected = log.apply(
        &mut world,
        batch(vec![set_field(image, MULTIPLIER, 0.0_f32)]),
    );
    assert!(matches!(rejected, Err(TxError::PrefabField(_))));
    let rejected = log.apply(
        &mut world,
        batch(vec![set_field(
            text,
            GRADIENT,
            Some(UiImageLinearGradient {
                direction: UiImageGradientDirection::Unknown,
                ..gradient()
            }),
        )]),
    );
    assert!(matches!(rejected, Err(TxError::PrefabField(_))));

    let image_edit = UiImage {
        fill_center: false,
        ..world.get::<UiImage>(image).unwrap().clone()
    };
    let text_edit = UiText {
        override_color_tags: true,
        ..world.get::<UiText>(text).unwrap().clone()
    };
    let proposal = batch(vec![
        edit(image, CanvasComponentEdit::Image(Some(image_edit))),
        edit(text, CanvasComponentEdit::Text(Some(text_edit))),
    ]);
    assert!(log.dry_run(&world, &proposal).valid);
    log.apply(&mut world, proposal).unwrap();
    assert_eq!(keys(&world, image), [FILL_CENTER]);
    assert_eq!(keys(&world, text), [OVERRIDE_TAGS]);

    log.apply(
        &mut world,
        batch(vec![
            set_field(image, MULTIPLIER, 2.0_f32),
            set_field(text, GRADIENT, Some(gradient())),
        ]),
    )
    .unwrap();
    log.undo(&mut world).unwrap();
    assert_eq!(
        world
            .get::<UiImage>(image)
            .unwrap()
            .pixels_per_unit_multiplier
            .to_bits(),
        historical_multiplier.to_bits()
    );
    assert_eq!(
        world.get::<UiText>(text).unwrap().linear_gradient,
        Some(historical_gradient)
    );
    log.redo(&mut world).unwrap();
    log.apply(
        &mut world,
        batch(vec![revert(image, MULTIPLIER), revert(text, GRADIENT)]),
    )
    .unwrap();
    assert_eq!(keys(&world, image), [FILL_CENTER]);
    assert_eq!(keys(&world, text), [OVERRIDE_TAGS]);
    assert_eq!(
        world
            .get::<UiImage>(image)
            .unwrap()
            .pixels_per_unit_multiplier
            .to_bits(),
        historical_multiplier.to_bits()
    );
    assert_eq!(
        world.get::<UiText>(text).unwrap().linear_gradient,
        Some(historical_gradient)
    );
}

struct TempProject(PathBuf);

impl TempProject {
    fn new() -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "me-canvas-style-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn canvas_graphic_style_prefab_apply_and_field_revert_keep_sibling_overrides() {
    let project = TempProject::new();
    let path = project.0.join(RELATIVE);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let prefab = prefab();
    fs::write(&path, ron::to_string(&prefab).unwrap()).unwrap();
    fs::write(AssetMeta::sidecar_path(&path), META).unwrap();
    let guid = AssetMeta::read(&path, RELATIVE, ImporterKind::Prefab)
        .unwrap()
        .guid;
    let source = PrefabSourceRef {
        guid: Some(guid),
        path: RELATIVE.into(),
    };
    let mut world = World::new();
    let left = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::NEG_X).unwrap();
    let right = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap();
    let (left_image, right_image) = (left[IMAGE_INDEX], right[IMAGE_INDEX]);
    let (left_text, right_text) = (left[TEXT_INDEX], right[TEXT_INDEX]);
    let mut log = TransactionLog::default();

    log.apply(
        &mut world,
        batch(vec![
            set_field(left_image, MULTIPLIER, 2.5_f32),
            set_field(left_text, GRADIENT, Some(gradient())),
            set_field(right_image, FILL_CENTER, false),
            set_field(right_text, OVERRIDE_TAGS, true),
        ]),
    )
    .unwrap();
    for (entity, key) in [(left_image, MULTIPLIER), (left_text, GRADIENT)] {
        let preview = preview_prefab_apply(
            &mut world,
            &project.0,
            entity,
            PrefabApplyScope::Field(key.parse().unwrap()),
        )
        .unwrap();
        assert_eq!(preview.items().len(), 1);
        assert_eq!(preview.items()[0].field.as_str(), key);
        assert_eq!(
            commit_prefab_apply(&mut world, &project.0, &preview).unwrap(),
            1
        );
        assert!(keys(&world, entity).is_empty());
    }
    assert_eq!(keys(&world, right_image), [FILL_CENTER]);
    assert_eq!(keys(&world, right_text), [OVERRIDE_TAGS]);
    let disk: PrefabAsset = ron::de::from_bytes(&fs::read(&path).unwrap()).unwrap();
    let source_image = disk
        .entities
        .iter()
        .find(|entity| entity.stable_id == 14)
        .unwrap()
        .ui_image
        .as_ref()
        .unwrap();
    let source_text = disk
        .entities
        .iter()
        .find(|entity| entity.stable_id == 15)
        .unwrap()
        .ui_text
        .as_ref()
        .unwrap();
    assert!(source_image.fill_center && !source_text.override_color_tags);
    assert_eq!(source_image.pixels_per_unit_multiplier, 2.5);
    assert_eq!(source_text.linear_gradient, Some(gradient()));

    log.apply(
        &mut world,
        batch(vec![
            revert(right_image, FILL_CENTER),
            revert(right_text, OVERRIDE_TAGS),
        ]),
    )
    .unwrap();
    assert_eq!(world.get::<UiImage>(right_image), Some(source_image));
    assert_eq!(world.get::<UiText>(right_text), Some(source_text));
    log.undo(&mut world).unwrap();
    assert_eq!(
        world
            .get::<UiImage>(right_image)
            .unwrap()
            .pixels_per_unit_multiplier,
        2.5
    );
    assert_eq!(
        world.get::<UiText>(right_text).unwrap().linear_gradient,
        Some(gradient())
    );
    assert_eq!(keys(&world, right_image), [FILL_CENTER]);
    assert_eq!(keys(&world, right_text), [OVERRIDE_TAGS]);
}

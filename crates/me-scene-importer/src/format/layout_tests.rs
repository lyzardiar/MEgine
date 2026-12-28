use super::*;
use crate::transaction::CanvasComponentEdit;
use crate::{GridConstraint, GridLayout, GridStartAxis, GridStartCorner, LayoutAlignment, LayoutGroupKind, LayoutPadding, LinearLayout, SceneOp, TransactionBatch, TransactionLog};

fn horizontal_group() -> UiLayoutGroup {
    UiLayoutGroup {
        enabled: true,
        padding: LayoutPadding { left: 8.0, right: 7.0, top: 4.0, bottom: 3.0 },
        child_alignment: LayoutAlignment::MiddleLeft,
        kind: LayoutGroupKind::Horizontal(LinearLayout {
            spacing: 8.0, reverse_arrangement: true, child_control_width: false, child_control_height: true,
            child_force_expand_width: false, child_force_expand_height: true,
        }),
    }
}

fn layout_element() -> UiLayoutElement {
    UiLayoutElement {
        ignore_layout: true, min_width: Some(10.0), min_height: Some(20.0),
        preferred_width: Some(25.0), preferred_height: Some(30.0), flexible_width: Some(0.0), flexible_height: Some(2.0),
    }
}

#[test]
fn layout_ron_spelling_and_component_defaults() {
    use LayoutGroupKind::{Grid, Horizontal, Vertical};
    let group: UiLayoutGroup = ron::from_str(
        "(padding: (left: 8.0, right: 7.0, top: 4.0, bottom: 3.0), child_alignment: MiddleLeft, \
         kind: Horizontal((spacing: 8.0, reverse_arrangement: true, child_control_width: false, child_force_expand_height: true)))",
    ).unwrap();
    assert_eq!(group, horizontal_group());
    assert_eq!(group.kind.control_axes(), [false, true]);
    let vertical: LayoutGroupKind = ron::from_str("Vertical((child_control_height: false))").unwrap();
    assert_eq!(vertical, Vertical(LinearLayout { child_control_height: false, ..Default::default() }));
    assert_eq!(vertical.control_axes(), [true, false]);
    let grid: LayoutGroupKind = ron::from_str(
        "Grid((cell_size: (96.0, 64.0), spacing: (3.0, 5.0), start_corner: LowerRight, start_axis: Vertical, constraint: FixedRowCount(3)))",
    ).unwrap();
    assert_eq!(grid, Grid(GridLayout {
        cell_size: [96.0, 64.0], spacing: [3.0, 5.0], start_corner: GridStartCorner::LowerRight,
        start_axis: GridStartAxis::Vertical, constraint: GridConstraint::FixedRowCount(3),
    }));
    assert_eq!(grid.control_axes(), [true, true]);
    let element: UiLayoutElement = ron::from_str("(flexible_width: Some(0.0))").unwrap();
    assert_eq!(element, UiLayoutElement { flexible_width: Some(0.0), ..Default::default() });
    let defaults: UiLayoutGroup = ron::from_str("()").unwrap();
    assert!(defaults.enabled);
    assert_eq!(defaults.padding, LayoutPadding { left: 0.0, right: 0.0, top: 0.0, bottom: 0.0 });
    assert_eq!(defaults.child_alignment, LayoutAlignment::UpperLeft);
    assert_eq!(defaults.kind, Horizontal(LinearLayout::default()));
    assert_eq!(defaults.kind.control_axes(), [true, true]);
    let grid: LayoutGroupKind = ron::from_str("Grid(())").unwrap();
    assert_eq!(grid, Grid(GridLayout {
        cell_size: [100.0, 100.0], spacing: [0.0, 0.0], start_corner: GridStartCorner::UpperLeft,
        start_axis: GridStartAxis::Horizontal, constraint: GridConstraint::Flexible,
    }));
}

#[test]
fn layout_components_survive_scene_save_snapshot_and_prefab() {
    let mut world = World::new();
    let horizontal = horizontal_group();
    let vertical = UiLayoutGroup { kind: LayoutGroupKind::Vertical(LinearLayout::default()), ..Default::default() };
    let grid = UiLayoutGroup {
        enabled: false, child_alignment: LayoutAlignment::LowerCenter,
        kind: LayoutGroupKind::Grid(GridLayout {
            cell_size: [100.0, 60.0], spacing: [10.0, 12.0], start_corner: GridStartCorner::LowerLeft,
            start_axis: GridStartAxis::Vertical, constraint: GridConstraint::FixedColumnCount(2),
        }),
        ..Default::default()
    };
    let element = layout_element();
    let rect = RectTransform { anchored_position: [13.0, -7.0], size_delta: [120.0, 42.0], rotation_degrees: 45.0, ..Default::default() };
    let parent = world.spawn((SceneName("Row".into()), horizontal)).id();
    let child = world.spawn((SceneName("Grid".into()), ParentEntity(parent), rect, grid, element)).id();
    let column = world.spawn((SceneName("Column".into()), ParentEntity(parent), vertical)).id();
    let manual = world.spawn((SceneName("Manual".into()), ParentEntity(column), RectTransform::default())).id();
    let expected = capture_scene_snapshot(&mut world, "Layout");
    let artifact_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/testing-batches/canvas-auto-layout");
    let ron_path = artifact_dir.join(format!("scene-layout-{}.mscene.ron", std::process::id()));
    let bin_path = ron_path.with_extension("bin");
    save_scene_ron(&ron_path, &expected).unwrap();
    let ron_text = std::fs::read_to_string(&ron_path).unwrap();
    for spelling in ["layout_group: Some((", "kind: Horizontal((", "kind: Vertical((", "kind: Grid((", "constraint: FixedColumnCount(2)", "layout_element: Some((", "flexible_width: Some(0.0)"] {
        assert!(ron_text.contains(spelling), "missing RON spelling {spelling}");
    }
    assert_eq!(ron_text.matches("layout_group:").count(), 3);
    assert_eq!(ron_text.matches("layout_element:").count(), 1);
    let reopened = load_scene_ron(&ron_path).unwrap();
    assert_eq!(reopened, expected);
    save_scene_bin(&bin_path, &reopened).unwrap();
    let archive = load_scene_bin(&bin_path).unwrap();
    assert_eq!(archive, expected);
    std::fs::remove_file(ron_path).unwrap();
    std::fs::remove_file(bin_path).unwrap();

    world.entity_mut(child).remove::<(UiLayoutGroup, UiLayoutElement)>();
    world.entity_mut(parent).insert(UiLayoutGroup { enabled: false, ..horizontal });
    let restored = restore_scene_snapshot(&mut world, &archive);
    assert_eq!(world.get::<UiLayoutGroup>(restored[&parent.to_bits()]), Some(&horizontal));
    assert_eq!(world.get::<UiLayoutGroup>(restored[&column.to_bits()]), Some(&vertical));
    let restored_child = restored[&child.to_bits()];
    assert_eq!(world.get::<UiLayoutGroup>(restored_child), Some(&grid));
    assert_eq!(world.get::<UiLayoutElement>(restored_child), Some(&element));
    assert_eq!(world.get::<RectTransform>(restored_child), Some(&rect));
    assert!(world.get::<UiLayoutGroup>(restored[&manual.to_bits()]).is_none());
    assert!(world.get::<UiLayoutElement>(restored[&manual.to_bits()]).is_none());

    let prefab = PrefabAsset { schema_version: archive.schema_version, name: archive.name, entities: archive.entities };
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let pasted = instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[]);
    let pasted_child = pasted.into_iter().find(|&entity| world.get::<UiLayoutElement>(entity).is_some()).unwrap();
    let pasted_parent = world.get::<ParentEntity>(pasted_child).unwrap().0;
    assert_eq!(world.get::<UiLayoutGroup>(pasted_parent), Some(&horizontal));
    assert_eq!(world.get::<UiLayoutGroup>(pasted_child), Some(&grid));
    assert_eq!(world.get::<UiLayoutElement>(pasted_child), Some(&element));
    assert_eq!(world.get::<RectTransform>(pasted_child), Some(&rect));
}

#[test]
fn frozen_v7_animation_migrates_and_roundtrips_with_canvas_layout() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    let v7_path = fixtures.join("legacy-v7.bin");
    assert!(std::fs::read(&v7_path).unwrap().starts_with(b"MSCENE07"));
    let mut scene = load_scene_bin(&v7_path).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().all(|entity| entity.layout_group.is_none() && entity.layout_element.is_none()));
    let animation = scene.entities.iter_mut().find(|entity| entity.name == "Animation").unwrap();
    let player = animation.animation_player_2d.as_ref().unwrap();
    let crate::AnimationDriver2D::Timeline(clip) = &player.driver else { panic!("expected the v7 timeline driver"); };
    assert!(clip.path.ends_with("Loop.anim2d.ron") && !clip.guid.is_zero());
    assert_eq!(player.bindings.iter().map(|binding| (binding.slot, binding.target)).collect::<Vec<_>>(), [(1, AnimationTarget2D::Entity(3)), (2, AnimationTarget2D::Missing(9999))]);
    animation.layout_group = Some(horizontal_group());
    animation.layout_element = Some(layout_element());

    let artifact_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/testing-batches/canvas-auto-layout");
    let path = artifact_dir.join(format!("migrated-animation-{}.mscene.bin", std::process::id()));
    save_scene_bin(&path, &scene).unwrap();
    assert!(std::fs::read(&path).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_bin(&path).unwrap(), scene);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn frozen_v8_keeps_auto_layout_and_defaults_controls() {
    // Written by the original MSCENE08 writer at 96ee2b0.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures/legacy-v8.bin");
    assert!(std::fs::read(&path).unwrap().starts_with(b"MSCENE08"));
    let scene = load_scene_bin(&path).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene.name, "Canvas Layout V8");
    assert_eq!(scene.entities.len(), 2);
    let row = scene.entities.iter().find(|record| record.name == "Row").unwrap();
    let item = scene.entities.iter().find(|record| record.name == "Layout item").unwrap();
    assert_eq!(item.parent_id, Some(row.stable_id));
    assert_eq!(row.layout_group, Some(horizontal_group()));
    assert!(row.layout_element.is_none() && item.layout_group.is_none());
    assert_eq!(item.layout_element, Some(layout_element()));
    let rect = RectTransform { anchored_position: [13.0, -7.0], size_delta: [120.0, 42.0], rotation_degrees: 45.0, ..Default::default() };
    assert_eq!(item.rect_transform, Some(rect));
    assert!(scene.entities.iter().all(|record| record.ui_rect_mask_2d.is_none()
        && record.ui_scroll_rect.is_none() && record.ui_input_field.is_none()
        && !record.has_scripts()));

    let mut world = World::new();
    let restored = restore_scene_snapshot(&mut world, &scene);
    assert_eq!(world.get::<UiLayoutGroup>(restored[&row.stable_id]), Some(&horizontal_group()));
    assert_eq!(world.get::<UiLayoutElement>(restored[&item.stable_id]), Some(&layout_element()));
}

fn edit(entity: Entity, component: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

#[test]
fn layout_transactions_add_change_remove_and_restore_authored_values() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let parent = world.spawn(RectTransform::default()).id();
    let authored = RectTransform { anchored_position: [12.0, -5.0], size_delta: [75.0, 60.0], ..Default::default() };
    let child = world.spawn((authored, ParentEntity(parent))).id();
    let group = horizontal_group();
    let element = layout_element();
    let disabled_grid = UiLayoutGroup { enabled: false, kind: LayoutGroupKind::Grid(GridLayout::default()), ..group };
    let changed_element = UiLayoutElement { ignore_layout: false, preferred_width: None, ..element };
    let assert_state = |world: &World, group: Option<UiLayoutGroup>, element: Option<UiLayoutElement>, rect: RectTransform| {
        assert_eq!(world.get::<UiLayoutGroup>(parent).copied(), group);
        assert_eq!(world.get::<UiLayoutElement>(child).copied(), element);
        assert_eq!(world.get::<RectTransform>(child), Some(&rect));
    };
    let states = [(None, None), (Some(group), Some(element)), (Some(disabled_grid), Some(changed_element)), (None, None)];
    for (group, element) in states[1..].iter().copied() {
        log.apply(&mut world, TransactionBatch {
            label: "Edit layout".into(),
            ops: vec![edit(parent, CanvasComponentEdit::LayoutGroup(group)), edit(child, CanvasComponentEdit::LayoutElement(element))],
        }).unwrap();
        assert_state(&world, group, element, authored);
    }
    for (group, element) in states[..3].iter().copied().rev() {
        log.undo(&mut world).unwrap();
        assert_state(&world, group, element, authored);
    }
    for (group, element) in states[1..].iter().copied() {
        log.redo(&mut world).unwrap();
        assert_state(&world, group, element, authored);
    }

    log.undo(&mut world).unwrap();
    log.undo(&mut world).unwrap();
    let baked = RectTransform { anchored_position: [30.0, -15.0], size_delta: [96.0, 72.0], ..authored };
    let suspended = UiLayoutGroup { enabled: false, ..group };
    log.apply(&mut world, TransactionBatch {
        label: "Bake Layout Group".into(),
        ops: vec![edit(child, CanvasComponentEdit::Rect(Some(baked))), edit(parent, CanvasComponentEdit::LayoutGroup(Some(suspended)))],
    }).unwrap();
    assert_state(&world, Some(suspended), Some(element), baked);
    log.undo(&mut world).unwrap();
    assert_state(&world, Some(group), Some(element), authored);
    log.redo(&mut world).unwrap();
    assert_state(&world, Some(suspended), Some(element), baked);
}

use bevy_ecs::prelude::World;
use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice};
use me_base::AssetGuid;
use me_render::SpriteShape2D;
use me_scene::{EntityRecord, capture_scene_document};
use me_scene::sprite_shape_references::{SpriteShapeReferenceSlot, normalize_sprite_shape_references_for_save, sprite_shape_reference_edges};
use std::{fs, path::{Path, PathBuf}};

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_3159fc39")
            .join(std::process::id().to_string());
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }

    fn image(&self, relative: &str) {
        image::RgbaImage::new(8, 8).save(self.0.join(relative)).unwrap();
    }

    fn sprite(&self, relative: &str) -> AssetMeta {
        self.image(relative);
        let meta = AssetMeta::for_path(relative, ImporterKind::Sprite);
        meta.write(&self.0.join(relative)).unwrap();
        meta
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn capture(shape: SpriteShape2D) -> EntityRecord {
    let mut world = World::new();
    world.spawn((shape, me_scene::format::SceneActive(false)));
    capture_scene_document(&mut world, "Reference fixture").entities.pop().unwrap()
}

#[test]
fn sprite_shape_explicit_save_preserves_unresolved_slots_and_extracts_disabled_slots() {
    let project = Project::new();
    let moved = "assets/moved.png";
    let mut meta = project.sprite(moved);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.next_slice_id = 10;
    meta.sprite.slices = vec![
        SpriteSlice { id: 7, name: "Inset".into(), rect_px: [0, 0, 4, 4], pivot: None, border: None },
        SpriteSlice { id: 9, name: "Out of bounds".into(), rect_px: [7, 7, 4, 4], pivot: None, border: None },
    ];
    meta.write(&project.0.join(moved)).unwrap();
    let mut record = capture(SpriteShape2D {
        enabled: false, fill_enabled: false, edge_enabled: false,
        fill_sprite_path: "assets\\moved.png".into(), edge_sprite_guid: Some(meta.guid),
        edge_sprite_path: "assets/previous.png".into(), edge_sprite_slice_id: 7, ..Default::default()
    });
    assert!(!record.active);
    let edges: Vec<_> = sprite_shape_reference_edges(&record).collect();
    assert_eq!(edges.iter().map(|edge| (edge.slot, edge.component_order(), edge.field_path())).collect::<Vec<_>>(),
        [(SpriteShapeReferenceSlot::Edge, 21, "edge_sprite_slice_id"), (SpriteShapeReferenceSlot::Fill, 21, "fill_sprite")]);
    assert_eq!(edges[0].stable_id, record.stable_id);
    assert_eq!((edges[0].authored_guid, edges[0].authored_path, edges[0].authored_slice_id), (Some(meta.guid), "assets/previous.png", 7));
    assert_eq!(edges[1].authored_guid, None);

    let mut prefab_shape = record.sprite_shape_2d.clone().unwrap();
    prefab_shape.edge_sprite_slice_id = 99;
    let mut world = World::new();
    let root = world.spawn(prefab_shape).id();
    let prefab_path = "assets/reference-shape.prefab.ron";
    me_scene::save_prefab_subtree(&mut world, root, &project.0, prefab_path).unwrap();
    let prefab: me_scene::PrefabAsset = ron::from_str(&fs::read_to_string(project.0.join(prefab_path)).unwrap()).unwrap();
    let saved = prefab.entities[0].sprite_shape_2d.as_ref().unwrap();
    assert_eq!((saved.fill_sprite_guid, saved.fill_sprite_path.as_str(), saved.fill_sprite_slice_id), (Some(meta.guid), moved, 0));
    assert_eq!((saved.edge_sprite_guid, saved.edge_sprite_path.as_str(), saved.edge_sprite_slice_id), (Some(meta.guid), "assets/previous.png", 99));

    assert_eq!(normalize_sprite_shape_references_for_save(&project.0, std::slice::from_mut(&mut record)).unwrap(), 2);
    let shape = record.sprite_shape_2d.as_mut().unwrap();
    assert_eq!((&*shape.fill_sprite_path, shape.fill_sprite_guid, shape.fill_sprite_slice_id), (moved, Some(meta.guid), 0));
    assert_eq!((&*shape.edge_sprite_path, shape.edge_sprite_guid, shape.edge_sprite_slice_id), (moved, Some(meta.guid), 7));
    shape.fill_sprite_slice_id = 7;
    shape.edge_sprite_slice_id = 0;
    assert_eq!(sprite_shape_reference_edges(&record).map(|edge| edge.field_path()).collect::<Vec<_>>(),
        ["edge_sprite", "fill_sprite_slice_id"]);
    assert_eq!(normalize_sprite_shape_references_for_save(&project.0, std::slice::from_mut(&mut record)).unwrap(), 0);

    let legacy = project.sprite("assets/legacy.png");
    fs::write(project.0.join("assets/legacy.png.meta"), format!("schema: 1\nguid: {}\nimporter: sprite\n", legacy.guid)).unwrap();
    let mut legacy_record = capture(SpriteShape2D { edge_sprite_path: "assets\\legacy.png".into(), ..Default::default() });
    assert_eq!(normalize_sprite_shape_references_for_save(&project.0, std::slice::from_mut(&mut legacy_record)).unwrap(), 1);
    let legacy_shape = legacy_record.sprite_shape_2d.unwrap();
    assert_eq!((legacy_shape.edge_sprite_guid, legacy_shape.edge_sprite_path.as_str()), (Some(legacy.guid), "assets/legacy.png"));

    let single = project.sprite("assets/single.png");
    project.image("assets/bare.png");
    project.sprite("assets/conflict.png");
    fs::write(project.0.join("assets/wrong.ron"), "()").unwrap();
    AssetMeta::for_path("assets/wrong.ron", ImporterKind::Scene).write(&project.0.join("assets/wrong.ron")).unwrap();
    let duplicate = project.sprite("assets/duplicate.png");
    // An orphan sidecar for a different importer still duplicates the identity.
    AssetMeta { importer: ImporterKind::Scene, ..duplicate.clone() }.write(&project.0.join("assets/orphan.ron")).unwrap();
    let corrupt_header = project.sprite("assets/bad-header.png");
    fs::write(project.0.join("assets/bad-header.png"), "invalid image").unwrap();
    project.image("assets/bad-sidecar.png");
    fs::write(project.0.join("assets/bad-sidecar.png.meta"), "invalid sidecar").unwrap();
    let bad_legacy = project.sprite("assets/bad-legacy.png");
    fs::write(project.0.join("assets/bad-legacy.png.meta"), format!("{{\n  \"guid\": \"{}\",\n", bad_legacy.guid)).unwrap();
    let legacy_texture = project.sprite("assets/legacy-texture.png");
    fs::write(project.0.join("assets/legacy-texture.png.meta"), format!("{{\n  \"guid\": \"{}\",\n  \"importer\": \"texture\"\n}}", legacy_texture.guid)).unwrap();
    let mut unresolved: Vec<_> = [
        (None, "assets\\missing.png", 0),
        (None, "assets\\bare.png", 0),
        (Some(meta.guid), "assets\\previous.png", 8),
        (Some(meta.guid), "assets\\previous.png", 9),
        (Some(single.guid), "assets\\single.png", 7),
        (Some(duplicate.guid), "assets\\duplicate.png", 0),
        (None, "assets\\duplicate.png", 0),
        (Some(corrupt_header.guid), "assets\\bad-header.png", 0),
        (None, "assets\\bad-sidecar.png", 0),
        (None, "assets\\bad-legacy.png", 0),
        (None, "assets\\legacy-texture.png", 0),
        (Some(meta.guid), "assets/../moved.png", 7),
        (Some(meta.guid), "assets\\conflict.png", 0),
        (Some(meta.guid), "assets\\wrong.ron", 0),
        (None, "assets\\wrong.ron", 0),
        (Some(AssetGuid::ZERO), "", 2),
        (Some(AssetGuid::ZERO), "", 0),
    ].into_iter().map(|(guid, path, slice_id)| capture(SpriteShape2D {
        fill_sprite_guid: guid, fill_sprite_path: path.into(), fill_sprite_slice_id: slice_id, ..Default::default()
    })).collect();
    let before = ron::to_string(&unresolved).unwrap();
    assert_eq!(normalize_sprite_shape_references_for_save(&project.0, &mut unresolved).unwrap(), 0);
    assert_eq!(ron::to_string(&unresolved).unwrap(), before);
    let [slice_only, empty] = &unresolved[unresolved.len() - 2..] else { unreachable!() };
    let edge = sprite_shape_reference_edges(slice_only).next().unwrap();
    assert_eq!((edge.authored_guid, edge.authored_slice_id), (None, 2));
    assert!(sprite_shape_reference_edges(empty).next().is_none());
}

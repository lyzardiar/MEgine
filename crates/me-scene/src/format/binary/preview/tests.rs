use super::*;
use crate::format::{capture_scene_snapshot, decode_scene_bin, encode_scene_bin};
use me_ecs::{LocalTransform, World};
use std::{cell::Cell, path::PathBuf};

#[test]
fn binary_preview_enforces_entity_byte_and_cancellation_budgets() {
    let mut world = World::new();
    for _ in 0..3 { world.spawn((LocalTransform::IDENTITY, UiImage::default())); }
    let scene = capture_scene_snapshot(&mut world, "Preview");
    let bytes = encode_scene_bin(&scene).unwrap();
    let mut shifted = vec![1u8];
    shifted.extend_from_slice(&bytes);
    let read = |bytes: &[u8]| read_binary_scene_preview(bytes, 3, || false);
    assert_eq!(read(&shifted[1..]).unwrap().len(), 3);
    assert!(read_binary_scene_preview(&bytes, 2, || false).is_err());
    assert!(read(&bytes[..bytes.len()-1]).is_err());
    assert!(read(&bytes[..7]).is_err());
    assert!(read(&vec![0; MAX_BYTES+1]).is_err());
    let count = Cell::new(0);
    assert!(read_binary_scene_preview(&bytes, 3, || {
        count.set(count.get()+1);
        count.get() == 3
    }).is_err());
    assert_eq!(count.get(), 3);
}

#[test]
#[ignore = "set ME_PREVIEW_ARCHIVES to original writer files separated as search paths"]
fn binary_preview_original_writers_match_scene_records() {
    let archives = std::env::var_os("ME_PREVIEW_ARCHIVES").unwrap();
    let paths: Vec<PathBuf> = std::env::split_paths(&archives).collect();
    assert!(!paths.is_empty());
    for path in paths {
        // Pass a paired .ron explicitly to compare the writer's original authored fields as well.
        let reference = path.extension().is_some_and(|ext| ext == "ron")
            .then(|| crate::format::load_scene_ron(&path).unwrap());
        let path = if reference.is_some() { path.with_extension("bin") } else { path };
        let bytes = std::fs::read(&path).unwrap();
        let scene = decode_scene_bin(&bytes).unwrap();
        if let Some(source) = reference {
            let inputs = |scene: &crate::format::SceneAsset| scene.entities.iter().filter_map(|row| {
                row.ui_input_field.as_ref().map(|field| (row.stable_id, field.clone()))
            }).collect::<std::collections::BTreeMap<_, _>>();
            let expected = inputs(&source);
            assert!(!expected.is_empty(), "provide a paired scene with an Input Field");
            assert_eq!(inputs(&scene), expected, "old writer lost an Input Field property");
            let saved = encode_scene_bin(&scene).unwrap();
            assert_eq!(inputs(&decode_scene_bin(&saved).unwrap()), expected);
            println!("Input Field source, archive and current re-save agree, input count={}", expected.len());
        }
        let rows = read_binary_scene_preview(&bytes, 384, || false).unwrap();
        assert_eq!(scene.entities.len(), rows.len());
        for (source, row) in scene.entities.iter().zip(&rows) {
            assert_eq!(source.stable_id, row.stable_id);
            assert_eq!(source.active, row.active);
            assert_eq!(source.parent_id, row.parent_id);
            assert_eq!(source.translation, row.translation);
            assert_eq!(source.scale, row.scale);
            assert_eq!(source.ui_image, row.ui_image);
            assert_eq!(source.mesh, row.mesh);
            assert_eq!(source.mesh_textures, row.mesh_textures);
        }
        println!("{} {:?} nodes={}", String::from_utf8_lossy(&bytes[..8]), path, rows.len());
    }
}

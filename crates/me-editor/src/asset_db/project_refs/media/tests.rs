use super::*;
use me_anim::{ClipRef, controller::OverrideLayer2D};
use me_asset::MaterialAsset;

#[derive(Debug, PartialEq, Eq)]
struct Edge {
    label: String,
    guid: Option<AssetGuid>,
    path: String,
    slice: u32,
}

fn scan(path: &str, bytes: &[u8]) -> (Result<(), String>, Vec<Edge>) {
    let mut edges = Vec::new();
    let result = visit(path, bytes, &mut |label, guid, path, slice| {
        edges.push(Edge { label: label.into(), guid, path: path.into(), slice });
    });
    (result, edges)
}

macro_rules! fixture {
    ($path:literal) => {{
        let (result, edges) = scan($path, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/", $path)));
        result.unwrap();
        edges
    }};
}

#[test]
fn saved_clips_report_sprite_and_image_anim_keys() {
    let edges = fixture!("animator-blend-tree-1d/Animations/A.anim2d.ron");
    assert_eq!(edges.len(), 2);
    assert_eq!(edges[0].label, "Slot 1 Sprite Frame, tick 0");
    assert_eq!(edges[1].label, "Slot 2 Image Frame, tick 0");
    assert!(edges.iter().all(|edge| edge.slice == 1 && edge.guid.is_some()
        && edge.path == "assets/animator-blend-tree-1d/Textures/BlendTreeFrames.png"));
}

#[test]
fn saved_controllers_report_fallback_children_center_and_override() {
    let one_d = fixture!("animator-blend-tree-1d/Animations/BlendTree.controller.ron");
    assert_eq!(one_d.len(), 5);
    assert!(one_d.iter().any(|edge| edge.path.ends_with("/B.anim2d.ron")));
    let directional = fixture!("animator-blend-tree-2d-directional/Animations/BlendTree.controller.ron");
    assert_eq!(directional.len(), 6);
    for clip in ["/Fallback.anim2d.ron", "/C.anim2d.ron", "/N.anim2d.ron"] {
        assert!(directional.iter().any(|edge| edge.path.ends_with(clip)));
    }

    let mut controller = AnimatorController::default();
    let mut overlay_state = controller.states[0].clone();
    overlay_state.motion_2d = Some(ClipRef { guid: AssetGuid::ZERO, path: "assets/Overlay.anim2d.ron".into() });
    controller.override_layer_2d = Some(OverrideLayer2D {
        default_state: overlay_state.name.clone(), states: vec![overlay_state], ..Default::default()
    });
    let encoded = ron::to_string(&controller).unwrap();
    let (result, edges) = scan("Actions.Controller.Ron", encoded.as_bytes());
    result.unwrap();
    assert_eq!(edges.len(), 1);
    assert!(edges[0].label.starts_with("Override Layer"));
    assert_eq!(edges[0].guid, None);
    assert_eq!(edges[0].path, "assets/Overlay.anim2d.ron");
}

#[test]
fn saved_tiles_report_frame_slices_neighbors_and_variant_bindings() {
    let animation = fixture!("tilemap-animated-tiles/Tiles/WaveLoop.tile.ron");
    assert_eq!(animation.iter().map(|edge| edge.slice).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert!(animation.iter().all(|edge| edge.path.ends_with("/AnimSwatches.png")));

    let rule = fixture!("tilemap-rule-tile-variant/assets/Tiles/PredicateSpecificV.ruletile.ron");
    assert_eq!(rule.len(), 3);
    assert_eq!(rule[1].label, "Rule 10 Sprite");
    assert_eq!(rule[1].slice, 2);
    assert_eq!(rule[2].label, "Rule 10 E neighbor");
    assert_eq!(rule[2].path, "assets/Tiles/V.ruletilevariant.ron");

    let variant = fixture!("tilemap-rule-tile-variant/assets/Tiles/V.ruletilevariant.ron");
    assert_eq!(variant[0].path, "assets/Tiles/A.ruletile.ron");
    assert_eq!(variant.iter().map(|edge| edge.slice).collect::<Vec<_>>(), [0, 4, 5, 6]);
}

#[test]
fn saved_atlas_preserves_explicit_slices_and_marks_folders_partial() {
    let fixture = fixture!("tilemap-rule-tile/RuleAtlas.spriteatlas.ron");
    assert_eq!(fixture.iter().map(|edge| edge.slice).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);

    let text = r#"(entries: [
        Folder(path: "assets/Sprites/Faces"),
        Sprite(guid: ((0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0)), path: "assets/Face.png", slice_id: 2),
    ])"#;
    let (result, edges) = scan("Faces.spriteatlas.ron", text.as_bytes());
    assert!(result.unwrap_err().contains("folder members"));
    assert_eq!(edges.len(), 2);
    assert_eq!(edges[0].label, "Atlas folder");
    assert_eq!(edges[0].path, "assets/Sprites/Faces");
    assert_eq!(edges[1].guid, None);
    assert_eq!(edges[1].slice, 2);
}

#[test]
fn saved_materials_distinguish_guid_and_path_only_sources() {
    let guid = AssetGuid::from_hash(b"normal");
    let document = format!(r#"(schema_version: 1, base_color: (1.0,1.0,1.0,1.0), metallic: 0.0, roughness: 0.5,
        details: Some((albedo: Some((path: "assets/Albedo.png", guid: None)),
                       normal: Some((path: "assets/OldNormal.png", guid: Some({}))),
                       normal_scale: 1.0, alpha_cutoff: 0.0, double_sided: false, transparent: false)))"#,
        ron::to_string(&guid).unwrap());
    let (result, edges) = scan("Paint.mat.ron", document.as_bytes());
    result.unwrap();
    assert_eq!(edges.len(), 2);
    assert_eq!(edges[0].guid, None);
    assert_eq!(edges[0].path, "assets/Albedo.png");
    assert_eq!(edges[1].guid, Some(guid));
    assert_eq!(edges[1].path, "assets/OldNormal.png");

    let typed = MaterialAsset { emissive_texture: Some(guid), surface_shader: Some("assets/Surface.wgsl".into()), ..Default::default() };
    let (result, edges) = scan("Paint.mmat.ron", typed.to_ron_pretty().unwrap().as_bytes());
    result.unwrap();
    assert_eq!(edges.len(), 2);
    assert_eq!(edges[0].guid, Some(guid));
    assert!(edges[0].path.is_empty());
    assert_eq!(edges[1].path, "assets/Surface.wgsl");
}

#[test]
fn saved_media_rejects_unknown_suffixes_and_incomplete_documents() {
    assert!(!supports("Example.mmat"));
    assert!(!supports("Example.anim2d.ron.meta"));
    assert!(supports("Example.RuleTileVariant.Ron"));
    for (path, text) in [
        ("Example.png", "(example: \"assets/Fake.png\")"),
        ("Example.controller.ron", "(broken"),
        ("Example.anim2d.ron", "(version: 99)"),
        ("Example.mat.ron", "(schema_version: 1, base_color: (1.0,1.0,1.0,1.0), metallic: 0.0, roughness: 0.5)"),
    ] {
        let (result, edges) = scan(path, text.as_bytes());
        assert!(result.is_err(), "{path}");
        assert!(edges.is_empty());
    }
}

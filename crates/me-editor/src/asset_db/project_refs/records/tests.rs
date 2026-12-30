use super::*;
use me_anim::controller::{AnimatorController, BlendTree1D, BlendTreeChild1D, OverrideLayer2D};

fn record(fields: &str) -> EntityRecord {
    ron::from_str(&format!(r#"(
        stable_id: 27, name: "Hero", tag: "assets/tag.png", parent_id: None,
        translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0),
        {fields}
    )"#)).unwrap()
}

type Edge = (String, Option<AssetGuid>, String, u32);

fn edges(record: &EntityRecord) -> Vec<Edge> {
    let mut rows = Vec::new();
    visit(std::slice::from_ref(record), &mut |label, guid, path, slice| {
        rows.push((label.strip_prefix("Hero #27 / ").unwrap().to_owned(), guid, path.to_owned(), slice));
    });
    rows
}

fn edge(label: &str, guid: Option<AssetGuid>, path: &str, slice: u32) -> Edge {
    (label.to_owned(), guid, path.to_owned(), slice)
}

#[test]
fn saved_record_models_materials_audio_prefabs_and_scripts_keep_authored_identity() {
    let mut owner = record(r#"
        prefab_link: Some((source: (path: "unit.prefab.ron"), instance_root_id: 27, source_entity_id: 7)),
        scripts: [(slot_id: 3, enabled: false, script_path: "unit.js", fields: [
            (name: "text", value: Str("assets/ignored.prefab")), (name: "target", value: EntityRef(Entity(7))),
            (name: "loot", value: AssetRef(guid: None, path: "loot.prefab.ron")),
            (name: "lootList", value: AssetList([(guid: None, path: ""), (guid: None, path: "loot.prefab.ron")])),
        ])],
        static_mesh_3d: Some((model_path: "crate.glb")),
        skinned_mesh_3d: Some((model_path: "hero.glb", clip_name: "assets/ignored.clip")),
        mesh_textures: Some((base: Some((path: "old-albedo.png")), normal: Some((path: "normal.png")))),
        collider_2d: Some(()), collider_2d_material_path: "old-ice.pmat2d.ron",
        tilemap_collider_2d: Some(()), tilemap_collider_2d_material_path: "dirt.pmat2d.ron",
        collider_material_3d: Some((path: "rock.pmat.ron")),
        audio_source: Some(()),
    "#);
    let guid = AssetGuid([3; 16]);
    owner.audio_source.as_mut().unwrap().clip = me_audio::AudioClipRef::Asset { guid, path: String::new() };
    owner.particle_system_3d = Some(Default::default());
    owner.particle_modules_3d = Some(me_vfx::SerializedParticleModules3D { mesh_guid: Some(guid), mesh_path: "old-particle.glb".into(), ..Default::default() });
    owner.mesh_textures.as_mut().unwrap().base.as_mut().unwrap().guid = Some(guid);
    owner.collider_2d.as_mut().unwrap().material = Some(guid);
    owner.tilemap_collider_2d.as_mut().unwrap().material = Some(AssetGuid::ZERO);
    let mut actual = edges(&owner);
    actual.sort();
    let mut expected = vec![
        edge("Prefab source", None, "unit.prefab.ron", 0), edge("Script #3", None, "unit.js", 0),
        edge("Script #3.loot", None, "loot.prefab.ron", 0), edge("Script #3.lootList[1]", None, "loot.prefab.ron", 0), edge("Static mesh", None, "crate.glb", 0),
        edge("Skinned mesh", None, "hero.glb", 0), edge("3D particle mesh", Some(guid), "old-particle.glb", 0), edge("Albedo", Some(guid), "old-albedo.png", 0),
        edge("Normal map", None, "normal.png", 0), edge("Collider 2D material", Some(guid), "old-ice.pmat2d.ron", 0),
        edge("Tilemap Collider 2D material", None, "dirt.pmat2d.ron", 0),
        edge("Collider 3D material", None, "rock.pmat.ron", 0), edge("Audio clip", Some(guid), "", 0),
    ];
    expected.sort();
    assert_eq!(actual, expected);
}

#[test]
fn saved_record_ui_slices_and_tile_palette_exclude_untyped_text_and_duplicate_cells() {
    let guid = AssetGuid([8; 16]);
    let mut owner = record(r#"
        active: false,
        camera_target_texture: Some((target_path: "screen.rendertexture")),
        ui_image: Some((sprite_path: "ui.png", sprite_slice_id: 2, render_texture_path: "screen.rendertexture")),
        ui_text: Some((text: "assets/not-a-binding.png", font: Some((path: "primary.ttf")),
            fallback_fonts: [(path: "fallback.ttf")],
            inline_sprite_bindings: [(key: "crown", sprite: (path: "ui.png", slice_id: 7))])),
        ui_raw_image: Some((texture: (path: "raw.png"))),
        ui_button: Some((sprites: (disabled: Some((path: "ui.png", slice_id: 9))))),
        ui_toggle: Some((on_sprites: (focused: Some((path: "ui.png", slice_id: 10))))),
        ui_dropdown: Some((options: [(text: "assets/not-an-image.png", sprite_path: "ui.png", sprite_slice_id: 11)])),
        audio_source: Some((clip: BuiltIn("assets/builtin.wav"))),
    "#);
    use me_scene::format::{SerializedTileCell, SerializedTileChunk, SerializedTileRef, SerializedTilemap};
    owner.tilemap = Some(SerializedTilemap {
        tiles: vec![SerializedTileRef { tile_guid: guid, tile_path: "grass.tile.ron".into() }],
        chunks: vec![SerializedTileChunk { coord: [0, 0], cells: (0..8).map(|index| SerializedTileCell { index, tile_index: 0 }).collect() }],
        ..Default::default()
    });
    let mut actual = edges(&owner);
    actual.sort();
    let mut expected = vec![
        edge("Camera target", None, "screen.rendertexture", 0), edge("Image", None, "ui.png", 2),
        edge("Image render texture", None, "screen.rendertexture", 0), edge("Raw image", None, "raw.png", 0),
        edge("Font", None, "primary.ttf", 0), edge("Fallback font [0]", None, "fallback.ttf", 0),
        edge("Inline sprite crown", None, "ui.png", 7), edge("Button disabled", None, "ui.png", 9),
        edge("Toggle on focus", None, "ui.png", 10), edge("Dropdown option [0]", None, "ui.png", 11),
        edge("Tilemap", Some(guid), "grass.tile.ron", 0),
    ];
    expected.sort();
    assert_eq!(actual, expected);
}

#[test]
fn saved_record_animator_visits_authored_layers_motion_and_blends() {
    let mut graph = AnimatorController::default();
    graph.states.truncate(1);
    let state = &mut graph.states[0];
    state.name = "Idle".into();
    state.motion = "assets/ignored.anim".into();
    let path_clip = |path: &str| ClipRef { guid: AssetGuid::ZERO, path: path.into() };
    state.motion_2d = Some(path_clip("base.anim"));
    state.blend_tree_1d = Some(BlendTree1D {
        parameter: "speed".into(), children: vec![BlendTreeChild1D { threshold: 0.0, clip: path_clip("walk.anim") }],
    });
    let mut overlay = state.clone();
    overlay.motion_2d = Some(path_clip("extra.anim"));
    overlay.blend_tree_1d = None;
    graph.override_layer_2d = Some(OverrideLayer2D { states: vec![overlay], ..Default::default() });
    let mut owner = record("");
    owner.animator_controller = Some(me_scene::format::SerializedAnimatorController::from(&graph));
    assert_eq!(edges(&owner), vec![
        edge("Animator [0] Idle / Motion", None, "base.anim", 0),
        edge("Animator [0] Idle / 1D child [0]", None, "walk.anim", 0),
        edge("Animator override [0] Idle / Motion", None, "extra.anim", 0),
    ]);
}

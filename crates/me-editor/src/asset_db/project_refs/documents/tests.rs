use super::*;
use me_scene::SCENE_SCHEMA_VERSION;

const LINKED: &str = r#"(
    stable_id:1, name:"Door", tag:"", parent_id:None,
    translation:(0.,0.,0.), rotation:(0.,0.,0.,1.), scale:(1.,1.,1.),
    prefab_link:Some((source:(path:"assets/Door.prefab.ron"), instance_root_id:1, source_entity_id:7)),
)"#;

#[test]
fn native_archives_and_nested_prefab_preserve_saved_source() {
    let ron = format!(r#"(schema_version:{SCENE_SCHEMA_VERSION},name:"House",entities:[{LINKED}])"#);
    let scene = format::decode_scene_ron(&ron).unwrap();
    let bin = format::encode_scene_bin(&scene).unwrap();
    for (path, bytes) in [
        ("House.mscene.ron", ron.as_bytes()),
        ("House.MSCENE.BIN", bin.as_slice()),
        ("House.prefab.ron", ron.as_bytes()),
    ] {
        assert!(supports(path));
        let mut count = 0;
        visit(path, bytes, &mut |label, guid, path, slice| {
            assert!(label.contains("Door"));
            assert_eq!((guid, path, slice), (None, "assets/Door.prefab.ron", 0));
            count += 1;
        }).unwrap();
        assert_eq!(count, 1);
    }
    assert!(visit("Bad.mscene.bin", &bin[..10], &mut |_, _, _, _| panic!()).is_err());
    assert!(!supports("House.prefab.ron.meta"));
    assert!(visit("Unknown.ron", ron.as_bytes(), &mut |_, _, _, _| panic!()).is_err());
}

#[test]
fn binary_scan_limit_only_applies_to_early_layouts() {
    const LIMIT: usize = 4 * 1024 * 1024;
    let mut bytes = vec![0xff; LIMIT + 8];
    // Invalid payloads must reach the decoder unless the legacy scan limit applies.
    let limited = |data: &[u8]| {
        let error = visit("Large.mscene.bin", data, &mut |_, _, _, _| panic!()).unwrap_err();
        error == "Legacy binary scene exceeds 4 MiB scan limit"
    };
    for header in [b"no magic", b"MSCENE03", b"MSCENE09"] {
        bytes[..8].copy_from_slice(header);
        assert!(!limited(&bytes[..LIMIT]), "{header:?}");
        assert!(limited(&bytes), "{header:?}");
    }
    for header in [b"MSCENE10", b"MSCENE99", b"MSCEN100", b"MSCEN101", me_scene::format::SCENE_BIN_MAGIC] {
        bytes[..8].copy_from_slice(header);
        assert!(!limited(&bytes), "{header:?}");
    }
}

#[test]
fn invalid_member_marks_scan_partial_and_keeps_readable_links() {
    let ron = format!(r#"(schema_version:{SCENE_SCHEMA_VERSION},name:"House",entities:[(bad:1),{LINKED}])"#);
    let mut paths = Vec::new();
    assert!(visit("House.mscene.ron", ron.as_bytes(), &mut |_, _, path, _| paths.push(path.to_owned())).is_err());
    assert_eq!(paths, ["assets/Door.prefab.ron"]);
}

#[test]
fn variant_reports_base_and_slice_even_when_another_override_is_invalid() {
    for (op, valid) in [(r#"Set("Hero")"#, true), ("Set(123)", false)] {
        let text = format!(r#"(schema_version:{SCENE_SCHEMA_VERSION},name:"Red",
            base:(path:"assets/Base.prefab.ron"),patches:[(source_entity_id:1,fields:[
                (key:"name",op:{op}),
                (key:"sprite.sprite",op:Set((None,"assets/Red.png",7))),
            ])])"#);
        let mut refs = Vec::new();
        let result = visit("Red.prefab.ron", text.as_bytes(), &mut |_, _, path, slice| refs.push((path.to_owned(), slice)));
        assert_eq!(result.is_ok(), valid, "{result:?}");
        assert_eq!(refs, [("assets/Base.prefab.ron".to_owned(), 0), ("assets/Red.png".to_owned(), 7)]);
    }
}

#[test]
fn legacy_scene_uses_pack_root_and_ignores_unrelated_strings() {
    let json = br#"{"world":{"entities":[{"name":"assets/Fake.png","active":false,"components":{
        "MeshRenderer":{"mesh":"Assets/Models/House.glb","material":"assets\\Materials\\Oak.mmat"},
        "EnvironmentLight":{"texture":"Sky.hdr"},"Unrelated":{"texture":"noise.png"}
    }}]}}"#;
    let mut paths = Vec::new();
    visit("assets/Pack/scenes/Main.mscene", json, &mut |_, _, path, _| paths.push(path.to_owned())).unwrap();
    assert_eq!(paths, ["assets/Pack/Models/House.glb", "assets/Pack/Materials/Oak.mmat", "assets/Pack/Sky.hdr"]);
}

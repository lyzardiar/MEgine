use super::*;
use crate::project_panel::{document_previews, tests::stage};
use serde_json::{Value, json};
use std::path::PathBuf;

fn layout(root: &Path) -> (PathBuf, PathBuf) {
    let pack = root.join("assets/pack");
    fs::create_dir_all(pack.join("Materials")).unwrap();
    fs::create_dir_all(pack.join("Textures")).unwrap();
    (pack.join("Materials/sample.mmat"), pack.join("Textures"))
}

fn texture(path: &Path, color: [u8; 4]) {
    RgbaImage::from_pixel(4, 4, Rgba(color)).save(path).unwrap();
}

fn material() -> Value {
    json!({
        "version": 10, "shader":"unlit", "base_color":[1,1,1,1],
        "metallic":0, "roughness":1, "base_color_texture":"Assets/Textures/base.png"
    })
}

#[test]
fn mmat_basalt_pack_uses_real_maps_in_project_and_flat_mounts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pack = root.join("assets/abyssal-garden");
    let path = pack.join("Materials/basalt_arch_rock_pbr.mmat");
    let (image, deps) = document_previews::decode(&root, &path, 64, || false);
    let image = image.unwrap();
    assert!(!deps.changed(&root));
    assert_eq!(image[(0, 0)][3], 0);
    assert_eq!(image[(32, 30)][3], 255);
    assert_eq!(image, document_previews::decode(&pack, &path, 64, || false).0.unwrap());
    let surface = read_surface(&path).unwrap();
    assert_eq!(surface.mapping.as_ref().unwrap().normal_scale, 0.86);
    assert_ne!(image, sphere(&surface, 64));
    // No project context means no safe package lookup.
    assert!(decode(&path, 64).is_none());
}

#[test]
fn mmat_missing_replaced_and_invalid_sidecar_dependencies_refresh() {
    let dir = stage();
    let root = dir.path();
    let (path, textures) = layout(root);
    let base = textures.join("base.png");
    let sidecar = me_asset::AssetMeta::sidecar_path(&base);
    fs::write(&path, material().to_string()).unwrap();
    // A similarly named texture at the project root is not the package map.
    fs::create_dir(root.join("assets/Textures")).unwrap();
    texture(&root.join("assets/Textures/base.png"), [0, 0, 255, 255]);
    let render = || document_previews::decode(root, &path, 32, || false);
    let (missing, deps) = render();
    assert!(missing.is_none() && !deps.changed(root));
    texture(&base, [255, 0, 0, 255]);
    assert!(deps.changed(root));
    let (first, deps) = render();
    assert_eq!(first.unwrap()[(16, 15)].0, [241, 38, 38, 255]);
    assert!(!deps.changed(root));
    texture(&base, [0, 255, 0, 255]);
    assert!(deps.changed(root));
    let (second, deps) = render();
    assert_eq!(second.unwrap()[(16, 15)].0, [38, 241, 38, 255]);
    for bad in [
        r#"{"schemaVersion":1,"importer":"texture","guid":"00000000-0000-0000-0000-000000000000"}"#,
        r#"{"schemaVersion":1,"importer":"audio","guid":"533208b6-df7d-54e2-962c-c5f2b1c8ff77"}"#,
        r#"{"schemaVersion":2,"importer":"texture","guid":"533208b6-df7d-54e2-962c-c5f2b1c8ff77"}"#,
        "not a sidecar",
    ] {
        fs::write(&sidecar, bad).unwrap();
        assert!(deps.changed(root) && render().0.is_none());
    }
    let failed = render().1;
    me_asset::AssetMeta::for_path("assets/pack/Textures/base.png", me_asset::ImporterKind::TextureColor)
        .write(&base).unwrap();
    assert!(failed.changed(root) && render().0.is_some());
}

#[test]
fn mmat_orm_normal_emission_and_alpha_affect_the_sphere() {
    let dir = stage();
    let root = dir.path();
    let (path, textures) = layout(root);
    let base = textures.join("base.png");
    let normal = textures.join("normal.png");
    let orm = textures.join("orm.png");
    let emit = textures.join("emit.png");
    texture(&base, [0, 0, 0, 64]);
    texture(&normal, [220, 128, 190, 255]);
    texture(&orm, [255; 4]);
    texture(&emit, [128, 0, 0, 255]);
    let mut mat = material();
    mat["normal_texture"] = json!("Textures/normal.png");
    mat["metallic_roughness_texture"] = json!(r"assets\Textures\orm.png");
    mat["emissive_texture"] = json!("Assets/Textures/emit.png");
    mat["emissive"] = json!([1,1,1]);
    mat["surface"] = json!("blend");
    let render = |value: &Value| {
        fs::write(&path, value.to_string()).unwrap();
        document_previews::decode(root, &path, 48, || false).0.unwrap()
    };
    let center = (24, 22);
    let pixel = render(&mat)[center];
    assert_eq!(pixel.0, [127, 0, 0, 64]);
    mat["surface"] = json!("mask");
    assert_eq!(render(&mat)[center][3], 0);
    mat["surface"] = json!("opaque");
    mat["shader"] = json!("pbr");
    mat["metallic"] = json!(0.7);
    mat["normal_scale"] = json!(0.0);
    texture(&base, [200, 160, 80, 64]);
    let white = render(&mat);
    assert_eq!(white[center][3], 255);
    for color in [[0,255,255,255], [255,0,255,255], [255,255,0,255]] {
        texture(&orm, color);
        assert_ne!(white, render(&mat));
    }
    texture(&orm, [255; 4]);
    mat["normal_scale"] = json!(1.0);
    assert_ne!(white, render(&mat));
    fs::remove_file(&emit).unwrap();
    assert!(document_previews::decode(root, &path, 48, || false).0.is_none());
}

#[test]
fn mmat_rejects_escapes_unknown_channels_and_over_budget_images() {
    let dir = stage();
    let root = dir.path();
    let (path, textures) = layout(root);
    let base = textures.join("base.png");
    texture(&base, [255; 4]);
    texture(&root.join("assets/outside.png"), [255; 4]);
    let rejects = |value: Value| {
        fs::write(&path, value.to_string()).unwrap();
        assert!(document_previews::decode(root, &path, 32, || false).0.is_none(), "{value}");
    };
    let absolute = base.to_string_lossy();
    for raw in ["Assets/../outside.png", r"Assets\..\outside.png", "Textures/../Textures/base.png",
        "data:image/png;base64,AA==", "https://host/base.png", "/Textures/base.png",
        "Assets/C:/base.png", "Assets//Textures/base.png", "Assets/Textures/base.png:alt.png", absolute.as_ref()] {
        let mut mat = material();
        mat["base_color_texture"] = json!(raw);
        rejects(mat);
    }
    for (key, value) in [("version", json!(11)), ("shader", json!("custom")), ("normal_scale", json!(-1)),
        ("detail_texture", json!("Assets/Textures/base.png")), ("normal_texture", json!({"guid":"bad"}))] {
        let mut mat = material();
        mat[key] = value;
        rejects(mat);
    }
    let mut unknown = material();
    unknown.as_object_mut().unwrap().remove("base_color_texture");
    unknown["custom_texture"] = json!("Assets/Textures/base.png");
    rejects(unknown);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("assets/outside.png"), textures.join("link.png")).unwrap();
        let mut mat = material();
        mat["base_color_texture"] = json!("Assets/Textures/link.png");
        rejects(mat);
    }
    RgbaImage::new(2049, 1).save(&base).unwrap();
    rejects(material());
    fs::write(&base, "not a PNG").unwrap();
    rejects(material());
}

#[test]
fn mmat_stops_between_channels_and_limits_the_output_edge() {
    let dir = stage();
    let root = dir.path();
    let (path, textures) = layout(root);
    texture(&textures.join("base.png"), [255; 4]);
    let mut mat = material();
    mat["normal_texture"] = json!("Textures/normal.png");
    fs::write(&path, mat.to_string()).unwrap();
    let mut deps = document_previews::Dependencies::default();
    let mut assets = Assets::new(root, &mut deps).unwrap();
    let checks = std::cell::Cell::new(0);
    assert!(decode_mapped_cached(None, &mut assets, &path, 64, &|| {
        checks.set(checks.get() + 1);
        checks.get() >= 3
    }).is_none());
    texture(&textures.join("normal.png"), [128, 128, 255, 255]);
    assert!(!deps.changed(root), "cancelled request should not have observed the normal");
    let image = document_previews::decode(root, &path, u32::MAX, || false).0.unwrap();
    assert_eq!(image.dimensions(), (MAX_EDGE, MAX_EDGE));
}

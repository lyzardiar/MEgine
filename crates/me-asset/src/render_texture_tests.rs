use super::*;
use me_platform::MemoryMount;

const PATH: &str = "assets/Targets/View.rendertexture.ron";
const OLD: &str = "assets/Old.rendertexture.ron";
const OTHER: &str = "assets/Other.rendertexture.ron";
const GOOD: &str = r#"(schema_version:1, name:" View ", width:256, height:512)"#;

fn put(mount: &MemoryMount, path: &str, guid: AssetGuid, importer: ImporterKind, body: &str) {
    let meta = AssetMeta { guid, ..AssetMeta::for_path(path, importer) };
    mount.insert(path, body.as_bytes().to_vec()).unwrap();
    mount.insert(&format!("{path}.meta"), ron::to_string(&meta).unwrap().into_bytes()).unwrap();
}

#[test]
fn render_texture_identity_precedence_and_recovery() {
    let root = Arc::new(MemoryMount::new());
    let mut vfs = Vfs::new();
    vfs.mount(0, root.clone());
    let guid = AssetGuid::from_hash(b"original");
    let other = AssetGuid::from_hash(b"other");
    put(&root, PATH, guid, ImporterKind::RenderTexture, GOOD);
    put(&root, OLD, other, ImporterKind::RenderTexture, &GOOD.replace(" View ", "Replacement"));
    let scan = || RenderTextureAssetIndex::from_mounted_vfs(&vfs).unwrap();
    let index = scan();

    assert!(index.resolve(Some(AssetGuid::ZERO), " ").unwrap().is_none());
    for path in ["/Escape.rendertexture.ron", "C:drive.rendertexture.ron", "assets/../Escape.rendertexture.ron",
        "assets/.hidden/Escape.rendertexture.ron", "assets/Sprite.png"] {
        assert!(matches!(index.resolve(Some(guid), path), Err(RenderTextureError::OutOfBoundsRenderTexturePath(_))));
    }
    assert_eq!(index.resolve(Some(guid), OLD).unwrap().unwrap().path, PATH);
    assert_eq!(index.resolve(None, r"assets\Targets\View.rendertexture.ron").unwrap().unwrap().reference().guid, Some(guid));
    assert_eq!(index.resolve_identifier("View").unwrap().descriptor.name, "View");
    assert_eq!(index.resolve_identifier(&guid.to_string()).unwrap().descriptor.filter_mode, SpriteFilterMode::Linear);
    assert!(index.resolve_identifier(PATH).unwrap().descriptor.has_depth);
    assert!(matches!(index.resolve(Some(AssetGuid::from_hash(b"absent")), OLD), Err(RenderTextureError::IdentityConflict { actual, .. }) if actual == other));
    assert!(matches!(index.resolve(None, OTHER), Err(RenderTextureError::MissingRenderTexture(_))));

    put(&root, PATH, guid, ImporterKind::RenderTexture, &GOOD.replace("256", "0"));
    assert!(matches!(scan().resolve(Some(guid), OLD), Err(RenderTextureError::InvalidRenderTextureSize { .. })));
    put(&root, PATH, guid, ImporterKind::RenderTexture, GOOD);
    put(&root, OTHER, guid, ImporterKind::Raw, GOOD);
    assert!(matches!(scan().resolve(Some(guid), OLD), Err(RenderTextureError::DuplicateGuid(actual)) if actual == guid));
    put(&root, OTHER, AssetGuid::from_hash(b"third"), ImporterKind::Raw, GOOD);
    assert!(matches!(scan().resolve(None, OTHER), Err(RenderTextureError::InvalidRenderTextureSidecar(_))));
    put(&root, OTHER, AssetGuid::from_hash(b"third"), ImporterKind::RenderTexture, GOOD);
    let index = scan();
    assert!(matches!(index.resolve(Some(guid), OLD), Err(RenderTextureError::DuplicateRenderTextureName(_))));
    assert!(matches!(index.resolve_identifier("View"), Err(RenderTextureError::DuplicateRenderTextureName(_))));
    assert_eq!(index.validate_all().count(), 2);
}

#[test]
fn render_texture_rejects_oversize_unknown_fields_and_missing_sidecar() {
    let root = Arc::new(MemoryMount::new());
    let mut vfs = Vfs::new();
    vfs.mount(0, root.clone());
    root.insert(PATH, GOOD.as_bytes().to_vec()).unwrap();
    let scan = || RenderTextureAssetIndex::from_mounted_vfs(&vfs).unwrap();
    assert!(matches!(scan().resolve(None, PATH), Err(RenderTextureError::InvalidRenderTextureSidecar(_))));
    let guid = AssetGuid::from_hash(b"valid");
    for invalid in [format!("{GOOD}{}", " ".repeat(MAX_METADATA_BYTES)), GOOD.replace("height:", "unknown:")] {
        put(&root, PATH, guid, ImporterKind::RenderTexture, &invalid);
        assert!(matches!(scan().resolve(None, PATH), Err(RenderTextureError::InvalidRenderTexture(_))));
    }
}

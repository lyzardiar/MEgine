use super::*;
use me_platform::MemoryMount;
use std::time::{Duration, Instant};

fn fixture() -> (me_project::StagingDir, AssetServer) {
    me_jobs::init_task_pools(me_jobs::TaskPoolConfig::default());
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let cache = CookCache::new(stage.path().join("cache"), 1 << 20).unwrap();
    let mount = Arc::new(MemoryMount::new());
    mount.insert("data/file.bin", vec![1, 2, 3]).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    (stage, AssetServer::new(Arc::new(vfs), Arc::new(cache)))
}

fn drain_jobs(server: &mut AssetServer) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.pending_jobs != 0 {
        server.drain_completed();
        assert!(Instant::now() < deadline, "asset jobs did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn async_bytes_share_a_slot_and_release_after_the_last_lease() {
    let (_stage, mut server) = fixture();
    let first = server.load_bytes_async("data/file.bin");
    let second = server.load_bytes_async("data\\./file.bin");
    let third = first.clone();
    let handle = first.handle();
    assert_eq!(second.handle(), handle);
    assert_eq!(server.stats(), AssetServerStats { slots: 1, live_leases: 3, pending_slots: 1, pending_jobs: 1, ..Default::default() });

    drain_jobs(&mut server);
    let Some(LoadedAsset::Bytes(payload)) = &server.get(handle).unwrap().payload else { panic!("expected raw bytes"); };
    assert_eq!(&**payload, &[1, 2, 3]);
    assert_eq!(server.stats().resident_payload_bytes, 3);
    assert!(matches!(server.take_events().as_slice(), [AssetEvent::Loaded(h)] if *h == handle));

    drop((first, second));
    assert_eq!(server.stats().live_leases, 1);
    assert_eq!(server.collect_unused(), 0);
    drop(third);
    assert_eq!(server.collect_unused(), 1);
    assert!(server.get(handle).is_none());
    assert_eq!(server.stats(), AssetServerStats::default());
}

#[test]
fn encoded_kind_and_color_space_use_distinct_slots_and_pins_survive_collection() {
    let (_stage, mut server) = fixture();
    let path = "data/mixed";
    let texture = |format| LoadedAsset::Texture(Arc::new(CookedTexture { width: 1, height: 1, format, mips: Vec::new(), data: vec![0; 4] }));
    let color = server.insert_ready(path, texture(CookedTextureFormat::Bc7RgbaSrgb));
    let linear = server.lease_ready(path, texture(CookedTextureFormat::Bc7RgbaUnorm));
    let pixels = Arc::<[u8]>::from([1, 2, 3]);
    let raw = server.lease_ready(path, LoadedAsset::Bytes(pixels.clone()));
    let alias = server.lease_ready("data/alias", LoadedAsset::Bytes(pixels));
    assert_ne!(color, linear.handle());
    assert_ne!(color, raw.handle());
    assert_ne!(linear.handle(), raw.handle());
    assert_eq!(server.load_texture_async(path, true), color);
    assert_eq!(server.lease_texture_async(path, false).handle(), linear.handle());
    assert_eq!(server.load_bytes_async(path).handle(), raw.handle());
    assert_eq!(server.stats(), AssetServerStats { slots: 4, resident_slots: 4, pinned_slots: 1, live_leases: 3, resident_payload_bytes: 11, ..Default::default() });

    let linear_handle = linear.handle();
    drop((linear, raw, alias));
    assert_eq!(server.collect_unused(), 3);
    assert_eq!(server.state(linear_handle), None);
    assert_eq!(server.state(color), Some(AssetState::Ready));
    assert_eq!(server.stats().resident_payload_bytes, 4);
    assert!(matches!(server.take_events().as_slice(), [AssetEvent::Loaded(h)] if *h == color));
}

#[test]
fn async_jobs_cannot_publish_into_reclaimed_or_replaced_slots() {
    let (_stage, mut server) = fixture();
    let path = "data/file.bin";
    let key = AssetKey::File(path.into(), AssetKind::Bytes);
    let first = server.load_bytes_async(path);
    let old = first.handle();
    drop(first);
    assert_eq!(server.collect_unused(), 1);
    assert_eq!(server.stats().pending_slots, 0);
    assert_eq!(server.stats().pending_jobs, 1);

    let second = server.load_bytes_async(path);
    assert_ne!(second.handle(), old);
    let published = server.lease_ready(path, LoadedAsset::Bytes(Arc::from([7, 8])));
    assert_eq!(second.handle(), published.handle());
    assert_eq!(server.stats().pending_slots, 0);
    assert_eq!(server.stats().pending_jobs, 2);

    drain_jobs(&mut server);
    assert_eq!(server.state(old), None);
    assert_eq!(server.ready.entries.get(&key).unwrap().job, None);
    let Some(LoadedAsset::Bytes(bytes)) = &server.get(published.handle()).unwrap().payload else { panic!("expected replacement bytes"); };
    assert_eq!(&**bytes, &[7, 8]);
    assert!(matches!(server.take_events().as_slice(), [AssetEvent::Modified(h)] if *h == published.handle()));
}

#[cfg(all(feature = "image-png", feature = "ron-format"))]
#[test]
fn texture_import_reload_rejects_old_jobs_and_clears_resident_pixels() {
    use crate::{AssetMeta, TextureImportSettings};
    use image::ImageEncoder;

    let (_stage, mut server) = fixture();
    let path = "assets/brick_orm.png";
    let mut pixels = Vec::new();
    image::codecs::png::PngEncoder::new(&mut pixels).write_image(&[120; 64 * 32 * 4], 64, 32, image::ExtendedColorType::Rgba8).unwrap();
    let mount = Arc::new(MemoryMount::new());
    mount.insert(path, pixels).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    server.vfs = Arc::new(vfs);

    let lease = server.lease_texture_async(path, true);
    let handle = lease.handle();
    drain_jobs(&mut server);
    let old = server.get(handle).unwrap().payload.clone().unwrap();
    assert!(matches!(&old, LoadedAsset::Texture(texture) if texture.format == CookedTextureFormat::Bc7RgbaSrgb));
    server.take_events();
    server.reload_texture(path);
    let key = AssetKey::File(path.into(), AssetKind::Texture(true));
    let job = server.ready.entries.get(&key).unwrap().job.unwrap();

    let mut meta = AssetMeta::for_path(path, ImporterKind::TextureColor);
    meta.texture = TextureImportSettings { srgb: false, normal_map: false, generate_mips: false, max_size: 32, ..Default::default() };
    mount.insert(&format!("{path}.meta"), meta.encode_bin().unwrap()).unwrap();
    server.reload_texture(path);
    server.ready.publish_completion(Completion { key, job, outcome: Ok(old) });
    assert_eq!(server.state(handle), Some(AssetState::Loading));
    assert!(server.get(handle).unwrap().payload.is_none());
    drain_jobs(&mut server);
    let Some(LoadedAsset::Texture(texture)) = &server.get(handle).unwrap().payload else { panic!("expected imported texture"); };
    assert_eq!((texture.width, texture.height, texture.format, texture.mips.len()), (32, 16, CookedTextureFormat::Bc7RgbaUnorm, 1));
    assert!(matches!(server.take_events().as_slice(), [AssetEvent::Modified(h)] if *h == handle));
    for (desktop_format, expected) in [(crate::DesktopTextureFormat::Rgba8, CookedTextureFormat::Rgba8Unorm), (crate::DesktopTextureFormat::Auto, CookedTextureFormat::Bc7RgbaUnorm)] {
        meta.texture.desktop_format = desktop_format;
        mount.insert(&format!("{path}.meta"), meta.encode_bin().unwrap()).unwrap();
        server.reload_texture(path);
        drain_jobs(&mut server);
        let Some(LoadedAsset::Texture(texture)) = &server.get(handle).unwrap().payload else { panic!("missing reloaded texture"); };
        assert_eq!((texture.format, texture.mips.len()), (expected, 1));
        assert!(matches!(server.take_events().as_slice(), [AssetEvent::Modified(h)] if *h == handle));
    }
}

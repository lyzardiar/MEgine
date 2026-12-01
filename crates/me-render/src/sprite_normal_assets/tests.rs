use super::*;
use crate::{CanvasOverlay, ExtractedScene, FrameTarget};
use crate::sprite_assets::SpriteReference;
use image::{Rgba, RgbaImage};
use me_asset::{ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteFilterMode, SpriteMode, bake_sprite_atlases};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedQuad, QuadFilter};
use std::fs;

const ALBEDO: &str = "assets/Albedo/a.png";
const NORMAL: &str = "assets/Normal/n.png";
const FILLER: &str = "assets/Albedo/filler.png";
const ATLAS: &str = "assets/pair.spriteatlas.ron";
const SOURCE_SIZE: [u32; 2] = [16, 8];
const REGION: [u32; 4] = [3, 2, 4, 3];
const SIDE: u32 = 16;

struct Fixture {
    path: PathBuf,
    albedo: AssetMeta,
    normal: AssetMeta,
    filler: AssetMeta,
    atlas: AssetMeta,
    slices: [u32; 2],
}

impl Fixture {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = root.join(format!("sprite-normal-assets-{}-{nonce}", std::process::id()));
        fs::create_dir_all(path.join("assets/Albedo")).unwrap();
        fs::create_dir_all(path.join("assets/Normal")).unwrap();

        let mut albedo = AssetMeta::for_path(ALBEDO, ImporterKind::Sprite);
        albedo.sprite.mode = SpriteMode::Multiple;
        let slices = [albedo.sprite.add_slice("First".into(), REGION).unwrap(), albedo.sprite.add_slice("Second".into(), [8, 1, 3, 3]).unwrap()];
        let mut normal = AssetMeta::for_path(NORMAL, ImporterKind::Sprite);
        normal.sprite.srgb = false;
        normal.sprite.filter_mode = SpriteFilterMode::Nearest;
        let filler = AssetMeta::for_path(FILLER, ImporterKind::Sprite);
        let atlas = AssetMeta::for_path(ATLAS, ImporterKind::SpriteAtlas);
        albedo.sprite.normal_map_guid = Some(normal.guid);
        albedo.sprite.normal_map_path = NORMAL.into();
        RgbaImage::from_pixel(SOURCE_SIZE[0], SOURCE_SIZE[1], Rgba([255; 4])).save(path.join(ALBEDO)).unwrap();
        RgbaImage::from_pixel(23, 27, Rgba([255; 4])).save(path.join(FILLER)).unwrap();
        albedo.write(&path.join(ALBEDO)).unwrap();
        normal.write(&path.join(NORMAL)).unwrap();
        filler.write(&path.join(FILLER)).unwrap();
        let fixture = Self { path, albedo, normal, filler, atlas, slices };
        fixture.write_normal(NORMAL, SOURCE_SIZE);
        fixture
    }

    fn write_normal(&self, path: &str, size: [u32; 2]) {
        RgbaImage::from_fn(size[0], size[1], |x, y| Rgba(match (x, y) {
            (3..=4, 2..=4) => [128, 0, 255, 255],
            (5..=6, 2..=4) => [64, 0, 128, 255],
            _ => [0, 255, 0, 255],
        })).save(self.path.join(path)).unwrap();
    }

    fn key(&self, slice: usize) -> SpriteKey { SpriteKey { guid: self.albedo.guid, slice_id: self.slices[slice] } }

    fn reference(&self, slice: usize) -> SpriteReference {
        SpriteReference { guid: Some(self.albedo.guid), path: ALBEDO.into(), slice_id: self.slices[slice] }
    }

    fn bake(&self, albedo_packed: bool, normal_packed: bool, padding_px: u32) {
        let mut entries = vec![SpriteAtlasEntry::Sprite { guid: self.filler.guid, path: FILLER.into(), slice_id: 0 }];
        if albedo_packed { entries.push(SpriteAtlasEntry::Sprite { guid: self.albedo.guid, path: ALBEDO.into(), slice_id: self.slices[0] }); }
        if normal_packed { entries.push(SpriteAtlasEntry::Folder { path: "assets/Normal".into() }); }
        let path = self.path.join(ATLAS);
        SpriteAtlas { padding_px, entries, ..SpriteAtlas::default() }.write(&path).unwrap();
        self.atlas.write(&path).unwrap();
        bake_sprite_atlases(&self.path, false).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.path); }
}

fn renderer() -> (SceneRenderer, OffscreenCaptureTarget) {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, SIDE, SIDE);
    (SceneRenderer::new(gpu, target.format), target)
}

fn assert_sample_bounds(texture: SpriteTexture) {
    let [x, y, w, h] = texture.rect_px.map(|v| v as f32);
    let [width, height] = texture.texture_size.map(|v| v as f32);
    assert_eq!(texture.uv_for_source([1.0, 1.0, w, h]), [(x + 1.0) / width, (y + 1.0) / height, (x + w) / width, (y + h) / height]);
    assert_eq!(texture.uv_clamp(texture.source_rect()), [(x + 0.5) / width, (y + 0.5) / height, (x + w - 0.5) / width, (y + h - 0.5) / height]);
}

fn assert_nearest_readback(renderer: &mut SceneRenderer, target: &OffscreenCaptureTarget, texture: SpriteTexture) {
    // Crop the first local texel separately from the integer texture base. The bright green
    // neighboring texels expose a wrong atlas/source base or a sample outside the slice.
    let source = [1.0, 0.0, 4.0, 3.0];
    let quad = OrderedQuad::sprite([0.0, 0.0, SIDE as f32, SIDE as f32], texture.uv_for_source(source), [1.0; 4], texture.texture, texture.filter, None);
    let quads = [texture.isolate_sampling(quad, source, texture.source_rect())];
    renderer.render_frame(&ExtractedScene::default(), FrameTarget { color: &target.view, depth: None, size: [SIDE; 2], format: target.format },
        CanvasOverlay { quads: &quads, glyph_atlas: None });
    let bytes = target.readback_rgba8(&renderer.gpu).unwrap();
    for ([x, y], expected) in [([1, 0], [188, 0, 255, 255]), ([1, 15], [188, 0, 255, 255]), ([15, 0], [137, 0, 188, 255]), ([15, 15], [137, 0, 188, 255])] {
        let at = ((y * SIDE + x) * 4) as usize;
        assert!(bytes[at..at + 4].iter().zip(expected).all(|(&actual, expected)| actual.abs_diff(expected) <= 1),
            "normal slot {} rect {:?} pixel {x},{y}: {:?}", texture.texture, texture.rect_px, &bytes[at..at + 4]);
    }
}

#[test]
fn sprite_normal_samples_all_residency_combinations() {
    let fixture = Fixture::new();
    let (mut renderer, target) = renderer();
    let mut assets = SpriteAssets::open(&fixture.path).unwrap();
    for (albedo_packed, normal_packed) in [(false, false), (true, false), (false, true), (true, true)] {
        fixture.bake(albedo_packed, normal_packed, 2);
        assets.refresh().unwrap();
        let (albedo, albedo_sampling) = assets.resolve_with_sampling(&mut renderer, &fixture.reference(0)).unwrap();
        let (normal, normal_sampling) = assets.resolve_normal(&mut renderer, albedo.key).unwrap();
        let status = assets.normal_status(albedo.key).unwrap();
        assert_eq!(status.normal_guid, Some(fixture.normal.guid));
        assert_eq!(status.normal_path, NORMAL);
        assert_eq!(status.importer_path, ALBEDO);
        assert_eq!(status.sampling.as_ref(), Some(&normal_sampling));
        assert_eq!(status.tone(), SpriteNormalTone::Ok);
        assert_eq!(status.state, if normal_packed { SpriteNormalState::AtlasLinearPage } else { SpriteNormalState::ScatterLinear });
        assert_eq!(matches!(albedo_sampling, SpriteSampling::Atlas(_)), albedo_packed);
        assert_eq!(matches!(normal_sampling, SpriteSampling::Atlas(_)), normal_packed);
        assert_ne!(albedo.texture.texture, normal.texture);
        if let (SpriteSampling::Atlas(color_page), SpriteSampling::Atlas(normal_page)) = (&albedo_sampling, &normal_sampling) {
            assert_eq!(color_page.guid, normal_page.guid);
            assert_ne!(color_page.page, normal_page.page);
            assert_ne!(albedo.texture.texture_size, normal.texture_size);
            assert_ne!(albedo.texture.rect_px[..2], normal.rect_px[..2]);
        }
        if normal_packed {
            assert_ne!(normal.rect_px[..2], REGION[..2]);
            assert!(status.atlas_page_path.as_ref().unwrap().is_file());
            let index = SpriteAssetIndex::scan(&fixture.path).unwrap();
            let catalog = SpriteAtlasCatalog::open(&fixture.path, &index).unwrap();
            let (manifest, entry) = catalog.lookup(SpriteKey { guid: fixture.normal.guid, slice_id: fixture.slices[0] }).unwrap();
            assert!(!manifest.pages[entry.page_index as usize].srgb);
            assert_eq!(normal.rect_px, entry.content_rect_px);
        } else {
            assert_eq!(normal.rect_px, REGION);
            assert_eq!(normal.texture_size, SOURCE_SIZE);
        }
        assert_eq!(normal.size(), [REGION[2], REGION[3]]);
        assert_eq!(albedo.texture.filter, QuadFilter::Linear);
        assert_eq!(normal.filter, QuadFilter::Nearest);
        assert_sample_bounds(albedo.texture);
        assert_sample_bounds(normal);
        if albedo_packed || normal_packed { assert_ne!(albedo.texture.uv_rect(), normal.uv_rect()); }
        assert_nearest_readback(&mut renderer, &target, normal);
    }

    let mut authored_normal = fixture.normal.clone();
    authored_normal.sprite.mode = SpriteMode::Multiple;
    assert_eq!(authored_normal.sprite.add_slice("Offset".into(), [1, 1, 4, 3]).unwrap(), fixture.slices[0]);
    authored_normal.write(&fixture.path.join(NORMAL)).unwrap();
    fixture.bake(true, true, 2);
    assets.refresh().unwrap();
    let albedo = assets.resolve(&mut renderer, &fixture.reference(0)).unwrap();
    let (normal, sampling) = assets.resolve_normal(&mut renderer, albedo.key).unwrap();
    assert!(matches!(sampling, SpriteSampling::SourceFallback { reason, .. } if reason.contains("source region")));
    assert_eq!(normal.rect_px, REGION);
    assert_nearest_readback(&mut renderer, &target, normal);
}

#[test]
fn sprite_normal_albedo_state_is_independent_of_flipbook_resolution() {
    let fixture = Fixture::new();
    let (mut renderer, _) = renderer();
    let mut assets = SpriteAssets::open(&fixture.path).unwrap();
    let reference = fixture.reference(0);
    let key = fixture.key(0);

    assets.resolve_flipbook_sample(&mut renderer, &reference).unwrap();
    assert!(assets.resolve_normal(&mut renderer, key).is_none());

    assets.resolve(&mut renderer, &reference).unwrap();
    assert!(assets.resolve_normal(&mut renderer, key).is_some());
    let bad_slot = SpriteReference { path: FILLER.into(), ..reference };
    let error = assets.resolve_flipbook_sample(&mut renderer, &bad_slot).err().expect("reject conflicting flipbook slot");
    assert!(error.contains("identity conflict"));
    assert!(assets.resolve_normal(&mut renderer, key).is_some());
}

#[test]
fn sprite_normal_path_binding_falls_back_when_derived_crop_differs() {
    let fixture = Fixture::new();
    let path = "assets/Albedo/path-only.png";
    let rect = [9, 2, REGION[2], REGION[3]];
    let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.normal_map_path = NORMAL.into();
    let slice_id = meta.sprite.add_slice("Path Only".into(), rect).unwrap();
    assert_eq!(slice_id, fixture.slices[0]);
    fs::copy(fixture.path.join(ALBEDO), fixture.path.join(path)).unwrap();
    meta.write(&fixture.path.join(path)).unwrap();
    fixture.bake(true, true, 2);

    let (mut renderer, _) = renderer();
    let mut assets = SpriteAssets::open(&fixture.path).unwrap();
    let albedo = assets.resolve(&mut renderer, &SpriteReference { guid: Some(meta.guid), path: path.into(), slice_id }).unwrap();
    let (normal, sampling) = assets.resolve_normal(&mut renderer, albedo.key).unwrap();
    assert!(matches!(sampling, SpriteSampling::SourceFallback { reason, .. } if reason.contains("source region")));
    assert_eq!(normal.rect_px, rect);
    assert_eq!(normal.texture_size, SOURCE_SIZE);
}

#[test]
fn sprite_normal_refreshes_renamed_reimported_and_rebaked_pages() {
    let fixture = Fixture::new();
    fixture.bake(true, true, 2);
    let (mut renderer, target) = renderer();
    let mut assets = SpriteAssets::open(&fixture.path).unwrap();
    let resolve = |assets: &mut SpriteAssets, renderer: &mut SceneRenderer| {
        let albedo = assets.resolve(renderer, &fixture.reference(0)).unwrap();
        assets.resolve_normal(renderer, albedo.key).unwrap()
    };
    let (first, _) = resolve(&mut assets, &mut renderer);
    let page = assets.normal_status(fixture.key(0)).unwrap().atlas_page_path.unwrap();
    let page_bytes = fs::read(&page).unwrap();
    for damage in [None, Some(b"damaged texture".as_slice())] {
        if let Some(bytes) = damage { fs::write(&page, bytes).unwrap(); } else { fs::remove_file(&page).unwrap(); }
        assert!(assets.atlas_pages_changed());
        assets.refresh().unwrap();
        assert!(assets.normal_status(fixture.key(0)).is_none());
        let (normal, sampling) = resolve(&mut assets, &mut renderer);
        assert!(matches!(sampling, SpriteSampling::SourceFallback { path, reason, .. } if path == NORMAL && !reason.is_empty()));
        let state = assets.normal_status(fixture.key(0)).unwrap();
        assert_eq!(state.state, SpriteNormalState::SourceFallback);
        assert_eq!(state.tone(), SpriteNormalTone::Warn);
        assert_eq!(state.atlas_page_path.as_ref(), Some(&page));
        assert!(state.fallback_reason.is_some() && state.diagnostic.is_none());
        assert_eq!(normal.rect_px, REGION);
        assert_nearest_readback(&mut renderer, &target, normal);
        fs::write(&page, &page_bytes).unwrap();
        assert!(assets.atlas_pages_changed());
        assets.refresh().unwrap();
        assert_eq!(resolve(&mut assets, &mut renderer).0, first);
    }

    let renamed = "assets/Normal/moved.png";
    fs::rename(fixture.path.join(NORMAL), fixture.path.join(renamed)).unwrap();
    fs::rename(AssetMeta::sidecar_path(&fixture.path.join(NORMAL)), AssetMeta::sidecar_path(&fixture.path.join(renamed))).unwrap();
    assert!(assets.normal_files_changed());
    assets.refresh().unwrap();
    assert_eq!(resolve(&mut assets, &mut renderer).0, first);
    assert_eq!(assets.normal_status(fixture.key(0)).unwrap().normal_path, renamed);

    let renamed_path = fixture.path.join(renamed);
    let mut image = image::open(&renamed_path).unwrap().into_rgba8();
    image.put_pixel(0, 0, Rgba([128, 128, 255, 255]));
    image.save(&renamed_path).unwrap();
    assert!(assets.normal_files_changed());
    assets.refresh().unwrap();
    let (normal, sampling) = resolve(&mut assets, &mut renderer);
    assert!(matches!(sampling, SpriteSampling::SourceFallback { path, reason, .. } if path == renamed && reason.contains("stale")));
    assert_eq!(normal.rect_px, REGION);

    fixture.bake(true, true, 8);
    assets.refresh().unwrap();
    let (rebaked, sampling) = resolve(&mut assets, &mut renderer);
    assert!(matches!(sampling, SpriteSampling::Atlas(_)));
    assert_eq!(first.texture, rebaked.texture);
    assert_ne!(first.rect_px, rebaked.rect_px);
    assert_ne!(first.uv_rect(), rebaked.uv_rect());
    assert_nearest_readback(&mut renderer, &target, rebaked);

    fixture.write_normal(renamed, [8, 4]);
    assert!(assets.normal_files_changed());
    assets.refresh().unwrap();
    let (albedo, _) = assets.resolve_with_sampling(&mut renderer, &fixture.reference(0)).unwrap();
    assert!(assets.resolve_normal(&mut renderer, albedo.key).is_none());
    let mismatch = assets.normal_status(albedo.key).unwrap();
    assert_eq!(mismatch.albedo_size_px, Some(SOURCE_SIZE));
    assert_eq!(mismatch.normal_size_px, Some([8, 4]));
    assert_eq!(mismatch.diagnostic.unwrap().code, SpriteNormalDiagnosticCode::SizeMismatch);
    fixture.write_normal(renamed, SOURCE_SIZE);
    assets.refresh().unwrap();
    let (normal, _) = resolve(&mut assets, &mut renderer);
    assert!(assets.normal_status(albedo.key).unwrap().diagnostic.is_none());
    assert_nearest_readback(&mut renderer, &target, normal);
}

#[test]
fn sprite_normal_deduplicates_diagnostics_and_unpaired_uses_no_slot() {
    let fixture = Fixture::new();
    let (mut renderer, _) = renderer();
    let mut unpaired = fixture.albedo.clone();
    unpaired.sprite.normal_map_guid = None;
    unpaired.sprite.normal_map_path = "   ".into();
    unpaired.write(&fixture.path.join(ALBEDO)).unwrap();
    let mut assets = SpriteAssets::open(&fixture.path).unwrap();
    let albedo = assets.resolve(&mut renderer, &fixture.reference(0)).unwrap();
    let allocated = renderer.frame_2d.sprite_slot_generations.len();
    let albedo_slot = albedo.texture.texture;
    assert!(assets.resolve_normal(&mut renderer, albedo.key).is_none());
    assert_eq!(renderer.frame_2d.sprite_slot_generations.len(), allocated);
    assert!(assets.normals.ready_albedos.is_empty());
    assert!(assets.normals.results.is_empty() && assets.normals.files.is_empty());
    assert_eq!(assets.normal_status(albedo.key).unwrap().tone(), SpriteNormalTone::Muted);
    assert!(assets.take_warnings().is_empty());

    assets.warn_once("ordinary Sprite warning".into());
    fixture.albedo.write(&fixture.path.join(ALBEDO)).unwrap();
    let mut srgb = fixture.normal.clone();
    srgb.sprite.srgb = true;
    srgb.write(&fixture.path.join(NORMAL)).unwrap();
    assets.refresh().unwrap();
    let resolve_invalid = |assets: &mut SpriteAssets, renderer: &mut SceneRenderer, code| {
        for slice in 0..2 {
            let albedo = assets.resolve(renderer, &fixture.reference(slice)).unwrap();
            assert_eq!(albedo.texture.texture, albedo_slot);
            assert!(assets.resolve_normal(renderer, albedo.key).is_none());
            assert!(assets.resolve_normal(renderer, albedo.key).is_none());
            let state = assets.normal_status(albedo.key).unwrap();
            assert_eq!(state.state, SpriteNormalState::FlatFallback);
            assert!(state.fallback_reason.as_ref().is_some_and(|reason| !reason.is_empty()));
            assert_eq!(state.diagnostic.unwrap().code, code);
        }
    };
    resolve_invalid(&mut assets, &mut renderer, SpriteNormalDiagnosticCode::ColorSpaceMismatch);
    assert_eq!(assets.normal_status(albedo.key).unwrap().tone(), SpriteNormalTone::Warn);
    assert_eq!(renderer.frame_2d.sprite_slot_generations.len(), allocated);
    let warnings = assets.take_warnings();
    assert_eq!(warnings.iter().filter(|item| item.contains("[SpriteNormalColorSpaceMismatch]")).count(), 1);
    assert!(warnings.iter().any(|item| item == "ordinary Sprite warning"));

    fixture.normal.write(&fixture.path.join(NORMAL)).unwrap();
    assert!(assets.normal_files_changed());
    assets.refresh().unwrap();
    let main = assets.resolve(&mut renderer, &fixture.reference(0)).unwrap();
    assert!(assets.resolve_normal(&mut renderer, main.key).is_some());
    assert!(assets.normal_status(main.key).unwrap().diagnostic.is_none());
    assert!(assets.take_warnings().is_empty());
    let slots_with_normal = renderer.frame_2d.sprite_slot_generations.len();
    fs::write(fixture.path.join(NORMAL), b"invalid PNG").unwrap();
    assert!(assets.normal_files_changed());
    assets.refresh().unwrap();
    assets.warn_once("ordinary Sprite warning".into());
    resolve_invalid(&mut assets, &mut renderer, SpriteNormalDiagnosticCode::Missing);
    assert_eq!(assets.normal_status(albedo.key).unwrap().tone(), SpriteNormalTone::Error);
    assert_eq!(assets.take_warnings().iter().filter(|warning| warning.contains("[SpriteNormalMissing]")).count(), 1);
    assert!(assets.take_warnings().is_empty());
    assert_eq!(renderer.frame_2d.sprite_slot_generations.len(), slots_with_normal);

    fs::write(fixture.path.join(ALBEDO), b"corrupt albedo").unwrap();
    assets.refresh().unwrap();
    assert!(assets.resolve(&mut renderer, &fixture.reference(0)).is_err());
    assert!(assets.resolve_normal(&mut renderer, albedo.key).is_none());
    assert!(assets.take_warnings().is_empty());
}

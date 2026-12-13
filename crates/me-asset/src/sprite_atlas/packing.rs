use super::{MAX_PAGES, MANIFEST_MAGIC, PreparedAtlas, SpriteAtlasManifest, SpriteAtlasPage, SpriteAtlasRegion, VERSION, invalid, page_path};
use crate::{AssetError, SpriteKey, SpriteRegion};
use etagere::{AtlasAllocator, size2};
use image::RgbaImage;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::Path;

struct Page {
    allocator: AtlasAllocator,
    srgb: bool,
    used: [u32; 2],
    placements: Vec<Placement>,
}

struct Placement {
    key: SpriteKey,
    region: SpriteRegion,
    start: [u32; 2],
}

fn layout(atlas: &PreparedAtlas) -> Result<Vec<Page>, AssetError> {
    let mut pages: Vec<Page> = Vec::new();
    let mut entries: Vec<_> = atlas.entries.iter().collect();
    entries.sort_unstable_by_key(|&(&key, region)| (Reverse(atlas.sources[&key.guid].srgb), Reverse(region.rect_px[3]), Reverse(region.rect_px[2]), key));
    let padding = atlas.padding_px;
    let page_size = atlas.max_page_size as i32;
    for (&key, &region) in entries {
        let [_, _, w, h] = region.rect_px;
        let required = size2((w + padding * 2) as i32, (h + padding * 2) as i32);
        let srgb = atlas.sources[&key.guid].srgb;
        let slot = pages.iter_mut().filter(|page| page.srgb == srgb)
            .find_map(|page| page.allocator.allocate(required).map(|allocation| (page, allocation)));
        let (page, allocation) = if let Some(slot) = slot { slot } else {
            if pages.len() >= MAX_PAGES { return Err(invalid(format!("Sprite GUID {} slice {} ({w}x{h}) exceeds the {MAX_PAGES}-page limit at {page_size}x{page_size}", key.guid, key.slice_id))); }
            let mut allocator = AtlasAllocator::new(size2(page_size, page_size));
            let allocation = allocator.allocate(required).ok_or_else(|| invalid(format!("failed allocating Sprite GUID {} slice {} ({w}x{h}) with {padding}px padding in {page_size}x{page_size} page", key.guid, key.slice_id)))?;
            pages.push(Page { allocator, srgb, used: [0, 0], placements: Vec::new() });
            (pages.last_mut().expect("page just inserted"), allocation)
        };
        let start = [allocation.rectangle.min.x as u32, allocation.rectangle.min.y as u32];
        page.used[0] = page.used[0].max(start[0] + required.width as u32);
        page.used[1] = page.used[1].max(start[1] + required.height as u32);
        page.placements.push(Placement { key, region, start });
    }
    Ok(pages)
}

pub(super) fn validate_layout(atlas: &PreparedAtlas) -> Result<(), AssetError> { layout(atlas).map(|_| ()) }

pub(super) fn pack(atlas: &PreparedAtlas, dir: &Path, raw: bool) -> Result<SpriteAtlasManifest, AssetError> {
    let pages = layout(atlas)?;
    let mut manifest = SpriteAtlasManifest { magic: MANIFEST_MAGIC.into(), schema_version: VERSION, atlas_guid: atlas.guid, content_key: atlas.content_key.clone(), pages: Vec::new(), entries: Vec::new(), normal_summary: atlas.normal_summary, linear_page_version: atlas.linear_page_version };
    for (index, page) in pages.into_iter().enumerate() {
        encode_page(atlas, dir, &mut manifest, index as u32, page, raw).map_err(|err| invalid(format!("Encode page_index {index}: {err}")))?;
    }
    manifest.entries.sort_unstable_by_key(|entry| entry.key);
    Ok(manifest)
}

fn encode_page(atlas: &PreparedAtlas, dir: &Path, manifest: &mut SpriteAtlasManifest, page_index: u32, page: Page, raw: bool) -> Result<(), AssetError> {
    let [width, height] = page.used;
    let bytes = width.checked_mul(height).and_then(|n| n.checked_mul(4)).ok_or_else(|| invalid("page byte size overflow"))?;
    let mut data = vec![0; bytes as usize];
    if !page.srgb {
        for pixel in data.as_chunks_mut::<4>().0 { *pixel = [128, 128, 255, 255]; }
    }
    let mut decoded = BTreeMap::new();
    let pad = atlas.padding_px;
    let mut occupied_pixels = 0;
    for placement in page.placements {
        let guid = placement.key.guid;
        if let std::collections::btree_map::Entry::Vacant(entry) = decoded.entry(guid) {
            let source = &atlas.sources[&guid];
            let image = crate::decode_source_image(&source.path, &source.bytes)
                .map_err(|error| invalid(format!("Decode Sprite {}: {error}", source.path.display())))?
                .into_rgba8();
            if [image.width(), image.height()] != source.size { return Err(invalid(format!("Sprite {guid} decoded with unexpected dimensions"))); }
            entry.insert(image);
        }
        let source = &decoded[&guid];
        let [_, _, w, h] = placement.region.rect_px;
        extrude(&mut data, width as usize, source, &placement, pad as usize);
        occupied_pixels += u64::from(w + pad * 2) * u64::from(h + pad * 2);
        manifest.entries.push(SpriteAtlasRegion {
            key: placement.key, page_index, content_rect_px: [placement.start[0] + pad, placement.start[1] + pad, w, h], source_size_px: [w, h],
            pixels_per_unit: placement.region.pixels_per_unit, pivot: placement.region.pivot, border: placement.region.border, filter_mode: placement.region.filter_mode,
        });
    }
    let payload_hash = blake3::hash(&data).to_hex().to_string();
    crate::cooker::write_atlas_page(&page_path(dir, page_index), [width, height], page.srgb, &data, raw)?;
    manifest.pages.push(SpriteAtlasPage { page_index, width, height, srgb: page.srgb, payload_hash, occupied_pixels });
    Ok(())
}

fn extrude(target: &mut [u8], pitch: usize, source: &RgbaImage, placement: &Placement, pad: usize) {
    let [sx, sy, w, h] = placement.region.rect_px.map(|v| v as usize);
    let [dx, dy] = placement.start.map(|v| v as usize);
    let sw = source.width() as usize;
    for row in 0..h + pad * 2 {
        let source_y = sy + row.saturating_sub(pad).min(h - 1);
        let start = (source_y * sw + sx) * 4;
        let pixels = &source.as_raw()[start..start + w * 4];
        let dest = ((dy + row) * pitch + dx) * 4;
        let out = &mut target[dest..dest + (w + pad * 2) * 4];
        for edge in out[..pad * 4].as_chunks_mut::<4>().0 { edge.copy_from_slice(&pixels[..4]); }
        out[pad * 4..(pad + w) * 4].copy_from_slice(pixels);
        for edge in out[(pad + w) * 4..].as_chunks_mut::<4>().0 { edge.copy_from_slice(&pixels[(w - 1) * 4..]); }
    }
}

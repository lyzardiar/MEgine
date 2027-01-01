//! Keep one real Radiance image and one descriptor for the whole scene. Bands are
//! ordered by slot, left aligned and padded to the widest occupied band on disk.

use super::{HEIGHT, HdrEncoder, LightingFile, MAX_REFLECTION_PROBES, MIPS, ReflectionProbe, Rgb, WIDTH, digest, validate_resolution};
use crate::textures::env_ibl::{decode_hdr_bounded, prepare_hdr_pyramid};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Band {
    probe: ReflectionProbe,
    resolution: u32,
}

type Slots = [Option<Band>; MAX_REFLECTION_PROBES];

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct LightingSet {
    version: u32,
    slots: Slots,
    radiance_sha256: String,
}

/// A validated snapshot. A slot update always uses the same bytes that passed preflight.
#[derive(Default)]
pub struct BakedReflectionProbes {
    bands: [Option<(Band, Vec<f32>)>; MAX_REFLECTION_PROBES],
}

pub(super) struct Atlas {
    pub bounds: [[f32; 4]; MAX_REFLECTION_PROBES],
    pub band_for_slot: [Option<u8>; MAX_REFLECTION_PROBES],
    pub count: u32,
    pub mips: u32,
    pub blob: Vec<u8>,
}

fn dimensions(slots: &Slots) -> Result<[u32; 2], String> {
    let (mut width, mut height) = (0, 0);
    for band in slots.iter().flatten() {
        band.probe.validate()?;
        validate_resolution(band.resolution)?;
        width = width.max(band.resolution * 4);
        height += band.resolution * 2;
    }
    if width == 0 { return Err("empty reflection probe set".into()); }
    Ok([width, height])
}

fn decode_hdr(bytes: &[u8], expected: &str, limit: [u32; 2]) -> Result<(u32, u32, Vec<f32>), String> {
    if digest(bytes) != expected { return Err("reflection probe radiance does not match the descriptor".into()); }
    decode_hdr_bounded(bytes, limit).map_err(|error| format!("invalid reflection probe radiance: {error}"))
}

impl BakedReflectionProbes {
    pub fn decode(descriptor: &[u8], radiance: &[u8]) -> Result<Self, String> {
        let mut set = Self::default();
        if let Ok(file) = ron::de::from_bytes::<LightingFile>(descriptor) {
            let probe = file.probe.validate()?;
            let (width, height, rgba) = decode_hdr(radiance, &file.radiance_sha256, [WIDTH, HEIGHT])?;
            if !matches!(width, 128 | 256 | 512) || height != width / 2 { return Err(format!("invalid reflection probe radiance dimensions {width}×{height}")); }
            set.bands[0] = Some((Band { probe, resolution: width / 4 }, rgba));
            return Ok(set);
        }
        let file: LightingSet = ron::de::from_bytes(descriptor).map_err(|error| format!("invalid reflection probe descriptor: {error}"))?;
        if file.version != 1 { return Err(format!("unsupported reflection probe set version {}", file.version)); }
        let size = dimensions(&file.slots)?;
        let (width, height, rgba) = decode_hdr(radiance, &file.radiance_sha256, size)?;
        if [width, height] != size { return Err(format!("invalid reflection probe radiance dimensions {width}×{height}")); }
        let mut rows = rgba.chunks_exact(width as usize * 4);
        for (target, band) in set.bands.iter_mut().zip(file.slots) {
            let Some(band) = band else { continue; };
            let n = band.resolution as usize;
            let mut pixels = Vec::with_capacity(8 * n * n * 4);
            for row in rows.by_ref().take(2 * n) {
                pixels.extend_from_slice(&row[..4 * n * 4]);
            }
            *target = Some((band, pixels));
        }
        Ok(set)
    }

    pub fn iter(&self) -> impl Iterator<Item = (usize, ReflectionProbe, u32)> {
        self.bands.iter().enumerate().filter_map(|(slot, entry)| entry.as_ref().map(|(band, _)| (slot, band.probe, band.resolution)))
    }

    pub fn encode_slot(&self, slot: usize, probe: ReflectionProbe, resolution: u32, pixels: &[[f32; 3]]) -> Result<[Vec<u8>; 2], String> {
        let mut slots = self.bands.each_ref().map(|entry| entry.as_ref().map(|(band, _)| *band));
        *slots.get_mut(slot).ok_or("invalid reflection probe slot")? = Some(Band { probe, resolution });
        let [width, height] = dimensions(&slots)?.map(|size| size as usize);
        if pixels.len() != 8 * resolution as usize * resolution as usize { return Err("invalid reflection probe radiance dimensions".into()); }
        let mut image = Vec::with_capacity(width * height);
        for (index, band) in slots.iter().enumerate() {
            let Some(band) = band else { continue; };
            let row_width = band.resolution as usize * 4;
            if index == slot {
                for row in pixels.chunks_exact(row_width) {
                    image.extend(row.iter().copied().map(Rgb));
                    image.resize(image.len() + width - row_width, Rgb([0.0; 3]));
                }
            } else {
                let (_, rgba) = self.bands[index].as_ref().expect("occupied band");
                for row in rgba.chunks_exact(row_width * 4) {
                    image.extend(row.chunks_exact(4).map(|p| Rgb([p[0], p[1], p[2]])));
                    image.resize(image.len() + width - row_width, Rgb([0.0; 3]));
                }
            }
        }
        let mut radiance = Vec::new();
        HdrEncoder::new(&mut radiance).encode(&image, width, height).map_err(|error| error.to_string())?;
        let radiance_sha256 = digest(&radiance);
        let descriptor = if slot == 0 && slots[1..].iter().all(Option::is_none) {
            ron::ser::to_string_pretty(&LightingFile { probe, radiance_sha256 }, Default::default())
        } else {
            ron::ser::to_string_pretty(&LightingSet { version: 1, slots, radiance_sha256 }, Default::default())
        }.map_err(|error| error.to_string())?;
        Ok([descriptor.into_bytes(), radiance])
    }

    // Prefilter each panorama independently. Stack equal-height bands at every
    // sampled mip (0..6 GGX, 7 SH9) so the existing D2 binding and upload suffice.
    pub(super) fn prepare(self) -> Result<Atlas, String> {
        let count = self.iter().count() as u32;
        if count == 0 { return Err("empty reflection probe set".into()); }
        let mips = if count == 1 { MIPS } else { 8 };
        let mut bounds = [[0.0; 4]; MAX_REFLECTION_PROBES];
        let mut band_for_slot = [None; MAX_REFLECTION_PROBES];
        let mut blob = Vec::new();
        for (index, (slot, (band, rgba))) in self.bands.into_iter().enumerate().filter_map(|(slot, entry)| entry.map(|e| (slot, e))).enumerate() {
            let [x, y, z] = band.probe.position;
            bounds[index] = [x, y, z, band.probe.radius];
            band_for_slot[slot] = Some(index as u8);
            let n = band.resolution;
            let pyramid = prepare_hdr_pyramid(4 * n, 2 * n, &rgba, WIDTH, mips, None).ok_or("invalid reflection probe radiance")?;
            if count == 1 { blob = pyramid; break; }
            if index == 0 { blob.resize(pyramid.len() * count as usize, 0); }
            let mut offset = 0;
            for mip in 0..mips {
                let bytes = ((WIDTH >> mip) * (HEIGHT >> mip) * 8) as usize;
                let start = offset * count as usize + index * bytes;
                blob[start..start + bytes].copy_from_slice(&pyramid[offset..offset + bytes]);
                offset += bytes;
            }
        }
        Ok(Atlas { bounds, band_for_slot, count, mips, blob })
    }
}

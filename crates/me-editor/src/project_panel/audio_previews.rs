//! Read-only source waveforms for the Project thumbnail worker.

use image::{Rgba, RgbaImage};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

// Limit both container scans and decompression. A tiny Vorbis file can encode long
// stretches of silence. Leave over-budget clips on the normal audio icon.
const MAX_BYTES: u64 = 32 << 20;
const MAX_FRAMES: u64 = 8 << 20;
const MAX_EDGE: u32 = 512;

pub(super) fn supports(path: &Path) -> bool {
    crate::state::audio::is_audio(path)
}

pub(super) fn decode(path: &Path, max_edge: u32, cancelled: &AtomicBool) -> Option<RgbaImage> {
    if max_edge == 0 || !supports(path) {
        return None;
    }
    let edge = max_edge.min(MAX_EDGE);
    let margin = edge / 16;
    let width = edge - 2 * margin;
    let mut waveform = None;
    me_asset::cooker::audio::visit_audio_samples_cancellable(
        path,
        MAX_BYTES,
        MAX_FRAMES,
        cancelled,
        |channels, frames, samples| {
            let plot = waveform.get_or_insert_with(|| Waveform::new(width, channels, frames));
            plot.push(samples);
        },
    )
    .ok()?;
    if cancelled.load(Ordering::Relaxed) { return None; }
    Some(waveform?.draw(edge, margin))
}

#[derive(Clone, Copy)]
struct Band {
    low: f32,
    high: f32,
    energy: f32,
}

impl Band {
    const EMPTY: Self = Self {
        low: 1.0,
        high: -1.0,
        energy: 0.0,
    };

    fn add(&mut self, sample: f32) {
        self.low = self.low.min(sample);
        self.high = self.high.max(sample);
        self.energy += sample * sample;
    }
}

struct Waveform {
    channels: usize,
    frames: u64,
    cursor: u64,
    columns: Vec<([Band; 2], u32)>,
}

impl Waveform {
    fn new(width: u32, channels: u16, frames: u64) -> Self {
        let count = u64::from(width).min(frames) as usize;
        Self {
            channels: usize::from(channels),
            frames,
            cursor: 0,
            columns: vec![([Band::EMPTY; 2], 0); count],
        }
    }

    fn push(&mut self, mut samples: &[f32]) {
        // Chunk boundaries need not coincide with pixel boundaries. Divide only
        // at column changes and preserve individual channel peaks even in antiphase.
        let width = self.columns.len() as u64;
        while !samples.is_empty() {
            let x = self.cursor * width / self.frames;
            let end = ((x + 1) * self.frames).div_ceil(width);
            let n = ((end - self.cursor) as usize).min(samples.len() / self.channels);
            let (run, rest) = samples.split_at(n * self.channels);
            let (bands, count) = &mut self.columns[x as usize];
            if self.channels == 1 {
                for &sample in run {
                    bands[0].add(sample);
                }
            } else {
                for frame in run.chunks_exact(2) {
                    bands[0].add(frame[0]);
                    bands[1].add(frame[1]);
                }
            }
            *count += n as u32;
            self.cursor += n as u64;
            samples = rest;
        }
    }

    fn draw(&self, edge: u32, margin: u32) -> RgbaImage {
        let mut image = RgbaImage::new(edge, edge);
        let width = edge - 2 * margin;
        let lane = width as f32 / self.channels as f32;
        // One normalization for all lanes keeps the stereo balance visible.
        let peak = self
            .columns
            .iter()
            .flat_map(|(bands, _)| &bands[..self.channels])
            .fold(1.0e-6_f32, |p, band| p.max(band.high).max(-band.low));
        let scale = 0.42 * lane / peak;
        for x in 0..width {
            let (bands, count) = &self.columns[x as usize * self.columns.len() / width as usize];
            for (channel, band) in bands[..self.channels].iter().enumerate() {
                let center = margin as f32 + (channel as f32 + 0.5) * lane;
                let rms = (band.energy / *count as f32).sqrt() * scale;
                let stroke = (lane * 0.013).max(0.7);
                let top = center - band.high * scale - stroke;
                let bottom = center - band.low * scale + stroke;
                for y in (top.floor() as u32)..(bottom.ceil() as u32).min(edge) {
                    let pixel = y as f32;
                    let coverage = (bottom.min(pixel + 1.0) - top.max(pixel)).clamp(0.0, 1.0);
                    let core = (rms + 0.5 - (pixel + 0.5 - center).abs()).clamp(0.0, 1.0);
                    // Amber peak envelope with a lighter RMS core. Silence is a
                    // thin center line, with no fabricated peaks or opaque backdrop.
                    let color = Rgba([
                        (245.0 + core * 10.0) as u8,
                        (165.0 + core * 46.0) as u8,
                        (36.0 + core * 78.0) as u8,
                        (255.0 * coverage).round() as u8,
                    ]);
                    image.put_pixel(margin + x, y, color);
                }
            }
        }
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_peaks_survive_chunk_boundaries_and_share_a_scale() {
        let mut plot = Waveform::new(2, 2, 5);
        plot.push(&[0.0, 0.0, 0.1, -0.05]);
        plot.push(&[-0.1, 0.05, 0.0, 0.0, 0.0, 0.0]);
        let image = plot.draw(64, 4);
        let thickness = |x: u32, start: u32| {
            (start..start + 32)
                .filter(|&y| image.get_pixel(x, y)[3] > 0)
                .count()
        };
        assert!(thickness(8, 0) > 22);
        assert!((11..=15).contains(&thickness(8, 32)));
        assert!(thickness(52, 0) <= 2);
        assert!(
            image
                .rows()
                .all(|row| row.take(4).all(|pixel| pixel[3] == 0))
        );
    }

    #[test]
    fn short_mono_silence_has_a_center_line_across_the_plot() {
        let mut plot = Waveform::new(56, 1, 1);
        plot.push(&[0.0]);
        let image = plot.draw(64, 4);
        for x in 4..60 {
            assert!(image.get_pixel(x, 32)[3] > 0);
            assert_eq!(image.get_pixel(x, 30)[3], 0);
        }
    }

    #[test]
    fn decodes_project_wav_and_vorbis_with_limits() {
        let clips =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio-mixer-snapshots/clips");
        assert!(supports(Path::new("CLIP.WaV")) && supports(Path::new("CLIP.OGG")));
        assert!(!supports(Path::new("voice.mp3")));
        for name in ["dc_right_pos040.wav", "bgm_pad_48k.ogg"] {
            let path = clips.join(name);
            let image = decode(&path, 64, &AtomicBool::new(false)).unwrap();
            assert_eq!(image.dimensions(), (64, 64));
            assert!(image.pixels().any(|pixel| pixel[3] > 0));
            assert!(decode(&path, 0, &AtomicBool::new(false)).is_none());
            assert!(decode(&path, 64, &AtomicBool::new(true)).is_none());
            for (bytes, frames) in [(8, MAX_FRAMES), (MAX_BYTES, 1)] {
                let result = me_asset::cooker::audio::visit_audio_samples(
                    &path,
                    bytes,
                    frames,
                    |_, _, _| panic!("budget checked after decoding"),
                );
                assert!(result.is_err());
            }
        }
    }
}

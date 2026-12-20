//! Composite a bounded sampled pose directly into a transparent script sprite.
//! Keep the pose implementation and camera private to the Creator preview.
use super::super::{AssetIndex, PreviewCamera, Source, raster, spine::animated};
use glam::{Mat4, Vec3};
use image::RgbaImage;
use serde_json::Value;

pub(in crate::external_projects::cocos) struct Poses(animated::Samples);

#[derive(Clone, Copy, PartialEq)]
pub(in crate::external_projects::cocos) enum Playback {
    Loop,
    Once,
    Portrait,
}

impl Poses {
    pub fn sample(
        source: &Source,
        assets: &AssetIndex,
        raw: &Value,
        animation: &str,
        fps: u32,
        playback: Playback,
        pixels_per_unit: f32,
    ) -> Result<Self, String> {
        // The once sampler also evaluates slot color and attachment timelines.
        // Its terminal pose belongs to one-shots, never to the next loop.
        let mut poses = animated::sample_mode(
            source,
            assets,
            raw,
            animation,
            fps,
            animated::Mode::ScriptComposite {
                pixels_per_unit,
                first_only: playback == Playback::Portrait,
            },
        )?;
        if playback == Playback::Loop {
            poses.frames.pop();
        }
        if playback != Playback::Portrait && poses.frames.len() < 2 {
            return Err(format!("Spine clip {animation} needs at least two frames"));
        }
        Ok(Self(poses))
    }

    pub fn duration(&self) -> f32 {
        self.0.duration
    }

    pub fn len(&self) -> usize {
        self.0.frames.len()
    }

    pub fn render(
        &self,
        index: usize,
        [width, height]: [u32; 2],
        [x, y]: [f32; 2],
        pixels_per_unit: f32,
    ) -> Result<RgbaImage, String> {
        let layers = self.0.frames.get(index).ok_or("Invalid Spine pose index")?;
        let camera = PreviewCamera {
            object_id: String::new(),
            position: [x, y, 1.0],
            half_height: height as f32 * 0.5 / pixels_per_unit,
            design_resolution: [width as f32, height as f32],
            visibility: u32::MAX,
            clear: [0; 4],
            viewport: [0., 0., 1., 1.],
            near: 0.,
            far: 10.,
            view: Mat4::from_translation(Vec3::new(-x, -y, -1.)),
        };
        let (frame, incomplete) = raster::render(&camera, layers, width, height);
        if incomplete {
            return Err(format!(
                "Spine pose {index} exceeded the raster sample limit"
            ));
        }
        Ok(frame)
    }
}

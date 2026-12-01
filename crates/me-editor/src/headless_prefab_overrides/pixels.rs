use super::{Editor, Result, require};
use serde_json::{Value, json};

pub(super) const SIZES: [[u32; 2]; 2] = [[1280, 720], [1024, 768]];
pub(super) type Frames = [image::RgbaImage; 2];

const NAMES: [&str; 10] = [
    "P_L_Center", "P_L_Body", "P_L_Wing", "P_L_Upper", "P_L_Hud",
    "P_R_Center", "P_R_Body", "P_R_Upper", "P_R_Hud", "P_Bg",
];
const XY: [[[u32; 2]; 10]; 2] = [
    [[400, 360], [400, 315], [310, 360], [400, 150], [400, 540], [880, 360], [880, 315], [880, 210], [880, 540], [640, 360]],
    [[256, 384], [256, 336], [160, 384], [256, 160], [256, 576], [768, 384], [768, 336], [768, 224], [768, 576], [512, 384]],
];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CYAN: [u8; 4] = [0, 255, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];
const MAGENTA: [u8; 4] = [255, 0, 255, 255];

#[derive(Clone, Copy)]
pub(super) enum Stage { Initial, Hidden, Active, Field, Component, Evolved }

impl Stage {
    fn rgba(self) -> [[u8; 4]; 10] {
        use Stage::*;
        match self {
            Initial => [CYAN, BLUE, BLACK, BLACK, MAGENTA, CYAN, BLUE, BLACK, MAGENTA, BLACK],
            Hidden => [RED, RED, RED, BLACK, MAGENTA, BLACK, BLACK, BLACK, MAGENTA, BLACK],
            Active => [RED, RED, RED, BLACK, MAGENTA, CYAN, GREEN, BLACK, MAGENTA, BLACK],
            Field => [BLUE, BLUE, BLUE, BLACK, MAGENTA, CYAN, GREEN, BLACK, MAGENTA, BLACK],
            Component => [CYAN, BLUE, BLUE, BLACK, MAGENTA, CYAN, GREEN, BLACK, MAGENTA, BLACK],
            Evolved => [BLACK, YELLOW, BLACK, YELLOW, MAGENTA, BLACK, GREEN, GREEN, MAGENTA, BLACK],
        }
    }
}

pub(super) fn capture(editor: &mut Editor, stage: Stage) -> Result<Frames> {
    let frames = [editor.capture(SIZES[0])?, editor.capture(SIZES[1])?];
    let expected = stage.rgba();
    for (size_index, (frame, coordinates)) in frames.iter().zip(&XY).enumerate() {
        let size = SIZES[size_index];
        require(frame.dimensions() == (size[0], size[1]), format!("expected RGBA frame {size:?}"))?;
        for (index, &[x, y]) in coordinates.iter().enumerate() {
            let actual = frame.get_pixel(x, y).0;
            require(actual == expected[index], format!("{} {size:?} ({x},{y}) RGBA {actual:?}, expected {:?}", NAMES[index], expected[index]))?;
        }
    }
    Ok(frames)
}

pub(super) fn identical(actual: &Frames, expected: &Frames) -> Result {
    for (a, b) in actual.iter().zip(expected) {
        require(a.dimensions() == b.dimensions(), "frame dimensions changed")?;
        let max = a.as_raw().iter().zip(b.as_raw()).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
        require(max == 0, format!("{:?} full-frame max_abs_diff={max}", a.dimensions()))?;
    }
    Ok(())
}

pub(super) fn probes(frame: &image::RgbaImage, index: usize) -> Value {
    Value::Array(NAMES.into_iter().zip(XY[index]).map(|(name, [x, y])| json!({"name": name, "xy": [x, y], "rgba": frame.get_pixel(x, y).0})).collect())
}

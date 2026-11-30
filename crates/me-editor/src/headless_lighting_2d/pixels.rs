//! Fixed §5.2 sRGB observations for Editor and Player.

use super::{Result, require};

pub(super) const CASES: [&str; 6] = ["Main", "TorchOff", "GlobalOff", "AllLightsOff", "OccluderMoved", "SelfShadowOn"];
pub(super) const BLACK: [u8; 3] = [0; 3];
pub(super) const WHITE: [u8; 3] = [255; 3];
pub(super) const GRAY: [u8; 3] = [137; 3];
const POINT: [u8; 3] = [225; 3];
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const CYAN: [u8; 3] = [0, 255, 255];
const MAGENTA: [u8; 3] = [255, 0, 255];
pub(super) const SAMPLES: [([u32; 2], [[u8; 3]; 6]); 10] = [
    ([96, 42], [GRAY, GRAY, BLACK, WHITE, GRAY, GRAY]),
    ([96, 90], [WHITE, GRAY, POINT, WHITE, WHITE, WHITE]),
    ([136, 90], [RED, [137, 0, 0], [225, 0, 0], RED, WHITE, [137, 0, 0]]),
    ([160, 90], [GRAY, GRAY, BLACK, WHITE, WHITE, GRAY]),
    ([224, 90], [GRAY, GRAY, BLACK, WHITE, GRAY, GRAY]),
    ([96, 130], [CYAN, [0, 137, 137], [0, 225, 225], CYAN, CYAN, CYAN]),
    ([90, 124], [BLACK; 6]),
    ([72, 82], [BLACK, BLACK, BLACK, WHITE, BLACK, BLACK]),
    ([256, 42], [MAGENTA; 6]),
    ([40, 28], [GREEN; 6]),
];
pub(super) const SEAM: [([u32; 2], [u8; 3]); 5] = [
    ([152, 82], RED), ([168, 82], RED), ([159, 70], GRAY), ([160, 70], GRAY), ([192, 70], WHITE),
];
pub(super) const DARK: [([u32; 2], [u8; 3]); 4] = [
    ([96, 90], BLACK), ([160, 90], RED), ([248, 28], [0, 0, 255]), ([40, 28], GREEN),
];

pub(super) fn pixel(frame: &image::RgbaImage, [x, y]: [u32; 2], expected: [u8; 3]) -> Result {
    let actual = frame.get_pixel_checked(x, y).ok_or_else(|| format!("pixel ({x},{y}) outside capture"))?.0;
    require(actual[3] == 255 && expected.into_iter().zip(actual).all(|(want, got)| want.abs_diff(got) <= u8::from(want != 0 && want != 255)),
        format!("pixel ({x},{y}) is {actual:?}, expected RGB {expected:?}"))
}

pub(super) fn samples(frame: &image::RgbaImage, case: usize) -> Result {
    require(frame.dimensions() == (320, 180), format!("expected 320x180, got {:?}", frame.dimensions()))?;
    let errors: Vec<_> = SAMPLES.iter().filter_map(|(at, expected)| pixel(frame, *at, expected[case]).err().map(|err| err.to_string())).collect();
    require(errors.is_empty(), errors.join(" | "))
}

pub(super) fn pixel_perfect(frame: &image::RgbaImage, main: &image::RgbaImage, size: [u32; 2]) -> Result {
    require(frame.dimensions() == (size[0], size[1]) && main.dimensions() == (320, 180), "incorrect pixel-camera frame dimensions")?;
    if size == [1280, 720] {
        for ([x, y], _) in SAMPLES.into_iter().take(9) {
            require(frame.get_pixel(4*x + 2, 4*y + 2) == main.get_pixel(x, y), format!("4x world sample ({x},{y}) differs from Main"))?;
        }
        for y in 62..78 {
            for x in 144..160 {
                let first = frame.get_pixel(4*x, 4*y);
                let uniform = (0..4).all(|dy| (0..4).all(|dx| frame.get_pixel(4*x + dx, 4*y + dy) == first));
                require(uniform, format!("4x block at reference ({x},{y}) is not uniform"))?;
            }
        }
    } else {
        pixel(frame, [513, 385], GRAY)?;
        pixel(frame, [40, 28], GREEN)?;
        pixel(frame, [900, 20], BLACK)?;
        for (x, y, actual) in frame.enumerate_pixels() {
            let in_world = (32..992).contains(&x) && (114..654).contains(&y);
            let in_hud = (16..64).contains(&x) && (16..40).contains(&y);
            if !in_world && !in_hud && actual.0 != [0, 0, 0, 255] {
                return Err(format!("nonblack letterbox at ({x},{y}): {:?}", actual.0).into());
            }
        }
    }
    Ok(())
}

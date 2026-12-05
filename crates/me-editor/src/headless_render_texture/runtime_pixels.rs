use super::Result;
use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Deserialize)]
pub(super) struct Truth {
    resolution_order: Vec<String>,
    monitor_rects: Vec<[u32; 4]>,
    colors: BTreeMap<String, Color>,
    isolation: Suite,
    feedback: Suite,
    sprite_restore: SpriteRestore,
    #[serde(skip)]
    resolution: usize,
}

#[derive(Deserialize)]
struct Suite {
    state_order: Vec<String>,
    probes: BTreeMap<String, Probe>,
}

#[derive(Deserialize)]
struct Probe {
    xy: Vec<[u32; 2]>,
    expected: Vec<String>,
}

#[derive(Deserialize)]
struct SpriteRestore {
    rect: [u32; 4],
    state_order: Vec<String>,
    probes: BTreeMap<String, SpriteProbe>,
}

#[derive(Deserialize)]
struct SpriteProbe {
    xy: [u32; 2],
    expected: Vec<String>,
}

#[derive(Deserialize)]
struct Color {
    rgb: [u8; 3],
    tolerance: u8,
}

impl Color {
    fn matches(&self, pixel: &[u8; 4]) -> bool {
        self.rgb.iter().zip(pixel).all(|(expected, observed)| expected.abs_diff(*observed) <= self.tolerance)
    }
}

impl Truth {
    pub(super) fn sprite_restore(&self, state: &str, frame: &image::RgbaImage) -> Result<image::RgbaImage> {
        let restore = &self.sprite_restore;
        let index = restore.state_order.iter().position(|value| value == state).ok_or("unknown Sprite Restore state")?;
        for (name, probe) in &restore.probes {
            let [x, y] = probe.xy;
            let expected = &self.colors[&probe.expected[index]];
            let actual = frame.get_pixel_checked(x, y).ok_or("Sprite Restore probe outside captured frame")?;
            if !expected.matches(&actual.0) { return Err(format!("Sprite Restore {state}/{name}: {:?}, expected {:?}", &actual.0[..3], expected.rgb).into()); }
        }
        let [x, y, w, h] = restore.rect;
        Ok(image::imageops::crop_imm(frame, x, y, w, h).to_image())
    }

    pub(super) fn load(path: &Path, [width, height]: [u32; 2]) -> Result<Self> {
        let mut truth: Self = serde_json::from_slice(&fs::read(path)?)?;
        let resolution = format!("{width}x{height}");
        truth.resolution = truth.resolution_order.iter().position(|value| value == &resolution)
            .ok_or_else(|| format!("unsupported fixture resolution {resolution}"))?;
        Ok(truth)
    }

    pub(super) fn check(&self, suite: &str, state: &str, frame: &image::RgbaImage) -> Result {
        let suite = if suite == "isolation" { &self.isolation } else { &self.feedback };
        let index = suite.state_order.iter().position(|value| value == state).ok_or("fixture state has no pixel truth")?;
        let resolution = self.resolution;
        let mut failures = Vec::new();
        for (name, probe) in &suite.probes {
            let [x, y] = probe.xy[resolution];
            let expected = &self.colors[&probe.expected[index]];
            let Some(actual) = frame.get_pixel_checked(x, y) else { return Err(format!("{name} is outside the captured frame").into()); };
            if !expected.matches(&actual.0) { failures.push(format!("{name}={:?}, expected {:?} ± {}", &actual.0[..3], expected.rgb, expected.tolerance)); }
        }
        if state.starts_with("S1-") {
            let [x, y, w, h] = self.monitor_rects[resolution];
            let forbidden = ["magenta", "cyan", "red"].map(|name| &self.colors[name]);
            let polluted = (y..y + h).flat_map(|py| (x..x + w).map(move |px| frame.get_pixel(px, py)))
                .filter(|pixel| forbidden.iter().any(|color| color.matches(&pixel.0))).count();
            if polluted != 0 { failures.push(format!("main HUD or world contaminated {polluted}/{} monitor pixels", w * h)); }
        }
        if failures.is_empty() { Ok(()) } else { Err(format!("{state} [{resolution}] {}", failures.join(" | ")).into()) }
    }
}

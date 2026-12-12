//! Check Editor Game readbacks at the authored world-space probe positions.

use super::{LARGE, Result, STANDARD, fixture, require};
use image::RgbaImage;
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path};

const AXIS: f32 = 0.0;
const INNER: f32 = 0.8;
const TRANSITION: f32 = 1.65;
const OUTSIDE: f32 = 2.8;
const NEGATIVE: f32 = -1.2;
const HARD_IN: f32 = 2.2;
const HARD_OUT: f32 = 2.42;

fn read(output: &Path, case: &str, [width, height]: [u32; 2]) -> Result<RgbaImage> {
    let image = image::open(output.join(format!("{case}-{width}x{height}.png")))?.into_rgba8();
    require(image.dimensions() == (width, height), format!("{case} has an unexpected capture size"))?;
    Ok(image)
}

fn probe(image: &RgbaImage, x: f32) -> [u8; 3] {
    let scale = image.height() as f32 / 9.0;
    let px = (image.width() as f32 * 0.5 + x * scale).round() as u32;
    let [r, g, b, _] = image.get_pixel(px, image.height() / 2).0;
    [r, g, b]
}

fn luma([r, g, b]: [u8; 3]) -> f32 { 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b) }

fn channel_delta(a: [u8; 3], b: [u8; 3]) -> u8 { a.into_iter().zip(b).map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0) }

pub(super) fn verify(output: &Path) -> Result<Value> {
    let mut frames = HashMap::new();
    for &case in fixture::CASES.iter().chain(std::iter::once(&"Legacy")) { frames.insert(case, read(output, case, STANDARD)?); }
    let rgb = |case, x| probe(&frames[case], x);
    let value = |case, x| luma(rgb(case, x));
    let dark = |case, x| channel_delta(rgb(case, x), [0; 3]) <= 1;
    let same = |case, other, x| channel_delta(rgb(case, x), rgb(other, x)) <= 1;
    let [axis, inner, transition, outside] = [AXIS, INNER, TRANSITION, OUTSIDE].map(|x| value("Main", x));
    let near = value("Near", AXIS);
    let far = value("Far", AXIS);
    let rotated = value("Rotated", OUTSIDE);
    let shadow = value("Shadow", INNER);
    let wide = value("Angle170", OUTSIDE);
    let large = read(output, "Main", LARGE)?;
    let large_rotation = read(output, "Rotated", LARGE)?;
    let high = [AXIS, INNER, TRANSITION, OUTSIDE].map(|x| luma(probe(&large, x)));
    let checks = [
        ("cone falloff", axis >= 120.0 && axis > inner && inner > transition && transition > outside),
        ("inner cone equals point", same("Main", "Point", AXIS) && same("Main", "Point", INNER)),
        ("transition attenuation", (0.20 * inner..=0.70 * inner).contains(&transition) && transition < value("Point", TRANSITION)),
        ("outer cutoff", dark("Main", OUTSIDE) && value("Point", OUTSIDE) > 40.0),
        ("rotation", rotated >= 80.0 && dark("Rotated", NEGATIVE)),
        ("distance falloff", near > axis && axis > far && far > 10.0),
        ("range cutoff", dark("BeyondRange", AXIS)),
        ("shadow", shadow <= 0.10 * inner && same("Shadow", "Main", AXIS)),
        ("shadows off", same("ShadowsOff", "Main", INNER) && same("ShadowsOff", "Main", AXIS)),
        ("equal-angle edge", same("HardEdge", "Point", HARD_IN) && dark("HardEdge", HARD_OUT)),
        ("nonuniform scale", [AXIS, INNER, TRANSITION, OUTSIDE].into_iter().all(|x| same("Scaled", "Main", x))),
        ("numeric stability", dark("Degenerate", AXIS) && dark("ClampedRange", AXIS)),
        ("160 degree direct illumination", value("Angle160", AXIS) >= 120.0),
        ("170 degree direct illumination", wide > 40.0 && [AXIS, INNER, TRANSITION, OUTSIDE].into_iter().all(|x| same("Angle170", "Angle170Off", x))),
        ("disabled light and inactive ancestor", ["Disabled", "ParentOff", "PointParentOff"].into_iter().all(|case| dark(case, AXIS))),
        ("directional and inactive ancestor", value("Directional", AXIS) > 40.0 && dark("DirectionalParentOff", AXIS)),
        ("legacy point", value("Legacy", OUTSIDE) > 40.0 && value("Legacy", INNER) <= 0.35 * value("Legacy", -INNER)),
        ("720p baseline", high[0] >= 120.0 && high.windows(2).all(|pair| pair[0] > pair[1]) && channel_delta(probe(&large, OUTSIDE), [0; 3]) <= 1),
        ("720p rotation", luma(probe(&large_rotation, OUTSIDE)) >= 80.0 && channel_delta(probe(&large_rotation, NEGATIVE), [0; 3]) <= 1),
    ];
    let failed = checks.iter().filter_map(|(name, pass)| (!pass).then_some(*name)).collect::<Vec<_>>();
    println!("Editor Game luma: axis={axis:.2} inner={inner:.2} transition={transition:.2} outside={outside:.2} rotated={rotated:.2} near={near:.2} far={far:.2} shadow={shadow:.2} wide170={wide:.2}");
    require(failed.is_empty(), format!("Editor Game probes failed: {}", failed.join(", ")))?;
    Ok(json!({"baseline": [axis, inner, transition, outside], "rotated": rotated, "near": near, "far": far, "shadow": shadow, "wide170": wide, "baseline_720p": high}))
}

use std::collections::HashMap;
use std::str::Lines;

use super::{Mat4, Vec2, affine};

pub(super) struct Atlas<'a> {
    pub size: (u32, u32),
    pub nearest: [bool; 2],
    pub regions: HashMap<&'a str, Region>,
}

pub(super) struct Region {
    pub crop: [u32; 4],
    pub to_original: Mat4,
}

// Spine 3.8 single-page atlas. The page header is a consistency check only.
// Neither the page nor any region name from this text becomes a filesystem path.
pub(super) fn parse<'a>(text: &'a str, expected_page: &str) -> Option<Atlas<'a>> {
    let mut lines = text.trim_start_matches('\u{feff}').trim().lines();
    if lines.next()?.trim() != expected_page {
        return None;
    }
    let size = pair(field(&mut lines, "size")?)?;
    if field(&mut lines, "format")? != "RGBA8888" {
        return None;
    }
    let (min, mag) = field(&mut lines, "filter")?.split_once(',')?;
    let nearest = [min.trim() == "Nearest", mag.trim() == "Nearest"];
    if field(&mut lines, "repeat")? != "none" {
        return None;
    }
    let mut regions = HashMap::new();
    while let Some(name) = lines.next() {
        let name = name.trim();
        if name.is_empty() || regions.len() >= 4096 {
            return None;
        }
        let rotated = match field(&mut lines, "rotate")? {
            "true" | "90" => true,
            "false" | "0" => false,
            _ => return None,
        };
        let (x, y) = pair(field(&mut lines, "xy")?)?;
        let (width, height) = pair(field(&mut lines, "size")?)?;
        let (ow, oh) = pair(field(&mut lines, "orig")?)?;
        let (ox, oy) = pair(field(&mut lines, "offset")?)?;
        field(&mut lines, "index")?.parse::<i32>().ok()?;
        let (pw, ph) = if rotated { (height, width) } else { (width, height) };
        if width == 0
            || height == 0
            || x.checked_add(pw)? > size.0
            || y.checked_add(ph)? > size.1
            || ox.checked_add(width)? > ow
            || oy.checked_add(height)? > oh
        {
            return None;
        }

        // Atlas xy is top-left in the PNG. The trim offset is bottom-left in
        // the *unrotated* original. Undo packing in Y-up space on a unit quad.
        let dx = Vec2::X * (width as f32 / ow as f32);
        let dy = Vec2::Y * (height as f32 / oh as f32);
        let origin = Vec2::new(ox as f32 / ow as f32, oy as f32 / oh as f32);
        let to_original = if rotated {
            affine(-dy, dx, origin + dy)
        } else {
            affine(dx, dy, origin)
        };
        let region = Region {
            crop: [x, y, pw, ph],
            to_original,
        };
        if regions.insert(name, region).is_some() {
            return None;
        }
    }
    Some(Atlas { size, nearest, regions })
}

fn field<'a>(lines: &mut Lines<'a>, key: &str) -> Option<&'a str> {
    let (name, value) = lines.next()?.split_once(':')?;
    (name.trim() == key).then(|| value.trim())
}

fn pair(value: &str) -> Option<(u32, u32)> {
    let (x, y) = value.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

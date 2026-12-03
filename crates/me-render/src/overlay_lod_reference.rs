use super::{LodReferenceOverlay, SolidVertex, emit_circle};
use me_base::{Vec2, Vec3, Vec4};

impl LodReferenceOverlay {
    pub fn center_target_px(self) -> Option<[f32; 2]> {
        let clip = self.center_clip()?;
        let [x, y, w, h] = self.camera.projection_rect.map(|value| value as f32);
        let point = [x + (clip.x / clip.w + 1.0) * w * 0.5, y + (1.0 - clip.y / clip.w) * h * 0.5];
        point.into_iter().all(f32::is_finite).then_some(point)
    }

    fn center_clip(self) -> Option<Vec4> {
        let clip = self.camera.view_proj * Vec3::from_array(self.sphere.center.map(|value| value as f32)).extend(1.0);
        (clip.is_finite() && clip.w > 0.0 && clip.z >= 0.0 && clip.z <= clip.w).then_some(clip)
    }
}

pub(super) fn emit(out: &mut Vec<SolidVertex>, reference: LodReferenceOverlay) {
    let LodReferenceOverlay { sphere, camera } = reference;
    let center = Vec3::from_array(sphere.center.map(|value| value as f32));
    let radius = (sphere.diameter * 0.5) as f32;
    let [_, _, w, h] = camera.projection_rect;
    if !(center.abs().max_element() + radius).is_finite() || radius <= 0.0 || w <= 0 || h <= 0 { return; }
    let half_size = Vec2::new(w as f32, h as f32) * 0.5;
    let mut rings = Vec::with_capacity(3 * 64 * 2);
    for (u, v) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)] {
        emit_circle(&mut rings, center, u, v, radius, 64, [0.0; 4]);
    }
    let mut segments: Vec<_> = rings.chunks_exact(2).filter_map(|edge| {
        let clip = |i: usize| camera.view_proj * Vec3::from_array(edge[i].pos).extend(1.0);
        clip_depth(clip(0), clip(1)).map(|points| (points, false))
    }).collect();
    if let Some(center) = reference.center_clip() {
        for offset in [Vec4::X * (6.0 / half_size.x), Vec4::Y * (6.0 / half_size.y)] {
            segments.push(([center - offset * center.w, center + offset * center.w], true));
        }
    }
    // Draw both casings before the inner strokes so crossing rings retain their color.
    for (casing, color) in [(true, [0.025, 0.092, 0.14, 1.0]), (false, [0.45, 0.90, 1.0, 1.0])] {
        for &([a, b], cross) in &segments {
            let half_width = (if cross { 1.0 } else { 0.75 }) + if casing { 1.0 } else { 0.0 };
            let delta = (b / b.w - a / a.w).truncate().truncate() * half_size;
            let Some(tangent) = delta.try_normalize() else { continue; };
            let along = (tangent * half_width / half_size).extend(0.0).extend(0.0);
            let normal = (tangent.perp() * half_width / half_size).extend(0.0).extend(0.0);
            let points = [a + (normal - along) * a.w, a - (normal + along) * a.w, b + (normal + along) * b.w, b + (along - normal) * b.w];
            let world = points.map(|point| camera.inv_view_proj * point);
            if world.iter().any(|p| !p.is_finite() || p.w == 0.0) { continue; }
            let color = if cross && !casing { [0.82, 0.98, 1.0, 1.0] } else { color };
            for index in [0, 1, 2, 2, 1, 3] {
                let point = world[index];
                out.push(SolidVertex { pos: (point.truncate() / point.w).to_array(), normal: [0.0; 3], color });
            }
        }
    }
}

fn clip_depth(mut a: Vec4, mut b: Vec4) -> Option<[Vec4; 2]> {
    if !a.is_finite() || !b.is_finite() { return None; }
    // Near and far planes must be clipped before dividing by w. The raster scissor clips XY.
    let planes: [fn(Vec4) -> f32; 2] = [|p| p.z, |p| p.w - p.z];
    for distance in planes {
        let (da, db) = (distance(a), distance(b));
        if da < 0.0 && db < 0.0 { return None; }
        if da < 0.0 { a = a.lerp(b, da / (da - db)); }
        else if db < 0.0 { b = b.lerp(a, db / (db - da)); }
    }
    (a.w > 0.0 && b.w > 0.0).then_some([a, b])
}

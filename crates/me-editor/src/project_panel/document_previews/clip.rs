//! Contact sheet for one authored frame track, or a timeline of
//! key and event ticks when the clip has no sprite/image references.
use super::{Assets, Draw, Picture, assets, render};
use glam::Mat4;
use image::{Rgba, RgbaImage};
use me_anim::anim2d::{AnimationClip2D, SpriteFrameRef, Track2D, TrackKind2D, TrackProperty2D, TrackValue2D};
use me_ui::rect_layout::CanvasRect;
use std::path::Path;

const MAX_CLIP_BYTES: u64 = 128 * 1024;
const MAX_TRACKS: usize = 64;

pub(super) fn decode(
    assets: &mut Assets<'_>, path: &Path, edge: u32, cancelled: &impl Fn() -> bool,
) -> Option<RgbaImage> {
    if edge < 8 || cancelled() { return None; }
    let file = assets.document(path)?;
    let bytes = assets::read_file(&file, MAX_CLIP_BYTES)?;
    if cancelled() { return None; }
    let text = std::str::from_utf8(&bytes).ok()?.trim_start_matches('\u{feff}');
    let clip: AnimationClip2D = ron::Options::default().with_recursion_limit(24).from_str(text).ok()?;
    if cancelled() || clip.tracks.len() > MAX_TRACKS { return None; }
    clip.validate().ok()?;

    match frame_track(&clip) {
        Some(track) => frames(&clip, track, assets, edge, cancelled),
        None => timeline(&clip, edge, cancelled),
    }
}

pub(crate) fn frame_track(clip: &AnimationClip2D) -> Option<&Track2D> {
    // A clip doesn't own its slot bindings, hierarchy or render order. Choose
    // the most densely keyed frame track instead of compositing unrelated slots.
    clip.tracks.iter().filter_map(|track| match &track.kind {
        TrackKind2D::SpriteFrame { keys } | TrackKind2D::ImageFrame { keys }
            if !keys.is_empty() => Some((track, keys.len())),
        _ => None,
    }).max_by_key(|&(_, count)| count).map(|(track, _)| track)
}

pub(crate) fn sample(clip: &AnimationClip2D, track: &Track2D, tick: f64) -> Option<(SpriteFrameRef, [f32; 4])> {
    use TrackProperty2D::*;
    let (rgb, opacity) = match track.kind.property() {
        SpriteFrame => (SpriteRgb, SpriteOpacity),
        ImageFrame => (ImageRgb, ImageOpacity),
        _ => return None,
    };
    let channel = |property| clip.tracks.iter()
        .find(|t| t.slot == track.slot && t.kind.property() == property);
    let (rgb, opacity) = (channel(rgb), channel(opacity));
    let TrackValue2D::SpriteFrame(frame) = track.kind.sample_at_tick(tick)? else { return None };
    let mut tint = [1.0; 4];
    if let Some(TrackValue2D::Rgb(color)) = rgb.and_then(|t| t.sample_value_at_tick(tick, clip.ticks_per_second)) {
        tint[..3].copy_from_slice(&color);
    }
    if let Some(TrackValue2D::Opacity(alpha)) = opacity.and_then(|t| t.sample_value_at_tick(tick, clip.ticks_per_second)) {
        tint[3] = alpha;
    }
    Some((frame, tint))
}

// One source per Inspector job. Neither unvisited sheets nor their pixels
// count against the selected sheet's decode budget.
pub(in crate::project_panel) struct ClipFrame {
    pub pixels: RgbaImage,
    pub nearest: bool,
}

pub(in crate::project_panel) fn sheet(
    root: &Path, path: &Path, paths: Option<&crate::asset_db::refresh::PreviewPaths>,
    deps: &mut super::Dependencies, source: &SpriteFrameRef, slices: impl Iterator<Item = u32>,
    edge: u32, cancelled: impl Fn() -> bool,
) -> Option<Vec<Option<ClipFrame>>> {
    if cancelled() { return None; }
    let mut assets = Assets::new(root, deps)?;
    assets.paths = paths;
    assets.cancelled = Some(&cancelled);
    assets.document(path)?;
    if cancelled() { return None; }
    let guid = (!source.sprite_guid.is_zero()).then_some(source.sprite_guid);
    let sheet = assets.image(&source.sprite_path, guid)?;
    let mut images = Vec::new();
    for slice in slices {
        if cancelled() { return None; }
        images.push(sheet.texture(slice).and_then(|t| Some(ClipFrame {
            pixels: me_asset::thumbnail::rgba8(&t.pixels, t.region.rect_px, edge.min(256))?,
            nearest: t.region.filter_mode == me_asset::SpriteFilterMode::Nearest,
        })));
    }
    Some(images)
}

fn frames(
    clip: &AnimationClip2D, track: &Track2D, assets: &mut Assets<'_>, edge: u32,
    cancelled: &impl Fn() -> bool,
) -> Option<RgbaImage> {
    let end = f64::from(clip.duration_ticks);
    let mut samples = Vec::with_capacity(3);
    for tick in [0.0, end * 0.5, end] {
        if cancelled() { return None; }
        let sample = sample(clip, track, tick)?;
        if samples.last() != Some(&sample) { samples.push(sample); }
    }

    // Only these three samples can open images. Assets shares repeated sheets,
    // checks GUIDs and slice bounds, and watches both image and sidecar.
    let mut textures = Vec::with_capacity(samples.len());
    let (mut width, mut height) = (0u32, 0u32);
    for (frame, tint) in samples {
        if cancelled() { return None; }
        let texture = assets.texture(&frame.sprite_path, Some(frame.sprite_guid), frame.sprite_slice_id)??;
        let [_, _, w, h] = texture.region.rect_px;
        width = width.max(w);
        height = height.max(h);
        textures.push((texture, tint));
    }
    let gap = width.div_ceil(16);
    let stride = width + gap;
    let mut picture = Picture::new([stride * textures.len() as u32 - gap, height], None)?;
    for (index, (texture, tint)) in textures.into_iter().enumerate() {
        let [_, _, w, h] = texture.region.rect_px;
        let x = index as u32 * stride + (width - w) / 2;
        let y = (height - h) / 2;
        let rect = CanvasRect {
            min: [x as f32, y as f32],
            max: [(x + w) as f32, (y + h) as f32],
        };
        picture.draws.push(Draw::new(rect, Mat4::IDENTITY, Some(texture), tint,
            [false; 2], (2, 0, 0, 0, index))?);
    }
    render::rasterize(picture, edge, cancelled)
}

const KEY: Rgba<u8> = Rgba([97, 208, 255, 255]);
const EVENT: Rgba<u8> = Rgba([255, 184, 75, 255]);

fn timeline(clip: &AnimationClip2D, edge: u32, cancelled: &impl Fn() -> bool) -> Option<RgbaImage> {
    let mut lanes = Vec::with_capacity(5);
    for track in &clip.tracks {
        if cancelled() { return None; }
        let ticks = track.kind.key_ticks();
        if !ticks.is_empty() { lanes.push((KEY, ticks)); }
        if lanes.len() == 4 { break; }
    }
    if !clip.events.is_empty() {
        lanes.push((EVENT, clip.events.iter().map(|event| event.tick).collect()));
    }
    let count = lanes.len() as u32;
    if count == 0 || cancelled() { return None; }
    let spacing = (edge / 5).max(1);
    let height = count * spacing;
    let mut image = RgbaImage::new(edge, height);
    let radius = spacing / 4;
    let span = edge - 1 - 2 * radius;
    for (row, (color, ticks)) in lanes.into_iter().enumerate() {
        let y = row as u32 * spacing + spacing / 2;
        for x in radius..=radius + span { image[(x, y)] = Rgba([110, 136, 158, 190]); }
        // Multiple ticks may collapse to one output column at grid scale.
        let mut marked = vec![false; edge as usize];
        for tick in ticks {
            let x = radius + (span * tick + clip.duration_ticks / 2) / clip.duration_ticks;
            marked[x as usize] = true;
        }
        for (x, &mark) in marked.iter().enumerate() {
            if !mark { continue; }
            if cancelled() { return None; }
            let x = x as u32;
            for row in y - radius..=y + radius {
                let half = radius - y.abs_diff(row);
                for col in x - half..=x + half { image[(col, row)] = color; }
            }
        }
    }
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::{EVENT, KEY, MAX_CLIP_BYTES, MAX_TRACKS};
    use super::super::{decode, decode_indexed, supports};
    use crate::{asset_db::refresh::PreviewPaths, project_panel::tests::stage};
    use image::{Rgba, RgbaImage};
    use me_asset::{AssetMeta, ImporterKind};
    use std::{cell::Cell, fs, path::{Path, PathBuf}};

    fn sample(relative: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets").join(relative)
    }

    #[test]
    fn anim2d_hero_run_samples_moved_sheet_and_watches_dependencies() {
        let project = stage();
        let root = project.path();
        let path = root.join("assets/Run.ANIM2D.RON");
        assert!(supports(&path));
        assert!(!supports(Path::new("Run.anim2d.ron.meta")));
        fs::copy(sample("canvas-platformer-sample/Animations/Hero_Run.anim2d.ron"), &path).unwrap();
        let moved = PathBuf::from("assets/new-sheet.png");
        let sheet = root.join(&moved);
        let sidecar = AssetMeta::sidecar_path(&sheet);
        fs::copy(sample("canvas-platformer-sample/Textures/HeroSheet.png"), &sheet).unwrap();
        fs::copy(sample("canvas-platformer-sample/Textures/HeroSheet.png.meta"), &sidecar).unwrap();
        let mut meta: AssetMeta = ron::from_str(&fs::read_to_string(&sidecar).unwrap()).unwrap();
        let paths = PreviewPaths::from([(meta.guid, Some(moved))]);
        let render = || decode_indexed(root, &path, 50, Some(&paths), || false);
        let (pixels, deps) = render();
        let strip = pixels.unwrap();
        assert_eq!(strip.dimensions(), (50, 32));
        let sheet_pixels = image::open(&sheet).unwrap().into_rgba8();
        for i in 0..3 {
            let mut visible = false;
            for y in 0..32 {
                for x in 0..16 {
                    let expected = sheet_pixels[(32 + 16 * i + x, y)];
                    let actual = strip[(17 * i + x, y)];
                    if expected[3] == 255 {
                        assert_eq!(actual, expected);
                        visible = true;
                    } else {
                        assert_eq!(actual[3], expected[3]);
                    }
                }
            }
            assert!(visible);
        }
        assert!(!deps.changed(root));
        let ambiguous = PreviewPaths::from([(meta.guid, None)]);
        assert!(decode_indexed(root, &path, 50, Some(&ambiguous), || false).0.is_none());
        fs::remove_file(&sidecar).unwrap();
        assert!(deps.changed(root));
        let (broken, missing) = render();
        assert!(broken.is_none());
        assert!(!missing.changed(root));
        meta.write(&sheet).unwrap();
        assert!(missing.changed(root));
        let (restored, deps) = render();
        assert_eq!(restored, Some(strip));
        meta.sprite.slices.iter_mut().find(|s| s.id == 4).unwrap().rect_px = [u32::MAX, 0, 16, 32];
        meta.write(&sheet).unwrap();
        assert!(deps.changed(root));
        assert!(render().0.is_none());
    }

    #[test]
    fn anim2d_image_frame_samples_matching_channels_and_checks_source() {
        let project = stage();
        let root = project.path();
        let path = root.join("assets/Tint.anim2d.ron");
        let sheet = root.join("assets/frame.png");
        RgbaImage::from_pixel(8, 8, Rgba([255, 255, 255, 255])).save(&sheet).unwrap();
        let meta = AssetMeta::for_path("assets/frame.png", ImporterKind::Sprite);
        meta.write(&sheet).unwrap();
        let guid = ron::to_string(&meta.guid).unwrap();
        let text = format!(r#"(duration_ticks:10,tracks:[
            (slot:3,kind:ImageFrame(keys:[(tick:0,value:(sprite_guid:{guid},sprite_path:"assets/frame.png"))])),
            (slot:1,kind:ImageOpacity(keys:[(tick:0,value:0.0)])),
            (slot:3,kind:ImageOpacity(keys:[(tick:0,value:1.0),(tick:10,value:0.0)])),
            (slot:3,kind:ImageRgb(keys:[(tick:0,value:(1.0,0.0,0.0)),(tick:10,value:(0.0,0.0,1.0))])),
        ])"#);
        fs::write(&path, &text).unwrap();
        let render = || decode(root, &path, 26, || false);
        let (image, deps) = render();
        let image = image.unwrap();
        assert_eq!(image[(4, 4)].0, [255, 0, 0, 255]);
        let [r, g, b, a] = image[(13, 4)].0;
        assert!(r.abs_diff(128) <= 1 && g == 0 && b.abs_diff(128) <= 1 && a == 128);
        assert_eq!(image[(22, 4)][3], 0);
        assert!(!deps.changed(root));
        let index = PreviewPaths::from([(meta.guid, Some("assets/frame.png".into()))]);
        fs::write(&path, text.replace("assets/frame.png", "../outside.png")).unwrap();
        assert!(decode_indexed(root, &path, 26, Some(&index), || false).0.is_none());
        fs::write(&path, text).unwrap();
        let (restored, deps) = render();
        assert!(restored.is_some());
        fs::remove_file(&sheet).unwrap();
        assert!(deps.changed(root));
        assert!(render().0.is_none());
    }

    #[test]
    fn anim2d_combat_idle_marks_real_keys_and_event_ticks() {
        let project = stage();
        let path = project.path().join("assets/Idle.anim2d.ron");
        fs::copy(sample("animation-clip-events/Animations/CombatIdle.anim2d.ron"), &path).unwrap();
        let draw = || decode(project.path(), &path, 81, || false);
        let (image, deps) = draw();
        let image = image.unwrap();
        assert_eq!(image.dimensions(), (81, 32));
        for x in [4, 40, 76] { assert_eq!(image[(x, 8)], KEY); }
        for x in [4, 22, 40, 58] { assert_eq!(image[(x, 24)], EVENT); }
        assert_ne!(image[(22, 8)], KEY);
        assert_ne!(image[(76, 24)], EVENT);
        fs::write(&path, r#"(events:[(tick:60,function:"done")])"#).unwrap();
        assert!(deps.changed(project.path()));
        assert_eq!(draw().0.unwrap()[(76, 8)], EVENT);
    }

    #[test]
    fn anim2d_worker_cancels_and_rejects_empty_invalid_and_oversized_clips() {
        let project = stage();
        let path = project.path().join("assets/Limit.anim2d.ron");
        fs::copy(sample("animation-clip-events/Animations/CombatIdle.anim2d.ron"), &path).unwrap();
        let checks = Cell::new(0);
        assert!(decode(project.path(), &path, 80, || {
            checks.set(checks.get() + 1);
            checks.get() > 5
        }).0.is_none());
        assert!(checks.get() > 5);
        let key = "(slot:0,kind:TextOpacity(keys:[(tick:0,value:0.5)]))";
        let valid = format!("(tracks:[{key}])");
        fs::write(&path, &valid).unwrap();
        assert_eq!(decode(project.path(), &path, u32::MAX, || false).0.unwrap().width(), super::super::MAX_EDGE);
        assert!(decode(project.path(), &path, 0, || false).0.is_none());
        let tracks: Vec<_> = (0..=MAX_TRACKS).map(|slot| key.replace("slot:0", &format!("slot:{slot}"))).collect();
        for invalid in [
            "()".to_owned(), "(duration_ticks:0)".into(), valid.replace("tick:0", "tick:61"),
            valid.replace("value:0.5", "value:NaN"), format!("(tracks:[{}])", tracks.join(",")),
            valid + &" ".repeat(MAX_CLIP_BYTES as usize),
        ] {
            fs::write(&path, invalid).unwrap();
            assert!(decode(project.path(), &path, 80, || false).0.is_none());
        }
    }
}

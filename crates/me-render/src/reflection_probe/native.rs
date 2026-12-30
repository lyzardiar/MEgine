use std::{fs, io::Write, path::Path, sync::atomic::{AtomicU64, Ordering}};
use glam::Vec3;
use image::{Rgb, codecs::hdr::HdrEncoder};
use me_gpu::{OffscreenCaptureTarget, wgpu};
use sha2::{Digest, Sha256};
use super::{ReflectionProbe, ResidentReflectionProbe, reflection_probe_paths};
use crate::{DebugViewMode, ExtractedCamera, ExtractedScene, FrameTarget, SceneRenderer};

const WIDTH: u32 = 512;
const HEIGHT: u32 = WIDTH / 2;
const MIPS: u32 = WIDTH.ilog2() + 1;
const FACES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::Y), (Vec3::Y, Vec3::NEG_Z),
    (Vec3::NEG_Y, Vec3::Z), (Vec3::Z, Vec3::Y), (Vec3::NEG_Z, Vec3::Y),
];

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct LightingFile {
    probe: ReflectionProbe,
    radiance_sha256: String,
}

/// Encode a pair in the same order as reflection_probe_paths, without publishing either file.
pub fn encode_reflection_probe(probe: ReflectionProbe, resolution: u32, pixels: &[[f32; 3]]) -> Result<[Vec<u8>; 2], String> {
    let probe = probe.validate()?;
    validate_resolution(resolution)?;
    let width = resolution as usize * 4;
    let height = resolution as usize * 2;
    if pixels.len() != width * height { return Err("invalid reflection probe radiance dimensions".into()); }
    let mut radiance = Vec::new();
    let pixels: Vec<_> = pixels.iter().copied().map(Rgb).collect();
    HdrEncoder::new(&mut radiance).encode(&pixels, width, height).map_err(|error| error.to_string())?;
    let file = LightingFile { probe, radiance_sha256: digest(&radiance) };
    let descriptor = ron::ser::to_string_pretty(&file, Default::default()).map_err(|error| error.to_string())?;
    Ok([descriptor.into_bytes(), radiance])
}

/// Publish the HDR before its descriptor. Readers reject a partial or mismatched bake.
pub fn save_reflection_probe(scene: &Path, probe: ReflectionProbe, resolution: u32, pixels: &[[f32; 3]]) -> Result<(), String> {
    let [descriptor, radiance] = encode_reflection_probe(probe, resolution, pixels)?;
    let [config, hdr] = reflection_probe_paths(scene);
    let previous_config = read_output(&config)?;
    let previous_radiance = read_output(&hdr)?;
    match (&previous_config, &previous_radiance) {
        (None, None) => {}
        (Some(config), Some(hdr)) if validate_reflection_probe(config, hdr).is_ok() => {}
        _ => return Err(format!("reflection probe output is occupied by files without a matching bake: {}", config.display())),
    }
    write_atomic(&hdr, &radiance)?;
    if let Err(error) = write_atomic(&config, &descriptor) {
        let rollback = match previous_radiance {
            Some(bytes) => write_atomic(&hdr, &bytes),
            None => fs::remove_file(&hdr).map_err(|failure| format!("{}: {failure}", hdr.display())),
        };
        return Err(match rollback { Ok(()) => error, Err(failure) => format!("{error}. Reflection probe rollback failed: {failure}") });
    }
    Ok(())
}

fn digest(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }

fn read_output(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => fs::read(path).map(Some).map_err(|error| format!("{}: {error}", path.display())),
        Ok(_) => Err(format!("reflection probe output must be a regular file: {}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let temp = path.with_file_name(format!(".probe-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let result = (|| {
        let mut file = fs::File::options().write(true).create_new(true).open(&temp)?;
        let result = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = result.and_then(|()| fs::rename(&temp, path));
        if result.is_err() { let _ = fs::remove_file(temp); }
        result
    })();
    result.map_err(|error| format!("{}: {error}", path.display()))
}

/// CPU preflight for packaging and authoring. Returns the original cube face resolution.
pub fn validate_reflection_probe(descriptor: &[u8], radiance: &[u8]) -> Result<(ReflectionProbe, u32), String> {
    decode(descriptor, radiance).map(|(probe, width, _)| (probe, width / 4))
}

fn decode(descriptor: &[u8], radiance: &[u8]) -> Result<(ReflectionProbe, u32, Vec<f32>), String> {
    let file: LightingFile = ron::de::from_bytes(descriptor).map_err(|error| format!("invalid reflection probe descriptor: {error}"))?;
    let probe = file.probe.validate()?;
    if digest(radiance) != file.radiance_sha256 { return Err("reflection probe radiance does not match the descriptor".into()); }
    let (width, height, rgba) = crate::textures::env_ibl::decode_hdr_bounded(radiance, [WIDTH, HEIGHT])
        .map_err(|error| format!("invalid reflection probe radiance: {error}"))?;
    if !matches!(width, 128 | 256 | 512) || height != width / 2 { return Err(format!("invalid reflection probe radiance dimensions {width}×{height}")); }
    Ok((probe, width, rgba))
}

pub(super) fn load(renderer: &SceneRenderer, scene: &Path) -> Result<Option<ResidentReflectionProbe>, String> {
    let [config, hdr] = reflection_probe_paths(scene);
    let descriptor = match fs::read(&config) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", config.display())),
    };
    let radiance = fs::read(&hdr).map_err(|error| format!("{}: {error}", hdr.display()))?;
    let (probe, width, rgba) = decode(&descriptor, &radiance).map_err(|error| format!("{}: {error}", config.display()))?;
    let blob = crate::textures::env_ibl::prepare_hdr_pyramid(width, width / 2, &rgba, WIDTH, MIPS, None).ok_or("invalid reflection probe radiance")?;
    let texture = renderer.gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("baked reflection probe"),
        size: wgpu::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
        mip_level_count: MIPS, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[],
    });
    crate::textures::upload_hdr_pyramid(&renderer.gpu, &texture, &blob);
    Ok(Some(ResidentReflectionProbe { probe, view: texture.create_view(&Default::default()) }))
}

impl SceneRenderer {
    pub fn new_probe_baker() -> Result<Self, String> {
        let gpu = me_gpu::GpuDevice::new_headless(Default::default()).map_err(|error| error.to_string())?;
        Ok(Self::with_project_startup(gpu, wgpu::TextureFormat::Rgba16Float, None))
    }

    pub fn capture_reflection_probe(&mut self, source: &ExtractedScene, probe: ReflectionProbe, resolution: u32) -> Result<Vec<[f32; 3]>, String> {
        let probe = probe.validate()?;
        validate_resolution(resolution)?;
        let target = OffscreenCaptureTarget::try_new_hdr(&self.gpu, resolution, resolution).map_err(|error| error.to_string())?;
        let mut scene = source.clone();
        scene.active_camera = None;
        scene.aspect = 1.0;
        scene.debug_mode = DebugViewMode::Lit;
        scene.env.background_enabled = true;
        scene.env.background_intensity = Some(1.0);
        scene.env.bloom_enabled = false;
        scene.env.ssao_enabled = false;
        scene.env.fog_enabled = false;
        let mut faces = Vec::with_capacity(FACES.len());
        for (forward, up) in FACES {
            scene.camera = ExtractedCamera::from_pose_perspective(probe.position.into(), forward, up, 90.0, 1.0, 0.025, 1000.0);
            let frame = FrameTarget { color: &target.view, depth: None, size: [resolution; 2], format: target.format };
            self.render_urp_probe(&scene, frame);
            let bytes = target.readback_rgba16f(&self.gpu).map_err(|error| error.to_string())?;
            faces.push(bytes.as_chunks::<8>().0.iter().map(|pixel| [
                decode_f16([pixel[0], pixel[1]]), decode_f16([pixel[2], pixel[3]]), decode_f16([pixel[4], pixel[5]]),
            ]).collect::<Vec<_>>());
        }
        Ok(equirectangular(&faces, resolution))
    }
}

fn validate_resolution(resolution: u32) -> Result<(), String> {
    if matches!(resolution, 32 | 64 | 128) { Ok(()) } else { Err("reflection probe resolution must be 32, 64, or 128".into()) }
}

fn decode_f16(bytes: [u8; 2]) -> f32 {
    let bits = u16::from_le_bytes(bytes);
    if bits & 0x8000 != 0 { return 0.0; }
    let fraction = f32::from(bits & 1023);
    match bits >> 10 {
        0 => fraction * 2.0f32.powi(-24),
        31 => if fraction == 0.0 { 65504.0 } else { 0.0 },
        exponent => (1.0 + fraction / 1024.0) * 2.0f32.powi(i32::from(exponent) - 15),
    }
}

fn equirectangular(faces: &[Vec<[f32; 3]>], resolution: u32) -> Vec<[f32; 3]> {
    use std::f32::consts::{PI, TAU};
    let (width, height) = (resolution * 4, resolution * 2);
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        let (sin_lat, cos_lat) = (PI * (y as f32 + 0.5) / height as f32).sin_cos();
        for x in 0..width {
            let (sin_lon, cos_lon) = (TAU * ((x as f32 + 0.5) / width as f32 - 0.5)).sin_cos();
            pixels.push(sample_faces(faces, resolution, Vec3::new(sin_lat * cos_lon, cos_lat, sin_lat * sin_lon)));
        }
    }
    pixels
}

fn face_for(direction: Vec3) -> (usize, Vec3, Vec3, f32) {
    let mut selected = (0, Vec3::X, Vec3::Y, f32::NEG_INFINITY);
    for (index, (forward, up)) in FACES.into_iter().enumerate() {
        let depth = direction.dot(forward);
        if depth > selected.3 { selected = (index, forward.cross(up), up, depth); }
    }
    selected
}

fn sample_faces(faces: &[Vec<[f32; 3]>], resolution: u32, direction: Vec3) -> [f32; 3] {
    let (index, right, up, depth) = face_for(direction);
    let extent = resolution as f32;
    let pixel = |axis: f32| (axis * 0.5 + 0.5) * extent - 0.5;
    let x = pixel(direction.dot(right) / depth);
    let y = pixel(-direction.dot(up) / depth);
    let tx = x - x.floor();
    let ty = y - y.floor();
    let (x, y) = (x.floor() as i32, y.floor() as i32);
    let fetch = |x: i32, y: i32| {
        if (0..resolution as i32).contains(&x) && (0..resolution as i32).contains(&y) {
            return faces[index][y as usize * resolution as usize + x as usize];
        }
        let ray = FACES[index].0 + right * (2.0 * (x as f32 + 0.5) / extent - 1.0) - up * (2.0 * (y as f32 + 0.5) / extent - 1.0);
        let (face, right, up, depth) = face_for(ray);
        let clamp = |axis: f32| (pixel(axis).round() as i32).clamp(0, resolution as i32 - 1) as usize;
        faces[face][clamp(-ray.dot(up) / depth) * resolution as usize + clamp(ray.dot(right) / depth)]
    };
    let [a, b, c, d] = [fetch(x, y), fetch(x + 1, y), fetch(x, y + 1), fetch(x + 1, y + 1)];
    std::array::from_fn(|i| (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflection_probe_pair_preserves_resolution_and_rejects_mismatches() {
        let probe = ReflectionProbe { position: [-1.5, 2.0, 3.0], radius: 5.5 };
        for resolution in [32, 64, 128] {
            let [descriptor, mut hdr] = encode_reflection_probe(probe, resolution, &vec![[2.0, 0.4, 1.0]; (8 * resolution * resolution) as usize]).unwrap();
            let (decoded, size) = validate_reflection_probe(&descriptor, &hdr).unwrap();
            assert_eq!((decoded.position, decoded.radius, size), (probe.position, probe.radius, resolution));
            let invalid = LightingFile { probe: ReflectionProbe { radius: 0.0, ..probe }, radiance_sha256: digest(&hdr) };
            assert!(validate_reflection_probe(ron::to_string(&invalid).unwrap().as_bytes(), &hdr).unwrap_err().contains("positive radius"));
            hdr.pop();
            assert!(validate_reflection_probe(&descriptor, &hdr).unwrap_err().contains("does not match"));
        }
        assert!(encode_reflection_probe(probe, 64, &[]).is_err());
    }

    #[test]
    fn reflection_probe_pair_rejects_invalid_hdr_even_when_digest_matches() {
        let check = |hdr: &[u8]| {
            let file = LightingFile { probe: ReflectionProbe { position: [0.0; 3], radius: 1.0 }, radiance_sha256: digest(hdr) };
            let err = validate_reflection_probe(ron::to_string(&file).unwrap().as_bytes(), hdr).unwrap_err();
            assert!(err.contains("invalid reflection probe radiance"), "{err}");
        };
        check(b"not HDR");
        for (w, h) in [(128, 32), (64, 32), (1024, 512)] {
            let mut hdr = Vec::new();
            HdrEncoder::new(&mut hdr).encode(&vec![Rgb([0.0; 3]); w * h], w, h).unwrap();
            check(&hdr);
        }
    }

    #[test]
    fn reflection_probe_faces_match_camera_axes_and_blend_edges() {
        let resolution = 32;
        let faces: Vec<_> = FACES.iter().enumerate().map(|(index, _)| vec![[2.0 + index as f32, 0.0, 0.0]; (resolution * resolution) as usize]).collect();
        for (index, (axis, _)) in FACES.into_iter().enumerate() {
            assert_eq!(sample_faces(&faces, resolution, axis), [2.0 + index as f32, 0.0, 0.0]);
        }
        assert_eq!(sample_faces(&faces, resolution, Vec3::X + Vec3::Z), [4.0, 0.0, 0.0]);
        assert_eq!(reflection_probe_paths(Path::new("Main.mscene.ron")), reflection_probe_paths(Path::new("Main.mscene.bin")));
    }

    #[test]
    fn reflection_probe_capture_preserves_linear_hdr() {
        let mut renderer = SceneRenderer::new_probe_baker().unwrap();
        let blob = crate::prepare_environment_hdr_f16(1, 1, &[4.0, 2.0, 1.0, 1.0]).unwrap();
        renderer.upload_environment_hdr_f16(&blob);
        let mut scene = ExtractedScene::default();
        scene.env.exposure_ev = -4.0;
        let probe = ReflectionProbe { position: [0.0; 3], radius: 3.0 };
        let pixels = renderer.capture_reflection_probe(&scene, probe, 32).unwrap();
        assert_eq!(pixels.len(), 128 * 64);
        assert!(pixels.iter().flatten().zip([4.0, 2.0, 1.0].into_iter().cycle()).all(|(actual, expected)| (actual - expected).abs() < 0.01));
    }
}

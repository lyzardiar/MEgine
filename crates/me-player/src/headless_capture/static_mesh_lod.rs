//! Player replay for the shared static-mesh LOD count and archive fixtures.

mod evidence;
mod plan;
mod session;

use crate::{args::Options, frame_debug_capture, platformer_capture::write_json, write_png};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::lod_draw_evidence::LodFrameDrawEvidence;
use plan::{Archive, Frame, Manifest, Plan, ReplayCamera, Target};
use serde_json::{Value, json};
use session::Session;
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, sync::Arc};

pub(super) fn run(project: &Path, plan_path: &Path, options: &Options) -> Result<(), String> {
    let capture_parent = options.capture.as_deref().and_then(Path::parent).filter(|path| !path.as_os_str().is_empty());
    let output = capture_parent.or(options.frame_debug_capture.as_deref()).unwrap_or(Path::new("."));
    let debug = options.frame_debug_capture.clone().unwrap_or_else(|| output.join("frame-debug"));
    let mut report = json!({"schema_version": 1, "plan": me_project::cache_paths::to_display_path(plan_path), "frames": [], "reopens": []});
    let result = execute(project, plan_path, options, output, &debug, &mut report);
    report["exit_code"] = json!(u8::from(result.is_err()));
    report["error"] = json!(result.as_ref().err());
    write_json(&output.join("player-frames.json"), &report)?;
    result
}

fn execute(project: &Path, plan_path: &Path, options: &Options, output: &Path, debug: &Path, report: &mut Value) -> Result<(), String> {
    let plan: Plan = plan::read(plan_path)?;
    if plan.schema_version != 1 || plan.frames.is_empty() { return Err("LOD plan requires schema_version 1 and at least one frame".into()); }
    let manifest_path = plan.manifest(plan_path, project);
    let mut manifest: Manifest = plan::read(&manifest_path)?;
    if manifest.schema_version != 1 { return Err("LOD project manifest requires schema_version 1".into()); }
    if let Some(root) = &mut manifest.legacy_project { *root = plan::relative_to(&manifest_path, root); }
    let project = manifest.project.as_ref().map_or_else(|| project.to_owned(), |root| plan::relative_to(&manifest_path, root));
    report["project_manifest"] = json!(me_project::cache_paths::to_display_path(&manifest_path));
    report["plan_blake3"] = json!(fingerprint(plan_path)?);
    let streams = streams(&plan.frames)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: options.no_gpu_timestamps, ..Default::default() })
        .map_err(|error| format!("initialize Player LOD headless GPU: {error}"))?;
    report["adapter"] = json!(gpu.caps.adapter_name);
    report["backend"] = json!(format!("{:?}", gpu.caps.backend));
    let rows = report["frames"].as_array_mut().ok_or("missing LOD report rows")?;
    rows.resize(plan.frames.len(), Value::Null);
    let mut surfaces = HashMap::new();
    let mut last: Option<(usize, PathBuf, PathBuf)> = None;
    for stream in streams {
        let first = &plan.frames[stream[0]];
        let mut session = Session::open(&project, &manifest, first.archive, first.viewport, &gpu)
            .map_err(|error| format!("open {} {:?} {:?}: {error}", first.case, first.archive, first.target))?;
        for index in stream {
            let frame = &plan.frames[index];
            let label = format!("{index:03}-{}-{}-{}", frame.case, frame.frame, frame.target.label());
            let mut row = json!({"case": frame.case, "frame": frame.frame, "target": frame.target, "archive": frame.archive, "scene": me_project::cache_paths::to_display_path(&session.scene),
                "sequence": frame.sequence, "depth": frame.depth, "half_height": frame.half_height, "viewport": frame.viewport,
                "expected": frame.expected(), "suspended": frame.viewport.contains(&0)});
            let result = (|| {
                session.advance(frame)?;
                row["simulation_frame"] = json!(session.app.world.resource::<me_app::Time>().frame_count);
                if frame.viewport.contains(&0) {
                    let empty = LodFrameDrawEvidence { target: frame.target.debug_view(), target_size: frame.viewport, camera: None, lod_view: None, passes: Vec::new() };
                    let expected = frame.expected();
                    if expected.level.is_some() || expected.coverage.is_some() || [expected.forward_triangles, expected.main_shadow_triangles, expected.local_shadow_triangles]
                        .into_iter().flatten().any(|triangles| triangles != 0) { return Err("zero-area sample expects camera selection or draws".into()); }
                    row["normal"] = json!(empty);
                    row["debug"] = json!(empty);
                    row["normal_pass_triangles"] = json!([]);
                    row["debug_pass_triangles"] = json!([]);
                    return Ok(());
                }
                let normal_path = output.join("player-samples").join(&label).with_extension("png");
                let debug_path = debug.join("samples").join(&label);
                let witness = capture(&mut session, &gpu, frame, &manifest, options.replay_step, output, &normal_path, &debug_path, &mut row)?;
                surfaces.insert(index, witness);
                if last.as_ref().is_none_or(|(previous, ..)| index > *previous) { last = Some((index, normal_path, debug_path)); }
                Ok::<(), String>(())
            })();
            row["error"] = json!(result.as_ref().err());
            rows[index] = row;
            result.map_err(|error| format!("{} frame {} {:?}: {error}", frame.case, frame.frame, frame.target))?;
        }
    }
    let samples = rows.len();
    check_reopens(&plan.frames, &surfaces, report["reopens"].as_array_mut().ok_or("missing reopen report rows")?)?;
    if let Some((_, normal, frozen)) = last {
        if let Some(path) = &options.capture { copy(&normal, path)?; }
        if options.frame_debug_capture.is_some() {
            for file in ["preview.png", "report.ron"] { copy(&frozen.join(file), &debug.join(file))?; }
        }
    }
    println!("me-player static mesh LOD capture OK -> {} ({samples} samples)", output.join("player-frames.json").display());
    Ok(())
}

fn streams(frames: &[Frame]) -> Result<Vec<Vec<usize>>, String> {
    let mut keys = HashMap::new();
    let mut seen = HashSet::new();
    let mut streams: Vec<Vec<usize>> = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        frame.check().map_err(|error| format!("plan sample {index}: {error}"))?;
        let key = (&frame.case, frame.archive, frame.target, &frame.sequence);
        if !seen.insert((key, frame.frame)) { return Err(format!("duplicate LOD sample {} frame {} {:?}", frame.case, frame.frame, frame.target)); }
        if frame.reset { keys.remove(&key); }
        let stream = *keys.entry(key).or_insert_with(|| { streams.push(Vec::new()); streams.len() - 1 });
        if let Some(&previous) = streams[stream].last() && frames[previous].frame >= frame.frame {
            return Err(format!("{} {:?} frame numbers must advance within a continuous sequence", frame.case, frame.target));
        }
        streams[stream].push(index);
    }
    Ok(streams)
}

struct Witness { normal: LodFrameDrawEvidence, rgba_hash: blake3::Hash }

fn capture(session: &mut Session, gpu: &Arc<GpuDevice>, frame: &Frame, manifest: &Manifest, requested: Option<u32>, root: &Path, normal_path: &Path, debug_path: &Path, row: &mut Value) -> Result<Witness, String> {
    let group = manifest.group;
    let size = frame.viewport;
    let target = frame.target.debug_view();
    let (rgba, normal) = session.presentation.capture_lod_draws(&mut session.app, gpu, size, target)?;
    write_png(normal_path, &rgba, size[0], size[1])?;
    row["normal"] = json!(normal);
    row["normal_png"] = image_evidence(root, normal_path, size, &rgba)?;
    row["normal_pass_triangles"] = pass_triangles(&normal);
    let mut frozen = session.presentation.freeze_frame_for(&mut session.app, gpu, size, target)?;
    let debug = LodFrameDrawEvidence::from_frozen(frozen.report());
    row["debug"] = json!(debug);
    row["debug_pass_triangles"] = pass_triangles(&debug);
    let replay_camera = frame.replay_camera.or_else(|| (frame.case == "LD-06" && frame.freeze).then_some(ReplayCamera {
        target: if frame.target == Target::Game { Target::Scene } else { Target::Game }, depth: 2.0,
        half_height: (frame.target == Target::Game).then_some(2.0),
    }));
    let camera = replay_camera.map(|_| session.camera()).transpose()?;
    let replay = (|| {
        if let Some(move_to) = replay_camera {
            session.set_camera(move_to.target, move_to.depth, move_to.half_height)?;
            session.canvas.refresh(&mut session.app);
            let (moved_rgba, moved) = session.presentation.capture_lod_draws(&mut session.app, gpu, size, move_to.target.debug_view())?;
            let moved_path = debug_path.join("after-camera-change.png");
            write_png(&moved_path, &moved_rgba, size[0], size[1])?;
            let selected = moved.lod_view.as_ref().and_then(|view| view.selections.iter().find(|selection| selection.group_stable_id == Some(group)));
            row["after_camera_change"] = json!(moved);
            row["after_camera_change_png"] = json!(evidence_path(root, &moved_path));
            let retained = evidence::forward_indices(&debug, group);
            row["retained_forward_indices"] = json!(retained);
            if moved.camera == normal.camera || selected.is_none_or(|selection| selection.effective_level != Some(0))
                || evidence::forward_indices(&moved, group) != 360 || retained != 144 {
                return Err("freeze proof requires 360 live LOD0 indices and 144 frozen LOD1 indices".into());
            }
        }
        let (last_rgba, last_size, _, last) = session.presentation.replay_frame_debug(gpu, &mut frozen, None)?;
        if last_size != size { return Err("last replay changed viewport size".into()); }
        let delta = evidence::max_delta(&rgba, &last_rgba)?;
        let changed_pixels = rgba.chunks_exact(4).zip(last_rgba.chunks_exact(4)).filter(|(a, b)| a != b).count();
        let last_path = debug_path.join("last.png");
        write_png(&last_path, &last_rgba, size[0], size[1])?;
        let image = image_evidence(root, &last_path, size, &last_rgba)?;
        let (selected, selected_size, step) = if let Some(step) = requested.filter(|step| *step != last) {
            let (rgba, size, step, _) = session.presentation.replay_frame_debug(gpu, &mut frozen, Some(step))?;
            (rgba, size, step)
        } else { (last_rgba, last_size, last) };
        frame_debug_capture::write(debug_path, frozen.report(), &selected, selected_size)?;
        row["debug_ron"] = json!(evidence_path(root, &debug_path.join("report.ron")));
        row["debug_png"] = json!(evidence_path(root, &debug_path.join("preview.png")));
        row["replay"] = json!({"step": step, "last_step": last, "max_channel_delta": delta, "changed_pixels": changed_pixels,
            "image": image, "camera_changed": replay_camera.is_some()});
        if delta != 0 { return Err(format!("normal frame and last frozen step differ by {delta}")); }
        Ok::<(), String>(())
    })();
    if let Some(camera) = camera { session.restore_camera(camera); }
    replay?;
    evidence::compare(&normal, &debug)?;
    evidence::validate(frame, &normal, manifest)?;
    Ok(Witness { rgba_hash: blake3::hash(&rgba), normal })
}

fn check_reopens(frames: &[Frame], witnesses: &HashMap<usize, Witness>, reopens: &mut Vec<Value>) -> Result<(), String> {
    for (index, frame) in frames.iter().enumerate().filter(|(_, frame)| matches!(frame.archive, Archive::ReopenedRon | Archive::ReopenedBin | Archive::LegacyBin)) {
        let reference_archive = if frame.archive.legacy() { Archive::LegacyRon } else { Archive::Counting };
        let (reference_index, reference) = frames.iter().enumerate().find(|(_, reference)| reference.archive == reference_archive
            && (frame.archive.legacy() || matches!(reference.case.as_str(), "LD-01" | "LD-02")) && reference.target == frame.target
            && (frame.archive.legacy() || frame.sequence.as_ref().is_none_or(|case| case == &reference.case && frame.frame == reference.frame))
            && reference.viewport == frame.viewport && reference.depth == frame.depth && reference.half_height == frame.half_height)
            .ok_or_else(|| format!("{:?} frame {} {:?} has no matching source-camera sample", frame.archive, frame.frame, frame.target))?;
        let actual = witnesses.get(&index).ok_or("reopened frame lacks ordinary evidence")?;
        let expected = witnesses.get(&reference_index).ok_or("archive reference lacks ordinary evidence")?;
        let same_draws = evidence::equal_draw_sequence(&actual.normal, &expected.normal, false);
        let same_rgba = actual.rgba_hash == expected.rgba_hash;
        reopens.push(json!({"archive": frame.archive, "case": frame.case, "frame": frame.frame, "target": frame.target,
            "reference_archive": reference.archive, "reference_case": reference.case, "reference_frame": reference.frame,
            "same_draw_sequence": same_draws, "same_rgba": same_rgba}));
        if !same_draws || !same_rgba { return Err(format!("{:?} frame {} {:?} changed the ordinary draw sequence or pixels", frame.archive, frame.frame, frame.target)); }
    }
    Ok(())
}

fn fingerprint(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

fn image_evidence(root: &Path, path: &Path, size: [u32; 2], rgba: &[u8]) -> Result<Value, String> {
    Ok(json!({"path": evidence_path(root, path), "size": size, "rgba_blake3": blake3::hash(rgba).to_hex().as_str(), "png_blake3": fingerprint(path)?}))
}

fn evidence_path<'a>(root: &Path, path: &'a Path) -> &'a Path { path.strip_prefix(root).unwrap_or(path) }

fn pass_triangles(frame: &LodFrameDrawEvidence) -> Value {
    json!(frame.passes.iter().map(|pass| json!({"pass_index": pass.pass_index, "label": pass.label, "kind": pass.kind,
        "all_triangles": pass.draws.iter().map(|draw| draw.triangles()).sum::<u64>(), "lod_triangles": pass.lod_triangles()})).collect::<Vec<_>>())
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    crate::create_output_parent(to)?;
    fs::copy(from, to).map(|_| ()).map_err(|error| format!("publish {}: {error}", to.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(index: u32, target: Target, reset: bool) -> Frame {
        serde_json::from_value(json!({"case": "LD-01", "frame": index, "target": target, "reset": reset, "depth": 3, "half_height": 2,
            "viewport": [160, 100], "forward_triangles": 48, "main_shadow_triangles": 48, "level": 1, "coverage": 0.3})).unwrap()
    }

    #[test]
    fn static_mesh_lod_separates_camera_streams_and_explicit_resets() {
        let frames = [frame(0, Target::Game, false), frame(0, Target::Scene, false), frame(1, Target::Scene, false),
            frame(1, Target::Game, true), frame(2, Target::Game, false)];
        assert_eq!(streams(&frames).unwrap(), [vec![0], vec![1, 2], vec![3, 4]]);
        assert!(streams(&[frame(0, Target::Game, false), frame(0, Target::Game, true)]).is_err());
    }
}

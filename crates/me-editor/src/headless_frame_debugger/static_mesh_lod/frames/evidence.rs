use super::super::{Editor, Result, fixture, plan::{Archive, Plan, Sample, View}, require};
use me_render::lod_draw_evidence::{GeometryDrawEvidence, GeometryPassKind, LodFrameDrawEvidence};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Serialize)]
pub(super) struct SampleEvidence {
    #[serde(flatten)]
    sample: Sample,
    expected: super::super::plan::Expected,
    simulation_frame: u64,
    viewport_order: usize,
    pub ordinary: Option<LodFrameDrawEvidence>,
    pub ordinary_frame: Option<ImageEvidence>,
    pub ordinary_counts: Vec<PassCounts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<WorkspaceView>,
    pub debug: Option<LodFrameDrawEvidence>,
    pub debug_counts: Vec<PassCounts>,
    pub debug_report: Option<String>,
    pub replay: Option<ReplayEvidence>,
    pub replay_other_view: Option<LodFrameDrawEvidence>,
    pub retained_forward_indices: Option<u64>,
    pub suspended: bool,
}

impl SampleEvidence {
    pub fn new(sample: &Sample, simulation_frame: u64, viewport_order: usize) -> Self {
        Self { sample: sample.clone(), expected: sample.expected(), simulation_frame, viewport_order, ordinary: None, ordinary_frame: None,
            ordinary_counts: Vec::new(), workspace: None, debug: None, debug_counts: Vec::new(), debug_report: None, replay: None, replay_other_view: None,
            retained_forward_indices: None, suspended: false }
    }
}

#[derive(Clone, Serialize)]
pub(in super::super) struct ImageEvidence { path: String, size: [u32; 2], rgba_blake3: String, png_blake3: String }

#[derive(Serialize)]
pub(super) struct WorkspaceView {
    pub image: ImageEvidence,
    pub view_id: u32,
    pub viewport_rect: [f32; 4],
    pub hud: Option<crate::lod_viewport::LodHudPaint>,
}

#[derive(Serialize)]
pub(super) struct ReplayEvidence { last_step: usize, image: ImageEvidence, changed_pixels: usize, max_channel_difference: u8 }

#[derive(Serialize)]
pub(in super::super) struct PassCounts { pass: String, draw_count: usize, triangles: u64, lod_triangles: u64 }

pub(in super::super) fn count(frame: &LodFrameDrawEvidence) -> Vec<PassCounts> {
    frame.passes.iter().map(|pass| PassCounts { pass: pass.label.clone(), draw_count: pass.draws.len(),
        triangles: pass.draws.iter().map(GeometryDrawEvidence::triangles).sum(), lod_triangles: pass.lod_triangles_for(fixture::GROUP) }).collect()
}

pub(in super::super) fn save_image(captures: &Path, file: &str, image: &image::RgbaImage) -> Result<ImageEvidence> {
    let path = captures.join(file);
    image.save(&path)?;
    Ok(ImageEvidence { path: format!("editor-captures/{file}"), size: [image.width(), image.height()],
        rgba_blake3: blake3::hash(image.as_raw()).to_hex().to_string(), png_blake3: fixture::fingerprint(&path)? })
}

pub(in super::super) fn save_workspace(editor: &Editor, captures: &Path, file: &str) -> Result<ImageEvidence> {
    let pixels = editor.target.readback_rgba8(&editor.gpu)?;
    let image = super::super::super::rgba([editor.target.width, editor.target.height], pixels)?;
    save_image(captures, file, &image)
}

pub(super) fn replay(captures: &Path, prefix: &str, last_step: usize, ordinary: &image::RgbaImage, replay: &image::RgbaImage) -> Result<ReplayEvidence> {
    let image = save_image(captures, &format!("{prefix}-replay.png"), replay)?;
    let (changed_pixels, max_channel_difference) = super::super::super::pixel_delta(ordinary, replay)?;
    Ok(ReplayEvidence { last_step, image, changed_pixels, max_channel_difference })
}

pub(super) fn check_sample(sample: &Sample, row: &SampleEvidence, index_sha256: [&str; 3]) -> Result {
    if sample.viewport.contains(&0) {
        return require(row.suspended && row.ordinary.is_none() && row.debug.is_none() && row.replay.is_none(), "zero-area evidence was not suspended");
    }
    let normal = row.ordinary.as_ref().ok_or("missing ordinary draw evidence")?;
    let debug = row.debug.as_ref().ok_or("missing debug draw evidence")?;
    require(row.ordinary_frame.is_some() && row.debug_report.is_some(), "missing ordinary PNG or debug RON")?;
    for frame in [normal, debug] { check_draws(sample, frame, index_sha256)?; }
    require(normal.camera == debug.camera && draw_signature(normal) == draw_signature(debug), "ordinary and debugger camera or ordered DrawIndexed submissions diverged")?;
    require(normal.lod_view.as_ref().map(|view| &view.selections) == debug.lod_view.as_ref().map(|view| &view.selections), "ordinary and debugger LOD selections diverged")?;
    let replay = row.replay.as_ref().ok_or("missing final replay evidence")?;
    require(replay.max_channel_difference == 0, format!("last replay differs from ordinary pixels, max channel difference {}", replay.max_channel_difference))
}

fn check_draws(sample: &Sample, frame: &LodFrameDrawEvidence, index_sha256: [&str; 3]) -> Result {
    let camera = frame.camera.as_ref().ok_or("ordinary or debug encoder omitted the actual camera")?;
    let projection = if sample.target == View::Scene || sample.half_height.is_some() { me_render::CameraProjection::Orthographic }
        else { me_render::CameraProjection::Perspective };
    require(frame.target == sample.target.debug_target() && frame.target_size == sample.viewport && camera.projection == projection, "wrong viewport, size, or camera projection")?;
    let count_passes = |test: fn(GeometryPassKind) -> bool| frame.passes.iter().filter(|pass| test(pass.kind)).count();
    require(count_passes(|kind| kind == GeometryPassKind::Forward) == 1
        && count_passes(|kind| matches!(kind, GeometryPassKind::DirectionalShadow { .. })) > 0, "encoder omitted Forward or directional shadow pass")?;
    require(frame.passes.iter().flat_map(|pass| &pass.draws).all(|draw| draw.source.is_some_and(|source| source.renderer_stable_id.is_some())), "indexed geometry is missing a stable Renderer identity")?;
    if sample.archive.legacy() {
        require(frame.lod_view.is_none() && frame.passes.iter().all(|pass| pass.draws.iter().all(|draw| draw.lod.is_none())), "legacy fixture unexpectedly selected a LOD")?;
        for pass in frame.passes.iter().filter(|pass| !matches!(pass.kind, GeometryPassKind::LocalShadow { .. })) {
            let ids: Vec<_> = pass.draws.iter().filter(|draw| draw.triangles() == 12).filter_map(|draw| draw.source?.renderer_stable_id).collect();
            require(pass.draws.len() == 2 && ids.len() == 2 && ids.contains(&10) && ids.contains(&11), "legacy pass must submit both independent built-in cubes, 12 triangles each")?;
        }
        return Ok(());
    }

    let expected = sample.expected();
    let view = frame.lod_view.as_ref().ok_or("missing view-local LOD report")?;
    let selection = view.selections.iter().find(|entry| entry.group_stable_id == Some(fixture::GROUP)).ok_or("missing count fixture LOD group")?;
    let coverage = expected.coverage.ok_or("missing expected LOD coverage")?;
    let requested = expected.requested_level.or_else(|| [0.5, 0.25, 0.0625].iter().position(|threshold| coverage >= *threshold));
    let status = expected.status.as_deref().unwrap_or(match (requested, expected.level) {
        (None, None) => "CulledByThreshold", (Some(_), None) => "NoUsableLevels", (a, b) if a != b => "Fallback", _ => "Selected",
    });
    let tolerance = if [0.5, 0.25, 0.0625].contains(&coverage) { 0.0 } else { 1e-6 };
    require(selection.coverage.is_some_and(|actual| (actual - coverage).abs() <= tolerance) && selection.requested_level == requested
        && selection.effective_level == expected.level && selection.status == status && selection.preview.is_none(),
        format!("unexpected LOD selection: coverage {:?}, request {:?}, effective {:?}, status {}", selection.coverage, selection.requested_level, selection.effective_level, selection.status))?;
    require(view.projection_rect == Some([0, 0, i64::from(sample.viewport[0]), i64::from(sample.viewport[1])]), "LOD selection used an unexpected projection rect")?;
    if let Some(visible) = expected.color_visible { require(selection.color_visible == Some(visible), "LOD color frustum result differs from the expected visibility")?; }
    if let Some(unavailable) = &expected.unavailable {
        require(unavailable.len() == selection.unavailable_levels.len() && selection.unavailable_levels.iter().all(|level| {
            let Some(reason) = unavailable.get(&level.level) else { return false; };
            level.member_issues.len() == 1 && level.member_issues[0] == (fixture::FINE + level.level as u64, reason.clone())
        }), format!("unexpected unavailable levels: {:?}", selection.unavailable_levels))?;
    }

    let mut counts = [0_u64; 3];
    for pass in &frame.passes {
        let grouped = |draw: &&GeometryDrawEvidence| draw.lod.is_some_and(|lod| lod.group_stable_id == Some(fixture::GROUP));
        let index = match pass.kind { GeometryPassKind::Forward => 0, GeometryPassKind::DirectionalShadow { .. } => 1, GeometryPassKind::LocalShadow { .. } => 2 };
        require(pass.draws.iter().filter(grouped).count() <= 1, "fixture group submitted more than one indexed draw in a pass")?;
        for draw in pass.draws.iter().filter(grouped) {
            let lod = draw.lod.unwrap();
            let source = draw.source.ok_or("LOD draw omitted actual mesh identity")?;
            require(Some(lod.effective_level) == expected.level && lod.requested_level == requested && lod.member_stable_id == fixture::FINE + lod.effective_level as u64
                && source.renderer_stable_id == Some(lod.member_stable_id) && source.mesh_identity == lod.mesh_identity
                && source.index_sha256.iter().map(|byte| format!("{byte:02x}")).collect::<String>() == index_sha256[lod.effective_level],
                "LOD indexed Draw provenance disagrees with selection or uploaded mesh")?;
            if let Some(mode) = expected.cast_shadows {
                require(source.cast_shadows == me_render::ShadowCastingMode::from(mode) as u8, "encoded shadow mode differs from the plan")?;
            }
            if index != 0 && (expected.two_sided || sample.case == "LD-06") {
                let point = sample.case == "LD-06" && index == 2;
                let (pipeline, cull) = match (point, expected.two_sided) {
                    (true, true) => ("me-render-point-shadow-2s-pipe", None),
                    (true, false) => ("me-render-point-shadow-pipe", Some("Back")),
                    (false, true) => ("me-render-shadow-2s-pipe", None),
                    (false, false) => ("me-render-shadow-pipe", Some("Back")),
                };
                require(draw.pipeline == pipeline && draw.cull_mode.as_deref() == cull,
                    format!("unexpected shadow pipeline or cull mode in {}: {:?}, expected {pipeline} {cull:?}", pass.label, (draw.pipeline.as_str(), &draw.cull_mode)))?;
            }
            counts[index] += draw.triangles();
        }
    }
    let expected_counts = [expected.forward_triangles.unwrap_or(0), expected.main_shadow_triangles.unwrap_or(0), expected.local_shadow_triangles.unwrap_or(0)];
    require(counts == expected_counts, format!("Forward/CSM/local triangles {counts:?}, expected {expected_counts:?}"))?;
    if sample.archive != Archive::Counting {
        require(frame.passes.iter().filter(|pass| pass.kind == GeometryPassKind::Forward).flat_map(|pass| &pass.draws).any(|draw| {
            draw.lod.is_none() && draw.triangles() == 12 && draw.source.is_some_and(|source| source.renderer_stable_id == Some(fixture::RECEIVER))
        }), "new archive lost the independent Renderer draw")?;
    }
    Ok(())
}

fn draw_signature(frame: &LodFrameDrawEvidence) -> Vec<(&str, GeometryPassKind, Vec<GeometryDrawEvidence>)> {
    frame.passes.iter().map(|pass| (pass.label.as_str(), pass.kind, pass.draws.iter().cloned().map(|mut draw| {
        // The report retains event IDs and ECS handles. Stable Renderer IDs identify the same sequence across archive reloads.
        draw.event_id = 0;
        draw.entity_bits = 0;
        draw
    }).collect())).collect()
}

pub(super) fn lod_forward_indices(frame: &LodFrameDrawEvidence) -> u64 {
    frame.passes.iter().filter(|pass| pass.kind == GeometryPassKind::Forward).flat_map(|pass| &pass.draws)
        .filter(|draw| draw.lod.is_some_and(|lod| lod.group_stable_id == Some(fixture::GROUP)))
        .map(|draw| u64::from(draw.indices.1 - draw.indices.0)).sum()
}

pub(super) fn require_other_lod0(frame: &LodFrameDrawEvidence) -> Result {
    let selection = frame.lod_view.as_ref().and_then(|view| view.selections.iter().find(|entry| entry.group_stable_id == Some(fixture::GROUP)));
    require(selection.is_some_and(|entry| entry.effective_level == Some(0)) && lod_forward_indices(frame) == 360,
        "other viewport did not switch to LOD0 and submit 360 Forward indices")
}

pub(super) fn check_sequences(plan: &Plan, samples: &[SampleEvidence], reopens: &mut Vec<Value>) -> Result {
    let ld01: Vec<_> = plan.frames().filter(|frame| frame[0].case == "LD-01" && frame[0].archive == Archive::Counting)
        .map(|frame| frame.iter().map(|sample| sample.target).collect::<Vec<_>>()).collect();
    require(ld01.contains(&vec![View::Scene, View::Game]) && ld01.contains(&vec![View::Game, View::Scene]), "LD-01 requires both same-frame viewport orders")?;
    require(samples.iter().any(|row| row.sample.case == "LD-04" && row.sample.viewport == [400, 400] && row.sample.expected().forward_triangles == Some(0)
        && row.sample.expected().main_shadow_triangles == Some(48)), "missing LD-04 narrow Forward 0 / CSM 48 witness")?;
    require(samples.iter().any(|row| row.sample.case == "LD-04" && row.suspended), "missing LD-04 zero-area witness")?;
    if plan.presentation {
        require(samples.iter().filter(|row| row.sample.case == "LD-05").count() == 6, "presentation plan requires the six LD-05 transitions")?;
        return Ok(());
    }
    require(samples.iter().any(|row| row.retained_forward_indices == Some(144) && row.replay_other_view.is_some()), "missing LD-06 held-session replay witness")?;

    for archive in [Archive::ReopenedRon, Archive::ReopenedBin, Archive::LegacyBin] {
        let mut count = 0;
        for row in samples.iter().filter(|row| row.sample.archive == archive) {
            let reference = samples.iter().find(|other| {
                let expected_archive = if archive.legacy() { Archive::LegacyRon } else { Archive::Counting };
                let a = &row.sample;
                let b = &other.sample;
                b.archive == expected_archive && (archive.legacy() || matches!(b.case.as_str(), "LD-01" | "LD-02"))
                    && a.target == b.target && a.viewport == b.viewport && a.depth == b.depth && a.half_height == b.half_height
            }).ok_or_else(|| format!("{:?} frame {} has no matching source-camera sample", archive, row.sample.frame))?;
            let a = row.ordinary.as_ref().ok_or("missing reopened ordinary evidence")?;
            let b = reference.ordinary.as_ref().ok_or("missing reference ordinary evidence")?;
            let same_draws = draw_signature(a) == draw_signature(b);
            let same_image = row.ordinary_frame.as_ref().zip(reference.ordinary_frame.as_ref()).is_some_and(|(a, b)| a.rgba_blake3 == b.rgba_blake3);
            reopens.push(json!({"archive": archive, "case": row.sample.case, "frame": row.sample.frame, "target": row.sample.target,
                "reference_archive": reference.sample.archive, "reference_case": reference.sample.case, "reference_frame": reference.sample.frame,
                "same_draw_sequence": same_draws, "same_rgba": same_image}));
            require(same_draws && same_image, format!("{:?} changed the ordered submits or ordinary offscreen frame", archive))?;
            count += 1;
        }
        require(count > 0, format!("missing {:?} reopen evidence", archive))?;
    }
    Ok(())
}

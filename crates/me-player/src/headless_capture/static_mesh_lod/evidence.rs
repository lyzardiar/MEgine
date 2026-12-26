use super::plan::{Archive, Frame, Manifest, Target};
use me_render::lod_draw_evidence::{GeometryColorDecision, GeometryDrawEvidence, GeometryPassKind, LodFrameDrawEvidence};

pub(super) fn compare(normal: &LodFrameDrawEvidence, frozen: &LodFrameDrawEvidence) -> Result<(), String> {
    if normal.target != frozen.target || normal.target_size != frozen.target_size || normal.camera != frozen.camera {
        return Err("normal and frozen target/camera differ".into());
    }
    if normal.lod_view.as_ref().map(|view| &view.selections) != frozen.lod_view.as_ref().map(|view| &view.selections) {
        return Err("normal and frozen LOD selections differ".into());
    }
    if !equal_draw_sequence(normal, frozen, true) { return Err("normal and frozen indexed submissions differ".into()); }
    Ok(())
}

pub(super) fn equal_draw_sequence(a: &LodFrameDrawEvidence, b: &LodFrameDrawEvidence, same_world: bool) -> bool {
    a.passes.len() == b.passes.len() && a.passes.iter().zip(&b.passes).all(|(a, b)| {
        a.kind == b.kind && a.draws.len() == b.draws.len() && a.draws.iter().zip(&b.draws).all(|(a, b)| equal_draw(a, b, same_world))
    })
}

fn equal_draw(a: &GeometryDrawEvidence, b: &GeometryDrawEvidence, same_world: bool) -> bool {
    (!same_world || a.entity_bits == b.entity_bits) && a.indices == b.indices && a.instances == b.instances && a.base_vertex == b.base_vertex
        && a.index_offset_bytes == b.index_offset_bytes && a.pipeline == b.pipeline && a.cull_mode == b.cull_mode
        && a.source == b.source && a.lod == b.lod
}

pub(super) fn validate(frame: &Frame, evidence: &LodFrameDrawEvidence, manifest: &Manifest) -> Result<(), String> {
    let camera = evidence.camera.as_ref().ok_or("encoded frame has no camera evidence")?;
    let projection = if frame.target == Target::Scene || frame.half_height.is_some() { me_render::CameraProjection::Orthographic } else { me_render::CameraProjection::Perspective };
    if camera.projection != projection || evidence.target != frame.target.debug_view() || evidence.target_size != frame.viewport {
        return Err("encoded frame has the wrong camera projection, target or viewport".into());
    }
    if evidence.passes.iter().filter(|pass| pass.kind == GeometryPassKind::Forward).count() != 1
        || !evidence.passes.iter().any(|pass| matches!(pass.kind, GeometryPassKind::DirectionalShadow { .. })) {
        return Err("encoder omitted a Forward or directional shadow pass".into());
    }
    let group = manifest.group;
    if frame.archive.legacy() { return validate_legacy(evidence); }
    let expected = frame.expected();
    let view = evidence.lod_view.as_ref().ok_or("render did not publish an LOD view")?;
    if view.projection_rect != Some([0, 0, i64::from(frame.viewport[0]), i64::from(frame.viewport[1])]) {
        return Err("LOD selection did not use the full fixture viewport".into());
    }
    let selection = view.selections.iter().find(|selection| selection.group_stable_id == Some(group)).ok_or("render did not publish its LOD selection")?;
    let requested = expected.requested_level.or_else(|| expected.coverage.and_then(|coverage| [0.5, 0.25, 0.0625].into_iter().position(|threshold| coverage >= threshold)));
    if selection.effective_level != expected.level || selection.requested_level != requested {
        return Err(format!("LOD selection requested={:?} effective={:?}, expected requested={:?} effective={:?}",
            selection.requested_level, selection.effective_level, requested, expected.level));
    }
    let status = expected.status.as_deref().unwrap_or(match (requested, expected.level) {
        (None, None) => "CulledByThreshold", (Some(_), None) => "NoUsableLevels", (a, b) if a != b => "Fallback", _ => "Selected",
    });
    if selection.status != status { return Err(format!("LOD selection status {}, expected {status}", selection.status)); }
    if let Some(coverage) = expected.coverage {
        let tolerance = if [0.5, 0.25, 0.0625].contains(&coverage) { 0.0 } else { 1e-6 };
        if !selection.coverage.is_some_and(|measured| (coverage - measured).abs() <= tolerance) {
            return Err(format!("coverage {:?}, expected {coverage}", selection.coverage));
        }
    }
    if let Some(visible) = expected.color_visible && selection.color_visible != Some(visible) {
        return Err("LOD reference sphere reported a different frustum result".into());
    }
    if let Some(unavailable) = &expected.unavailable {
        if selection.unavailable_levels.len() != unavailable.len() || selection.unavailable_levels.iter().any(|level| {
            let member = manifest.members.get(level.level);
            let issue = level.member_issues.first();
            level.member_issues.len() != 1 || issue.zip(member).zip(unavailable.get(&level.level))
                .is_none_or(|(((id, reason), member), wanted)| *id != member.stable_id || reason != wanted)
        }) {
            return Err(format!("unavailable levels did not match: {:?}", selection.unavailable_levels));
        }
    }
    let mut counts = [0; 3];
    let mut independent = false;
    for pass in &evidence.passes {
        let lane = match pass.kind { GeometryPassKind::Forward => 0, GeometryPassKind::DirectionalShadow { .. } => 1, GeometryPassKind::LocalShadow { .. } => 2 };
        let mut draws = 0;
        for draw in &pass.draws {
            let source = draw.source.ok_or("geometry DrawIndexed is missing its source evidence")?;
            if draw.lod.is_none() && source.renderer_stable_id == Some(20) && draw.triangles() == 12 && lane == 0 { independent = true; }
            let Some(lod) = draw.lod.filter(|lod| lod.group_stable_id == Some(group)) else { continue; };
            draws += 1;
            if Some(lod.effective_level) != selection.effective_level || source.renderer_stable_id != Some(lod.member_stable_id) || source.mesh_identity != lod.mesh_identity {
                return Err(format!("LOD draw identity does not match its selected member in {}", pass.label));
            }
            let member = manifest.members.get(lod.effective_level).ok_or("selected level has no manifest member")?;
            if member.stable_id != lod.member_stable_id || member.index_sha256.as_ref().is_some_and(|expected|
                source.index_sha256.iter().map(|byte| format!("{byte:02x}")).collect::<String>() != *expected)
            { return Err(format!("uploaded triangle index fingerprint or stable ID differs in {}", pass.label)); }
            if let Some(mode) = expected.cast_shadows && source.cast_shadows != mode.mode() as u8 {
                return Err(format!("encoded shadow mode differs in {}", pass.label));
            }
            if draw.instances.1.checked_sub(draw.instances.0) != Some(1) || draw.indices.1 <= draw.indices.0 || (draw.indices.1 - draw.indices.0) % 3 != 0 {
                return Err(format!("invalid indexed LOD fixture submission in {}", pass.label));
            }
            if lane != 0 && (expected.two_sided || frame.case == "LD-06") {
                let point = frame.case == "LD-06" && lane == 2;
                let (pipeline, cull) = match (point, expected.two_sided) {
                    (true, true) => ("me-render-point-shadow-2s-pipe", None),
                    (true, false) => ("me-render-point-shadow-pipe", Some("Back")),
                    (false, true) => ("me-render-shadow-2s-pipe", None),
                    (false, false) => ("me-render-shadow-pipe", Some("Back")),
                };
                if (expected.two_sided && source.cast_shadows != 2) || draw.pipeline != pipeline || draw.cull_mode.as_deref() != cull {
                    return Err(format!("unexpected shadow pipeline or cull mode in {}: {:?}, expected {pipeline} {cull:?}", pass.label, (draw.pipeline.as_str(), &draw.cull_mode)));
                }
            }
            if frame.case == "LD-04" && lane == 1 && expected.forward_triangles == Some(0) && source.color_decision != GeometryColorDecision::OutsideFrustum {
                return Err("LD-04 shadow caster did not retain the out-of-frustum LOD".into());
            }
            counts[lane] += draw.triangles();
        }
        if draws > 1 { return Err(format!("more than one fixture LOD Draw in {}", pass.label)); }
    }
    if frame.archive != Archive::Counting && !independent { return Err("reopened archive lost its independent Renderer".into()); }
    let want = [expected.forward_triangles.unwrap_or(0), expected.main_shadow_triangles.unwrap_or(0), expected.local_shadow_triangles.unwrap_or(0)];
    if counts != want { return Err(format!("Forward/CSM/local triangles {counts:?}, expected {want:?}")); }
    Ok(())
}

fn validate_legacy(evidence: &LodFrameDrawEvidence) -> Result<(), String> {
    if evidence.lod_view.is_some() || evidence.passes.iter().flat_map(|pass| &pass.draws).any(|draw| draw.lod.is_some()) {
        return Err("legacy renders acquired LOD provenance".into());
    }
    for pass in evidence.passes.iter().filter(|pass| !matches!(pass.kind, GeometryPassKind::LocalShadow { .. })) {
        let mut renderers = pass.draws.iter().map(|draw| {
            let source = draw.source.ok_or("legacy indexed draw has no renderer identity")?;
            let id = source.renderer_stable_id.ok_or("legacy renderer has no stable ID")?;
            if draw.indices.1.checked_sub(draw.indices.0) != Some(36) || draw.triangles() != 12 { return Err("legacy Cube draw did not submit 36 indices"); }
            Ok((id, source.mesh_identity, source.index_sha256))
        }).collect::<Result<Vec<_>, _>>()?;
        renderers.sort_unstable();
        if renderers.len() != 2 || (renderers[0].0, renderers[1].0) != (10, 11)
            || (renderers[0].1, renderers[0].2) != (renderers[1].1, renderers[1].2)
        { return Err(format!("legacy independent Renderers differ in {}: {renderers:?}", pass.label)); }
    }
    Ok(())
}

pub(super) fn max_delta(a: &[u8], b: &[u8]) -> Result<u8, String> {
    if a.len() != b.len() { return Err("normal and replay image sizes differ".into()); }
    Ok(a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0))
}

pub(super) fn forward_indices(frame: &LodFrameDrawEvidence, group: u64) -> u64 {
    frame.passes.iter().filter(|pass| pass.kind == GeometryPassKind::Forward).flat_map(|pass| &pass.draws)
        .filter(|draw| draw.lod.is_some_and(|lod| lod.group_stable_id == Some(group)))
        .map(|draw| u64::from(draw.indices.1 - draw.indices.0)).sum()
}

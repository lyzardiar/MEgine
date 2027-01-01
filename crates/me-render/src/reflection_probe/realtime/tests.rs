use super::*;
use crate::reflection_probe::ReflectionProbe3D;

fn make_probe(
    entity_idx: u32,
    slot: u8,
    pos: [f32; 3],
    refresh_mode: ReflectionProbeRefreshMode,
    time_slicing: ReflectionProbeTimeSlicing,
    importance: i32,
) -> ExtractedReflectionProbe {
    ExtractedReflectionProbe {
        entity: Entity::from_raw_u32(entity_idx).unwrap(),
        position: pos,
        probe: ReflectionProbe3D {
            enabled: true,
            mode: ReflectionProbeMode::Realtime,
            refresh_mode,
            time_slicing,
            resolution: 64,
            radius: 10.0,
            box_projection: false,
            box_size: [10.0, 10.0, 10.0],
            blend_distance: 1.0,
            importance,
            near_clip: 0.1,
            far_clip: 250.0,
            slot,
        },
    }
}

#[test]
fn no_time_slicing_completes_in_one_step() {
    let mut sched = RealtimeProbeScheduler::default();
    let probes = [make_probe(1, 0, [0.0; 3], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::NoTimeSlicing, 1)];
    let plan = sched.step(&probes).expect("first step runs");
    assert_eq!(plan.faces, 0..6);
    assert_eq!(plan.prefilter_mips, 0..8);
    assert!(plan.commit);
    assert_eq!(sched.stats().total_commits, 1);
    assert!(sched.step(&probes).is_none(), "OnAwake stays idle when unchanged");
}

#[test]
fn all_faces_at_once_completes_in_two_steps() {
    let mut sched = RealtimeProbeScheduler::default();
    let probes = [make_probe(1, 0, [1.0, 2.0, 3.0], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::AllFacesAtOnce, 1)];
    let s1 = sched.step(&probes).unwrap();
    assert_eq!(s1.faces, 0..6);
    assert_eq!(s1.prefilter_mips, 0..0);
    assert!(!s1.commit);
    assert_eq!(sched.stats().active_phase, Some(ProbeUpdatePhase::Prefilter(0)));

    let s2 = sched.step(&probes).unwrap();
    assert_eq!(s2.faces, 0..0);
    assert_eq!(s2.prefilter_mips, 0..8);
    assert!(s2.commit);
    assert_eq!(sched.stats().total_commits, 1);
    assert_eq!(sched.stats().active_phase, None);
}

#[test]
fn individual_faces_completes_in_eight_steps() {
    let mut sched = RealtimeProbeScheduler::default();
    let probes = [make_probe(1, 0, [0.0; 3], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::IndividualFaces, 1)];
    for face in 0..6u8 {
        let plan = sched.step(&probes).unwrap();
        assert_eq!(plan.faces, face..(face + 1));
        assert_eq!(plan.prefilter_mips, 0..0);
        assert!(!plan.commit);
    }
    let p0 = sched.step(&probes).unwrap();
    assert_eq!(p0.faces, 0..0);
    assert_eq!(p0.prefilter_mips, 0..4);
    assert!(!p0.commit);
    let p1 = sched.step(&probes).unwrap();
    assert_eq!(p1.faces, 0..0);
    assert_eq!(p1.prefilter_mips, 4..8);
    assert!(p1.commit);
    assert_eq!(sched.stats().total_commits, 1);
}

#[test]
fn refresh_modes_on_awake_every_frame_and_via_scripting() {
    let mut sched = RealtimeProbeScheduler::default();
    // OnAwake triggers once, then again only when position changes.
    let mut p = make_probe(1, 0, [0.0; 3], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::NoTimeSlicing, 1);
    assert!(sched.step(&[p]).is_some());
    assert!(sched.step(&[p]).is_none());
    p.position = [1.0, 0.0, 0.0];
    assert!(sched.step(&[p]).is_some());
    assert!(sched.step(&[p]).is_none());

    // EveryFrame re-triggers every step when idle.
    let mut sched_ef = RealtimeProbeScheduler::default();
    let pe = make_probe(2, 0, [0.0; 3], ReflectionProbeRefreshMode::EveryFrame, ReflectionProbeTimeSlicing::NoTimeSlicing, 1);
    assert!(sched_ef.step(&[pe]).is_some());
    assert!(sched_ef.step(&[pe]).is_some());
    assert_eq!(sched_ef.stats().total_commits, 2);

    // ViaScripting stays idle until explicitly requested by entity or slot.
    let mut sched_vs = RealtimeProbeScheduler::default();
    let pv = make_probe(3, 1, [0.0; 3], ReflectionProbeRefreshMode::ViaScripting, ReflectionProbeTimeSlicing::NoTimeSlicing, 1);
    assert!(sched_vs.step(&[pv]).is_none());
    sched_vs.request_entity(pv.entity);
    assert!(sched_vs.step(&[pv]).is_some());
    assert!(sched_vs.step(&[pv]).is_none());
    sched_vs.request_slot(1);
    assert!(sched_vs.step(&[pv]).is_some());
    assert_eq!(sched_vs.stats().total_commits, 2);
}

#[test]
fn box_projection_and_blend_weight_math() {
    // Center of box: reflection along +X stays +X.
    let r_center = project_reflection_box([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-5.0; 3], [5.0; 3]);
    assert!((r_center[0] - 1.0).abs() < 1e-4 && r_center[1].abs() < 1e-4 && r_center[2].abs() < 1e-4);

    // Offset along +Y inside room, reflecting straight along +X hits wall at (5, 2, 0).
    let r_off = project_reflection_box([0.0, 2.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-5.0; 3], [5.0; 3]);
    let inv = 1.0 / (25.0f32 + 4.0).sqrt();
    assert!((r_off[0] - 5.0 * inv).abs() < 1e-4);
    assert!((r_off[1] - 2.0 * inv).abs() < 1e-4);

    // Blend weights at center, shell midpoint, boundary, and outside.
    assert_eq!(probe_box_weight([0.0; 3], [-5.0; 3], [5.0; 3], 1.0), 1.0);
    assert!((probe_box_weight([4.5, 0.0, 0.0], [-5.0; 3], [5.0; 3], 1.0) - 0.5).abs() < 1e-4);
    assert_eq!(probe_box_weight([5.0, 0.0, 0.0], [-5.0; 3], [5.0; 3], 1.0), 0.0);
    assert_eq!(probe_box_weight([6.0, 0.0, 0.0], [-5.0; 3], [5.0; 3], 1.0), 0.0);
}

#[test]
fn reflection_probe_3d_validation_and_normalization() {
    let valid = ReflectionProbe3D::default();
    assert!(valid.is_valid());
    assert_eq!(valid.resolution, 64);

    let bad = ReflectionProbe3D {
        resolution: 48,
        radius: -2.0,
        box_size: [f32::NAN, 0.0, 5.0],
        blend_distance: -1.0,
        near_clip: -0.5,
        far_clip: 0.01,
        slot: 99,
        ..Default::default()
    };
    assert!(!bad.is_valid());
    let fixed = bad.normalized();
    assert!(fixed.is_valid());
    assert_eq!(fixed.resolution, 64);
    assert!(fixed.radius > 0.0);
    assert_eq!(fixed.blend_distance, 0.0);
    assert_eq!(fixed.slot as usize, MAX_REFLECTION_PROBES - 1);
}

#[test]
fn probe_prefilter_shader_validates() {
    use me_gpu::wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};
    let source = include_str!("../../shaders/probe_prefilter.wgsl");
    let module = wgsl::parse_str(source).unwrap_or_else(|e| panic!("probe_prefilter: {}", e.emit_to_string(source)));
    Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
        .unwrap_or_else(|e| panic!("probe_prefilter: {}", e.emit_to_string(source)));
}

#[test]
fn abort_active_requeues_slot_from_face_zero_and_preserves_requested() {
    let mut sched = RealtimeProbeScheduler::default();
    let probes = [make_probe(1, 0, [0.0; 3], ReflectionProbeRefreshMode::ViaScripting, ReflectionProbeTimeSlicing::AllFacesAtOnce, 1)];
    sched.request_slot(0);
    let s1 = sched.step(&probes).expect("first step starts face capture");
    assert_eq!(s1.faces, 0..6);
    assert_eq!(sched.stats().active_phase, Some(ProbeUpdatePhase::Prefilter(0)));
    assert!(!sched.slots[0].dirty);

    let aborted = sched.abort_active().expect("active job aborted");
    assert_eq!(aborted.slot, 0);
    assert_eq!(sched.stats().active_phase, None);
    assert!(sched.slots[0].dirty);

    let restart = sched.step(&probes).expect("aborted job restarts");
    assert_eq!(restart.faces, 0..6);
    assert_eq!(restart.prefilter_mips, 0..0);
    assert!(!restart.commit);

    // An explicit request arriving while active must survive abort_active().
    sched.request_slot(0);
    assert!(sched.abort_active().is_some());
    assert!(sched.slots[0].dirty);
    assert!(sched.slots[0].requested);

    let restart2 = sched.step(&probes).expect("requested aborted job restarts");
    assert_eq!(restart2.faces, 0..6);
    let finish = sched.step(&probes).expect("prefilter completes after restart");
    assert_eq!(finish.prefilter_mips, 0..8);
    assert!(finish.commit);
    assert_eq!(sched.stats().total_commits, 1);
}

#[test]
fn disabling_deleting_or_replacing_probe_aborts_active_and_clears_slot() {
    let mut sched = RealtimeProbeScheduler::default();
    let probe = make_probe(1, 0, [1.0, 2.0, 3.0], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::NoTimeSlicing, 1);
    let (plan, cleared) = sched.step_with_cleared(&[probe]);
    assert!(plan.is_some_and(|p| p.commit));
    assert!(cleared.is_empty());
    assert_eq!(sched.committed_bounds(0), Some([1.0, 2.0, 3.0, 10.0]));

    let mut disabled = probe;
    disabled.probe.enabled = false;
    let (plan, cleared) = sched.step_with_cleared(&[disabled]);
    assert!(plan.is_none());
    assert_eq!(cleared, vec![0]);
    assert_eq!(sched.committed_bounds(0), None);

    // Re-enabling the same probe recaptures immediately because `last_key` was reset.
    let (plan, cleared) = sched.step_with_cleared(&[probe]);
    assert!(plan.is_some_and(|p| p.commit));
    assert!(cleared.is_empty());

    // Switching an in-flight probe to Baked aborts its active job without clearing an uncommitted slot.
    let mut active = make_probe(2, 1, [0.0; 3], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::AllFacesAtOnce, 1);
    assert!(sched.step_with_cleared(&[active]).0.is_some());
    assert_eq!(sched.stats().active_phase, Some(ProbeUpdatePhase::Prefilter(0)));
    active.probe.mode = ReflectionProbeMode::Baked;
    let (plan, cleared) = sched.step_with_cleared(&[active]);
    assert!(plan.is_none());
    assert!(cleared.is_empty());
    assert_eq!(sched.stats().active_phase, None);

    // Replacing the entity in an active slot aborts the previous entity's job.
    let first = make_probe(10, 2, [0.0; 3], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::AllFacesAtOnce, 1);
    let second = make_probe(20, 2, [4.0, 0.0, 0.0], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::AllFacesAtOnce, 1);
    assert_eq!(sched.step(&[first]).unwrap().job.entity, first.entity);
    let replaced = sched.step(&[second]).expect("new entity starts fresh capture");
    assert_eq!(replaced.job.entity, second.entity);
    assert_eq!(replaced.faces, 0..6);
    assert!(!replaced.commit);
}

#[test]
fn probe_key_detects_near_and_far_clip_changes() {
    let mut sched = RealtimeProbeScheduler::default();
    let mut probe = make_probe(1, 0, [0.0; 3], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::NoTimeSlicing, 1);
    assert!(sched.step(&[probe]).is_some());
    assert!(sched.step(&[probe]).is_none());

    probe.probe.near_clip = 0.25;
    let near_plan = sched.step(&[probe]).expect("near_clip edit triggers recapture");
    assert!((near_plan.job.near - 0.25).abs() < 1e-6);
    assert!(sched.step(&[probe]).is_none());

    probe.probe.far_clip = 500.0;
    let far_plan = sched.step(&[probe]).expect("far_clip edit triggers recapture");
    assert!((far_plan.job.far - 500.0).abs() < 1e-6);
    assert!(sched.step(&[probe]).is_none());
}

#[test]
fn sparse_baked_and_realtime_slot_bands_do_not_collide() {
    // Baked probe at authored slot 2 is compacted into atlas band 0.
    let mut band_for_slot = [None, None, Some(0), None];
    let mut count = 1u32;

    // Realtime slot 0 gets band 1 without overwriting baked slot 2 in band 0.
    assert_eq!(resolve_slot_band(&band_for_slot, count, 0), Some((1, 2, true)));
    band_for_slot[0] = Some(1);
    count = 2;

    // Updating slot 2 reuses band 0 in place; adding slot 3 grows to band 2.
    assert_eq!(resolve_slot_band(&band_for_slot, count, 2), Some((0, 2, false)));
    assert_eq!(resolve_slot_band(&band_for_slot, count, 3), Some((2, 3, true)));
    band_for_slot[3] = Some(2);
    count = 3;
    assert_eq!(resolve_slot_band(&band_for_slot, count, 1), Some((3, 4, true)));
    assert_eq!(resolve_slot_band(&band_for_slot, MAX_REFLECTION_PROBES as u32, 1), None);

    let mut baked_slot2 = make_probe(1, 2, [20.0, 0.0, 0.0], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::NoTimeSlicing, 1);
    baked_slot2.probe.mode = ReflectionProbeMode::Baked;
    baked_slot2.probe.box_projection = true;
    let mut rt_slot0 = make_probe(2, 0, [0.0, 0.0, 0.0], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::NoTimeSlicing, 1);
    rt_slot0.probe.box_projection = true;
    let mut rt_slot3 = make_probe(3, 3, [30.0, 0.0, 0.0], ReflectionProbeRefreshMode::OnAwake, ReflectionProbeTimeSlicing::NoTimeSlicing, 1);
    rt_slot3.probe.box_projection = true;

    let sched = RealtimeProbeScheduler::default();
    let (mins, maxs) = sched.probe_boxes_for_bands(&[baked_slot2, rt_slot0, rt_slot3], &band_for_slot);
    assert_eq!(mins[0], [15.0, -5.0, -5.0, 1.0]);
    assert_eq!(maxs[0], [25.0, 5.0, 5.0, 1.0]);
    assert_eq!(mins[1], [-5.0, -5.0, -5.0, 1.0]);
    assert_eq!(maxs[1], [5.0, 5.0, 5.0, 1.0]);
    assert_eq!(mins[2], [25.0, -5.0, -5.0, 1.0]);
    assert_eq!(maxs[2], [35.0, 5.0, 5.0, 1.0]);
    assert_eq!(mins[3], [0.0; 4]);
    assert_eq!(maxs[3], [0.0; 4]);
}

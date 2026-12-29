use super::*;
use crate::headless_particles_2d::{PT2_DT, pt2_fixture};

fn completed(preview: &ParticlePreview) -> (u64, Option<u32>, me_vfx::ParticleTrailStats2D, Vec<ParticleQuad2D>, Vec<me_vfx::ParticleTrailPoint2D>) {
    let sim = preview.completed.as_ref().unwrap().simulation.two_d().unwrap();
    let trails = sim.trails(scene::EMITTER).unwrap();
    (preview.frame(), preview.seed(), preview.trail_stats().unwrap(), preview.quads().to_vec(),
        trails.particles().flat_map(|trail| trail.points).collect())
}

#[test]
fn pt2_seek_keeps_frame_seed_history_and_stats_until_latest_publication() {
    let mut preview = preview(pt2_fixture(), PT2_DT);
    assert_eq!(preview.trail_stats(), None);
    for _ in 0..3 { preview.step(no_seed); }
    let f3 = completed(&preview);
    assert_eq!((f3.0, f3.1, f3.2.retained_points, f3.3.len()), (3, Some(7), 3, 1));
    assert_eq!(f3.4.iter().map(|point| point.completed_step).collect::<Vec<_>>(), [1, 2, 3]);
    preview.seek(1, no_seed);
    let mut late = preview.replay.take().unwrap();
    late.simulation.step(None, None);
    late.simulated = 1;
    preview.seek(4, no_seed);
    assert_eq!(preview.playback(), Playback::Seeking(4));
    assert_eq!(completed(&preview), f3);
    preview.publish_replay(late);
    assert_eq!(completed(&preview), f3);
    resolve_seek(&mut preview);
    let f4 = completed(&preview);
    assert_eq!((f4.0, f4.1, f4.2.retained_points), (4, Some(7), 3));
    assert_eq!(f4.4.iter().map(|point| point.completed_step).collect::<Vec<_>>(), [2, 3, 4]);
    preview.restart();
    assert_eq!((preview.frame(), preview.seed(), preview.trail_stats().unwrap().retained_points), (0, Some(7), 0));
    preview.seek(3, no_seed);
    resolve_seek(&mut preview);
    assert_eq!(completed(&preview), f3);
}

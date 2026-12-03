//! Fixed-step SlopeBall replay against the original Isometric scene.

use super::{Replay, SCENE, Value, VerifyResult, chunks, geometry, json, open};
use me_app::Time;
use me_ecs::{WorldTransform, tilemap::CellCoord};
use me_physics::{ComputedTileColliderChunks2D, PhysicsEventKind, PhysicsEvents2D, PhysicsWorld2D, TileChunkCollisionShape2D};
use std::{fs, io::Write};

const SEAM_WINDOW: f32 = 0.55;
const MIN_DOWNHILL_SPEED: f32 = 0.10;
const MAX_NORMAL_SPEED: f32 = 0.15;

pub(super) fn verify(replay: &mut Replay, report: &mut Value) -> VerifyResult {
    open(replay, SCENE)?;
    let slope = replay.ui.entity("SlopeWalls");
    assert_eq!(chunks(replay, slope), [([-1, -1], 2), ([0, -1], 2)]);
    let grid = geometry(replay);
    // Upper vertex of the edge shared by cells (-1,-3) and (0,-3).
    let seam = grid.cell_world_corners(CellCoord::new(0, -3)).unwrap()[3].truncate();
    let uphill = grid.cell_world_corners(CellCoord::new(0, -3)).unwrap()[2].truncate();
    let downhill = (seam - uphill).normalize();
    let normal = me_base::Vec2::new(downhill.y, -downhill.x);
    replay.click("PlayButton");
    replay.click("PauseButton");
    assert!(replay.ui.state.is_playing && replay.ui.state.is_paused);
    let slope = replay.ui.entity("SlopeWalls");
    let ball = replay.ui.entity("SlopeBall");
    let world = &replay.ui.app.world;
    let collider = world.get::<ComputedTileColliderChunks2D>(slope).ok_or("SlopeWalls has no generated collider")?;
    assert_eq!(collider.chunks.keys().copied().collect::<Vec<_>>(), [[-1, -1]]);
    let TileChunkCollisionShape2D::Polylines(rings) = &collider.chunks[&[-1, -1]].shape else {
        return Err("SlopeWalls must generate a polyline outline".into());
    };
    assert_eq!(rings.len(), 1);
    let ring = &rings[0];
    let vertices = if ring.first() == ring.last() { ring.len().saturating_sub(1) } else { ring.len() };
    assert_eq!(vertices, 4);
    let collider_ring = ring.clone();
    let start = world.get::<WorldTransform>(ball).unwrap().translation().truncate();
    let dt = world.resource::<Time>().fixed_dt;
    let mut trace = fs::File::create(replay.output.join("slope-ball.tsv"))?;
    writeln!(trace, "step\tx\ty\tvx\tvy\tseam_distance\tdownhill_speed\tnormal_speed\tcontact\tenter\texit")?;
    let (mut enter, mut exit, mut seam_samples) = (0, 0, 0);
    let (mut before_seam, mut after_seam, mut stalled, mut bounced, mut lost_contact) = (false, false, false, false, false);
    for step in 1..=180 {
        replay.ui.state.step_play_frame(&mut replay.ui.app);
        let world = &replay.ui.app.world;
        assert_eq!(world.resource::<Time>().frame_count, step);
        assert_eq!(world.resource::<Time>().fixed_steps_this_frame, 1);
        let physics = world.resource::<PhysicsWorld2D>();
        let position = world.get::<WorldTransform>(ball).unwrap().translation().truncate();
        let velocity = physics.body_velocity(ball).ok_or("SlopeBall has no velocity")?;
        let distance = (position - seam).dot(downhill);
        let speed = velocity.dot(downhill);
        let normal_speed = velocity.dot(normal);
        let contact = physics.has_active_collision_pair(slope, ball);
        let mut counts = [0, 0];
        for event in &world.resource::<PhysicsEvents2D>().collisions {
            if (event.entity_a, event.entity_b) == (slope, ball) || (event.entity_a, event.entity_b) == (ball, slope) {
                counts[usize::from(event.kind == PhysicsEventKind::Exit)] += 1;
            }
        }
        enter += counts[0];
        exit += counts[1];
        writeln!(trace, "{step}\t{}\t{}\t{}\t{}\t{distance}\t{speed}\t{normal_speed}\t{contact}\t{}\t{}",
            position.x, position.y, velocity.x, velocity.y, counts[0], counts[1])?;
        before_seam |= contact && distance <= -SEAM_WINDOW;
        if distance.abs() <= SEAM_WINDOW {
            seam_samples += 1;
            stalled |= speed < MIN_DOWNHILL_SPEED;
            bounced |= normal_speed.abs() > MAX_NORMAL_SPEED;
            lost_contact |= !contact;
        }
        if distance >= SEAM_WINDOW {
            after_seam = contact;
            break;
        }
    }
    let passed = before_seam && after_seam && seam_samples >= 2 && !stalled && !bounced && !lost_contact && enter == 1 && exit == 0;
    report["slope_ball"] = json!({
        "passed": passed, "fixed_dt": dt, "start": start.to_array(), "seam": seam.to_array(),
        "source_chunks": [[-1, -1], [0, -1]], "outline_owner": [-1, -1], "outline": collider_ring,
        "contact_before_seam": before_seam, "contact_after_seam": after_seam, "seam_samples": seam_samples,
        "stalled": stalled, "bounced": bounced, "lost_contact": lost_contact, "enter": enter, "exit": exit,
        "seam_window": SEAM_WINDOW, "min_downhill_speed": MIN_DOWNHILL_SPEED, "max_normal_speed": MAX_NORMAL_SPEED,
        "trajectory": "events/slope-ball.tsv"
    });
    replay.click("PlayButton");
    if !passed { return Err("SlopeBall did not meet seam or event criteria; see isometric-report.json and events/slope-ball.tsv".into()); }
    Ok(())
}

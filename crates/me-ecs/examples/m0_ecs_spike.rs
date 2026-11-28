//! M0.1 Technical Spike Benchmark:
//! Verifies all M0 hard thresholds on real host hardware using `bevy_ecs` + `me-jobs` +
//! `SpaceGrid2D/RingDiffuseTable` + safe Pod column packing.

use me_base::{PodCommandWriter, Vec2, Vec3};
use me_ecs::{
    apply_pod_transform_commands, pack_pod_transforms, propagate_transforms_system,
    HierarchyBuckets, LocalTransform, PackedEntityTransform, ParentEntity, RingDiffuseTable,
    Schedule, SetTransformCommand, SpaceGrid2D, World, WorldTransform, OP_SET_LOCAL_TRANSFORM,
};
use me_jobs::{init_task_pools, TaskPoolConfig};
use std::time::Instant;

fn main() {
    init_task_pools(TaskPoolConfig::default());

    // 1. Build 100,000-entity 3-level hierarchy (10k roots -> 30k depth-1 -> 60k depth-2)
    let mut world = World::new();
    world.insert_resource(HierarchyBuckets::default());
    let mut schedule = Schedule::default();
    schedule.add_systems(propagate_transforms_system);

    let mut roots = Vec::with_capacity(10_000);
    let mut depth1 = Vec::with_capacity(30_000);

    for i in 0..10_000 {
        let e = world
            .spawn((
                LocalTransform::from_translation(Vec3::new(i as f32, 0.0, 0.0)),
                WorldTransform::IDENTITY,
            ))
            .id();
        roots.push(e);
    }
    for i in 0..30_000 {
        let parent = roots[i % roots.len()];
        let e = world
            .spawn((
                LocalTransform::from_translation(Vec3::new(0.0, 1.0, 0.0)),
                WorldTransform::IDENTITY,
                ParentEntity(parent),
            ))
            .id();
        depth1.push(e);
    }
    for i in 0..60_000 {
        let parent = depth1[i % depth1.len()];
        world.spawn((
            LocalTransform::from_translation(Vec3::new(0.0, 0.0, 1.0)),
            WorldTransform::IDENTITY,
            ParentEntity(parent),
        ));
    }

    // Warm up topology build
    schedule.run(&mut world);

    // Measure 100k static scene change-detection fast path
    let mut static_samples = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        schedule.run(&mut world);
        static_samples.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    static_samples.sort_by(|a, b| a.total_cmp(b));
    let static_median_ms = static_samples[static_samples.len() / 2];

    // Measure 100k active hierarchical parallel transform propagation (mutate all 10k roots -> cascades to all 100k)
    let mut active_samples = Vec::with_capacity(20);
    for frame in 0..20 {
        for (idx, &root) in roots.iter().enumerate() {
            if let Some(mut local) = world.get_mut::<LocalTransform>(root) {
                local.translation[0] = (idx + frame) as f32;
            }
        }
        let t0 = Instant::now();
        schedule.run(&mut world);
        active_samples.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    active_samples.sort_by(|a, b| a.total_cmp(b));
    let active_median_ms = active_samples[active_samples.len() / 2];

    // 2. Measure 10k safe Pod transform pack + POD command ring writeback
    let mut script_world = World::new();
    let mut script_entities = Vec::with_capacity(10_000);
    for i in 0..10_000 {
        script_entities.push(
            script_world
                .spawn(LocalTransform::from_translation(Vec3::new(i as f32, 0.0, 0.0)))
                .id(),
        );
    }
    let mut packed: Vec<PackedEntityTransform> = Vec::with_capacity(10_000);
    pack_pod_transforms(&mut script_world, &mut packed); // warmup
    let mut pack_samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let t0 = Instant::now();
        let n = pack_pod_transforms(&mut script_world, &mut packed);
        assert_eq!(n, 10_000);
        pack_samples.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    pack_samples.sort_by(|a, b| a.total_cmp(b));
    let pack_10k_ms = pack_samples[pack_samples.len() / 2];

    let mut ring = vec![0u8; 10_000 * 64 + 1024];
    let mut writer = PodCommandWriter::new(&mut ring);
    for (i, &e) in script_entities.iter().enumerate() {
        let cmd = SetTransformCommand::from_entity(
            e,
            LocalTransform::from_translation(Vec3::new(i as f32, 2.0, 0.0)),
        );
        writer.push_pod(OP_SET_LOCAL_TRANSFORM, 0, &cmd).unwrap();
    }
    let cmd_len = writer.bytes_written();
    let t_wb = Instant::now();
    let applied = apply_pod_transform_commands(&mut script_world, &ring[..cmd_len]).unwrap();
    let writeback_10k_ms = t_wb.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(applied, 10_000);

    // 3. Measure 100k SpaceGrid2D dynamic moves + 10k RingDiffuse nearest queries
    let table = RingDiffuseTable::build(24, 8.0);
    let mut grid = SpaceGrid2D::new(256, 256, 8.0, Vec2::ZERO);
    grid.reserve(100_000);
    let mut handles = Vec::with_capacity(100_000);
    let mut positions = Vec::with_capacity(100_000);
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next_f32 = || {
        seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        ((z >> 40) as f32) / ((1u32 << 24) as f32)
    };
    for i in 0..100_000u32 {
        let x = next_f32() * 2000.0 + 10.0;
        let y = next_f32() * 2000.0 + 10.0;
        let p = Vec2::new(x, y);
        positions.push(p);
        handles.push(grid.insert(p, 0.5, i));
    }

    let t_move = Instant::now();
    for i in 0..100_000 {
        let next = Vec2::new(
            (positions[i].x + 1.25) % 2040.0,
            (positions[i].y + 0.75) % 2040.0,
        );
        positions[i] = next;
        grid.update_pos(handles[i], next);
    }
    let grid_move_100k_ms = t_move.elapsed().as_secs_f64() * 1000.0;

    let t_query = Instant::now();
    let mut hits = 0usize;
    for i in 0..10_000 {
        if grid.find_nearest(&table, positions[i * 10], 48.0).is_some() {
            hits += 1;
        }
    }
    let grid_query_10k_ms = t_query.elapsed().as_secs_f64() * 1000.0;
    let spatial_total_ms = grid_move_100k_ms + grid_query_10k_ms;

    println!("=== M0.1 ECS Spike Results (Release) ===");
    println!("100k static ChangeDetection     : {:.4} ms  (target < 0.10 ms)", static_median_ms);
    println!("100k hierarchy parallel xform   : {:.4} ms  (target < 1.00 ms)", active_median_ms);
    println!("10k safe Pod transform pack     : {:.4} ms  (target < 0.05 ms)", pack_10k_ms);
    println!("10k POD ring writeback          : {:.4} ms", writeback_10k_ms);
    println!("100k SpaceGrid2D moves          : {:.4} ms", grid_move_100k_ms);
    println!("10k RingDiffuse nearest queries : {:.4} ms  (hits={hits})", grid_query_10k_ms);
    println!("SpaceGrid total (move+query)    : {:.4} ms  (target < 1.50 ms)", spatial_total_ms);

    let out_dir = std::path::Path::new("tmp/docs-artifacts/M0");
    let _ = std::fs::create_dir_all(out_dir);
    let report = format!(
        "{{\n  \"static_100k_ms\": {:.4},\n  \"active_hierarchy_100k_ms\": {:.4},\n  \"pack_pod_10k_ms\": {:.4},\n  \"writeback_pod_10k_ms\": {:.4},\n  \"space_grid_move_100k_ms\": {:.4},\n  \"ring_query_10k_ms\": {:.4},\n  \"spatial_total_ms\": {:.4},\n  \"hits\": {}\n}}\n",
        static_median_ms,
        active_median_ms,
        pack_10k_ms,
        writeback_10k_ms,
        grid_move_100k_ms,
        grid_query_10k_ms,
        spatial_total_ms,
        hits
    );
    let _ = std::fs::write(out_dir.join("m0_ecs_spike.json"), report);
}

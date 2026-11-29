//! M4 Release Benchmark: QuickJS-NG 10,000-entity POD Batch System vs Per-Entity Callback.
//!
//! Writes `tmp/docs-artifacts/M4/m4_script_bench.json` without using `serde_json`.

use me_base::Vec3;
use me_ecs::{LocalTransform, World};
use me_script::{QuickJsVm, ScriptVm};

const BENCH_SCRIPT: &str = r#"
    globalThis.onBatchUpdate = function(dt, count, inBuf, cmdBuf) {
        const inU32 = new Uint32Array(inBuf);
        const inF32 = new Float32Array(inBuf);
        const outU32 = new Uint32Array(cmdBuf);
        const outF32 = new Float32Array(cmdBuf);
        const op = ME_OP_SET_LOCAL_TRANSFORM >>> 0;
        const payload = ME_CMD_TRANSFORM_PAYLOAD_BYTES >>> 0;
        const dx = 1.5 * dt;
        let o = 0;
        for (let i = 0; i < count; i++) {
            const b = i * 14;
            outU32[o] = op;
            outU32[o + 1] = payload;
            outU32[o + 2] = inU32[b];
            outU32[o + 3] = inU32[b + 1];
            outF32[o + 4] = inF32[b + 2] + dx;
            outF32[o + 5] = inF32[b + 3];
            outF32[o + 6] = inF32[b + 4];
            outF32[o + 7] = 0.0;
            outF32[o + 8] = inF32[b + 6];
            outF32[o + 9] = inF32[b + 7];
            outF32[o + 10] = inF32[b + 8];
            outF32[o + 11] = inF32[b + 9];
            outF32[o + 12] = inF32[b + 10];
            outF32[o + 13] = inF32[b + 11];
            outF32[o + 14] = inF32[b + 12];
            outF32[o + 15] = 0.0;
            o += 16;
        }
        return o * 4;
    };

    globalThis.onEntityUpdate = function(dt, _lo, _hi, x, _y, _z) {
        return x + 1.5 * dt;
    };
"#;

const COMPACT_POS_SCRIPT: &str = r#"
    globalThis.onBatchUpdate = function(dt, count, inBuf, cmdBuf) {
        const inU32 = new Uint32Array(inBuf);
        const inF32 = new Float32Array(inBuf);
        const outU32 = new Uint32Array(cmdBuf);
        const outF32 = new Float32Array(cmdBuf);
        const op = ME_OP_SET_LOCAL_POSITION >>> 0;
        const payload = ME_CMD_POSITION_PAYLOAD_BYTES >>> 0;
        const dx = 1.5 * dt;
        let o = 0;
        for (let i = 0; i < count; i++) {
            const b = i * 14;
            outU32[o] = op;
            outU32[o + 1] = payload;
            outU32[o + 2] = inU32[b];
            outU32[o + 3] = inU32[b + 1];
            outF32[o + 4] = inF32[b + 2] + dx;
            outF32[o + 5] = inF32[b + 3];
            outF32[o + 6] = inF32[b + 4];
            o += 7;
        }
        return o * 4;
    };
"#;

fn main() {
    const ENTITY_COUNT: usize = 10_000;
    const FRAMES: usize = 60;
    let dt = 1.0 / 60.0;

    let mut world = World::new();
    for i in 0..ENTITY_COUNT {
        world.spawn(LocalTransform::from_translation(Vec3::new(
            (i % 100) as f32,
            0.0,
            (i / 100) as f32,
        )));
    }

    let mut vm = QuickJsVm::new().expect("QuickJsVm init");
    vm.load_module(BENCH_SCRIPT).expect("load bench script");

    // Warmup
    for _ in 0..5 {
        let _ = vm.tick_batch_transforms(&mut world, dt).expect("batch warmup");
    }

    let mut batch_total_us = 0.0;
    let mut batch_pack_us = 0.0;
    let mut batch_js_us = 0.0;
    let mut batch_commit_us = 0.0;
    for _ in 0..FRAMES {
        let m = vm.tick_batch_transforms(&mut world, dt).expect("batch tick");
        assert_eq!(m.commands_applied, ENTITY_COUNT);
        batch_total_us += m.total_us;
        batch_pack_us += m.pack_us;
        batch_js_us += m.js_exec_us;
        batch_commit_us += m.commit_us;
    }
    let batch_avg_ms = (batch_total_us / FRAMES as f64) / 1000.0;
    let batch_fps = 1000.0 / batch_avg_ms.max(1e-6);

    // Per-entity callback baseline (20 frames)
    const CB_FRAMES: usize = 20;
    let mut cb_total_us = 0.0;
    for _ in 0..CB_FRAMES {
        let m = vm
            .tick_per_entity_callback(&mut world, dt)
            .expect("per-entity tick");
        assert_eq!(m.commands_applied, ENTITY_COUNT);
        cb_total_us += m.total_us;
    }
    let cb_avg_ms = (cb_total_us / CB_FRAMES as f64) / 1000.0;
    let cb_fps = 1000.0 / cb_avg_ms.max(1e-6);

    // Compact position-only POD batch (28B per command = 7 lanes vs 16 lanes)
    vm.reload_module(COMPACT_POS_SCRIPT).expect("load compact pos script");
    for _ in 0..5 {
        let _ = vm.tick_batch_transforms(&mut world, dt).expect("compact warmup");
    }
    let mut compact_total_us = 0.0;
    for _ in 0..FRAMES {
        let m = vm.tick_batch_transforms(&mut world, dt).expect("compact tick");
        assert_eq!(m.commands_applied, ENTITY_COUNT);
        compact_total_us += m.total_us;
    }
    let compact_avg_ms = (compact_total_us / FRAMES as f64) / 1000.0;
    let compact_fps = 1000.0 / compact_avg_ms.max(1e-6);

    println!("=== M4/M6 QuickJS-NG 10k Entity Benchmark (Release) ===");
    println!(
        "Batch Full-Transform (64B/cmd, 16 lanes): {:.3} ms ({:.1} FPS) [pack={:.3}ms, js={:.3}ms, commit={:.3}ms]",
        batch_avg_ms,
        batch_fps,
        (batch_pack_us / FRAMES as f64) / 1000.0,
        (batch_js_us / FRAMES as f64) / 1000.0,
        (batch_commit_us / FRAMES as f64) / 1000.0,
    );
    println!(
        "Batch Compact-Pos    (28B/cmd,  7 lanes): {:.3} ms ({:.1} FPS) [vs full={:.2}x]",
        compact_avg_ms,
        compact_fps,
        batch_avg_ms / compact_avg_ms.max(1e-6),
    );
    println!(
        "Per-Entity Callback Baseline            : {:.3} ms ({:.1} FPS)",
        cb_avg_ms, cb_fps,
    );

    let out_dir = std::path::Path::new("tmp/docs-artifacts/M4");
    let _ = std::fs::create_dir_all(out_dir);
    let json = format!(
        "{{\n  \"backend\": \"{}\",\n  \"entity_count\": {},\n  \"batch_avg_ms\": {:.4},\n  \"batch_fps\": {:.2},\n  \"compact_pos_avg_ms\": {:.4},\n  \"compact_pos_fps\": {:.2},\n  \"batch_pack_ms\": {:.4},\n  \"batch_js_ms\": {:.4},\n  \"batch_commit_ms\": {:.4},\n  \"per_entity_avg_ms\": {:.4},\n  \"per_entity_fps\": {:.2}\n}}\n",
        vm.backend_name(),
        ENTITY_COUNT,
        batch_avg_ms,
        batch_fps,
        compact_avg_ms,
        compact_fps,
        (batch_pack_us / FRAMES as f64) / 1000.0,
        (batch_js_us / FRAMES as f64) / 1000.0,
        (batch_commit_us / FRAMES as f64) / 1000.0,
        cb_avg_ms,
        cb_fps,
    );
    std::fs::write(out_dir.join("m4_script_bench.json"), json).expect("write M4 report");
}

use super::*;
use std::sync::{Arc, Mutex};

struct LogPass {
    name: &'static str,
    log: Arc<Mutex<Vec<&'static str>>>,
}

impl RenderNode for LogPass {
    fn name(&self) -> &str {
        self.name
    }
    fn execute(&self, _ctx: &mut RenderPassContext<'_>) {
        self.log.lock().unwrap().push(self.name);
    }
}

struct NoopPass(&'static str);

impl RenderNode for NoopPass {
    fn name(&self) -> &str {
        self.0
    }
    fn execute(&self, _ctx: &mut RenderPassContext<'_>) {}
}

fn rt_desc(width: u32, height: u32, format: wgpu::TextureFormat) -> ResourceDesc {
    ResourceDesc {
        width,
        height,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        sample_count: 1,
    }
}

fn assert_compiled_eq(a: &CompiledGraph, b: &CompiledGraph) {
    assert_eq!(a.pass_order, b.pass_order);
    assert_eq!(a.physical_slot_count, b.physical_slot_count);
    assert_eq!(a.culled_pass_count, b.culled_pass_count);
    assert_eq!(a.resource_to_slot, b.resource_to_slot);
}

fn build_urp_like_18_pass_graph(
    width: u32,
    height: u32,
    enable_ssao: bool,
    extra_custom_pass: bool,
) -> RenderGraph {
    let mut g = RenderGraph::new();
    let hdr = rt_desc(width, height, wgpu::TextureFormat::Rgba16Float);
    let half = rt_desc((width / 2).max(1), (height / 2).max(1), wgpu::TextureFormat::Rgba16Float);
    let qtr = rt_desc((width / 4).max(1), (height / 4).max(1), wgpu::TextureFormat::Rgba16Float);
    let depth_desc = rt_desc(width, height, wgpu::TextureFormat::Depth32Float);
    let r8 = rt_desc(width, height, wgpu::TextureFormat::R8Unorm);
    let rg16 = rt_desc(width, height, wgpu::TextureFormat::Rg16Float);
    let ldr = rt_desc(width, height, wgpu::TextureFormat::Rgba8UnormSrgb);
    let shadow_desc = rt_desc(2048, 2048, wgpu::TextureFormat::Depth32Float);

    let shadow = g.create_transient(shadow_desc);
    let depth = g.create_transient(depth_desc);
    let ssao_raw = g.create_transient(r8);
    let ssao_blur = g.create_transient(r8);
    let color_opaque = g.create_transient(hdr);
    let color_sky = g.create_transient(hdr);
    let color_trans = g.create_transient(hdr);
    let motion = g.create_transient(rg16);
    let bloom0 = g.create_transient(half);
    let bloom1 = g.create_transient(qtr);
    let bloom2 = g.create_transient(qtr);
    let bloom3 = g.create_transient(half);
    let bloom4 = g.create_transient(hdr);
    let taa = g.create_transient(hdr);
    let tonemapped = g.create_transient(ldr);
    let graded = g.create_transient(ldr);
    let fxaa = g.create_transient(ldr);
    let ui = g.create_transient(ldr);
    let dead = g.create_transient(ldr);
    let swap = g.import_external(rt_desc(width, height, wgpu::TextureFormat::Bgra8UnormSrgb));

    g.add_pass(Box::new(NoopPass("shadow_atlas")), &[PassAccess::Write(shadow)]);
    g.add_pass(Box::new(NoopPass("depth_prepass")), &[PassAccess::Write(depth)]);
    let opaque_reads: &[PassAccess] = if enable_ssao {
        g.add_pass(
            Box::new(NoopPass("ssao_trace")),
            &[PassAccess::Read(depth), PassAccess::Write(ssao_raw)],
        );
        g.add_pass(
            Box::new(NoopPass("ssao_blur")),
            &[PassAccess::Read(ssao_raw), PassAccess::Write(ssao_blur)],
        );
        &[
            PassAccess::Read(shadow),
            PassAccess::Read(depth),
            PassAccess::Read(ssao_blur),
            PassAccess::Write(color_opaque),
        ]
    } else {
        &[
            PassAccess::Read(shadow),
            PassAccess::Read(depth),
            PassAccess::Write(color_opaque),
        ]
    };
    g.add_pass(Box::new(NoopPass("opaque_pbr")), opaque_reads);
    g.add_pass(
        Box::new(NoopPass("skybox")),
        &[PassAccess::Read(depth), PassAccess::Read(color_opaque), PassAccess::Write(color_sky)],
    );
    g.add_pass(
        Box::new(NoopPass("transparent")),
        &[PassAccess::Read(depth), PassAccess::Read(color_sky), PassAccess::Write(color_trans)],
    );
    g.add_pass(
        Box::new(NoopPass("motion_vectors")),
        &[PassAccess::Read(depth), PassAccess::Write(motion)],
    );
    g.add_pass(
        Box::new(NoopPass("bloom_down_0")),
        &[PassAccess::Read(color_trans), PassAccess::Write(bloom0)],
    );
    g.add_pass(
        Box::new(NoopPass("bloom_down_1")),
        &[PassAccess::Read(bloom0), PassAccess::Write(bloom1)],
    );
    g.add_pass(
        Box::new(NoopPass("bloom_blur")),
        &[PassAccess::Read(bloom1), PassAccess::Write(bloom2)],
    );
    g.add_pass(
        Box::new(NoopPass("bloom_up_0")),
        &[PassAccess::Read(bloom2), PassAccess::Read(bloom0), PassAccess::Write(bloom3)],
    );
    g.add_pass(
        Box::new(NoopPass("bloom_composite")),
        &[PassAccess::Read(bloom3), PassAccess::Read(color_trans), PassAccess::Write(bloom4)],
    );
    g.add_pass(
        Box::new(NoopPass("taa_resolve")),
        &[PassAccess::Read(bloom4), PassAccess::Read(motion), PassAccess::Write(taa)],
    );
    g.add_pass(
        Box::new(NoopPass("tonemap")),
        &[PassAccess::Read(taa), PassAccess::Write(tonemapped)],
    );
    g.add_pass(
        Box::new(NoopPass("color_grading")),
        &[PassAccess::Read(tonemapped), PassAccess::Write(graded)],
    );
    g.add_pass(
        Box::new(NoopPass("fxaa")),
        &[PassAccess::Read(graded), PassAccess::Write(fxaa)],
    );
    let final_src = if extra_custom_pass {
        let custom = g.create_transient(ldr);
        g.add_pass(
            Box::new(NoopPass("custom_vignette")),
            &[PassAccess::Read(fxaa), PassAccess::Write(custom)],
        );
        custom
    } else {
        fxaa
    };
    g.add_pass(
        Box::new(NoopPass("ui_overlay")),
        &[PassAccess::Read(final_src), PassAccess::Write(ui)],
    );
    g.add_pass(
        Box::new(NoopPass("swap_blit")),
        &[PassAccess::Read(ui), PassAccess::Write(swap)],
    );
    g.add_pass(Box::new(NoopPass("dead_debug_overlay")), &[PassAccess::Write(dead)]);
    g.mark_output(swap);
    g
}

#[test]
fn render_graph_culls_dead_passes_and_aliases_transient_rts() {
    let mut g = RenderGraph::new();
    let desc = rt_desc(1280, 720, wgpu::TextureFormat::Rgba16Float);
    let a = g.create_transient(desc);
    let b = g.create_transient(desc);
    let c = g.create_transient(desc);
    let dead = g.create_transient(desc);
    let swap = g.import_external(ResourceDesc {
        format: wgpu::TextureFormat::Bgra8UnormSrgb,
        ..desc
    });

    let log = Arc::new(Mutex::new(Vec::new()));
    g.add_pass(Box::new(LogPass { name: "p_a", log: Arc::clone(&log) }), &[PassAccess::Write(a)]);
    g.add_pass(Box::new(LogPass { name: "p_dead", log: Arc::clone(&log) }), &[PassAccess::Write(dead)]);
    g.add_pass(
        Box::new(LogPass { name: "p_b", log: Arc::clone(&log) }),
        &[PassAccess::Read(a), PassAccess::Write(b)],
    );
    g.add_pass(
        Box::new(LogPass { name: "p_c", log: Arc::clone(&log) }),
        &[PassAccess::Read(b), PassAccess::Write(c)],
    );
    g.add_pass(
        Box::new(LogPass { name: "p_out", log: Arc::clone(&log) }),
        &[PassAccess::Read(c), PassAccess::Write(swap)],
    );
    g.mark_output(swap);

    let compiled = g.compile().expect("valid DAG");
    assert_eq!(compiled.culled_pass_count, 1);
    let nodes: Vec<_> = g.live_nodes(&compiled).collect();
    assert_eq!(
        nodes.iter().map(|node| node.name).collect::<Vec<_>>(),
        ["p_a", "p_b", "p_c", "p_out"]
    );
    assert_eq!(nodes[1].reads, &[a]);
    assert_eq!(nodes[1].writes, &[b]);
    assert!(nodes[3].resource(swap).unwrap().external);
    assert_eq!(compiled.physical_slot_count, 2);
    assert_eq!(
        nodes[0].resource(a).unwrap().physical_slot,
        nodes[2].resource(c).unwrap().physical_slot
    );
}

#[test]
fn compiled_graph_cache_hit_and_miss_parity() {
    let mut cache = CompiledGraphCache::new();

    // Initial compile.
    let g1 = build_urp_like_18_pass_graph(1280, 720, true, false);
    let expected1 = g1.compile().unwrap();
    let cached1 = cache.compile_or_reuse(&g1).unwrap();
    assert_compiled_eq(cached1, &expected1);
    assert_eq!(cache.compile_count(), 1);
    assert_eq!(cache.cached_hash(), Some(g1.topology_hash()));

    // Identical rebuilt graph must hit cache without recompiling.
    let g1_same = build_urp_like_18_pass_graph(1280, 720, true, false);
    let cached_hit = cache.compile_or_reuse(&g1_same).unwrap();
    assert_compiled_eq(cached_hit, &expected1);
    assert_eq!(cache.compile_count(), 1);

    // Pass toggle (disable SSAO) must miss and match uncached compile.
    let g2 = build_urp_like_18_pass_graph(1280, 720, false, false);
    let expected2 = g2.compile().unwrap();
    let cached2 = cache.compile_or_reuse(&g2).unwrap();
    assert_compiled_eq(cached2, &expected2);
    assert_eq!(cache.compile_count(), 2);

    // Viewport resize must miss and match uncached compile.
    let g3 = build_urp_like_18_pass_graph(1920, 1080, false, false);
    let expected3 = g3.compile().unwrap();
    let cached3 = cache.compile_or_reuse(&g3).unwrap();
    assert_compiled_eq(cached3, &expected3);
    assert_eq!(cache.compile_count(), 3);

    // Custom pass addition must miss and match uncached compile.
    let g4 = build_urp_like_18_pass_graph(1920, 1080, false, true);
    let expected4 = g4.compile().unwrap();
    let cached4 = cache.compile_or_reuse(&g4).unwrap();
    assert_compiled_eq(cached4, &expected4);
    assert_eq!(cache.compile_count(), 4);

    // Invalid graph clears cached schedule and propagates error.
    let mut bad = RenderGraph::new();
    let a = bad.create_transient(rt_desc(64, 64, wgpu::TextureFormat::Rgba8Unorm));
    let b = bad.create_transient(rt_desc(64, 64, wgpu::TextureFormat::Rgba8Unorm));
    bad.mark_output(a);
    bad.add_pass(Box::new(NoopPass("c0")), &[PassAccess::Read(b), PassAccess::Write(a)]);
    bad.add_pass(Box::new(NoopPass("c1")), &[PassAccess::Read(a), PassAccess::Write(b)]);
    assert!(matches!(cache.compile_or_reuse(&bad), Err(GraphError::Cycle(_))));
    assert!(cache.compiled().is_none());
}

#[test]
fn topology_hash_distinguishes_descs_external_outputs_and_pass_edges() {
    let base = build_urp_like_18_pass_graph(1280, 720, true, false).topology_hash();
    let same = build_urp_like_18_pass_graph(1280, 720, true, false).topology_hash();
    let resized = build_urp_like_18_pass_graph(1280, 721, true, false).topology_hash();
    let toggled = build_urp_like_18_pass_graph(1280, 720, false, false).topology_hash();
    let custom = build_urp_like_18_pass_graph(1280, 720, true, true).topology_hash();
    assert_eq!(base, same);
    assert_ne!(base, resized);
    assert_ne!(base, toggled);
    assert_ne!(base, custom);

    let mut g_a = RenderGraph::new();
    let r0 = g_a.create_transient(rt_desc(64, 64, wgpu::TextureFormat::Rgba8Unorm));
    g_a.add_pass(Box::new(NoopPass("alpha")), &[PassAccess::Write(r0)]);
    g_a.mark_output(r0);

    let mut g_b = RenderGraph::new();
    let r1 = g_b.import_external(rt_desc(64, 64, wgpu::TextureFormat::Rgba8Unorm));
    g_b.add_pass(Box::new(NoopPass("alpha")), &[PassAccess::Write(r1)]);
    g_b.mark_output(r1);

    let mut g_c = RenderGraph::new();
    let r2 = g_c.create_transient(rt_desc(64, 64, wgpu::TextureFormat::Rgba8Unorm));
    g_c.add_pass(Box::new(NoopPass("beta")), &[PassAccess::Write(r2)]);
    g_c.mark_output(r2);

    assert_ne!(g_a.topology_hash(), g_b.topology_hash());
    assert_ne!(g_a.topology_hash(), g_c.topology_hash());
}

#[test]
#[ignore = "Release microbenchmark"]
fn bench_m4_render_graph_compile_cached() {
    let graph = build_urp_like_18_pass_graph(1920, 1080, true, false);
    let mut cache = CompiledGraphCache::new();
    let _ = graph.compile().unwrap();
    let _ = cache.compile_or_reuse(&graph).unwrap();

    const ITERS: usize = 10_000;
    let t0 = crate::time::Instant::now();
    let mut uncached_steps = 0usize;
    for _ in 0..ITERS {
        let compiled = graph.compile().unwrap();
        uncached_steps = uncached_steps.wrapping_add(compiled.pass_order.len());
    }
    let uncached = t0.elapsed();

    let t1 = crate::time::Instant::now();
    let mut cached_steps = 0usize;
    for _ in 0..ITERS {
        let compiled = cache.compile_or_reuse(&graph).unwrap();
        cached_steps = cached_steps.wrapping_add(compiled.pass_order.len());
    }
    let cached = t1.elapsed();

    assert_eq!(uncached_steps, cached_steps);
    assert_eq!(cache.compile_count(), 1);
    let uncached_ns = uncached.as_nanos() as f64 / ITERS as f64;
    let cached_ns = cached.as_nanos() as f64 / ITERS as f64;
    println!(
        "bench_m4_render_graph_compile_cached (18-pass + 1 dead, {ITERS} iters): uncached={uncached_ns:.1} ns/iter, cached={cached_ns:.1} ns/iter, speedup={:.1}x",
        uncached_ns / cached_ns.max(1.0)
    );
}

use super::{Editor, Result, require, write_json};
use crate::game_input::GameScreenPlan;
use image::RgbaImage;
use me_ecs::Entity;
use me_render::{ExtractedScene, frame_debugger::{EventSourceSummary, InspectAttachmentKind, PreviewOptions}};
use me_vfx::{ParticleDiagnostic3D, ParticleRuntime3D};
use serde_json::{Value, json};

pub(super) fn run(editor: &mut Editor) -> Vec<Value> {
    let c = &editor.contract;
    let mut scenes = vec![
        ("FixedStep".to_owned(), c.main_frames.iter().chain(&c.loop_frames).map(|row| row[0]).max().unwrap_or(0)),
        ("WorldSpace".to_owned(), c.world_visibility.last().map_or(0, |row| row[0])),
        ("DepthBlend".to_owned(), c.depth_blend_fixed_step),
    ];
    scenes.extend(c.billboard_probes.keys().map(|name| (name.clone(), c.billboard_fixed_step)));
    scenes.into_iter().map(|(name, last)| {
        let mut failures = Vec::new();
        let result = capture(editor, &name, last, &mut failures);
        json!({"scene": name, "passed": result.is_ok() && failures.is_empty(), "error": result.err().map(|err| err.to_string()), "mismatches": failures})
    }).collect()
}

fn capture(editor: &mut Editor, name: &str, last: u64, failures: &mut Vec<String>) -> Result {
    editor.open(name)?;
    if let Some(gpu_rt) = editor.compositor.gpu_particles_3d.as_mut() {
        gpu_rt.reset(editor.compositor.gpu_generation);
    }
    editor.state.enter_play_mode(&mut editor.app);
    require(editor.state.is_playing, format!("{name} failed to enter Play"))?;
    let rect = editor.slot();
    let size = editor.contract.dimensions;
    let mut frames = Vec::new();
    let mut images = Vec::new();
    let mut attachments = Vec::new();
    for step in 0..=last {
        if step != 0 { editor.state.step_play_frame(&mut editor.app); }
        let (scene, w, h) = editor.compositor.prepare_game_capture(&mut editor.app, &mut editor.state, rect).ok_or("Game viewport unavailable")?;
        require([w, h] == size, format!("unexpected Game dimensions {w}x{h}"))?;
        let sample = sample(editor, &scene, step)?;
        if name == "WorldSpace" {
            world_space(editor, step, &sample, failures)?;
        }
        let capture_frame = step == last || name == "DepthBlend" && step == editor.contract.depth_blend_baseline_fixed_step;
        if capture_frame {
            let png = format!("game-{name}-f{step}.png");
            let image = editor.compositor.capture_prepared_game(&scene, w, h)?;
            image.save(editor.output.join(&png))?;
            images.push(json!({"frame": step, "path": png, "rgba_blake3": blake3::hash(image.as_raw()).to_hex().to_string()}));
            if name == "DepthBlend" || editor.contract.billboard_probes.contains_key(name) {
                match capture_attachments(editor, name, step, failures) {
                    Ok(value) => attachments.push(value),
                    Err(err) => failures.push(format!("F{step} attachments: {err}")),
                }
            }
        }
        frames.push(sample);
    }
    let info = editor.gpu.adapter.get_info();
    let fixed_dt = editor.app.world.get_resource::<ParticleRuntime3D>().ok_or("missing Play 3D particle runtime")?.simulation().fixed_dt();
    let report = json!({
        "schema_version": 1, "host": "editor", "scene": format!("assets/scenes/{name}.mscene.ron"),
        "adapter": info.name, "backend": format!("{:?}", info.backend), "driver": info.driver, "driver_info": info.driver_info,
        "format": format!("{:?}", editor.format), "width": size[0], "height": size[1], "fixed_dt": fixed_dt,
        "frames": frames, "images": images, "attachments": attachments,
    });
    write_json(&editor.output.join(format!("game-{name}.json")), &report)?;
    require(fixed_dt == editor.contract.fixed_dt, format!("{name} fixed_dt differs from contract: {fixed_dt}"))?;
    if name == "FixedStep" { fixed_step(editor, &frames, failures)?; }
    if name == "DepthBlend" {
        let final_frame = &frames[last as usize];
        let submitted = final_frame["cameras"][0]["submitted_quads"].as_u64();
        let alive = final_frame["emitters"].as_array().ok_or("missing DepthBlend emitters")?.iter().filter_map(|emitter| emitter["alive"].as_u64()).sum::<u64>();
        if alive != editor.contract.depth_blend_expected_alive { failures.push(format!("F{last} DepthBlend alive {alive}")); }
        if submitted != Some(editor.contract.depth_blend_expected_submitted_quads as u64) { failures.push(format!("F{last} DepthBlend submitted {submitted:?}")); }
        if let [baseline, final_frame] = attachments.as_slice() {
            if baseline["depth_preview_probes"] != final_frame["depth_preview_probes"] {
                failures.push("DepthBlend depth preview changed between F0 and F2".into());
            }
        }
    }
    Ok(())
}

fn sample(editor: &mut Editor, scene: &ExtractedScene, expected_frame: u64) -> Result<Value> {
    let world = &editor.app.world;
    let runtime = world.get_resource::<ParticleRuntime3D>().ok_or("missing Play 3D particle runtime")?;
    let simulation = runtime.simulation();
    let frame = simulation.fixed_step();
    require(frame == expected_frame, format!("expected fixed step F{expected_frame}, got F{frame}"))?;
    let mut emitters = Vec::new();
    let mut gpu_submitted_quads = 0usize;
    for emitter in simulation.emitters() {
        let entity_id = Entity::try_from_bits(emitter.key).and_then(|entity| me_scene::scene_record_id(world, entity)).ok_or("emitter has no persistent scene ID")?;
        let stats = emitter.stats;
        let diagnostic = emitter.diagnostic.map(|diagnostic| json!({
            "code": match diagnostic {
                ParticleDiagnostic3D::InvalidParameters(_) => "InvalidParameters",
                ParticleDiagnostic3D::InvalidTransform => "InvalidTransform",
                ParticleDiagnostic3D::NonFiniteState => "NonFiniteState",
            }, "message": diagnostic.to_string(),
        }));
        let particles: Vec<_> = emitter.particles().map(|particle| json!({
            "ordinal": particle.ordinal, "center": particle.center.to_array(), "color": particle.color,
            "size": particle.size, "age_ticks": particle.age_ticks, "life_ticks": particle.life_ticks,
        })).collect();
        emitters.push((entity_id, json!({
            "entity_id": entity_id, "seed": emitter.actual_seed, "fixed_step": emitter.fixed_step,
            "requested": stats.requested, "spawned": stats.spawned, "expired": stats.expired, "invalid": stats.invalid,
            "dropped_capacity": stats.dropped_capacity, "alive": stats.alive, "diagnostic": diagnostic, "particles": particles,
            "backend": "Cpu",
        })));
    }
    let gpu_snapshots = runtime.gpu_journal().snapshots();
    if let Some(gpu_rt) = editor.compositor.gpu_particles_3d.as_mut() {
        for snap in gpu_snapshots {
            let entity_id = Entity::try_from_bits(snap.key).and_then(|entity| me_scene::scene_record_id(world, entity)).ok_or("emitter has no persistent scene ID")?;
            let (counts, states) = gpu_rt.read_states_exact(snap.key)?;
            gpu_submitted_quads += counts.quads as usize;
            let config = gpu_rt.emitter_config(snap.key).unwrap_or(&snap.config).clone();
            let world_tf = gpu_rt.emitter_world_transform(snap.key).unwrap_or(snap.world_transform);
            let particles: Vec<_> = states.iter().map(|s| {
                let t = (f64::from(s.age_ticks) / f64::from(s.life_ticks.max(1))) as f32;
                let center = me_render::particle_3d_frame::state_world_center(&config, world_tf, s);
                let size = s.start_size * me_vfx::sample_size_curve(&config.size_curve, t);
                let color = me_vfx::sample_color_gradient(&config.color_gradient, t);
                let ordinal = u64::from(s.ordinal_lo) | (u64::from(s.ordinal_hi) << 32);
                json!({
                    "ordinal": ordinal, "center": center.to_array(), "color": color,
                    "size": size, "age_ticks": s.age_ticks, "life_ticks": s.life_ticks,
                })
            }).collect();
            emitters.push((entity_id, json!({
                "entity_id": entity_id, "seed": Some(config.seed), "fixed_step": snap.fixed_step,
                "requested": counts.requested, "spawned": counts.spawned, "expired": counts.expired, "invalid": 0u64,
                "dropped_capacity": counts.dropped_capacity, "alive": counts.alive, "diagnostic": Value::Null, "particles": particles,
                "backend": "Gpu",
            })));
        }
    }
    emitters.sort_unstable_by_key(|(id, _)| *id);
    let camera_row = |camera: &me_render::FrameCamera| {
        json!({
            "entity_id": camera.entity.and_then(|entity| me_scene::scene_record_id(world, entity)),
            "submitted_quads": scene.particle_draws_3d.submitted_quads_for_frame(camera) + gpu_submitted_quads,
            "position": camera.position.to_array(), "projection": format!("{:?}", camera.projection),
            "right": camera.right.to_array(), "up": camera.up.to_array(), "forward": camera.forward.to_array(),
            "near": camera.near, "far": camera.far, "view": camera.view.to_cols_array(), "view_proj": camera.view_proj.to_cols_array(),
            "projection_rect": camera.projection_rect, "visible_rect": camera.visible_rect,
        })
    };
    let cameras = if let Some(screen) = world.get_resource::<GameScreenPlan>().and_then(|plan| plan.0.as_deref()) {
        screen.plan.members().iter().filter_map(|member| member.frame.as_ref()).map(camera_row).collect::<Vec<_>>()
    } else {
        let camera = editor.compositor.scene_renderer.frame_camera(scene, editor.contract.dimensions).ok_or("Game frame camera unavailable")?;
        vec![camera_row(&camera)]
    };
    require(!cameras.is_empty(), "Game camera plan contains no renderable cameras")?;
    Ok(json!({"frame": frame, "emitters": emitters.into_iter().map(|(_, emitter)| emitter).collect::<Vec<_>>(), "cameras": cameras}))
}

fn world_space(editor: &Editor, step: u64, sample: &Value, failures: &mut Vec<String>) -> Result {
    let c = &editor.contract;
    let expect = c.world_visibility.iter().find(|row| row[0] == step).ok_or("missing WorldSpace contract step")?;
    let emitters = sample["emitters"].as_array().ok_or("missing emitters")?;
    let alive = emitters.iter().filter_map(|emitter| emitter["alive"].as_u64()).sum::<u64>();
    let quads = sample["cameras"][0]["submitted_quads"].as_u64();
    if alive != expect[1] || quads != Some(expect[2]) { failures.push(format!("F{step} WorldSpace alive={alive}, submitted={quads:?}, expected {expect:?}")); }
    for &id in &c.world_zero_emitters {
        let expected_alive = usize::from((1..=5).contains(&step));
        let particles = emitters.iter().find(|emitter| emitter["entity_id"] == id).and_then(|emitter| emitter["particles"].as_array());
        let count = particles.map_or(0, Vec::len);
        if count != expected_alive || particles.is_some_and(|particles| particles.iter().any(|p| p["size"] != 0.0 && p["color"][3] != 0.0)) {
            failures.push(format!("F{step} invisible emitter {id} has {count} particles or produced a nonzero quad"));
        }
    }
    let particles = emitters.iter().find(|emitter| emitter["entity_id"] == c.world_emitter_stable_id).and_then(|emitter| emitter["particles"].as_array());
    for &(_, ordinal, age, center, color, size) in c.world_samples.iter().filter(|row| row.0 == step) {
        let matches = |value: &Value, expected: f64| value.as_f64().is_some_and(|value| (value - expected).abs() <= 0.00001);
        let actual = particles.and_then(|particles| particles.iter().find(|p| p["ordinal"] == ordinal));
        if !actual.is_some_and(|p| p["age_ticks"] == age && matches(&p["size"], size)
            && center.into_iter().enumerate().all(|(i, x)| matches(&p["center"][i], x))
            && color.into_iter().enumerate().all(|(i, x)| matches(&p["color"][i], x))) {
            failures.push(format!("F{step} WorldSpace ordinal {ordinal} diverged from age/center/color/size contract: {actual:?}"));
        }
    }
    Ok(())
}

fn fixed_step(editor: &Editor, frames: &[Value], failures: &mut Vec<String>) -> Result {
    let c = &editor.contract;
    for (id, expected) in [(c.main_emitter_stable_id, &c.main_frames), (c.loop_emitter_stable_id, &c.loop_frames)] {
        let mut births = Vec::new();
        for &[step, requested, spawned, expired, dropped, alive] in expected {
            let emitters = frames[step as usize]["emitters"].as_array().ok_or("missing emitters")?;
            let actual = emitters.iter().find(|entry| entry["entity_id"] == id);
            let Some(actual) = actual.or_else(|| (step == 0).then_some(&Value::Null)) else {
                failures.push(format!("F{step} missing emitter {id}"));
                continue;
            };
            let counters = ["requested", "spawned", "expired", "dropped_capacity", "alive"].map(|key| actual[key].as_u64().unwrap_or(0));
            if counters != [requested, spawned, expired, dropped, alive] {
                failures.push(format!("F{step} emitter {id}: {counters:?} != {:?}", [requested, spawned, expired, dropped, alive]));
            }
            if let Some(particles) = actual["particles"].as_array() {
                births.extend(particles.iter().filter(|particle| particle["age_ticks"] == 0).filter_map(|particle| particle["ordinal"].as_u64()));
            }
        }
        if id == c.main_emitter_stable_id && births != c.main_spawned_ordinals { failures.push(format!("MainCount birth ordinals {births:?}")); }
    }
    Ok(())
}

fn capture_attachments(editor: &mut Editor, name: &str, step: u64, failures: &mut Vec<String>) -> Result<Value> {
    let slot = editor.slot();
    let mut frozen = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, slot)?;
    let events_path = format!("game-{name}-f{step}-events.json");
    write_json(&editor.output.join(&events_path), frozen.report())?;
    let report = frozen.report();
    let last_particle = report.events.iter().rfind(|event| event.stage_tag == "particle_3d");
    let expects_particles = name != "DepthBlend" || step != editor.contract.depth_blend_baseline_fixed_step;
    require(last_particle.is_some() == expects_particles, "unexpected presence of particle_3d draw events")?;
    let event = last_particle.or_else(|| report.events.iter().rfind(|event| {
        report.passes.iter().any(|pass| pass.pass_index == event.pass_index && pass.color_target.as_ref().is_some_and(|color| color.name == "hdr_color"))
    })).ok_or("no HDR draw event")?;
    let pass = report.passes.iter().find(|pass| pass.pass_index == event.pass_index).ok_or("HDR pass unavailable")?;
    let color = pass.color_target.as_ref().ok_or("HDR color attachment unavailable")?;
    require(color.name == "hdr_color" && color.format == "Rgba16Float", format!("unexpected attachment {} {}", color.name, color.format))?;
    let particle_events: Vec<_> = report.events.iter().filter(|event| event.stage_tag == "particle_3d").collect();
    if particle_events.iter().any(|event| event.state.depth_write || event.state.depth_compare.is_none()) {
        failures.push("particle draw lacks depth testing or enables depth writes".into());
    }
    if name == "DepthBlend" && expects_particles {
        let first_particle = particle_events.first().ok_or("missing particle draw")?.event_id;
        let transparent = report.events.iter().rfind(|event| matches!(event.source, EventSourceSummary::MeshDraw { transparent: true, .. }));
        if !transparent.is_some_and(|event| event.event_id < first_particle) { failures.push("transparent mesh did not precede particle draws".into()); }
    }
    let event_id = event.event_id as usize;
    let size = color.size;
    let color_png = format!("game-{name}-f{step}-hdr-preview.png");
    let hdr = replay_pixels(editor, &mut frozen, event_id, InspectAttachmentKind::Color0)?;
    hdr.save(editor.output.join(&color_png))?;
    let mut probes = Vec::new();
    let mut check_probe = |label: String, [x, y]: [u32; 2], expected: [u8; 4]| {
        let encoded = hdr.get_pixel(x, y).0;
        let actual = to_linear_rgba8(encoded);
        if !actual.into_iter().zip(expected).all(|(actual, expected)| actual.abs_diff(expected) <= 2) {
            failures.push(format!("F{step} {label} at ({x},{y}): {actual:?} != {expected:?}"));
        }
        probes.push(json!({"name": label, "xy": [x, y], "linear_rgba8": actual, "expected": expected, "encoded_rgba8": encoded}));
    };
    let mut depth = serde_json::Map::new();
    if name == "DepthBlend" {
        if expects_particles {
            for (label, xy, _, _, expected) in &editor.contract.depth_blend_probes { check_probe(label.clone(), *xy, *expected); }
        }
        let image = replay_pixels(editor, &mut frozen, event_id, InspectAttachmentKind::Depth)?;
        for (label, [x, y]) in &editor.contract.depth_unchanged_pixels { depth.insert(label.clone(), json!(image.get_pixel(*x, *y).0)); }
    } else if let Some(quads) = editor.contract.billboard_probes.get(name) {
        for (id, _, _, positions) in quads {
            for (i, (&position, expected)) in positions.iter().zip(editor.contract.billboard_quadrant_linear_rgba8).enumerate() {
                check_probe(format!("{id} quadrant {i}"), position, expected);
            }
        }
        for (scene, xy, expected) in &editor.contract.billboard_extra_probes {
            if scene == name { check_probe("extra coverage".into(), *xy, *expected); }
        }
    }
    Ok(json!({"frame": step, "event_report": events_path, "event_id": event_id, "size": size, "format": "Rgba16Float",
        "exposure_ev": 0, "readback": "RGBA8 sRGB preview decoded to linear RGB, alpha linear",
        "hdr_preview": color_png, "probes": probes, "depth_preview_probes": depth}))
}

fn replay_pixels(editor: &mut Editor, frozen: &mut me_render::frame_debugger::FrozenFrameSession, event: usize, attachment: InspectAttachmentKind) -> Result<RgbaImage> {
    frozen.replay(&editor.gpu, &mut editor.compositor.scene_renderer, None, event, PreviewOptions { attachment, ..Default::default() })?;
    require(frozen.preview().attachment() == Some(attachment), "frame debugger did not replay the requested attachment")?;
    let [w, h] = frozen.preview().size();
    RgbaImage::from_raw(w, h, frozen.preview().read_rgba8(&editor.gpu)?).ok_or_else(|| "invalid attachment readback size".into())
}

fn to_linear_rgba8([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let [r, g, b] = [r, g, b].map(|component| {
        let c = f64::from(component) / 255.0;
        let linear = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        (linear * 255.0).round() as u8
    });
    [r, g, b, a]
}

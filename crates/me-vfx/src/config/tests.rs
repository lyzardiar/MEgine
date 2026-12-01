use super::*;
use ParticleValidationReason::*;

#[derive(Debug, Deserialize)]
struct SceneExcerpt {
    #[serde(default)]
    particle_system_2d: Option<SerializedParticleSystem2D>,
}

#[test]
fn default_and_omitted_ron_fields_match_the_author_contract() {
    let defaults = ParticleSystem2D::default();
    let explicit: ParticleSystem2D = ron::from_str(r#"(
        enabled: true, play_on_awake: true, duration: 5.0, looping: true,
        rate_per_second: 10.0, bursts: [], max_particles: 256, shape: Point,
        direction_degrees: (0.0, 360.0), start_speed: (1.0, 1.0), lifetime: (1.0, 1.0),
        acceleration: (0.0, 0.0), start_size: (0.25, 0.25),
        size_curve: [(t: 0.0, value: 1.0), (t: 1.0, value: 1.0)],
        start_color: (1.0, 1.0, 1.0, 1.0),
        color_gradient: [(t: 0.0, value: (1.0, 1.0, 1.0, 1.0)), (t: 1.0, value: (1.0, 1.0, 1.0, 1.0))],
        seed: Fixed(1), simulation_space: Local, sprite_guid: None, sprite_path: "",
        sprite_slice_id: 0, sorting_layer: "Default", order_in_layer: 0,
        sort_mode: OldestFirst, blend_mode: Alpha,
    )"#).unwrap();
    assert_eq!(defaults, explicit);
    assert_eq!(defaults, ron::from_str::<ParticleSystem2D>("()").unwrap());
    assert_eq!(defaults.light_mode, ParticleLightMode2D::Unlit);
    assert!(!ron::to_string(&defaults).unwrap().contains("light_mode"));
    assert!(explicit.flipbook.is_default());
    assert_eq!(defaults.validate(), Ok(()));
    assert!(ron::from_str::<SceneExcerpt>("()").unwrap().particle_system_2d.is_none());
    assert_eq!(ron::from_str::<ParticleBurst>("()").unwrap(), ParticleBurst { time_seconds: 0.0, count: 1 });
}

#[test]
fn flipbook_ron_omits_defaults_and_preserves_disabled_frame_tables() {
    let old = r#"(sprite_path:"assets/Single.png",sprite_slice_id:3)"#;
    let mut emitter: ParticleSystem2D = ron::from_str(old).unwrap();
    assert!(emitter.flipbook.is_default());
    assert!(!ron::to_string(&emitter).unwrap().contains("flipbook"));
    emitter.flipbook = ron::from_str(r#"(frames:[(),(sprite_path:"assets/Strip.png",sprite_slice_id:2)],mode:FixedFps(fps:30.0),start_phase:FixedFrame(1),wrap:Clamp)"#).unwrap();
    emitter.flipbook.frames[1].sprite_guid = Some(AssetGuid::from_bytes([37; 16]));
    assert!(!emitter.flipbook.enabled);
    assert!(emitter.flipbook.frames[0].is_empty());
    assert!(!emitter.flipbook.frames[1].is_empty());
    assert_eq!(emitter.validate(), Ok(()));
    let ron = ron::to_string(&emitter).unwrap();
    assert!(ron.contains("flipbook:"));
    assert_eq!(ron::from_str::<ParticleSystem2D>(&ron).unwrap(), emitter);
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&emitter).unwrap();
    assert_eq!(rkyv::from_bytes::<ParticleSystem2D, rkyv::rancor::Error>(&bytes).unwrap(), emitter);
}

#[test]
fn flipbook_validates_in_field_order_even_when_disabled() {
    use crate::{FlipbookStartPhase2D::FixedFrame, ParticleFlipbookFrame2D, ParticleFlipbookMode2D::*};

    let mut emitter = ParticleSystem2D {
        sprite_path: "/outside.png".into(),
        flipbook: ParticleFlipbook2D { frames: vec![ParticleFlipbookFrame2D::default(); 65], ..Default::default() },
        ..Default::default()
    };
    let expect = |emitter: &ParticleSystem2D, field: &str, reason| {
        assert_eq!(emitter.validate(), Err(ParticleValidationError { field: field.into(), reason }));
    };
    expect(&emitter, "sprite_path", ProjectRelativeSpritePath);
    emitter.sprite_path.clear();
    expect(&emitter, "flipbook.frames", OutOfRange("0 to 64 frames"));
    emitter.flipbook.frames.pop();
    for path in ["/outside.png", "assets\\frame.png", "C:frame.png", "assets/../frame.png", "assets/\0.png"] {
        emitter.flipbook.frames[63].sprite_path = path.into();
        expect(&emitter, "flipbook.frames[63].sprite_path", ProjectRelativeSpritePath);
    }
    emitter.flipbook.frames[63].sprite_path.clear();
    for cycles in [0, 65] {
        emitter.flipbook.mode = OverLifetime { cycles };
        expect(&emitter, "flipbook.mode.cycles", OutOfRange("[1, 64]"));
    }
    emitter.flipbook.mode = OverLifetime { cycles: 64 };
    assert_eq!(emitter.validate(), Ok(()));
    for (fps, reason) in [(f32::NAN, NonFinite), (f32::INFINITY, NonFinite), (-1.0, OutOfRange("(0, 240]")), (0.0, OutOfRange("(0, 240]")), (240.01, OutOfRange("(0, 240]"))] {
        emitter.flipbook.mode = FixedFps { fps };
        expect(&emitter, "flipbook.mode.fps", reason);
    }
    emitter.flipbook.mode = FixedFps { fps: 240.0 };
    emitter.flipbook.start_phase = FixedFrame(64);
    expect(&emitter, "flipbook.start_phase", OutOfRange("[0, 63]"));
    emitter.flipbook.start_phase = FixedFrame(63);
    emitter.flipbook.enabled = true;
    assert_eq!(emitter.validate(), Ok(()));
    emitter.flipbook.frames.truncate(1);
    expect(&emitter, "flipbook.start_phase", OutOfRange("[0, frames.len())"));
    emitter.flipbook.enabled = false;
    assert_eq!(emitter.validate(), Ok(()));
    emitter.flipbook.enabled = true;
    emitter.flipbook.frames.clear();
    assert_eq!(emitter.validate(), Ok(()));
}

#[test]
fn main_emitter_ron_keeps_f64_time_and_tuple_shaped_fields() {
    let scene: SceneExcerpt = ron::from_str(r#"(
        particle_system_2d: Some((
            duration: 0.1,
            looping: false,
            rate_per_second: 30.0,
            bursts: [(time_seconds: 0.0, count: 2), (time_seconds: 0.0333333333333333, count: 3)],
            max_particles: 3,
            shape: Point,
            direction_degrees: (0.0, 0.0),
            start_speed: (60.0, 60.0),
            lifetime: (0.0666666666666667, 0.0666666666666667),
            start_size: (1.0, 1.0),
            size_curve: [(t: 0.0, value: 1.0), (t: 1.0, value: 0.0)],
            color_gradient: [(t: 0.0, value: (1.0, 0.0, 0.0, 1.0)), (t: 1.0, value: (0.0, 0.0, 1.0, 1.0))],
            seed: Fixed(7),
        )),
    )"#).unwrap();
    let emitter = scene.particle_system_2d.unwrap();
    assert_eq!(emitter.validate(), Ok(()));
    assert_eq!(emitter.bursts[1], ParticleBurst { time_seconds: 0.0333333333333333, count: 3 });
    assert_eq!(emitter.lifetime, [0.0666666666666667; 2]);
    assert_eq!(emitter.start_speed, [60.0; 2]);
    assert!(!emitter.looping);
    assert!(emitter.play_on_awake);
    assert_eq!(emitter.sample_size_curve(0.5), 0.5);
    assert_eq!(emitter.sample_color_gradient(0.5), [0.5, 0.0, 0.5, 1.0]);
    let ron = ron::to_string(&emitter).unwrap();
    assert!(ron.contains("direction_degrees:(0.0,0.0)"));
    assert!(ron.contains("bursts:[(time_seconds:0.0,count:2)"));
    assert!(ron.contains("size_curve:[(t:0.0,value:1.0)"));
    assert!(ron.contains("color_gradient:[(t:0.0,value:(1.0,0.0,0.0,1.0))"));
    assert_eq!(emitter, ron::from_str::<SerializedParticleSystem2D>(&ron).unwrap());
}

#[test]
fn sprite_reference_and_box_round_trip_through_ron_archive_and_ecs() {
    let mut emitter: ParticleSystem2D = ron::from_str(r#"(
        shape: Box(half_extents: (0.0, 1024.0)),
        seed: RandomOnPlay, simulation_space: World,
        sprite_path: "assets/Sprites/火花.png", sprite_slice_id: 4294967295,
        sorting_layer: "Effects", order_in_layer: -2147483648, sort_mode: YoungestFirst, blend_mode: Additive, light_mode: Lit,
    )"#).unwrap();
    emitter.sprite_guid = Some(AssetGuid::from_bytes([37; 16]));
    assert_eq!(emitter.validate(), Ok(()));
    let ron = ron::to_string(&emitter).unwrap();
    assert!(ron.contains("shape:Box(half_extents:(0.0,1024.0))"));
    assert!(ron.contains("light_mode:Lit"));
    let restored: SerializedParticleSystem2D = ron::from_str(&ron).unwrap();
    assert_eq!(restored, emitter);
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&restored).unwrap();
    let restored = rkyv::from_bytes::<SerializedParticleSystem2D, rkyv::rancor::Error>(&bytes).unwrap();
    assert_eq!(restored, emitter);
    let mut world = bevy_ecs::prelude::World::new();
    let entity = world.spawn(restored);
    assert_eq!(entity.get::<ParticleSystem2D>(), Some(&emitter));
}

#[test]
fn inclusive_limits_and_original_burst_order_are_preserved() {
    let mut emitter: ParticleSystem2D = ron::from_str(r#"(
        duration: 300.0, rate_per_second: 100000.0, max_particles: 16384,
        shape: Disk(inner_radius: 1024.0, radius: 1024.0),
        direction_degrees: (-180.0, 180.0), start_speed: (0.0, 1000.0),
        lifetime: (300.0, 300.0), acceleration: (-1000.0, 1000.0), start_size: (0.0, 64.0),
        start_color: (0.0, 1.0, 0.0, 1.0), seed: Fixed(0), order_in_layer: 2147483647,
    )"#).unwrap();
    assert_eq!(emitter.shape, ParticleShape::Disk { inner_radius: 1024.0, radius: 1024.0 });
    emitter.bursts = vec![ParticleBurst { time_seconds: 0.5, count: 16384 }; 64];
    emitter.bursts[1] = ParticleBurst { time_seconds: 0.0, count: 0 };
    emitter.bursts[2] = ParticleBurst { time_seconds: 0.5, count: 2 };
    emitter.size_curve = (0..32).map(|i| ParticleSizeKey { t: i as f32 / 31.0, value: if i == 0 { 0.0 } else { 16.0 } }).collect();
    emitter.color_gradient = (0..32).map(|i| ParticleColorKey { t: i as f32 / 31.0, value: [0.0, 1.0, 0.0, 1.0] }).collect();
    let original = emitter.clone();
    assert_eq!(emitter.validate(), Ok(()));
    assert_eq!(emitter, original);
    assert_eq!(original, ron::from_str::<ParticleSystem2D>(&ron::to_string(&emitter).unwrap()).unwrap());

    let emitter = ParticleSystem2D {
        duration: f64::from_bits(1), rate_per_second: 0.0, max_particles: 1,
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 0 }],
        shape: ParticleShape::Disk { inner_radius: 0.0, radius: 0.0 },
        direction_degrees: [f32::MAX; 2], lifetime: [f64::from_bits(1); 2],
        seed: ParticleSeed::Fixed(u32::MAX),
        ..ParticleSystem2D::default()
    };
    assert_eq!(emitter.validate(), Ok(()));
}

fn assert_invalid(emitter: &ParticleSystem2D, field: &str, reason: ParticleValidationReason) {
    assert_eq!(emitter.validate(), Err(ParticleValidationError { field: field.to_owned(), reason }));
}

#[test]
fn emission_reports_the_first_invalid_field_then_the_burst_row() {
    let mut emitter = ParticleSystem2D {
        enabled: false, duration: f64::INFINITY, rate_per_second: -1.0, max_particles: 0,
        bursts: vec![ParticleBurst::default(), ParticleBurst { time_seconds: 5.0, count: 16_385 }],
        ..ParticleSystem2D::default()
    };
    assert_invalid(&emitter, "duration", NonFinite);
    for duration in [-1.0, 0.0, 300.000_000_000_000_06] {
        emitter.duration = duration;
        assert_invalid(&emitter, "duration", OutOfRange("(0, 300]"));
    }
    emitter.duration = 5.0;
    for rate in [-1.0, 100_000.000_000_000_01] {
        emitter.rate_per_second = rate;
        assert_invalid(&emitter, "rate_per_second", OutOfRange("[0, 100000]"));
    }
    emitter.rate_per_second = f64::NAN;
    assert_invalid(&emitter, "rate_per_second", NonFinite);
    emitter.rate_per_second = 0.0;
    assert_invalid(&emitter, "bursts[1].time_seconds", OutOfRange("[0, duration)"));
    emitter.bursts[1].time_seconds = -1.0;
    assert_invalid(&emitter, "bursts[1].time_seconds", OutOfRange("[0, duration)"));
    emitter.bursts[1].time_seconds = f64::NEG_INFINITY;
    assert_invalid(&emitter, "bursts[1].time_seconds", NonFinite);
    emitter.bursts[1].time_seconds = 0.0;
    assert_invalid(&emitter, "bursts[1].count", OutOfRange("[0, 16384]"));
    emitter.bursts.resize(65, ParticleBurst::default());
    assert_invalid(&emitter, "bursts", OutOfRange("0 to 64 rows"));
    emitter.bursts.clear();
    assert_invalid(&emitter, "max_particles", OutOfRange("[1, 16384]"));
    emitter.max_particles = 16_385;
    assert_invalid(&emitter, "max_particles", OutOfRange("[1, 16384]"));
}

#[test]
fn shape_direction_and_ordered_ranges_report_the_affected_element() {
    let mut emitter = ParticleSystem2D::default();
    for (shape, field, reason) in [
        (ParticleShape::Box { half_extents: [0.0, f32::INFINITY] }, "shape.half_extents[1]", NonFinite),
        (ParticleShape::Box { half_extents: [-1.0, 0.0] }, "shape.half_extents[0]", OutOfRange("[0, 1024]")),
        (ParticleShape::Disk { inner_radius: 1025.0, radius: 1024.0 }, "shape.inner_radius", OutOfRange("[0, 1024]")),
        (ParticleShape::Disk { inner_radius: 0.0, radius: -1.0 }, "shape.radius", OutOfRange("[0, 1024]")),
        (ParticleShape::Disk { inner_radius: 0.0, radius: f32::NAN }, "shape.radius", NonFinite),
        (ParticleShape::Disk { inner_radius: 2.0, radius: 1.0 }, "shape.inner_radius", InnerRadiusExceedsRadius),
    ] {
        emitter.shape = shape;
        assert_invalid(&emitter, field, reason);
    }
    emitter.shape = ParticleShape::Point;
    for (direction, reason) in [
        ([1.0, 0.0], ReversedRange), ([0.0, f32::NAN], NonFinite), ([0.0, 360.01], DirectionSpan),
        ([-f32::from_bits(1), 360.0], DirectionSpan), ([-f32::MAX, f32::MAX], DirectionSpan),
    ] {
        emitter.direction_degrees = direction;
        assert_invalid(&emitter, "direction_degrees[1]", reason);
    }
    emitter.direction_degrees = [-360.0, 0.0];
    assert_eq!(emitter.validate(), Ok(()));
    for (speed, field, reason) in [
        ([-1.0, 0.0], "start_speed[0]", OutOfRange("[0, 1000]")),
        ([0.0, 1001.0], "start_speed[1]", OutOfRange("[0, 1000]")),
        ([2.0, 1.0], "start_speed[1]", ReversedRange),
    ] {
        emitter.start_speed = speed;
        assert_invalid(&emitter, field, reason);
    }
    emitter.start_speed = [1.0; 2];
    for (lifetime, field, reason) in [
        ([0.0, 1.0], "lifetime[0]", OutOfRange("(0, 300]")),
        ([1.0, 301.0], "lifetime[1]", OutOfRange("(0, 300]")),
        ([2.0, 1.0], "lifetime[1]", ReversedRange),
        ([1.0, f64::INFINITY], "lifetime[1]", NonFinite),
    ] {
        emitter.lifetime = lifetime;
        assert_invalid(&emitter, field, reason);
    }
    emitter.lifetime = [1.0; 2];
    for (acceleration, field, reason) in [
        ([-1001.0, 0.0], "acceleration[0]", OutOfRange("[-1000, 1000]")),
        ([0.0, 1001.0], "acceleration[1]", OutOfRange("[-1000, 1000]")),
        ([0.0, f32::NAN], "acceleration[1]", NonFinite),
    ] {
        emitter.acceleration = acceleration;
        assert_invalid(&emitter, field, reason);
    }
    emitter.acceleration = [0.0; 2];
    for (size, field, reason) in [
        ([-1.0, 0.0], "start_size[0]", OutOfRange("[0, 64]")),
        ([0.0, 65.0], "start_size[1]", OutOfRange("[0, 64]")),
        ([2.0, 1.0], "start_size[1]", ReversedRange),
    ] {
        emitter.start_size = size;
        assert_invalid(&emitter, field, reason);
    }
}

#[test]
fn appearance_reports_list_length_key_order_and_color_channels() {
    let mut emitter = ParticleSystem2D::default();
    let size_keys = emitter.size_curve.clone();
    let color_keys = emitter.color_gradient.clone();
    for len in [0, 33] {
        emitter.size_curve.resize(len, size_keys[0]);
        assert_invalid(&emitter, "size_curve", OutOfRange("1 to 32 keys"));
    }
    emitter.size_curve = size_keys.clone();
    emitter.size_curve[0].t = 0.5;
    for t in [0.0, 0.5] {
        emitter.size_curve[1].t = t;
        assert_invalid(&emitter, "size_curve[1].t", KeyTimesNotIncreasing);
    }
    for t in [-0.1, 1.1] {
        emitter.size_curve[1].t = t;
        assert_invalid(&emitter, "size_curve[1].t", OutOfRange("[0, 1]"));
    }
    emitter.size_curve[1].t = f32::NAN;
    assert_invalid(&emitter, "size_curve[1].t", NonFinite);
    emitter.size_curve[1].t = 1.0;
    for value in [-1.0, 17.0] {
        emitter.size_curve[1].value = value;
        assert_invalid(&emitter, "size_curve[1].value", OutOfRange("[0, 16]"));
    }
    emitter.size_curve = size_keys;
    for value in [-0.1, 1.1] {
        emitter.start_color[3] = value;
        assert_invalid(&emitter, "start_color[3]", OutOfRange("[0, 1]"));
    }
    emitter.start_color[3] = f32::INFINITY;
    assert_invalid(&emitter, "start_color[3]", NonFinite);
    emitter.start_color[3] = 1.0;
    for len in [0, 33] {
        emitter.color_gradient.resize(len, color_keys[0]);
        assert_invalid(&emitter, "color_gradient", OutOfRange("1 to 32 keys"));
    }
    emitter.color_gradient = color_keys;
    emitter.color_gradient[1].t = 0.0;
    assert_invalid(&emitter, "color_gradient[1].t", KeyTimesNotIncreasing);
    emitter.color_gradient[1].t = 2.0;
    assert_invalid(&emitter, "color_gradient[1].t", OutOfRange("[0, 1]"));
    emitter.color_gradient[1].t = 1.0;
    emitter.color_gradient[1].value[2] = 2.0;
    assert_invalid(&emitter, "color_gradient[1].value[2]", OutOfRange("[0, 1]"));
    emitter.color_gradient[1].value[2] = f32::NAN;
    assert_invalid(&emitter, "color_gradient[1].value[2]", NonFinite);
}

#[test]
fn invalid_ron_retains_raw_data_and_sprite_path_validation_is_lexical() {
    let mut emitter: ParticleSystem2D = ron::from_str(r#"(
        duration: 0.25, bursts: [(time_seconds: 2.0, count: 9)],
        sprite_path: "assets/missing.png", sprite_slice_id: 7,
    )"#).unwrap();
    let original = emitter.clone();
    assert_invalid(&emitter, "bursts[0].time_seconds", OutOfRange("[0, duration)"));
    assert_eq!(emitter, original);
    assert_eq!(original, ron::from_str::<ParticleSystem2D>(&ron::to_string(&emitter).unwrap()).unwrap());
    emitter.bursts.clear();
    assert_eq!(emitter.validate(), Ok(()));
    for path in ["/assets/spark.png", "C:/assets/spark.png", "assets/fx/../spark.png", r"\\server\share\spark.png", "assets/\0spark.png"] {
        emitter.sprite_path = path.to_owned();
        assert_invalid(&emitter, "sprite_path", ProjectRelativeSpritePath);
        assert_eq!(emitter.sprite_path, path);
    }
}

#[test]
fn sampling_holds_endpoints_and_interpolates_each_segment_including_alpha() {
    let sizes = [
        ParticleSizeKey { t: 0.25, value: 2.0 },
        ParticleSizeKey { t: 0.50, value: 6.0 },
        ParticleSizeKey { t: 0.75, value: 0.0 },
    ];
    let colors = [
        ParticleColorKey { t: 0.25, value: [1.0, 0.0, 0.0, 1.0] },
        ParticleColorKey { t: 0.50, value: [0.0, 1.0, 0.0, 0.5] },
        ParticleColorKey { t: 0.75, value: [0.0, 0.0, 1.0, 0.0] },
    ];
    let emitter = ParticleSystem2D { size_curve: sizes.to_vec(), color_gradient: colors.to_vec(), ..ParticleSystem2D::default() };
    assert_eq!(emitter.validate(), Ok(()));
    for t in [f32::NEG_INFINITY, -1.0, 0.25, 0.5, 0.75, 1.0, f32::INFINITY] {
        let i = if t <= 0.25 { 0 } else if t <= 0.5 { 1 } else { 2 };
        assert_eq!(emitter.sample_size_curve(t), sizes[i].value);
        assert_eq!(emitter.sample_color_gradient(t), colors[i].value);
        assert_eq!(sample_size_curve(&sizes[1..2], t), sizes[1].value);
        assert_eq!(sample_color_gradient(&colors[1..2], t), colors[1].value);
    }
    assert_eq!(sample_size_curve(&sizes, 0.375), 4.0);
    assert_eq!(sample_size_curve(&sizes, 0.625), 3.0);
    assert_eq!(sample_color_gradient(&colors, 0.375), [0.5, 0.5, 0.0, 0.75]);
    assert_eq!(sample_color_gradient(&colors, 0.625), [0.0, 0.5, 0.5, 0.25]);
    assert_eq!(sample_size_curve(&[], 0.5), 1.0);
    assert_eq!(sample_color_gradient(&[], 0.5), [1.0; 4]);
}

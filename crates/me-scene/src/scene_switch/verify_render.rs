use super::*;
use std::io::Write;

const SHARED: (&str, [u8; 4]) = ("assets/textures/shared_mark.png", [80, 205, 122, 255]);
const OVERSIZED: &str = "assets/textures/upload_failure.png";
const FAILURE: &str = "assets/scenes/UploadFailure.mscene.ron";
const STEPS_ENV: &str = "MEGINE_VERIFY_SCENE_SWITCH_STEPS";
const DEFAULT_STEPS: usize = 8;
const MAX_STEPS: usize = 100;

pub const SIZE: [u32; 2] = [320, 180];

#[derive(Clone, Copy)]
pub struct SwitchSteps(usize);

impl SwitchSteps {
    pub fn from_env() -> Result<Self> {
        match std::env::var(STEPS_ENV) {
            Ok(value) => Self::parse(&value),
            Err(std::env::VarError::NotPresent) => Ok(Self(DEFAULT_STEPS)),
            Err(_) => Self::parse(""),
        }
    }

    fn parse(value: &str) -> Result<Self> {
        value.parse::<usize>().ok().filter(|steps| (2..=MAX_STEPS).contains(steps) && steps % 2 == 0)
            .map(Self).ok_or_else(|| format!("{STEPS_ENV} must be an even integer from 2 to {MAX_STEPS}").into())
    }
}

pub fn prepare_fixture(output: &Path, max_texture_side: u32, include_shared: bool) -> Result<Project> {
    let root = prepare(output)?;
    if !include_shared { return Ok(Project::open(&root)?); }
    let mut manifest = Project::open(&root)?.manifest;
    for (path, width, height, color) in [(SHARED.0, 16, 16, SHARED.1), (OVERSIZED, max_texture_side + 1, 1, [255; 4])] {
        let file = root.join(path);
        image::RgbaImage::from_pixel(width, height, image::Rgba(color)).save(&file)?;
        AssetMeta::for_path(path, ImporterKind::Sprite).write(&file)?;
    }
    for (name, path, failed) in [
        ("Outpost", OUTPOST, false),
        ("Sanctum", "assets/scenes/Sanctum.mscene.ron", false),
        ("UploadFailure", FAILURE, true),
    ] {
        let source = if failed { "assets/scenes/Sanctum.mscene.ron" } else { path };
        let mut world = World::new();
        crate::format::try_restore_scene_snapshot(&mut world, &crate::load_scene_ron(&root.join(source))?)?;
        let canvas = world.query_filtered::<Entity, me_ecs::With<UiCanvas>>().iter(&world).next().ok_or("missing fixture Canvas")?;
        add_image(&mut world, canvas, SHARED.0, 50.0);
        if failed { add_image(&mut world, canvas, OVERSIZED, -50.0); }
        save_scene_ron(&root.join(path), &capture_scene_snapshot(&mut world, name))?;
    }
    let meta = AssetMeta::for_path(FAILURE, ImporterKind::Scene);
    meta.write(&root.join(FAILURE))?;
    manifest.scenes.as_mut().ok_or("missing fixture scene list")?.push(ProjectSceneEntry {
        guid: meta.guid, path: FAILURE.into(), enabled: true,
    });
    me_project::atomic_ron(&root.join(PROJECT_FILE), &manifest, true)?;
    Ok(Project::open(&root)?)
}

fn add_image(world: &mut World, canvas: Entity, path: &str, x: f32) {
    world.spawn((SceneName(path.into()), ParentEntity(canvas), RectTransform { anchored_position: [x, 0.0], size_delta: [24.0; 2], ..Default::default() },
        UiImage { sprite_path: path.into(), sprite_guid: Some(AssetMeta::for_path(path, ImporterKind::Sprite).guid), raycast_target: false, ..Default::default() }));
}

pub struct Frame {
    pub image: image::RgbaImage,
    pub resident_slots: Vec<(u16, u64)>,
    pub memory: Option<GpuMemory>,
}

#[derive(Clone, Copy, serde::Serialize)]
pub struct GpuMemory {
    pub allocated_bytes: u64,
    pub reserved_bytes: u64,
}

#[derive(Clone, Copy, serde::Serialize)]
struct SceneBaseline {
    entities: usize,
    resident_count: usize,
    memory: Option<GpuMemory>,
}

pub fn run_gpu<H>(
    app: &mut App, host: &mut H, output: &Path, failure: Option<me_base::AssetGuid>, steps: SwitchSteps,
    advance: impl Fn(&mut H, &mut App) -> Result<bool>,
    mut capture: impl FnMut(&mut H, &mut App) -> Result<Frame>,
    click: impl Fn(&mut World, [f32; 2], &str) -> std::result::Result<(), String>,
) -> Result {
    if failure.is_none() {
        let outpost = capture(host, app)?;
        check(outpost.resident_slots.len() == 1, "Outpost must have one resident texture")?;
        let mut slots = outpost.resident_slots;
        let outpost_entities = app.world.query::<&SceneName>().iter(&app.world).count();
        let mut rows = Vec::new();
        for (point, name, sanctum) in [([270.0, 140.0], "Sanctum", true), ([160.0, 140.0], "Outpost", false)] {
            click(&mut app.world, point, name)?;
            check(advance(host, app)?, "Single did not commit at the render boundary")?;
            check(count_outpost_destroy(app) == usize::from(sanctum), "unexpected Outpost onDestroy count")?;
            let frame = capture(host, app)?;
            let pixel = frame.image.get_pixel(160, 90).0;
            check(pixel_matches(pixel, BADGES[usize::from(sanctum)].1), &format!("unexpected {name} badge {pixel:?}"))?;
            check(frame.resident_slots.len() == 1 && frame.resident_slots != slots, "old exclusive texture stayed resident")?;
            let entities = app.world.query::<&SceneName>().iter(&app.world).count();
            if !sanctum {
                check(entities == outpost_entities, "return changed Outpost entity count")?;
                check(app.world.query::<&UiText>().iter(&app.world).any(|text| text.text == "Clicks: 0"), "return did not reset the Canvas counter")?;
            }
            frame.image.save(output.join(format!("{}.png", name.to_lowercase())))?;
            slots = frame.resident_slots;
            rows.push(serde_json::json!({ "scene": name, "resident_count": slots.len(), "slots": slots, "badge_rgba": pixel, "entities": entities }));
        }
        fs::write(output.join("render-residency.json"), serde_json::to_vec_pretty(&rows)?)?;
        return Ok(());
    }
    let failure = failure.expect("GPU upload failure fixture");
    let outpost = scene_entity(&mut app.world, "Outpost")?;
    check(outpost_script_active(app, outpost), "initial Outpost script slot did not start")?;
    click(&mut app.world, [60.0, 140.0], "Increment")?;
    let before = capture(host, app)?;
    before.image.save(output.join("outpost-before-upload-failure.png"))?;
    check_pixels(&before, false)?;
    check(before.resident_slots.len() == 2, "initial Outpost must have two resident textures")?;

    check(app.world.resource_mut::<SceneSwitchQueue>().load_by_guid(failure), "GPU failure request was not accepted")?;
    check(!advance(host, app)?, "scene replaced after GPU upload failure")?;
    let queue = app.world.resource::<SceneSwitchQueue>();
    check(queue.current.path == OUTPOST, "GPU upload failure changed the current scene")?;
    let error = queue.last_error.as_ref().ok_or("missing GPU upload diagnostic")?.clone();
    check(error.code == "SceneCorruptOrUnsupported" && error.message.contains("scene texture upload") && error.message.contains("exceeds device bounds"),
        &format!("unexpected GPU upload diagnostic: {error}"))?;
    let destroy_calls = count_outpost_destroy(app);
    check(destroy_calls == 0, "upload failure invoked Outpost onDestroy")?;
    check(app.world.get::<SceneName>(outpost).is_some_and(|name| name.0 == "Outpost"), "upload failure replaced live entity")?;
    check(outpost_script_active(app, outpost), "upload failure released the live Outpost script slot")?;
    let after = capture(host, app)?;
    after.image.save(output.join("outpost-after-upload-failure.png"))?;
    check(after.image == before.image, "upload failure changed the live frame")?;
    check(after.resident_slots == before.resident_slots, "upload failure changed the live texture table")?;
    click(&mut app.world, [60.0, 140.0], "Increment")?;
    let counter = app.world.get::<LocalTransform>(outpost).ok_or("missing live transform")?.translation[0];
    check(counter == 2.0, "upload failure reset the script counter")?;
    check(app.world.query::<&UiText>().iter(&app.world).any(|text| text.text == "Clicks: 2"), "upload failure reset script-driven text")?;

    let mut rows = Vec::with_capacity(steps.0);
    let mut progress = fs::File::create(output.join("render-residency-steps.jsonl"))?;
    let mut previous = after.resident_slots;
    let mut shared = None;
    let mut baselines: [Option<SceneBaseline>; 2] = [None; 2];
    let mut previous_entity = outpost;
    for step in 1..=steps.0 {
        let sanctum = step % 2 != 0;
        let (point, name) = if sanctum { ([270.0, 140.0], "Sanctum") } else { ([160.0, 140.0], "Outpost") };
        click(&mut app.world, point, name)?;
        check(advance(host, app)?, "Single did not commit at the render boundary")?;
        check(app.world.resource::<SceneSwitchQueue>().current.name == name, "Single committed an unexpected scene")?;
        let destroy_calls = count_outpost_destroy(app);
        check(destroy_calls == usize::from(sanctum), "successful Single invoked the wrong number of Outpost onDestroy callbacks")?;
        let entity = scene_entity(&mut app.world, name)?;
        check(app.world.get_entity(previous_entity).is_err(), "Single kept the previous scene root")?;
        check(app.world.non_send::<ScriptHost>().slot_status(previous_entity, 1).is_none(), "Single kept the previous scene script slot")?;
        if !sanctum {
            check(outpost_script_active(app, entity), "return did not start the new Outpost script slot")?;
            check(app.world.query::<&UiText>().iter(&app.world).any(|text| text.text == "Clicks: 0"), "return did not reset the Canvas counter")?;
        }
        let frame = capture(host, app)?;
        check_pixels(&frame, sanctum)?;
        if step <= 2 { frame.image.save(output.join(format!("{}.png", name.to_lowercase())))?; }
        check(frame.resident_slots.len() == 2, "scene-exclusive textures accumulated across Single")?;
        let common = frame.resident_slots.iter().filter(|slot| previous.contains(slot)).copied().collect::<Vec<_>>();
        check(common.len() == 1, "Single must keep the shared handle and release the previous exclusive handle")?;
        let common = common[0];
        check(shared.get_or_insert(common) == &common, "shared handle changed during round trips")?;
        let old_exclusive = previous.iter().copied().find(|&slot| slot != common).ok_or("previous exclusive slot is missing")?;
        let exclusive = frame.resident_slots.iter().copied().find(|&slot| slot != common).ok_or("current exclusive slot is missing")?;
        check(exclusive.1 > old_exclusive.1, "exclusive texture generation did not advance")?;
        let entities = app.world.query::<&SceneName>().iter(&app.world).count();
        let resident_count = frame.resident_slots.len();
        let baseline = baselines[usize::from(sanctum)].get_or_insert(SceneBaseline { entities, resident_count, memory: frame.memory });
        let row = serde_json::json!({ "step": step, "scene": name, "resident_count": resident_count, "slots": frame.resident_slots,
            "previous_exclusive_slot": old_exclusive, "exclusive_slot": exclusive, "outpost_on_destroy_calls": destroy_calls,
            "previous_script_slot_released": true, "badge_rgba": frame.image.get_pixel(160, 90).0,
            "shared_rgba": frame.image.get_pixel(210, 90).0, "entities": entities, "gpu_memory": frame.memory });
        serde_json::to_writer(&mut progress, &row)?;
        progress.write_all(b"\n")?;
        check(entities == baseline.entities && resident_count == baseline.resident_count, &format!("{name} step {step}: entity or resident slot count changed"))?;
        match (frame.memory, baseline.memory) {
            (Some(current), Some(first)) => check(current.allocated_bytes <= first.allocated_bytes,
                &format!("{name} step {step}: GPU allocated bytes grew from {} to {}", first.allocated_bytes, current.allocated_bytes))?,
            (None, None) => {},
            _ => return Err(format!("{name} step {step}: GPU allocator reporting changed").into()),
        }
        rows.push(row);
        previous = frame.resident_slots;
        previous_entity = entity;
    }
    fs::write(output.join("render-residency.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "upload_error": error, "failure_active_scene": OUTPOST, "failure_on_destroy_calls": destroy_calls,
        "failure_identical_frame": true, "failure_identical_slots": before.resident_slots,
        "clicks_after_failure": counter, "shared_slot": shared, "requested_steps": steps.0,
        "scene_baselines": { "Outpost": baselines[0], "Sanctum": baselines[1] }, "steps": rows,
    }))?)?;
    Ok(())
}

fn scene_entity(world: &mut World, name: &str) -> Result<Entity> {
    world.query::<(Entity, &SceneName)>().iter(world).find_map(|(entity, entry)| (entry.0 == name).then_some(entity))
        .ok_or_else(|| format!("missing {name}").into())
}

fn outpost_script_active(app: &App, entity: Entity) -> bool {
    app.world.non_send::<ScriptHost>().slot_status(entity, 1).is_some_and(|slot| slot.awake_called && slot.start_called && slot.currently_enabled && slot.fault.is_none())
}

fn count_outpost_destroy(app: &mut App) -> usize {
    app.world.non_send_mut::<ScriptHost>().drain_logs().iter().filter(|log| log.message == DESTROYED).count()
}

fn check_pixels(frame: &Frame, sanctum: bool) -> Result {
    let badge = BADGES[usize::from(sanctum)].1;
    for (x, expected) in [(160, badge), (210, SHARED.1)] {
        let actual = frame.image.get_pixel(x, 90).0;
        check(pixel_matches(actual, expected), &format!("offscreen pixel at ({x},90): {actual:?}, expected {expected:?}"))?;
    }
    Ok(())
}

fn pixel_matches(actual: [u8; 4], expected: [u8; 4]) -> bool {
    actual.into_iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_the_switch_step_boundaries() {
        for valid in ["2", "8", "100"] { assert!(SwitchSteps::parse(valid).is_ok()); }
        for invalid in ["", "0", "1", "9", "101", "102", "18446744073709551616", "many"] {
            assert!(SwitchSteps::parse(invalid).is_err(), "{invalid}");
        }
    }
}

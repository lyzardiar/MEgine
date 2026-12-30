use super::*;
use me_scene::{SceneAsset, capture_scene_document, load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron};

const FIXTURES: &str = "crates/me-scene/tests/fixtures";
const PC08_RON: &[u8] = include_bytes!("../../../../me-scene/tests/fixtures/polygon-collider-pc08-v33.mscene.ron");
const PC08_BIN: &[u8] = include_bytes!("../../../../me-scene/tests/fixtures/polygon-collider-pc08-v33.mscene.bin");
const FIELDS_RON: &[u8] = include_bytes!("../../../../me-scene/tests/fixtures/polygon-collider-fields-v33.mscene.ron");
const FIELDS_BIN: &[u8] = include_bytes!("../../../../me-scene/tests/fixtures/polygon-collider-fields-v33.mscene.bin");

pub(super) fn saved(run: &mut Replay<'_>, source: &Path) -> Result {
    run.inputs.push(source.to_owned());
    ensure(source.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(".mscene.ron")),
        || format!("{SAVED_SCENE} expects the Editor's saved .mscene.ron"))?;
    let path = run.root.join("assets/pc07-editor-saved.mscene.ron");
    fs::copy(source, &path).map_err(|error| format!("copy Editor PC-07 scene {}: {error}", source.display()))?;
    let document = load_scene_ron(&path).map_err(message)?;
    let expected = document.entities.iter().find(|row| row.stable_id == 1).and_then(|row| row.collider_2d.as_ref()).ok_or("saved PC-07 collider missing")?;
    let mut points = U;
    points[5] = [1., 1.5];
    let ColliderShape2D::Polygon { vertices } = &expected.shape else { return Err("saved PC-07 collider is not a polygon".into()); };
    ensure(vertices.len() == points.len() && vertices.iter().zip(points)
        .all(|(&actual, target)| Vec2::from_array(actual).distance(Vec2::from_array(target)) <= EPS),
        || format!("PC-07 input requires the Editor's saved vertex-5 edit, got ordered vertices {vertices:?}"))?;
    run.load(&path)?;
    let owner = run.entity(1)?;
    let sample = run.sample("reopened", 0, &[ray(Vec2::new(2., 5.), Vec2::NEG_Y, 6., false)], &[Vec2::new(0.5, 2.)], &[])?;
    let actual = run.world().get::<Collider2D>(owner).ok_or("runtime PC-07 collider missing")?.clone();
    let equal = &actual == expected;
    run.steps.last_mut().unwrap()["archive"] = json!({"editor_saved_scene": source, "loaded_copy": path, "decoded": expected, "runtime": actual});
    ensure(equal && sample.points[0] == [owner], || "PC-07 reopen changed collider fields or point hit".into())?;
    let hits = &sample.rays[0];
    ensure(matches!(hits.as_slice(), [hit] if hit.entity == owner && close(hit.toi, 3.75) && hit.point.distance(Vec2::new(2., 1.25)) <= EPS),
        || format!("PC-07 reopen expected F0 TOI 3.75, got {hits:?}"))
}

fn fields(scene: &SceneAsset) -> Vec<(u64, Collider2D)> {
    let mut fields: Vec<_> = scene.entities.iter().filter_map(|row| Some((row.stable_id, row.collider_2d.clone()?))).collect();
    fields.sort_by_key(|row| row.0);
    fields
}

fn legacy_queries(run: &mut Replay<'_>, phase: &str, step: u64) -> Result {
    let queries = [0., 4., 8., 12.].map(|x| ray(Vec2::new(x, 3.), Vec2::NEG_Y, 4., true));
    let sample = run.sample(phase, step, &queries, &[], &[])?;
    for (index, toi) in [2.5, 2.5, 2.5, 2.].into_iter().enumerate() {
        let owner = run.entity(index as u64 + 1)?;
        hit(&sample, index, owner, toi, queries[index].origin + Vec2::NEG_Y * toi, Vec2::Y)?;
    }
    ensure(sample.events.collisions.is_empty() && sample.events.triggers.is_empty(), || "PC-08 isolated legacy colliders produced unexpected events".into())
}

fn legacy_variant(run: &mut Replay<'_>, name: &str, ron_fixture: &[u8], bin_fixture: &[u8], query: bool) -> Result {
    let fixture = if query { "polygon-collider-pc08-v33" } else { "polygon-collider-fields-v33" };
    let old_ron = run.root.join("assets").join(format!("{name}-v33.mscene.ron"));
    let old_bin = run.root.join("assets").join(format!("{name}-v33.mscene.bin"));
    fs::write(&old_ron, ron_fixture).map_err(message)?;
    fs::write(&old_bin, bin_fixture).map_err(message)?;
    ensure(bin_fixture.starts_with(b"MSCENE33"), || "PC-08 fixture is not the frozen MSCENE33 archive".into())?;
    let source = load_scene_ron(&old_ron).map_err(message)?;
    let decoded = load_scene_bin(&old_bin).map_err(message)?;
    let expected = fields(&source);
    ensure(expected.len() == 4 && expected == fields(&decoded), || "legacy RON and MSCENE33 disagree on collider fields".into())?;
    let shapes = [ColliderShape2D::Cuboid { half_extents: [0.5; 2] }, ColliderShape2D::Ball { radius: 0.5 },
        ColliderShape2D::CapsuleX { half_height: 0.5, radius: 0.5 }, ColliderShape2D::CapsuleY { half_height: 0.5, radius: 0.5 }];
    for (index, (id, collider)) in expected.iter().enumerate() {
        let offsets = [[0.125, -0.25], [-0.125, 0.5], [0.375, -0.5], [-0.75, 0.25]];
        let expected_offset = if query { [0.; 2] } else { offsets[index] };
        ensure(*id == index as u64 + 1 && collider.shape == shapes[index] && collider.enabled == (query || index % 2 == 0)
            && collider.offset == expected_offset && close(collider.friction, [0.125, 0.25, 0.375, 0.5][index])
            && close(collider.restitution, [0., 0.125, 0.25, 0.375][index]) && close(collider.density, [0.5, 0.75, 1.25, 1.5][index])
            && collider.is_sensor == (!query && index % 2 == 0) && collider.collision_mask == [1, 5, 1 << 31, u32::MAX][index],
            || format!("{name}: legacy collider #{id} does not match the frozen fields: {collider:?}"))?;
    }
    for (encoding, path) in [("ron", old_ron), ("bin", old_bin)] {
        let label = format!("{name}-{encoding}");
        run.load(&path)?;
        if query {
            legacy_queries(run, &format!("{label}-old"), 0)?;
            run.step();
            legacy_queries(run, &format!("{label}-old"), 1)?;
        }
        let captured = capture_scene_document(run.world(), &source.name);
        let current_ron = run.root.join("assets").join(format!("{label}-current.mscene.ron"));
        let current_bin = run.root.join("assets").join(format!("{label}-current.mscene.bin"));
        save_scene_ron(&current_ron, &captured).map_err(message)?;
        save_scene_bin(&current_bin, &captured).map_err(message)?;
        let bytes = fs::read(&current_bin).map_err(message)?;
        let magic = std::str::from_utf8(bytes.get(..8).ok_or("missing current binary magic")?).map_err(message)?;
        for (suffix, current, read) in [("ron", current_ron, load_scene_ron as fn(&Path) -> std::result::Result<SceneAsset, _>), ("bin", current_bin, load_scene_bin)] {
            let archive = fields(&read(&current).map_err(message)?);
            run.load(&current)?;
            if query { legacy_queries(run, &format!("{label}-current-{suffix}"), 0)?; }
            let restored = fields(&capture_scene_document(run.world(), &source.name));
            let authored = fields(&captured);
            run.steps.push(json!({"id": format!("{label}-archive-{suffix}"), "input": path, "fixture": format!("{FIXTURES}/{fixture}.mscene.{encoding}"),
                "output": current, "old_binary_magic": "MSCENE33", "current_binary_magic": magic, "schema_version": SCENE_SCHEMA_VERSION,
                "decoded": expected, "captured": authored, "resaved": archive, "reopened": restored}));
            ensure(magic.as_bytes() == me_scene::format::SCENE_BIN_MAGIC && authored == expected && archive == expected && restored == expected,
                || format!("{label}: legacy collider fields changed during {suffix} save/reopen"))?;
        }
    }
    Ok(())
}

pub(super) fn legacy(run: &mut Replay<'_>) -> Result {
    legacy_variant(run, "pc08-query", PC08_RON, PC08_BIN, true)?;
    legacy_variant(run, "pc08-fields", FIELDS_RON, FIELDS_BIN, false)
}

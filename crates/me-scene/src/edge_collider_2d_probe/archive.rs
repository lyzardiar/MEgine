use super::*;
use crate::{PrefabAsset, PrefabSourceRef, SceneAsset, SerializedPrefabLink, capture_scene_document, format::{SCENE_BIN_MAGIC, encode_scene_bin},
    load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron};
use me_physics::ColliderShape2D;

const OLD_MAGIC: &[u8; 8] = b"MSCENE61";

fn fields(scene: &SceneAsset) -> BTreeMap<u64, (Collider2D, Option<SerializedPrefabLink>)> {
    scene.entities.iter().filter_map(|row| Some((row.stable_id, (row.collider_2d.clone()?, row.prefab_link.clone())))).collect()
}

pub(super) fn round_trip(run: &mut Replay<'_>) -> Result {
    let edited = [[-1., 0.], H[1], H[2]];
    if let Some(authored) = run.authored {
        let authored = authored.to_owned();
        let document = if authored.extension().is_some_and(|extension| extension == "bin") {
            load_scene_bin(&authored)
        } else { load_scene_ron(&authored) }.map_err(message)?;
        let sha = hash(&authored)?;
        run.inputs.insert(authored, sha);
        let authored_shape = fields(&document).remove(&1).ok_or("missing author-saved Edge instance 1")?.0.shape;
        ensure(authored_shape == (ColliderShape2D::Edge { vertices: edited.to_vec() }),
            || format!("author-saved Edge points did not match H′: {authored_shape:?}"))?;
        current_encodings(run, "edge-author", &document, current_queries)?;
    }
    let rich = Collider2D {
        shape: ColliderShape2D::Edge { vertices: edited.to_vec() },
        friction: 0.375, restitution: 0.125, density: 1.25, offset: [0.125, -0.25], is_sensor: true, collision_mask: 18,
        ..Collider2D::default()
    };
    run.fixture("ec08-edge", ZERO, &[at(1, ZERO, &edge(&edited, "")), at(2, [10., 1.], &edge(&H, ""))])?;
    let mut source = capture_scene_document(run.world(), "ec08-edge");
    let row = source.entities.iter_mut().find(|row| row.stable_id == 2).ok_or("missing Prefab source row")?;
    let mut prefab_row = row.clone();
    prefab_row.translation = [0.; 3];
    prefab_row.collider_2d = Some(Collider2D { shape: ColliderShape2D::Edge { vertices: H.to_vec() }, ..Collider2D::default() });
    let prefab = PrefabAsset { schema_version: source.schema_version, name: "Edge source".into(), entities: vec![prefab_row] };
    let relative = "assets/EdgeSource.prefab.ron";
    let prefab_path = run.root.join(relative);
    let prefab_text = ron::ser::to_string(&prefab).map_err(message)?;
    if prefab_path.exists() {
        ensure(fs::read_to_string(&prefab_path).map_err(message)? == prefab_text, || format!("unexpected prior Prefab input {}", prefab_path.display()))?;
    } else {
        me_asset::create_prefab_asset(&run.root, relative, prefab_text.as_bytes()).map_err(message)?;
    }
    run.inputs.insert(prefab_path.clone(), hash(&prefab_path)?);
    let mut keys = ["shape", "offset", "friction", "restitution", "density", "is_sensor", "collision_mask"].map(|key| format!("collider_2d.{key}")).to_vec();
    keys.push("transform.translation".into());
    row.collider_2d = Some(rich);
    row.prefab_link = Some(SerializedPrefabLink {
        source: PrefabSourceRef { guid: None, path: relative.into() }, instance_root_id: 2, source_entity_id: 2,
        overridden_fields: keys.into_iter().collect(),
    });
    current_encodings(run, "edge", &source, current_queries)?;
    malformed(run, &encode_scene_bin(&source).map_err(message)?)?;
    legacy(run)
}

fn current_queries(run: &mut Replay<'_>, phase: &str) -> Result {
    let owner = run.entity(1)?;
    let sample = run.sample(phase, 0, &[ray(Vec2::new(-0.5, 1.), Vec2::NEG_Y, 2.)], &[], &[])?;
    hit(&sample, 0, owner, 1., Vec2::new(-0.5, 0.), Vec2::Y)
}

fn current_encodings(run: &mut Replay<'_>, label: &str, source: &SceneAsset, queries: fn(&mut Replay<'_>, &str) -> Result) -> Result {
    let ron = run.root.join("assets").join(format!("{label}-saved.mscene.ron"));
    let bin = run.root.join("assets").join(format!("{label}-saved.mscene.bin"));
    let expected = fields(source);
    save_scene_ron(&ron, source).map_err(message)?;
    save_scene_bin(&bin, source).map_err(message)?;
    let bytes = fs::read(&bin).map_err(message)?;
    ensure(bytes.starts_with(SCENE_BIN_MAGIC), || format!("{label}: invalid new BIN magic {:?}", bytes.get(..8)))?;
    for (encoding, path, read) in [("ron", ron, load_scene_ron as fn(&Path) -> std::result::Result<SceneAsset, _>), ("bin", bin, load_scene_bin)] {
        let decoded = fields(&read(&path).map_err(message)?);
        run.load(&path)?;
        queries(run, &format!("{label}-{encoding}-reopened"))?;
        let captured = capture_scene_document(run.world(), &source.name);
        let actual = fields(&captured);
        let resaved = run.root.join("assets").join(format!("{label}-resaved.mscene.{encoding}"));
        if encoding == "ron" { save_scene_ron(&resaved, &captured).map_err(message)?; }
        else { save_scene_bin(&resaved, &captured).map_err(message)?; }
        let restored = fields(&read(&resaved).map_err(message)?);
        run.steps.push(json!({"label":label,"encoding":encoding,"magic":String::from_utf8_lossy(SCENE_BIN_MAGIC),"fixed_step":0,"expected":expected,
            "decoded":decoded,"loaded":actual,"resaved":restored,"path":path,"resaved_path":resaved}));
        ensure(expected == decoded && authored_fields_match(&expected, &actual) && authored_fields_match(&expected, &restored),
            || format!("{label} {encoding}: Scene or Prefab collider fields changed on re-save"))?;
    }
    Ok(())
}

fn authored_fields_match(expected: &BTreeMap<u64, (Collider2D, Option<SerializedPrefabLink>)>, actual: &BTreeMap<u64, (Collider2D, Option<SerializedPrefabLink>)>) -> bool {
    // Host reconciliation can fill the Prefab GUID for an established path.
    expected.len() == actual.len() && expected.iter().all(|(id, (collider, expected_link))| {
        actual.get(id).is_some_and(|(loaded, actual_link)| collider == loaded && match (expected_link, actual_link) {
            (None, None) => true,
            (Some(expected), Some(actual)) => expected.source.path == actual.source.path
                && expected.source.guid.is_none_or(|guid| actual.source.guid == Some(guid))
                && expected.instance_root_id == actual.instance_root_id && expected.source_entity_id == actual.source_entity_id
                && expected.overridden_fields == actual.overridden_fields,
            _ => false,
        })
    })
}

fn legacy(run: &mut Replay<'_>) -> Result {
    let old_ron = run.root.join("assets/ec08-legacy.mscene.ron");
    let old_bin = run.root.join("assets/ec08-legacy.mscene.bin");
    for (extension, copy) in [("ron", &old_ron), ("bin", &old_bin)] {
        let original = run.fixtures.join(format!("edge-collider-ec08-v61.mscene.{extension}"));
        run.inputs.insert(original.clone(), hash(&original)?);
        fs::copy(&original, copy).map_err(message)?;
    }
    let bytes = fs::read(&old_bin).map_err(message)?;
    ensure(bytes.starts_with(OLD_MAGIC), || "legacy input is not the frozen MSCENE61 archive".into())?;
    let source = load_scene_ron(&old_ron).map_err(message)?;
    let expected = fields(&source);
    let decoded = fields(&load_scene_bin(&old_bin).map_err(message)?);
    ensure(expected == decoded, || "legacy RON and BIN disagree on collider or Prefab fields".into())?;
    for (x, shape) in [
        (0., ColliderShape2D::Cuboid { half_extents: [0.5; 2] }), (4., ColliderShape2D::Ball { radius: 0.5 }),
        (8., ColliderShape2D::CapsuleX { half_height: 0.5, radius: 0.5 }), (12., ColliderShape2D::CapsuleY { half_height: 0.5, radius: 0.5 }),
        (16., ColliderShape2D::Polygon { vertices: vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]] }),
    ] {
        ensure(source.entities.iter().any(|row| close(row.translation[0], x) && row.collider_2d.as_ref().is_some_and(|c| c.shape == shape)),
            || format!("legacy RON fixture has no {shape:?} at x={x}"))?;
    }
    for (label, path) in [("legacy-ron", old_ron), ("legacy-bin", old_bin)] {
        run.load(&path)?;
        legacy_queries(run, label)?;
        let captured = capture_scene_document(run.world(), &source.name);
        ensure(authored_fields_match(&expected, &fields(&captured)), || format!("{label}: old collider fields changed on load"))?;
        current_encodings(run, label, &captured, legacy_queries)?;
    }
    Ok(())
}

fn malformed(run: &mut Replay<'_>, archive: &[u8]) -> Result {
    for (label, bytes) in [("unknown", b"MSCENE99".as_slice()), ("truncated", &archive[..archive.len().min(16)])] {
        let malformed = run.root.join("assets").join(format!("ec08-{label}.mscene.bin"));
        fs::write(&malformed, bytes).map_err(message)?;
        let actual = load_scene_bin(&malformed);
        run.steps.push(json!({"label":label,"fixed_step":0,"error":actual.as_ref().err().map(message),"path":malformed}));
        ensure(matches!(actual, Err(crate::format::SceneFormatError::Binary(_))), || format!("{label} scene archive should fail with binary decode error"))?;
    }
    Ok(())
}

fn legacy_queries(run: &mut Replay<'_>, phase: &str) -> Result {
    let [xs, tois] = [[0., 4., 8., 12., 16.], [2.5, 2.5, 2.5, 2., 2.5]];
    let rays = xs.map(|x| ray(Vec2::new(x, 3.), Vec2::NEG_Y, 4.));
    let sample = run.sample(phase, 0, &rays, &[], &[])?;
    for (index, (x, toi)) in xs.into_iter().zip(tois).enumerate() {
        let hits = &sample.rays[index];
        ensure(matches!(hits.as_slice(), [hit] if close(hit.toi, toi) && hit.point.distance(Vec2::new(x, 3. - toi)) <= EPS && hit.normal.distance(Vec2::Y) <= EPS),
            || format!("{phase}: unexpected old-shape ray x={x}, TOI={toi}, actual {hits:?}"))?;
    }
    Ok(())
}

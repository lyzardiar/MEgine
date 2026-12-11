use super::*;
use crate::{PrefabAsset, PrefabSourceRef, SceneAsset, SerializedPrefabLink, capture_scene_document, format::{SCENE_BIN_MAGIC, encode_scene_bin},
    load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron};
use me_physics::ColliderShape2D;

const OLD_MAGIC: &[u8; 8] = b"MSCENE61";

fn fields(scene: &SceneAsset) -> BTreeMap<u64, (Collider2D, Option<SerializedPrefabLink>)> {
    scene.entities.iter().filter_map(|row| Some((row.stable_id, (row.collider_2d.clone()?, row.prefab_link.clone())))).collect()
}

fn author_points_match_truth(shape: &ColliderShape2D, truth: &[[f32; 2]]) -> bool {
    let ColliderShape2D::Edge { vertices } = shape else { return false };
    vertices.len() == truth.len() && vertices.iter().zip(truth).all(|(&[x, y], &[tx, ty])| close(x, tx) && close(y, ty))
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
        ensure(author_points_match_truth(&authored_shape, &edited),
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
    let keys = ["shape", "offset", "friction", "restitution", "density", "is_sensor", "collision_mask"].map(|key| format!("collider_2d.{key}"));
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
    for (name, copy) in [("legacy61.mscene.ron", &old_ron), ("legacy61.mscene.bin", &old_bin)] {
        let original = run.fixtures.join(name);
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

#[cfg(test)]
mod tests {
    use super::*;

    const TRUTH: [[f32; 2]; 3] = [[-1., 0.], [2., 0.], [4., 0.]];
    const SAVED: [[f32; 2]; 3] = [[-1., 3.5762787e-7], [2., 0.], [4., 0.]];

    #[test]
    fn ec08_author_points_use_ordered_coordinate_tolerance() {
        let matches = |vertices: &[[f32; 2]]| author_points_match_truth(&ColliderShape2D::Edge { vertices: vertices.to_vec() }, &TRUTH);
        assert!(matches(&SAVED));
        assert!(matches(&[[-1., EPS], TRUTH[1], TRUTH[2]]));
        for outside in [EPS * 2., -EPS * 2., f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(!matches(&[[-1., outside], TRUTH[1], TRUTH[2]]));
        }
        assert!(!matches(&[[TRUTH[0][0] + EPS * 2., 0.], TRUTH[1], TRUTH[2]]));
        assert!(!matches(&[TRUTH[2], TRUTH[1], TRUTH[0]]));
        assert!(!matches(&SAVED[..2]));
        assert!(!author_points_match_truth(&ColliderShape2D::Polygon { vertices: TRUTH.to_vec() }, &TRUTH));
    }

    #[test]
    fn ec08_replay_reaches_archive_migration_and_rejection() {
        struct SceneHost(App);
        impl Host for SceneHost {
            fn load(&mut self, root: &Path, scene: &Path) -> Result {
                let mut document = if scene.extension().is_some_and(|extension| extension == "bin") {
                    load_scene_bin(scene)
                } else { load_scene_ron(scene) }.map_err(message)?;
                let mut registry = crate::PrefabSourceRegistry::scan(root).map_err(message)?;
                let report = crate::prefab_diff::reconcile_scene_prefabs(&mut document, &mut registry).map_err(message)?;
                if document.name == "ec08-edge" && document.entities.iter().any(|row| row.prefab_link.is_some()) {
                    assert_eq!(report.resolved_instances, 1, "current Prefab source must resolve");
                }
                self.0.world.insert_resource(registry);
                crate::format::try_restore_scene_snapshot(&mut self.0.world, &document).map_err(message)?;
                Ok(())
            }

            fn app(&mut self) -> &mut App { &mut self.0 }
        }

        let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/edge-collider-2d")
            .join(format!("archive-test-{}", std::process::id()));
        fs::create_dir_all(&output).unwrap();
        let authored = output.join("author.mscene.ron");
        let row = at(1, ZERO, &edge(&SAVED, ""));
        fs::write(&authored, format!("(schema_version:{},name:\"EC-08 author\",entities:[{row}])", crate::format::SCENE_SCHEMA_VERSION)).unwrap();
        let mut host = SceneHost(App::new());
        host.0.add_plugin(me_app::CorePlugin).add_plugin(me_physics::PhysicsPlugin);
        run_with_inputs(&mut host, "scene-test", &output, Some("EC-08"), None, Some(&authored)).unwrap();
    }
}

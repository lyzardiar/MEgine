use super::*;
use me_physics::SceneLayer;

const A: u64 = 9_007_199_254_740_993;
const B: u64 = 9_007_199_254_740_995;
const C: u64 = 9_007_199_254_741_001;

fn hit(other: &str, ids: [u64; 2], point: [f32; 2], normal: [i32; 2], separation: f32, slots: [Value; 2]) -> Value {
    json!([other, ids[0].to_string(), ids[1].to_string(), point, normal, separation, slots[0], slots[1]])
}

fn circle(other: &str, ids: [u64; 2], x: f32, nx: i32, separation: f32) -> Value {
    hit(other, ids, [x,0.0], [nx,0], separation, [json!("single"), json!("single")])
}

fn both(b: &str, bid: u64, x: f32, distance: f32) -> Value {
    json!([["A", [circle(b, [A,bid], x, 1, distance)]], [b, [circle("A", [bid,A], x, -1, distance)]]])
}

fn none(b: &str) -> Value { json!([["A", []], [b, []]]) }

impl<Step: FnMut(&mut App, bool)> Replay<'_, Step> {
    pub(super) fn contacts(&mut self) {
        for (group, run) in [("CT2-01", Self::contact_circles as fn(&mut Self) -> Result), ("CT2-02", Self::contact_boxes),
            ("CT2-03/08", Self::contact_chunks), ("CT2-04", Self::contact_filters), ("CT2-05", Self::contact_trigger),
            ("CT2-06/09", Self::contact_exit), ("CT2-07", Self::contact_liveness), ("CT2-10", Self::contact_pair)] {
            let result = run(self);
            self.record_failure(group, result);
        }
    }

    fn contact_actor(&mut self, name: &str, id: u64, xy: [f32; 2], shape: ColliderShape2D, order: u32, layer: u8) -> Entity {
        let actor = self.actor(name, id, xy, Some(shape));
        self.world().entity_mut(actor).insert((HierarchyOrder(order), SceneLayer(layer)));
        actor
    }

    fn freeze(&mut self, a: Entity) {
        self.world().entity_mut(a).insert(dynamic());
        self.sync();
        let mut physics = self.world().resource_mut::<PhysicsWorld2D>();
        physics.set_body_frozen(a, true);
        physics.set_step_event_capture(true);
    }

    fn pair(&mut self, x: f32) -> (Entity, Entity) {
        self.reset();
        let a = self.contact_actor("A", A, [0.0;2], BALL, 0, 0);
        let b = self.contact_actor("B", B, [x,0.0], BALL, 2, 31);
        self.freeze(a);
        (a, b)
    }

    fn contact_circles(&mut self) -> Result {
        for (label, origin, expected) in [
            ("penetration", 1.75, both("B", B, 0.875, -0.25)),
            ("tangent", 2.0, both("B", B, 1.0, 0.0)),
            ("gap", 2.0 + 1.0/8192.0, none("B")),
        ] {
            self.pair(origin);
            self.tick(true, &[])?;
            self.query("CT2-01", label, "ct", expected)?;
        }
        Ok(())
    }

    fn contact_boxes(&mut self) -> Result {
        for reversed in [false, true] {
            self.reset();
            let specs = [("A", A, [0.0,0.875], [1.0,0.5], 0), ("B", B, [0.0,-0.25], [2.0,0.75], 1)];
            let mut a = None;
            for (name, id, xy, half_extents, order) in if reversed { [specs[1], specs[0]] } else { specs } {
                let e = self.contact_actor(name, id, xy, ColliderShape2D::Cuboid {half_extents}, order, 0);
                if name == "A" { a = Some(e); }
            }
            self.freeze(a.unwrap());
            self.tick(true, &[])?;
            let hits = |other, ids, ny| [-1.0,1.0].map(|x| hit(other, ids, [x,0.4375], [0,ny], -0.125, [json!("single"),json!("single")]));
            self.query("CT2-02", if reversed {"reversed"} else {"direct"}, "ct", json!([["A", hits("B", [A,B], -1)], ["B", hits("A", [B,A], 1)]]))?;
        }
        Ok(())
    }

    fn contact_chunks(&mut self) -> Result {
        self.reset();
        let a = self.contact_actor("A", A, [0.0,0.875], ColliderShape2D::Cuboid { half_extents: [3.0,0.5] }, 0, 0);
        let t = self.actor("T", B, [0.0;2], None);
        self.world().entity_mut(t).insert((HierarchyOrder(1), TilemapCollider2D::default(), ComputedTileColliderChunks2D {
            chunks: [([-1,0], chunk(1.5,-0.25,[0.5,0.75],1)), ([0,0], chunk(-1.5,-0.25,[0.5,0.75],1))].into(),
        }));
        self.freeze(a);
        for (key, min, max) in [([-1,0], 1.0, 2.0), ([0,0], -2.0, -1.0)] {
            let expected = [Vec2::new(min,-1.0), Vec2::new(max,0.5)];
            if self.physics().probe_chunk_bounds(t, key) != Some(expected) { return Err(format!("wrong collider bounds for slot {key:?}")); }
        }
        let strip = |xs: [f32;2], key: [i32;2]| xs.map(|x| hit("T", [A,B], [x,0.4375], [0,-1], -0.125, [json!("single"),json!(key)]));
        let left = strip([1.0,2.0], [-1,0]);
        let right = strip([-2.0,-1.0], [0,0]);
        let all = [left, right.clone()].concat();
        let back = [-2.0,-1.0].map(|x| hit("A", [B,A], [x,0.4375], [0,1], -0.125, [json!([0,0]), json!("single")]));
        self.tick(true, &[])?;
        self.query("CT2-03", "ordered", "ct", json!([["A", all], ["T", back, {"selfSlot": {"kind":"chunk","x":0,"y":0}}],
            ["T", [], {"selfSlot": {"kind":"chunk","x":2,"y":0}}]]))?;
        self.rows.last_mut().unwrap()["chunk_bounds"] = json!([
            {"slot":[-1,0], "min":[1,-1], "max":[2,0.5]}, {"slot":[0,0], "min":[-2,-1], "max":[-1,0.5]}
        ]);
        self.world().get_mut::<ComputedTileColliderChunks2D>(t).unwrap().chunks.remove(&[-1,0]);
        self.sync();
        self.query("CT2-08", "removed-f1", "ct", json!([["A", right]]))?;
        self.tick(true, &[])?;
        self.query("CT2-08", "retained-f2", "ct", json!([["A", right]]))?;
        self.world().get_mut::<ComputedTileColliderChunks2D>(t).unwrap().chunks.insert([-1,0], chunk(1.5,-0.25,[0.5,0.75],2));
        self.sync();
        self.query("CT2-08", "rebuilt-before-step", "ct", json!([["A", right]]))?;
        self.tick(true, &[])?;
        self.query("CT2-08", "restored-f3", "ct", json!([["A", all]]))
    }

    fn contact_filters(&mut self) -> Result {
        let (_, b) = self.pair(1.75);
        self.world().entity_mut(b).insert(SceneLayer(2));
        self.contact_actor("C", C, [-1.75,0.0], BALL, 1, 31);
        self.sync();
        self.tick(true, &[])?;
        let left = circle("C", [A,C], -0.875, -1, -0.25);
        let right = circle("B", [A,B], 0.875, 1, -0.25);
        let back = circle("A", [C,A], -0.875, 1, -0.25);
        self.query("CT2-04", "layer-order-and-intersection", "ct", json!([
            ["A", [left,right]], ["A", [left], {"layerMask":2147483648u32}], ["A", [right], {"layerMask":4}],
            ["A", [left,right], {"layerMask":2147483652u32}], ["A", [], {"layerMask":0}], ["A", [], {"layerMask":2147483648u32,"otherEntity":"B"}],
            ["C", [back], {"layerMask":1}], ["C", [], {"layerMask":2147483648u32}]
        ]))?;
        self.world().get_mut::<Collider2D>(b).unwrap().collision_mask &= !1;
        self.tick(true, &[])?;
        self.query("CT2-04", "simulation-filter", "ct", json!([["A", [left], {"layerMask":u32::MAX}]]))
    }

    fn contact_trigger(&mut self) -> Result {
        let (a, b) = self.pair(1.75);
        self.world().get_mut::<Collider2D>(b).unwrap().is_sensor = true;
        self.sync();
        self.tick(true, &[])?;
        self.events(a, b, [1,0], true)?;
        self.query("CT2-05", "trigger-f1", "ct", none("B"))?;
        self.rows.last_mut().unwrap()["trigger_enter"] = json!(1);
        self.world().get_mut::<Collider2D>(b).unwrap().is_sensor = false;
        self.tick(true, &[])?;
        self.query("CT2-05", "solid-f2", "ct", both("B", B, 0.875, -0.25))?;
        self.world().get_mut::<Collider2D>(b).unwrap().is_sensor = true;
        self.sync();
        self.query("CT2-05", "reclassified-zero", "ct", none("B"))?;
        self.world().get_mut::<Collider2D>(b).unwrap().is_sensor = false;
        self.sync();
        self.query("CT2-05", "solid-again-zero", "ct", none("B"))?;
        self.world().get_mut::<Collider2D>(b).unwrap().is_sensor = true;
        self.tick(true, &[])?;
        let [enter, exit] = self.take_events(a, b, true);
        if enter == 0 { return Err("CT2-05 expected a trigger overlap after reclassification".into()); }
        self.query("CT2-05", "trigger-f3", "ct", none("B"))?;
        let row = self.rows.last_mut().unwrap();
        row["trigger_enter"] = json!(enter);
        row["trigger_exit"] = json!(exit);
        Ok(())
    }

    fn contact_exit(&mut self) -> Result {
        let (a, b) = self.pair(1.75);
        self.query("CT2-06", "f0", "ct", none("B"))?;
        let fixed = |sample, checks| json!({"id":"CT2-09","sample":sample,"kind":"ct","hook":"fixed","checks":checks});
        self.set_text(&fixed("pre-f1", none("B")).to_string());
        self.tick(true, &[("CT2-09","pre-f1",0,"onFixedUpdate")])?;
        self.set_text("");
        self.query("CT2-06", "f1", "ct", both("B", B, 0.875, -0.25))?;
        self.command(json!({"remember": ["B"]}))?;
        self.command(json!({"retain": ["A","B"]}))?;
        self.contract("CT2-09", "A")?;
        self.query("CT2-09", "valid-after-invalid", "ct", both("B", B, 0.875, -0.25))?;
        self.pose(a, [5.0,0.0])?;
        for label in ["zero-1","zero-2"] {
            self.tick(false, &[])?;
            self.query("CT2-06", label, "ct", both("B", B, 0.875, -0.25))?;
        }
        self.events(a, b, [1,0], false)?;
        self.set_text(&json!({"before": fixed("pre-f2", both("B",B,0.875,-0.25)), "after": fixed("post-f2", none("B"))}).to_string());
        self.tick(true, &[("CT2-09","pre-f2",1,"onFixedUpdate"), ("CT2-09","post-f2",2,"onUpdate")])?;
        self.set_text("");
        self.query("CT2-06", "f2", "ct", none("B"))?;
        self.rows.last_mut().unwrap()["collision_exit"] = json!(self.events(a,b,[0,1],false)?[1]);
        self.world().resource_mut::<me_physics::PhysicsEvents2D>().clear();
        self.query("CT2-06", "f2-events-drained", "ct", none("B"))?;
        self.dispatch(json!({"saved":["A","B"]}))?;
        self.drain(&[("CT2-06","saved-f1",2,"onCanvasClick")])?;
        self.command(json!({"forget":["B"]}))
    }

    fn contact_liveness(&mut self) -> Result {
        let (_, b) = self.pair(1.75);
        self.tick(true, &[])?;
        self.command(json!({"remember": ["B"]}))?;
        let next = self.world().despawn_no_free(b).ok_or("cannot retire circle")?;
        if next.index() != b.index() || next == b { return Err("CT2-07 no index reuse".into()); }
        self.query("CT2-07", "destroyed-before-sync", "ct", none("B"))?;
        self.world().spawn_at(next, (SceneName("B2".into()), SceneRecordId(C), HierarchyOrder(2), SceneLayer(31),
            LocalTransform::from_translation(Vec3::new(1.75,0.0,0.0)), collider(BALL))).map_err(|e| format!("{e:?}"))?;
        self.spawned.push(next);
        self.sync();
        self.query("CT2-07", "replacement-zero", "ct", none("B2"))?;
        self.tick(true, &[])?;
        self.query("CT2-07", "replacement-f2", "ct", both("B2", C, 0.875, -0.25))?;
        self.query("CT2-07", "retired-filter", "ct", json!([["A", [], {"otherEntity":"B"}], ["B",[]]]))?;
        self.query("CT2-09", "retired-generation", "ct", json!([["B",[]]]))?;
        reset_physics_2d(self.world(), SETTINGS);
        self.query("CT2-07", "reset-f0", "ct", none("B2"))?;
        self.command(json!({"forget":["B"]}))
    }

    fn contact_pair(&mut self) -> Result {
        let (a, b) = self.pair(1.75);
        let geometry = |world: &World| [a,b].map(|e| (
            *world.get::<LocalTransform>(e).unwrap(), world.get::<Collider2D>(e).unwrap().clone(), world.get::<SceneLayer>(e).unwrap().0));
        let initial = geometry(self.world());
        for (sample, fixed, touching, events) in [
            ("f1", true, true, [1,0]), ("ignore-zero", false, true, [0,0]), ("f2", true, false, [0,1]),
            ("restore-zero", false, false, [0,0]), ("f3", true, true, [1,0]),
        ] {
            self.tick(fixed, &[])?;
            let mut checks = if touching { both("B", B, 0.875, -0.25) } else { none("B") };
            checks[0].as_array_mut().unwrap().push(json!({"layerMask":2147483648u32}));
            checks[1].as_array_mut().unwrap().push(json!({"layerMask":1}));
            self.query("CT2-10", sample, "ct", checks)?;
            let [enter,exit] = self.events(a,b,events,false)?;
            if geometry(self.world()) != initial { return Err(format!("CT2-10 {sample} changed geometry or layer")); }
            let row = self.rows.last_mut().unwrap();
            row["collision_enter"] = json!(enter);
            row["collision_exit"] = json!(exit);
            row["geometry_and_layer_unchanged"] = json!(true);
            if sample == "f1" || sample == "f2" {
                self.command(json!({"pair":["A","B"],"restore":sample == "f2"}))?;
            }
        }
        Ok(())
    }
}

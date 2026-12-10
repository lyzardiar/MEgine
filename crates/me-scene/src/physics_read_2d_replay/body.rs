use super::*;
use crate::SceneScriptHost;
use me_app::{PhysicsFixedUpdate, Stage};
use me_ecs::{ParentEntity, SceneActive, bevy_ecs::schedule::IntoScheduleConfigs};
use me_physics::{BodyKind, BodyMassProperties2D, PhysicsEvents2D, TriggerEvent2D};
use me_script::{ScriptFixedUpdate, ScriptHostAdapter};

const TURN: f32 = std::f32::consts::FRAC_PI_2;
const CENTERED: [f64; 6] = [8.0, 0.0, 0.0, 2.0, -3.0, 16.0 / 3.0];
const RADIUS: ColliderShape2D = ColliderShape2D::Ball { radius: 1.0 / 32.0 };

impl<Step: FnMut(&mut App, bool)> Replay<'_, Step> {
    pub(super) fn mass(&mut self) -> Result {
        self.reset();
        let centered = self.actor("mass-centered", 101, [2.0, -3.0], Some(BOX));
        self.world().entity_mut(centered).insert((dynamic(), Collider2D { density: 2.0, ..collider(BOX) }));
        let unrotated = self.actor("mass-unrotated", 102, [10.0, 20.0], Some(BOX));
        self.world().entity_mut(unrotated).insert(dynamic());
        compound(self.world(), unrotated);
        let probe = self.probe;
        self.world().get_mut::<Collider2D>(probe).unwrap().density = 1.0;
        self.query("MP2-05", "unpublished", "mp", json!([["mass-centered", null]]))?;
        self.sync();
        self.query("MP2-01", "initial", "mp", json!([["mass-centered", CENTERED]]))?;
        self.query("MP2-02", "initial", "mp", json!([["mass-unrotated", [8.0, 1.5, 0.0, 11.5, 20.0, 70.0/3.0]]]))?;
        self.query("MP2-03", "initial", "mp", json!([["Probe", INITIAL_MASS]]))?;
        self.display_isolation("MP2-07", probe, "mp", json!([["Probe", INITIAL_MASS]]))?;
        self.contract("MP2-07", "Probe")?;
        self.mass_types(centered)?;
        self.binding_liveness("MP2-05", centered, "mass-centered", true)?;
        self.reset();
        self.sync();
        self.world().get_mut::<Collider2D>(probe).unwrap().density = 3.0;
        self.query("MP2-04", "staged-zero", "mp", json!([["Probe", INITIAL_MASS]]))?;
        self.sync();
        self.query("MP2-04", "published-zero", "mp", json!([["Probe", UPDATED_MASS]]))?;

        self.world().get_mut::<Collider2D>(probe).unwrap().density = 1.0;
        let sensor = self.actor("mass-sensor", 110, [10.0, 20.0], Some(ColliderShape2D::Ball { radius: 0.25 }));
        self.world().get_mut::<Collider2D>(sensor).unwrap().is_sensor = true;
        self.sync();
        self.query("MP2-05", "collider-only-and-null", "mp", json!([["mass-sensor", null], [null, null]]))?;
        let request = json!({"id": "MP2-04", "sample": "fixed-before", "kind": "mp", "hook": "fixed", "checks": [["Probe", INITIAL_MASS]]});
        self.set_text(&request.to_string());
        self.app.add_systems(Stage::FixedUpdate, (move |world: &mut World| {
            if !world.get::<UiText>(probe).is_some_and(|text| text.text.contains("fixed-before")) { return; }
            let before = SceneScriptHost.get_body_mass_properties_2d(world, probe);
            world.get_mut::<Collider2D>(probe).unwrap().density = 3.0;
            let after = SceneScriptHost.get_body_mass_properties_2d(world, probe);
            world.get_mut::<UiText>(probe).unwrap().text = if before == after && before.is_some() { "mp4-update" } else { "mp4-write-failed" }.into();
        }).after(ScriptFixedUpdate).before(PhysicsFixedUpdate));
        self.tick(true, &[("MP2-04", "fixed-before", 0, "onFixedUpdate"), ("MP2-04", "enter", 1, "onTriggerEnter2D"), ("MP2-04", "update", 1, "onUpdate")])?;
        self.tick(false, &[("MP2-04", "update", 1, "onUpdate")])?;
        self.reset();
        Ok(())
    }

    fn mass_types(&mut self, actor: Entity) -> Result {
        for (label, kind, lock) in [("fixed", BodyKind::Fixed, false), ("kinematic", BodyKind::KinematicPosition, false),
            ("sleeping", BodyKind::Dynamic, false), ("frozen", BodyKind::Dynamic, false), ("lock-rotation", BodyKind::Dynamic, true)] {
            self.world().entity_mut(actor).insert(RigidBody2D { kind, lock_rotation: lock, ..dynamic() });
            self.sync();
            let mut physics = self.world().resource_mut::<PhysicsWorld2D>();
            if label == "sleeping" && !physics.set_probe_body_motion(actor, Vec2::ZERO, 0.0, true) { return Err("MP2-06 sleep rejected".into()); }
            if label == "frozen" { physics.set_body_frozen(actor, true); }
            self.sync();
            self.query("MP2-06", label, "mp", json!([["mass-centered", CENTERED]]))?;
            self.world().resource_mut::<PhysicsWorld2D>().set_body_frozen(actor, false);
        }
        self.world().entity_mut(actor).remove::<Collider2D>();
        self.sync();
        self.query("MP2-06", "no-collider", "mp", json!([["mass-centered", [0, 0, 0, 2, -3, 0]]]))?;
        let valid = BodyMassProperties2D { mass: 1.0, local_center_of_mass: Vec2::ZERO, world_center_of_mass: Vec2::new(2.0, -3.0), inertia: 1.0 };
        for (label, sample) in [
            ("invalid-mass", BodyMassProperties2D { mass: -1.0, ..valid }),
            ("invalid-inertia", BodyMassProperties2D { inertia: -1.0, ..valid }),
            ("nonfinite-mass", BodyMassProperties2D { mass: f32::NAN, ..valid }),
            ("nonfinite-local-center", BodyMassProperties2D { local_center_of_mass: Vec2::splat(f32::INFINITY), ..valid }),
            ("nonfinite-world-center", BodyMassProperties2D { world_center_of_mass: Vec2::splat(f32::NAN), ..valid }),
            ("nonfinite-inertia", BodyMassProperties2D { inertia: f32::INFINITY, ..valid }),
        ] {
            self.world().resource_mut::<PhysicsWorld2D>().set_probe_mass_sample(actor, sample);
            self.query("MP2-06", label, "mp", json!([["mass-centered", null]]))?;
        }
        self.world().entity_mut(actor).insert((dynamic(), Collider2D { density: 2.0, ..collider(BOX) }));
        self.sync();
        Ok(())
    }

    fn display_isolation(&mut self, id: &str, entity: Entity, kind: &str, checks: Value) -> Result {
        let other = BodyDisplayPose2D { position: Vec2::new(-8.0, 9.0), angle: 0.0 };
        if !self.world().resource_mut::<PhysicsWorld2D>().set_probe_previous_display_pose(entity, other) { return Err(format!("{id}: missing display history")); }
        let display = self.physics().display_sample(entity).ok_or("missing display sample")?;
        for alpha in [0.25, 0.75] {
            let shown = display.previous.interpolate(display.current, alpha);
            if shown == display.current { return Err(format!("{id}: equivalent display and physics pose")); }
            self.query(id, &format!("interpolation-{alpha}"), kind, checks.clone())?;
            self.rows.last_mut().unwrap()["display_pose"] = json!({"alpha": alpha, "position": shown.position.to_array(), "angle": shown.angle,
                "committed_position": display.current.position.to_array(), "committed_angle": display.current.angle});
        }
        Ok(())
    }

    fn binding_liveness(&mut self, id: &str, actor: Entity, name: &str, mass: bool) -> Result {
        let kind = if mass { "mp" } else { "pv" };
        let query = |name, expected| if mass { json!([[name, expected]]) } else { json!([[name, expected, [[12,2],[2,5]]]]) };
        let expected = if mass { json!(CENTERED) } else { json!([3,-4]) };
        let parent = self.actor("binding-parent", 190, [0.0; 2], None);
        self.world().entity_mut(parent).insert(SceneActive(true));
        self.world().entity_mut(actor).insert(ParentEntity(parent));
        self.sync();
        let body = *self.world().get::<RigidBody2D>(actor).unwrap();
        for change in ["disable", "remove", "parent-inactive"] {
            match change {
                "disable" => self.world().get_mut::<RigidBody2D>(actor).unwrap().enabled = false,
                "remove" => { self.world().entity_mut(actor).remove::<RigidBody2D>(); }
                _ => self.world().get_mut::<SceneActive>(parent).unwrap().0 = false,
            }
            if mass { self.query(id, &format!("{change}-unpublished"), kind, query(name, expected.clone()))?; }
            self.sync();
            self.query(id, change, kind, query(name, Value::Null))?;
            self.world().get_mut::<SceneActive>(parent).unwrap().0 = true;
            self.world().entity_mut(actor).insert(body);
            self.sync();
            self.query(id, &format!("{change}-restored"), kind, query(name, expected.clone()))?;
        }
        self.command(json!({"remember": [name]}))?;
        let next = self.world().despawn_no_free(actor).ok_or("cannot retire fixture actor")?;
        self.query(id, "destroyed-before-sync", kind, query(name, Value::Null))?;
        let (xy, expected, shape, body) = if mass { ([-4.0, 5.0], json!([4.0,0.0,0.0,-4.0,5.0,8.0/3.0]), BOX, dynamic()) }
            else { ([10.0, -3.0], json!([9,1]), RADIUS, RigidBody2D {linear_velocity: [9.0,1.0], ..dynamic()}) };
        if next.index() != actor.index() || next == actor { return Err("no index reuse with a fresh generation".into()); }
        self.world().spawn_at(next, (SceneName("replacement".into()), SceneRecordId(191),
            LocalTransform::from_translation(Vec3::new(xy[0], xy[1], 0.0)), collider(shape), body)).map_err(|e| format!("{e:?}"))?;
        self.spawned.push(next);
        self.query(id, "replacement-unpublished", kind, query("replacement", Value::Null))?;
        self.sync();
        self.query(id, "old-generation", kind, query(name, Value::Null))?;
        self.query(id, "new-generation", kind, query("replacement", expected))?;
        reset_physics_2d(self.world(), SETTINGS);
        self.query(id, "reset", kind, query("replacement", Value::Null))?;
        Ok(())
    }

    pub(super) fn velocity(&mut self) -> Result {
        for (name, origin, angle, offset, linear, omega, scale) in [
            ("PV2-01", [10.0,-3.0], 0.0, [0.0;2], [3.0,-4.0], 0.0, Vec3::ONE),
            ("PV2-02", [1.0,2.0], 0.0, [0.0;2], [0.0;2], 2.0, Vec3::ONE),
            ("PV2-03", [1.0,2.0], 0.0, [0.0;2], [-1.0,4.0], -3.0, Vec3::ONE),
            ("PV2-04", [10.0,20.0], 0.0, [2.0,-1.0], [1.0,-3.0], 2.0, Vec3::ONE),
            ("PV2-05", [4.0,-2.0], TURN, [1.0,0.0], [2.0,5.0], -2.0, Vec3::ONE),
            ("PV2-08", [4.0,-2.0], TURN, [0.0;2], [0.0;2], 1.0, Vec3::new(2.0,3.0,1.0)),
        ] {
            self.reset();
            let entity = self.actor(name, 200, origin, Some(RADIUS));
            transform(self.world(), entity, origin, angle, scale);
            self.world().entity_mut(entity).insert((RigidBody2D { linear_velocity: linear, angular_velocity: omega, ..dynamic() }, Collider2D { offset, ..collider(RADIUS) }));
            self.sync();
            let checks = match name {
                "PV2-01" => json!([[name, [3,-4], [[12,2],[2,5]]]]),
                "PV2-02" => json!([[name, [2,6], [[4,1],[3,-1]]]]),
                "PV2-03" => json!([[name, [8,10], [[-1,5],[-2,3]]]]),
                "PV2-04" => json!([[name, [-1,-7], [[10,20],[0,0]]], [name, [1,-3], [[12,19],[2,-1]]], [name, [-7,3], [[15,23],[5,3]]]]),
                "PV2-05" => json!([[name, [4,11], [[1,0],[2,3]]]]),
                _ => json!([[name, [-2,-3], [[1,0],[2,3]]]]),
            };
            self.query(name, "initial", "pv", checks.clone())?;
            if name == "PV2-05" { self.display_isolation("PV2-08", entity, "pv", checks)?; }
        }
        self.reset();
        let a = self.actor("PV2-01", 200, [10.0,-3.0], Some(RADIUS));
        self.world().entity_mut(a).insert(RigidBody2D { linear_velocity: [3.0,-4.0], ..dynamic() });
        let only = self.actor("pv-collider", 210, [0.0;2], Some(BALL));
        self.query("PV2-06", "unpublished", "pv", json!([["PV2-01", null, [[12,2],[2,5]]]]))?;
        self.sync();
        self.query("PV2-06", "collider-only-and-null", "pv", json!([["pv-collider", null, [[0,0],[0,0]]], [null, null, [[0,0],[0,0]]]]))?;
        let probe = self.probe;
        if !self.world().resource_mut::<PhysicsWorld2D>().set_probe_body_motion(probe, Vec2::new(3.0, -4.0), 0.0, false) {
            return Err("PV2-10 self motion rejected".into());
        }
        self.sync();
        self.contract("PV2-10", "PV2-01")?;
        let sleep = self.actor("pv-sleep", 211, [30.0,0.0], Some(RADIUS));
        self.world().entity_mut(sleep).insert(dynamic());
        self.sync();
        if !self.world().resource_mut::<PhysicsWorld2D>().set_probe_body_motion(sleep, Vec2::ZERO, 0.0, true) { return Err("PV2-10 sleep rejected".into()); }
        self.sync();
        self.world().resource_mut::<PhysicsEvents2D>().triggers.push(TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor: only, other: sleep });
        self.pose(sleep, [31.0,0.0])?;
        for _ in 0..3 { self.query("PV2-10", "sleeping-repeat", "pv", json!([["pv-sleep", [0,0], [[0,0],[0,0]]]]))?; }
        self.binding_liveness("PV2-06", a, "PV2-01", false)?;
        self.velocity_types()?;
        self.velocity_callbacks()
    }

    fn velocity_types(&mut self) -> Result {
        self.reset();
        for (i, (name, kind, lock)) in [("fixed", BodyKind::Fixed, false), ("sleep", BodyKind::Dynamic, false),
            ("frozen", BodyKind::Dynamic, false), ("lock", BodyKind::Dynamic, true), ("kinematic", BodyKind::KinematicPosition, false)].into_iter().enumerate() {
            let entity = self.actor(name, 220 + i as u64, [40.0 + i as f32 * 10.0, 0.0], Some(RADIUS));
            self.world().entity_mut(entity).insert(RigidBody2D { kind, lock_rotation: lock, linear_velocity: [3.0,-4.0], angular_velocity: 2.0, ..dynamic() });
        }
        let sleep = lookup(self.world(), "sleep")?;
        let frozen = lookup(self.world(), "frozen")?;
        let kinematic = lookup(self.world(), "kinematic")?;
        self.sync();
        let mut physics = self.world().resource_mut::<PhysicsWorld2D>();
        if !physics.set_probe_body_motion(sleep, Vec2::ZERO, 0.0, true) { return Err("PV2-09 sleep rejected".into()); }
        physics.set_body_frozen(frozen, true);
        self.sync();
        for name in ["fixed", "sleep", "frozen", "lock", "kinematic"] {
            self.query("PV2-09", name, "pv", json!([[name, if name == "lock" {[3,-4]} else {[0,0]}, [[0,0],[0,0]]]]))?;
        }
        self.world().get_mut::<LocalTransform>(kinematic).unwrap().translation = [80.25, -0.125, 0.0];
        self.tick(true, &[])?;
        self.query("PV2-09", "kinematic-after-step", "pv", json!([["kinematic", [16,-8], [[0,0],[0,0]]]]))
    }

    fn velocity_callbacks(&mut self) -> Result {
        self.reset();
        let actor = lookup(self.world(), "PV-actor")?;
        let sensor = self.actor("pv-trigger", 230, [10.0 + 7.0/64.0, -3.0 + 2.0/64.0], Some(RADIUS));
        self.world().get_mut::<Collider2D>(sensor).unwrap().is_sensor = true;
        self.world().get_mut::<RigidBody2D>(actor).unwrap().enabled = true;
        self.world().get_mut::<UiText>(actor).unwrap().text = "pv-ready".into();
        self.sync();
        self.tick(true, &[("PV2-07", "pre-step", 0, "onFixedUpdate"), ("PV2-07", "staged", 0, "onFixedUpdate"),
            ("PV2-07", "later-fixed", 0, "onFixedUpdate"), ("PV2-07", "enter", 1, "onTriggerEnter2D"), ("PV2-07", "update", 1, "onUpdate")])?;
        for _ in 0..2 { self.tick(false, &[("PV2-07", "update", 1, "onUpdate")])?; }
        self.world().get_mut::<RigidBody2D>(actor).unwrap().enabled = false;
        self.world().get_mut::<UiText>(actor).unwrap().text.clear();
        self.reset();
        Ok(())
    }
}

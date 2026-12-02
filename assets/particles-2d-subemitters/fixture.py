"""Author the SE-01–06 inputs and materialize independent fixed-step expectations."""
import argparse
import hashlib
import json
from pathlib import Path
from uuid import NAMESPACE_URL, uuid5

ROOT = Path(__file__).resolve().parent
ARTIFACTS = ROOT.parents[1] / "tmp/docs-artifacts"
DT = 1 / 60
COLLISION = "Collision"
LIFETIME = "LifetimeEnd"
TARGET_SEED = 37


def vec(*values):
    return "(" + ", ".join(str(float(value)) for value in values) + ")"


def entity(id_, name, position, component, *, order=None, scale=(1, 1, 1)):
    return (
        f'        (stable_id: {id_}, name: "{name}", tag: "", active: true, layer: 0, parent_id: None, '
        f'sibling_index: {id_ if order is None else order},\n'
        f'            translation: {vec(*position)}, rotation: (0.0, 0.0, 0.0, 1.0), scale: {vec(*scale)},\n'
        f'            {component}),\n'
    )


def wall(id_, x, y, height=0.25):
    return entity(id_, f"Wall{id_}", (x, y, 0),
                  f"collider_2d: Some((shape: Cuboid(half_extents: {vec(0.125, height)}), is_sensor: false))")


def emitter(id_, name, y, *, z=0, life=2, speed=60, bursts=((0, 1),), loss=None,
            collision_slot=None, lifetime_slot=None, child=False, local=False, capacity=8, order=None):
    burst_text = ", ".join(f"(time_seconds: {tick * DT}, count: {count})" for tick, count in bursts)
    fields = [
        f"simulation_space: {'Local' if local else 'World'}, shape: Point, acceleration: (0.0, 0.0)",
        f"rate_per_second: 0.0, looping: false, duration: 1.0, bursts: [{burst_text}], max_particles: {capacity}",
        f"direction_degrees: (0.0, 0.0), start_speed: {vec(speed, speed)}, lifetime: {vec(life * DT, life * DT)}",
        f"start_size: (0.4, 0.4), start_color: {'(0.0, 1.0, 1.0, 1.0)' if child else '(1.0, 0.5, 0.0, 1.0)'}",
        f"seed: Fixed({TARGET_SEED if child else 11}), light_mode: Unlit, play_on_awake: true",
    ]
    if loss is not None:
        fields.append("collision: (enabled: true, collides_with: 1, radius_scale: 0.0, restitution: 1.0, "
                      f"dampen: 0.0, lifetime_loss: {loss}, max_bounces_per_step: 2, max_queries_per_step: 64)")
    if child:
        fields.append("trigger_only: true")
    slots = []
    for key, slot in (("on_collision", collision_slot), ("on_lifetime_end", lifetime_slot)):
        if slot is not None:
            target_id, count = slot
            slots.append(f"{key}: Some((target: Entity({target_id}), count: {count}))")
    if slots:
        fields.append("sub_emitters: (" + ", ".join(slots) + ")")
    component = "particle_system_2d: Some((\n                " + ",\n                ".join(fields) + ",\n            ))"
    position = (10, 10, 1 if local else 0) if child else (0, y, z)
    return entity(id_, name, position, component, order=order, scale=(-2, 0.5, 1) if local else (1, 1, 1))


def target(id_=42, **options):
    options = {"life": 1, "speed": 0, "bursts": ((0, 7),), **options}
    return emitter(id_, f"Target{id_}", 0, child=True, **options)


def scene(name, *entities, camera_y=0):
    camera = entity(1, "MainCamera", (0, camera_y, 10),
                    "camera: Some((projection: Orthographic, orthographic_size: 4.5, clear_flags: SolidColor, "
                    "fov_y_degrees: 60.0, near: 0.1, far: 100.0, clear_color: (0.0, 0.0, 0.0, 1.0), active: true))")
    return f'(\n    schema_version: 33, name: "{name}", entities: [\n' + camera + "".join(entities) + "    ],\n)\n"


A = emitter(20, "ParentA", 0, order=10, bursts=((0, 2),), loss=0.5, collision_slot=(42, 1))
B = emitter(10, "ParentB", 2, order=20, loss=0.5, collision_slot=(42, 1))
C = emitter(30, "ParentC", 4, life=3, lifetime_slot=(42, 1))
NORMAL = emitter(31, "OrdinaryF2", 5, life=1, bursts=((1, 2),), speed=0)
LETHAL = emitter(10, "Parent", 0, loss=0.5, collision_slot=(42, 2), lifetime_slot=(42, 1))
TARGET = target()
RECOVERY = emitter(10, "Parent", 0, bursts=((0, 1), (2, 1)), loss=0.5,
                   collision_slot=(42, 2), lifetime_slot=(50, 1))
SCENES = {
    "Lethal": scene("Lethal", LETHAL, wall(90, 0.625, 0), TARGET),
    "SameTick": scene("SameTick", B, A, wall(90, 0.625, 1, 1.5), TARGET, camera_y=1),
    "Capacity": scene("Capacity", B, A, C, NORMAL, wall(90, 0.625, 1, 1.5), TARGET, camera_y=2.5),
    "Recovery": scene("Recovery", RECOVERY, wall(90, 0.625, 0), TARGET, target(50)),
    "LocalPose": scene("LocalPose", emitter(10, "Parent", 0, z=3, loss=0.5, collision_slot=(42, 1)),
                       wall(90, 0.625, 0), target(local=True)),
    "Boundaries": scene(
        "Boundaries",
        emitter(10, "Natural", 0, lifetime_slot=(42, 1)),
        emitter(20, "TwoHits", 2, life=4, speed=120, loss=0.5, collision_slot=(42, 1)),
        emitter(30, "Overlap", 4, life=4, speed=120, loss=0.0, collision_slot=(42, 1)),
        emitter(40, "LethalOverlap", 6, life=4, speed=120, loss=1.0, collision_slot=(42, 1)),
        emitter(50, "ChildCollisionSource", 8, life=1, lifetime_slot=(43, 1)),
        wall(90, 0.625, 2), wall(91, -0.625, 2), wall(92, -0.0625, 4),
        wall(93, -0.0625, 6), wall(94, 0.625, 8), TARGET, target(43, life=2, speed=60, loss=0.5),
        camera_y=4,
    ),
}


def batch(parent, ordinal, trigger, target_id, first, count, *xyz, drop=None, reject=None):
    return (parent, ordinal, trigger, target_id, first, count, xyz, drop, reject)


def frame(step, batches=(), alive=0):
    requests, births, drops, rejections = [], [], {}, {}
    requested = 0
    for parent, ordinal, trigger, target_id, first, count, xyz, drop, reject in batches:
        assert sum((bool(xyz), bool(drop), bool(reject))) == 1
        born = count if xyz else 0
        request = dict(step=step, parent_id=parent, parent_ordinal=ordinal, trigger=trigger, target_id=target_id)
        requests.append(dict(request, count=count, first_target_ordinal=first, born=born, dropped=drop, rejected=reject))
        if reject:
            assert first is None
            rejections[reject] = rejections.get(reject, 0) + 1
        else:
            assert first is not None
            requested += count
        if drop:
            drops[drop] = drops.get(drop, 0) + count
        for offset in range(born):
            births.append(dict(request, target_ordinal=first + offset, actual_seed=TARGET_SEED, world_xyz=xyz, age_ticks=0))
    assert requested == len(births) + sum(drops.values())
    return dict(frame=step, subemitters=dict(requested=requested, born=len(births), dropped=sum(drops.values()),
                rejected=sum(rejections.values()), alive=alive, drops=drops, rejections=rejections, requests=requests, births=births))


def case(id_, source, end, events, *, flags=(), variant=None, checkpoints=()):
    return dict(id=id_, scene=source, scene_variant=variant, flags=list(flags), frames=[
        frame(step, *events[step]) if step in events else frame(step) for step in range(end + 1)
    ], checkpoints=list(checkpoints))


HIT = (0.5, 0, 0)
ORD_0 = batch(20, 0, COLLISION, 42, 0, 1, *HIT)
ORD_1 = batch(20, 1, COLLISION, 42, 1, 1, *HIT)
ORD_2 = batch(10, 0, COLLISION, 42, 2, 1, 0.5, 2, 0)
ORD_3 = batch(30, 0, LIFETIME, 42, 3, 1, 2, 4, 0)
LETHAL_EVENTS = {2: ([batch(10, 0, COLLISION, 42, 0, 2, *HIT)], 2)}

CASES = [
    case("SE-01", "Lethal", 3, LETHAL_EVENTS,
         checkpoints=[dict(frame=1, emitter=10, particles=[dict(ordinal=0, center=[0, 0, 0], age=0, life=2)]),
                      dict(frame=2, emitter=10, step_hits=1, step_killed=1, particles=[])]),
    case("SE-01-fallback", "Lethal", 3, {2: ([batch(10, 0, LIFETIME, 42, 0, 1, *HIT)], 1)}, variant="fallback"),
    case("SE-02", "SameTick", 3, {2: ([ORD_0, ORD_1, ORD_2], 3)},
         checkpoints=[dict(frame=1, emitter=20, born_ordinals=[0, 1], world_xyz=[0, 0, 0]),
                      dict(frame=1, emitter=10, born_ordinals=[0], world_xyz=[0, 2, 0])]),
    case("SE-02-reordered", "SameTick", 3, {2: ([
        batch(10, 0, COLLISION, 42, 0, 1, 0.5, 2, 0), batch(20, 0, COLLISION, 42, 1, 1, *HIT),
        batch(20, 1, COLLISION, 42, 2, 1, *HIT)], 3)}, variant="reordered"),
    case("SE-03", "Capacity", 5, {2: ([ORD_0, ORD_1, ORD_2], 3), 4: ([ORD_3], 1)}),
]

for suffix, reason, flags, variant in (
    ("step", "StepBudget", ("--particle-2d-subemitter-step-budget", "2"), None),
    ("target", "TargetCapacity", (), "target-capacity"),
    ("session", "SessionCapacity", ("--particle-2d-session-capacity", "5"), None),
):
    rejected_ordinal = batch(10, 0, COLLISION, 42, 2, 1, drop=reason)
    CASES.append(case(f"SE-03-{suffix}", "Capacity", 5, {
        2: ([ORD_0, ORD_1, rejected_ordinal], 2), 4: ([ORD_3], 1),
    }, flags=flags, variant=variant,
        checkpoints=[dict(frame=2, emitter=31, born_ordinals=[0, 1], world_xyz=[0, 5, 0])]))

MISSING = "SubEmitterTargetMissing"
SELF = "SubEmitterSelfReference"
RECOVERED = batch(10, 1, COLLISION, 42, 0, 2, *HIT)
CASES += [
    case("SE-04", "Recovery", 5, {2: (LETHAL_EVENTS[2][0], 2), 4: ([
        batch(10, 1, COLLISION, 42, 2, 2, *HIT)], 2)}),
    case("SE-04-missing", "Recovery", 5, {2: ([batch(10, 0, COLLISION, 42, None, 2, reject=MISSING)], 0),
         4: ([batch(10, 1, COLLISION, 42, None, 2, reject=MISSING)], 0)}, variant="missing",
         checkpoints=[dict(frames=[2, 4], emitter=10, step_hits=1, step_killed=1),
                      dict(diagnostic=MISSING, parent_id=10, slot=COLLISION, count=1)]),
    case("SE-04-recovery", "Recovery", 5, {2: ([batch(10, 0, COLLISION, 42, None, 2, reject=MISSING)], 0),
         4: ([RECOVERED], 2)}, checkpoints=[dict(after_frame=1, action="delete_entity", id=42),
                                           dict(after_frame=2, action="restore_entity", id=42)]),
    case("SE-04-self", "Recovery", 5, {2: ([batch(10, 0, COLLISION, 10, None, 2, reject=SELF)], 0),
         4: ([batch(10, 1, COLLISION, 10, None, 2, reject=SELF)], 0)}, variant="self",
         checkpoints=[dict(frames=[2, 4], emitter=10, step_hits=1, step_killed=1),
                      dict(diagnostic=SELF, parent_id=10, slot=COLLISION, count=1)]),
    case("SE-05", "LocalPose", 3, {2: ([batch(10, 0, COLLISION, 42, 0, 1, 0.5, 0, 3)], 1)},
         checkpoints=[dict(frame=2, emitter=42, particle_local_xyz=[4.75, -20, 2])]),
    case("SE-05-boundaries", "Boundaries", 5, {2: ([
        batch(20, 0, COLLISION, 42, 0, 1, 0.5, 2, 0), batch(30, 0, COLLISION, 42, 1, 1, 0.0625, 4, 0),
        batch(40, 0, COLLISION, 42, 2, 1, 0, 6, 0), batch(50, 0, LIFETIME, 43, 0, 1, 0, 8, 0)], 4),
        3: ([batch(10, 0, LIFETIME, 42, 3, 1, 1, 0, 0)], 1)},
        checkpoints=[dict(frame=2, emitter=20, step_hits=2, step_killed=1),
                     dict(frame=3, emitter=43, step_hits=1, step_killed=1, particles=[])]),
    case("SE-05-query-zero", "Lethal", 4, {3: ([batch(10, 0, LIFETIME, 42, 0, 1, 1, 0, 0)], 1)},
         flags=("--particle-2d-collision-query-budget", "0"),
         checkpoints=[dict(frame=2, emitter=10, step_hits=0, step_queries=0, step_skipped=1, step_clamped=0)]),
    case("SE-05-stop", "Lethal", 3, {}, checkpoints=[dict(after_frame=1, action="stop_emitter", id=10)]),
    case("SE-05-disable", "Lethal", 3, {}, checkpoints=[dict(after_frame=1, action="disable_emitter", id=10)]),
    case("SE-06-session", "Lethal", 4, LETHAL_EVENTS, checkpoints=[
        dict(action="preview_pause", frame=2), dict(action="play_from_F0_and_advance", frame=4),
        dict(action="stop_and_compare_preview", frame=2, fields=["scene_dirty", "transaction", "seed", "ordinals", "pool", "image", "paused"]),
        dict(action="step_preview_and_compare_independent", frame=3), dict(action="scrub_preview_and_compare", frames=[0, 3, 2, 1, 2]),
    ]),
]

VARIANTS = {
    "fallback": ("Lethal", SCENES["Lethal"].replace("on_collision: Some((target: Entity(42), count: 2)), ", "")),
    "reordered": ("SameTick", scene("SameTick", B.replace("sibling_index: 20", "sibling_index: 10"),
                                   A.replace("sibling_index: 10", "sibling_index: 20"),
                                   wall(90, 0.625, 1, 1.5), TARGET, camera_y=1)),
    "target-capacity": ("Capacity", SCENES["Capacity"].replace(TARGET, target(capacity=2))),
    "missing": ("Recovery", SCENES["Recovery"].replace(TARGET, "")),
    "self": ("Recovery", SCENES["Recovery"].replace("on_collision: Some((target: Entity(42)", "on_collision: Some((target: Entity(10)")),
}

TRUTH = dict(fixed_dt=DT, world_abs_tolerance=1e-4, cases=CASES, old_control=dict(
    id="SE-06-old", task="task_a98d2be4", commit="1d6d721268b0835faccb11268d2eb908125be277",
    publication="955ae5d", scene="assets/particles-2d-collision/scenes/BudgetAndRegression.mscene.ron",
    required_formats=["old RON", "pre-feature BIN from the frozen old writer"], frames=list(range(6)),
    expected_subemitters="all integer counters zero and empty births and requests",
    compare=["parent_ordinals", "counts", "motion", "query_budget", "ordered_quads"],
))


def source_files():
    files = {Path("truth.json"): json.dumps(TRUTH, indent=2) + "\n"}
    for name, ron in SCENES.items():
        path = Path("scenes") / f"{name}.mscene.ron"
        guid = uuid5(NAMESPACE_URL, f"MEgine/assets/particles-2d-subemitters/{path.as_posix()}")
        files[path] = ron
        files[Path(str(path) + ".meta")] = (
            "(\n    schema_version: 2,\n    guid: ((" + ", ".join(map(str, guid.bytes)) + ")),\n    importer: Scene,\n)\n"
        )
    return files


def write(root, files):
    for name, value in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(value, encoding="utf-8", newline="\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_mutually_exclusive_group(required=True)
    actions.add_argument("--write", action="store_true")
    actions.add_argument("--check", action="store_true")
    actions.add_argument("--stage", type=Path, metavar="EMPTY_ARTIFACT_DIR")
    args = parser.parse_args()
    files = source_files()
    if args.write:
        write(ROOT, files)
    for name, value in files.items():
        if (ROOT / name).read_text(encoding="utf-8") != value:
            parser.error(f"authored fixture differs from its recipe: {name}")
    paired = set(ROOT.glob("scenes/*.mscene.ron*"))
    if paired != {ROOT / name for name in files if name.parent.name == "scenes"}:
        parser.error("unexpected or missing scene or scene sidecar")
    if args.stage:
        outgoing = args.stage.resolve()
        if not outgoing.is_relative_to(ARTIFACTS.resolve()) or outgoing == ARTIFACTS.resolve():
            parser.error(f"--stage must be a fresh descendant of {ARTIFACTS}")
        if outgoing.exists():
            parser.error(f"--stage already exists: {outgoing}")
        for variant, (name, ron) in VARIANTS.items():
            scene_path = Path("scenes") / f"{name}.mscene.ron"
            sidecar = Path(str(scene_path) + ".meta")
            assert ron != SCENES[name]
            write(outgoing / variant, {scene_path: ron, sidecar: (ROOT / sidecar).read_text(encoding="utf-8")})
    digest = hashlib.sha256()
    for name in sorted(files):
        digest.update(name.as_posix().encode() + b"\0" + files[name].encode() + b"\0")
    print(f"{len(SCENES)} scene pairs, {len(CASES)} traces + 1 old control, SHA-256 {digest.hexdigest()}")
    if args.stage:
        print(f"{len(VARIANTS)} isolated variants: {outgoing}")


if __name__ == "__main__":
    main()

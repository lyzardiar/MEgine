"""Stage the author project used by both sides of the production-Cook test."""

import hashlib
import math
from pathlib import Path
import shutil
import uuid


ROOT = Path(__file__).resolve().parents[1]
WITNESS = ROOT / "crates/me-scene/tests/fixtures"
NAME = "relative-joint-rj08-v69.mscene"
LEGACY_SHA = {
    "ron": "4825c2cbb99c33f9814686e27012f289fa00f9195fc52d620b63d574195d8e86",
    "bin": "8623dd48d5cff84b58493b7a2f59e7e4301a86acaddad802f199bcf2617618ca",
}


def ron_tuple(*values):
    return "(" + ",".join(map(str, values)) + ")"


def body(stable, name, kind=None, xy=(0, 0), angle=0, velocity=(0, 0), omega=0,
         locked=False, enabled=True, active=True, joint=None, parent=None, link=None, sensor=False):
    half = math.radians(angle) / 2
    fields = [
        f'stable_id:{stable}, name:"{name}", tag:""',
        "parent_id:None" if parent is None else f"parent_id:Some({parent})",
        f"translation:{ron_tuple(*xy, 0)}, rotation:{ron_tuple(0, 0, math.sin(half), math.cos(half))}",
        f"scale:(1,1,1), active:{str(active).lower()}",
    ]
    if kind:
        sensor_field = ", is_sensor:true" if sensor else ""
        fields += [
            f"rigid_body_2d:Some((kind:{kind}, enabled:{str(enabled).lower()}, gravity_scale:0,"
            f" linear_damping:0, angular_damping:0, linear_velocity:{ron_tuple(*velocity)},"
            f" angular_velocity:{omega}, lock_rotation:{str(locked).lower()}, can_sleep:false))",
            f"collider_2d:Some((shape:Cuboid(half_extents:(1,1)), density:0.375, friction:0, restitution:0{sensor_field}))",
        ]
    if joint:
        fields.append(f"relative_joint_2d:Some({joint})")
    if link:
        fields.append(f"prefab_link:Some(({link}, overridden_fields:[]))")
    return "(" + ",".join(fields) + ")"


def joint(target="World", xy=(0, 0), angle=0, correction=0.5, force=1000000, torque=1000000, auto=False):
    return (f"(enabled:true, connected_body:{target}, auto_configure_offset:{str(auto).lower()},"
            f" linear_offset:{ron_tuple(*xy)}, angular_offset_deg:{angle}, correction_factor:{correction},"
            f" max_force:{force}, max_torque:{torque}, collide_connected:false)")


def scene(name, *entities):
    return f'(schema_version:69, name:"{name}", physics_2d:(gravity:(0,0)), entities:[{",".join(entities)}])\n'


def stage(project, legacy_fixtures=WITNESS):
    originals = {}
    for ext, expected in LEGACY_SHA.items():
        source = legacy_fixtures / f"{NAME}.{ext}"
        data = source.read_bytes()
        if hashlib.sha256(data).hexdigest() != expected:
            raise ValueError(f"RJ-08: wrong SHA-256 for {source}")
        originals[source.name] = data
    shutil.copytree(ROOT / "assets/physics-2d-relative-joint", project)
    witness = project / "assets/witness"
    witness.mkdir()
    for filename, data in originals.items():
        (witness / filename).write_bytes(data)

    entries = []

    def asset(path, contents, importer):
        guid = "(" + ron_tuple(*uuid.uuid5(uuid.NAMESPACE_URL, "megine-relative-joint/" + path).bytes) + ")"
        target = project / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(contents, encoding="utf-8")
        target.with_name(target.name + ".meta").write_text(
            f"(schema_version:2, guid:{guid}, importer:{importer})\n", encoding="utf-8")
        return guid

    def case(name, owner=None, target=None, contents=None):
        path = f"assets/scenes/{name}.mscene.ron"
        guid = asset(path, contents or scene(name, owner, target or body(2, "Unused")), "Scene")
        entries.append(f'(guid:{guid}, path:"{path}")')

    def owner(settings, **pose):
        return body(1, "A", "Dynamic", joint=settings, **pose)

    def target(kind="Fixed", **pose):
        return body(2, "B", kind, **pose)

    entity = "Entity(2)"
    case("RJ-01", owner(joint(entity, (1, -2), 90), xy=(2, 2)), target(xy=(3, 4)))
    for variant, velocity, omega in [("translation", (2, -1), 0), ("rotation", (0, 0), 1)]:
        case(f"RJ-02-{variant}", owner(joint(entity, (2, 1)), xy=(0, 4), angle=90),
             target("KinematicPosition", xy=(1, 2), angle=90, velocity=velocity, omega=omega))
    auto = joint(entity, (1, 3), 100, auto=True)
    case("RJ-03-offset", owner(auto, xy=(1, 2), angle=-170), target(xy=(4, 1), angle=90))
    case("RJ-03-wrap", owner(joint(angle=-170), angle=170))

    base = "assets/prefabs/RelativeJoint.prefab.ron"
    variant = "assets/prefabs/RelativeJointVariant.prefab.ron"
    base_entities = [
        body(10, "Root"), body(1, "A", "Dynamic", xy=(1, 2), angle=-170, joint=auto, parent=10),
        body(2, "B", "Fixed", xy=(4, 1), angle=90, parent=10),
    ]
    guid = asset(base, f'(schema_version:69, name:"Relative Base", entities:[{",".join(base_entities)}])', "Prefab")
    guid = asset(variant, f'(schema_version:69, name:"Relative Variant", base:(guid:Some({guid}), path:"{base}"), patches:[])', "Prefab")

    def link(source):
        return f'source:(guid:Some({guid}), path:"{variant}"), instance_root_id:100, source_entity_id:{source}'

    case("RJ-03-prefab", contents=scene("Prefab", body(100, "Root", link=link(10)),
         body(101, "A", "Dynamic", xy=(1, 2), angle=-170, joint=auto, parent=100, link=link(1)),
         body(102, "B", "Fixed", xy=(4, 1), angle=90, parent=100, link=link(2))))

    for variant, force, torque in [("capped", 96, 64), ("no-force", 0, 64),
                                   ("no-torque", 96, 0), ("half-step", 96, 64)]:
        case(f"RJ-04-{variant}", owner(joint(xy=(6, 8), angle=-90, correction=1, force=force, torque=torque)))
    for variant in ("disable", "remove"):
        case(f"RJ-05-{variant}", owner(joint(xy=(6, 8), angle=-90, correction=1, force=96, torque=64)))

    world = dict(xy=(1, -1), angle=-90)
    for variant, binding, b in [
        ("world", "World", None), ("missing", "Missing(99)", None), ("self", "Entity(1)", None),
        ("disabled", entity, target(enabled=False, sensor=True)), ("no-body", entity, target(None)), ("inactive", entity, target()),
    ]:
        case(f"RJ-06-{variant}", owner(joint(binding, **world), active=variant != "inactive"), b)
    for variant, correction in [("dynamic", 0.5), ("match", 0)]:
        case(f"RJ-07-{variant}", owner(joint(entity, correction=correction)), target("Dynamic", xy=(2, 0), angle=90))
    case("RJ-07-locked", owner(joint(**world), locked=True))
    case("RJ-07-eccentric", owner(joint(entity, (0, 1), correction=0), xy=(0, 1), velocity=(2, 0)), target("Dynamic"))

    # The Editor replaces both slots by saving the independently decoded original witnesses.
    original = (witness / f"{NAME}.ron").read_text(encoding="utf-8")
    for ext in ("ron", "bin"):
        case(f"RJ-08-{ext}", contents=original)
    manifest = project / "meproject.ron"
    header = manifest.read_text(encoding="utf-8").rstrip()
    manifest.write_text(header[:-1] + f'    scenes:Some([{",".join(entries)}]),\n)\n', encoding="utf-8")

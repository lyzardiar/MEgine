"""Check the fixture records, replay contract, and probe geometry without launching a host."""

from copy import deepcopy
import json
import math
from pathlib import Path
import re
import sys

PACK = Path(__file__).resolve().parent
ROOT = PACK.parents[1]
TOKEN = re.compile(r'"(?:[^"\\]|\\.)*"|-?\d+(?:\.\d+)?|[A-Za-z_]\w*|\S')
NAMES = {
    1: "Main_Camera", 2: "Sun_Light",
    10: "Carrier_Body", 11: "Fixed_Payload",
    20: "StationB_ScaledMount", 21: "Motor_Pivot", 22: "Motor_Rotor",
    30: "Limit_Pivot", 31: "Limited_Arm",
    40: "Disable_Anchor", 41: "Drop_Crate", 42: "Removable_Anchor",
    43: "Orphaned_Crate", 44: "Drop_Sensor", 45: "Catch_Floor_D",
}
GUID_PREFIX = (61, 16, 161, 0, 109, 211, 72, 9, 138, 1, 0, 0, 0, 0, 0)
ZERO = (0, 0, 0)
ONE = (1, 1, 1)
X = (1, 0, 0)
Z = (0, 0, 1)
IDENTITY = (0, 0, 0, 1)
YAW_45 = (0, 0.38268343, 0, 0.92387953)


def require(condition, message):
    if not condition:
        raise ValueError(message)


class FixtureRon:
    """Read this pack's RON subset and reject malformed records or duplicate fields."""

    def __init__(self, path):
        self.tokens = TOKEN.findall(path.read_text(encoding="utf-8")) + [None]
        self.offset = 0

    def read(self):
        value = self.value()
        require(self.tokens[self.offset] is None, "trailing RON tokens")
        return value

    def take(self, expected=None):
        token = self.tokens[self.offset]
        require(token is not None and (expected is None or token == expected), f"expected {expected}, got {token}")
        self.offset += 1
        return token

    def value(self):
        token = self.take()
        if token in ("(", "["):
            return self.group(")" if token == "(" else "]")
        if token[0] in '"-0123456789' or token in ("true", "false"):
            return json.loads(token)
        require(token.isidentifier(), f"invalid RON token {token}")
        if self.tokens[self.offset] == "(":
            self.take("(")
            return token, self.group(")")
        return token

    def group(self, end):
        fields = {}
        values = []
        while self.tokens[self.offset] != end:
            require(self.tokens[self.offset] is not None, f"missing {end}")
            if self.tokens[self.offset + 1] == ":":
                key = self.take()
                self.take(":")
                require(key.isidentifier() and key not in fields and not values, f"invalid or duplicate field {key}")
                fields[key] = self.value()
            else:
                require(not fields, "mixed RON tuple and record")
                values.append(self.value())
            if self.tokens[self.offset] != end:
                self.take(",")
        self.take(end)
        return fields if fields else tuple(values)


def component(actor, key):
    value = actor[key]
    require(value[0] == "Some" and len(value[1]) == 1, f"#{actor['stable_id']} malformed {key}")
    return value[1][0]


def has_fields(actual, expected, label):
    for key, value in expected.items():
        require(actual.get(key) == value, f"{label}.{key}: expected {value}, found {actual.get(key)}")


def check_scene_pair(data):
    require(data["scene_schema_version"] == 28 and data["gravity"] == [0, -9.81, 0], "scene format or gravity")
    require(set(data["scenes"]) == {"Main", "BrokenRef"}, "expected Main and BrokenRef")
    scenes = {}
    for index, name in enumerate(("Main", "BrokenRef"), start=1):
        path = ROOT / data["scenes"][name]
        require(path == PACK / "scenes" / f"{name}.mscene.ron", f"unexpected scene path {path}")
        sidecar = FixtureRon(path.with_name(path.name + ".meta")).read()
        require(sidecar == {"schema_version": 2, "guid": (GUID_PREFIX + (index,),), "importer": "Scene"}, f"{name} sidecar mismatch")
        scene = FixtureRon(path).read()
        has_fields(scene, {"schema_version": 28, "physics_3d": {"gravity": tuple(data["gravity"])}}, name)
        actors = {record["stable_id"]: record for record in scene["entities"]}
        expected_names = {sid: label for sid, label in NAMES.items() if name == "Main" or sid != 42}
        require(len(scene["entities"]) == len(actors) and {sid: a["name"] for sid, a in actors.items()} == expected_names, f"{name} scene IDs or names")
        require(all(actor.get("script") is None and "scripts" not in actor for actor in actors.values()), f"{name} must require no scripts")
        scenes[name] = actors

    expected_broken = deepcopy(scenes["Main"])
    del expected_broken[42]
    component(expected_broken[41], "fixed_joint_3d")["enabled"] = False
    component(expected_broken[43], "hinge_joint_3d")["connected_body"] = ("Missing", (42,))
    require(scenes["BrokenRef"] == expected_broken, "BrokenRef must apply exactly the three authored deltas")
    return scenes["Main"]


def check_actors(actors):
    poses = {
        1: ((0, 4.2, 16.5), ONE), 10: ((-8.5, 3.2, 0), (1, 0.4, 1)), 11: ((-8.1, 1.9, 0), (0.7,) * 3),
        20: ((-3.5, 2, 0), (2, 1.5, 1)), 21: ((0, 0.6, 0), ONE), 22: ((-3, 3.5, 0), (0.25, 1.2, 0.25)),
        30: ((1.5, 3, 0), (0.35,) * 3), 31: ((2.3, 3, 0), (1.6, 0.25, 0.25)),
        40: ((5.8, 3.2, 0), (0.3,) * 3), 41: ((5.8, 2, 0), (0.8,) * 3),
        42: ((8.2, 3.2, 0), (0.3,) * 3), 43: ((8.2, 2, 0), (0.8,) * 3),
        44: ((7, 0.9, 0), ONE), 45: ((7, -0.5, 0), (4.6, 1, 2.4)),
    }
    rotations = {1: (-0.072158, 0, 0, 0.997393), 11: YAW_45}
    for sid, (translation, scale) in poses.items():
        has_fields(actors[sid], {"translation": translation, "scale": scale, "rotation": rotations.get(sid, IDENTITY)}, f"entity #{sid}")
    for sid, actor in actors.items():
        parent = ("Some", (20,)) if sid == 21 else "None"
        has_fields(actor, {"parent_id": parent, "layer": 0}, f"entity #{sid}")
    has_fields(component(actors[1], "camera"), {"projection": "Perspective", "active": True, "fov_y_degrees": 50, "near": 0.1, "far": 100}, "camera")
    has_fields(component(actors[2], "dir_light"), {"intensity": 3.2, "cast_shadows": False}, "sun")

    rigid_bodies = {
        10: {"kind": "KinematicPosition", "linear_velocity": (0.8, 0, 0), "angular_velocity": (0, 1.0471976, 0)},
        11: {"kind": "Dynamic", "gravity_scale": 1}, 21: {"kind": "Fixed"},
        22: {"kind": "Dynamic", "gravity_scale": 0, "linear_damping": 0, "angular_damping": 0, "can_sleep": False},
        30: {"kind": "Fixed"}, 31: {"kind": "Dynamic", "gravity_scale": 1, "linear_damping": 0.5, "angular_damping": 3.5},
        40: {"kind": "Fixed"}, 41: {"kind": "Dynamic", "can_sleep": True}, 42: {"kind": "Fixed"},
        43: {"kind": "Dynamic", "can_sleep": True}, 45: {"kind": "Fixed"},
    }
    require({sid for sid, actor in actors.items() if "rigid_body_3d" in actor} == set(rigid_bodies), "unexpected body topology")
    for sid, body in rigid_bodies.items():
        has_fields(component(actors[sid], "rigid_body_3d"), body, f"body #{sid}")
    colliders = {sid: ("Cuboid", {"half_extents": (0.5,) * 3}) for sid in (10, 11, 22, 31, 41, 43, 45)}
    colliders.update({21: ("Ball", {"radius": 0.15}), 30: ("Ball", {"radius": 0.5}), 44: ("Cuboid", {"half_extents": (2.2, 0.2, 1)})})
    require({sid for sid, actor in actors.items() if "collider_3d" in actor} == set(colliders), "unexpected collider topology")
    for sid, shape in colliders.items():
        collider = component(actors[sid], "collider_3d")
        has_fields(collider, {"shape": shape, "restitution": 0}, f"collider #{sid}")
        require(collider.get("is_sensor", False) is (sid == 44), f"collider #{sid} sensor flag")
    for sid, color in {11: (1, 0.28, 0.006, 1), 22: (0.006, 1, 0.03, 1), 31: (1, 0.72, 0.006, 1),
                       41: (0.88, 0.006, 0.78, 1), 43: (1, 0.006, 0.006, 1)}.items():
        has_fields(component(actors[sid], "mesh"), {"mesh_id": 0, "base_color": color}, f"mesh #{sid}")
    for sid, primitive in {10: 0, 11: 0, 21: 1, 22: 0, 30: 1, 31: 0, 40: 1, 41: 0, 42: 1, 43: 0, 45: 0}.items():
        mesh = component(actors[sid], "mesh")
        unlit_probe = sid in (11, 22, 31, 41, 43)
        has_fields(mesh, {"mesh_id": primitive, "metallic": 0, "roughness": 0.65, "shading_model": 2 if unlit_probe else 0}, f"mesh #{sid}")
        require(any(v > 0 for v in mesh["emissive"]) == (not unlit_probe), f"unexpected emissive tint on #{sid}")

    offset = (0, 1.5, 0)
    joints = {
        (11, "fixed"): (10, (0, 1, 0), (0.4, -1.5, 0), {"reference_rotation": YAW_45}),
        (22, "hinge"): (21, (0, -0.5, 0), (0.25, 0, 0), {"local_axis_a": X, "local_axis_b": X, "use_motor": True, "motor": {"target_speed_deg": 180, "max_torque": 200}}),
        (31, "hinge"): (30, (-0.5, 0, 0), ZERO, {"local_axis_a": Z, "local_axis_b": Z, "use_limits": True, "limits": {"min_angle_deg": -30, "max_angle_deg": 45}}),
        (41, "fixed"): (40, offset, ZERO, {"reference_rotation": IDENTITY}),
        (43, "hinge"): (42, offset, ZERO, {"local_axis_a": Z, "local_axis_b": Z}),
    }
    found = {(sid, kind) for sid, actor in actors.items() for kind in ("fixed", "hinge") if f"{kind}_joint_3d" in actor}
    require(found == set(joints), "Main must contain exactly the five specified joints")
    for (sid, kind), (target, own, connected, fields) in joints.items():
        record = component(actors[sid], f"{kind}_joint_3d")
        expected = dict(fields, enabled=True, collide_connected=False, auto_configure_connected_anchor=False,
                        connected_body=("Entity", (target,)), local_anchor_a=own, local_anchor_b=connected)
        require(record == expected, f"#{sid} {kind} joint differs from the specification")
        require(sid in rigid_bodies and target in rigid_bodies, f"#{sid} joint has a non-body endpoint")


def check_replay(data):
    has_fields(data, {"schema_version": 1, "fixed_hz": 60, "cross_host_position_tolerance_m": 1e-5}, "replay")
    main = data["main"]["samples"]
    require([(s["frame"], s["joint_count"]) for s in main] == [(0, 5), (30, 5), (60, 5), (120, 5)], "Main sample frames or handle counts")
    broken = data["broken_ref"]["samples"]
    require(data["broken_ref"]["operations"] == [] and len(broken) == 1, "BrokenRef must be a static branch")
    has_fields(broken[0], {"frame": 60, "joint_count": 3, "host_exit_code": 0}, "BrokenRef")
    has_fields(broken[0]["warnings"][0], {"owner": 43, "missing_id": 42, "cumulative_count": 1}, "BrokenRef warning")
    change = data["invalidate_f30"]
    has_fields(change, {"scene": "Main", "after_step": 30, "operations": [
        {"op": "sleep_rigid_bodies", "ids": [41, 43]},
        {"op": "set_joint_enabled", "owner": 41, "kind": "Fixed", "enabled": False},
        {"op": "despawn", "id": 42},
    ]}, "F30 input")
    f31, f60, f90 = change["samples"]
    has_fields(f31, {"frame": 31, "joint_count": 3, "absent_body_handles": [42], "awake": [41, 43],
                     "absent_joint_handles": [{"owner": 41, "kind": "Fixed"}, {"owner": 43, "kind": "Hinge"}],
                     "missing_binding": {"owner": 43, "kind": "Hinge", "stable_id": 42},
                     "velocity_y_strictly_below_m_s": {"ids": [41, 43], "limit": -0.15}}, "F31")
    has_fields(f60, {"frame": 60, "events": [{"kind": "TriggerEnter3D", "sensor": 44, "other_ids": [41, 43], "count_each": 1,
                                            "inclusive_frames": [31, 60]}]}, "F60")
    has_fields(f90, {"frame": 90, "crate_y_m": {"ids": [41, 43], "bounds": [0.38, 0.42], "resting_on": 45}}, "F90")
    require(data["upper_limit"]["samples"] == [{"frame": 60, "31": {"angle_z_deg": [44, 47]}}], "upper-limit sample")


def rotate_x(vector, angle):
    x, y, z = vector
    return x, math.cos(angle) * y - math.sin(angle) * z, math.sin(angle) * y + math.cos(angle) * z


def rotate_y(vector, angle):
    x, y, z = vector
    return math.cos(angle) * x + math.sin(angle) * z, y, -math.sin(angle) * x + math.cos(angle) * z


def subtract(left, right):
    return tuple(x - y for x, y in zip(left, right))


def initial_anchor(actors, owner, anchor):
    actor = actors[owner]
    position, scale = actor["translation"], actor["scale"]
    if actor["parent_id"] != "None":
        parent = actors[actor["parent_id"][1][0]]
        position = tuple(p + s * local for p, s, local in zip(parent["translation"], parent["scale"], position))
        scale = tuple(s * parent_scale for s, parent_scale in zip(scale, parent["scale"]))
    _, y, _, w = actor["rotation"]
    offset = rotate_y(tuple(a * s for a, s in zip(anchor, scale)), 2 * math.atan2(y, w))
    return tuple(p + d for p, d in zip(position, offset))


def check_initial_anchors(actors):
    max_gap = 0
    motor_anchor = None
    for owner, kind in ((11, "fixed"), (22, "hinge"), (31, "hinge"), (41, "fixed"), (43, "hinge")):
        joint = component(actors[owner], f"{kind}_joint_3d")
        target = joint["connected_body"][1][0]
        point_a = initial_anchor(actors, owner, joint["local_anchor_a"])
        point_b = initial_anchor(actors, target, joint["local_anchor_b"])
        max_gap = max(max_gap, math.dist(point_a, point_b))
        if owner == 22:
            motor_anchor = point_b
    require(max_gap < 1e-9, f"authored F0 anchor gap {max_gap:.9g} m")
    print(f"F0 anchors: 5 coincident pairs, max gap {max_gap:.3g} m; B anchor {tuple(round(x, 3) for x in motor_anchor)}.")


def camera_projection(actors):
    camera = actors[1]
    x, _, _, w = camera["rotation"]
    pitch = 2 * math.atan2(x, w)
    tangent = math.tan(math.radians(component(camera, "camera")["fov_y_degrees"]) / 2)
    return camera["translation"], pitch, tangent


def project(world, size, camera):
    origin, pitch, tangent = camera
    x, y, z = rotate_x(subtract(world, origin), -pitch)
    width, height = size
    focal = height / (2 * tangent)
    require(z < 0, "probe is behind the camera")
    return width / 2 + focal * x / -z, height / 2 - focal * y / -z


def box_intersection(origin, direction, half_extents):
    near, far = 0, math.inf
    for point, delta, extent in zip(origin, direction, half_extents):
        if abs(delta) < 1e-10:
            if abs(point) > extent:
                return False
            continue
        entry, exit = sorted(((-extent - point) / delta, (extent - point) / delta))
        near, far = max(near, entry), min(far, exit)
    return near <= far


def box_pixels(pixel, size, camera, center, angle, extents, rotate):
    position, pitch, tangent = camera
    width, height = size
    focal = height / (2 * tangent)
    origin = rotate(subtract(position, center), -angle)
    cx, cy = pixel
    count = 0
    for y in range(cy - 2, cy + 3):
        for x in range(cx - 2, cx + 3):
            view_ray = ((x + 0.5 - width / 2) / focal, (height / 2 - y - 0.5) / focal, -1)
            direction = rotate(rotate_x(view_ray, pitch), -angle)
            count += box_intersection(origin, direction, extents)
    return count


def geometry(data, actors):
    capture = data["capture"]
    sizes = capture["sizes"]
    states = capture["states"]
    probes = capture["probes"]
    has_fields(capture, {"sizes": [[1280, 720], [1024, 768]], "neighborhood_size": 5, "minimum_hit_pixels": 15,
                         "maximum_background_hits": 0, "max_channel_diff": 2}, "capture")
    require([(s["scene"], s["frame"]) for s in states] == [("Main", 0), ("Main", 30), ("Main", 60), ("Main", 120), ("BrokenRef", 60)], "capture states")
    require(len(probes) == len({p["id"] for p in probes}) == 14, "expected 14 unique probe anchors")
    camera = camera_projection(actors)
    maximum = 0.0
    carrier = actors[10]
    payload = actors[11]
    local_b = component(payload, "fixed_joint_3d")["local_anchor_b"]
    offset = local_b[0] * carrier["scale"][0]
    yaw_rate = component(carrier, "rigid_body_3d")["angular_velocity"][1]
    speed = component(carrier, "rigid_body_3d")["linear_velocity"][0]
    rotor = actors[22]
    rotor_joint = component(rotor, "hinge_joint_3d")
    rotor_pivot = initial_anchor(actors, 22, rotor_joint["local_anchor_a"])
    rotor_arm = subtract(rotor["translation"], rotor_pivot)
    motor_speed = math.radians(rotor_joint["motor"]["target_speed_deg"])
    for probe in probes:
        require(probe["predicate"] in capture["predicates"] and len(probe["expect"]) == len(states)
                and set(probe["expect"]) <= {"hit", "background", "skip"} and len(probe["pixels"]) == len(sizes), f"{probe['id']} capture mapping")
        for size, pixel in zip(sizes, probe["pixels"]):
            predicted = project(probe["world"], size, camera)
            require(tuple(round(value) for value in predicted) == tuple(pixel), f"{probe['id']} {size} projection {predicted} vs {pixel}")
            require(all(2 <= axis < bound - 2 for axis, bound in zip(pixel, size)), f"{probe['id']} neighborhood out of bounds")
            maximum = max(maximum, *(abs(a - b) for a, b in zip(predicted, pixel)))
            payload_probe = probe["id"].startswith("P_A_")
            if not payload_probe and probe["id"] != "P_B_FrontZ":
                continue
            for state, expected in zip(states, probe["expect"]):
                time = state["frame"] / data["fixed_hz"]
                if payload_probe:
                    turn = yaw_rate * time
                    start = carrier["translation"]
                    center = (start[0] + speed * time + offset * math.cos(turn), payload["translation"][1], -offset * math.sin(turn))
                    hits = box_pixels(pixel, size, camera, center, turn + math.pi / 4, tuple(s / 2 for s in payload["scale"]), rotate_y)
                else:
                    turn = motor_speed * time
                    center = tuple(a + b for a, b in zip(rotor_pivot, rotate_x(rotor_arm, turn)))
                    hits = box_pixels(pixel, size, camera, center, turn, tuple(s / 2 for s in rotor["scale"]), rotate_x)
                require((expected == "background" and hits == 0) or (expected == "hit" and hits >= 15),
                        f"{state['tag']} {probe['id']} {size}: ideal geometry gives {hits}/25, expected {expected}")

    sensor = actors[44]
    floor = actors[45]
    crate = actors[41]
    extent = component(sensor, "collider_3d")["shape"][1]["half_extents"][1]
    crate_half = crate["scale"][1] / 2
    floor_top = floor["translation"][1] + floor["scale"][1] / 2
    sensor_bottom, sensor_top = (sensor["translation"][1] - extent, sensor["translation"][1] + extent)
    enter_y = sensor_top + crate_half
    exit_y = sensor_bottom - crate_half
    rest_y = floor_top + crate_half
    overlap = rest_y + crate_half - sensor_bottom
    release = data["invalidate_f30"]["after_step"]
    rate = data["fixed_hz"]
    gravity = -data["gravity"][1]
    start_y = crate["translation"][1]
    semi_implicit_frame = lambda y: math.ceil((math.sqrt(1 + 8 * (start_y - y) * rate**2 / gravity) - 1) / 2)
    continuous_frame = lambda y: math.ceil(rate * math.sqrt(2 * (start_y - y) / gravity))

    print(f"Projection: {len(probes) * len(sizes)} centers reproduce the table, max rounding error {maximum:.3f} px.")
    print("Tracks A and B front: both resolutions satisfy positive and background geometry.")
    print(f"Track D: enter y={enter_y:.3f}, geometric entry near F{release + semi_implicit_frame(enter_y)}-F{release + continuous_frame(enter_y)}; F60 is cumulative.")
    print(f"Track D: floor rest y={rest_y:.3f}, downward sensor exit needs y<{exit_y:.3f}; overlap at rest {overlap:.3f} m.")
    print(f"Track D: ideal floor contact estimates from F{release}: F{release + semi_implicit_frame(rest_y)}-F{release + continuous_frame(rest_y)}; BrokenRef starts at F0.")


def main():
    data = json.loads((PACK / "replay.json").read_text(encoding="utf-8"))
    actors = check_scene_pair(data)
    check_actors(actors)
    check_initial_anchors(actors)
    check_replay(data)
    geometry(data, actors)
    print("Physics 3D joints static check: PASS (2 scene/sidecar pairs, 4 stations, 5 Main joints, replay and probe inputs).")


if __name__ == "__main__":
    try:
        main()
    except (KeyError, IndexError, OSError, TypeError, ValueError) as error:
        print(f"Physics 3D joints static check: FAIL: {error}", file=sys.stderr)
        sys.exit(1)

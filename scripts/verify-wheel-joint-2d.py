"""Stage Wheel Joint 2D fixtures or verify a frozen Editor and production Cook Player pair."""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import uuid


ROOT = Path(__file__).resolve().parents[1]
STARTUP = "WJ2-01"
VERSION = 73
A_ID, B_ID = 10, 42
H = 1 / 64
ZERO = (0, 0)
SOLIDS = 2**32 - 1


def ron(value):
    if isinstance(value, bool):
        return str(value).lower()
    if isinstance(value, tuple):
        return "(" + ",".join(map(ron, value)) + ")"
    return str(value)


def fields(values):
    return ",".join(f"{key}:{ron(value)}" for key, value in values.items())


def body(stable, kind, *, xy=ZERO, angle=0, scale=(1, 1, 1), velocity=ZERO, omega=0, wheel=None, contacts=False):
    half = math.radians(angle) / 2
    side = math.sqrt(3) / 2
    shape = f"Cuboid(half_extents:{ron((side, side))})"
    collider = dict(shape=shape, density=2 / 3, friction=0, restitution=0, collision_mask=SOLIDS if contacts else 0)
    rigid = dict(kind=kind, gravity_scale=1, linear_damping=0, angular_damping=0, linear_velocity=velocity,
                 angular_velocity=omega, can_sleep=False)
    row = dict(stable_id=stable, name=json.dumps("Wheel" if stable == A_ID else "Chassis"), tag='""',
               translation=(*xy, 0), rotation=(0, 0, math.sin(half), math.cos(half)), scale=scale,
               rigid_body_2d=f"Some(({fields(rigid)}))", collider_2d=f"Some(({fields(collider)}))")
    if wheel is not None:
        settings = dict(connected_body=f"Entity({B_ID})", frequency_hz=0, auto_configure_connected_anchor=False)
        settings.update(wheel)
        row["wheel_joint_2d"] = f"Some(({fields(settings)}))"
    return f"({fields(row)})"


def fixtures():
    cases = {}

    def put(name, steps, *, owner=None, target=None, gravity=ZERO, wheel=None, version=VERSION, contacts=False):
        rows = [body(A_ID, "Dynamic", contacts=contacts, wheel={} if wheel is None and version == VERSION else wheel, **(owner or {}))]
        if target is not False:
            attrs = dict(target or {})
            rows.append(body(B_ID, attrs.pop("kind", "Fixed"), contacts=contacts, **attrs))
        scene = f'(schema_version:{version},name:"{name}",physics_2d:(gravity:{ron(gravity)}),entities:[{",".join(rows)}])\n'
        cases[name] = (steps, scene)

    put("WJ2-01", 16, owner=dict(xy=(2, 4), velocity=(0, 2), omega=3), target=dict(xy=(2, 3), angle=90),
        gravity=(10, 0), wheel=dict(suspension_axis_deg=0))
    put("WJ2-01-rotating", 1, owner=dict(xy=(2, 4)), target=dict(kind="KinematicPosition", xy=(2, 3), angle=90, omega=1),
        wheel=dict(suspension_axis_deg=0))
    spring = dict(frequency_hz=8 / math.tau, damping_ratio=1)
    put("WJ2-02", 320, gravity=(0, -10), wheel=spring)
    put("WJ2-03-critical", 64, owner=dict(xy=(0, 0.5)), wheel=spring)
    put("WJ2-03-zero", 64, owner=dict(xy=(0, 0.5)), wheel=dict(spring, damping_ratio=0))
    for variant, speed in (("positive", 90), ("negative", -90), ("dynamic", 90), ("brake", 0)):
        put(f"WJ2-04-{variant}", 8, owner=dict(omega=2 if variant == "brake" else 0),
            target=dict(kind="Dynamic" if variant == "dynamic" else "Fixed"),
            wheel=dict(motor_enabled=True, target_speed_deg_per_sec=speed, max_motor_torque=256))
    for variant in ("positive", "negative", "half-positive", "half-negative", "zero", "disabled"):
        put(f"WJ2-05-{variant}", 4, wheel=dict(motor_enabled=variant != "disabled", max_motor_torque=0 if variant == "zero" else 64,
            target_speed_deg_per_sec=-720 if variant.endswith("negative") else 720))
    for variant in ("destroy", "remove-body"):
        put(f"WJ2-06-{variant}", 5, gravity=(10, 0), wheel=dict(motor_enabled=True, target_speed_deg_per_sec=360, max_motor_torque=64))
    put("WJ2-06-filter", 3, owner=dict(xy=(0, 0.5)), contacts=True)
    put("WJ2-07-mirror", 0, owner=dict(xy=(4, 5), angle=180, scale=(-2, 3, 1)), target=dict(xy=(1, 2), angle=90, scale=(2, 4, 1)),
        wheel=dict(auto_configure_connected_anchor=True, local_anchor_a=(1, 1), local_anchor_b=(3, -0.25)))
    put("WJ2-07-missing", 0, target=False, wheel=dict(connected_body=f"Missing({B_ID})", local_anchor_b=(2, 0)))
    put("WJ2-07-old-ron", 1, target=False, version=72)
    return cases


def stage(project, cases):
    scenes = project / "assets/scenes"
    scenes.mkdir(parents=True)
    entries = []
    for name, (_, value) in cases.items():
        path = scenes / f"{name}.mscene.ron"
        path.write_text(value, encoding="utf-8")
        guid = f"({ron(tuple(uuid.uuid5(uuid.NAMESPACE_URL, f'megine-wheel-joint/{name}').bytes))})"
        path.with_name(path.name + ".meta").write_text(f"(schema_version:2,guid:{guid},importer:Scene)\n", encoding="utf-8")
        entries.append(f'(guid:{guid},path:"{path.relative_to(project).as_posix()}")')
    (project / "meproject.ron").write_text(
        f'(name:"Wheel Joint 2D Verification",engine_version:"2.0.0-alpha.0",template:Some(Canvas2D),'
        f'startup_scene:"assets/scenes/{STARTUP}.mscene.ron",scenes:Some([{",".join(entries)}]))\n', encoding="utf-8")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def close(actual, expected, tolerance, label):
    if isinstance(expected, (tuple, list)):
        require(isinstance(actual, list) and len(actual) == len(expected), f"{label}: shape")
        for axis, (value, truth) in enumerate(zip(actual, expected)):
            close(value, truth, tolerance, f"{label}[{axis}]")
    else:
        require(isinstance(actual, (int, float)) and math.isfinite(actual) and abs(actual - expected) <= tolerance,
                f"{label}: expected {expected}, got {actual}, tolerance {tolerance}")


def motion(body, label, position=ZERO, velocity=ZERO, angle=0, omega=0, check_mass=False):
    close(body["position"], position, 2e-4, label + ".position")
    close(body["velocity"], velocity, 2e-3, label + ".velocity")
    close(math.remainder(body["angle"] - angle, math.tau), 0, 2e-4, label + ".angle")
    close(body["omega"], omega, 2e-3, label + ".omega")
    if check_mass:
        close(body["mass"], 2, 1e-5, label + ".mass")
        close(body["inertia"], 1, 1e-5, label + ".inertia")


def truth(case, samples):
    energy = None
    previous = 0
    sag_position = 0
    for j, sample in enumerate(samples):
        label = f"{case} F{j}"
        h = H / 2 if case.startswith("WJ2-05-half") else H
        require(sample["step"] == j and sample["a_id"] == A_ID, f"{label}: step or owner ID")
        close(sample["dt"], h, 1e-8, label + ".dt")
        if case == "WJ2-07-old-ron":
            require(sample["status"] == "Absent" and sample["active_count"] == 0, f"{label}: legacy acquired wheel")
            continue
        impulse, status, binding = (0, 0, 0), "Active", "Entity"
        p, v, angle, omega = ZERO, ZERO, 0, 0
        count, diagnostic = 0, None
        geometry = sample["geometry"]
        if case == "WJ2-01":
            p, v, angle, omega = (2, 4 + j * h * 2), (0, 2), j * h * 3, 3
            impulse = (20 * h if j else 0, 0, 0)
            close(geometry["u"], (0, 1), 2e-4, label + ".axis")
        elif case == "WJ2-01-rotating":
            p, v = (2 - j * h, 4), (-j, 0)
            impulse = (2 * j, 0, 0)
            carrier = math.pi / 2 + j * h
            motion(sample["b"], label + ".b", (2, 3), angle=carrier, omega=1 if j else 0)
            offset = [a - b for a, b in zip(geometry["q_a"], geometry["q_b"])]
            axis = geometry["u"]
            close(-axis[1] * offset[0] + axis[0] * offset[1], j * (h * math.cos(h) - math.sin(h)), 2e-4, label + ".e")
        elif case == "WJ2-02":
            y = (previous - h * (10 + 64 * sag_position)) / (1 + 8 * h)**2 if j else 0
            sag_position += h * y
            p, v, impulse = (0, sag_position), (0, y), (0, 2 * (y - previous + (10 * h if j else 0)), 0)
            previous = y
            if j >= 256:
                close(sample["a"]["position"][1], -0.15625, 2e-4, label + ".static sag")
                close(sample["impulses"][1], 0.3125, 2e-3, label + ".static impulse")
        elif case.startswith("WJ2-03"):
            if case.endswith("critical"):
                q = 8 / 9
                x, y = 0.5 * q**j * (1 + j / 9), -32 * j * h * q**(j + 1)
            else:
                rho, phi = 1 / math.hypot(1, 8 * h), math.atan(8 * h)
                x, y = 0.5 * rho**j * math.cos(j * phi), -4 * rho**j * math.sin(j * phi)
            p, v, impulse, previous = (0, x), (0, y), (0, 2 * (y - previous), 0), y
            if j == 32:
                energy = sample["a"]["velocity"][1]**2 + 64 * sample["a"]["position"][1]**2
        elif case.startswith("WJ2-04"):
            dynamic, brake = case.endswith("dynamic"), case.endswith("brake")
            relative_speed = 0 if brake else (-1 if case.endswith("negative") else 1) * math.pi / 2
            speed = relative_speed / 2 if dynamic else relative_speed
            omega, angle = (speed, speed * j * h) if j else (2 if brake else 0, 0)
            impulse = (0, 0, speed - (2 if brake else 0) if j == 1 else 0)
            if dynamic:
                motion(sample["b"], label + ".b", angle=-angle, omega=-omega, check_mass=True)
        elif case.startswith("WJ2-05"):
            cap = 0 if case.endswith(("zero", "disabled")) else 64 * h
            signed = (-1 if case.endswith("negative") else 1) * cap
            angle, omega = signed * h * j * (j + 1) / 2, signed * j
            impulse = (0, 0, signed if j else 0)
            require(abs(sample["impulses"][2]) <= cap + 2e-3, f"{label}: motor torque cap")
        elif case == "WJ2-06-filter":
            require(sample["contact"] == (j == 3), f"{label}: contact filter")
            status = "Disabled" if j == 3 else "Active"
        elif case.startswith("WJ2-06"):
            omega = (0, 1, 2, 2, 2, 3)[j]
            angle = (0, 1, 3, 5, 7, 10)[j] * h
            impulse = (20 * h, 0, 1) if j in (1, 2, 5) else (0, 0, 0)
            count = int(j >= 3)
            if j in (3, 4):
                destroy = case.endswith("destroy")
                status, binding = ("MissingTarget", "Missing") if destroy else ("TargetNoRigidBody", "Entity")
                diagnostic = f"Binding({status})"
                p, v = ((10 if j == 3 else 30) * h * h, 0), ((10 if j == 3 else 20) * h, 0)
        elif case == "WJ2-07-mirror":
            p = (4, 5)
            close(geometry["q_a"], (2, 8), 2e-4, label + ".q_a")
            close(geometry["q_b"], (2, 8), 2e-4, label + ".q_b")
            close(geometry["u"], (-1, 0), 2e-4, label + ".axis")
            close(sample["settings"]["local_anchor_b"], (3, -0.25), 1e-6, label + ".stored B anchor")
        elif case == "WJ2-07-missing":
            status, binding, count, diagnostic = "MissingTarget", "Missing", 1, "Binding(MissingTarget)"
            require(geometry is None, f"{label}: missing target has a guide")
            close(sample["settings"]["local_anchor_b"], (2, 0), 1e-6, label + ".stored B anchor")
        else:
            raise ValueError(f"unknown fixture {case}")
        require((sample["status"], sample["binding"], sample["b_id"], sample["active_count"]) ==
                (status, binding, B_ID, int(status == "Active")), f"{label}: binding, state or active count")
        require(sample["diagnostic_count"] == count and sample["diagnostics"] == ([diagnostic] if diagnostic else []), f"{label}: diagnostics")
        if case != "WJ2-06-filter":
            close(sample["impulses"], impulse, 2e-3, label + ".impulses")
            motion(sample["a"], label + ".a", p, v, angle, omega, not case.startswith("WJ2-07"))
    return energy


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def validate(report, root, role, commit, executable_sha, cases):
    ext = "bin" if role == "player" else "ron"
    require(report["schema"] == 1 and report["role"] == role and report["candidate_commit"] == commit, f"{role}: report identity")
    require(report["executable_sha256"] == executable_sha and report["startup_scene"] == f"assets/scenes/{STARTUP}.mscene.{ext}", f"{role}: executable or startup identity")
    tracks = report["tracks"]
    require([track["case"] for track in tracks] == list(cases), f"{role}: fixture inventory")
    energy = {}
    for track in tracks:
        name, source = track["case"], track["scene"]
        path = f"assets/scenes/{name}.mscene.{ext}"
        version = 72 if role == "editor" and name == "WJ2-07-old-ron" else VERSION
        format_name = f"MSCENE{version}" if role == "player" else "RON"
        require((source["path"], source["format"], source["schema_version"], source["sha256"]) ==
                (path, format_name, version, sha(root / path)), f"{role} {name}: archive identity")
        require(len(track["steps"]) == cases[name][0] + 1, f"{role} {name}: step count")
        energy[name] = truth(name, track["steps"])
    require(energy["WJ2-03-critical"] < 0.05 * energy["WJ2-03-zero"], f"{role}: damping energy")
    return tracks


def compare(editor, player):
    tolerances = {"dt": 1e-8, "position": 2e-4, "velocity": 2e-3, "angle": 2e-4, "omega": 2e-3, "mass": 1e-5, "inertia": 1e-5,
                  "impulses": 2e-3, "q_a": 2e-4, "q_b": 2e-4, "u": 2e-4}

    def equal(a, b, name, label):
        if isinstance(a, dict):
            require(isinstance(b, dict) and a.keys() == b.keys(), f"{label}: fields")
            for key in a:
                equal(a[key], b[key], key, f"{label}.{key}")
        elif name == "angle":
            close(math.remainder(a - b, math.tau), 0, tolerances[name], label)
        elif name in tolerances and a is not None:
            close(a, b, tolerances[name], label)
        else:
            require(a == b, f"{label}: Editor {a}, Player {b}")

    for author, cooked in zip(editor, player):
        for a, b in zip(author["steps"], cooked["steps"]):
            equal(a, b, "", f"{author['case']} F{a['step']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", type=Path, help="directory containing me-editor.exe, me-player.exe and me-cli.exe")
    parser.add_argument("--commit")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--stage-only", action="store_true")
    args = parser.parse_args()
    if not args.stage_only and (not args.candidate or not args.commit):
        parser.error("--candidate and --commit are required outside --stage-only")
    out = args.out.resolve()
    require(out.is_relative_to(ROOT / "tmp/docs-artifacts"), "write artifacts under tmp/docs-artifacts/")
    out.mkdir(parents=True, exist_ok=False)
    project, cooked = out / "author", out / "cooked"
    cases = fixtures()
    stage(project, cases)
    if args.stage_only:
        print(f"Staged {len(cases)} Wheel Joint 2D scenes at {project}")
        return 0
    bins = {role: args.candidate.resolve() / f"me-{role}.exe" for role in ("editor", "player", "cli")}
    commands = []
    environment = {**os.environ, "ME_WHEEL_JOINT_CANDIDATE": args.commit}

    def run(label, command):
        argv = list(map(str, command))
        with (out / f"{label}.log").open("w", encoding="utf-8") as log:
            result = subprocess.run(argv, cwd=ROOT, env=environment, stdout=log, stderr=subprocess.STDOUT, check=False)
        commands.append(dict(label=label, argv=argv, exit_code=result.returncode))
        require(result.returncode == 0, f"{label}: exit {result.returncode}, see {label}.log")

    def probe(role, executable, root):
        path = out / f"{role}.json"
        run(role, [executable, "--nographics", "--verify-wheel-joint-2d", path, "--wheel-joint-project", root])
        return validate(json.loads(path.read_text(encoding="utf-8")), root, role, args.commit, sha(executable), cases)

    failure = None
    try:
        editor = probe("editor", bins["editor"], project)
        run("cook", ["crew-build", "--", bins["cli"], "build", project, "--target", "windows", "--out", cooked])
        packaged = cooked / bins["player"].name
        require(sha(packaged) == sha(bins["player"]), "production Cook bundled a different Player")
        compare(editor, probe("player", packaged, cooked))
    except (OSError, ValueError, KeyError, TypeError) as error:
        failure = str(error)
    (out / "summary.json").write_text(json.dumps(dict(passed=failure is None, failure=failure, candidate=args.commit, commands=commands), indent=2), encoding="utf-8")
    print(failure or f"Wheel Joint 2D verified {len(cases)} scenes on Editor and production Cook Player")
    return int(failure is not None)


if __name__ == "__main__":
    raise SystemExit(main())

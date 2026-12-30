"""Run RJ-01–09 on one candidate, then replay RJ-UE-01–07 offscreen."""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import sys

from relative_joint_2d_fixture import LEGACY_SHA, NAME, ROOT, WITNESS, stage


H = 1 / 64
ZERO = (0, 0)
STEPS = {
    "RJ-01": 4, "RJ-02-translation": 4, "RJ-02-rotation": 1,
    "RJ-03-offset": 3, "RJ-03-wrap": 2, "RJ-03-prefab": 3,
    "RJ-04-capped": 4, "RJ-04-no-force": 4, "RJ-04-no-torque": 4, "RJ-04-half-step": 2,
    "RJ-05-disable": 5, "RJ-05-remove": 5, "RJ-05-restart": 1,
    "RJ-06-world": 2, "RJ-06-missing": 4, "RJ-06-self": 4, "RJ-06-disabled": 4,
    "RJ-06-no-body": 4, "RJ-06-inactive": 4, "RJ-07-dynamic": 2, "RJ-07-match": 2,
    "RJ-07-locked": 2, "RJ-07-eccentric": 1, "RJ-08-ron": 4, "RJ-08-bin": 4,
}
FAILURES = {
    "missing": "MissingTarget", "self": "SelfConnection", "disabled": "TargetBodyDisabled",
    "no-body": "TargetNoRigidBody", "inactive": "HostInactive",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def close(got, expected, tolerance, label, angle=False):
    if isinstance(expected, (tuple, list)):
        error = math.dist(got, expected)
    elif angle:
        error = abs(math.remainder(got - expected, 2 * math.pi))
    else:
        error = abs(got - expected)
    require(math.isfinite(error) and error <= tolerance, f"{label}: got {got}, expected {expected}")


def motion(position=ZERO, velocity=ZERO, angle=0, omega=0):
    return position, velocity, angle, omega


def truth(case, n):
    """Closed-form fixture sequences, using radians and world-space vectors."""
    family = case[:5]
    variant = case[6:]
    b = None
    if family == "RJ-01":
        a = motion((4 - 2 * 0.5**n, 2), (128 * 0.5**n, 0) if n else ZERO,
                   math.pi / 2 * (1 - 0.5**n), 32 * math.pi * 0.5**n if n else 0)
        return a, motion((3, 4))
    if family == "RJ-02":
        if variant == "translation":
            return motion((2*n*H, 4-n*H), (2, -1) if n else ZERO, math.pi/2), motion(
                (1+2*n*H, 2-n*H), (2, -1) if n else ZERO, math.pi/2)
        return motion((-2*n*H, 4-n*H), (-2, -1) if n else ZERO, math.pi/2+n*H, n), motion(
            (1, 2), ZERO, math.pi/2+n*H, n)
    if family == "RJ-03":
        if variant == "wrap":
            return motion(angle=math.radians((170, -180, -175)[n]), omega=math.radians((0, 640, 320)[n])), b
        return motion(((1, 1, 2, 2.5)[n], 2), ((0, 0, 64, 32)[n], 0), math.radians(-170)), motion(
            (4 if n < 2 else 6, 1), angle=math.pi/2)
    if family in ("RJ-04", "RJ-05"):
        h = H / 2 if variant == "half-step" else H
        if family == "RJ-05":
            speed, distance = (0, 1, 2, 2, 2, 3)[n], (0, 1, 3, 5, 7, 10)[n]
        else:
            speed, distance = n * h/H, n*(n+1)/2 * h/H
        velocity = (0.6*speed, 0.8*speed) if variant != "no-force" else ZERO
        position = (0.6*h*distance, 0.8*h*distance) if variant != "no-force" else ZERO
        return motion(position, velocity, -h*distance if variant != "no-torque" else 0,
                      -speed if variant != "no-torque" else 0), b
    if family == "RJ-06" or variant == "locked":
        k = max(0, n-2) if variant in FAILURES else n
        x = 1 - 0.5**k
        vx = 64 * 0.5**k if k else 0
        angle = 0 if variant == "locked" else -math.pi/2*x
        omega = 0 if variant == "locked" else -math.pi/2*vx
        if variant in ("disabled", "no-body", "inactive") and (n >= 3 or variant == "inactive"):
            b = motion()
        return motion((x, -x), (vx, -vx), angle, omega), b
    if family == "RJ-07":
        if variant == "eccentric":
            return (motion((10*H/7, 1), (10/7, 0), -3*H/7, -3/7),
                    motion((4*H/7, 0), (4/7, 0), -3*H/7, -3/7)) if n else (motion((0, 1), (2, 0)), motion())
        k = n if variant == "dynamic" else 0
        distance = 1-0.5**k
        speed = 64*0.5**k if k else 0
        return motion((distance, 0), (speed, 0), math.pi/4*distance, math.pi/4*speed), motion(
            (2-distance, 0), (-speed, 0), math.pi/2-math.pi/4*distance, -math.pi/4*speed)
    return motion((n*H, 0), (1, 0)), b


def joint_truth(case, n):
    family, variant = case[:5], case[6:]
    if family == "RJ-08" or (variant == "remove" and n in (3, 4)):
        return None, "Absent", 0
    settings = dict(enabled=True, connected_body="World", auto_configure_offset=False,
                    linear_offset=(0, 0), angular_offset_deg=0, correction_factor=0.5,
                    max_force=1000000, max_torque=1000000, collide_connected=False)
    target = 102 if variant == "prefab" else 2
    status = "World"
    count = 0
    if family in ("RJ-01", "RJ-02") or variant in ("offset", "prefab", "dynamic", "match", "eccentric"):
        settings["connected_body"] = {"entity": target}
        status = "Entity"
    if family == "RJ-01":
        settings.update(linear_offset=(1, -2), angular_offset_deg=90)
    elif family == "RJ-02":
        settings.update(linear_offset=(2, 1))
    elif variant in ("offset", "prefab"):
        settings.update(auto_configure_offset=True, linear_offset=(1, 3), angular_offset_deg=100)
    elif variant == "wrap":
        settings.update(angular_offset_deg=-170)
    elif family in ("RJ-04", "RJ-05"):
        settings.update(linear_offset=(6, 8), angular_offset_deg=-90, correction_factor=1,
                        max_force=0 if variant == "no-force" else 96, max_torque=0 if variant == "no-torque" else 64)
        if variant == "disable" and n in (3, 4):
            settings["enabled"], status = False, "Disabled"
    elif family == "RJ-06" or variant == "locked":
        settings.update(linear_offset=(1, -1), angular_offset_deg=-90)
        if variant in FAILURES:
            count = 1
            if n < 3:
                status = FAILURES[variant]
                settings["connected_body"] = {"missing": 99} if variant == "missing" else {"entity": 1 if variant == "self" else 2}
            elif variant not in ("missing", "self"):
                status = "Entity"
                settings["connected_body"] = {"entity": 2}
    elif variant in ("match", "eccentric"):
        settings["correction_factor"] = 0
        if variant == "eccentric":
            settings["linear_offset"] = (0, 1)
    return settings, status, count


def validate_body(body, expected, stable, label):
    require(isinstance(body, dict) and body["stable_id"] == stable, f"{label}: missing body {stable}")
    for key, value, tolerance in zip(("position", "velocity", "angle", "omega"), expected, (2e-5, 2e-4, 2e-5, 2e-4)):
        close(body[key], value, tolerance, f"{label} {key}", angle=key == "angle")


def validate_steps(case, samples):
    require(len(samples) == STEPS[case] + 1, f"{case}: missing or extra sample")
    h = H/2 if case.endswith("half-step") else H
    a_id = 81 if case.startswith("RJ-08") else 101 if case.endswith("prefab") else 1
    b_id = None if a_id == 81 else 102 if a_id == 101 else 2
    for n, sample in enumerate(samples):
        label = f"{case} F{n}"
        require((sample["step"], sample["a_id"], sample["b_id"]) == (n, a_id, b_id), f"{label}: wrong step or stable ID")
        close(sample["dt"], h, 1e-8, label)
        a, b = truth(case, n)
        if not (case == "RJ-06-inactive" and n < 3 and sample["a"] is None):
            validate_body(sample["a"], a, a_id, label + " A")
            close(sample["a"]["mass"], 1 if a_id == 81 else 1.5, 1e-5, label + " A mass")
        if b is not None:
            validate_body(sample["b"], b, b_id, label + " B")
            if case in ("RJ-07-dynamic", "RJ-07-match", "RJ-07-eccentric"):
                close(sample["b"]["mass"], 1.5, 1e-5, label + " B mass")
                close(sample["b"]["inertia"], 1, 1e-5, label + " B inertia")
        settings, status, count = joint_truth(case, n)
        require(sample["status"] == status and sample["diagnostic_count"] == count, f"{label}: wrong status or diagnostic count")
        require(sample["diagnostics"] == ([f"Binding({status})"] if status in FAILURES.values() else []), f"{label}: wrong diagnostics")
        if settings:
            settings["linear_offset"] = list(settings["linear_offset"])
        require(sample["settings"] == settings and sample["joint_count"] == int(settings is not None),
                f"{label}: expected settings {settings}, got {sample['settings']}")
        if settings and sample["a"] is not None:
            close(sample["a"]["inertia"], 1, 1e-5, label + " A inertia")
        require(sample["solid_contacts"] == 0, f"{label}: unexpected solid contact")
        if case == "RJ-06-world":
            require(sample["physics_bodies"] == 1, f"{label}: world binding created a hidden body")
        impulse, angular = ZERO, 0
        if n and settings and status in ("World", "Entity"):
            previous, _ = truth(case, n-1)
            impulse = tuple(1.5 * (value - old) for value, old in zip(a[1], previous[1]))
            angular = a[3] - previous[3]
        close(sample["linear_impulse"], impulse, 3e-4, label + " J")
        close(sample["angular_impulse"], angular, 3e-4, label + " L")
        if settings:
            require(math.hypot(*sample["linear_impulse"]) <= settings["max_force"]*h + 3e-4, f"{label}: force budget")
            require(abs(sample["angular_impulse"]) <= settings["max_torque"]*h + 3e-4, f"{label}: torque budget")


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def load_report(path):
    def reject(value):
        raise ValueError(f"non-finite JSON constant {value}")
    return json.loads(path.read_text(encoding="utf-8"), parse_constant=reject)


def validate_report(report, project, role, sha_exe, commit):
    ext = "bin" if role == "player" else "ron"
    require(report["schema"] == 1 and report["role"] == role and report["candidate_commit"] == commit
            and report["executable_sha256"] == sha_exe, f"{role}: report identity mismatch")
    require(report["startup_scene"] == f"assets/scenes/RJ-01.mscene.{ext}", f"{role}: wrong startup")
    tracks = report["tracks"]
    require([track["case"] for track in tracks] == list(STEPS), f"{role}: missing, repeated or out-of-order cases")
    originals = report["legacy_sources"]
    require(len(originals) == (2 if role == "editor" else 0), f"{role}: missing or unexpected legacy provenance")
    for record, kind in zip(originals, ("ron", "bin")):
        path = f"assets/witness/{NAME}.{kind}"
        require(record == dict(path=path, format="RON" if kind == "ron" else "MSCENE69", schema_version=69,
                               sha256=sha(project / path)) and record["sha256"] == LEGACY_SHA[kind], f"RJ-08: wrong original {kind}")
    for track in tracks:
        case = track["case"]
        name = "RJ-05-disable" if case == "RJ-05-restart" else case
        path = f"assets/scenes/{name}.mscene.{ext}"
        provenance = track["scene"]
        require(provenance["path"] == path and provenance["sha256"] == sha(project/path), f"{role} {case}: source mismatch")
        if ext == "bin":
            with (project/path).open("rb") as stream:
                magic = stream.read(8).decode("ascii")
            version = provenance["schema_version"]
            expected_magic = f"MSCENE{version:02}" if version < 100 else f"MSCEN{version:03}"
            require(provenance["format"] == magic and magic == expected_magic and version > 69, f"{case}: expected current Cook binary")
        else:
            require(provenance["format"] == "RON", f"{case}: expected author RON")
            if case.startswith("RJ-08"):
                require(provenance["schema_version"] > 69, f"{case}: Editor did not resave the legacy archive")
        validate_steps(case, track["steps"])
    return tracks


def compare(editor, player):
    for left, right in zip(editor, player):
        for a, b in zip(left["steps"], right["steps"]):
            label = f"RJ-09 {left['case']} F{a['step']}"
            for key in a:
                if key in ("a", "b") and a[key] is not None:
                    validate_body(b[key], tuple(a[key][name] for name in ("position", "velocity", "angle", "omega")),
                                  a[key]["stable_id"], label)
                    for prop in ("mass", "inertia"):
                        if a[key][prop] is not None:
                            close(b[key][prop], a[key][prop], 1e-5, f"{label} {prop}")
                elif key in ("linear_impulse", "angular_impulse", "dt"):
                    close(b[key], a[key], 1e-8 if key == "dt" else 3e-4, f"{label} {key}")
                else:
                    require(a[key] == b[key], f"{label}: different {key}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", type=Path)
    parser.add_argument("--commit")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--stage-only", action="store_true")
    parser.add_argument("--legacy-fixtures", type=Path, default=WITNESS, help="directory containing the two original RJ-08 witnesses")
    args = parser.parse_args()
    if not args.stage_only and (args.candidate is None or not args.commit):
        parser.error("--candidate and --commit are required for candidate verification")
    out = args.out.resolve()
    require(out.is_relative_to(ROOT / "tmp/docs-artifacts"), "write reports under tmp/docs-artifacts/")
    out.mkdir(parents=True, exist_ok=False)
    project, cooked = out / "author", out / "cooked"
    stage(project, args.legacy_fixtures)
    if args.stage_only:
        print(f"Staged Relative Joint 2D fixture at {project}")
        return
    bins = {name: args.candidate.resolve() / f"me-{name}.exe" for name in ("editor", "player", "cli")}
    fingerprints = {name: sha(path) for name, path in bins.items()}
    commands = []
    environment = {**os.environ, "ME_RELATIVE_JOINT_CANDIDATE": args.commit}

    def run(label, command, expected_failure=False):
        command = list(map(str, command))
        with (out / f"{label}.log").open("w", encoding="utf-8") as log:
            result = subprocess.run(command, cwd=ROOT, env=environment, stdout=log, stderr=subprocess.STDOUT, check=False)
        commands.append(dict(label=label, argv=command, exit_code=result.returncode))
        require((result.returncode != 0) == expected_failure, f"{label}: exit {result.returncode}, see {label}.log")

    flag = "--verify-relative-joint-2d"

    def probe(role, root, label, option=flag, **kwargs):
        path = out / f"{label}.json"
        run(label, [bins[role], "--nographics", option, path, "--relative-joint-project", root], **kwargs)
        return path

    failures = []
    try:
        editor = validate_report(load_report(probe("editor", project, "editor")), project, "editor", fingerprints["editor"], args.commit)
        run("cook", ["crew-build", "--", bins["cli"], "build", project, "--target", "windows", "--out", cooked])
        packaged_player = cooked / bins["player"].name
        require(sha(packaged_player) == fingerprints["player"], "production Cook bundled a different Player")
        bins["player"] = packaged_player
        player = validate_report(load_report(probe("player", cooked, "player")), cooked, "player", fingerprints["player"], args.commit)
        compare(editor, player)
        startup = cooked / "assets/scenes/RJ-01.mscene.bin"
        ron = startup.with_suffix(".ron")
        require(ron.is_file(), "Cook did not stage the same-name RON for the no-fallback witness")
        backup = out / "RJ-01.original.mscene.bin"
        startup.rename(backup)
        try:
            probe("player", cooked, "player-missing-binary", expected_failure=True)
            require("RJ-01.mscene.bin" in (out / "player-missing-binary.log").read_text(encoding="utf-8", errors="replace"),
                    "Player failure did not name the absent startup binary")
            require(not (out / "player-missing-binary.json").exists(), "Player wrote a report without the startup binary")
        finally:
            backup.rename(startup)
    except (OSError, ValueError, KeyError, TypeError) as error:
        failures.append(str(error))
    try:
        ui = load_report(probe("editor", project, "editor-ui", "--verify-relative-joint-2d-ui"))
        expected = {(width, f"RJ-UE-{case:02}") for width in (360, 200) for case in range(1, 8)}
        actual = [(row["width"], row["case"]) for row in ui["cases"] if row["passed"]]
        require(len(actual) == len(expected) and set(actual) == expected and ui["candidate_commit"] == args.commit
                and ui["executable_sha256"] == fingerprints["editor"], "missing, failed or mismatched UI evidence")
    except (OSError, ValueError, KeyError, TypeError) as error:
        failures.append(str(error))
    finally:
        (out / "commands.json").write_text(json.dumps({"commands": commands, "candidate_commit": args.commit,
            "executable_sha256": fingerprints}, ensure_ascii=False, indent=2), encoding="utf-8")
    require(not failures, "\n".join(failures))
    print(f"RJ-01–09 and RJ-UE-01–07 replay checks passed. Reports: {out}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"Relative Joint 2D verification failed: {error}", file=sys.stderr)
        sys.exit(1)

#!/usr/bin/env python3
"""Exercise the composite acceptance CLI with small, synthetic native receipts."""
from contextlib import redirect_stdout
from copy import deepcopy
import importlib.util
import io
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


SCRIPT = Path(__file__).with_name("verify-composite-collider-2d.py")
SPEC = importlib.util.spec_from_file_location("verify_composite", SCRIPT)
DRIVER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(DRIVER)
FILTER = {"layer_mask": 0xffffffff, "exclude_entity": None, "include_sensors": False, "include_solids": True}


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data), encoding="utf-8")


def case(id_, steps, **fields):
    return {"id": id_, "passed": True, "error": None, "steps": steps, **fields}


def receipt(cases, **fields):
    return {"schema_version": 1, "passed": len(cases), "failed": 0, "exit_code": 0, "cases": cases, **fields}


def ring(island=0, hole=False, vertices=None):
    return {"island": island, "hole": hole, "vertices": vertices or [[0.0, -1.0], [4.0, -1.0], [4.0, 0.0], [0.0, 0.0]]}


def group(id_=100, area=4.0, generation=1, rings=None, issue=None):
    publication = None if area is None else {"area": float(area), "generation": generation, "rings": rings or [ring()],
                                            "handles": [{"index": id_, "generation": 0, "owner_stable_id": id_}]}
    return {"stable_id": id_, "generation": generation if publication else None, "publication": 1,
            "area": publication["area"] if publication else None, "issue": {"kind": issue} if issue else None,
            "rings": [{"is_hole": item["hole"], "island": item["island"], "vertices": item["vertices"]} for item in publication["rings"]] if publication else [],
            "handles": publication["handles"] if publication else []}


def member(id_, owner=100, missing=False):
    return {"stable_id": id_, "binding": {"kind": "Missing" if missing else "Entity", "stable_id": owner},
            "status": "Fallback" if missing else "Consumed", "group_stable_id": None if missing else owner,
            "issue": {"kind": "MissingGroup", "stable_id": owner} if missing else None, "independent_registered": missing}


def body(x, y):
    return {"stable_id": 200, "registered": True, "position": [float(x), float(y)], "linear_velocity": [1.0, 0.0],
            "angle": 0.0, "angular_velocity": 0.0, "mass": 1.0}


def point(owners, **options):
    return {"point": [0.0, 0.0], "filter": FILTER | options, "hits": owners}


def ray(toi=None, xy=None, normal=None, max_toi=6.0):
    hit = None if toi is None else {"stable_id": 100, "toi": float(toi), "point": list(map(float, xy)), "normal": list(map(float, normal)), "is_sensor": False}
    return {"origin": [0.0, 0.0], "direction": [1.0, 0.0], "solid": True, "max_toi": max_toi, "filter": FILTER.copy(), "hits": [hit] if hit else []}


def sample(variant, label, step, **data):
    return {"variant": variant, "label": label, "fixed_step": step, "fixed_dt": 1 / 60, "groups": [group()], "members": [],
            "bodies": [], "rays": [], "points": [], "contacts": [], "events": {"collisions": [], "triggers": []}, "observations": {}, **data}


def trigger(row, *pairs):
    row["events"]["triggers"] = [{"kind": kind, "sensor": 200, "other": owner} for kind, owner in pairs]


def runtime_cases():
    seam = [sample("co01-seam", "initial publication", 0, bodies=[body(0.25, 0.15)], members=[member(101), member(102)])]
    seam[0]["observations"]["source seam"] = {"x": 2.0, "boundary_contains_shared_edge": False}
    for step in range(1, 211):
        row = sample("co01-seam", "slide", step, bodies=[body(0.25 + step / 60, 0.15)], members=[member(101), member(102)])
        if step == 105:
            row["contacts"] = [{"a": 100, "b": 200, "point": [2.0, 0.0], "normal_a_to_b": [0.0, 1.0], "separation": 0.0}]
        if step == 1:
            row["events"]["collisions"] = [{"kind": "Enter", "a": 100, "b": 200, "point": [0.25, 0.0], "normal_a_to_b": [0.0, 1.0]}]
        seam.append(row)
    seam[-1]["observations"]["slide summary"] = {"final_x": 3.75, "collision_enters": 1, "seam_support_contacts": 1}

    overlaps = []
    for variant in ("co02-both", "co02-group-denies", "co02-sensor-denies"):
        point_rows = [point([100]), point([100], layer_mask=8), point([100], exclude_entity=101), point([100], exclude_entity=102),
                      point([], layer_mask=4), point([], exclude_entity=100)]
        overlaps.append(sample(variant, "filter and ownership", 0, groups=[group(area=5)], members=[member(101), member(102)], points=point_rows,
                               rays=[ray(1, [0, 0.5], [-1, 0]) for _ in range(4)] + [ray(), ray(), ray(4, [5, 0.5], [1, 0]), ray(0, [1, 0.5], [-1, 0])]))
        for step in range(1, 23):
            x = -1 if step == 1 else (step - 1) / 4 if step <= 20 else 6
            row = sample(variant, "sensor transit", step, bodies=[body(x, 0.5)])
            if variant == "co02-both" and step in (2, 21):
                trigger(row, ("Enter" if step == 2 else "Exit", 100))
            overlaps.append(row)

    concave = []
    for variant in sorted(DRIVER.CONCAVE):
        mirror = variant.endswith("-mirror")
        ids = [101, 102, 103] if variant == "co03-boxes" else [101]
        for step in (0, 1):
            concave.append(sample(variant, "concave queries", step, groups=[group(area=10)], members=[member(id_) for id_ in ids],
                                  points=[point([]), point([100])], rays=[ray(max_toi=3.9), ray(4, [8 if mirror else 2, 1], [0, 1]),
                                                                        ray(1, [9.5 if mirror else 0.5, 4], [0, 1])]))

    holes = []
    for step, label in enumerate(("hole-f0", "hole-center", "hole-wall-enter", "hole-wall-hold")):
        row = sample("co04-hole", label, step, groups=[group(area=12, rings=[ring(), ring(hole=True)])],
                     members=[member(id_) for id_ in range(101, 105)], points=[point([]), point([100])],
                     rays=[ray(1, [3, 2], [-1, 0]), ray(0.5, [1, 2], [1, 0])])
        if step == 2:
            trigger(row, ("Enter", 100))
        holes.append(row)
    islands = [sample("co05-islands", label, i, groups=[group(area=2, rings=[ring(), ring(1)])], members=[member(101), member(102)], **data)
               for i, (label, data) in enumerate((("separated-f0", {"points": [point([100]), point([100])], "rays": [ray(1, [0, 0.5], [-1, 0]), ray()]}),
                                                  ("point-touch", {"points": [point([100]), point([]), point([])],
                                                                   "observations": {"rings-at-touch": {"fixed_step": 1, "ring_count": 2}}})))]
    axial_rays = [ray(1, [x + a * rx, b * ry], [a, b]) for x, rx, ry in ((0, 0.5, 0.5), (4, 1.25, 0.5), (8, 0.5, 1.25))
                  for a, b in ([1, 0], [-1, 0], [0, 1], [0, -1])]
    curves = [{"source_id": id_, "island": i, "vertices": 16, "max_vertex_error": 0.0, "min_inset": 0.0, "max_inset": 0.0009}
              for i, id_ in enumerate((101, 102, 103))]
    islands.append(sample("co05-curves", "curves-f0", 0, groups=[group(area=4, rings=[ring(i) for i in range(3)])], members=[member(i) for i in range(101, 104)],
                          rays=axial_rays, observations={"curve-errors": {"fixed_step": 0, "curves": curves}}))

    changes = {name: [sample(name, label, i) for i, label in enumerate(labels)] for name, labels in DRIVER.TRANSITIONS.items()}
    move, overlap, fallback = (changes[key] for key in ("co06-move", "co06-overlap", "co06-fallback"))
    for row in move:
        row["groups"] = [group(area=5), group(300, area=1)]
    move[2]["groups"][0] = group(area=6, generation=2, rings=[ring(), ring(1)])
    overlap[2].update(groups=[group(area=3)], members=[member(102)])
    fallback[6].update(groups=[group(area=3, generation=2)], members=[member(102)])
    for row, reason in ((overlap[3], "Empty"), (fallback[2], "DisabledGroup"), (fallback[4], "BuildFailed"), (fallback[7], None)):
        row["groups"] = [group(area=None, issue=reason)]
    fallback[7]["members"] = [member(102, missing=True)]
    for row, owners in ((move[2], [[], [100], [100]]), (overlap[2], [[100]]), (overlap[3], [[102]]),
                        (fallback[2], [[102], []]), (fallback[3], [[100], []]), (fallback[4], [[102], [103]]),
                        (fallback[6], [[100], []]), (fallback[7], [[102], []])):
        row["points"] = [point(ids) for ids in owners]
    for row in (move[1], overlap[1], fallback[1]):
        trigger(row, ("Enter", 100))
    trigger(move[2], ("Exit", 100))
    for row in (overlap[3], fallback[2], fallback[4], fallback[7]):
        trigger(row, ("Enter", 102), ("Exit", 100))
    for row in (fallback[3], fallback[6]):
        trigger(row, ("Enter", 100), ("Exit", 102))
    observations = []
    for row, retired, retained, counts in (
        (move[2], [100], [300], {101: 0, 102: 0}), (overlap[2], [100], [], {102: 0}), (overlap[3], [100], [], {100: 0, 102: 1}),
        (fallback[2], [100], [], {100: 0, 102: 1}), (fallback[3], [102], [], {102: 0}), (fallback[4], [100], [], {100: 0, 102: 1, 103: 1}),
        (fallback[5], [], [102], {}), (fallback[6], [102, 103], [], {102: 0}), (fallback[7], [100], [], {100: 0, 102: 1}),
    ):
        for owner, keep in [(id_, False) for id_ in retired] + [(id_, True) for id_ in retained]:
            observations.append({"label": "handle-transition", "variant": row["variant"], "value": {
                "owner_id": owner, "fixed_step": row["fixed_step"], "expected": "Retained" if keep else "Retired", "previous_count": 1, "current_count": int(keep),
                "previous_live_in_rapier": int(keep), "previous_reverse_resolves": int(keep), "same_handles": keep}})
        if counts:
            observations.append({"label": "handle-counts", "variant": row["variant"], "value": {
                "fixed_step": row["fixed_step"], "owners": [{"owner_id": id_, "actual": n, "expected": n, "valid": True} for id_, n in counts.items()]}})
    suites = (seam, overlaps, concave, holes, islands, move + overlap + fallback)
    return [case(f"CO-{i:02}", rows, observations=observations if i == 6 else []) for i, rows in enumerate(suites, 1)]


LEGACY_IDS = [11, 12, 13, 14, 16, 16, 16]
LEGACY_PROFILE = {"f0_rays": [{"owner": id_, "toi": toi, "point": [x, 3.0 - toi], "normal": [0.0, 1.0]}
                              for id_, x, toi in zip(LEGACY_IDS, (0.0, 4.0, 8.0, 12.0, 16.5, 32.5, 19.5), (2.5, 2.5, 2.5, 2.0, 2.0, 2.0, 2.0))],
                  "trigger_trace": [{"fixed_step": 2 * i + step, "kind": tag, "sensor": 17, "other": id_}
                                    for i, id_ in enumerate(LEGACY_IDS) for step, tag in ((1, "Enter"), (2, "Exit"))],
                  "tilemap_update": {"removed": [0, 0], "retired": True, "retained": True, "unaffected": [1, 0]}}
SLOTS = {"checkpoint": "tilemap-unchanged-slots", "source": 16, "group": 18, "kept_chunks": [[0, 0], [1, 0]],
         "retired_primitive_handle": True, "primitive_owner": [18], "tile_owner": [16]}
TILE_EVENTS = {"checkpoint": "tilemap-trigger-identity", "events": [
    {"fixed_step": 1, "point": [16.5, 0.5], "events": [["Enter", 17, 16]]}, {"fixed_step": 2, "point": [19.5, 0.5], "events": [["Enter", 17, 18], ["Exit", 17, 16]]},
    {"fixed_step": 3, "point": [16.5, 0.5], "events": [["Enter", 17, 16], ["Exit", 17, 18]]}]}
AUTHOR_BYTES = {"ron": b'(name:"raw editor save")\r\n', "bin": b"MSCENE44\0\xffraw editor binary"}


def shared_archive_cases(project):
    assets = project / "assets"
    for name, source in DRIVER.ASSETS.items():
        (assets / name).write_bytes(source.read_bytes())
    return [case("CO-07.legacy", [{"checkpoint": "legacy-fixed-steps", "file": str(assets / f"legacy41.mscene.{kind}"), "observations": LEGACY_PROFILE}
                                  for kind in ("ron", "bin")], requirement="CO-07"),
            case("CO-07.tilemap-slot", [SLOTS, TILE_EVENTS], requirement="CO-07")]


def author_member(id_, target):
    return {"stable_id": id_, "binding": None if target is None else {"Entity" if target > 0 else "Missing": abs(target)},
            "status": "Consumed" if target and target > 0 else None, "published_group": target if target and target > 0 else None}


def editor_author(directory, binary):
    project = directory / "project"
    (project / "assets").mkdir(parents=True)
    cases = shared_archive_cases(project)
    png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR" + struct.pack(">II", 880, 640)
    cases[1]["steps"].insert(1, {"checkpoint": "14-tilemap-independent-slot", "frame": "14-tilemap-independent-slot.png"})
    (directory / "14-tilemap-independent-slot.png").write_bytes(png)
    (project / "author-source.mscene.ron").write_bytes(b"original author fixture")
    for kind, name in DRIVER.ARCHIVE_NAMES.items():
        (project / "assets" / name).write_bytes(AUTHOR_BYTES[kind])
    steps = [{"input": "pointer", "control": control, "hit": control, "history_before": before, "history_after": after}
             for control, before, after in (("P2CompositeApply", [2, 0], [3, 0]), ("P2CompositeApply", [3, 0], [3, 0]),
                                            ("P2CompositeApply", [3, 0], [4, 0]), ("P2CompositeClearGroup", [4, 0], [5, 0]))]
    steps.extend({"input": "key", "key": key} for key in ("Escape", "Delete", "KeyP", "KeyS", "KeyY", "KeyZ"))
    steps.extend({"probe": "read-only-center", "control": control, "hit": None}
                 for control in ("P2CompositeSelectMembers", "P2CompositeChangeGroup", "P2CompositeClearGroup"))
    steps.extend({"probe": "inspector-hit", "control": control, "clip": [0, 0, 100, 24], "rect": [0, 0, 100, 24],
                  "center": [50, 12], "center_hit": control, "outside_hit": None, "icon": None, "icon_hit": None}
                 for control in ("P2CompositeSelectMembers", "P2CompositeLocateMember_104", "P2CompositeLocateGroup", "P2CompositeChangeGroup", "P2CompositeClearGroup"))
    for name, (history, a, b) in DRIVER.AUTHOR_STATES.items():
        playing = name in ("07-play-read-only", "08-paused-runtime-geometry")
        paused = name == "08-paused-runtime-geometry"
        ids = [101, 102, 999] if name.startswith(("12", "13")) else [101, 102]
        groups = [{"stable_id": id_, "exists": id_ != 101 or a != -101, "issue": None,
                   "publication": {"generation": 1, "area": float(2 * (a, b).count(id_)), "rings": [ring()]} if id_ in (a, b) else None} for id_ in ids]
        if name.startswith("13"):
            steps.extend({"probe": "point", "point": [x, 0.0], "owners": [owner], "fixed_step": 0} for x, owner in ((0.5, 103), (3.5, 102)))
        frame = f"{name}.png"
        (directory / frame).write_bytes(png)
        steps.append({"checkpoint": name, "frame": frame, "history": history, "groups": groups, "members": [author_member(103, a), author_member(104, b)],
                      "playing": playing, "paused": paused, "fixed_step": int(paused), "editor_play_steps": int(paused),
                      "inspector": [0, 0, 200, 640], "nodes": [], "scroll": 0, "scene_strokes": {}, "selected": 103, "frame_sequence": len(steps)})
    cases.insert(0, case("CO-UE-03", steps, requirement="CO-07"))
    hashes = [{"path": str(path), "sha256": DRIVER.fingerprint(path)} for path in project.rglob("*") if path.is_file()]
    write(directory / "editor-author-receipt.json", receipt(cases, viewport=[880, 640], inspector_width=200, setup_error=None, capture=True,
          debug_assertions=False, fixture_sha256=hashes, executable={"path": str(binary), "sha256": DRIVER.fingerprint(binary)}))


def player_archive(directory, sources, corrupt=False):
    project = directory / "archive-project"
    (project / "assets").mkdir(parents=True)
    cases = shared_archive_cases(project)
    profiles = []
    for kind, path in sources.items():
        assert path.read_bytes() == AUTHOR_BYTES[kind]
        (project / "assets" / f"author-saved.mscene.{kind}").write_bytes(path.read_bytes() + (b"!" if corrupt and kind == "bin" else b""))
        a, b = author_member(103, -101), author_member(104, 102)
        a["status"] = "Fallback"
        profiles.append({"checkpoint": f"13-reopened-{kind}", "file": str(path), "observations": {
            "fixed_step": 0, "members": [a, b], "missing_group": 101, "same_name_replacement": 999,
            "union": {"stable_id": 102, "area": 2.0, "rings": [ring()]},
            "queries": [{"point": [x, 0.0], "owners": [owner], "ray": {"owner": owner, "toi": 2.5, "point": [x, 0.5], "normal": [0.0, 1.0]}}
                        for x, owner in ((0.5, 103), (3.5, 102))]}})
    cases.insert(0, case("CO-07.saved", profiles))
    write(directory / "player-archive-receipt.json", {"schema_version": 1, "host": "player", "exit_code": 0, "cases": cases})


def editor_scene(directory, binary, tamper=False):
    scene = directory / "scene"
    assets = scene / "project" / "assets"
    assets.mkdir(parents=True)
    fixtures, cases = {}, []
    for id_, labels in DRIVER.SCENE_FRAMES.items():
        narrow = id_ == "CO-06.fallback"
        size = [880, 640] if narrow else [1280, 720]
        png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR" + struct.pack(">II", *size)
        frames = []
        for label in sorted(labels):
            fixture = "co06-fallback" if label.startswith("co06-") else label.removesuffix("-zoom-gray")
            if fixture in {"co05-separated", "co05-point-touch"}:
                fixture = "co05-islands"
            path = assets / f"{fixture}.mscene.ron"
            path.write_text(fixture, encoding="utf-8")
            fixtures[fixture] = {"path": path.relative_to(scene).as_posix(), "sha256": DRIVER.fingerprint(path)}
            image = scene / f"{label}.png"
            image.write_bytes(png)
            frames.append({"id": label, "fixture": fixture, "passed": True, "frame": image.relative_to(directory).as_posix(), "viewport": size,
                           "grayscale": label.endswith("-zoom-gray"), "inspector_rect": [0, 0, 200 if narrow else 320, 560],
                           "frame_sha256": DRIVER.fingerprint(image)})
            if tamper and label == "co06-recovered":
                image.write_bytes(png + b"tampered")
        cases.append({"id": id_, "passed": True, "error": None, "frames": frames})
    write(directory / "editor-scene-receipt.json", receipt(cases, host="editor", debug_assertions=False, capture=True, setup_error=None,
          executable={"path": str(binary), "sha256": DRIVER.fingerprint(binary)}, fixture_sha256=fixtures))


class Acceptance(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        DRIVER.PROOF.mkdir(parents=True, exist_ok=True)
        cls.cases = runtime_cases()
        cls.revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=DRIVER.ROOT, text=True).strip()

    def cli(self, scenario="success"):
        with tempfile.TemporaryDirectory(prefix="driver-test-", dir=DRIVER.PROOF) as scratch:
            base = Path(scratch)
            binaries = {host: base / f"{host}.exe" for host in ("editor", "player")}
            for host, path in binaries.items():
                path.write_bytes(host.encode())
            identity = {"commit": self.revision}
            write(base / "candidate.json", {"source": identity, "source_after": identity, "profile": "release", "target": "x86_64-pc-windows-msvc",
                  "build_exit": 0, "configuration": {}, "build_argv": ["synthetic"],
                  "artifacts": {f"me-{host}": {"sha256": DRIVER.fingerprint(binary)} for host, binary in binaries.items()}})
            launched = []

            def fake_run(host, argv, root, jobs):
                launched.append(host)
                binary, headless, flag, output, *options = argv
                directory = DRIVER.ROOT / output
                self.assertEqual((headless, flag), ("--nographics", "--verify-composite-collider-2d"))
                if host == "editor":
                    self.assertEqual(options, ["--composite-collider-capture"])
                    editor_author(directory, binary)
                    editor_scene(directory, binary, scenario == "scene-frame-bytes")
                else:
                    self.assertEqual(launched, ["editor", "player"])
                    self.assertEqual([options[0], options[2]], ["--composite-collider-saved-ron", "--composite-collider-saved-bin"])
                    player_archive(directory, {"ron": DRIVER.ROOT / options[1], "bin": DRIVER.ROOT / options[3]}, scenario == "wrong-bytes")
                project = directory / "co-runtime" / "runtime-project"
                (project / "assets").mkdir(parents=True)
                cases = deepcopy(self.cases)
                if host == "player":
                    if scenario in ("success", "wrong-normal"):
                        first_enter = cases[0]["steps"][1]["events"]["collisions"][0]
                        first_enter.update(a=200, b=100, normal_a_to_b=[0.0, -1.0])
                        contact = cases[0]["steps"][105]["contacts"][0]
                        contact.update(a=200, b=100, normal_a_to_b=[0.0, -1.0 if scenario == "success" else 1.0])
                    if scenario == "missing-case": cases.pop()
                    if scenario == "missing-f0": cases[0]["steps"].pop(0)
                    if scenario == "short-slide": cases[0]["steps"].pop(17)
                    if scenario == "missing-evidence": del cases[0]["steps"][1]["bodies"][0]["mass"]
                    if scenario == "host-drift": cases[0]["steps"][15]["bodies"][0]["angle"] = 0.5
                if scenario == "truth-drift":
                    cases[0]["steps"][15]["bodies"][0]["position"][1] = 0.3
                if scenario == "retirement-missing":
                    cases[-1]["observations"].pop(0)
                for observation in cases[-1]["observations"]:
                    value = observation["value"]
                    observation["label"] += f"-f{value['fixed_step']}"
                    if "owner_id" in value:
                        observation["label"] += f"-{value['owner_id']}"
                for runtime in cases:
                    inputs = []
                    for variant in sorted({row["variant"] for row in runtime["steps"]}):
                        path = project / "assets" / f"{variant}.mscene.ron"
                        path.write_text(variant, encoding="utf-8")
                        inputs.append(str(path))
                    runtime["inputs"] = inputs
                write(project.parent / f"{host}-runtime-receipt.json", receipt(cases, host=host, debug_assertions=False, setup_error=None,
                      project=str(project), repro={"executable": str(binary), "args": list(map(str, argv[1:]))}))
                exit_code = 7 if scenario == "process-failed" and host == "player" else 0
                log = f"{host}.log"
                (root / log).write_text(f"exit {exit_code}", encoding="utf-8")
                jobs[host] = {"exit": exit_code, "argv": list(map(str, argv)), "error": None, "log": log}
                return exit_code == 0

            stdin = [str(SCRIPT), "--editor", str(binaries["editor"]), "--player", str(binaries["player"]), "--output", str(base), "--capture"]
            # Synthetic binaries have no Cargo build inputs to freeze.
            with patch.object(DRIVER, "BUILD_INPUTS", ("Cargo.toml",)), patch.object(DRIVER, "run", fake_run), patch.object(sys, "argv", stdin), redirect_stdout(io.StringIO()):
                code = DRIVER.main()
            summary, = base.glob("run-*/receipt.json")
            return code, json.loads(summary.read_text(encoding="utf-8"))

    def test_passes_and_fingerprints_original_bytes(self):
        code, report = self.cli()
        self.assertEqual(code, 0, report.get("checks"))
        self.assertEqual(len(report["checks"]["runtime_parity"]["cases"]), 6)
        self.assertEqual(report["checks"]["editor_scene"]["frames"], 22)
        self.assertEqual(len(report["artifacts"]["editor/project/assets/author.mscene.ron"]), 64)
        self.assertEqual(report["artifacts"]["editor/project/assets/author.mscene.ron"], report["artifacts"]["player/archive-project/assets/author-saved.mscene.ron"])

    def test_rejects_mismatched_scene_frame_bytes(self):
        code, report = self.cli("scene-frame-bytes")
        self.assertEqual(code, 1)
        self.assertIn("co06-recovered: original PNG SHA-256", report["checks"]["editor_scene"]["error"])

    def test_runtime_layouts_project_to_equal_stable_observations(self):
        flat = sample("co01-seam", "slide", 1, members=[member(101)])
        nested = deepcopy(flat)
        nested["publication_sequence"] = 7
        nested["groups"] = [{"stable_id": 100, "exists": True, "issue": None,
                             "publication": {"area": 4.0, "generation": 1, "rings": [ring()],
                                             "handles": [{"index": 77, "generation": 4, "owner_stable_id": 100}]}}]
        nested["members"] = [{"stable_id": 101, "binding": {"Entity": 100}, "status": "Consumed", "published_group": 100,
                              "issue": None, "independent_registered": False}]
        self.assertEqual(DRIVER.project_sample(flat, "flat"), DRIVER.project_sample(nested, "nested"))

    def test_rejects_missing_runtime_evidence_and_truth_deviation(self):
        for scenario, error in (("missing-case", "cases missing"), ("missing-f0", "missing F0"), ("short-slide", "fixed steps missing"),
                                ("missing-evidence", "mass"), ("truth-drift", "outside slide envelope"), ("retirement-missing", "missing transition owners"),
                                ("wrong-normal", "bad support normal")):
            with self.subTest(scenario=scenario):
                code, report = self.cli(scenario)
                self.assertEqual(code, 1)
                self.assertIn(error, report["checks"]["player_runtime"]["error"])

    def test_rejects_drift_bytes_and_process_failure(self):
        for scenario, section, error in (("host-drift", "runtime_parity", "bodies[0].angle"), ("wrong-bytes", "player_archive", "staged Player bytes differ")):
            with self.subTest(scenario=scenario):
                code, report = self.cli(scenario)
                self.assertEqual(code, 1)
                self.assertIn(error, report["checks"][section]["error"])
        code, report = self.cli("process-failed")
        self.assertEqual((code, report["exit_code"], report["jobs"]["player"]["exit"]), (1, 1, 7))


if __name__ == "__main__":
    unittest.main()

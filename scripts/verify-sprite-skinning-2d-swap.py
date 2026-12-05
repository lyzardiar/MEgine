#!/usr/bin/env python3
"""Run the shared Sprite swap acceptance suite using frozen native binaries."""

import argparse
from contextlib import redirect_stdout
import hashlib
import io
import json
import math
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import uuid

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
ARTIFACTS = ROOT / "tmp/docs-artifacts"
PACK = Path("assets/sprite-skinning-2d-swap")
SCENE = PACK / "scenes/Swap.mscene.ron"
LIBRARY = PACK / "Rigs/Swap.spriteparts.ron"
SKELETON = PACK / "Rigs/Swap.spriteskeleton.ron"
OLD = Path("assets/sprite-skinning-2d")
FLAG = "--verify-sprite-skinning-2d-swap"
PROBES = {0: (190, 90), 14: (187, 83), 15: (187, 83), 16: (187, 83), 17: (187, 83), 30: (180, 80)}
COLORS = {101: (0, 255, 0, 255), 201: (0, 255, 255, 255), 202: (255, 191, 0, 255)}
SOURCES = {101: "Green", 201: "Cyan", 202: "Amber"}
FAULTS = {
    "unknown-category": ("UnknownCategory", r"unknown category", {4}),
    "unknown-part": ("UnknownPart", r"unknown part", {4}),
    "other-skeleton": ("BoneAssetMismatch", r"skeleton GUID|different skeleton", {4}),
    "missing-slice": ("MissingSlice", r"slice", {4}),
    "invalid-weights": ("InvalidWeights", r"weight", {4}),
    "duplicate-category": ("DuplicateCategory", r"duplicate member category", {4, 5}),
    "inactive-bad-part": ("MissingSlice", r"slice", set()),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read(path):
    return path.read_text(encoding="utf-8")


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def guid(path):
    match = re.search(r"\bguid:\s*\(\(([\d, ]+)\)\)", read(path))
    require(match is not None, f"no sidecar GUID in {path}")
    return str(uuid.UUID(bytes=bytes(int(value) for value in match[1].split(","))))


def sidecar(path):
    return path.with_name(path.name + ".meta")


def fixture(root):
    capture = io.StringIO()
    try:
        with redirect_stdout(capture):
            runpy.run_path(str(root / "scripts/check-sprite-skinning-2d-swap-fixture.py"), run_name="__main__")
    except SystemExit as error:
        raise ValueError(f"fixture checker: {error}") from error
    line = capture.getvalue().strip()
    fingerprint = re.search(r"SHA-256 ([a-f0-9]{64})$", line)
    require(fingerprint is not None, "fixture checker did not publish its fingerprint")
    print(line)
    return {"sha256": fingerprint[1], "scene_guid": guid(sidecar(root / SCENE)),
            "sources": {part: guid(sidecar(root / PACK / "Sprites" / f"{name}.png")) for part, name in SOURCES.items()}}


def records(directory, kind):
    return [row["data"] for row in map(json.loads, read(directory / "steps.jsonl").splitlines()) if row["kind"] == kind]


def one(directory, kind):
    rows = records(directory, kind)
    require(len(rows) == 1, f"{directory.name}: expected exactly one {kind} record")
    return rows[0]


def near(actual, expected, label):
    require(len(actual) == len(expected) and all(math.isfinite(a) and abs(a - e) <= .001 for a, e in zip(actual, expected)),
            f"{label}: expected {expected}, got {actual}")


def members(row, tick, sources, pending=None):
    require(row["tick"] == row["step"] == tick and row["group_root_id"] == 2, f"F{tick}: wrong clip tick or root")
    require(row["matrix_evaluations"] == tick + 1, f"F{tick}: matrix evaluation count {row['matrix_evaluations']}")
    badge, sleeve = row["members"]
    angle = math.radians(3 * tick)
    c, s = math.cos(angle), math.sin(angle)
    for member, category, entity, author, part in ((badge, 10, 3, 101, 101), (sleeve, 20, 4, 201, 201 if tick < 15 else 202)):
        require((member["category_id"], member["member_id"], member["author_part_id"], member["part_id"]) == (category, entity, author, part),
                f"F{tick}: wrong member, author or active part for category {category}")
        require((member["source_guid"], member["source_slice_id"]) == (sources[part], 1), f"F{tick}: wrong source slice for part {part}")
        require(member["pending_part_id"] == (pending if category == 20 else None), f"F{tick}: wrong pending part")
        half = .5 if part == 202 else .25
        bounds = ((-.5, half), (.5, half), (.5, -half), (-.5, -half)) if part == 101 else ((0, half), (1, half), (1, -half), (0, -half))
        vertices = member["vertices"]
        require(len(vertices) == 4, f"F{tick}: expected four vertices for part {part}")
        for index, ((x, y), position) in enumerate(zip(bounds, vertices)):
            expected = (x, y, 0) if part == 101 else (1 + c*x - s*y, s*x + c*y, 0)
            near(position, expected, f"F{tick} part {part} vertex {index}")
    near(sleeve["sleeve_tip"], (1 + c, s), f"F{tick} Sleeve tip")


def rejection(category, part, reason):
    return {"request": {"slot": {"group_root_id": 2, "category_id": category}, "part_id": part}, "reason": reason}


def schedule(directory, sources, editor=False):
    rows = records(directory, "frame")
    require(len(rows) == 31, f"{directory.name}: expected F0–F30")
    for tick, row in enumerate(rows):
        members(row, tick, sources)
        expected = [rejection(20, 101, "UnknownPart")] if tick >= 16 else []
        if tick >= 17:
            expected.append(rejection(99, 202, "UnknownCategory"))
        require(row["rejections"] == expected, f"{directory.name} F{tick}: wrong or repeated rejection")
    pause = one(directory, "paused")
    members(pause, 14, sources, 202)
    require(pause["rejections"] == [], f"{directory.name}: rejection while paused")
    same_pixels(directory / "f14.png", directory / "pause-f14.png")
    tail = records(directory, "queue-check")
    require(len(tail) == 3, "missing dedicated interleaving and duplicate queue steps")
    for tick, part, row in zip((31, 32, 33), (201, 201, 202), tail):
        badge, sleeve = row["members"]
        require(row["step"] == row["tick"] == tick and row["matrix_evaluations"] == tick + 1 and badge["part_id"] == 101
                and sleeve["part_id"] == part and sleeve["source_guid"] == sources[part] and sleeve["pending_part_id"] is None
                and row["rejections"] == rows[-1]["rejections"], f"F{tick}: interleaving or idempotent queue selection failed")
    if editor:
        restart = one(directory, "restart")
        members(restart, 0, sources)
        require(restart["rejections"] == [], "Stop left rejection state in the next session")
        stop = one(directory, "stop")
        require((stop["selected_id"], stop["author"], stop["edit_tick"]) == (2, 201, 7), "invalid Stop snapshot")
    return one(directory, "adapter")


def rgba(path):
    with Image.open(path) as img:
        require(img.format == "PNG", f"expected PNG {path}")
        return img.convert("RGBA")


def same_pixels(a, b):
    first, second = rgba(a), rgba(b)
    require(first.size == second.size, f"size differs for {a.name} and {b.name}")
    x, y = first.tobytes(), second.tobytes()
    if x != y:
        count = sum(x[i:i+4] != y[i:i+4] for i in range(0, len(x), 4))
        raise ValueError(f"{a} vs {b}: {count} different RGBA pixels")
    return hashlib.sha256(x).hexdigest()


def probe(image, point, expected, label):
    actual = image.getpixel(point)
    require(all(abs(a-b) <= 1 for a, b in zip(actual, expected)), f"{label} at {point}: {actual} vs {expected}")


def pixels(editor, player):
    hashes = {}
    for tick, point in PROBES.items():
        name = f"f{tick}.png"
        image = rgba(editor / name)
        require(image.size == (320, 180), f"{name}: unexpected viewport")
        color = COLORS[201 if tick < 15 else 202]
        for point, expected in (((160, 90), COLORS[101]), (point, color), ((182, 77), (0, 0, 0, 255) if tick < 15 else color)):
            probe(image, point, expected, name)
        hashes[name] = same_pixels(editor / name, player / name)
    return hashes


def change(path, old, new, count=1):
    source = read(path)
    require(source.count(old) == count, f"{path.name}: ambiguous mutation {old}")
    path.write_text(source.replace(old, new), encoding="utf-8")


def mutate(project, case):
    scene, library = project / SCENE, project / LIBRARY
    if case in {"unknown-category", "unknown-part", "other-skeleton", "missing-slice", "invalid-weights"}:
        change(scene, "category_id: 20, part_id: 201",
               "category_id: 99, part_id: 201" if case == "unknown-category" else
               "category_id: 20, part_id: 999" if case == "unknown-part" else "category_id: 20, part_id: 202")
    if case in {"missing-slice", "inactive-bad-part", "invalid-weights", "other-skeleton"}:
        text = read(library)
        start = text.index("id: 202,")
        head, amber = text[:start], text[start:]
        if case in {"missing-slice", "inactive-bad-part"}:
            amber = amber.replace("source_sprite_slice_id: 1", "source_sprite_slice_id: 999", 1)
        elif case == "invalid-weights":
            amber = amber.replace("joint_id: 2, weight: 1.0", "joint_id: 2, weight: -0.5", 1)
        else:
            original = project / SKELETON
            other = original.with_name("Other.spriteskeleton.ron")
            shutil.copyfile(original, other)
            alt = "((8, 25, 86, 54, 170, 54, 82, 200, 143, 184, 99, 2, 193, 174, 101, 51))"
            sidecar(other).write_text(re.sub(r"\(\([\d, ]+\)\)", alt, read(sidecar(original)), count=1), encoding="utf-8")
            amber = re.sub(r"(\bskeleton_guid: )\(\([\d, ]+\)\)", rf"\g<1>{alt}", amber, count=1)
        require(amber != text[start:], f"mutation did not change Amber for {case}")
        library.write_text(head + amber, encoding="utf-8")
    if case == "duplicate-category":
        text = read(scene)
        suffix = "    ],"
        index = text.rindex("        (\n            stable_id: 4")
        end = text.rindex(suffix)
        duplicate = text[index:end].replace('stable_id: 4, name: "Sleeve"', 'stable_id: 5, name: "Duplicate Sleeve"').replace("sibling_index: 2", "sibling_index: 3")
        scene.write_text(text[:end] + duplicate + text[end:], encoding="utf-8")


def binaries(directory, names=("me-cli", "me-editor", "me-player")):
    suffix = ".exe" if os.name == "nt" else ""
    paths = {name: directory.resolve() / (name + suffix) for name in names}
    for path in paths.values():
        require(path.is_file(), f"missing frozen program {path}")
    return paths


class Run:
    def __init__(self, args, info):
        self.args = args
        self.output = args.output
        self.info = info
        self.commands = []
        self.checks = []
        self.bins = binaries(args.binary_dir, ("me-editor",)) if args.editor_probes_only else binaries(args.binary_dir)
        self.baseline = None if args.baseline_dir is None else binaries(args.baseline_dir, ("me-editor", "me-player"))
        self.frozen = {str(path): sha256(path) for path in [*self.bins.values(), *(self.baseline or {}).values()]}
        self.output.mkdir(parents=True, exist_ok=False)

    def command(self, label, exe, *args, expected=0):
        argv = list(map(str, (exe, *args)))
        log = self.output / f"{label}.log"
        row = {"label": label, "argv": argv, "log": log.name, "expected_exit_code": expected, "exit_code": None}
        self.commands.append(row)
        with log.open("wb") as stream:
            code = subprocess.run(argv, cwd=self.args.fixture_root, stdout=stream, stderr=subprocess.STDOUT,
                                  timeout=180, env={**os.environ, "RUST_LOG": "warn"}, check=False,
                                  creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)).returncode
        row["exit_code"] = code
        require(code == expected, f"{label}: exit {code}, expected {expected}; see {log.name}")
        return re.sub(r"\x1b\[[0-9;]*m", "", log.read_text(encoding="utf-8", errors="replace"))

    def check(self, label, action):
        try:
            details = action()
        except (ValueError, OSError, KeyError, TypeError, IndexError, subprocess.TimeoutExpired) as error:
            self.checks.append({"name": label, "status": "failed", "detail": str(error)})
            print(f"FAIL {label} {error}", flush=True)
            return None
        self.checks.append({"name": label, "status": "passed", "detail": details})
        print(f"PASS {label}", flush=True)
        return details

    def project(self, label, pack=PACK, scene=SCENE):
        project = self.output / "projects" / label
        shutil.copytree(self.args.fixture_root / pack, project / pack)
        if label != "legacy":
            (project / "meproject.ron").write_text(f'(name: "Sprite Swap", engine_version: "{self.version}", startup_scene: "{scene.as_posix()}")\n', encoding="utf-8")
        return project

    def route(self, label, program, mode, project, scene=SCENE, expected=0):
        destination = self.output / label
        stdout = self.command(label, self.bins[program], "--nographics", FLAG, mode, project, scene, destination, expected=expected)
        return destination, stdout

    def package(self, label, project):
        # Stage only the frozen CLI executable beside an empty sibling directory.
        # Native packaging then produces the cooked payload without copying me-player.
        cli = self.output / "packager" / self.bins["me-cli"].name
        if not cli.exists():
            cli.parent.mkdir()
            try:
                os.link(self.bins["me-cli"], cli)
            except OSError:
                shutil.copy2(self.bins["me-cli"], cli)
        require(sha256(cli) == self.frozen[str(self.bins["me-cli"])], "staged CLI digest differs from frozen candidate")
        destination = self.output / "packages" / label
        self.command(f"package-{label}", cli, "build", project, "--target", "windows", "--out", destination)
        require((destination / SCENE.with_suffix(".bin")).is_file(), "Cook did not publish the Swap scene binary")
        for asset in [SKELETON, LIBRARY, PACK / "Animations/SwapBend.anim2d.ron", *(PACK / "Sprites" / f"{name}.png" for name in SOURCES.values())]:
            require((destination / asset).is_file() and (destination / sidecar(asset)).is_file(), f"Cook omitted dependency {asset}")
        return destination

    def finish(self):
        changed = [path for path, digest in self.frozen.items() if sha256(Path(path)) != digest]
        self.check("frozen-binaries", lambda: require(not changed, f"binary changed: {changed}"))
        failed = sum(check["status"] == "failed" for check in self.checks)
        report = self.output / "report.json"
        report.write_text(json.dumps({"commit": self.args.commit, "baseline_commit": self.args.baseline_commit,
                                      "fixture": self.info, "binaries": self.frozen, "commands": self.commands,
                                      "checks": self.checks, "failed": failed}, indent=2) + "\n", encoding="utf-8")
        print(f"{failed} failed. {report} SHA-256 {sha256(report)}")
        return int(failed > 0)


def main_replay(run):
    project = run.project("replay")
    package = run.package("replay", project)
    editor, _ = run.route("editor", "me-editor", "replay", project)
    player, _ = run.route("player", "me-player", "replay", package, SCENE.with_suffix(".bin"))
    ea = schedule(editor, run.info["sources"], editor=True)
    pa = schedule(player, run.info["sources"])
    require(ea == pa, f"Editor/Player adapter mismatch: {ea} / {pa}")
    return {"adapter": ea, "frame_rgba_sha256": pixels(editor, player)}


def fault_reason(record):
    reason = record["reason"]
    return next(iter(reason)) if isinstance(reason, dict) else reason


def missing_slice_inspector(directory):
    root = next((row for row in records(directory, "inspector") if row["checkpoint"] == "fault-root"), None)
    require(root is not None, "missing fault-root Inspector capture")
    for category, expected in ((10, ("Ready · Green #101",)),
                               (20, ("Invalid Binding", "Amber #202", "missing slice ID 999", "Fallback: static SpriteRenderer"))):
        lines = [control for control in root["controls"] if control["text"] and
                 re.fullmatch(rf"SkinSwap::Category{category}::\d+(?:::line_\d+)?", control["id"])]
        text = " ".join(control["text"] for control in lines)
        require(all(fragment in text for fragment in expected), f"{root['width']}px category #{category}: {text!a}")
        require(all(0 <= y and y + height <= (640 if root["width"] < 224 else 900)
                    for _, y, _, height in (control["rect"] for control in lines)),
                f"{root['width']}px category #{category}: summary outside capture")


def fault_case(run, label):
    reason, cook_diagnostic, affected = FAULTS[label]
    project = run.project(label)
    mutate(project, label)
    editor, _ = run.route(f"editor-{label}", "me-editor", "fault", project)
    fault = one(editor, "fault")
    require({row["member_id"] for row in fault["faults"]} == affected and
            all(fault_reason(row) == reason for row in fault["faults"]), f"{label}: unexpected Editor binding diagnostics")
    for draw in fault["members"]:
        member = draw["member_id"]
        source = run.info["sources"][101 if member == 3 else 201]
        require((draw["skinned"], draw["source_guid"], draw["slice_id"]) == (member not in affected, source, 1),
                f"{label}: wrong extracted fallback for member {member}")
    image = rgba(editor / "fallback.png")
    require(image.size == (320, 180), f"{label}: wrong fallback viewport size")
    probe(image, (155, 90), COLORS[101], f"{label} Badge")
    point = (174, 90) if affected else (190, 90)
    probe(image, point, COLORS[201], f"{label} Sleeve")
    if label in {"missing-slice", "inactive-bad-part"}:
        narrow, _ = run.route(f"narrow-{label}", "me-editor", "fault-narrow", project)
        require(one(narrow, "fault") == fault, "narrow Inspector changed runtime fault results")
        if label == "missing-slice":
            missing_slice_inspector(editor)
            missing_slice_inspector(narrow)
    player, stdout = run.route(f"player-{label}", "me-player", "fault", project, expected=int(bool(affected)))
    if affected:
        match = re.search(r'preflight failed:\s*(\{"code":"SpritePartPreflightFailed".*)', stdout)
        require(match is not None, f"{label}: missing structured Player preflight rejection")
        document, _ = json.JSONDecoder().raw_decode(match[1])
        require(document["diagnostics"] == fault["faults"], f"{label}: Player / Editor diagnostics differ")
        require(not player.exists(), f"{label}: rejected Player emitted evidence marked successful")
    else:
        initial = one(player, "frame")
        members(initial, 0, run.info["sources"])
        require(initial["rejections"] == [], "inactive invalid part changed valid Player bindings")
        same_pixels(editor / "fallback.png", player / "f0.png")
    cook = run.command(f"cook-{label}", run.bins["me-cli"], "cook", project, expected=1)
    require("shared Sprite skeleton" in cook and re.search(cook_diagnostic, cook, flags=re.IGNORECASE), f"{label}: Cook rejected for a different cause")
    return {"diagnostics": fault["faults"], "editor_exit": 0, "player_exit": int(bool(affected)), "cook_exit": 1}


def author_session(run):
    project = run.project("session")
    editor, _ = run.route("session", "me-editor", "session", project)
    schedule(editor, run.info["sources"], editor=True)
    state = one(editor, "authoring")
    require(state == {"before": 201, "undo": 201, "redo": 202, "reopen": 202, "restored": 201,
                      "guid": run.info["scene_guid"]}, "wrong author transaction, GUID or reopen state")
    require(guid(sidecar(project / SCENE)) == run.info["scene_guid"], "scene GUID changed on save")
    archived_project = run.project("author-archive")
    shutil.copyfile(editor / "author-202.mscene.ron", archived_project / SCENE)
    package = run.package("author-archive", archived_project)
    source, _ = run.route("author-ron", "me-editor", "archive", archived_project)
    cooked, _ = run.route("author-bin", "me-editor", "archive", package, SCENE.with_suffix(".bin"))
    state = one(source, "archive")
    require(state == one(cooked, "archive"), "Cook changed the authored binding records")
    require([(row["group_root_id"], row["category_id"], row["member_id"], row["part_id"]) for row in state["records"]] ==
            [(2, 10, 3, 101), (2, 20, 4, 202)], "archive lost stable binding or authored 202")
    return {"persistence": state, "stop": one(editor, "stop")}


def historical(run):
    base = Path("crates/me-scene/src/format/fixtures")
    result = {}
    for version in (18, 19, 20):
        name = f"sprite_skin_v{version}"
        decoded = {}
        for ext in ("bin", "ron"):
            path = base / f"{name}.{ext}"
            output, _ = run.route(f"historic-{version}-{ext}", "me-editor", "archive", run.args.fixture_root, path)
            decoded[ext] = (output, sha256(run.args.fixture_root / path))
        require((decoded["bin"][0] / "decoded.ron").read_bytes() == (decoded["ron"][0] / "decoded.ron").read_bytes(),
                f"frozen v{version}: RON and archive decode disagree")
        result[name] = {ext: item[1] for ext, item in decoded.items()}
    return result


def inspection(run, narrow):
    label = "inspect-narrow" if narrow else "inspect"
    project = run.project(label)
    directory, _ = run.route(label, "me-editor", label, project)
    sources = run.info["sources"]
    schedule(directory, sources, editor=True)
    states = {row["checkpoint"]: row for row in records(directory, "inspector")}
    expected = {"edit-root", "edit-member", "select-root-focus", "tab-forward", "tab-reverse", "play-f0-member", "play-f0-root",
                "pause-f14-queued", "pause-f14-root", "play-f15-member", "play-f15-root", "play-f16-member", "play-f16-root",
                "pre-stop-queued", "stop-root", "stop-member", "restart-f0-root", "restart-f0-member"}
    require(expected <= states.keys(), "Inspector screenshots or interaction checkpoints are missing")
    for key in expected:
        width = states[key]["width"]
        require((190 <= width <= 205) if narrow else (width >= 320), f"{key}: Inspector width {width}")
        require(rgba(directory / f"{key}.png").size == ((880, 640) if narrow else (1600, 900)), f"{key}: wrong capture size")
    for checkpoint, pattern in {"pause-f14-queued": "Queued", "pause-f14-root": "Queued", "play-f15-member": "Applied",
                                "play-f16-member": "Rejected", "play-f16-root": "Rejected", "pre-stop-queued": "Queued",
                                "restart-f0-member": "Cyan #201"}.items():
        text = " ".join(control["text"] or "" for control in states[checkpoint]["controls"])
        require(pattern in text, f"{checkpoint}: missing {pattern} state")
    for entity, checkpoint in ((2, "restart-f0-root"), (4, "restart-f0-member")):
        require(states[checkpoint]["selected_id"] == entity, f"{checkpoint}: wrong Inspector entity")
    restart_rows = records(directory, "restart-root-visibility")
    require({(row["member"], row["part"]) for row in restart_rows} == {("Badge", "Green #101"), ("Sleeve", "Cyan #201")},
            "restart-f0-root: missing Badge or Sleeve Active Part evidence")
    require(all(row["checkpoint"] == "restart-f0-root" and row["visible"] and row["value_pixels"] > 0 for row in restart_rows),
            "restart-f0-root: Active Part row clipped or missing from the rendered frame")
    if narrow:
        require(states["restart-f0-root"]["width"] == 200, "restart-f0-root: expected exactly 200 px")
    visibility = records(directory, "rejection-visibility")
    require({row["checkpoint"] for row in visibility} == {"play-f16-root", "play-f16-member"},
            "missing F16 root or member rejection evidence")
    require(all(row["visible"] and row["error_pixels"] > 0 for row in visibility), "F16 rejection line clipped")
    focus = records(directory, "focus")
    clicks = records(directory, "child-click")
    require({row["phase"] for row in focus if row["input"] == "Shift+Tab"} >=
            {"edit-root", "edit-member", "edit-independent", "play-root", "play-member", "pause-root", "pause-member",
             "stop-root", "stop-member"}, "missing reverse focus chains")
    require({row["phase"]: row["focus"] for row in focus if row["input"] == "Ctrl+P"} ==
            {"stop-restored-selection": "Fold_SkinSwapRoot", "stop-same-member": "SkinSwapAuthorPart"}, "wrong Stop focus")
    require([row["selected_id"] for row in clicks if "expected_id" in row] == [3, 2, 4], "wrong navigation click targets")
    toolbar = [row for row in clicks if row.get("action") == "Stop"]
    require(len(toolbar) == 1 and toolbar[0]["focus"] == "PlayButton" and not toolbar[0]["playing"], "toolbar Stop lost focus")
    return {"checkpoints": sorted(states), "width": states["edit-member"]["width"],
            "steps_sha256": sha256(directory / "steps.jsonl"), "focus_steps": len(focus), "child_clicks": len(clicks),
            "visible_rejection_lines": len(visibility), "restart_root_rows": restart_rows,
            "restart_root_png_sha256": sha256(directory / "restart-f0-root.png"),
            "focus": {key: states[key]["focus"] for key in ("tab-forward", "tab-reverse")}}


def legacy(run):
    project = run.project("legacy", OLD)
    editor_captures = []
    adapters = []
    for version, binary in (("baseline", run.baseline["me-editor"]), ("candidate", run.bins["me-editor"])):
        label = f"legacy-editor-{version}"
        output = run.output / label
        run.command(label, binary, "--nographics", "--verify-sprite-skinning-2d", output)
        adapters.append(json.loads(read(output / "geometry.json"))["adapter"])
        editor_captures.append(output)
    expected_adapter = adapters[0]
    require(adapters[1] == expected_adapter, "legacy Editor adapter mismatch")
    hashes = {}
    for name, cases in (("Bend", [(320, 180, tick) for tick in (0, 15, 30)]),
                        ("PixelPerfect", [(1280, 720, 30), (1025, 769, 30)])):
        scene = OLD / f"scenes/{name}.mscene.ron"
        for width, height, tick in cases:
            frame = f"f{tick}.png" if name == "Bend" else f"{width}x{height}-f{tick}.png"
            hashes[f"editor-{name}-{frame}"] = same_pixels(*(output / f"{name}-{frame}" for output in editor_captures))
            captures = []
            for version, binary in (("baseline", run.baseline["me-player"]), ("candidate", run.bins["me-player"])):
                label = f"{version}-player-{name}-{width}x{height}-f{tick}"
                png, report = (run.output / f"{label}.{ext}" for ext in ("png", "json"))
                run.command(label, binary, "--project", project, "--scene", scene, "--frames", tick, "--width", width,
                            "--height", height, "--headless-capture", png, "--sprite-skin-report", report)
                require(json.loads(read(report))["adapter"] == expected_adapter, f"{label}: legacy Player adapter mismatch")
                captures.append(png)
            hashes[f"player-{name}-{frame}"] = same_pixels(*captures)
    files = {file.relative_to(project).as_posix(): sha256(file) for file in (project / OLD).rglob("*") if file.is_file()}
    return {"adapter": expected_adapter, "fixture_files": files, "frame_rgba_sha256": hashes}


def version(run):
    identity = run.command("engine-info", run.bins["me-cli"], "--engine-info")
    match = re.search(r'\bengine_version:\s*"([^"]+)"', identity)
    require(match is not None, "CLI did not publish engine_version")
    run.version = match[1]
    return identity.strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--fixture-only", action="store_true")
    mode.add_argument("--editor-probes-only", action="store_true", help="run SW-05 at both widths using me-editor alone")
    parser.add_argument("--fixture-root", type=Path, default=ROOT, help="checkout containing the fixture and its standalone checker")
    parser.add_argument("--binary-dir", type=Path, help="directory containing the frozen binaries for the selected mode")
    parser.add_argument("--commit", help="Git SHA that produced the frozen candidate")
    parser.add_argument("--baseline-dir", type=Path, help="frozen implementation-preceding Editor and Player for SW-04")
    parser.add_argument("--baseline-commit", help="Git SHA that produced the SW-04 baseline")
    parser.add_argument("--output", type=Path, default=ARTIFACTS / "sprite-skinning-2d-swap" / uuid.uuid4().hex[:10])
    args = parser.parse_args()
    args.fixture_root = args.fixture_root.resolve()
    args.output = args.output.resolve()
    if not args.output.is_relative_to(ARTIFACTS.resolve()):
        parser.error("--output must be under tmp/docs-artifacts in this checkout")
    if not args.fixture_only and (args.binary_dir is None or not args.commit):
        parser.error("candidate verification requires --binary-dir and --commit")
    if bool(args.baseline_dir) != bool(args.baseline_commit):
        parser.error("--baseline-dir and --baseline-commit must be supplied together")
    for revision in (args.commit, args.baseline_commit):
        if revision and not re.fullmatch(r"[0-9a-fA-F]{7,40}", revision):
            parser.error("commit inputs must be Git SHA prefixes or full SHAs")
    try:
        info = fixture(args.fixture_root)
        if args.fixture_only:
            return 0
        run = Run(args, info)
        if args.editor_probes_only:
            run.version = "2.0.0-alpha.0"
        elif run.check("engine-info", lambda: version(run)) is not None:
            run.check("SW-01 dual replay", lambda: main_replay(run))
            for label in FAULTS:
                run.check(f"SW-02 {label}", lambda: fault_case(run, label))
            run.check("SW-03 author session and Cook archive", lambda: author_session(run))
            run.check("SW-03/04 historical archives", lambda: historical(run))
            if run.baseline:
                run.check("SW-04 baseline RGBA", lambda: legacy(run))
            else:
                run.checks.append({"name": "SW-04 baseline RGBA", "status": "not-run", "detail": "baseline directory and SHA absent"})
        if hasattr(run, "version"):
            for narrow in (False, True):
                run.check(f"SW-05 {'200px' if narrow else '340px'} Inspector evidence", lambda: inspection(run, narrow))
        return run.finish()
    except (ValueError, OSError) as error:
        print(f"FAIL {error}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())

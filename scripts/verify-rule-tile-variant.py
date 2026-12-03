#!/usr/bin/env python3
"""Replay the frozen RuleTile Variant acceptance candidate offscreen on Windows."""

import argparse
from hashlib import file_digest
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from uuid import UUID, uuid4

from PIL import Image, ImageChops, ImageColor


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "assets/tilemap-rule-tile-variant"
PROOF = ROOT / "tmp/docs-artifacts/tilemap-rule-tile-variant"
MAIN = "assets/scenes/Main.mscene.ron"
BASE = "assets/scenes/BaseOnly.mscene.ron"
SEAM = "assets/scenes/Seam.mscene.ron"
PREDICATES = "assets/scenes/Predicates.mscene.ron"
ATLAS = Path("Library/Cache/sprite-atlas")
BAD_CASES = ("missing-orange", "missing-base", "wrong-base-guid", "missing-blue")


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def digest(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def filesystem_path(path):
    if os.name != "nt":
        return path
    absolute = str(path.absolute())
    if absolute.startswith("\\\\?\\"):
        return path
    if absolute.startswith("\\\\"):
        return Path("\\\\?\\UNC\\" + absolute[2:])
    return Path("\\\\?\\" + absolute)


def image(path):
    with Image.open(path) as frame:
        require(frame.size == (320, 180), f"unexpected capture dimensions: {path}")
        return frame.convert("RGBA")


def same_frame(left, right):
    diff = max(hi for _, hi in ImageChops.difference(image(left), image(right)).getextrema())
    require(diff == 0, f"{left.name} versus {right.name}: max channel delta {diff}")
    return diff


class Replay:
    def __init__(self, out, bins, candidate):
        self.out = out
        self.bins = bins
        self.report = {"candidate": str(candidate), "candidate_sha256": digest(candidate), "commands": [], "results": {}}

    def run(self, label, *args, cwd=ROOT, rejected=False):
        argv = list(map(str, args))
        log = self.out / f"{label}.log"
        row = {"argv": argv, "cwd": str(cwd), "log": str(log), "expected_nonzero": rejected, "exit": None}
        self.report["commands"].append(row)
        with log.open("wb") as stream:
            row["exit"] = subprocess.run(argv, cwd=cwd, stdout=stream, stderr=subprocess.STDOUT, timeout=180).returncode
        row["log_sha256"] = digest(log)
        require((row["exit"] != 0) == rejected, f"{label}: exit {row['exit']}, see {log}")
        return log.read_text(encoding="utf-8", errors="replace")

    def capture(self, label, project, scene=MAIN, packaged=False, rejected=False):
        frame = self.out / f"{label}.png"
        player = project / self.bins["me-player"].name if packaged else self.bins["me-player"]
        selection = ("--scene", scene) if scene else ()
        log = self.run(label, player, "--project", project, *selection, "--width", 320, "--height", 180,
                       "--headless-capture", frame, cwd=project, rejected=rejected)
        require(frame.is_file() != rejected, f"{label}: unexpected PNG state")
        if frame.is_file():
            self.report["commands"][-1]["frame"] = {"path": str(frame), "sha256": digest(frame)}
        return frame, log

    def check(self, label, action):
        try:
            observations = action()
            row = {"passed": "coverage_gap" not in observations, "observations": observations}
            if "coverage_gap" in observations:
                row["error"] = observations["coverage_gap"]
        except (OSError, ValueError, KeyError, StopIteration, subprocess.SubprocessError) as error:
            row = {"passed": False, "error": str(error)}
        self.report["results"][label] = row
        print(f"{label}: {'PASS' if row['passed'] else row['error']}", flush=True)


def frozen_inputs(replay, candidate):
    frozen = read(candidate)
    for name, path in replay.bins.items():
        record = frozen["artifacts"][name]
        require(path.stat().st_size == record["bytes"] and digest(path) == record["sha256"], f"candidate changed: {name}")
        require(replay.run(f"identity-{name}", path, "--engine-info").strip() == record["engine_info"], f"identity changed: {name}")
    for path, expected in frozen["fixtures"].items():
        require(digest(ROOT / path) == expected, f"frozen fixture changed: {path}")
    replay.report["source_commit"] = frozen["source"]["commit"]


def author(replay, receipt):
    if receipt is None:
        out = replay.out / "author"
        replay.run("editor-author", replay.bins["me-editor"], "--nographics", "--verify-rule-tile-variant", out,
                   "--rule-tile-variant-project", FIXTURE)
        receipt = out / "editor-authoring.json"
    observations = read(receipt)
    require(Path(observations["binary"]).resolve() == replay.bins["me-editor"].resolve(), "author receipt used another Editor")
    replay.report["author_receipt"] = {"path": str(receipt), "sha256": digest(receipt)}
    return {case["id"]: case for case in observations["cases"]}


def author_case(cases, case):
    entry = cases[case]
    require(entry["passed"], str(entry["error"]))
    return entry


def editor_initial(replay, label, project, rejected=False):
    out = replay.out / label
    replay.run(label, replay.bins["me-editor"], "--nographics", "--verify-rule-tile-variant", out,
               "--rule-tile-variant-project", project, rejected=rejected)
    receipt = out / "editor-authoring.json"
    require(receipt.is_file(), f"{label}: Editor exited before capturing a frame, see {replay.out / (label + '.log')}")
    report = read(receipt)
    case = next(case for case in report["cases"] if case["id"] == "RV-02")
    step = next(step for step in case["steps"] if step.get("checkpoint") == "initial")
    return Path(case["artifacts"]) / step["game_png"], step


def check_author(cases, case):
    entry = author_case(cases, case)
    result = {"steps": len(entry["steps"]), "artifacts": entry["artifacts"]}
    if case in ("RV-03", "RV-06") and not any(step.get("collision_chunks") for step in entry["steps"]):
        result["coverage_gap"] = "No physical collision chunk revisions observed; empty outline lists cannot validate MergedRects."
    return result


def initial(replay, project, cases):
    png, _ = replay.capture("player-main", project)
    frame = image(png)
    truth = read(FIXTURE / "truth.json")
    points = truth["sample_points"]
    samples = [(p["pixel"], p["color"]) for p in points["centers"]] + [(p, "#FFFF00") for p in points["side_markers"]]
    for point, color in samples:
        require(frame.getpixel(tuple(point)) == ImageColor.getcolor(color, "RGBA"), f"Player {point} != {color}")
    entry = author_case(cases, "RV-02")
    checkpoint = next(step for step in entry["steps"] if step.get("checkpoint") == "initial")
    cells = {tuple(cell["cell"]): cell for cell in checkpoint["cells"]}
    transforms = {0: "Identity", 90: "Rotate90CW", 270: "Rotate270CW"}
    for point in points["centers"]:
        cell = cells[tuple(point["cell"])]
        expected = {"actual_guid": truth["identities"][point["asset"]], "rule_id": point["rule"],
                    "matched_transform": transforms[point["match_pose"]], "output_transform": transforms[point["output_pose"]],
                    "collision": point["collision"], "sprite": {"guid": truth["texture"]["guid"], "slice_id": point["sprite_slice"]}}
        require(all(cell[key] == value for key, value in expected.items()), f"Editor cell {point['cell']} differs from rule truth")
    editor = Path(entry["artifacts"]) / checkpoint["game_png"]
    return {"max_channel_delta": same_frame(png, editor), "samples": samples, "editor_cells": checkpoint["cells"]}


def reopened(replay, cases):
    entry = author_case(cases, "RV-06")
    root = Path(entry["artifacts"])
    frame, _ = replay.capture("player-reopened", root / "project")
    # The authoring case ends with a deliberate dormant ID 10 on disk.
    return {"max_channel_delta": same_frame(frame, root / "reopened-dormant-game.png")}


def matching_checkpoint(replay, project, entry, checkpoint, scene=MAIN):
    frame, _ = replay.capture(f"player-{entry['id']}-{checkpoint}", project, scene=scene)
    return same_frame(frame, Path(entry["artifacts"]) / f"{checkpoint}-game.png")


def rule_order(replay, project, entry):
    path = project / "assets/Tiles/A.ruletile.ron"
    original = path.read_bytes()
    text = original.decode("utf-8")
    lines = text.splitlines(keepends=True)
    require(len(lines) == 4 and "(id: 10," in lines[1] and "(id: 20," in lines[2], "unexpected base rule fixture layout")
    head, ten, twenty, tail = lines
    added = ten.replace("(id: 10,", "(id: 31,", 1)
    states = {
        "reordered": head + twenty + ten + tail,
        "deleted": head + twenty + tail,
        "created31": head.replace("next_rule_id: 31", "next_rule_id: 32") + twenty + added + tail,
        "undo-create31": head + twenty + tail,
        "restored10": head + twenty + ten + tail,
        "undo-reorder": text,
    }
    results = {}
    try:
        for name, data in states.items():
            path.write_bytes(data.encode("utf-8"))
            results[name] = matching_checkpoint(replay, project, entry, name)
    finally:
        path.write_bytes(original)
    return results


def seam_states(replay, project, entry):
    scene = project / SEAM
    base = project / "assets/Tiles/A.ruletile.ron"
    original = scene.read_bytes()
    rule = base.read_bytes()
    delete = b"(coord: (0, 0), cells: [(index: 0, tile_index: 1), "
    symmetry = b"apply_symmetry_to_output: true, collision_override: Some(SolidCell)"
    require(original.count(delete) == 1 and rule.count(symmetry) == 1, "seam fixture mutation is ambiguous")
    results = {}
    try:
        scene.write_bytes(original.replace(delete, b"(coord: (0, 0), cells: ["))
        results["erased"] = matching_checkpoint(replay, project, entry, "erased", SEAM)
        scene.write_bytes(original)
        results["undo-erase"] = matching_checkpoint(replay, project, entry, "undo-erase", SEAM)
        base.write_bytes(rule.replace(symmetry, symmetry.replace(b"true", b"false")))
        results["upright"] = matching_checkpoint(replay, project, entry, "upright", SEAM)
        moved = base.with_name("A-moved.ruletile.ron")
        meta = base.with_suffix(".ron.meta")
        moved_meta = moved.with_suffix(".ron.meta")
        base.rename(moved)
        try:
            meta.rename(moved_meta)
            try:
                results["moved-base"] = matching_checkpoint(replay, project, entry, "moved-base", SEAM)
            finally:
                moved_meta.rename(meta)
        finally:
            moved.rename(base)
    finally:
        scene.write_bytes(original)
        base.write_bytes(rule)
    return results


def predicates(replay, project):
    truth = read(FIXTURE / "truth.json")["predicate_matrix"]
    rows = [row for row in truth if "anchor" in row]
    path = project / PREDICATES
    original = path.read_bytes()
    marker = b"translation: (0.0, 0.0, 10.0)"
    require(original.count(marker) == 1, "predicate camera fixture changed")
    observations = []
    try:
        for index in range(0, len(rows), 3):
            batch = rows[index:index + 3]
            center = batch[len(batch) // 2]["anchor"][1]
            path.write_bytes(original.replace(marker, f"translation: (0.0, {float(2 * center)}, 10.0)".encode()))
            frame, _ = replay.capture(f"player-predicate-{index}", project, scene=PREDICATES)
            pixels = image(frame)
            for row in batch:
                x, y = row["anchor"]
                point = (160 + 16 * x, 96 - 16 * (y - center))
                expected = ImageColor.getcolor({1: "#FFFFFF", 2: "#0000FF"}[row["sprite_slice"]], "RGBA")
                actual = pixels.getpixel(point)
                require(actual == expected, f"{row['asset']} at {row['anchor']}: {actual} != {expected}")
                observations.append({"anchor": row["anchor"], "point": point, "rgba": actual})
    finally:
        path.write_bytes(original)
    return {"samples": observations}


def rejected_reference(replay, name, project):
    cook = replay.run(f"cook-{name}", replay.bins["me-cli"], "cook", project, rejected=True)
    _, player = replay.capture(f"player-{name}", project, rejected=True)
    tokens = {
        "missing-orange": ("V.ruletilevariant.ron", "rule ID 10", "slice ID 5"),
        "missing-base": ("A.ruletile.ron", "missing RuleTile file or sidecar"),
        "wrong-base-guid": ("A.ruletile.ron", "identity conflict"),
        "missing-blue": ("A.ruletile.ron", "rule ID 10", "slice ID 2"),
    }
    for log in (cook, player):
        require(all(token.casefold() in log.casefold() for token in tokens[name]), f"{name}: incomplete Cook or Player diagnostic")
    if name == "missing-base":
        frame = replay.out / "editor-missing-base.png"
        replay.run("editor-missing-base-viewport", replay.bins["me-editor"], "--nographics", "--capture-editor", frame,
                   "--viewport-only", "--width", 320, "--height", 180, "--mscene", MAIN, cwd=project)
        actual = image(frame).getpixel((160, 96))
        legal = project.parent.parent / "legal" / "project"
        control = replay.out / "editor-legal-viewport.png"
        replay.run("editor-legal-viewport", replay.bins["me-editor"], "--nographics", "--capture-editor", control,
                   "--viewport-only", "--width", 320, "--height", 180, "--mscene", MAIN, cwd=legal)
        control_rgba = image(control).getpixel((160, 96))
        valid_control = control_rgba == (255, 128, 0, 255)
        return {"no_player_png": True, "editor_rgba": actual, "frame_sha256": digest(frame),
                "legal_control_rgba": control_rgba, "legal_control_frame_sha256": digest(control),
                "coverage_gap": ("Deleted base viewport has no valid legal control. " if not valid_control else "Deleted base viewport needs state verification. ")
                    + "Editor authoring telemetry requires the base file and cannot record the exact case's color, collision and GUID."}
    frame, sampled = editor_initial(replay, f"editor-{name}", project, rejected=True)
    observation = next(cell for cell in sampled["cells"] if cell.get("cell") == [0, 0])
    want = (0, 0, 255, 255) if name == "missing-orange" else (255, 0, 255, 255)
    require(image(frame).getpixel((160, 96)) == want, f"{name}: unexpected Editor failure pixel")
    require(observation.get("collision") == ("SolidCell" if name == "missing-orange" else "None"),
            f"{name}: unexpected Editor fallback collision: {observation.get('collision')}")
    require(observation.get("actual_guid") == read(FIXTURE / "truth.json")["identities"]["V"], f"{name}: logical GUID changed")
    return {"no_player_png": True, "editor_cell": observation}


def orange_page(project, log):
    orange = re.search(r"^Tilemap Player sprite: .*\bslice=5 mode=atlas .*?atlas=([0-9a-f-]+)/([^ ]+) .*? page=(\d+)$", log, re.M)
    require(orange, "no orange atlas page route in Player log")
    atlas, generation, page = orange.groups()
    require(re.fullmatch(r"[0-9a-f-]+", generation) and generation.startswith(atlas + "-"), "invalid atlas generation in Player log")
    path = filesystem_path(project) / ATLAS / "generations" / generation / f"page-{int(page):02}.mcook"
    require(path.is_file(), f"orange page missing at {path}")
    return path


def atlas_repage(replay, project, baseline, editor_baseline):
    files = {path: digest(path) for path in (project / "assets").rglob("*") if path.is_file()}
    replay.run("cook-repage", replay.bins["me-cli"], "cook", project)
    baked, log = replay.capture("player-repage", project)
    editor_baked, before = editor_initial(replay, "editor-repage", project)
    page_path = orange_page(project, log)
    page_sha = digest(page_path)
    page_path.unlink()
    fallback, log = replay.capture("player-repage-missing", project)
    editor_fallback, after = editor_initial(replay, "editor-repage-missing", project)
    require(re.search(r"^Tilemap Player sprite: .*\bslice=5 mode=fallback ", log, re.M), "no orange source fallback route")
    require(all(digest(path) == sha for path, sha in files.items()), "Cook or capture changed author assets")
    keys = ("actual_guid", "rule_id", "matched_transform", "output_transform", "sprite", "collision", "chunk_revision")
    for previous, current in zip(before["cells"], after["cells"], strict=True):
        require(all(previous.get(key) == current.get(key) for key in keys), "Editor rule, revision or collision changed after page removal")
    slot = next(cell for cell in after["cells"] if cell.get("cell") == [0, 0])
    require("fallback" in str(slot.get("sampling_detail")).lower(), "Editor orange slice did not take the source fallback route")
    return {"cooked_delta": same_frame(baked, baseline), "fallback_delta": same_frame(fallback, baseline),
            "editor_cooked_delta": same_frame(editor_baked, editor_baseline),
            "editor_fallback_delta": same_frame(editor_fallback, editor_baseline),
            "page": str(page_path), "page_sha256": page_sha,
            "coverage_gap": "Captures are from separate Editor sessions; MergedRects collision revisions were not observed in one session."}


def add_unmatched_active_sprite(project):
    original = project / "assets/Textures/VariantSwatches.png"
    sprite = original.with_name("UnmatchedActive.png")
    guid = "((" + ", ".join(map(str, UUID("b825597d-ddc2-4d58-9d3d-9aa28ed7e651").bytes)) + "))"
    shutil.copyfile(original, sprite)
    source_meta = original.with_suffix(".png.meta").read_text(encoding="utf-8")
    match = re.search(r"guid: (\(\([^\n]+?\)\))", source_meta)
    require(match, "fixture sprite GUID absent")
    old_guid = match[1]
    sprite.with_suffix(".png.meta").write_text(source_meta.replace(old_guid, guid, 1), encoding="utf-8")
    asset = project / "assets/Tiles/V.ruletilevariant.ron"
    text = asset.read_text(encoding="utf-8")
    old = f'(rule_id: 20, sprite: (guid: {old_guid}, slice_id: 6, path: "assets/Textures/VariantSwatches.png"))'
    new = old.replace(old_guid, guid).replace(original.name, sprite.name)
    require(text.count(old) == 1, "fixture V override for active rule 20 changed")
    asset.write_text(text.replace(old, new), encoding="utf-8")
    return sprite.relative_to(project).as_posix()


def windows_package(replay, project, package, baseline, repaged):
    cli = replay.bins["me-cli"]
    shutil.copytree(repaged / "assets/Atlases", project / "assets/Atlases", dirs_exist_ok=True)
    active_sprite = add_unmatched_active_sprite(project)
    replay.run("cook-package-input", cli, "cook", project)
    replay.run("windows-build", cli, "build", project, "--target", "windows", "--out", package)
    player = package / replay.bins["me-player"].name
    sha = digest(player)
    require(sha == digest(replay.bins["me-player"]), "packaged executable differs from frozen Player")
    manifest = package / "build-manifest.ron"
    shutil.copy2(manifest, replay.out / "build-manifest.ron")
    package_fs = filesystem_path(package)
    payload = {path.relative_to(package_fs).as_posix(): digest(path) for path in sorted(package_fs.rglob("*")) if path.is_file()}
    (replay.out / "package-payload.json").write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    for item in ("assets/Tiles/A.ruletile.ron", "assets/Tiles/V.ruletilevariant.ron", "assets/Tiles/V2.ruletilevariant.ron",
                 "assets/Textures/VariantSwatches.png", active_sprite):
        for suffix in ("", ".meta"):
            path = f"{item}{suffix}"
            require(payload.get(path) == digest(project / path), f"package changed or lost {path}")
    require(active_sprite in manifest.read_text(encoding="utf-8"), "unmatched active override absent from build manifest")
    frame, log = replay.capture("windows-package", package, scene=None, packaged=True)
    page = orange_page(package, log)
    removed = page.relative_to(package_fs).as_posix()
    page_bytes = page.read_bytes()
    page.unlink()
    try:
        fallback, log = replay.capture("windows-package-missing-page", package, scene=None, packaged=True)
    finally:
        page.write_bytes(page_bytes)
    require(re.search(r"^Tilemap Player sprite: .*\bslice=5 mode=fallback ", log, re.M), "packaged Player missed orange fallback")
    preserved = replay.out / "windows-package"
    shutil.copytree(filesystem_path(package), filesystem_path(preserved))
    return {"max_channel_delta": same_frame(frame, baseline), "missing_page_delta": same_frame(fallback, baseline),
            "removed_page": removed, "player_sha256": sha, "payload_files": len(payload), "preserved_package": str(preserved)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("editor", "player", "cli", "candidate", "output", "author-receipt", "old-base-frame"):
        parser.add_argument(f"--{name}", type=Path, required=name in {"editor", "player", "cli", "candidate"})
    args = parser.parse_args()
    name = f"rv-{uuid4().hex[:8]}"
    tmp = PROOF / name
    out = (args.output or PROOF).resolve() / name
    out.mkdir(parents=True)
    bins = {f"me-{key}": getattr(args, key).resolve() for key in ("editor", "player", "cli")}
    replay = Replay(out, bins, args.candidate.resolve())
    replay.report["driver_sha256"] = digest(Path(__file__))
    replay.report["repro"] = ["crew-build", "--", "python", "-B", *sys.argv]
    try:
        frozen_inputs(replay, args.candidate)
        cases = author(replay, args.author_receipt)
        prepared = tmp / "cases"
        case_names = ("legal", "dormant-invalid", "atlas-repage", *BAD_CASES)
        replay.run("prepare", sys.executable, "-B", FIXTURE / "tools/prepare_cases.py", "--output", prepared,
                   *(arg for item in case_names for arg in ("--case", item)))
        replay.run("check-prepared", sys.executable, "-B", FIXTURE / "tools/check_cases.py", prepared)
        shutil.copy2(prepared / "cases.json", out / "case-inputs.json")
        project = prepared / "legal/project"
        replay.check("RV-01: initial pixels", lambda: initial(replay, project, cases))
        replay.check("RV-01: Player predicate matrix", lambda: predicates(replay, project))
        baseline = out / "player-main.png"
        for case in ("RV-02", "RV-03", "RV-06"):
            replay.check(f"{case}: Editor authoring", lambda: check_author(cases, case))
        replay.check("RV-02: Player snapshots", lambda: rule_order(replay, project, author_case(cases, "RV-02")))
        replay.check("RV-03: Player snapshots", lambda: seam_states(replay, project, author_case(cases, "RV-03")))
        editor_baseline = Path(cases["RV-02"]["artifacts"]) / "initial-game.png"
        replay.check("RV-04: atlas and missing-page", lambda: atlas_repage(replay, prepared / "atlas-repage/project", baseline, editor_baseline))
        for bad in BAD_CASES:
            replay.check(f"RV-05: {bad}", lambda: rejected_reference(replay, bad, prepared / bad / "project"))
        replay.check("RV-06: Player reopened", lambda: reopened(replay, cases))
        replay.check("RV-07: isolated Windows package", lambda: windows_package(replay, prepared / "dormant-invalid/project",
                                                                                  tmp / "package", baseline, prepared / "atlas-repage/project"))
        if args.old_base_frame:
            replay.check("RV-07: original RuleTile frame", lambda: {"max_channel_delta": same_frame(
                replay.capture("player-base-only", project, scene=BASE)[0], args.old_base_frame.resolve())})
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        replay.report["error"] = str(error)
        print(str(error), file=sys.stderr)
    finally:
        package = tmp / "package"
        if package.exists():
            replay.report["package_path"] = str(package)
        passed = not ({"error", "cleanup_error"} & replay.report.keys()) and all(row["passed"] for row in replay.report["results"].values())
        replay.report["exit"] = int(not passed)
        path = out / "replay-report.json"
        path.write_text(json.dumps(replay.report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        print(path)
    return int(not passed)


if __name__ == "__main__":
    sys.exit(main())

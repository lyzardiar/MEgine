#!/usr/bin/env python3
"""Independently reconcile additive probe evidence from frozen executables."""
import argparse
import json
import shutil
import sys
from pathlib import Path, PureWindowsPath

from verify_scene_startup import execute, file_sha256, run_startup_checks

STEPS = {
    "A1": "startup increment-main load-by-index",
    "A2": "duplicate-load load-main-as-additive occupied-slot unload-and-reentry unload-empty-slot",
    "A3": "reload-by-path unload-again load-third-cycle unload-third-cycle",
    "A4": "missing-scene-file missing-dependency corrupt-asset host-load-preflight-failure load-for-unload-preflight host-unload-preflight-failure unload-after-rejected-preflight",
    "A5": "load-for-callback-rollback throwing-callback increment-preserved-main single-failure-with-additive single-success-with-additive single-return load-for-stop editor-stop",
}
INIT = ["awake:Outpost", "enable:Outpost", "start:Outpost", "firstTick:Outpost"]
LOAD = ["awake:Additive", "enable:Additive", "start:Additive", "firstTick:Additive"]
UNLOAD = ["disable:Additive", "destroy:Additive", "reentry:false,false,false"]
DESTROY = ["disable:Outpost", "destroy:Outpost"]
ERRORS = {"load-main-as-additive":"AdditiveTargetIsMain", "occupied-slot":"AdditiveSlotOccupied", "missing-scene-file":"SceneFileMissing", "missing-dependency":"SceneCorruptOrUnsupported", "corrupt-asset":"SceneCorruptOrUnsupported", "host-load-preflight-failure":"SceneCorruptOrUnsupported", "host-unload-preflight-failure":"SceneCorruptOrUnsupported", "single-failure-with-additive":"SceneFileMissing"}
PRESERVE = set(ERRORS) | {"duplicate-load", "unload-empty-slot", "throwing-callback"}
UNLOAD_STEPS = {"unload-and-reentry", "unload-again", "unload-third-cycle", "unload-after-rejected-preflight"}
MEMBERS = {"": 100, " Child": 101, " Camera": 102, " Texture 103": 103, " Texture 104": 104}
OUTPOST = "assets/scenes/Outpost.mscene.ron"
ADDITIVE = "assets/scenes/Additive.mscene.ron"
SANCTUM = "assets/scenes/Sanctum.mscene.ron"
ERROR_PATHS = {
    "missing-scene-file": "assets/scenes/MissingFile.mscene.ron",
    "missing-dependency": "assets/scenes/MissingDependency.mscene.ron",
    "corrupt-asset": "assets/scenes/CorruptAsset.mscene.ron",
    "single-failure-with-additive": "assets/scenes/MissingFile.mscene.ron",
}
ERROR_ASSETS = {"missing-dependency": "assets/textures/missing.png", "corrupt-asset": "assets/textures/corrupt.png"}
ERROR_CAUSES = {"missing-dependency": "missing Sprite source or sidecar", "corrupt-asset": "image decode error"}
FAILURES = (OSError, ValueError, KeyError, TypeError, IndexError, AttributeError, RuntimeError)

def require(condition, message):
    if not condition: raise ValueError(message)

def trace(row):
    return [e["message"][len("additive-probe:"):] for e in row["events"] if e["message"].startswith("additive-probe:") and not e["message"].startswith("additive-probe:api:")]


def layout(state, *scenes):
    entities = state["entities"]
    fixture_names = {name for name in entities if name.split(" ", 1)[0] in {"Outpost", "Additive", "Sanctum"}}
    require(fixture_names == {scene + suffix for scene in scenes for suffix in MEMBERS}, "fixture entity layout drift")
    generations = set()
    for scene in scenes:
        root = entities[scene]
        generation = root["instanceGeneration"]
        require(generation not in generations, "scene generation collision")
        generations.add(generation)
        for suffix, local_id in MEMBERS.items():
            member = entities[scene + suffix]
            require(member["localId"] == local_id and member["instanceGeneration"] == generation, "scene local identity drift")
            if scene != "Additive":
                require(member["recordId"] == local_id, "main record identity drift")
            if suffix in {" Child", " Texture 103", " Texture 104"}:
                require(member["parentHandle"] == root["handle"], "scene parent reference drift")


def slots(state):
    values = {tuple(slot) for slot in state["residency"]}
    require(len(values) == len(state["residency"]), "duplicate texture slot")
    return values

def reconcile_render(directory):
    base = json.loads((directory / "render/base/render-residency.json").read_text(encoding="utf-8"))
    shared = json.loads((directory / "render/shared/render-residency.json").read_text(encoding="utf-8"))
    require(len(base) == 2 and [r["scene"] for r in base] == ["Sanctum", "Outpost"], "base round trip missing")
    require(all(r["resident_count"] == 1 and len(r["slots"]) == 1 and r["entities"] > 0 for r in base) and base[0]["slots"] != base[1]["slots"], "base exclusive texture drift")
    require(all(pixel_matches(row["badge_rgba"], badge(row["scene"])) for row in base), "base badge pixels drift")
    require(shared["upload_error"]["code"] == "SceneCorruptOrUnsupported" and "scene texture upload" in shared["upload_error"]["message"] and shared["failure_active_scene"] == "assets/scenes/Outpost.mscene.ron" and shared["failure_on_destroy_calls"] == 0 and shared["failure_identical_frame"] is True and shared["clicks_after_failure"] == 2, "GPU failure state drift")
    slot = shared["shared_slot"]
    previous = shared["failure_identical_slots"]
    require(len(previous) == 2 and slot in previous, "initial shared texture missing")
    steps = shared["steps"]
    require(len(steps) == 8, "shared round trips missing")
    counts = {}
    for i, row in enumerate(steps):
        name = ("Sanctum", "Outpost")[i % 2]
        require(row["scene"] == name and row["resident_count"] == 2 and len(row["slots"]) == 2 and slot in row["slots"], "shared residency drift")
        require([x for x in previous if x in row["slots"]] == [slot] and len({tuple(x) for x in row["slots"]}) == 2, "exclusive texture not released")
        require(row["entities"] > 0 and counts.setdefault(name, row["entities"]) == row["entities"], "entity count grew")
        require(pixel_matches(row["badge_rgba"], badge(name)) and pixel_matches(row["shared_rgba"], [80, 205, 122, 255]), "render pixels drift")
        previous = row["slots"]


def badge(scene):
    return [233, 41, 85, 255] if scene == "Sanctum" else [36, 127, 255, 255]


def pixel_matches(actual, expected):
    return len(actual) == len(expected) and all(abs(a - b) <= 3 for a, b in zip(actual, expected))

def cooked_path(path):
    return str(Path(path).with_suffix(".bin").as_posix())


def scene_matches(scene, path, index, packaged):
    allowed = (path, cooked_path(path)) if packaged else (path,)
    return scene["path"] in allowed and scene["name"] == Path(path).name.split(".")[0] and scene["buildIndex"] == index


def reconcile(report, role, package=None):
    require(report.get("schemaVersion") == 1 and report.get("host") == role and report.get("passed") is True, "invalid report header")
    expected = [(case, name) for case, names in STEPS.items() for name in names.split()]
    rows = report["steps"]
    require([(r["case"], r["step"]) for r in rows] == expected, "missing, duplicate or reordered steps")
    # Packaged Player exposes the catalog's source path even when it loads the archive.
    dependency = next(row for row in rows if row["step"] == "missing-dependency")
    dependency_path = dependency["after"]["runtimeError"]["path"].replace("\\", "/")
    packaged = role == "player" and (package is not None or rows[0]["after"]["main"]["path"] == cooked_path(OUTPOST)
                                    or dependency_path == cooked_path(ERROR_PATHS["missing-dependency"]))
    retired_handles, retired_generations = set(), set()
    previous = None
    for row in rows:
        name = row["step"]
        require(row["ok"] is True, name + ": probe failed")
        before, after = row["before"], row["after"]
        if name == "editor-stop":
            require(before["runtime"] == previous, "stop runtime drift")
            if role == "editor":
                require(row.get("applicable") is True and before["edit"] == after["edit"] and after["runtimeActive"] is False, "editor stop drift")
                edit = before["edit"]
                require(edit["document"] == OUTPOST and edit["dirty"] is True and edit["undoDepth"] >= 1 and edit["selected"] is not None and edit["snapshot"] is not None, "editor stop fixture drift")
                require(trace(row) == UNLOAD + DESTROY, "stop event order")
            else: require(row.get("applicable") is False and after.get("applicable") is False, "player stop applicability")
            continue
        require(before == previous, name + ": discontinuous state")
        entities = after["entities"]
        require(len({e["recordId"] for e in entities.values()}) == len(entities) and all(e["recordId"] is not None for e in entities.values()), name + ": record identity collision")
        require(all(e["handle"] and e["instanceGeneration"] is not None for e in entities.values()), name + ": missing identity")
        require(len({e["handle"] for e in entities.values()}) == len(entities), name + ": live handle collision")
        require(type(after["entityCount"]) is int and after["entityCount"] >= len(entities), name + ": invalid live entity count")
        faults = [event for event in row["events"] if event.get("faultKind") is not None]
        if name == "throwing-callback":
            require(len(faults) == 1 and "ADDITIVE_PROBE_CALLBACK_ROLLBACK" in faults[0]["message"] and after["runtimeError"] is None, name + ": callback fault drift")
        else:
            require(not faults, name + ": unexpected script fault")
        if name in PRESERVE:
            expected = dict(before, runtimeError=after["runtimeError"]) if name in ERRORS else before
            require(expected == after, name + ": state drift")
            require(trace(row) == [], name + ": unexpected lifecycle events")
        if name in ERRORS:
            error = after["runtimeError"]
            require(error["code"] == ERRORS[name], name + ": wrong error")
            if name in ERROR_PATHS:
                expected_path = cooked_path(ERROR_PATHS[name]) if packaged else ERROR_PATHS[name]
                actual_path = error["path"].replace("\\", "/")
                absolute_match = actual_path == (package / expected_path).as_posix() if package else (
                    (actual_path.startswith("/") or PureWindowsPath(actual_path).is_absolute()) and actual_path.endswith("/" + expected_path)
                )
                require(actual_path == expected_path or absolute_match, name + ": wrong error path")
            if name in ERROR_ASSETS:
                message = error["message"].replace("\\", "/")
                require(ERROR_ASSETS[name] in message and ERROR_CAUSES[name] in message, name + ": wrong asset diagnostic")
            if name.startswith("host-"):
                require("injected" in error["message"].lower(), name + ": missing injected failure")
        if name == "startup":
            layout(after, "Outpost")
            require(scene_matches(after["main"], OUTPOST, 0, packaged) and after["additive"] is None and after["mainScriptCount"] == 0 and after["runtimeError"] is None, "startup state drift")
            main_slots = slots(after)
            require(len(main_slots) == 2 and trace(row) == INIT, "startup residency or event order")
        if name in {"increment-main", "increment-preserved-main"}:
            expected = 1 if name == "increment-main" else 2
            require(after["mainScriptCount"] == before["mainScriptCount"] + 1 == expected, name + ": counter drift")
            require(dict(before, mainScriptCount=expected) == after, name + ": state drift")
            require(trace(row) == [f"count:Outpost:{expected}"], name + ": counter event drift")
        if (name.startswith("load-") and name not in ERRORS) or name == "reload-by-path":
            require(trace(row) == LOAD, name + ": load event order")
            layout(after, "Outpost", "Additive")
            added = entities.keys() - before["entities"].keys()
            require(added == {"Additive" + suffix for suffix in MEMBERS} and after["entityCount"] - before["entityCount"] == 5, name + ": expected 5 additional live entities")
            require(all(entities[k]["handle"] not in retired_handles and entities[k]["instanceGeneration"] not in retired_generations for k in added), name + ": retired identity reused")
            require(after["mainScriptCount"] == before["mainScriptCount"] and after["main"] == before["main"] and after["revision"] == before["revision"] and all(entities.get(k) == v for k, v in before["entities"].items()), name + ": main state drift")
            require(before["additive"] is None and scene_matches(after["additive"], ADDITIVE, 1, packaged) and after["runtimeError"] is None and len(slots(after)) == 3 and slots(before) < slots(after), name + ": additive slot or residency drift")
        if name in UNLOAD_STEPS:
            require(trace(row) == UNLOAD, name + ": unload event order")
            layout(after, "Outpost")
            removed = before["entities"].keys() - entities.keys()
            require(removed == {"Additive" + suffix for suffix in MEMBERS} and before["entityCount"] - after["entityCount"] == 5, name + ": expected 5 fewer live entities")
            retired_handles.update(before["entities"][k]["handle"] for k in removed)
            retired_generations.update(before["entities"][k]["instanceGeneration"] for k in removed)
            require(after["mainScriptCount"] == before["mainScriptCount"] and after["main"] == before["main"] and after["revision"] == before["revision"] and all(before["entities"].get(k) == v for k, v in entities.items()), name + ": main state drift")
            require(before["additive"]["name"] == "Additive" and after["additive"] is None and after["runtimeError"] is None and slots(after) == main_slots, name + ": unload slot or residency drift")
        if name in {"single-success-with-additive", "single-return"}:
            into_sanctum = name == "single-success-with-additive"
            scene, path, index = ("Sanctum", SANCTUM, 2) if into_sanctum else ("Outpost", OUTPOST, 0)
            expected = UNLOAD + DESTROY + [event.replace("Outpost", scene) for event in INIT] if into_sanctum else ["disable:Sanctum", "destroy:Sanctum"] + INIT
            layout(after, scene)
            require(trace(row) == expected, name + ": Single event order")
            require(scene_matches(after["main"], path, index, packaged) and after["additive"] is None and after["mainScriptCount"] == 0 and after["runtimeError"] is None, name + ": Single state drift")
            require(len(slots(after)) == 2 and len(slots(after) & slots(before)) == 1, name + ": Single residency drift")
            require(not ({e["handle"] for e in before["entities"].values()} & {e["handle"] for e in entities.values()}), name + ": Single reused a live handle")
            if not into_sanctum:
                main_slots = slots(after)
        previous = after

def read_report(path):
    require(path.is_file(), f"missing report: {path}")
    return json.loads(path.read_text(encoding="utf-8"))


def reconcile_single(directory, role):
    checks = read_report(directory / "single-checks.json")
    require(checks["failure_codes"] == ["SceneNotFound", "SceneDisabled", "SceneCorruptOrUnsupported"] and checks["failure_on_destroy_calls"] == 0 and checks["clicks_after_failures"] == 2, "C4 Single failure state drift")
    require(checks["successful_outpost_on_destroy_calls"] == 1 and checks["clicks_after_return"] == 0 and checks["round_trip_entities"] > 0 and checks["index_forward_path_return_guid_forward"] is True, "C5 Single return state drift")
    if role == "editor":
        stop = read_report(directory / "editor-stop.json")
        document = stop["edit_document"].replace("\\", "/")
        require(stop["dirty"] is True and stop["undo_depth"] == 1 and stop["sanctum_remaining"] is False and stop["selected"] and document.endswith("/" + OUTPOST), "C6 Editor Stop drift")


def probe(command, log, reports, validate):
    row = {"command": command, "reports": [str(path) for path in reports], "passed": False}
    try:
        for path in reports:
            path.unlink(missing_ok=True)
        execute(command, log, row)
        for path in reports:
            require(path.is_file(), f"missing report: {path}")
        validate()
        row["reportSha256"] = {str(path): file_sha256(path) for path in reports}
        row["passed"] = True
    except FAILURES as exc:
        row["reason"] = str(exc)
    return row


def prepare_package_faults(package, destination):
    require(not destination.is_relative_to(package), "fault copy must be outside the original package")
    missing_scene = cooked_path(ERROR_PATHS["missing-scene-file"])
    missing_asset = ERROR_ASSETS["missing-dependency"]
    corrupt_asset = ERROR_ASSETS["corrupt-asset"]
    removed = [missing_scene, missing_asset, missing_asset + ".meta"]
    for path in ["meproject.ron", "build-manifest.ron", *removed, corrupt_asset, corrupt_asset + ".meta",
                 *(cooked_path(path) for path in (OUTPOST, ADDITIVE, SANCTUM, *ERROR_PATHS.values()))]:
        require((package / path).is_file(), f"healthy cooked fixture is missing {path}")
    shutil.copytree(package, destination, ignore=shutil.ignore_patterns("*.pdb"))
    for path in removed:
        (destination / path).unlink()
    (destination / corrupt_asset).write_bytes(b"invalid PNG for the additive scene probe")
    return {"removed": removed, "corrupted": [corrupt_asset]}


def run_package(package, output):
    package, output = package.resolve(), output.resolve()
    require(not output.is_relative_to(package), "output must be outside the original package")
    output.mkdir(parents=True, exist_ok=True)
    destination = output / "package-faults"
    summary = {"package": str(package), "fixture": str(destination), "passed": False}
    try:
        binary_name = "me-player.exe" if sys.platform == "win32" else "me-player"
        fingerprint = file_sha256(package / binary_name)
        summary["faults"] = prepare_package_faults(package, destination)
        binary = destination / binary_name
        require(file_sha256(binary) == fingerprint, "fault copy Player differs from the packaged Player")
        summary["playerSha256"] = fingerprint
        report = output / "verification.json"
        command = [str(binary), "--nographics", "--verify-additive-scene", str(output), "--project", str(destination)]
        summary["additive"] = probe(command, output / "packaged-additive", [report], lambda: reconcile(read_report(report), "player", destination))
        summary["passed"] = summary["additive"]["passed"]
    except FAILURES as exc:
        summary["reason"] = str(exc)
    path = output / "summary.json"
    path.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"Packaged additive verification {'passed' if summary['passed'] else 'failed'}: {path}")
    return int(not summary["passed"])


def run(candidate, output):
    candidate, output = candidate.resolve(), output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    results = []
    for role in ("editor", "player"):
        binary = candidate / ("me-" + role + (".exe" if sys.platform == "win32" else ""))
        directory = output / role
        directory.mkdir(exist_ok=True)
        result = {"host": role, "binary": str(binary)}
        results.append(result)
        try:
            result["sha256"] = file_sha256(binary)
        except OSError as exc:
            result["reason"] = str(exc)
            continue
        additive = [str(binary), "--nographics", "--verify-additive-scene", str(directory)]
        if role == "player":
            additive += ["--project", str(output / "editor/sandbox")]
        report = directory / "verification.json"
        result["additive"] = probe(additive, directory / "additive", [report], lambda: reconcile(read_report(report), role))
        single = output / (role + "-single")
        single.mkdir(exist_ok=True)
        command = [str(binary), "--nographics", "--verify-project-scene-list", str(single)]
        reports = [single / "single-checks.json"]
        if role == "editor":
            reports += [single / "editor-stop.json", single / "sandbox/meproject.ron", single / "legacy-catalog/sandbox/meproject.ron", single / "reordered/sandbox/meproject.ron"]
        result["single"] = probe(command, single / "single", reports, lambda: reconcile_single(single, role))
        reports = [single / folder / "render-residency.json" for folder in ("render/base", "render/shared")]
        result["render"] = probe(command + ["--verify-single-render-residency"], single / "render", reports, lambda: reconcile_render(single))

    editor_single = results[0].get("single", {}).get("passed", False)
    for result in results:
        if "sha256" not in result:
            continue
        role = result["host"]
        result["startup"] = run_startup_checks(Path(result["binary"]), role, output / "editor-single", output / (role + "-startup"), editor_single)
        try:
            require(file_sha256(Path(result["binary"])) == result["sha256"], "candidate binary changed during verification")
        except FAILURES as exc:
            result["reason"] = str(exc)
    passed = all("reason" not in host and all(host[key]["passed"] for key in ("additive", "single", "render"))
                 and all(row["passed"] for row in host["startup"]) for host in results)
    summary = {"hosts": results, "passed": passed}
    path = output / "summary.json"
    path.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"Scene verification {'passed' if passed else 'failed'}: {path}")
    return 0 if passed else 1

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("candidate", type=Path, nargs="?")
    parser.add_argument("--output", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--reconcile", nargs=2, type=Path, metavar=("EDITOR_JSON", "PLAYER_JSON"))
    mode.add_argument("--package", type=Path, help="run Player A1-A5 on a fault-injected copy of a healthy cooked fixture")
    args = parser.parse_args()
    if args.reconcile:
        if args.candidate or args.output:
            parser.error("--reconcile cannot be combined with candidate launch options")
        failed = False
        for role, path in zip(("editor", "player"), args.reconcile):
            try:
                reconcile(read_report(path), role)
                print(f"{role}: A1-A5 passed ({file_sha256(path)})")
            except FAILURES as exc:
                failed = True
                print(f"{role}: {exc}", file=sys.stderr)
        return int(failed)
    if args.package is not None:
        if args.candidate is not None or args.output is None:
            parser.error("--package requires --output and cannot be combined with candidate")
        try:
            return run_package(args.package, args.output)
        except FAILURES as exc:
            print(str(exc), file=sys.stderr)
            return 1
    if args.candidate is None or args.output is None:
        parser.error("candidate and --output are required to launch probes")
    return run(args.candidate, args.output)

if __name__ == "__main__": sys.exit(main())

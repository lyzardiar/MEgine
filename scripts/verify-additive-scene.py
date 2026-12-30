#!/usr/bin/env python3
"""Independently reconcile additive probe evidence from frozen executables."""
import argparse
import json
import os
import re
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
RENDER_STEPS_ENV = "MEGINE_VERIFY_SCENE_SWITCH_STEPS"
RENDER_STEPS_DEFAULT = 8
RENDER_STEPS_MAX = 100
RENDER_SCENES = ("Sanctum", "Outpost")
RENDER_REPORTS = ("render/base/render-residency.json", "render/shared/render-residency.json", "render/shared/render-residency-steps.jsonl")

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

def configured_render_steps():
    value = os.environ.get(RENDER_STEPS_ENV, str(RENDER_STEPS_DEFAULT))
    message = f"{RENDER_STEPS_ENV} must be an even integer from 2 to {RENDER_STEPS_MAX}"
    require(re.fullmatch(r"\+?[0-9]+", value), message)
    digits = value.lstrip("+0")
    require(0 < len(digits) <= len(str(RENDER_STEPS_MAX)), message)
    steps = int(digits)
    require(2 <= steps <= RENDER_STEPS_MAX and steps % 2 == 0, message)
    return steps


def render_json(text):
    def unique_object(pairs):
        result = dict(pairs)
        require(len(result) == len(pairs), "duplicate JSON object key in render evidence")
        return result

    def reject_constant(value):
        raise ValueError(f"invalid JSON constant in render evidence: {value}")

    return json.loads(text, object_pairs_hook=unique_object, parse_constant=reject_constant)


def render_slot(value):
    require(type(value) is list and len(value) == 2, "invalid texture slot")
    index, generation = value
    require(type(index) is int and 0 < index < 2**16 and type(generation) is int and 0 < generation < 2**64, "invalid texture slot or generation")
    return index, generation


def render_slots(values, count):
    require(type(values) is list and len(values) == count, "wrong number of resident texture slots")
    slots = {render_slot(value) for value in values}
    require(len({index for index, _ in slots}) == count, "duplicate resident slot index")
    return slots


def render_memory(value):
    if value is None:
        return None
    require(type(value) is dict and set(value) == {"allocated_bytes", "reserved_bytes"}, "invalid GPU memory record")
    allocated, reserved = value["allocated_bytes"], value["reserved_bytes"]
    require(type(allocated) is int and type(reserved) is int and 0 <= allocated <= reserved < 2**64, "invalid GPU memory byte counters")
    return allocated


def reconcile_render(directory, expected_steps=RENDER_STEPS_DEFAULT):
    require(type(expected_steps) is int and 2 <= expected_steps <= RENDER_STEPS_MAX and expected_steps % 2 == 0, "invalid expected render step count")
    base_path, shared_path, progress_path = (directory / path for path in RENDER_REPORTS)
    base = render_json(base_path.read_text(encoding="utf-8"))
    shared = render_json(shared_path.read_text(encoding="utf-8"))
    require(type(base) is list and [r["scene"] for r in base] == list(RENDER_SCENES), "base round trip missing")
    base_slots, base_entities = [], {}
    for row in base:
        name, entities = row["scene"], row["entities"]
        require(type(row["resident_count"]) is int and row["resident_count"] == 1 and type(entities) is int and entities > 0, "base scene counts drift")
        require(pixel_matches(row["badge_rgba"], badge(name)), "base badge pixels drift")
        base_slots.append(render_slots(row["slots"], 1))
        base_entities[name] = entities
    require(base_slots[0] != base_slots[1], "base exclusive texture drift")

    error, counter = shared["upload_error"], shared["clicks_after_failure"]
    require(error["code"] == "SceneCorruptOrUnsupported" and "scene texture upload" in error["message"]
            and "exceeds device bounds" in error["message"] and shared["failure_active_scene"] == OUTPOST
            and type(shared["failure_on_destroy_calls"]) is int and shared["failure_on_destroy_calls"] == 0
            and shared["failure_identical_frame"] is True and type(counter) in (int, float) and counter == 2, "GPU failure state drift")
    slot = render_slot(shared["shared_slot"])
    previous = render_slots(shared["failure_identical_slots"], 2)
    require(slot in previous, "initial shared texture missing")
    steps = shared["steps"]
    require(type(shared["requested_steps"]) is int and shared["requested_steps"] == expected_steps
            and type(steps) is list and len(steps) == expected_steps, "wrong requested or recorded render step count")
    baselines = shared["scene_baselines"]
    require(type(baselines) is dict and set(baselines) == set(RENDER_SCENES), "missing scene baselines")
    allocated_by_scene = {}
    for name, baseline in baselines.items():
        require(type(baseline["entities"]) is int and baseline["entities"] == base_entities[name] + 1
                and type(baseline["resident_count"]) is int and baseline["resident_count"] == 2, f"{name}: invalid scene baseline counts")
        allocated_by_scene[name] = render_memory(baseline["memory"])
    require(len({value is not None for value in allocated_by_scene.values()}) == 1, "GPU allocator availability differs between scene baselines")

    with progress_path.open(encoding="utf-8") as progress:
        for i, row in enumerate(steps, 1):
            line = progress.readline()
            require(line.endswith("\n"), f"render JSONL missing or incomplete step {i}")
            require(json.dumps(render_json(line), sort_keys=True) == json.dumps(row, sort_keys=True), f"render JSONL differs at step {i}")
            name = RENDER_SCENES[(i - 1) % 2]
            require(type(row["step"]) is int and row["step"] == i and row["scene"] == name, f"render step {i}: wrong number or scene order")
            baseline = baselines[name]
            require(type(row["resident_count"]) is int and row["resident_count"] == baseline["resident_count"]
                    and type(row["entities"]) is int and row["entities"] == baseline["entities"], f"render step {i}: scene counts drift")
            current = render_slots(row["slots"], baseline["resident_count"])
            require(previous & current == {slot}, f"render step {i}: shared or exclusive residency drift")
            retired = render_slot(row["previous_exclusive_slot"])
            exclusive = render_slot(row["exclusive_slot"])
            require(previous - {slot} == {retired} and current - {slot} == {exclusive} and exclusive[1] > retired[1], f"render step {i}: exclusive generation drift")
            require(row["previous_script_slot_released"] is True and type(row["outpost_on_destroy_calls"]) is int
                    and row["outpost_on_destroy_calls"] == int(name == "Sanctum"), f"render step {i}: script release drift")
            require(pixel_matches(row["badge_rgba"], badge(name)) and pixel_matches(row["shared_rgba"], [80, 205, 122, 255]), f"render step {i}: pixels drift")
            memory = row["gpu_memory"]
            allocated = render_memory(memory)
            first = allocated_by_scene[name]
            require((allocated is None) == (first is None), f"render step {i}: GPU allocator availability changed")
            if i <= len(RENDER_SCENES):
                require(memory == baseline["memory"], f"render step {i}: first sample differs from scene baseline")
            elif first is not None:
                require(allocated <= first, f"render step {i}: GPU allocated bytes grew")
            previous = current
        require(not progress.readline(), "render JSONL contains extra steps")
    return baselines


def reconcile_render_hosts(editor, player):
    for name in RENDER_SCENES:
        for field in ("entities", "resident_count"):
            require(editor[name][field] == player[name][field], f"{name}: Editor and Player {field} differ")


def badge(scene):
    return [233, 41, 85, 255] if scene == "Sanctum" else [36, 127, 255, 255]


def pixel_matches(actual, expected):
    return type(actual) is list and len(actual) == len(expected) and all(type(a) is int and 0 <= a <= 255 and abs(a - b) <= 3 for a, b in zip(actual, expected))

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
        details = validate()
        if details is not None:
            row["details"] = details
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


def run(candidate, output, render_steps=RENDER_STEPS_DEFAULT):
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
        reports = [single / path for path in RENDER_REPORTS]
        result["render"] = probe(command + ["--verify-single-render-residency"], single / "render", reports, lambda: reconcile_render(single, render_steps))

    render_pair = {"requestedSteps": render_steps, "passed": False}
    try:
        require(all(host.get("render", {}).get("passed") for host in results), "both render probes must pass")
        reconcile_render_hosts(*(host["render"]["details"] for host in results))
        render_pair["passed"] = True
    except FAILURES as exc:
        render_pair["reason"] = str(exc)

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
    passed = render_pair["passed"] and all("reason" not in host and all(host[key]["passed"] for key in ("additive", "single", "render"))
                                          and all(row["passed"] for row in host["startup"]) for host in results)
    summary = {"hosts": results, "renderPair": render_pair, "passed": passed}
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
    mode.add_argument("--reconcile-render", nargs=2, type=Path, metavar=("EDITOR_OUTPUT", "PLAYER_OUTPUT"), help="check two Single render reports and their JSONL without launching the hosts")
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
    try:
        render_steps = configured_render_steps()
    except ValueError as exc:
        parser.error(str(exc))
    if args.reconcile_render:
        if args.candidate is not None or args.output is not None:
            parser.error("--reconcile-render cannot be combined with candidate launch options")
        editor, player = args.reconcile_render
        if editor.resolve() == player.resolve():
            parser.error("--reconcile-render requires separate Editor and Player output directories")
        reports = {}
        for role, directory in zip(("editor", "player"), args.reconcile_render):
            try:
                reports[role] = reconcile_render(directory, render_steps)
            except FAILURES as exc:
                print(f"{role}: {exc}", file=sys.stderr)
        if len(reports) != 2:
            return 1
        try:
            reconcile_render_hosts(reports["editor"], reports["player"])
        except FAILURES as exc:
            print(str(exc), file=sys.stderr)
            return 1
        for role, baseline in reports.items():
            memory = "available" if baseline["Outpost"]["memory"] is not None else "unavailable"
            print(f"{role}: {render_steps} switches, {render_steps // 2} round trips, GPU allocator data {memory}")
        return 0
    if args.candidate is None or args.output is None:
        parser.error("candidate and --output are required to launch probes")
    return run(args.candidate, args.output, render_steps)

if __name__ == "__main__": sys.exit(main())

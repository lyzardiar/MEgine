#!/usr/bin/env python3
"""Independently reconcile additive probe evidence from frozen executables."""
import argparse
import copy
import hashlib
import json
import subprocess
import sys
from pathlib import Path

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

def require(condition, message):
    if not condition: raise ValueError(message)

def trace(row):
    return [e["message"][len("additive-probe:"):] for e in row["events"] if e["message"].startswith("additive-probe:") and not e["message"].startswith("additive-probe:api:")]

def reconcile(report, role):
    require(report.get("schemaVersion") == 1 and report.get("host") == role and report.get("passed") is True, "invalid report header")
    expected = [(case, name) for case, names in STEPS.items() for name in names.split()]
    rows = report["steps"]
    require([(r["case"], r["step"]) for r in rows] == expected, "missing, duplicate or reordered steps")
    retired = []
    previous = None
    for row in rows:
        name = row["step"]
        require(row["ok"] is True, name + ": probe failed")
        before, after = row["before"], row["after"]
        if name == "editor-stop":
            require(before["runtime"] == previous, "stop runtime drift")
            if role == "editor":
                require(row.get("applicable") is True and before["edit"] == after["edit"] and after["runtimeActive"] is False, "editor stop drift")
                require(trace(row) == UNLOAD + DESTROY, "stop event order")
            else: require(row.get("applicable") is False and after.get("applicable") is False, "player stop applicability")
            continue
        require(before == previous, name + ": discontinuous state")
        entities = after["entities"]
        require(len({e["recordId"] for e in entities.values()}) == len(entities) and all(e["recordId"] is not None for e in entities.values()), name + ": record identity collision")
        require(all(e["handle"] and e["instanceGeneration"] is not None for e in entities.values()), name + ": missing identity")
        if name in PRESERVE:
            b, a = copy.deepcopy(before), copy.deepcopy(after)
            b["runtimeError"] = a["runtimeError"]
            require(b == a, name + ": state drift")
        if name in ERRORS: require(after["runtimeError"]["code"] == ERRORS[name], name + ": wrong error")
        if name == "startup": require(trace(row) == INIT, "startup event order")
        if name.startswith("load-") or name == "reload-by-path":
            if name not in {"load-main-as-additive"}:
                require(trace(row) == LOAD, name + ": load event order")
                main, overlay = entities["Outpost"], entities["Additive"]
                require(main["localId"] == overlay["localId"] and main["recordId"] != overlay["recordId"] and main["handle"] != overlay["handle"] and main["instanceGeneration"] != overlay["instanceGeneration"], name + ": identity isolation")
                require(all(overlay["handle"] != h and overlay["instanceGeneration"] != g for h, g in retired), name + ": retired identity reused")
                require(after["mainScriptCount"] == before["mainScriptCount"] and all(entities.get(k) == v for k,v in before["entities"].items()), name + ": main state drift")
        if name in {"unload-and-reentry", "unload-again", "unload-third-cycle", "unload-after-rejected-preflight"}:
            require(trace(row) == UNLOAD, name + ": unload event order")
            retired.extend((v["handle"], v["instanceGeneration"]) for k,v in before["entities"].items() if k not in entities)
            require(after["mainScriptCount"] == before["mainScriptCount"] and all(before["entities"].get(k) == v for k,v in entities.items()), name + ": main state drift")
        if name == "single-success-with-additive": require(trace(row) == UNLOAD + DESTROY + ["awake:Sanctum", "enable:Sanctum", "start:Sanctum", "firstTick:Sanctum"] and after["main"]["name"] == "Sanctum" and after["additive"] is None, "Single event order or state")
        if name == "single-return": require(trace(row) == ["disable:Sanctum", "destroy:Sanctum"] + INIT and after["main"]["name"] == "Outpost", "Single return")
        previous = after

def run(candidate, output):
    output.mkdir(parents=True, exist_ok=True)
    results = []
    for role in ("editor", "player"):
        binary = candidate / ("me-" + role + (".exe" if sys.platform == "win32" else ""))
        directory = output / role
        directory.mkdir(parents=True, exist_ok=True)
        report = directory / "verification.json"
        report.unlink(missing_ok=True)
        cmd = [str(binary.resolve()), "--nographics", "--verify-additive-scene", str(directory.resolve())]
        result = {"host":role, "command":cmd, "report":str(report.resolve())}
        try:
            result["sha256"] = hashlib.sha256(binary.read_bytes()).hexdigest()
            proc = subprocess.run(cmd, capture_output=True, text=True, timeout=300)
            (directory / "stdout.log").write_text(proc.stdout, encoding="utf-8")
            (directory / "stderr.log").write_text(proc.stderr, encoding="utf-8")
            result["exitCode"] = proc.returncode
            require(proc.returncode == 0, "subprocess returned nonzero")
            reconcile(json.loads(report.read_text(encoding="utf-8")), role)
            result["additive"] = "pass"
        except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired) as exc:
            result["additive"] = "fail"
            result["reason"] = str(exc)
        results.append(result)
    # The additive probe does not emit the independent Single C matrix evidence.
    summary = {"hosts":results, "singleMatrix":"not executed: C1, C2, C4, C5, C6 require their own evidence", "passed":False}
    (output / "summary.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    return 1

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    return run(args.candidate, args.output)

if __name__ == "__main__": sys.exit(main())

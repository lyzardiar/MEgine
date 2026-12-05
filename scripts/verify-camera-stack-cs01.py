"""Re-evaluate CS-01 captures from a frozen Release candidate without running the hosts."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import subprocess
import sys

from PIL import Image


SPEC = importlib.util.spec_from_file_location("camera_stack", Path(__file__).with_name("verify-camera-stack-2d.py"))
stack = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(stack)
CASES = ("ab", "ba", "masked", "mask-restored")
HOSTS = ("editor", "player")
SIZES = ((320, 180), (400, 240))
ERRORS = (OSError, ValueError, TypeError, KeyError, IndexError, AttributeError, subprocess.SubprocessError)


def evidence_path(evidence):
    path = Path(evidence["path"])
    stack.require(path.is_file(), f"missing evidence: {path}")
    stack.require(stack.sha(path) == evidence["sha256"], f"evidence SHA-256: {path}")
    return path


def shared_candidate(manifest):
    doc = stack.read(manifest)
    source, config, build = doc["source"], doc["configuration"], doc["build"]
    commit = source["commit"]
    stack.require(re.fullmatch(r"[a-f0-9]{40}", commit), "candidate requires a full Git SHA")
    stack.require(stack.git("rev-parse", f"{commit}^{{commit}}").decode().strip() == commit, "candidate commit")
    stack.require(stack.git("rev-parse", f"{commit}^{{tree}}").decode().strip() == source["tree"], "candidate tree")
    lock = stack.git("show", f"{commit}:Cargo.lock")
    stack.require(hashlib.sha256(lock).hexdigest() == source["lock_sha256"], "candidate Cargo.lock SHA-256")
    stack.require(stack.git("rev-parse", f"{commit}:Cargo.lock").decode().strip() == source["cargo_lock_blob"],
                  "candidate Cargo.lock Git blob")
    stack.require((config["profile"], config["target"], config["build_id"]) ==
                  ("release", "x86_64-pc-windows-msvc", commit), "candidate Release target or build ID")
    stack.require(type(build["exit_code"]) is int and build["exit_code"] == 0, "candidate build exit code")
    source_after = doc.get("source_after")
    stack.require(source_after is None or source_after == source, "candidate source changed during build")
    artifacts = {}
    for host in HOSTS:
        key = f"me-{host}"
        artifact = doc["artifacts"][key]
        path = evidence_path(artifact)
        stack.require(path.stat().st_size == artifact["size_bytes"], f"{key}: executable size")
        artifacts[key] = artifact
    stack.require(artifacts["me-editor"]["sha256"] != artifacts["me-player"]["sha256"], "distinct host binaries required")
    return {"manifest": stack.link(manifest), "source": source, "configuration": config, "build": build,
            "post_build_snapshot": "missing" if source_after is None else "verified", "artifacts": artifacts}


def verify_receipt(receipt, candidate, baseline):
    stack.require(receipt["source"] == candidate["source"], "host receipt candidate source")
    stack.require(receipt["baselines"]["CS-01"]["sha256"] == baseline["sha256"], "host receipt baseline SHA-256")
    recorded = receipt["candidate"]
    # Older host receipts linked a compatibility manifest. Use it only to bind the host evidence to the binaries.
    if recorded["sha256"] != candidate["manifest"]["sha256"]:
        doc = stack.read(evidence_path(recorded))
        stack.require(doc["source"] == candidate["source"], "recorded manifest source")
        for key, artifact in candidate["artifacts"].items():
            stack.require(doc["artifacts"][key]["sha256"] == artifact["sha256"], f"recorded {key} SHA-256")


def render_trace(path):
    source = path.read_text(encoding="utf-8")
    header, rest = source.split("    passes:", 1)
    pass_source, event_source = rest.split("    events:", 1)
    stages = []
    for tag in re.findall(r'"camera_stack_2d/([^"]+)"', header):
        parts = tag.split("/")
        stage = {"phase": parts[0]}
        if len(parts) >= 5:
            _, role, index, _, stable_id = parts[:5]
            stage.update(role=role, index=int(index), stable_id=int(stable_id))
        stages.append(stage)

    passes = []
    for block in re.split(r"(?m)^        \(\r?$", pass_source)[1:]:
        loads = re.findall(r"\bload: (\w+)", block)
        passes.append({"label": re.search(r'pass_label: "([^"]+)"', block)[1],
                       "submit": int(re.search(r"submit_index: (\d+)", block)[1]),
                       "color": loads[0] if loads else None,
                       "depth": "Absent" if "depth_target: None" in block else loads[-1]})
    events = []
    for block in re.split(r"(?m)^        \(\r?$", event_source)[1:]:
        if match := re.search(r"\bevent_id: (\d+)", block):
            events.append({"step": int(match[1]), "submit": int(re.search(r"submit_index: (\d+)", block)[1]),
                           "stage": re.search(r'stage_tag: "([^"]+)"', block)[1],
                           "sprites": [int(n) for n in re.findall(r"sprite_quads: (\d+)", block)]})
    return {"adapter": re.search(r'adapter_name: "([^"]+)"', header)[1],
            "backend": re.search(r'backend: "([^"]+)"', header)[1], "stages": stages, "passes": passes, "events": events}


def matrix(runs, filter_row):
    selected = [row for row in runs if filter_row(row)]
    indexed = {row["label"]: row for row in selected}
    expected = {f"{host}-{w}-{case}" for host in HOSTS for w, _ in SIZES for case in CASES}
    stack.require(len(selected) == len(expected) and indexed.keys() == expected, "incomplete or duplicate CS-01 matrix")
    return indexed


def compare(old, new, candidate, result):
    label = old["label"]
    stack.require(type(new["exit_code"]) is int and new["exit_code"] == old["exit_code"] == 0, "host exit code")
    stack.require(new["role"] == old["host"] and new["case"] == old["case"], "host or case mismatch")
    binary = candidate["artifacts"][f"me-{new['role']}"]["path"]
    stack.require(Path(new["argv"][0]).samefile(binary), "host executable path")
    for name, expected in (("scene", old["scene_sha256"]), ("script", old["input_sha256"])):
        stack.require(new[name]["sha256"] == expected, f"{name}: baseline SHA-256")
        evidence_path(new[name])

    log = evidence_path(new["log"])
    lines = log.read_text(encoding="utf-8", errors="replace").splitlines()
    snapshots = [json.loads(line.removeprefix("Canvas stack: ")) for line in lines if line.startswith("Canvas stack: ")]
    stack.require(snapshots and snapshots == new["snapshots"], "host log snapshots differ from receipt")
    stack.require(all(s["size"] == old["size"] for s in snapshots), "snapshot dimensions")
    members = [[m["camera"]["id"] for m in s["members"] if m["camera"]] for s in snapshots]
    masks = [[m["layer_mask"] for m in s["members"]] for s in snapshots]
    stack.require(members == old["members"], "camera member order differs from baseline")
    stack.require(masks == old["layer_masks"], "camera layer masks differ from baseline")
    stack.require(not any(line.startswith("Canvas cancel: reason=") for line in lines), "unexpected canvas cancel")
    result.update(members=members, layer_masks=masks)

    files = new["files"]
    image, replay, report = (evidence_path(files[key]) for key in ("image", "replay", "report"))
    baseline = evidence_path(old["files"]["regular"])
    trace = render_trace(report)
    for key in ("adapter", "backend", "stages", "passes"):
        stack.require(trace[key] == old["trace"][key], f"render {key} differs from baseline")
    event_keys = ("step", "submit", "stage", "sprites")
    expected_events = [{key: event[key] for key in event_keys} for event in old["trace"]["events"]]
    stack.require(trace["events"] == expected_events, "render events differ from baseline")
    targets = [p["color"] for p in trace["passes"] if p["label"] == "camera_stack_target_2d"]
    stack.require(targets == ["ClearColor", "Load", "Load"], "Base/Overlay color load sequence")
    result["trace"] = trace

    result["samples"] = {}
    with Image.open(image) as frame:
        stack.require(frame.size == tuple(old["size"]), f"{label}: frame dimensions")
        rgba = frame.convert("RGBA")
        for name, sample in old["pixels"].items():
            actual, expected = rgba.getpixel(tuple(sample["xy"])), sample["expected"]
            result["samples"][name] = {"xy": sample["xy"], "actual": actual, "expected": expected}
            stack.require(actual[3] == expected[3] and all(abs(a - b) <= 1 for a, b in zip(actual[:3], expected[:3])),
                          f"pixel {name}: {actual} != {expected}")
    result["max_replay_rgba_delta"] = stack.delta(image, replay)
    result["max_baseline_rgba_delta"] = stack.delta(image, baseline)
    stack.require(result["max_replay_rgba_delta"] == 0, "replay RGBA differs")
    stack.require(result["max_baseline_rgba_delta"] == 0, "baseline RGBA differs")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", required=True, type=Path, help="original shared candidate.json")
    parser.add_argument("--host-receipt", required=True, type=Path, help="existing CS regression receipt.json")
    parser.add_argument("--baseline", required=True, type=Path, help="historical render acceptance.json")
    parser.add_argument("--output", required=True, type=Path, help="new output directory under tmp/docs-artifacts")
    args = parser.parse_args()
    out = args.output.resolve()
    stack.require(any(p.name == "docs-artifacts" and p.parent.name == "tmp" for p in out.parents),
                  "output must be under tmp/docs-artifacts")
    out.mkdir(parents=True)
    result = {"argv": sys.argv, "driver": stack.link(Path(__file__).resolve()), "runs": [], "cross_host_rgba_delta": {},
              "failures": []}
    try:
        candidate = result["candidate"] = shared_candidate(args.candidate.resolve())
        result["host_receipt"] = stack.link(args.host_receipt.resolve())
        source = stack.read(args.host_receipt)
        result["original_exit_code"] = source["exit_code"]
        result["reused_counts"] = {key: source["counts"][key] for key in ("CS-03", "CS-05", "CS-06")}
        baseline = result["baseline"] = stack.link(args.baseline.resolve())
        stack.require(baseline["sha256"] == stack.RECEIPTS["render_original"][2], "historical render receipt SHA-256")
        verify_receipt(source, candidate, baseline)
        old = matrix(stack.read(args.baseline)["runs"], lambda row: row["case"] in CASES)
        new = matrix(source["runs"], lambda row: row["group"] == "CS-01")
        images = {}
        for label, reference in old.items():
            row = new[label]
            attempt = {"label": label}
            result["runs"].append(attempt)
            try:
                attempt.update({key: row[key] for key in ("role", "case", "argv", "exit_code", "files")})
                compare(reference, row, candidate, attempt)
                attempt["status"] = "passed"
                images[label] = row["files"]["image"]["path"]
            except ERRORS as error:
                attempt.update(status="failed", error=str(error))
                result["failures"].append(f"{label}: {error}")
        for width, _ in SIZES:
            for case in CASES:
                label = f"{width}-{case}"
                editor, player = (images.get(f"{host}-{label}") for host in HOSTS)
                if editor and player:
                    maximum = stack.delta(editor, player)
                    result["cross_host_rgba_delta"][label] = maximum
                    if maximum != 0:
                        result["failures"].append(f"{label}: Editor/Player RGBA delta {maximum}")
    except ERRORS as error:
        result["failures"].append(str(error))
    passed = [row for row in result["runs"] if row.get("status") == "passed"]
    result["passed"] = len(passed)
    deltas = [row[key] for row in result["runs"] for key in ("max_baseline_rgba_delta", "max_replay_rgba_delta") if key in row]
    result["max_rgba_delta"] = max([*deltas, *result["cross_host_rgba_delta"].values()], default=None)
    result["exit_code"] = int(bool(result["failures"]) or len(passed) != 16)
    receipt = out / "receipt.json"
    receipt.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"CS-01 {len(passed)}/16; max RGBA delta={result['max_rgba_delta']}; exit={result['exit_code']}; {receipt}")
    for failure in result["failures"]:
        print(failure, file=sys.stderr)
    return result["exit_code"]


if __name__ == "__main__":
    sys.exit(main())

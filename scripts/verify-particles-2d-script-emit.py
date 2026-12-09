#!/usr/bin/env python3
"""Run the two windowless hosts and evaluate PSE-02/PSE-05 against §5.1."""
import argparse
import json
import math
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ARTIFACTS = ROOT / "tmp/docs-artifacts"
FLAG = "--verify-particles-2d-script-emit"
STEP = 0.125
# Published integers from docs/designs/particles-2d-script-emit.md §5.1.
Q = {
    7: [(3048551, 3526138), (14145704, 6226909), (11785056, 5485029),
        (5610044, 7764918), (15294980, 3673855), (3963084, 12540885),
        (8757622, 1327236), (14971509, 1187221)],
    8: [(6434994, 13715017), (3122656, 6728508)],
}


def request(hook, label, count):
    return {"hook": hook, "entity": 2, "call": {"label": label, "count": count, "result": "Queued"}}


def snapshot(step, local, seed, born_at=(), new=(), logs=(), play="play-1", emitter="emitter-1"):
    particles = [
        {"ordinal": ordinal, "age": step - born, "life": 4,
         "center": [2 * q / 16777216 - 1 for q in Q[seed][ordinal]]}
        for ordinal, born in enumerate(born_at)
    ]
    births = [
        {"global_step": step, "local_step": local, "source": "Script", "ordinal": ordinal,
         "actual_seed": seed, "age": 0, "play_generation": play, "emitter_generation": emitter}
        for ordinal in new
    ]
    return {"global_step": step, "local_step": local, "actual_seed": seed, "play_generation": play,
            "emitter_generation": emitter, "counts": [len(particles), len(particles), 0, len(particles)],
            "births": births, "particles": particles, "requests": list(logs)}


def frame(delta, steps, end):
    return {"delta": delta, "substep_count": len(steps), "steps": steps, "end": end}


def cadence_truth():
    f0 = snapshot(0, 0, 7)
    return {"initial": f0, "seed_calls": 0, "frames": [
        frame(0.0, [], snapshot(0, 0, 7, logs=[request("onUpdate", "update", 1)])),
        frame(0.0, [], snapshot(0, 0, 7, logs=[request("onUpdate", "update", 2)])),
        frame(2 * STEP, [
            snapshot(1, 1, 7, (1, 1, 1), (0, 1, 2), [request("onTriggerEnter2D", "physics", 1)]),
            snapshot(2, 2, 7, (1, 1, 1, 2), (3,)),
        ], snapshot(2, 2, 7, (1, 1, 1, 2), logs=[request("onUpdate", "update", 1)])),
        frame(STEP, [snapshot(3, 3, 7, (1, 1, 1, 2, 3), (4,))],
              snapshot(3, 3, 7, (1, 1, 1, 2, 3))),
    ]}


def restart_truth(random):
    startup = [request("onAwake", "startup", 2)]
    restarted = {"play": "play-1", "emitter": "emitter-2"}
    reentered = {"play": "play-2", "emitter": "emitter-1"}
    next_seed = 8 if random else 7
    return {
        "initial": snapshot(0, 0, 7, logs=startup),
        "first": frame(STEP, [snapshot(1, 1, 7, (1, 1), (0, 1))],
                       snapshot(1, 1, 7, (1, 1), logs=[request("onUpdate", "pending-restart", 1)])),
        "restart": snapshot(1, 0, 7, **restarted),
        "second": frame(STEP, [
            snapshot(2, 1, 7, (2, 2), (0, 1), [request("onFixedUpdate", "after-restart", 2)], **restarted),
        ], snapshot(2, 1, 7, (2, 2), logs=[request("onUpdate", "pending-stop", 1)], **restarted)),
        "stopped": {"particle_runtime_present": False, "requests": []},
        "reentered": snapshot(0, 0, next_seed, logs=startup, **reentered),
        "replay": frame(STEP, [snapshot(1, 1, next_seed, (1, 1), (0, 1), **reentered)],
                        snapshot(1, 1, next_seed, (1, 1), logs=[request("onUpdate", "pending-restart", 1)], **reentered)),
        "seed_calls": 2 if random else 0,
    }


def normalize(got, want, play_ids, emitter_ids):
    """Map process-local generations while tracking changes and preventing reuse."""
    if isinstance(got, list) and isinstance(want, list):
        return [normalize(value, want[i], play_ids, emitter_ids) if i < len(want) else value
                for i, value in enumerate(got)]
    if not isinstance(got, dict) or not isinstance(want, dict):
        return got
    row = dict(got)
    if "play_generation" in want:
        play = got.get("play_generation")
        emitter = got.get("emitter_generation")
        row["play_generation"] = {"invalid_generation": play}
        row["emitter_generation"] = {"invalid_generation": emitter}
        if type(play) is int and play >= 0:
            row["play_generation"] = play_ids.setdefault(play, f"play-{len(play_ids) + 1}")
            if type(emitter) is int and emitter >= 0:
                per_play = emitter_ids.setdefault(play, {})
                row["emitter_generation"] = per_play.setdefault(emitter, f"emitter-{len(per_play) + 1}")
    for key, value in want.items():
        if key in row and key not in ("play_generation", "emitter_generation"):
            row[key] = normalize(row[key], value, play_ids, emitter_ids)
    return row


def compare(got, want, path, failures):
    if isinstance(want, (dict, list)) and type(got) is not type(want):
        failures.append(f"{path} expected {type(want).__name__}, got {type(got).__name__}")
    elif isinstance(want, dict):
        for key in sorted(want.keys() - got.keys()):
            failures.append(f"{path}.{key} missing")
        for key in sorted(got.keys() - want.keys()):
            value = got[key]
            detail = type(value).__name__ if isinstance(value, (dict, list)) else repr(value)[:180]
            failures.append(f"{path}.{key} unexpected ({detail})")
        for key in want.keys() & got.keys():
            compare(got[key], want[key], f"{path}.{key}", failures)
    elif isinstance(want, list):
        if len(got) != len(want):
            failures.append(f"{path} length {len(got)} != {len(want)}")
        for i, (left, right) in enumerate(zip(got, want)):
            compare(left, right, f"{path}[{i}]", failures)
    elif ".center[" in path and type(got) in (int, float) and type(want) in (int, float):
        if not math.isclose(got, want, rel_tol=0, abs_tol=1e-6):
            failures.append(f"{path} {got!r} != {want!r} (tolerance 1e-6)")
    elif type(got) is not type(want) or got != want:
        failures.append(f"{path} {repr(got)[:180]} != {repr(want)[:180]}")


def verdict(reports):
    truth = {"PSE-02": cadence_truth(), "PSE-05/fixed": restart_truth(False),
             "PSE-05/random": restart_truth(True)}
    meta_failures = []
    results = {case: [] for case in truth}
    normalized = {}
    for host in ("Editor", "Player"):
        report = reports.get(host, {})
        if not isinstance(report, dict):
            report = {}
        for key, value in (("schema", 1), ("host", host), ("fixed_dt", STEP)):
            compare(report.get(key), value, f"{host}.{key}", meta_failures)
        cases = report.get("cases", {})
        if not isinstance(cases, dict):
            cases = {}
        for case in sorted(cases.keys() - truth.keys()):
            meta_failures.append(f"{host} unexpected case {case}")
        normalized[host] = {}
        for case, want in truth.items():
            got = normalize(cases.get(case), want, {}, {})
            normalized[host][case] = got
            compare(got, want, host, results[case])
    for case, failures in results.items():
        compare(normalized["Player"][case], normalized["Editor"][case], "Player vs Editor", failures)
    return meta_failures, results


def run_host(host, binary, out):
    command = [str(binary.resolve()), "--nographics", FLAG, str(out / host.lower())]
    run_log = out / f"{host.lower()}.log"
    with run_log.open("wb") as stream:
        try:
            code = subprocess.run(command, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT, timeout=180).returncode
        except subprocess.TimeoutExpired:
            code = 124
            stream.write(b"\nVerification host exceeded 180 seconds.\n")
        except OSError as exc:
            code = 127
            stream.write(str(exc).encode("utf-8"))
    report_path = out / host.lower() / "replay.json"
    execution = {"command": command, "exit_code": code, "log": str(run_log.relative_to(ROOT)),
                 "receipt": str(report_path.relative_to(ROOT))}
    try:
        return execution, json.loads(report_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        execution["receipt_error"] = str(exc)
        return execution, None


def self_test():
    from copy import deepcopy

    mask = (1 << 32) - 1
    for seed, pairs in Q.items():
        for ordinal, pair in enumerate(pairs):
            for slot, expected in enumerate(pair):
                x = seed ^ ((ordinal * 0x9E3779B9) & mask) ^ (((slot + 1) * 0xC2B2AE35) & mask)
                s = (x * 747796405 + 2891336453) & mask
                w = (((s >> ((s >> 28) + 4)) ^ s) * 277803737) & mask
                assert (w ^ (w >> 22)) >> 8 == expected
    cases = {"PSE-02": cadence_truth(), "PSE-05/fixed": restart_truth(False), "PSE-05/random": restart_truth(True)}

    def raw(value, offset):
        if isinstance(value, dict):
            return {key: raw(child, offset) for key, child in value.items()}
        if isinstance(value, list):
            return [raw(child, offset) for child in value]
        if isinstance(value, str) and value.startswith(("play-", "emitter-")):
            return offset + int(value[-1])
        return value

    examples = {host: {"schema": 1, "host": host, "fixed_dt": STEP, "cases": raw(cases, offset)}
                for host, offset in (("Editor", 10), ("Player", 20))}
    meta, results = verdict(examples)
    assert not meta and not any(results.values()), (meta, results)
    for case, path, bad in [
        ("PSE-02", ["frames", 0, "end", "counts", 0], 1),
        ("PSE-02", ["frames", 2, "steps", 1, "births", 0, "source"], "Burst"),
        ("PSE-02", ["frames", 2, "steps", 0, "requests", 0, "hook"], "onUpdate"),
        ("PSE-05/fixed", ["second", "end", "particles", 0, "age"], 1),
        ("PSE-05/fixed", ["restart", "emitter_generation"], 21),
        ("PSE-05/random", ["reentered", "play_generation"], 21),
        ("PSE-05/random", ["seed_calls"], 3),
    ]:
        broken = deepcopy(examples)
        item = broken["Player"]["cases"][case]
        for key in path[:-1]:
            item = item[key]
        item[path[-1]] = bad
        assert verdict(broken)[1][case], (case, path)
    print("20 PCG integers matched. Oracle accepted equivalent generations and rejected 7 mutations.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, help="path to the candidate me-editor executable")
    parser.add_argument("--player", type=Path, help="path to the candidate me-player executable")
    parser.add_argument("--self-test", action="store_true", help="check the oracle without engine binaries")
    args = parser.parse_args()
    if args.self_test:
        if args.editor or args.player:
            parser.error("--self-test takes no executable paths")
        self_test()
        return 0
    if not (args.editor and args.player):
        parser.error("supply both candidate executable paths")
    ARTIFACTS.mkdir(parents=True, exist_ok=True)
    if ARTIFACTS.resolve() != ARTIFACTS:
        parser.error("tmp/docs-artifacts must resolve inside the repository")
    out = Path(tempfile.mkdtemp(prefix="particles-2d-script-emit-", dir=ARTIFACTS))
    reports, executions = {}, {}
    for host, binary in (("Editor", args.editor), ("Player", args.player)):
        executions[host], reports[host] = run_host(host, binary, out)
    meta, cases = verdict(reports)
    passed = not meta and not any(cases.values()) and all(item["exit_code"] == 0 for item in executions.values())
    summary = out / "verdict.json"
    summary.write_text(json.dumps({"passed": passed, "executions": executions, "metadata_failures": meta,
                                   "cases": cases}, indent=2) + "\n", encoding="utf-8")
    for host, item in executions.items():
        print(f"{host} exit {item['exit_code']}")
    for case, failures in cases.items():
        print(f"{case} {'FAIL' if failures else 'PASS'} ({len(failures)} differences)")
        for failure in failures[:3]:
            print(f"  {failure}")
    print(f"Report {summary.relative_to(ROOT)}")
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())

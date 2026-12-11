"""Drive the cooked browser Player and check the three physics-read receipts."""
import argparse
import hashlib
import importlib.util
import json
import math
import tempfile
from pathlib import Path

HOSTS = ("editor-play", "cooked-player", "browser-web-player")
CASES = {f"{family}-{index:02}" for family, count in (("PV2", 10), ("CT2", 10), ("MP2", 8)) for index in range(1, count + 1)}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def validate(report, host):
    require(report.get("host") == host, f"Expected {host}, got {report.get('host')}")
    require(report.get("status") == "passed", f"{host} replay failed. See report JSON")
    cases = report["cases"]
    rows = report["rows"]
    require(len(cases) == 28 and {case["id"] for case in cases} == CASES, f"{host} missing case IDs")
    require(all(case["samples"] > 0 and case["samples"] == sum(row.get("id") == case["id"] for row in rows) for case in cases),
            f"{host} missing case receipts")
    ct = [row for row in rows if row.get("id") == "CT2-10"]
    plan = [("f1", 1, 1, 0, True), ("ignore-zero", 1, 0, 0, True), ("f2", 2, 0, 1, False),
            ("restore-zero", 2, 0, 0, False), ("f3", 3, 1, 0, True)]
    require(len(ct) == len(plan), f"{host} CT2-10 expected five samples")
    for row, (sample, step, enter, exit_count, touching) in zip(ct, plan):
        require((row["sample"], row["fixed_step"], row["collision_enter"], row["collision_exit"]) == (sample, step, enter, exit_count),
                f"{host} CT2-10 wrong step or event counts at {sample}")
        require(row["frozen"] and row["read_only"] and row["geometry_and_layer_unchanged"], f"{host} CT2-10 state changed")
        for api in ("ctx", "ME"):
            left, right = row["results"][api]
            require(len(left) == len(right) == int(touching), f"{host} CT2-10 wrong {api} snapshots at {sample}")
            if touching:
                require([left[0]["selfEntity"], left[0]["otherEntity"], right[0]["selfEntity"], right[0]["otherEntity"]] ==
                        ["9007199254740993", "9007199254740995", "9007199254740995", "9007199254740993"],
                        f"{host} CT2-10 wrong record IDs")
    startup = [row for row in rows if row.get("id") == "MP2-08"]
    require([(row["sample"], row["fixed_step"], row["hook"]) for row in startup] ==
            [("first-awake-raw", 0, "onAwake"), ("first-awake", 0, "onAwake"), ("awake-staged", 0, "onAwake"), ("start", 0, "onStart")],
            f"{host} MP2-08 missing first Awake or Start boundary")
    for api in ("ctx", "ME"):
        awake = startup[0]["results"][api]
        expected = {"mass": 8, "localCenterOfMass": [1.5, 0], "worldCenterOfMass": [10, 21.5], "inertia": 70 / 3}
        require(isinstance(awake, dict) and awake.keys() == expected.keys(), f"{host} invalid raw {api} Awake mass properties")
        require(all(len(awake[key]) == 2 and all(math.isclose(x, y, abs_tol=1e-5) for x, y in zip(awake[key], expected[key]))
                    for key in ("localCenterOfMass", "worldCenterOfMass")) and
                all(math.isclose(awake[key], expected[key], abs_tol=1e-4) for key in ("mass", "inertia")),
                f"{host} incorrect raw {api} Awake mass properties")
    return [(row["id"], row["sample"], row["fixed_step"], row["hook"], row.get("checks", row.get("expected"))) for row in rows]


def summarize(report, path):
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    return {"host": report["host"], "cases": len(report["cases"]), "samples": len(report["rows"]),
            "max_component_error": max(row.get("max_error", 0) for row in report["rows"]),
            "sha256": digest, "path": str(path)}


def compare(args):
    reports = []
    traces = []
    for host, path in zip(HOSTS, args.reports):
        report = json.loads(path.read_text(encoding="utf-8"))
        traces.append(validate(report, host))
        reports.append(summarize(report, path))
    require(traces[0] == traces[1] == traces[2], "Case order, publication boundary or expected values differ across hosts")
    counts = {case: sum(sample[0] == case for sample in traces[0]) for case in sorted(CASES)}
    save(args.output, {"status": "passed", "samples_per_case": counts, "reports": reports})
    print(f"28 cases across 3 hosts, {len(traces[0])} matched samples per host. {args.output}")


def save(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def browser(args):
    spec = importlib.util.spec_from_file_location("webgpu_check", Path(__file__).with_name("verify-webgpu-font-first-frame.py"))
    web = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(web)
    evidence = args.output.resolve().parent
    evidence.mkdir(parents=True, exist_ok=True)
    metadata = {"status": "failed"}

    def opt_in(cdp, _url):
        cdp.call("Page.addScriptToEvaluateOnNewDocument", {"source": """if (location.protocol === 'http:') {
            const url = new URL(location.href);
            url.searchParams.set('physics-read-replay', '1');
            history.replaceState(null, '', url);
        }"""})

    def run(cdp, _state):
        report = cdp.evaluate("window.__MENGINE_PHYSICS_READ_2D_REPLAY__()")
        save(args.output, report)
        validate(report, HOSTS[2])
        metadata["replay"] = summarize(report, args.output)

    try:
        save(args.output, {"host": HOSTS[2], "status": "failed", "error": "Browser did not reach the replay hook"})
        with tempfile.TemporaryDirectory(prefix="browser-profile-", dir=evidence, ignore_cleanup_errors=True) as profile:
            state = web.visit(web.browser_path(args.browser), Path(profile), args.site.resolve(strict=True),
                              [320, 180], args.timeout, evidence, metadata, False, before_navigate=opt_in, after_ready=run)
        require(state["report"]["status"] == "Ready" and "replay" in metadata, "Web Player did not complete the physics replay. See launch.json")
        metadata.update(status="passed", exit_code=0)
        print(f"Browser Web Player {metadata['replay']['cases']} cases. {args.output}")
    except Exception as error:
        metadata.update(error=str(error), exit_code=1)
        raise
    finally:
        save(evidence / "browser-run.json", metadata)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(required=True)
    web = modes.add_parser("web")
    web.add_argument("--site", required=True, type=Path)
    web.add_argument("--output", required=True, type=Path)
    web.add_argument("--browser")
    web.add_argument("--timeout", type=float, default=60)
    web.set_defaults(run=browser)
    diff = modes.add_parser("compare")
    diff.add_argument("--output", required=True, type=Path)
    diff.add_argument("reports", nargs=3, type=Path, metavar="REPORT")
    diff.set_defaults(run=compare)
    args = parser.parse_args()
    try:
        args.run(args)
    except (OSError, ValueError, KeyError, TypeError, RuntimeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()

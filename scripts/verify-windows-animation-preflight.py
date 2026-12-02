#!/usr/bin/env python3
"""Verify the Windows CLI animation preflight with the pinned QA fixture."""

import argparse
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
QA = runpy.run_path(str(Path(__file__).with_name("verify-webgpu-animation-events.py")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    cli = args.cli.resolve(strict=True)
    evidence = args.out.resolve()
    evidence.mkdir(parents=True, exist_ok=False)
    original = QA["fixture_files"](ROOT)
    matrix = {case: (expected, relative, data) for case, expected, relative, data in QA["matrix"](original)}
    cases = [(case, "enabled-secondary") for case in matrix]
    cases.extend((case, "startup-control") for case in ("missing-controller", "missing-controller-state-clip"))
    cases.append(("missing-controller", "disabled-secondary"))
    receipt = {
        "source_head": QA["git"](ROOT, "rev-parse", "HEAD").decode().strip(),
        "fixture": QA["FIXTURE"],
        "cli_sha256": QA["WEB"].sha(cli),
        "cases": [],
    }

    for case, scope in cases:
        expected, relative, data = matrix[case]
        with tempfile.TemporaryDirectory(prefix="case-", dir=evidence) as directory:
            work = Path(directory)
            project, output = work / "project", work / "publish"
            QA["stage_project"](project, original)
            if scope != "enabled-secondary":
                manifest = project / "meproject.ron"
                text = manifest.read_bytes()
                startup, secondary = (path.encode() for path in QA["SCENES"])
                if scope == "startup-control":
                    text = QA["replace_once"](text, b'startup_scene: "' + startup, b'startup_scene: "' + secondary)
                else:
                    # Keep the disabled scene in the legacy scan directory to exercise filtering.
                    moved = b"assets/scenes/AnimatorSwitch.mscene.ron"
                    target = project / moved.decode()
                    target.parent.mkdir()
                    for suffix in ("", ".meta"):
                        (project / (secondary.decode() + suffix)).rename(project / (moved.decode() + suffix))
                    text = QA["replace_once"](text, secondary + b'", enabled: true', moved + b'", enabled: false')
                    expected = 0
                manifest.write_bytes(text)
            if relative is not None:
                path = project / relative
                if data is None:
                    path.unlink()
                else:
                    path.write_bytes(data)

            argv = [str(cli), "build", str(project), "--target", "windows", "--out", str(output)]
            result = subprocess.run(argv, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                    creationflags=QA["WINDOWLESS"], timeout=60, check=False)
            log = evidence / f"{case}-{scope}.log"
            log.write_bytes(result.stdout)
            published = output.exists()
            manifest_exists = (output / "build-manifest.ron").is_file()
            staged = {}
            if expected == 0 and scope != "disabled-secondary" and manifest_exists:
                for name in QA["AUTHORED"]:
                    staged[name] = (output / name).is_file() and (output / name).read_bytes() == (project / name).read_bytes()
                for scene in QA["SCENES"]:
                    staged[scene] = (output / scene).with_suffix(".bin").is_file()
            diagnostic = b"[AnimationAssetPreflightFailed]" in result.stdout
            passed = (result.returncode == expected and published == (expected == 0)
                      and manifest_exists == (expected == 0) and diagnostic == (expected == 3)
                      and all(staged.values()))
            receipt["cases"].append(dict(case=case, input=scope, argv=argv, expected_exit=expected,
                                         exit=result.returncode, output_exists=published, manifest=manifest_exists,
                                         animation_diagnostic=diagnostic, staged=staged, passed=passed, log=log.name))
            print(f"{case}/{scope} exit={result.returncode} output={published} {'PASS' if passed else 'FAIL'}")

    path = evidence / "windows-repro.json"
    path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    passed = sum(row["passed"] for row in receipt["cases"])
    print(f"{passed}/{len(cases)} passed, receipt SHA-256 {hashlib.sha256(path.read_bytes()).hexdigest()}")
    return 0 if passed == len(cases) else 1


if __name__ == "__main__":
    raise SystemExit(main())

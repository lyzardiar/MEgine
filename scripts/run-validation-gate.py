#!/usr/bin/env python3
"""Run one validation command under an exclusive repository gate."""

import argparse
import os
from pathlib import Path
import subprocess
import sys

from validation_guard import BusyGate, check_manifest, exclusive_gate


ROOT = Path(__file__).absolute().parent.parent
WINDOWS = os.name == "nt"
ACTIVE = "MEGINE_VALIDATION_GATE_ACTIVE"
EVIDENCE = Path("tmp/docs-artifacts/hub_32826711")
MAINTENANCE_FLAGS = ("--apply", "--confirm-idle", "--skip-active")
CTRL_C_EXIT = 0xC000013A


def diagnostic(message):
    print(f"validation gate: {message}", file=sys.stderr)


def exit_status(code):
    if (code & 0xFFFFFFFF) == CTRL_C_EXIT:
        return 130
    return 128 - code if code < 0 else code


def maintain(root, environment, script, *args):
    command = [sys.executable, "-B", str(root / "scripts" / script), *args, *MAINTENANCE_FLAGS]
    try:
        code = exit_status(subprocess.run(command, cwd=root, env=environment, shell=False).returncode)
    except OSError as error:
        diagnostic(f"{script} could not start: {error}")
        return 1
    if code:
        diagnostic(f"{script} exited {code}")
    return code


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--completed-stage", type=Path, action="append", default=[], metavar="PATH")
    parser.add_argument("--jsonl", action="store_true", help="print the individual maintenance decisions")
    separator = argv.index("--") if "--" in argv else len(argv)
    args = parser.parse_args(argv[:separator])
    command = argv[separator + 1:]
    if not command or not command[0]:
        parser.error("expected -- followed by a validation command")

    root = ROOT
    evidence = root / EVIDENCE
    stages = []
    try:
        for stage in args.completed_stage:
            if stage.anchor and not stage.is_absolute():
                raise ValueError(f"expected an absolute or repository-relative path: {stage}")
            manifest = root / stage
            check_manifest(evidence, manifest)
            stages.append(manifest)
    except ValueError as error:
        parser.error(f"--completed-stage: {error}")
    stages = list(dict.fromkeys(stages))
    if os.environ.get(ACTIVE):
        diagnostic("recursive invocation")
        return 1

    environment = dict(os.environ, CARGO_INCREMENTAL="0", MEGINE_VALIDATION_GATE_ACTIVE="1")
    details = ["--jsonl"] if args.jsonl else []
    validation = 0
    try:
        with exclusive_gate(root / "tmp" / "validation-gate.lock"):
            with exclusive_gate(root / "tmp" / "validation-active.lock"):
                result = subprocess.run(command, cwd=root, env=environment, shell=False)
            validation = exit_status(result.returncode)
            if not WINDOWS or result.returncode < 0 or validation == 130:
                return validation

            maintenance = maintain(root, environment, "prune-cargo-debug-hashes.py", "--target", str(root / "target"), *details)
            if validation == 0:
                stage_options = [("--completed-stage", str(stage)) for stage in stages] or [("--pending",)]
                for options in stage_options:
                    code = maintain(root, environment, "prune-stage-artifacts.py", *options, *details)
                    maintenance = maintenance or code
            return validation or maintenance
    except KeyboardInterrupt:
        diagnostic("interrupted")
        return validation or 130
    except (BusyGate, OSError, ValueError) as error:
        diagnostic(str(error))
        return validation or 1


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Retire only fingerprinted intermediates of completed MEgine validation stages.

A producer writes <stage>/retention-<id>.completed.json last, after all consumers
exit. All record paths are relative to that stage. See test_prune_stage_artifacts
for a complete example. Without --apply this command never removes files.
"""
import argparse
from contextlib import ExitStack
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys

from validation_guard import MANIFEST, BusyGate, check_manifest, exclusive_gate, safe_part

SOURCE = Path(__file__).absolute()
ROOT = SOURCE.parents[1] / "tmp" / "docs-artifacts" / "hub_32826711"
spec = importlib.util.spec_from_file_location("cargo_hashes", SOURCE.with_name("prune-cargo-debug-hashes.py"))
cache = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cache)

RUST = re.compile(r"(?:.*/)?target/(?:wasm32-unknown-unknown/)?(?:debug|wasm-release)/build/"
                  r"[A-Za-z0-9_-]+/([0-9a-f]{16})/out/(?:lib[A-Za-z0-9_]+-\1\.(?:rlib|rmeta)|[0-9a-f]{16}-[\w.-]+\.o|flag_check\.obj)")
SNAPSHOT = re.compile(r"(?:.*/)?[\w-]+-(?:snapshot|intermediate)\.tar")
TEMP = re.compile(r"(?:.*/)?(?:mobile-avd/.+\.(?:img|qcow2)|android-local/.*/build/intermediates/.+\.(?:dex|so|jar|apk|o)"
                  r"|(?:web-build|web-staging)/.+\.(?:wasm|wasm\.br|wasm\.gz|data))")
MAX_MANIFEST = 4 * 1024 * 1024


def relative(value):
    if not isinstance(value, str) or not all(safe_part(p) for p in value.split("/")):
        raise ValueError("expected a stage-relative path with plain components")
    return Path(value)


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def inspect(guard, stage, manifest, report):
    _, identity, _ = guard.enter_context(cache.plain(manifest, False, check_streams=True, stable=True))
    if identity[2] > MAX_MANIFEST:
        raise ValueError("manifest exceeds 4 MiB")
    data = json.loads(manifest.read_text(encoding="utf-8-sig"))
    if not isinstance(data, dict) or data.get("schema") != 1 or data.get("stage") != stage.name or data.get("status") != "completed":
        raise ValueError("expected a completed retention manifest for this stage")
    entries, evidence = data.get("disposable"), data.get("evidence")
    if not isinstance(entries, list) or not 0 < len(entries) <= 4096 or not isinstance(evidence, dict):
        raise ValueError("missing evidence or invalid disposable file list")
    parents = {stage: stage.parts}

    def locate(name):
        path = stage / relative(name)
        for parent in reversed(path.parents):
            if stage not in parent.parents:
                continue
            if parent in parents:
                if parents[parent] != parent.parts:
                    raise ValueError(f"ambiguous parent spelling: {parent}")
            else:
                guard.enter_context(cache.plain(parent, True, stable=True))
                parents[parent] = parent.parts
        return path

    receipt = locate(evidence.get("path"))
    if receipt == manifest or receipt.suffix != ".json" or MANIFEST.fullmatch(receipt.name.lower()):
        raise ValueError("expected a separate JSON receipt")
    _, stamp, _ = guard.enter_context(cache.plain(receipt, False, check_streams=True, stable=True))
    if not 0 < stamp[2] <= MAX_MANIFEST or digest(receipt) != evidence.get("sha256"):
        raise ValueError("missing or changed completion evidence")

    completion = json.loads(receipt.read_text(encoding="utf-8-sig"))
    if not isinstance(completion, dict) or completion.get("status") != "completed" or completion.get("stage", stage.name) != stage.name:
        raise ValueError("completion evidence does not confirm this stage")

    snapshot, seen = {}, set()
    for row in entries:
        if not isinstance(row, dict):
            raise ValueError("invalid file record")
        name = row.get("path")
        key = relative(name)
        if key in seen or not (RUST.fullmatch(name) or SNAPSHOT.fullmatch(name) or TEMP.fullmatch(name)):
            raise ValueError(f"unrecognized or duplicate intermediate: {name}")
        seen.add(key)
        try:
            path = locate(name)
            with cache.plain(path, False, check_streams=True, stable=True) as (_, identity, _):
                if (identity[2] != row.get("bytes") or path.lstat().st_mtime_ns != row.get("mtime_ns")
                        or digest(path) != row.get("sha256")):
                    raise ValueError(f"intermediate changed: {name}")
                snapshot[path] = (False, identity)
        except FileNotFoundError:
            report.add("absent", stage / key)
    return snapshot


def maintain(manifest, args, report):
    stage = manifest.parent
    check_manifest(ROOT, manifest)
    with ExitStack() as guard:
        guard.enter_context(cache.plain(stage, True))
        snapshot = inspect(guard, stage, manifest, report)
        if not snapshot:
            report.add("empty", manifest)
            return
        if args.apply:
            cache.assert_idle(stage, mobile=any("mobile-avd" in p.parts for p in snapshot))
            cache.remove(snapshot)
        for path, (_, identity) in snapshot.items():
            report.add("removed" if args.apply else "would-remove", path, length=identity[2])


def pending(report):
    for stage in sorted(ROOT.iterdir()):
        if not safe_part(stage.name):
            continue
        try:
            with cache.plain(stage, True):
                for path in sorted(stage.iterdir()):
                    if MANIFEST.fullmatch(path.name):
                        yield path
        except (OSError, ValueError) as error:
            report.add("report-only", stage, str(error))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--completed-stage", type=Path, help="completed retention manifest")
    source.add_argument("--pending", action="store_true", help="find completed manifests directly inside each stage")
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--confirm-idle", action="store_true")
    parser.add_argument("--skip-active", action="store_true")
    parser.add_argument("--jsonl", action="store_true")
    args = parser.parse_args()
    if args.apply and not args.confirm_idle:
        parser.error("--apply requires --confirm-idle")
    if os.name != "nt" or not re.fullmatch(r"[A-Za-z]:\\", ROOT.anchor):
        parser.error("expected a local Windows validation root")
    report = cache.Report(args.jsonl)
    try:
        with ExitStack() as guard:
            if args.apply:
                guard.enter_context(exclusive_gate(cache.ACTIVE_LOCK))
            for directory in (*reversed(ROOT.parents), ROOT):
                try:
                    guard.enter_context(cache.plain(directory, True))
                except FileNotFoundError:
                    if args.pending:
                        return 0
                    raise
            manifests = pending(report) if args.pending else [args.completed_stage.absolute()]
            for path in manifests:
                try:
                    maintain(path, args, report)
                except cache.ActiveCache as error:
                    report.add("skipped-active" if args.skip_active else "blocked", path, str(error))
                    break
                except cache.RemovalError as error:
                    report.add("partial" if error.marked else "blocked", path, str(error))
                except (OSError, ValueError, RecursionError) as error:
                    report.add("blocked", path, str(error))
    except BusyGate as error:
        report.add("skipped-active" if args.skip_active else "blocked", ROOT, str(error))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        report.add("blocked", ROOT, str(error))
    if not args.jsonl:
        for action in ("would-remove", "removed"):
            print(f"{action}: {report.counts[action]} files, {report.lengths[action]:,} bytes")
        print(f"absent: {report.counts['absent']}   report-only: {report.counts['report-only']}")
    return int(bool(report.counts["blocked"] or report.counts["partial"]))


if __name__ == "__main__":
    sys.exit(main())

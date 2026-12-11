#!/usr/bin/env python3
"""Run Edge Collider 2D verification on a shared native Editor and Player candidate."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from uuid import uuid4


CASES = tuple(f"EC-{index:02}" for index in range(1, 10))
FLAG = "--verify-edge-collider-2d"


def sha256(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def identify_candidate(root, manifest_path):
    manifest_path = manifest_path or root / "candidate.json"
    if manifest_path.is_file():
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        return manifest["source"]["commit"], manifest
    if value := os.environ.get("ME_EDGE_CANDIDATE_COMMIT"):
        return value, None
    commit_file = root / "commit.txt"
    if commit_file.is_file():
        return commit_file.read_text(encoding="utf-8").strip(), None
    return None, None


def run_host(host, executable, output, args, commit, authored=None):
    output.mkdir(parents=True, exist_ok=True)
    command = [str(executable), "--nographics", FLAG, str(output)]
    if args.case:
        command.extend(["--edge-collider-case", args.case])
    if args.fixtures:
        command.extend(["--edge-collider-fixtures", str(args.fixtures.resolve())])
    if authored:
        command.extend(["--edge-collider-authored-scene", str(authored)])
    if host == "editor" and args.case in (None, "EC-07", "EC-08") and not args.no_capture:
        command.append("--edge-collider-capture")
    result = {
        "host": host,
        "executable": str(executable),
        "executable_sha256": sha256(executable),
        "command": command,
    }
    if host == "player" and args.case == "EC-07":
        result.update(status="not_run", reason="Editor Scene author case")
        return result

    log = output / "host.log"
    started = time.time_ns()
    env = {**os.environ, "ME_EDGE_CANDIDATE_COMMIT": commit}
    with log.open("w", encoding="utf-8") as sink:
        process = subprocess.run(command, env=env, stdout=sink, stderr=subprocess.STDOUT, check=False)
    receipts = [str(path) for path in sorted(output.glob("*receipt.json")) if path.stat().st_mtime_ns >= started]
    runtime_path = output / f"{host}-edge-runtime-receipt.json"
    runtime_expected = {case for case in CASES if case != "EC-07" and args.case in (None, case)}
    runtime = json.loads(runtime_path.read_text(encoding="utf-8")) if str(runtime_path) in receipts else {}
    runtime_passed = {row["id"] for row in runtime.get("cases", []) if row["status"] == "passed"}
    author_expected = set()
    if host == "editor":
        if args.case in (None, "EC-07"):
            author_expected.update({("EC-07", "wide"), ("EC-07", "200px")})
        if args.case in (None, "EC-08"):
            author_expected.update({("EC-08.play-stop", "wide"), ("EC-08.play-stop", "200px")})
    author_path = output / "editor-edge-author-receipt.json"
    author = json.loads(author_path.read_text(encoding="utf-8")) if str(author_path) in receipts else {}
    author_passed = {(row["case"], row["layout"]) for row in author.get("cases", []) if row["ok"]}
    passed = not process.returncode and runtime_expected == runtime_passed and author_expected == author_passed
    result.update(status="passed" if passed else "failed",
                  missing_runtime=sorted(runtime_expected - runtime_passed), missing_author=sorted(author_expected - author_passed),
                  exit_code=process.returncode, reports=receipts, log=str(log))
    print(f"{host}: exit {process.returncode}, {len(receipts)} fresh receipts, {log}")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, required=True)
    parser.add_argument("--player", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--case", choices=CASES)
    parser.add_argument("--fixtures", type=Path)
    parser.add_argument("--commit")
    parser.add_argument("--candidate", type=Path, help="defaults to candidate.json next to Editor")
    parser.add_argument("--no-capture", action="store_true", help="run Scene input replay without writing offscreen frames")
    args = parser.parse_args()
    editor = args.editor.resolve(strict=True)
    player = args.player.resolve(strict=True)
    manifest_commit, manifest = identify_candidate(editor.parent, args.candidate)
    commit = args.commit or manifest_commit
    if not commit:
        raise ValueError("Candidate commit missing. Provide candidate.json, --commit, or ME_EDGE_CANDIDATE_COMMIT.")
    if manifest and (commit != manifest_commit or any(
        sha256(executable) != manifest["artifacts"][f"me-{host}"]["sha256"]
        for host, executable in (("editor", editor), ("player", player))
    )):
        raise ValueError("Candidate commit or executable hash differs from candidate.json")
    output = args.output.resolve() / f"run-{uuid4().hex[:8]}"
    output.mkdir(parents=True, exist_ok=False)

    editor_output = output / "editor"
    started = time.time_ns()
    observed_editor = run_host("editor", editor, editor_output, args, commit)
    authored_paths = [
        editor_output / "EC-07-wide/project/assets/edge.mscene.ron",
        editor_output / "EC-08.play-stop-wide/project/assets/edge.mscene.ron",
    ]
    authored = next((path for path in authored_paths if path.is_file() and path.stat().st_mtime_ns >= started), None)
    observed_player = run_host("player", player, output / "player", args, commit, authored)
    required_author = args.case in (None, "EC-08")
    exit_code = int(any(host["status"] == "failed" for host in (observed_editor, observed_player)) or (required_author and not authored))
    report = output / "edge-collider-2d-receipt.json"
    report.write_text(json.dumps({
        "schema_version": 1, "candidate_commit": commit, "selected_case": args.case, "build": manifest,
        "editor": observed_editor, "player": observed_player, "exit_code": exit_code,
        "authored_scene": {"path": str(authored), "sha256": sha256(authored)} if authored else None,
    }, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"Edge Collider 2D receipt: {report}")
    return exit_code


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError) as error:
        print(error, file=sys.stderr)
        sys.exit(1)

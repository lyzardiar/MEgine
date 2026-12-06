#!/usr/bin/env python3
"""Collect verified VirtualList stdout into the standalone reconciliation inputs."""

import argparse
import hashlib
import json
from pathlib import Path


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def write(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def collect(candidate_path, log, output, host, resolution):
    candidate = json.loads(candidate_path.read_text(encoding="utf-8-sig"))
    artifact = candidate["artifacts"]["me-" + host]
    executable = candidate_path.parent / artifact.get("path", f"me-{host}.exe")
    sha256 = digest(executable)
    if sha256 != artifact["sha256"]:
        raise ValueError(f"candidate executable hash mismatch: {executable}")
    identity = {"host": host, "resolution": resolution}
    run = []
    runs = {}
    for line in log.read_text(encoding="utf-8-sig").splitlines():
        if line.startswith("VirtualList replay "):
            marker = json.loads(line.removeprefix("VirtualList replay "))
            key = (marker["host"], marker["resolution"])
            if key in runs:
                raise ValueError(f"duplicate replay section {key}")
            run = runs[key] = []
        run.append(line)
    run = runs.get((host, resolution), [])
    ids = [f"F{i:02}" for i in range(34)]
    frames = [json.loads(line.removeprefix("VirtualList frame ")) for line in run if line.startswith("VirtualList frame ")]
    passed = [line.split("Canvas checkpoint ", 1)[1].removesuffix(" PASS") for line in run
              if "Canvas checkpoint " in line and line.endswith(" PASS")]
    if [frame["frame"] for frame in frames] != ids or passed != ids:
        raise ValueError(f"{host}/{resolution}: expected 34 ordered observations and PASS markers")

    def event(kind, frame):
        prefix = "VirtualList " + kind + " "
        events = [json.loads(line.removeprefix(prefix)) for line in run if line.startswith(prefix)]
        return [observation for observation in events if observation["frame"] == frame]

    guards = event("guard hit", "F19")
    pixels = event("pixel", "F19")
    clicks = event("row callback", "F27")
    if len(guards) != 1 or len(pixels) != 3 or len(clicks) != 1:
        raise ValueError(f"{host}/{resolution}: incomplete F19 pixels/guard or F27 callback")
    identity.update(commit=candidate["source"]["commit"], executable_sha256=sha256)
    output.mkdir(parents=True, exist_ok=True)
    report = output / f"{host}-{resolution}-report.json"
    probe = output / f"{host}-{resolution}-probe.json"
    write(report, {**identity, "frames": frames[:28]})
    write(probe, {**identity, "frame": "F19", "report_sha256": digest(report), "pixels": [item["pixel"] for item in pixels],
                  "guard_hit": guards[0]["guard_hit"], "f27_click": clicks[0]["click"]})
    print(f"Collected {host}/{resolution}: 28 canonical frames, 6 hold/reorder checkpoints")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", required=True, type=Path)
    parser.add_argument("--log", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--host", required=True, choices=("editor", "player"))
    parser.add_argument("--resolution", required=True, choices=("1280x720", "1024x768"))
    args = parser.parse_args()
    try:
        collect(args.candidate, args.log, args.out, args.host, args.resolution)
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"FAIL: {error}\n")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Exercise SpriteShape2D fallback image parity with synthetic frames."""
import argparse
import importlib.util
import json
import re
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
def load(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module

verify = load("verify", "scripts/verify-sprite-shape-2d.py")
generate = load("generate", "scripts/generate-sprite-shape-2d-textures.py")
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--fallback-alpha-delta", type=int, choices=(0, 1), default=0)
args = parser.parse_args()
artifacts = ROOT / "tmp/docs-artifacts"
artifacts.mkdir(parents=True, exist_ok=True)
document = (ROOT / "docs/designs/sprite-shape-2d.md").read_text(encoding="utf-8")
with tempfile.TemporaryDirectory(prefix="sprite-shape-parity-", dir=artifacts) as directory:
    sandbox = Path(directory)
    for scene in (1, 2):
        pattern = r"\| `S" + str(scene) + r"-P\d+` \| `\((\d+), (\d+)\)` \| .*?\| \*\*`\((\d+), (\d+), (\d+), (\d+)\)`\*\*"
        probes = re.findall(pattern, document)
        if len(probes) != 13: raise ValueError(f"expected 13 scene {scene} probes, got {len(probes)}")
        pixels = bytearray(640 * 360 * 4)
        for probe in probes:
            x, y, *rgba = map(int, probe)
            offset = (y * 640 + x) * 4
            pixels[offset:offset + 4] = bytes(rgba)
        png = generate.encode_png_rgba8(640, 360, pixels)
        for host in "EP":
            for tag in ("pad2", "pad8"):
                (sandbox / f"{host}_s{scene}_{tag}.png").write_bytes(png)
        if scene == 1:
            pixels[3] += args.fallback_alpha_delta
            (sandbox / "P_s1_fallback.png").write_bytes(generate.encode_png_rgba8(640, 360, pixels))
    (sandbox / "editor_verify_report.json").write_text(json.dumps({"atlas_sampling_verified": True, "rebake_mesh_rebuilds": 0, "self_intersect_warnings": 1}), encoding="utf-8")
    print(f"fallback (0,0) alpha delta={args.fallback_alpha_delta}", flush=True)
    verify.compare(sandbox)

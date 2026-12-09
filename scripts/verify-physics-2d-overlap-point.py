"""Verify each OP2 receipt against the specification, then compare the two sides."""

import argparse
import hashlib
import json
import re
import struct
import sys
from pathlib import Path


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate JSON key {key!r}")
        result[key] = value
    return result


def f32(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def box(x, y, hx, hy):
    return abs(x) <= hx and abs(y) <= hy


def segment_distance_squared(x, y, start, end):
    closest_x = min(end, max(start, x))
    return (x - closest_x) ** 2 + y ** 2


def closed_region(x, y, left, bottom, right, top):
    return left <= x <= right and bottom <= y <= top


def oracle(manifest):
    symbols = manifest["symbols"]
    inputs = manifest["sample_inputs"]
    expected = []

    def record(stage, case, truth, phase="f0"):
        rows = inputs[stage]
        require(len(rows) == len(truth), f"fixture/{stage}: wrong sample count")
        for (label, owners), (sample_id, sample_label, _, _) in zip(truth, rows):
            require((sample_id, sample_label) == (case, label), f"fixture/{stage}: expected {case}/{label}")
            step = {"no-world": None, "fixed": 1}.get(phase, 0)
            ids = [str(symbols[owner]) for owner in owners]
            expected.append(dict(id=case, label=label, phase=phase, fixed_step=step, ctx=ids, me=ids,
                                 frozen=True, query_state_unchanged=True if case == "OP2-09" else None))

    def geometry(stage, case, labels, predicate, symbol, offset=(0, 0)):
        truth = []
        for label, (_, _, point, _) in zip(labels.split(), inputs[stage], strict=True):
            x, y = (f32(axis) - origin for axis, origin in zip(point, offset, strict=True))
            truth.append((label, [symbol] if predicate(x, y) else []))
        record(stage, case, truth)

    shape_truth = []
    shapes = [
        ("B", "box-in box-edge box-corner box-out", lambda x, y: box(x, y, 2, 1)),
        ("C", "circle-in circle-edge circle-out circle-aabb", lambda x, y: (x - 8) ** 2 + y ** 2 <= 1),
        ("K", "capsule-side capsule-cap capsule-out capsule-aabb", lambda x, y: segment_distance_squared(x, y, 15, 17) <= 0.25),
    ]
    for symbol, labels, predicate in shapes:
        for label in labels.split():
            (_, _, (x, y), _) = inputs["shape"][len(shape_truth)]
            shape_truth.append((label, [symbol] if predicate(f32(x), f32(y) - 16) else []))
    record("shape", "OP2-01", shape_truth)
    geometry("vertical", "OP2-01", "capsule-y", lambda x, y: segment_distance_squared(y, x - 16, -1, 1) <= 0.25, "K", (0, 16))
    geometry("rotation", "OP2-02", "rot-in rot-out offset-out", lambda x, y: box(y - 5, 4 - x, 2, 0.5), "R", (24, 0))

    region_truth = []
    for index, label in enumerate("poly-in poly-edge poly-vertex poly-gap ring-fill ring-wall ring-hole ring-out".split()):
        (_, _, (x, y), _) = inputs["region"][index]
        x, y = f32(x), f32(y) - 32
        if index < 4:
            inside = closed_region(x, y, 0, 0, 4, 1) or closed_region(x, y, 0, 0, 1, 4)
            owners = ["P"] if inside else []
        else:
            owners = ["G"] if closed_region(x, y, 8, 0, 12, 4) and not (9 < x < 11 and 1 < y < 3) else []
        region_truth.append((label, owners))
    record("region", "OP2-03", region_truth)
    geometry("edge", "OP2-04", "edge-line edge-close edge-limit edge-far edge-tip edge-extension",
             lambda x, y: segment_distance_squared(x, y, 0, 2) <= f32(1e-5) ** 2, "E")

    filters = []
    layers = [("H31", 31, False), ("T", 0, True), ("S", 0, False), ("U", 1, False)]
    labels = "default all high-bit layer-zero sensor-only zero-mask no-types self explicit same conflict".split()
    for label, (_, _, _, options) in zip(labels, inputs["filter"], strict=True):
        options = options or {}
        mask = options.get("layerMask", 0xFFFFFFFF)
        explicit = options.get("excludeEntity")
        self_excluded = options.get("excludeSelf", False)
        allowed = [name for name, layer, sensor in layers if mask & (1 << layer)
                   and options.get("includeSensors" if sensor else "includeSolids", not sensor)
                   and name != explicit and not (self_excluded and name == "S")]
        filters.append((label, [] if self_excluded and explicit not in (None, "S") else allowed))
    record("filter", "OP2-05", filters)
    record("order", "OP2-06", [("ordered", "ALHMN"), ("repeat", "ALHMN")])
    record("reverse", "OP2-06", [("reverse", "ALHMN")])
    record("chunks", "OP2-07", [("chunk-seam", "D"), ("chunk-left", "D"), ("chunk-right", "D"), ("chunk-excluded", [])])
    invalid = ("missing-point null-point short long hole string nan inf f32-overflow null-options array-options "
               "function-options negative-mask fraction-mask overflow-mask bad-bool bad-ref")
    record("invalid", "OP2-08", [(label, []) for label in invalid.split()] + [("recover", "V")])
    record("no-world", "OP2-08", [("no-world", [])], "no-world")
    for label, owners, phase in [
        ("initial", ["Q"], "f0"), ("unpublished-old", ["Q"], "before-sync"), ("unpublished-new", [], "before-sync"),
        ("published-old", [], "after-sync"), ("published-new", ["Q"], "after-sync"),
        ("replacement", ["Q2"], "after-sync"), ("fixed", ["Q2"], "fixed"),
    ]:
        record(label, "OP2-09", [(label, owners)], phase)
    require(len(expected) == 74 and len({(row["id"], row["label"]) for row in expected}) == 74, "invalid oracle sample coverage")
    return expected


def read_report(path, side, digest, expected):
    report = json.loads(path.read_bytes(), object_pairs_hook=unique_object)
    require(isinstance(report, dict) and set(report) == {"schema", "side", "fixture_sha256", "errors", "samples"}, f"{side}: invalid receipt fields")
    require(report["schema"] == "me.overlap-point-2d.v1" and report["side"] == side, f"{side}: wrong schema or side")
    require(report["fixture_sha256"] == digest, f"{side}: wrong fixture digest")
    require(report["errors"] == [], f"{side}: script errors {report['errors']!r}")
    samples = report["samples"]
    require(isinstance(samples, list) and len(samples) == len(expected), f"{side}: expected {len(expected)} samples")
    for want, got in zip(expected, samples):
        where = f"{side}/{want['id']}/{want['label']}"
        require(isinstance(got, dict) and set(got) == set(want), f"{where}: invalid sample fields")
        for key, value in want.items():
            require(type(got[key]) is type(value) and got[key] == value, f"{where}: {key} expected {value!r}, got {got[key]!r}")
    return samples


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("editor", type=Path)
    parser.add_argument("player", type=Path)
    parser.add_argument("--manifest", type=Path, default=Path(__file__).resolve().parents[1] / "assets/physics-2d-overlap-point/overlap-point-fixture.json")
    args = parser.parse_args()
    try:
        raw = args.manifest.read_bytes().replace(b"\r\n", b"\n")
        manifest = json.loads(raw, object_pairs_hook=unique_object)
        require(set(manifest["source_sha256"]) == {"assets/scenes/Main.mscene.ron", "assets/scripts/OverlapPointChecks.js"}, "fixture source list is incomplete")
        for name, digest in manifest["source_sha256"].items():
            contents = (args.manifest.parent / name).read_bytes().replace(b"\r\n", b"\n")
            require(re.fullmatch(r"[a-f0-9]{64}", digest) and hashlib.sha256(contents).hexdigest() == digest, f"fixture/{name}: content digest mismatch")
        digest = hashlib.sha256(raw).hexdigest()
        expected = oracle(manifest)
        editor = read_report(args.editor, "editor-play", digest, expected)
        player = read_report(args.player, "cooked-player", digest, expected)
        require(editor == player, "Editor and Player samples differ")
    except (ValueError, TypeError, KeyError, OSError) as error:
        print(f"OP2 verification failed: {error}", file=sys.stderr)
        return 1
    print(f"OP2: {len(expected)} samples per side verified against independent truth and each other")
    return 0


if __name__ == "__main__":
    sys.exit(main())

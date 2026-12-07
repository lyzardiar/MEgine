#!/usr/bin/env python3
"""Validate and compare capsule-cast-2d.json from Editor Play and cooked Player."""

import argparse
import json
import math
from pathlib import Path


CASES = tuple(f"CC-{index:02}" for index in range(1, 9))
SAMPLE_COUNTS = dict(zip(CASES, (4, 3, 6, 4, 48, 10, 5, 1)))
SCHEDULE = tuple(("F0" if step == 0 else "fixed", step, case) for step in range(4) for case in CASES)
TOLERANCE = 1e-5
CHAIN_DISTANCE = 2 + 2**-20
CHAIN_TOLERANCE = 2**-22
CHAIN_LABEL = "global-tolerance-window"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate JSON field {key!r}")
        result[key] = value
    return result


def fields(value, keys, where):
    require(type(value) is dict and value.keys() == keys, f"{where}: expected fields {', '.join(sorted(keys))}")


def number(value):
    return type(value) in (float, int) and math.isfinite(value)


def validate_hit(hit, where):
    fields(hit, {"entity", "stable_id", "isSensor", "distance", "center", "normal"}, where)
    require(type(hit["entity"]) is str and hit["entity"].strip(), f"{where}: missing entity name")
    require(type(hit["stable_id"]) is int and 0 < hit["stable_id"] < 2**64, f"{where}: invalid stable_id")
    require(type(hit["isSensor"]) is bool, f"{where}: invalid isSensor")
    require(number(hit["distance"]) and hit["distance"] >= 0, f"{where}: invalid distance")
    for key in ("center", "normal"):
        vector = hit[key]
        require(type(vector) is list and len(vector) == 2 and all(map(number, vector)), f"{where}: invalid {key}")
    require(abs(math.hypot(*hit["normal"]) - 1) <= TOLERANCE, f"{where}: non-unit normal")


def read_report(path):
    report = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_object)
    fields(report, {"cases", "errors"}, path)
    require(report["errors"] == [], f"{path}: probe errors {report['errors']!r}")
    cases = report["cases"]
    require(type(cases) is list and len(cases) == len(SCHEDULE), f"{path}: expected {len(SCHEDULE)} case records")
    initial_labels = {}
    for record, expected in zip(cases, SCHEDULE):
        phase, step, case = expected
        where = f"{path} {phase}/{step}/{case}"
        fields(record, {"id", "phase", "step", "passed", "details"}, where)
        require(type(record["step"]) is int and (record["phase"], record["step"], record["id"]) == expected,
                f"{where}: out-of-order record {record['phase']}/{record['step']}/{record['id']}")
        require(record["passed"] is True, f"{where}: failed case {record['details']!r}")
        samples = record["details"]
        require(type(samples) is list and len(samples) == SAMPLE_COUNTS[case],
                f"{where}: expected {SAMPLE_COUNTS[case]} samples")
        labels = set()
        for sample in samples:
            fields(sample, {"label", "hit"}, where)
            label = sample["label"]
            require(type(label) is str and label.strip() and label not in labels, f"{where}: empty or duplicate label {label!r}")
            labels.add(label)
            if sample["hit"] is not None:
                validate_hit(sample["hit"], f"{where}/{label}")
            if case == "CC-07" and label == CHAIN_LABEL:
                require(sample["hit"] is not None and abs(sample["hit"]["distance"] - CHAIN_DISTANCE) <= CHAIN_TOLERANCE,
                        f"{where}/{label}: invalid tolerance-chain distance")
        if case == "CC-07":
            require(CHAIN_LABEL in labels, f"{where}: missing {CHAIN_LABEL} sample")
        ordered = [sample["label"] for sample in samples]
        if step == 0:
            initial_labels[case] = ordered
        else:
            require(ordered == initial_labels[case], f"{where}: sample labels or order differ from F0")
    return cases


def compare_hit(editor, player, distance_tolerance, where):
    if editor is None or player is None:
        require(editor is player, f"{where}: hit/miss mismatch")
        return
    for key in ("entity", "stable_id", "isSensor"):
        require(editor[key] == player[key], f"{where}: {key} differs ({editor[key]!r} vs {player[key]!r})")
    a, b = editor["distance"], player["distance"]
    zero = a == 0 or b == 0
    require(abs(a - b) <= (0 if zero else distance_tolerance), f"{where}: distance differs ({a} vs {b})")
    limit = 0 if zero else TOLERANCE
    for key in ("center", "normal"):
        for axis, (a, b) in enumerate(zip(editor[key], player[key])):
            require(abs(a - b) <= limit, f"{where}: {key}[{axis}] differs ({a} vs {b})")


def compare(editor, player):
    total = 0
    for left, right in zip(editor, player):
        case = left["id"]
        where = f"{left['phase']}/{left['step']}/{case}"
        left_samples, right_samples = left["details"], right["details"]
        require([item["label"] for item in left_samples] == [item["label"] for item in right_samples],
                f"{where}: sample labels or order differ")
        for a, b in zip(left_samples, right_samples):
            label = a["label"]
            tolerance = CHAIN_TOLERANCE if case == "CC-07" and label == CHAIN_LABEL else TOLERANCE
            compare_hit(a["hit"], b["hit"], tolerance, f"{where}/{label}")
            total += 1
    return total


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("editor", type=Path, help="Editor capsule-cast-2d.json")
    parser.add_argument("player", type=Path, help="Player capsule-cast-2d.json")
    options = parser.parse_args()
    try:
        samples = compare(read_report(options.editor), read_report(options.player))
    except (OSError, ValueError, OverflowError, RecursionError) as error:
        parser.exit(1, f"Capsule Cast 2D reconciliation failed: {error}\n")
    print(f"Capsule Cast 2D: {len(SCHEDULE)} cases, {samples} ordered samples matched")


if __name__ == "__main__":
    main()

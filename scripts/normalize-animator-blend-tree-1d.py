#!/usr/bin/env python3
"""Convert one host's BT1-06 trace directory into the reconciliation format."""

import argparse
import json
import sys
from pathlib import Path


# Each tuple names the canonical case, raw case, full step count and selected rows.
CASES = (
    ("weights", "weights", 10, slice(None)),
    ("transition", "exit", 13, slice(None)),
    ("sample", "fractional", 1, slice(None)),
    ("missing", "missing-tracks", 5, slice(4, 5)),
    ("interrupt", "interrupt", 11, slice(9, 11)),
)


def unique_channels(channels):
    result = {}
    for channel in channels:
        key = channel["slot"], channel["property"]
        if key in result:
            raise ValueError(f"duplicate channel {key}")
        result[key] = channel["value"]
    return result


def slot_channels(channels, slot, frame_property):
    frame = channels[slot, frame_property]
    opacity_property = "ImageOpacity" if frame_property == "ImageFrame" else "SpriteOpacity"
    result = {"opacity": channels[slot, opacity_property], "slice": frame["slice"], "frame_guid": frame["guid"]}
    if frame_property == "ImageFrame":
        result["x"] = channels[slot, "AnchoredPosition"][0]
    return result


def normalize_row(row):
    transition = row["transition"]
    active = transition["active"]
    started = transition["started"]
    completed = transition["completed"]
    frozen = transition["frozen_channels"]
    if (frozen is not None) != (active is not None and active["source_is_frozen"]):
        raise ValueError("frozen source does not match active transition")
    raw_channels = row["channels"]
    channels = unique_channels(raw_channels)
    role = "state" if active is None else "target"
    return {
        **row,
        "parameter_effective": row["parameter_input"] if row["parameter_effective"] is None else row["parameter_effective"],
        "children": [
            {**child, "index": child["threshold_index"], "role": role if child["role"] == "target" else child["role"]}
            for child in row["children"]
        ],
        "transition": {
            **transition,
            "started": started is not None,
            "completed": completed is not None,
            "started_index": started,
            "completed_index": completed,
            "weight": "cut" if started is not None and started == completed and active is None else transition["weight"],
            "frozen_source": None if frozen is None else slot_channels(unique_channels(frozen), 2, "ImageFrame"),
        },
        "raw_channels": raw_channels,
        "channels": {"sprite": slot_channels(channels, 1, "SpriteFrame"), "canvas": slot_channels(channels, 2, "ImageFrame")},
    }


def normalize(directory):
    result = {}
    for case, raw_case, length, selected in CASES:
        path = directory / f"{raw_case}.json"
        try:
            report = json.loads(path.read_text(encoding="utf-8"))
            rows = report["steps"]
            if report["schema_version"] != 1 or report["case"] != raw_case:
                raise ValueError("unexpected trace schema or case")
            if [row["step"] for row in rows] != list(range(length)):
                raise ValueError(f"expected ordered F0–F{length - 1}")
            result[case] = [normalize_row(row) for row in rows[selected]]
        except (ValueError, TypeError, KeyError, IndexError) as error:
            raise ValueError(f"{path}: {error}") from error
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace_dir", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        result = normalize(args.trace_dir)
        args.output.write_text(json.dumps(result, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    except (OSError, ValueError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    print(f"Normalized {sum(map(len, result.values()))} rows: {args.output}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

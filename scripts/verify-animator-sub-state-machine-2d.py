#!/usr/bin/env python3
"""Check both SSM-05/06 runtime traces against the fixed-step acceptance table."""
import argparse
import json
from pathlib import Path

STATES = {
    "Idle": ("Root/Idle", 1, None, 0),
    "A1": ("Root/A/A1", 2, 6, 1),
    "A2": ("Root/A/A2", 3, 6, 2),
    "B1": ("Root/B/B1", 4, 7, 3),
    "Done": ("Root/Done", 5, None, 4),
}
# state, raw tick, edge started, edge completed, weight, x, slice, delivered events
HEAD = [
    ("Idle", 0, None, None, None, 0, 0, ("Idle",)),
    ("A1", 0, 8, 8, 1, 10, 1, ("A1",)),
    ("A2", 0, 9, 9, 1, 20, 2, ("A2",)),
    ("B1", 0, 10, None, 4/15, 28, 2, ("A2.exit", "B1")),
]
TAIL = [
    ("B1", 0, 12, 12, 1, 50, 3, ("B1",)),
    ("Idle", 0, 13, 13, 1, 0, 0, ("Idle",)),
]
CASES = {
    "sub-state-machine": HEAD + [
        ("Done", 0, 11, None, 4/15, 716/15, 3, ("Done",)),
        ("Done", 1, None, None, 8/15, 892/15, 4, ("Done.step",)),
        ("Done", 2, None, None, 12/15, 1068/15, 4, ()),
        ("Done", 3, None, 11, 1, 80, 4, ()),
    ] + TAIL,
    "locked": HEAD + [
        ("B1", 1, None, None, 8/15, 36, 3, ("B1.step",)),
        ("B1", 2, None, None, 12/15, 44, 3, ()),
        ("B1", 3, None, 10, 1, 50, 3, ()),
        ("Done", 0, 11, None, 4/15, 58, 3, ("Done",)),
    ] + TAIL,
    "hard-cut": HEAD + [
        ("Done", 0, 11, 11, 1, 80, 4, ("Done",)),
        ("Done", 1, None, None, None, 80, 4, ("Done.step",)),
        ("Done", 2, None, None, None, 80, 4, ()),
        ("Done", 3, None, None, None, 80, 4, ()),
    ] + TAIL,
    "invalid-links": HEAD[:3] + [
        ("A2", tick, None, None, None, 20, 2, ("A2.exit",) if tick == 1 else ())
        for tick in range(1, 8)
    ],
    "invalid-entry": [("", None, None, None, None, 0, 4, ())] * 10,
}
INPUTS = {1: "EnterA", 2: "NextA", 3: "EnterB", 4: "Finish", 8: "ReturnB", 9: "Reset"}
CONSUME = dict(zip(range(8, 14), INPUTS.values()))


def equals(actual, expected, field):
    if isinstance(expected, float):
        if not isinstance(actual, (int, float)) or not abs(actual - expected) <= 1e-5:
            raise ValueError(f"{field}: expected {expected!r}, got {actual!r}")
    elif actual != expected:
        raise ValueError(f"{field}: expected {expected!r}, got {actual!r}")


def channel(channels, slot, prop):
    return next(row["value"] for row in channels if row["slot"] == slot and row["property"] == prop)


def verify(report, case):
    equals(report["schema_version"], 1, "schema_version")
    equals(report["case"], case, "case")
    rows = report["steps"]
    equals(len(rows), 10, "number of fixed steps")
    latches = dict.fromkeys(INPUTS.values(), False)
    sequence = 0
    identities = {}
    for step, (row, truth) in enumerate(zip(rows, CASES[case])):
        try:
            state, raw, started, completed, weight, x, slice_id, events = truth
            path, leaf_id, group_id, _ = STATES.get(state, (None, None, None, None))
            if step in INPUTS:
                latches[INPUTS[step]] = True
            equals(row["triggers_before"], latches, "Trigger before")
            if started:
                latches[CONSUME[started]] = False
            equals(row["triggers_after"], latches, "Trigger after")
            for key, expected in {
                "step": step, "state": state, "path": path, "leaf_id": leaf_id, "group_id": group_id,
                "raw_tick": raw, "local_tick": min(raw, 4) if raw is not None else None,
                "state_time": (raw or 0)/60, "normalized_time": min(raw or 0, 4)/4,
            }.items():
                equals(row[key], expected, key)
            guid = row["controller_guid"]
            if not isinstance(guid, str) or not guid:
                raise ValueError("missing Controller GUID")
            equals(guid, rows[0]["controller_guid"], "Controller GUID")
            transition = row["transition"]
            active = transition["active"]
            expected_interruption = 10 if step == 4 and case in ("sub-state-machine", "hard-cut") else (
                11 if step == 8 and case == "locked" else None)
            for key, expected in {"started_id": started, "completed_id": completed, "weight": weight, "interrupted_id": expected_interruption}.items():
                equals(transition[key], expected, key)
            equals(active is not None, weight is not None and weight < 1, "active")
            equals(channel(row["channels"], 2, "AnchoredPosition")[0], float(x), "Canvas x")
            for slot, prop in ((1, "SpriteFrame"), (2, "ImageFrame")):
                equals(channel(row["channels"], slot, prop)["slice"], slice_id, f"slice {slot}")
            if case == "sub-state-machine" and 4 <= step <= 6:
                equals(active["source_is_frozen"], True, "frozen source")
                frozen = transition["frozen_channels"]
                equals(channel(frozen, 2, "AnchoredPosition")[0], 36.0, "frozen x")
                equals(channel(frozen, 1, "SpriteFrame")["slice"], 3, "frozen slice")
            else:
                equals(transition["frozen_channels"], None, "frozen source")
            equals(len(row["events"]), len(events), "event count")
            if state:
                equals(row["clip_guid"], identities.setdefault(state, row["clip_guid"]), "state Clip GUID")
            for actual, event in zip(row["events"], events):
                sequence += 1
                leaf, _, suffix = event.partition(".")
                expected = {
                    "sequence": sequence, "state": leaf, "tick": int(bool(suffix)),
                    "function": event.replace(".", "_"), "slot": 0, "script_slots": [1], "parameter": {"String": event},
                }
                for key, value in expected.items():
                    equals(actual[key], value, f"event {key}")
                equals(actual["clip_guid"], identities[leaf], "event Clip GUID")
            diags = row["diagnostics"]
            if case == "invalid-links":
                equals(len(diags), 1, "diagnostics")
                if diags[0]["controller_guid"] != guid or "[ID 10]" not in diags[0]["detail"] or "edges[2].target" not in diags[0]["detail"]:
                    raise ValueError("missing stable edge identity in diagnostic")
            elif case == "invalid-entry":
                equals(len(diags), 1, "diagnostics")
                if diags[0]["controller_guid"] != guid or "[ID 900]" not in diags[0]["detail"] or "root_entry" not in diags[0]["detail"]:
                    raise ValueError("missing invalid root entry diagnostic")
            else:
                equals(diags, [], "diagnostics")
        except (KeyError, IndexError, StopIteration, TypeError, ValueError) as error:
            raise ValueError(f"{case} F{step}: {error}") from error
    summary = report["event_summary"]
    for key, expected in {"dispatched": sequence, "slot_commits": sequence, "slot_rollbacks": 0, "skipped": 0, "warnings": 0}.items():
        equals(summary[key], expected, f"summary {key}")


def compare(left, right, field="trace"):
    if isinstance(left, dict) and isinstance(right, dict):
        equals(set(left), set(right), f"{field} keys")
        for key in left:
            compare(left[key], right[key], f"{field}.{key}")
    elif isinstance(left, list) and isinstance(right, list):
        equals(len(left), len(right), f"{field} count")
        for index, (a, b) in enumerate(zip(left, right)):
            compare(a, b, f"{field}[{index}]")
    else:
        equals(left, right, field)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("editor", type=Path)
    parser.add_argument("player", type=Path)
    args = parser.parse_args()
    try:
        for case in CASES:
            traces = [json.loads((path / f"{case}.json").read_text(encoding="utf-8")) for path in (args.editor, args.player)]
            for trace in traces:
                verify(trace, case)
            compare(*traces)
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"SSM validation failed: {error}\n")
    print(f"SSM: {len(CASES)} cases, 10 steps each, 2 hosts; truth and parity passed")


if __name__ == "__main__":
    main()

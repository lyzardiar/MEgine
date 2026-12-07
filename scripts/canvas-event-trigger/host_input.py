#!/usr/bin/env python3
"""Translate one QA scenario's input records to Editor Game and Player replay JSON."""

import argparse
import json
import pathlib
import re


SIMPLE = {
    "PlayFirstFrame": {"action": "play"},
    "PlayerFirstFrame": {"action": "play"},
    "Stop": {"action": "stop"},
    "Pause": {"action": "pause"},
    "Freeze": {"action": "freeze"},
    "Resume": {"action": "resume"},
    "Sync": {"action": "sync"},
    "Focused(false)": {"action": "focused", "focused": False},
    "Focused(true)": {"action": "focused", "focused": True},
    "EnterDown": {"action": "key", "key": "Enter", "down": True},
    "EnterUp": {"action": "key", "key": "Enter", "down": False},
    "Tab": {"action": "key", "key": "Tab", "down": True},
    "Disable(A)+Sync": {"action": "layout", "edits": [{"edit": "active", "entity": "A", "active": False}]},
    "Destroy(A)+Sync": {"action": "layout", "edits": [{"edit": "despawn", "entity": "A"}]},
    "ReplaceS3WithSameName": {"action": "attach_replacement_slot", "target_id": 201, "missing_slot_id": 3, "same_asset_as_slot_id": 1},
}


def translate(action, points, mask):
    if action in SIMPLE:
        return SIMPLE[action]
    pointer = re.fullmatch(r"(?:Edit)?(Move|Down|Up)\(([^)]+)\)", action)
    if pointer:
        edge, name = pointer.groups()
        if name in points:
            return {"action": edge.lower(), "position": points[name]}
        if re.fullmatch(r"-?\d+,-?\d+", name):
            return {"action": edge.lower(), "position": [int(axis) for axis in name.split(",")]}
    if action == "Disable(A)+SetBClipLeft(80)+Sync":
        if mask is None:
            raise ValueError("the ET-08 fixture requires --b-mask naming B's RectMask2D with an unpadded left edge of 80")
        return {"action": "layout", "edits": [
            {"edit": "active", "entity": "A", "active": False},
            {"edit": "mask_left", "entity": mask, "padding": 0},
        ]}
    raise ValueError(f"unsupported replay input {action!r}")


def convert(fixture, case_id, mask):
    case = next((case for case in fixture["cases"] if case["case"] == case_id), None)
    if case is None:
        raise ValueError(f"unknown replay case {case_id!r}")
    steps = []
    for index, step in enumerate(case["steps"]):
        if step["step"] != index:
            raise ValueError(f"expected step {index}, got {step['step']}")
        try:
            steps.append(translate(step["action"], fixture["scene"]["points"], mask))
        except ValueError as error:
            raise ValueError(f"{case_id} step {index}: {error}") from error
    if not steps:
        raise ValueError(f"case {case_id!r} has no replay input")
    return {"case": case_id, "start_in_play": all(step["action"] != "play" for step in steps), "steps": steps}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("inventory", type=pathlib.Path, help="QA scenarios.json")
    parser.add_argument("case")
    parser.add_argument("--b-mask")
    parser.add_argument("--out", type=pathlib.Path, required=True)
    args = parser.parse_args()
    try:
        if args.out.resolve() == args.inventory.resolve():
            raise ValueError("output must be distinct from the QA inventory")
        fixture = json.loads(args.inventory.read_text(encoding="utf-8-sig"))
        replay = convert(fixture, args.case, args.b_mask)
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(replay, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    except (OSError, ValueError, KeyError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()

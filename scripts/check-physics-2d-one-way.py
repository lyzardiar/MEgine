#!/usr/bin/env python3
"""Compare real Editor and Player fixed-step reports for OW-08 through OW-12."""

import argparse
import json
import math
from pathlib import Path


def load(path):
    with path.open(encoding="utf-8-sig") as stream:
        return json.load(stream)


def phase(report, step, name="after_writeback"):
    return next(p for p in report["steps"][step]["phases"] if p["phase"] == name)


def body(report, step, name, sample="after_writeback"):
    return phase(report, step, sample)["bodies"][name]


def pair_events(report, actor, deck, category="collisions"):
    ids = {name: int(key) for key, name in report["entities"].items()}
    pair = {ids[actor], ids[deck]}
    return [
        (step["step"], event)
        for step in report["steps"][1:]
        for event in step["phases"][-1]["events"][category]
        if set(event[1:3]) == pair
    ]


def sequence(events):
    return [event[0] for _, event in events]


def timed(events):
    return [[step, event[0]] for step, event in events]


def normal_to_actor(report, actor, entry):
    _, event = entry
    if report["entities"][str(event[2])] == actor:
        return event[3]
    return [-component for component in event[3]]


def settled(sample):
    return 2.595 <= sample["position"][1] <= 2.605 and abs(sample["velocity"][1]) < 1e-3


def ballistic(start, speed, steps):
    # Distinguish one Euler integration per host step from four solver integrations.
    t = steps / 60
    vy = speed - 9.81 * t
    return {
        "analytic_position": start + speed * t - 9.81 * t * t / 2,
        "semi_implicit_euler_position": start + speed * t - 9.81 * steps * (steps + 1) / (2 * 60**2),
        "four_solver_substeps_position": start + speed * t - 9.81 * steps * (4 * steps + 1) / (8 * 60**2),
        "velocity": vy,
    }


class Evidence:
    def __init__(self, identifier):
        self.id = identifier
        self.checks = []

    def check(self, label, condition, expected, actual, note=None):
        row = {"check": label, "pass": bool(condition), "specification": expected, "actual": actual}
        if note is not None:
            row["note"] = note
        self.checks.append(row)

    def result(self):
        return {"id": self.id, "status": "pass" if all(c["pass"] for c in self.checks) else "fail", "checks": self.checks}


def entry_and_edge(gym, report):
    s1, s2, s4, deck = "Actor_S1", "Actor_S2", "Actor_S4", "Deck_Flat"
    # Rapier integrates four solver substeps. The contact event is published on
    # the first step starting at or below the deck after the descending crossing.
    def flight(y, speed, step):
        return ballistic(y, speed, step)["four_solver_substeps_position"]

    def landing(y, speed, start):
        return next(i + 1 for i in range(start, 130) if flight(y, speed, i) <= 2.6)

    first = pair_events(gym, s1, deck)
    report.check("S1 first landing", sequence(first) == ["Enter"] and first[0][0] == landing(2.95, 0, 1)
                 and normal_to_actor(gym, s1, first[0])[1] > 0.9998,
                 "Enter +Y at step 17, no Exit",
                 {"events": timed(first), "samples": {str(step): body(gym, step, s1) for step in (15, 16, 17)}},
                 {"step16_free_flight": ballistic(2.95, 0, 16), "geometric_touch_center": 2.6})
    sample = body(gym, 60, s1)
    report.check("S1 settled", settled(sample) and deck in sample["contacts"], "step 60 y=2.595..2.605, |vy|<1e-3 and support contact", sample)
    first = pair_events(gym, s2, deck)
    samples = {str(step): body(gym, step, s2) for step in (3, 13, 51, 90, 91, 92, 130)}
    at13 = samples["13"]
    top = max(range(1, 89), key=lambda step: body(gym, step, s2)["position"][1])
    first_step = first[0][0] if first else None
    approaching = body(gym, first_step, s2, "before_fixed_physics") if first_step else None
    report.check("S2 rising through the deck", abs(at13["position"][1] - flight(1.1, 8.4, 13)) < 0.001 and abs(at13["velocity"][1] - 6.2745) < 1e-4,
                 "step 3 approaches underside, step 13 y≈2.685, vy≈6.274", {k: samples[k] for k in ("3", "13")},
                 {"step13_free_flight": ballistic(1.1, 8.4, 13), "clear_top_center": 2.6})
    report.check("S2 apex", top == 51 and abs(samples["51"]["position"][1] - flight(1.1, 8.4, 51)) < 0.002,
                 "step 51 y≈4.679", {"peak_step": top, "step51": samples["51"]},
                 {"step51_free_flight": ballistic(1.1, 8.4, 51)})
    report.check("S2 descent and landing", sequence(first) == ["Enter"] and first_step == landing(1.1, 8.4, 51) and settled(samples["130"]),
                 "Enter at 92 following silent ascent, stable by 130; no Exit",
                 {"events": timed(first), "before_first_contact": approaching, "samples": {k: samples[k] for k in ("90", "91", "92", "130")}})
    edge = [body(gym, step, s4) for step in range(1, len(gym["steps"]))]
    max_dx = max(abs(state["position"][0] - 2.24) for state in edge)
    max_v_error = max(abs(state["velocity"][1] - ballistic(1.1, 7.5, step)["velocity"])
                      for step, state in enumerate(edge[:45], start=1))
    events = pair_events(gym, s4, deck)
    report.check("S4 side graze", max_dx < 1e-5 and max_v_error < 1e-4 and not events,
                 "no horizontal displacement or contact; ballistic rising velocity",
                 {"max_abs_dx": max_dx, "max_rising_velocity_error": max_v_error, "events": timed(events)})


def rotation(gym, report):
    slope, ceiling = "Deck_Slope30", "Deck_Inverted"
    actor = "Actor_S3_SlopeAbove"
    events = pair_events(gym, actor, slope)
    normal = normal_to_actor(gym, actor, events[0]) if events else [0.0, 0.0]
    state = body(gym, 60, actor)
    report.check("S3 support normal on 30-degree slope",
                 sequence(events) == ["Enter"] and sum(a*b for a, b in zip(normal, [-0.5, math.sqrt(3)/2])) > math.cos(math.radians(1))
                 and math.hypot(*state["velocity"]) < 1e-3 and slope in state["contacts"],
                 "settled on slope, one Enter within 1° of (-0.5,+0.866)", {"events": timed(events), "normal": normal, "step60": state})
    actor = "Actor_S3_SlopeBelow"
    events = pair_events(gym, actor, slope)
    through = body(gym, 20, actor)
    report.check("S3 lower slope upward pass", all(step > 51 for step, _ in events)
                 and abs(through["velocity"][1] - ballistic(1.0, 8.4, 20)["velocity"]) < 1e-4,
                 "zero Enter on upward crossing, free-flight speed", {"events": timed(events), "step20": through},
                 "A second encounter can occur on the subsequent descent under standard gravity.")
    above, below = "Actor_S3_CeilingAbove", "Actor_S3_CeilingBelow"
    passing, blocked = pair_events(gym, above, ceiling), pair_events(gym, below, ceiling)
    normal = normal_to_actor(gym, below, blocked[0]) if blocked else [0.0, 0.0]
    report.check("S3 mirrored ceiling", not passing and sequence(blocked) == ["Enter", "Exit"] and normal[1] < -0.9998
                 and body(gym, 40, above)["position"][1] < 1.4 and body(gym, 40, below)["velocity"][1] < 0,
                 "upper fall passes and lower jump is blocked by -Y normal",
                 {"above": timed(passing), "below": timed(blocked), "normal_to_lower_body": normal,
                  "step40_above": body(gym, 40, above), "step40_below": body(gym, 40, below)})


def drop_and_reentry(gym, report):
    actor, deck = "Actor_S5", "Deck_Flat"
    events = pair_events(gym, actor, deck)
    at150 = body(gym, 150, actor)
    before = body(gym, 151, actor, "before_script")
    committed = body(gym, 151, actor, "before_fixed_physics")
    pulse = body(gym, 151, actor)
    report.check("S5 sleeping drop pulse", at150["sleeping"] and deck in at150["contacts"]
                 and not before["exemptions"] and deck in committed["exemptions"]
                 and not pulse["sleeping"] and abs(pulse["velocity"][1] + 0.1635) < 1e-4
                 and [151, "Exit"] in timed(events),
                 "asleep and supported at 150, awake at 151 with vy≈-0.1635 and one Exit",
                 {"step150": at150, "before_script": before, "committed": committed, "after_writeback": pulse, "events": timed(events)})
    first_clear = next((step for step in range(152, 185) if deck not in body(gym, step, actor)["exemptions"]), None)
    at181 = body(gym, 181, actor)
    report.check("S5 overlap hold and removal", first_clear == 180 and body(gym, 179, actor)["position"][1] + 0.4 >= 1.795 > body(gym, 180, actor)["position"][1] + 0.4,
                 "holds through 179, first clear at 180 and top below 1.795",
                 {"first_clear": first_clear, "step180": body(gym, 180, actor), "step181": at181, "geometric_center_threshold": 1.795 - 0.4},
                 {"30_steps_from_150": ballistic(at150["position"][1], 0, 30),
                  "31_steps_from_150": ballistic(at150["position"][1], 0, 31)})
    jumped = body(gym, 185, actor, "before_fixed_physics")
    end_step = len(gym["steps"]) - 1
    end = body(gym, end_step, actor)
    free_ascent = max(abs(body(gym, step, actor)["velocity"][1] - ballistic(0.0, 9.0, step - 184)["velocity"])
                      for step in range(185, 221))
    report.check("S6 re-entry after expiry", abs(jumped["velocity"][1] - 9.0) < 1e-5 and not jumped["exemptions"] and free_ascent < 1e-4
                 and sequence(events) == ["Enter", "Exit", "Enter"] and events[-1][0] > 238 and settled(end),
                 "step 185 vy=+9, free ascent, second landing; Enter/Exit/Enter",
                 {"step185": jumped, "step240": body(gym, 240, actor), "last": end, "events": timed(events), "max_ascent_velocity_error": free_ascent},
                 "185 + 9/(9.81/60) puts the apex around step 240. Sample through step 320 to capture the landing.")


def invalid_legacy_and_seam(gym, legacy, archive, report):
    stage2 = phase(gym, 2, "before_fixed_physics")
    before_removal = phase(gym, 153, "before_script")
    after_removal = phase(gym, 153)
    gym_ids = {name: int(key) for key, name in gym["entities"].items()}
    report.check("S7 stale/inactive/empty/sensor/negative/NaN and despawn cleanup",
                 stage2["probe"] == "S7 rejected 6" and stage2["pass_through_count"] == 0
                 and gym_ids["Dead_Reference"] not in stage2["live_ids"]
                 and "Deck_Tmp" in before_removal["bodies"]["Actor_Tmp"]["exemptions"]
                 and "Actor_Tmp" not in after_removal["bodies"]
                 and before_removal["pass_through_count"] == after_removal["pass_through_count"] + 1,
                 "six rejection results and no new entries; removal drops exactly the active temporary entry",
                 {"step2_probe": stage2["probe"], "step2_table_size": stage2["pass_through_count"],
                  "step153_before": before_removal["pass_through_count"], "step153_after": after_removal["pass_through_count"],
                  "temporary_actor_removed": "Actor_Tmp" not in after_removal["bodies"]})
    sensor = "Deck_Sensor"
    for actor in ("Actor_S7_SensorAbove", "Actor_S7_SensorBelow"):
        triggers = pair_events(gym, actor, sensor, "triggers")
        solids = pair_events(gym, actor, sensor)
        report.check(actor + " trigger sequence", sequence(triggers) == ["Enter", "Exit"] and not solids
                     and not phase(gym, 2)["platforms"][sensor]["hooks"],
                     "one Trigger Enter/Exit, no Collision or one-way hook", {"triggers": timed(triggers), "collisions": timed(solids)})
    deck, actor = "Deck_Legacy", "Actor_S8_Legacy"
    hits = pair_events(legacy, actor, deck)
    result = body(legacy, 10, actor)
    report.check("S8 legacy RON collision and frozen MSCENE11 replay",
                 sequence(hits) == ["Enter", "Exit"] and result["position"][1] < 1.405 and result["velocity"][1] < 0
                 and not phase(legacy, 1)["platforms"][deck]["hooks"]
                 and "Flat" in archive["entities"].values() and len(archive["steps"]) == 91,
                 "legacy RON ordinary underside block, genuine MSCENE11 loads and advances",
                 {"events": timed(hits), "legacy_step10": result, "frozen_archive_entities": archive["entities"]},
                 "The existing MSCENE11 migration fixture has no solid physics entities. The independent schema 11 RON supplies the collision control.")
    glide, jumper, deck = "Actor_S8_TileGlide", "Actor_S8_TileBelow", "Deck_Tiles"
    samples = [body(gym, step, glide) for step in range(1, 47)]
    heights = [state["position"][1] for state in samples]
    contact = pair_events(gym, glide, deck)
    below = pair_events(gym, jumper, deck)
    support = phase(gym, 1)["platforms"][deck]
    report.check("S8 tilemap seam and underside passage",
                 support["chunks"] == [True, True] and support["hooks"] and samples[0]["position"][0] < -20 < samples[-1]["position"][0]
                 and all(deck in state["contacts"] for state in samples) and max(heights) - min(heights) < 0.005
                 and all(kind != "Exit" for step, kind in timed(contact) if step <= 46)
                 and all(step > 51 for step, _ in below),
                 "two registered chunks, steady crossing at x=-20 with no exit; upward jump passes",
                 {"chunks": support, "x_before_after": [samples[0]["position"][0], samples[-1]["position"][0]],
                  "y_min_max": [min(heights), max(heights)], "glide_events": timed(contact), "jump_events": timed(below)})


def compare(left, right):
    mismatches = []
    maximum_position_error = 0.0

    def record(path, a, b):
        if len(mismatches) < 12:
            mismatches.append({"path": path, "editor": a, "player": b})

    def walk(a, b, path):
        nonlocal maximum_position_error
        if type(a) is not type(b):
            record(path, type(a).__name__, type(b).__name__)
        elif isinstance(a, dict):
            if a.keys() != b.keys():
                record(path + ".keys", sorted(a), sorted(b))
            for key in sorted(a.keys() & b.keys()):
                walk(a[key], b[key], f"{path}.{key}")
        elif isinstance(a, list):
            if len(a) != len(b):
                record(path + ".length", len(a), len(b))
            elif path.endswith((".position", ".velocity")):
                error = math.dist(a, b)
                if path.endswith(".position"):
                    maximum_position_error = max(maximum_position_error, error)
                if error >= 1e-5:
                    record(path, a, b)
            else:
                for index, (x, y) in enumerate(zip(a, b)):
                    walk(x, y, f"{path}[{index}]")
        elif a != b:
            record(path, a, b)

    walk(left, right, "report")
    return {"max_position_error": maximum_position_error, "mismatches": mismatches, "pass": not mismatches}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("proof", type=Path, help="contains editor/ and {gym,legacy,archive}-player.json")
    args = parser.parse_args()
    proof = args.proof
    load_errors = {}

    def read(relative):
        try:
            return load(proof / relative)
        except (OSError, ValueError) as error:
            load_errors[relative] = str(error)
            return None

    editor = read("editor/editor-ow.json") or {"checks": [], "desktop": [
        {"id": "DESK-OW-01", "status": "pending_desktop", "scope": "native down+jump and repeated drops"},
        {"id": "DESK-OW-02", "status": "pending_desktop", "scope": "native slider/Scene rotate drag"},
        {"id": "DESK-OW-03", "status": "pending_desktop", "scope": "cross-monitor mixed DPI"},
    ]}
    scenes = ("gym", "legacy", "archive")
    hosts = {
        "editor": {scene: read(f"editor/{scene}-editor.json") for scene in scenes},
        "player": {scene: read(f"{scene}-player.json") for scene in scenes},
    }
    telemetry = read("editor/gym-editor-telemetry.json")
    truth = {}
    for host, (gym, legacy, archive) in ((host, (scenes["gym"], scenes["legacy"], scenes["archive"])) for host, scenes in hosts.items()):
        truth[host] = []
        for ident, evaluate in [
            ("OW-08", lambda evidence: entry_and_edge(gym, evidence)),
            ("OW-09", lambda evidence: rotation(gym, evidence)),
            ("OW-10", lambda evidence: drop_and_reentry(gym, evidence)),
            ("OW-11", lambda evidence: invalid_legacy_and_seam(gym, legacy, archive, evidence)),
        ]:
            evidence = Evidence(ident)
            if gym is None or (ident == "OW-11" and (legacy is None or archive is None)):
                truth[host].append({"id": ident, "status": "pending", "checks": []})
                continue
            try:
                evaluate(evidence)
            except (IndexError, KeyError, StopIteration, TypeError, ValueError) as error:
                evidence.check("evidence completeness", False, "complete fixed-step report", str(error))
            truth[host].append(evidence.result())

    parity = {}
    for scene in scenes:
        left, right = hosts["editor"][scene], hosts["player"][scene]
        parity[scene] = compare(left, right) if left is not None and right is not None else {
            "max_position_error": None, "mismatches": [], "pass": False, "error": "missing fixed-step report",
        }
    parity_status = "pass" if all(result["pass"] for result in parity.values()) else (
        "fail" if any(result["mismatches"] for result in parity.values()) else "pending")
    local = {row["id"]: row for row in editor["checks"]}
    summary = []
    for index in range(1, 13):
        ident = f"OW-{index:02}"
        checks = [row["status"] for rows in truth.values() for row in rows if row["id"] == ident]
        if ident in ("OW-11", "OW-12") or index < 8:
            checks.append(local.get(ident, {}).get("status", "pending"))
        if ident == "OW-10":
            checks.append("pending" if telemetry is None else ("pass" if telemetry == [[151, True], [183, True]] else "fail"))
        if ident == "OW-12":
            checks.append(parity_status)
        status = "fail" if "fail" in checks else "pending" if "pending" in checks else "pass"
        summary.append({"id": ident, "status": status})
    output = proof / "ow-comparison.json"
    output.write_text(json.dumps({"summary": summary, "editor_background": editor, "truth": truth, "parity": parity, "editor_drop_telemetry": telemetry, "load_errors": load_errors},
                                 indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(" ".join(f"{row['id']}={row['status']}" for row in summary))
    print(f"Report: {output}")
    return 0 if all(row["status"] == "pass" for row in summary) else 1


if __name__ == "__main__":
    raise SystemExit(main())

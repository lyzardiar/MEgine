#!/usr/bin/env python3
"""Run and reconcile the native CO-01 through CO-07 probes for a frozen candidate."""
import argparse
import json
import math
from pathlib import Path
import re
import runpy
import struct
import subprocess
import sys
from uuid import uuid4


ROOT = Path(__file__).resolve().parents[1]
PROOF = ROOT / "tmp/docs-artifacts/composite-collider-2d"
POLYGON = runpy.run_path(str(ROOT / "scripts/verify-polygon-collider-2d.py"))
need, checked, run = (POLYGON[name] for name in ("need", "checked", "run"))
fingerprint, recorded_path, png_size = (POLYGON[name] for name in ("fingerprint", "recorded_path", "png_size"))
close, vector, read_json = (POLYGON[name] for name in ("close", "vector", "read_json"))

EDITOR_FLAG = "--verify-composite-collider-2d"
RON_FLAG, BIN_FLAG = "--composite-collider-saved-ron", "--composite-collider-saved-bin"
CAPTURE_FLAG = "--composite-collider-capture"
RUNTIME_CASES = {f"CO-{i:02}" for i in range(1, 7)}
AUTHOR_CASES = {"CO-UE-03", "CO-07.legacy", "CO-07.tilemap-slot"}
ARCHIVE_NAMES = {"ron": "author.mscene.ron", "bin": "author-saved.mscene.bin"}
ARCHIVE_CASES = {"CO-07.saved", "CO-07.legacy", "CO-07.tilemap-slot"}
BUILD_INPUTS = ("crates", "assets", ".cargo", "Cargo.toml", "Cargo.lock")
LEGACY = ROOT / "crates/me-scene/tests/fixtures"
ASSETS = {f"legacy41.mscene.{kind}": LEGACY / f"composite-collider-co07-v41.mscene.{kind}" for kind in ("ron", "bin")}
TILE = ROOT / "assets/particles-2d-collision/tiles/SeamBlock.tile.ron"
ASSETS.update({"probe-solid.tile.ron": TILE, "probe-solid.tile.ron.meta": TILE.with_suffix(".ron.meta")})


def index(rows, key, label):
    need(isinstance(rows, list) and rows, f"{label}: missing rows")
    keyed = {key(row): row for row in rows}
    need(len(rows) == len(keyed), f"{label}: duplicate key")
    return keyed


def require_keys(value, keys, label):
    missing = set(keys).difference(value)
    need(not missing, f"{label}: missing {', '.join(sorted(missing))}")


def integer(value, label, minimum=0):
    need(type(value) is int and value >= minimum, f"{label}: expected integer >= {minimum}")
    return value


def number(value, label):
    need(type(value) in (int, float) and math.isfinite(value), f"{label}: expected finite number")
    return value


def f32(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def same(left, right, label):
    """IDs, flags and counts compare exactly. Reported real numbers use world-space tolerance."""
    if isinstance(left, dict) and isinstance(right, dict):
        need(left.keys() == right.keys(), f"{label}: different fields {sorted(left.keys() ^ right.keys())}")
        for key in left:
            same(left[key], right[key], f"{label}.{key}")
    elif isinstance(left, list) and isinstance(right, list):
        need(len(left) == len(right), f"{label}: different row counts {len(left)} / {len(right)}")
        for i, (a, b) in enumerate(zip(left, right)):
            same(a, b, f"{label}[{i}]")
    elif type(left) is float and type(right) is float:
        need(close(left, right),
             f"{label}: {left!r} != {right!r}")
    else:
        need(type(left) is type(right) and left == right, f"{label}: {str(left)[:100]} != {str(right)[:100]}")


def verified_cases(data, required, label, counters=True):
    need(type(data["schema_version"]) is int and data["schema_version"] == 1, f"{label}: unexpected receipt schema")
    cases = index(data["cases"], lambda case: case["id"], label)
    need(cases.keys() == required, f"{label}: cases missing={sorted(required - cases.keys())} extra={sorted(cases.keys() - required)}")
    for name, case in cases.items():
        passed = case["passed"] is True if "passed" in case else case["status"] == "passed"
        need(passed and case["error"] is None, f"{label}/{name}: producer reported {case['error'] or 'failure'}")
    same(data["exit_code"], 0, f"{label}.exit_code")
    if counters or "passed" in data or "failed" in data:
        same([data["passed"], data["failed"]], [len(cases), 0], f"{label}.counts")
    return cases


def record_file(path, root, collection):
    path = path.resolve(strict=True)
    need(path.is_relative_to(root), f"Evidence escapes run directory: {path}")
    digest = fingerprint(path)
    collection[path.relative_to(root).as_posix()] = digest
    return digest


def receipt(directory, filename, root, collection):
    path = directory / filename
    record_file(path, root, collection)
    return read_json(path)


def executable_identity(data, binary, digest, label):
    reported = data["executable"]
    need(Path(reported["path"]).resolve() == binary and reported["sha256"] == digest,
         f"{label}: producer binary fingerprint/path mismatch")
    need(data["debug_assertions"] is False, f"{label}: expected a Release producer")


def stable_rows(rows, label):
    return index(rows, lambda row: integer(row["stable_id"], f"{label}.stable_id", 1), label)


def binding(member, expected, label):
    actual = member["binding"]
    if expected is None:
        need(actual is None or actual == "Unassigned", f"{label}: expected an unassigned source, got {actual}")
    else:
        same(actual, expected, f"{label}.binding")


def publication(group, area, islands, holes, label):
    data = group["publication"]
    integer(data["generation"], f"{label}.generation", 1)
    need(group["exists"] is True and group["issue"] is None and close(data["area"], area), f"{label}: wrong publication or area")
    rings = data["rings"]
    need(sum(ring["hole"] is True for ring in rings) == holes and sum(ring["hole"] is False for ring in rings) == islands
         and len(rings) == islands + holes, f"{label}: wrong number of islands or holes")
    for ring in rings:
        integer(ring["island"], f"{label}.island")
        need(len(ring["vertices"]) >= 3, f"{label}: truncated ring")
        for vertex in ring["vertices"]:
            need(len(vertex) == 2, f"{label}: malformed vertex")
            for coord in vertex:
                number(coord, label)
    return data


AUTHOR_STATES = {
    "01-batch-draft": ([2, 0], None, None), "01a-batch-cancelled": ([2, 0], None, None),
    "01b-rejected-sensor": ([2, 0], None, None), "02-batch-applied": ([3, 0], 101, 101),
    "03-source-outline": ([3, 0], 101, 101), "04-changed-group": ([4, 0], 101, 102),
    "05-cleared-group": ([5, 0], 101, None), "06-before-play": ([4, 1], 101, 102),
    "07-play-read-only": ([0, 0], 101, 102), "08-paused-runtime-geometry": ([0, 0], 101, 102),
    "09-stop-restored": ([4, 1], 101, 102), "10-deleted-missing": ([5, 0], -101, 102),
    "11-undo-original-id": ([4, 1], 101, 102), "12-same-name-not-rebound": ([8, 0], -101, 102),
    "12b-undo-after-same-name": ([4, 4], 101, 102), "13-reopened-ron": ([0, 0], -101, 102),
    "13-reopened-bin": ([0, 0], -101, 102),
}


def editor_inputs(steps):
    pointer = [row for row in steps if row.get("input") == "pointer"]
    for control, before, after in (("P2CompositeApply", [2, 0], [3, 0]), ("P2CompositeApply", [3, 0], [3, 0]),
                                   ("P2CompositeApply", [3, 0], [4, 0]), ("P2CompositeClearGroup", [4, 0], [5, 0])):
        need(any(row["control"] == row["hit"] == control and row["history_before"] == before and row["history_after"] == after for row in pointer),
             f"CO-UE-03: missing actual {control} mutation {before} -> {after}")
    keys = {row["key"] for row in steps if row.get("input") == "key"}
    need({"Escape", "Delete", "KeyP", "KeyS", "KeyY", "KeyZ"} <= keys, "CO-UE-03: missing Editor key events")
    readonly = [row for row in steps if row.get("probe") == "read-only-center"]
    for control in ("P2CompositeSelectMembers", "P2CompositeChangeGroup", "P2CompositeClearGroup"):
        need(any(row["control"] == control and row["hit"] != control for row in readonly), f"CO-UE-03: missing read-only hit for {control}")
    hits = [row for row in steps if row.get("probe") == "inspector-hit"]
    required = {"P2CompositeSelectMembers", "P2CompositeLocateMember_104", "P2CompositeLocateGroup", "P2CompositeChangeGroup", "P2CompositeClearGroup"}
    need(required <= {row["control"] for row in hits}, "CO-UE-03: missing authored control hit rectangles")
    for hit in hits:
        control = hit["control"]
        x, y, w, h = hit["clip"]
        cx, cy = vec2(hit["center"], control)
        need(hit["rect"][3] >= 24 and x <= cx <= x + w and y <= cy <= y + h and hit["center_hit"] == control
             and hit["outside_hit"] != control and (hit["icon"] is None or hit["icon_hit"] == control), f"CO-UE-03: wrong hit or clip for {control}")


def author_state(case, directory, capture, root, artifacts):
    label = "CO-UE-03"
    editor_inputs(case["steps"])
    checkpoints = index([row for row in case["steps"] if "checkpoint" in row], lambda row: row["checkpoint"], label)
    require_keys(checkpoints, AUTHOR_STATES, label)
    states = {}
    for name, (history, source_a, source_b) in AUTHOR_STATES.items():
        where = f"{label}/{name}"
        row = checkpoints[name]
        require_keys(row, ("inspector", "nodes", "scroll", "scene_strokes", "selected", "frame_sequence"), where)
        integer(row["frame_sequence"], where)
        need(close(row["inspector"][2], 200), f"{where}: wrong Inspector width")
        playing = name in ("07-play-read-only", "08-paused-runtime-geometry")
        paused = name == "08-paused-runtime-geometry"
        same([row["playing"], row["paused"], row["fixed_step"], row["editor_play_steps"] if playing else 0],
             [playing, paused, int(paused), int(paused)], where)
        if not playing:
            same(row["history"], history, f"{where}.history")
        elif name == "08-paused-runtime-geometry":
            same(row["history"], checkpoints["07-play-read-only"]["history"], f"{where}.history")
        groups, members = stable_rows(row["groups"], where), stable_rows(row["members"], where)
        need(set(groups) >= {101, 102} and set(members) >= {103, 104}, f"{where}: missing authors")
        for id_, target in ((103, source_a), (104, source_b)):
            member = members[id_]
            expected = None if target is None else {"Missing": -target} if target < 0 else {"Entity": target}
            binding(member, expected, f"{where}/{id_}")
            require_keys(member, ("status", "published_group"), where)
            same(member["published_group"], target if target is not None and target > 0 else None, f"{where}/{id_}.owner")
        for id_, group in groups.items():
            require_keys(group, ("exists", "issue", "publication"), where)
            if group["publication"] is not None:
                count = (source_a, source_b).count(id_)
                publication(group, 2 * count, 2 if paused and count == 2 else 1, 0, f"{where}/{id_}")
        for id_ in {target for target in (source_a, source_b) if target is not None and target > 0}:
            need(groups[id_]["publication"] is not None, f"{where}: missing group #{id_} publication")
        if source_a == -101:
            need(groups[101]["exists"] is False and groups[101]["publication"] is None, f"{where}: deleted group still exists")
        if capture:
            frame = (directory / row["frame"]).resolve(strict=True)
            need(frame.is_relative_to(directory) and png_size(frame) == [880, 640], f"{where}: bad capture path or dimensions")
            record_file(frame, root, artifacts)
        states[name] = {"groups": groups, "members": members}
    need(states["13-reopened-ron"]["groups"].keys() == states["13-reopened-bin"]["groups"].keys(), "CO-07 reopened stable IDs differ")
    replacement, = set(states["13-reopened-ron"]["groups"]) - {101, 102}
    for name in ("12-same-name-not-rebound", "13-reopened-ron", "13-reopened-bin"):
        new = states[name]["groups"][replacement]
        need(new["exists"] is True and new["publication"] is None, f"{name}: replacement unexpectedly owns members")
    return replacement, len(checkpoints)


def legacy_profile(data, label):
    ids = [11, 12, 13, 14, 16, 16, 16]
    rays = data["f0_rays"]
    need(len(rays) == 7, f"{label}: incomplete legacy F0 rays")
    for row, id_, x, toi in zip(rays, ids, [0, 4, 8, 12, 16.5, 32.5, 19.5], [2.5, 2.5, 2.5, 2, 2, 2, 2]):
        normal = row["normal"]
        need(type(row["owner"]) is int and row["owner"] == id_ and close(row["toi"], toi)
             and vector(row["point"], [x, 3 - toi]) and len(normal) == 2 and number(normal[1], label) >= 0.99,
             f"{label}: legacy F0 ray mismatch for #{id_}")
    expected = [{"fixed_step": n, "kind": kind, "sensor": 17, "other": id_}
                for n, (id_, kind) in enumerate(((id_, kind) for id_ in ids for kind in ("Enter", "Exit")), 1)]
    same(data["trigger_trace"], expected, f"{label}.trigger_trace")
    same(data["tilemap_update"], {"removed": [0, 0], "retired": True, "retained": True, "unaffected": [1, 0]}, f"{label}.tilemap_update")


def tilemap_profile(slots, events):
    same({key: slots[key] for key in ("source", "group", "kept_chunks", "retired_primitive_handle", "primitive_owner", "tile_owner")},
         {"source": 16, "group": 18, "kept_chunks": [[0, 0], [1, 0]], "retired_primitive_handle": True, "primitive_owner": [18], "tile_owner": [16]},
         "CO-07.tilemap-slot")
    expected_events = [
        {"fixed_step": 1, "point": [16.5, 0.5], "events": [["Enter", 17, 16]]},
        {"fixed_step": 2, "point": [19.5, 0.5], "events": [["Enter", 17, 18], ["Exit", 17, 16]]},
        {"fixed_step": 3, "point": [16.5, 0.5], "events": [["Enter", 17, 16], ["Exit", 17, 18]]},
    ]
    same(events, expected_events, "CO-07.tilemap-trigger-identity")


def editor_author(data, directory, capture, root, artifacts, binary, digest, fixture_hashes):
    cases = verified_cases(data, AUTHOR_CASES, "Editor author")
    executable_identity(data, binary, digest, "Editor author")
    need(data["setup_error"] is None and data["viewport"] == [880, 640] and close(data["inspector_width"], 200)
         and data["capture"] is capture, "Editor author: wrong setup, dimensions or capture flag")
    need(all(case["requirement"] == "CO-07" for case in cases.values()), "Wrong Editor author requirement")
    replacement, count = author_state(cases["CO-UE-03"], directory, capture, root, artifacts)
    reports = [row for row in cases["CO-07.legacy"]["steps"] if row.get("checkpoint") == "legacy-fixed-steps"]
    paths = index(reports, lambda row: Path(row["file"]).name, "Editor legacy archives")
    need(set(paths) == {"legacy41.mscene.ron", "legacy41.mscene.bin"}, "Editor legacy variants are incomplete")
    legacy = {}
    for name, row in paths.items():
        need(recorded_path(row["file"], directory) == directory / "project/assets" / name, f"Editor legacy: unexpected path for {name}")
        legacy_profile(row["observations"], name)
        legacy[name] = row["observations"]
    same(*legacy.values(), "Editor RON/BIN legacy replay")
    steps = index([row for row in cases["CO-07.tilemap-slot"]["steps"] if "checkpoint" in row], lambda row: row["checkpoint"], "Editor Tilemap")
    tilemap_profile(steps["tilemap-unchanged-slots"], steps["tilemap-trigger-identity"]["events"])
    if capture:
        capture_path = (directory / steps["14-tilemap-independent-slot"]["frame"]).resolve(strict=True)
        need(capture_path.is_relative_to(directory) and png_size(capture_path) == [880, 640], "Editor Tilemap: bad capture path or dimensions")
        record_file(capture_path, root, artifacts)

    inputs = directory / "project/assets"
    expected_paths = {directory / "project/author-source.mscene.ron", *(inputs / name for name in (*ASSETS, *ARCHIVE_NAMES.values()))}
    observed = {}
    for entry in data["fixture_sha256"]:
        path = recorded_path(entry["path"], directory / "project")
        need(path in expected_paths and path not in observed, f"Editor author: unexpected or duplicate fixture {path}")
        observed[path] = record_file(path, root, artifacts)
        need(observed[path] == entry["sha256"], f"Editor author: source digest mismatch for {path.name}")
    need(observed.keys() == expected_paths, "Editor author: incomplete fixture hashes")
    for name, expected in fixture_hashes.items():
        need(observed[inputs / name] == expected, f"Editor author: frozen fixture changed: {name}")
    with (inputs / ARCHIVE_NAMES["bin"]).open("rb") as stream:
        magic = stream.read(8)
    need((re.fullmatch(rb"MSCEN[1-9][0-9]{2}", magic) or re.fullmatch(rb"MSCENE[0-9]{2}", magic) and int(magic[-2:]) > 41), "Editor author: invalid current binary magic")
    saved = {}
    pending = []
    for row in cases["CO-UE-03"]["steps"]:
        if row.get("probe") == "point":
            pending.append(row)
        name = row.get("checkpoint", "")
        if name.startswith("13-reopened-"):
            need(len(pending) == 2, f"{name}: missing Editor F0 point probes")
            for point, point_owner, probe in zip(([0.5, 0.0], [3.5, 0.0]), (103, 102), pending):
                need(vector(probe["point"], point), f"{name}: wrong Editor probe position")
                same([probe["fixed_step"], probe["owners"]], [0, [point_owner]], name)
            group = stable_rows(row["groups"], name)[102]
            saved[name] = {"union": {"stable_id": 102, **{key: group["publication"][key] for key in ("area", "rings")}},
                           "points": [{"point": probe["point"], "owners": probe["owners"]} for probe in pending]}
        if name:
            pending = []
    return {"checkpoints": count, "replacement": replacement, "legacy": legacy, "saved": saved, "binary_magic": magic.decode("ascii"),
            "inputs": {key: (inputs / name, observed[inputs / name]) for key, name in ARCHIVE_NAMES.items()}}


def vec2(value, label):
    need(isinstance(value, list) and len(value) == 2, f"{label}: expected a 2D vector")
    return [number(coord, label) for coord in value]


def stable_id(value, label, optional=False):
    if not optional or value is not None:
        integer(value, label, 1)


def ray_hit(ray, entity, toi, point, normal, label):
    answer, = ray["hits"]
    need(answer["stable_id"] == entity and answer["is_sensor"] is False and close(answer["toi"], toi)
         and vector(answer["point"], point) and sum(a * b for a, b in zip(answer["normal"], normal)) >= 0.99,
         f"{label}: expected solid #{entity} hit at {point} with TOI {toi} and normal {normal}")


def group_sample(group, label):
    """Accept the shared probe's flat or author-compatible publication layout."""
    if "generation" not in group:
        return dict(group)
    generation, area, rings, handles = (group[key] for key in ("generation", "area", "rings", "handles"))
    integer(group["publication"], label)
    if generation is None:
        need(area is None and rings == handles == [], f"{label}: unpublished group retains geometry")
        publication = None
    else:
        normalized = [{"island": ring["island"], "hole": ring["is_hole"], "vertices": ring["vertices"]} for ring in rings]
        publication = {"generation": generation, "area": area, "rings": normalized, "handles": handles}
    return {"stable_id": group["stable_id"], "exists": publication is not None or group["issue"] is not None,
            "issue": group["issue"], "publication": publication}


def member_sample(member, label):
    normalized = dict(member)
    if "group_stable_id" in normalized:
        normalized["published_group"] = normalized.pop("group_stable_id")
        original = normalized["binding"]
        if original is not None:
            kind = original["kind"]
            need(kind in ("Entity", "Missing", "Unassigned"), f"{label}: unknown binding kind")
            normalized["binding"] = kind if kind == "Unassigned" else {kind: original["stable_id"]}
    return normalized


def project_sample(row, label):
    """Check the raw evidence, then project allocator-local slots to stable owners for comparison."""
    integer(row["fixed_step"], label)
    need(close(row["fixed_dt"], 1 / 60), f"{label}: expected fixed dt of 1/60")
    result = dict(row)
    if "publication_sequence" in result:
        integer(result.pop("publication_sequence"), label)
    need(isinstance(row["observations"], dict), f"{label}: missing observations object")
    for key in ("groups", "members", "bodies"):
        values = stable_rows(row[key], f"{label}.{key}") if row[key] else {}
        need(isinstance(row[key], list), f"{label}: {key} must be an array")
        result[key] = [dict(values[id_]) for id_ in sorted(values)]

    result["groups"] = [group_sample(group, label) for group in result["groups"]]
    result["members"] = [member_sample(member, label) for member in result["members"]]
    for group in result["groups"]:
        data = group["publication"]
        need(type(group["exists"]) is bool, f"{label}: invalid group existence")
        if group["issue"] is not None:
            need(isinstance(group["issue"]["kind"], str), f"{label}: invalid group issue")
        if data is None:
            continue
        data = group["publication"] = dict(data)
        raw_handles = set()
        for handle in data["handles"]:
            actual = (integer(handle["index"], label), integer(handle["generation"], label))
            need(actual not in raw_handles and handle["owner_stable_id"] == group["stable_id"], f"{label}: invalid group handle ownership")
            stable_id(handle["owner_stable_id"], label)
            raw_handles.add(actual)
        data["handles"] = [handle["owner_stable_id"] for handle in data["handles"]]
        need(data["handles"] and data["rings"] and group["exists"] and group["issue"] is None
             and number(data["area"], label) > 0, f"{label}: publication lacks geometry, handles or clear status")
        integer(data["generation"], label, 1)
        for ring in data["rings"]:
            need(type(ring["hole"]) is bool and len(ring["vertices"]) >= 3, f"{label}: incomplete ring")
            integer(ring["island"], label)
            for point in ring["vertices"]:
                vec2(point, label)

    for member in result["members"]:
        state, relation = member["status"], member["binding"]
        stable_id(member["published_group"], label, optional=True)
        if relation is not None and relation != "Unassigned":
            field, = relation.keys()
            need(field in ("Entity", "Missing"), f"{label}: invalid binding")
            stable_id(relation[field], label)
        need(type(member["independent_registered"]) is bool, f"{label}: invalid independent registration")
        if state == "Consumed":
            need(not member["independent_registered"] and member["issue"] is None and relation is not None
                 and relation == {"Entity": member["published_group"]} and member["published_group"] is not None,
                 f"{label}: invalid consumed member")
        else:
            need(state == "Fallback" and isinstance(member["issue"]["kind"], str), f"{label}: missing fallback reason")

    for body in result["bodies"]:
        need(type(body["registered"]) is bool, f"{label}: invalid body flag")
        if body["registered"]:
            for key in ("position", "linear_velocity"):
                vec2(body[key], label)
            for key in ("angle", "angular_velocity", "mass"):
                number(body[key], label)

    for probe in [*row["rays"], *row["points"]]:
        opts = probe["filter"]
        integer(opts["layer_mask"], label)
        stable_id(opts["exclude_entity"], label, optional=True)
        need(type(opts["include_sensors"]) is bool and type(opts["include_solids"]) is bool, f"{label}: invalid filter")
    for probe in row["rays"]:
        vec2(probe["origin"], label)
        vec2(probe["direction"], label)
        number(probe["max_toi"], label)
        need(type(probe["solid"]) is bool, f"{label}: invalid ray solid flag")
        for hit in probe["hits"]:
            stable_id(hit["stable_id"], label)
            number(hit["toi"], label)
            vec2(hit["point"], label)
            vec2(hit["normal"], label)
            need(type(hit["is_sensor"]) is bool, f"{label}: invalid ray sensor flag")
    for probe in row["points"]:
        vec2(probe["point"], label)
        for id_ in probe["hits"]:
            stable_id(id_, label)
    result["events"] = dict(row["events"])
    for name, keys in (("collisions", ("a", "b")), ("triggers", ("sensor", "other"))):
        for event in row["events"][name]:
            need(event["kind"] in ("Enter", "Exit"), f"{label}: invalid event kind")
            for key in keys:
                stable_id(event[key], label)
            if name == "collisions":
                vec2(event["point"], label)
                vec2(event["normal_a_to_b"], label)
    result["events"]["collisions"] = [stable_contact(event) for event in row["events"]["collisions"]]
    for contact in row["contacts"]:
        stable_id(contact["a"], label)
        stable_id(contact["b"], label)
        vec2(contact["point"], label)
        vec2(contact["normal_a_to_b"], label)
        number(contact["separation"], label)
    result["contacts"] = [stable_contact(contact) for contact in row["contacts"]]
    return result


def stable_contact(row):
    if row["a"] <= row["b"]:
        return row
    return {**row, "a": row["b"], "b": row["a"], "normal_a_to_b": [-value for value in row["normal_a_to_b"]]}


def topology(row, area, outer, holes, members=None, id_=100):
    group = stable_rows(row["groups"], row["variant"])[id_]["publication"]
    rings = group["rings"]
    hole_count = sum(ring["hole"] for ring in rings)
    outer_ids = {ring["island"] for ring in rings if not ring["hole"]}
    need((area is None or close(group["area"], area)) and (len(rings) - hole_count, hole_count) == (outer, holes)
         and len(outer_ids) == outer and all(ring["island"] in outer_ids for ring in rings),
         f"{row['variant']} F{row['fixed_step']}: wrong union geometry")
    if members is not None:
        consumed = {item["stable_id"] for item in row["members"] if item["status"] == "Consumed" and item["published_group"] == id_}
        need(consumed == set(members), f"{row['variant']} F{row['fixed_step']}: wrong consumed sources {sorted(consumed)}")
    return group


def empty_events(row):
    same(row["events"], {"collisions": [], "triggers": []}, f"{row['variant']} F{row['fixed_step']}")


def fsteps(rows, variant, label, fixed_steps):
    actual = {step: row for (v, name, step), row in rows.items() if v == variant and name == label}
    expected = set(fixed_steps)
    need(actual.keys() == expected, f"{variant}/{label}: fixed steps missing={sorted(expected - actual.keys())[:10]} extra={sorted(actual.keys() - expected)[:10]}")
    return [actual[step] for step in sorted(expected)]


def seam_truth(rows):
    variant = "co01-seam"
    init, = fsteps(rows, variant, "initial publication", [0])
    empty_events(init)
    body = stable_rows(init["bodies"], variant)[200]
    need(vector(body["position"], [0.25, 0.15]) and vector(body["linear_velocity"], [1, 0]), "CO-01: wrong F0 circle")
    original = topology(init, 4, 1, 0, [101, 102])
    for ring in original["rings"]:
        vertices = ring["vertices"]
        need(not any(close(a[0], 2) and close(b[0], 2) and not close(a[1], b[1])
                     for a, b in zip(vertices, vertices[1:] + vertices[:1])), "CO-01: shared edge published")
    rows = fsteps(rows, variant, "slide", range(1, 211))
    enters = support = 0
    for row in rows:
        x, y = stable_rows(row["bodies"], variant)[200]["position"]
        vx, _ = stable_rows(row["bodies"], variant)[200]["linear_velocity"]
        need(0.12 <= y <= 0.18 and 0.95 <= vx <= 1.05, f"CO-01 F{row['fixed_step']}: circle outside slide envelope")
        group = topology(row, 4, 1, 0, [101, 102])
        same([group["generation"], group["handles"]], [original["generation"], original["handles"]], "CO-01 steady publication")
        need(row["events"]["triggers"] == [], "CO-01: unexpected trigger")
        for collision in row["events"]["collisions"]:
            same([collision[key] for key in ("kind", "a", "b")], ["Enter", 100, 200], "CO-01 collision")
            need(collision["normal_a_to_b"][1] >= 0.99, "CO-01: bad Enter normal")
            enters += 1
        for contact in row["contacts"]:
            need(contact["a"] == 100 and contact["b"] == 200 and contact["normal_a_to_b"][1] >= 0.99,
                 f"CO-01 F{row['fixed_step']}: bad support normal or owner")
            support += abs(f32(f32(x) - 2.0)) <= f32(0.15)
    need(3.65 <= x <= 3.85 and enters == 1 and support > 0, "CO-01: wrong final x, Enter count or seam support")
    seam, summary = init["observations"]["source seam"], rows[-1]["observations"]["slide summary"]
    need(close(seam["x"], 2) and seam["boundary_contains_shared_edge"] is False and close(summary["final_x"], x), "CO-01: invalid seam receipt")
    same([summary["collision_enters"], summary["seam_support_contacts"]], [enters, support], "CO-01 slide summary")


def overlap_truth(rows):
    for variant in ("co02-both", "co02-group-denies", "co02-sensor-denies"):
        row, = fsteps(rows, variant, "filter and ownership", [0])
        topology(row, 5, 1, 0, [101, 102])
        empty_events(row)
        same([point["hits"] for point in row["points"]], [[100]] * 4 + [[], []], variant)
        same([point["filter"]["exclude_entity"] for point in row["points"]], [None, None, 101, 102, None, 100], variant)
        same([point["filter"]["layer_mask"] for point in row["points"]], [0xffffffff, 8, 0xffffffff, 0xffffffff, 4, 0xffffffff], variant)
        need(len(row["rays"]) == 8 and row["rays"][4]["hits"] == row["rays"][5]["hits"] == [], f"{variant}: unexpected ray filters")
        for ray in row["rays"][:4]:
            ray_hit(ray, 100, 1, [0, 0.5], [-1, 0], variant)
        ray_hit(row["rays"][6], 100, 4, [5, 0.5], [1, 0], variant)
        ray_hit(row["rays"][7], 100, 0, [1, 0.5], [-1, 0], variant)
        for row in fsteps(rows, variant, "sensor transit", range(1, 23)):
            step = row["fixed_step"]
            x = -1 if step == 1 else (step - 1) * 0.25 if step <= 20 else 6
            need(vector(stable_rows(row["bodies"], variant)[200]["position"], [x, 0.5]), f"{variant} F{step}: wrong sensor position")
            trigger = {2: "Enter", 21: "Exit"}.get(step) if variant == "co02-both" else None
            same(row["events"], {"triggers": [{"kind": trigger, "sensor": 200, "other": 100}] if trigger else [], "collisions": []}, f"{variant} F{step}")


CONCAVE = {"co03-boxes", *(f"co03-polygon-{winding}{suffix}" for winding in ("ccw", "cw") for suffix in ("", "-mirror"))}


def concave_truth(rows):
    for variant in CONCAVE:
        mirror = variant.endswith("-mirror")
        for row in fsteps(rows, variant, "concave queries", [0, 1]):
            topology(row, 10, 1, 0, [101, 102, 103] if variant == "co03-boxes" else [101])
            empty_events(row)
            same([point["hits"] for point in row["points"]], [[], [100]], variant)
            short, notch, wall = row["rays"]
            need(short["hits"] == [] and close(short["max_toi"], 3.9), f"{variant}: short notch ray hit")
            ray_hit(notch, 100, 4, [8 if mirror else 2, 1], [0, 1], variant)
            ray_hit(wall, 100, 1, [9.5 if mirror else 0.5, 4], [0, 1], variant)


def trigger_truth(row, *pairs):
    same(row["events"], {"collisions": [], "triggers": [{"kind": kind, "sensor": 200, "other": owner} for kind, owner in pairs]},
         f"{row['variant']} F{row['fixed_step']}")


def hole_truth(rows):
    variant = "co04-hole"
    for step, label in enumerate(("hole-f0", "hole-center", "hole-wall-enter", "hole-wall-hold")):
        row, = fsteps(rows, variant, label, [step])
        topology(row, 12, 1, 1, [101, 102, 103, 104])
        same([point["hits"] for point in row["points"]], [[], [100]], label)
        inside, outside = row["rays"]
        ray_hit(inside, 100, 1, [3, 2], [-1, 0], label)
        ray_hit(outside, 100, 0.5, [1, 2], [1, 0], label)
        trigger_truth(row, *(("Enter", 100),) if step == 2 else ())


def islands_truth(rows):
    separated, = fsteps(rows, "co05-islands", "separated-f0", [0])
    touch, = fsteps(rows, "co05-islands", "point-touch", [1])
    for row in (separated, touch):
        topology(row, 2, 2, 0, [101, 102])
        empty_events(row)
    same([point["hits"] for point in separated["points"]], [[100], [100]], "CO-05 separated")
    nearest, gap = separated["rays"]
    ray_hit(nearest, 100, 1, [0, 0.5], [-1, 0], "CO-05 islands")
    need(gap["hits"] == [], "CO-05: the gap was filled")
    same([point["hits"] for point in touch["points"]], [[100], [], []], "CO-05 point touch")
    same(touch["observations"]["rings-at-touch"], {"fixed_step": 1, "ring_count": 2}, "CO-05 touch rings")
    curves, = fsteps(rows, "co05-curves", "curves-f0", [0])
    topology(curves, None, 3, 0, [101, 102, 103])
    empty_events(curves)
    metrics = curves["observations"]["curve-errors"]
    same(metrics["fixed_step"], 0, "CO-05 curves")
    measures = index(metrics["curves"], lambda item: integer(item["source_id"], "curve source", 1), "curve metrics")
    need(measures.keys() == {101, 102, 103} and len({integer(item["island"], "curve island") for item in measures.values()}) == 3,
         "CO-05: incomplete curve evidence")
    for measure in measures.values():
        integer(measure["vertices"], "curve vertices", 16)
        need(0 <= number(measure["max_vertex_error"], "curve") <= 1e-4
             and -1e-5 <= number(measure["min_inset"], "curve") <= number(measure["max_inset"], "curve") <= 0.001010001,
             f"CO-05: curve approximation outside budget for #{measure['source_id']}")
    axes = ([1, 0], [-1, 0], [0, 1], [0, -1])
    poles = [([x + signed_x * rx, signed_y * ry], [signed_x, signed_y])
             for x, rx, ry in ((0, 0.5, 0.5), (4, 1.25, 0.5), (8, 0.5, 1.25)) for signed_x, signed_y in axes]
    need(len(curves["rays"]) == len(poles), "CO-05: missing axial pole ray")
    for ray, (pole, normal) in zip(curves["rays"], poles):
        ray_hit(ray, 100, 1, pole, normal, "CO-05 curve pole")


def handle_evidence(row, retired, retained, counts):
    label = f"{row['variant']} F{row['fixed_step']}"
    expected = {id_: "Retired" for id_ in retired} | {id_: "Retained" for id_ in retained}
    values = row["observations"]["handle-transition"]
    rows = index(values if isinstance(values, list) else [values], lambda item: integer(item["owner_id"], label, 1), label)
    need(rows.keys() == expected.keys(), f"{label}: missing transition owners {sorted(expected.keys() - rows.keys())}")
    for id_, value in rows.items():
        count = integer(value["previous_count"], label, 1)
        is_retained = id_ in retained
        same([value[key] for key in ("expected", "fixed_step", "previous_live_in_rapier", "previous_reverse_resolves", "same_handles")],
             [expected[id_], row["fixed_step"], count if is_retained else 0, count if is_retained else 0, is_retained], f"{label}/#{id_}")
        integer(value["current_count"], label)
        if is_retained:
            same(value["current_count"], count, label)
    if counts:
        observed = row["observations"]["handle-counts"]
        same(observed["fixed_step"], row["fixed_step"], label)
        by_id = index(observed["owners"], lambda item: integer(item["owner_id"], label, 1), label)
        need(by_id.keys() == counts.keys(), f"{label}: missing collider count evidence")
        for id_, count in counts.items():
            same([by_id[id_][key] for key in ("actual", "expected", "valid")], [count, count, True], f"{label}/#{id_}")


TRANSITIONS = {
    "co06-move": ["move-f0", "move-enter", "move-exit", "move-hold"],
    "co06-overlap": ["overlap-f0", "overlap-enter", "overlap-remove-a", "overlap-unbind-b", "overlap-hold"],
    "co06-fallback": ["fallback-f0", "fallback-enter", "fallback-disabled", "fallback-reenabled", "fallback-curve-limit",
                      "fallback-failed-hold", "fallback-rebuilt", "fallback-deleted", "fallback-delete-hold"],
}


def rebuild_truth(rows):
    move, overlap, fallback = ([fsteps(rows, variant, label, [n])[0] for n, label in enumerate(labels)] for variant, labels in TRANSITIONS.items())
    enter, exit_ = ("Enter", 100), ("Exit", 100)
    lose, regain = (("Enter", 102), exit_), (enter, ("Exit", 102))
    for run_rows, event_rows in ((move, [(), (enter,), (exit_,), ()]), (overlap, [(), (enter,), (), lose, ()]),
                                 (fallback, [(), (enter,), lose, regain, lose, (), regain, lose, ()])):
        for row, events in zip(run_rows, event_rows):
            trigger_truth(row, *events)
    old = topology(move[0], 5, 1, 0)["generation"]
    new = topology(move[2], 6, 2, 0)["generation"]
    need(new > old, "CO-06: moving a member did not advance the group generation")
    same(topology(move[0], 1, 1, 0, id_=300), topology(move[2], 1, 1, 0, id_=300), "CO-06 unchanged group")
    topology(overlap[2], 3, 1, 0, [102])
    topology(fallback[6], 3, 1, 0, [102])
    for row, owners in ((move[2], [[], [100], [100]]), (overlap[2], [[100]]), (overlap[3], [[102]]),
                        (fallback[2], [[102], []]), (fallback[3], [[100], []]), (fallback[4], [[102], [103]]),
                        (fallback[6], [[100], []]), (fallback[7], [[102], []])):
        same([point["hits"] for point in row["points"]], owners, row["label"])
    for row, reason in ((overlap[3], "Empty"), (fallback[2], "DisabledGroup"), (fallback[4], "BuildFailed")):
        group = stable_rows(row["groups"], row["label"])[100]
        need(group["publication"] is None and group["issue"]["kind"] == reason, f"{row['label']}: wrong fallback reason")
    group = stable_rows(fallback[7]["groups"], "deleted group")[100]
    member = stable_rows(fallback[7]["members"], "orphaned source")[102]
    same([group["exists"], group["publication"], member["binding"], member["published_group"], member["independent_registered"]],
         [False, None, {"Missing": 100}, None, True], "CO-06 deleted group")
    for row, retired, retained, counts in (
        (move[2], [100], [300], {101: 0, 102: 0}), (overlap[2], [100], [], {102: 0}), (overlap[3], [100], [], {100: 0, 102: 1}),
        (fallback[2], [100], [], {100: 0, 102: 1}), (fallback[3], [102], [], {102: 0}), (fallback[4], [100], [], {100: 0, 102: 1, 103: 1}),
        (fallback[5], [], [102], {}), (fallback[6], [102, 103], [], {102: 0}), (fallback[7], [100], [], {100: 0, 102: 1}),
    ):
        handle_evidence(row, retired, retained, counts)


RUNTIME_TRUTHS = {
    "CO-01": ({"co01-seam"}, seam_truth),
    "CO-02": ({"co02-both", "co02-group-denies", "co02-sensor-denies"}, overlap_truth),
    "CO-03": (CONCAVE, concave_truth), "CO-04": ({"co04-hole"}, hole_truth),
    "CO-05": ({"co05-islands", "co05-curves"}, islands_truth), "CO-06": (set(TRANSITIONS), rebuild_truth),
}


def runtime_case(case, project, root, artifacts):
    label = case["id"]
    variants, truth = RUNTIME_TRUTHS[label]
    raw = index(case["steps"], lambda row: (row["variant"], row["label"], integer(row["fixed_step"], label)), label)
    need({variant for variant, _, _ in raw} == variants, f"{label}: missing or unexpected variants")
    need({variant for variant, _, step in raw if step == 0} == variants, f"{label}: missing F0")

    # Case-level observations can contain multiple stable owners for a single checkpoint.
    by_step = {}
    for row in raw.values():
        by_step.setdefault((row["variant"], row["fixed_step"]), []).append(row)
    for item in case.get("observations", []):
        name, value = item["label"], item["value"]
        step = value["fixed_step"] if "fixed_step" in value else {"source seam": 0, "slide summary": 210}[name]
        if name.startswith("handle-transition-f"):
            need(name == f"handle-transition-f{step}-{value['owner_id']}", f"{label}: invalid transition label {name}")
            name = "handle-transition"
        elif name.startswith("handle-counts-f"):
            need(name == f"handle-counts-f{step}", f"{label}: invalid collider count label {name}")
            name = "handle-counts"
        checkpoint, = by_step[item["variant"], step]
        destination = checkpoint["observations"]
        if name == "handle-transition":
            destination.setdefault(name, []).append(value)
        else:
            need(name not in destination, f"{label} F{step}: duplicate observation {name}")
            destination[name] = value
    if label == "CO-01":
        # Detect handle churn using each host's raw allocator identity before normalizing it away.
        init, = fsteps(raw, "co01-seam", "initial publication", [0])
        original = group_sample(init["groups"][0], label)["publication"]["handles"]
        for row in fsteps(raw, "co01-seam", "slide", range(1, 211)):
            same(group_sample(row["groups"][0], label)["publication"]["handles"], original, f"CO-01 F{row['fixed_step']}: raw group handles")
    rows = {key: project_sample(row, f"{label}/{key[0]}/{key[1]}/F{key[2]}") for key, row in raw.items()}
    for row in rows.values():
        ids = {group["stable_id"] for group in row["groups"]}
        need(ids == ({100, 300} if row["variant"] == "co06-move" else {100}), f"{label} F{row['fixed_step']}: wrong group evidence")
    truth(rows)
    files = {}
    for value in case["inputs"]:
        path = recorded_path(value, project / "assets")
        need(path.name not in files and path.parent == project / "assets", f"{label}: duplicate or unexpected runtime fixture {path}")
        files[path.name] = record_file(path, root, artifacts)
    need(set(files) == {f"{name}.mscene.ron" for name in variants}, f"{label}: fixture set differs from expected variants")
    return files, rows


def runtime_report(directory, host, root, artifacts, binary):
    filename = f"{host}-runtime-receipt.json"
    candidates = [path for path in (directory / "co-runtime", directory) if (path / filename).is_file()]
    need(len(candidates) == 1, f"{host}: missing or ambiguous co-runtime receipt {filename}")
    data = receipt(candidates[0], filename, root, artifacts)
    cases = verified_cases(data, RUNTIME_CASES, f"{host} runtime")
    need(data["host"] == host and data["debug_assertions"] is False and data["setup_error"] is None
         and Path(data["repro"]["executable"]).resolve() == binary, f"{host}: wrong runtime host, build, executable or setup")
    project = recorded_path(data["project"], candidates[0])
    probes = {name: runtime_case(case, project, root, artifacts) for name, case in sorted(cases.items())}
    return {"cases": {name: {"steps": len(rows), "fixtures": fixtures} for name, (fixtures, rows) in probes.items()},
            "observations": {name: rows for name, (_, rows) in probes.items()}}


def runtime_parity(editor, player):
    same(editor["cases"], player["cases"], "Runtime fixture SHA-256 and step counts")
    same(editor["observations"], player["observations"], "Editor/Player steps by case, variant, checkpoint and fixed step")
    return {"cases": sorted(RUNTIME_CASES), "steps": sum(case["steps"] for case in editor["cases"].values())}


SCENE_FRAMES = {
    "CO-03": {"co03-boxes", *(f"co03-polygon-{winding}{mirror}" for winding in ("ccw", "cw") for mirror in ("", "-mirror"))},
    "CO-04": {"co04-hole", "co04-hole-zoom-gray"},
    "CO-05": {"co05-separated", "co05-point-touch", "co05-point-touch-zoom-gray", "co05-curves"},
    "CO-06.authored": {"co06-before-member-selection", "co06-member-default", "co06-member-authored"},
    "CO-06.fallback": {"co06-ineligible-bound", "co06-disabled", "co06-reenabled", "co06-build-failed-source", "co06-build-failed-group",
                       "co06-build-failed-curve", "co06-recovered", "co06-deleted"},
}


def editor_scene(directory, root, artifacts, binary, digest, runtime_cases):
    data = receipt(directory, "editor-scene-receipt.json", root, artifacts)
    executable_identity(data, binary, digest, "Editor Scene")
    need(data["host"] == "editor" and data["capture"] is True and data["setup_error"] is None, "Editor Scene: wrong capture setup")
    cases = verified_cases(data, SCENE_FRAMES.keys(), "Editor Scene")
    scene = directory / "scene"
    runtime_fixtures = {name: sha for case in runtime_cases.values() for name, sha in case["fixtures"].items()}
    fixtures = data["fixture_sha256"]
    used = set()
    for name, case in cases.items():
        frames = index(case["frames"], lambda frame: frame["id"], name)
        need(frames.keys() == SCENE_FRAMES[name], f"{name}: Scene frame set differs")
        narrow = name == "CO-06.fallback"
        for label, frame in frames.items():
            used.add(frame["fixture"])
            path = scene / f"{label}.png"
            size = [880, 640] if narrow else [1280, 720]
            need(frame["passed"] is True and frame["frame"].replace("\\", "/") == f"scene/{label}.png" and frame["viewport"] == size
                 and png_size(path) == size and (not narrow or abs(frame["inspector_rect"][2] - 200) < 0.01)
                 and frame["grayscale"] is label.endswith("-zoom-gray"), f"{label}: incorrect Scene frame or viewport")
            same(record_file(path, root, artifacts), frame["frame_sha256"], f"{label}: original PNG SHA-256")
    need(used == fixtures.keys(), "Editor Scene: unused or missing fixtures")
    for variant, item in fixtures.items():
        name = f"{variant}.mscene.ron"
        need(item["path"].replace("\\", "/") == f"project/assets/{name}", f"{variant}: incorrect Scene fixture path")
        same(record_file(scene / "project" / "assets" / name, root, artifacts), item["sha256"], f"{variant}: Scene fixture SHA-256")
        same(item["sha256"], runtime_fixtures[name], f"{variant}: Scene and fixed-step fixture SHA-256")
    return {"frames": sum(map(len, SCENE_FRAMES.values())), "fixtures": len(fixtures), "receipt": (directory / "editor-scene-receipt.json").relative_to(root).as_posix()}


def player_archive(data, directory, author, root, artifacts, fixture_hashes):
    need(data["host"] == "player", "Wrong Player archive host")
    cases = verified_cases(data, ARCHIVE_CASES, "Player archive", counters=False)
    project = directory / "archive-project/assets"
    saved = index(cases["CO-07.saved"]["steps"], lambda step: step["checkpoint"], "Player saved archive")
    need(set(saved) == {"13-reopened-ron", "13-reopened-bin"}, "Player missing saved RON or binary F0")
    reopened = []
    for kind, (source, digest) in author["inputs"].items():
        label = f"13-reopened-{kind}"
        row = saved[label]
        need(recorded_path(row["file"], source.parent) == source and fingerprint(source) == digest,
             f"{label}: Player did not identify the original Editor bytes")
        copy = project / f"author-saved.mscene.{kind}"
        need(record_file(copy, root, artifacts) == digest, f"{label}: staged Player bytes differ from Editor")
        profile = row["observations"]
        same([profile["fixed_step"], profile["missing_group"], profile["same_name_replacement"]], [0, 101, author["replacement"]], label)
        members = stable_rows(profile["members"], label)
        need(set(members) == {103, 104}, f"{label}: incorrect member identities")
        for id_, expected in ((103, ({"Missing": 101}, "Fallback", None)), (104, ({"Entity": 102}, "Consumed", 102))):
            same([members[id_][key] for key in ("binding", "status", "published_group")], list(expected), f"{label}/{id_}")
        expected = author["saved"][label]
        same(profile["union"], expected["union"], f"{label}.union")
        points = [{"point": query["point"], "owners": query["owners"]} for query in profile["queries"]]
        same(points, expected["points"], f"{label}.points")
        for query, id_, x in zip(profile["queries"], [103, 102], [0.5, 3.5]):
            ray = query["ray"]
            same(ray["owner"], id_, f"{label}.ray.owner")
            normal = vec2(ray["normal"], label)
            need(close(ray["toi"], 2.5) and vector(ray["point"], [x, 0.5]) and normal[1] >= 0.99, f"{label}: wrong F0 ray")
        reopened.append(profile)
    same(*reopened, "Player saved RON/BIN")

    paths = index(cases["CO-07.legacy"]["steps"], lambda row: Path(row["file"]).name, "Player legacy")
    need(paths.keys() == author["legacy"].keys(), "Player legacy variants differ from Editor")
    for name, row in paths.items():
        need(row["checkpoint"] == "legacy-fixed-steps" and recorded_path(row["file"], directory) == project / name,
             f"Player legacy {name}: wrong path or checkpoint")
        legacy_profile(row["observations"], name)
        same(row["observations"], author["legacy"][name], f"{name}: Editor/Player legacy")
    for name, digest in fixture_hashes.items():
        need(record_file(project / name, root, artifacts) == digest, f"Player archive: frozen fixture changed: {name}")
    steps = index(cases["CO-07.tilemap-slot"]["steps"], lambda step: step["checkpoint"], "Player Tilemap")
    tilemap_profile(steps["tilemap-unchanged-slots"], steps["tilemap-trigger-identity"]["events"])
    return {"saved_variants": sorted(saved), "legacy_variants": sorted(paths), "tilemap_slots_retained": 2}


def candidate_state(candidate_path, binaries):
    candidate = read_json(candidate_path)
    hashes = {host: fingerprint(path) for host, path in binaries.items()}
    need(candidate["build_exit"] == 0 and candidate["source"] == candidate["source_after"] and candidate["profile"] == "release"
         and candidate["target"] == "x86_64-pc-windows-msvc"
         and all(candidate["artifacts"][f"me-{host}"]["sha256"] == digest for host, digest in hashes.items()),
         "Candidate build, configuration or binary fingerprints differ")
    revision = candidate["source"]["commit"]
    need(re.fullmatch(r"[a-f0-9]{40}", revision) and subprocess.run(
        ["git", "diff", "--quiet", revision, "--", *BUILD_INPUTS], cwd=ROOT, timeout=30).returncode == 0,
        "Tracked build and fixture inputs differ from the frozen candidate")
    need(not subprocess.check_output(["git", "ls-files", "--others", "--exclude-standard", "--", *BUILD_INPUTS], cwd=ROOT, timeout=30),
         "Untracked build or fixture inputs are present")
    return {"revision": revision, "build_configuration": candidate["configuration"], "build_argv": candidate["build_argv"],
            "candidate_sha256": fingerprint(candidate_path), "binaries": hashes,
            "frozen_fixtures": {name: fingerprint(path) for name, path in ASSETS.items()}}


def job(host, executable, directory, args, root, jobs, artifacts):
    argv = [executable, "--nographics", EDITOR_FLAG, directory.relative_to(ROOT), *args]
    run(host, argv, root, jobs)
    entry = jobs[host]
    entry["repro"] = [str(arg) for arg in argv]
    entry["repro"][3] = str((root / f"rerun-{host}-{uuid4().hex[:8]}").relative_to(ROOT))
    entry["log_sha256"] = record_file(root / entry["log"], root, artifacts)
    return entry["exit"]


def evaluate(binaries, root, identity, capture, report):
    jobs, artifacts, checks = (report[key] for key in ("jobs", "artifacts", "checks"))
    editor_dir, player_dir = (root / host for host in ("editor", "player"))
    fixture_hashes = identity["frozen_fixtures"]
    editor_exit = job("editor", binaries["editor"], editor_dir, [CAPTURE_FLAG] if capture else [], root, jobs, artifacts)

    def author_probe():
        return editor_author(receipt(editor_dir, "editor-author-receipt.json", root, artifacts), editor_dir, capture, root,
                             artifacts, binaries["editor"], identity["binaries"]["editor"], fixture_hashes)

    checks["editor_author"] = author = checked(author_probe)
    editor_runtime = checked(lambda: runtime_report(editor_dir, "editor", root, artifacts, binaries["editor"]))
    checks["editor_runtime"] = {key: value for key, value in editor_runtime.items() if key != "observations"}
    if capture:
        checks["editor_scene"] = checked(lambda: editor_scene(editor_dir, root, artifacts, binaries["editor"], identity["binaries"]["editor"],
                                                               editor_runtime.get("cases", {})))
    if editor_exit != 0 or author["status"] != "passed":
        error = "Editor failed or its saved inputs could not be verified"
        jobs["player"] = {"argv": None, "exit": None, "error": error, "log": None}
        checks["player_archive"] = {"status": "not_run", "error": error}
        return

    args = [arg for flag, kind in ((RON_FLAG, "ron"), (BIN_FLAG, "bin")) for arg in (flag, author["inputs"][kind][0].relative_to(ROOT))]
    job("player", binaries["player"], player_dir, args, root, jobs, artifacts)
    checks["player_archive"] = checked(lambda: player_archive(receipt(player_dir, "player-archive-receipt.json", root, artifacts),
                                           player_dir, author, root, artifacts, fixture_hashes))
    player_runtime = checked(lambda: runtime_report(player_dir, "player", root, artifacts, binaries["player"]))
    checks["player_runtime"] = {key: value for key, value in player_runtime.items() if key != "observations"}
    if editor_runtime["status"] == player_runtime["status"] == "passed":
        checks["runtime_parity"] = checked(lambda: runtime_parity(editor_runtime, player_runtime))
    else:
        checks["runtime_parity"] = {"status": "not_run", "error": "A runtime receipt failed validation"}
    checks["author_inputs_after_player"] = checked(lambda: same([fingerprint(path) for path, _ in author["inputs"].values()],
                                                                  [sha for _, sha in author["inputs"].values()], "Editor input hashes after Player"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for host in ("editor", "player"):
        parser.add_argument(f"--{host}", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, help="defaults to candidate.json next to Editor")
    parser.add_argument("--output", type=Path, default=PROOF)
    parser.add_argument("--capture", CAPTURE_FLAG, action="store_true", help="retain the Editor's native offscreen evidence")
    args = parser.parse_args()
    base = args.output.resolve()
    if not base.is_relative_to(PROOF.resolve()):
        parser.error(f"output must be inside {PROOF}")
    candidate_path = (args.candidate or args.editor.parent / "candidate.json").resolve()
    binaries = {host: getattr(args, host).resolve() for host in ("editor", "player")}
    root = base / f"run-{uuid4().hex[:8]}"
    root.mkdir(parents=True, exist_ok=False)
    repro = ["crew-build", "--", "python", "scripts/verify-composite-collider-2d.py", "--editor", str(binaries["editor"]),
             "--player", str(binaries["player"]), "--candidate", str(candidate_path), "--output", str(base)]
    if args.capture:
        repro.append(CAPTURE_FLAG)
    report = {"schema_version": 1, "cwd": str(ROOT), "candidate": str(candidate_path), "capture": args.capture, "repro": repro,
              "driver_sha256": fingerprint(Path(__file__)), "jobs": {}, "checks": {}, "artifacts": {}}
    identity = checked(lambda: candidate_state(candidate_path, binaries))
    report["candidate_identity"] = identity
    if identity["status"] == "passed":
        report["checks"]["execution"] = checked(lambda: evaluate(binaries, root, identity, args.capture, report))
        report["checks"]["frozen_identity"] = checked(lambda: same(identity, {"status": "passed", **candidate_state(candidate_path, binaries)}, "Frozen candidate after replay"))
    ok = (identity["status"] == "passed" and set(report["jobs"]) == {"editor", "player"}
          and all(info["exit"] == 0 for info in report["jobs"].values())
          and all(info["status"] == "passed" for info in report["checks"].values()))
    report.update(status="passed" if ok else "failed", exit_code=0 if ok else 1)
    target = root / "receipt.json"
    target.write_text(json.dumps(report, indent=2, ensure_ascii=False, allow_nan=False, default=str) + "\n", encoding="utf-8")
    for label, result in {"candidate_identity": identity, **report["checks"]}.items():
        print(f"{label}: {result['status']}" + (f" ({result['error']})" if result.get("error") else ""))
    for host, result in report["jobs"].items():
        print(f"{host} exit: {result['exit']}" + (f" ({result['error']})" if result.get("error") else ""))
    print(f"Composite Collider 2D: {report['status']}. Receipt: {target}")
    return report["exit_code"]


if __name__ == "__main__":
    sys.exit(main())

"""Compare recorded Editor Game and Player trail evidence against the §4 oracle."""

import argparse
import hashlib
import io
import json
import math
import re
from pathlib import Path

from PIL import Image, ImageChops


SIZE = (128, 96)
EPSILON = 1e-6
K, G, M, B, Y, W = (
    (0, 0, 0, 255), (0, 255, 0, 255), (255, 0, 255, 255),
    (0, 0, 255, 255), (255, 255, 0, 255), (255, 255, 255, 255),
)
GRAY = {level: (level, level, level, 255) for level in (152, 207, 233)}


def xy(*xs):
    return [(x, 0) for x in xs]


# Queue entries are birth steps. "|" represents a segment break.
# Each row fixes observed positions, decisions, queues, full width and linear RGBA.
LINE = (xy(0, 1, 4, 8), "skaa", ("0", "0", "02", "023"), 2, K)
CORNER = ([(0, 0), (4, 0), (4, 4)], "saa", ("0", "01", "012"), 4, G)
JUMP = (xy(0, 4, 16, 20), "sata", ("0", "01", "01|2", "01|23"), 2, M)
TRACKS = {
    "TR-01": LINE, "TR-01.parent": LINE, "TR-01.same_frame": LINE, "TR-01.alpha": LINE,
    "TR-02": CORNER,
    "TR-02.acute": ([(0, 0), (4, 0), (1, 1)], *CORNER[1:]),
    "TR-02.reverse": (xy(0, 4, 0), *CORNER[1:]),
    "TR-03": JUMP,
    "TR-03.threshold": (xy(0, 2, 10), "saa", ("0", "01", "012"), 2, M),
    "TR-04": (xy(0, 4, 4, 4, 4, 8, 12), "sakkkaa", ("0", "01", "1", "", "", "5", "56"), 2, W),
    "TR-04.same_step": (xy(0, 4, 8), "saa", ("0", "01", "12"), 2, W),
    "TR-05": (xy(0, 4, 8, 12, 16), "saaaa", ("0", "01", "012", "123", "234"), 2, B),
    "TR-06": JUMP, "TR-07": JUMP,
}
DECISIONS = {"s": "seed", "k": "skip", "a": "sample", "t": "teleport"}
EXPIRED = {"TR-04": {2: [0], 3: [1]}, "TR-04.same_step": {2: [0]}}
EVICTED = {"TR-05": {3: [0], 4: [1]}}


def probes(*entries):
    return {(x, y): color for x, y, color in entries}


LINE_PROBES = {
    "s0": probes((18, 47, K)), "s1": probes((18, 47, K)),
    "s2": probes((18, 47, GRAY[207])),
    "s3": probes((18, 47, GRAY[152]), (22, 47, GRAY[233]), (18, 46, K), (22, 46, GRAY[233])),
}
TR06_ON = {(x, 47): color for x, color in enumerate((M, Y, G, M), 16)}
STATIC_BLACK = probes((18, 47, K), (26, 47, K))
FRAMES = {
    "TR-01": LINE_PROBES, "TR-01.parent": LINE_PROBES,
    "TR-01.same_frame": {"s3": LINE_PROBES["s3"]},
    "TR-01.alpha": {"s3": probes((18, 47, GRAY[152]), (22, 47, GRAY[233]))},
    "TR-02": {"s1": probes((21, 48, K)), "s2": probes((18, 48, G), (21, 48, G), (20, 45, G), (22, 48, K))},
    "TR-03": {"s2": probes((18, 47, M), (25, 47, K), (34, 47, K)),
              "s3": probes((18, 47, M), (25, 47, K), (34, 47, M))},
    "TR-04": {"s1": probes((18, 47, W)), **dict.fromkeys(("s2", "s3", "s4", "s5"), STATIC_BLACK),
              "s6": probes((26, 47, W))},
    "TR-04.same_step": {"s2": probes((18, 47, K), (22, 47, W))},
    "TR-05": {"s2": probes((18, 47, B)), "s3": probes((18, 47, K), (22, 47, B)),
              "s4": probes((22, 47, K), (26, 47, B), (30, 47, B))},
    "TR-06": {"group_enabled": TR06_ON, "group_disabled": {(x, 47): c for x, c in enumerate((M, Y, Y, M), 16)},
              "same_key": {}},
    "TR-07": {"live": TR06_ON, "before_trail": probes((16, 47, B)),
              "through_trail": probes((16, 47, M), (18, 47, M)), "last": TR06_ON,
              "last_after_mutation": TR06_ON, "unfrozen": {}},
    "TR-08": dict.fromkeys(("legacy_ron_baseline", "legacy_ron_loaded",
                           "legacy_binary_baseline", "legacy_binary_loaded"), {}),
}
EDITOR_FRAMES = {
    "edit_before": {}, "paused_s2": LINE_PROBES["s2"],
    **dict.fromkeys(("pause_1", "pause_2", "pause_3"), LINE_PROBES["s2"]),
    "step_s3": LINE_PROBES["s3"], "stopped": {},
    "width": {}, "disabled": {}, "reenabled": {}, "restart": {}, "reattach_empty": {},
}
EDITOR_CHECKS = (
    "add_remove", "field_commit", "drag_undo_redo", "drag_escape", "delete_undo",
    "ron_roundtrip", "binary_roundtrip", "pause_sample_time", "single_step", "stop_restore",
    "replay_empty_history", "play_width_edit", "play_disable_enable", "next_step_lifetime_budget",
    "paused_remove_reattach",
)
DRAW_ORDER = {
    "group_enabled": (("blue", "Sprite", (("Gameplay", -1),)),
                      ("trail", "Trail", (("Gameplay", 0), ("Foreground", 50))),
                      ("yellow", "Sprite", (("Gameplay", 0), ("Foreground", 60))),
                      ("green", "Sprite", (("Gameplay", 1),))),
    "group_disabled": (("blue", "Sprite", (("Gameplay", -1),)),
                       ("green", "Sprite", (("Gameplay", 1),)),
                       ("trail", "Trail", (("Foreground", 50),)),
                       ("yellow", "Sprite", (("Foreground", 60),))),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def obj(value):
    require(isinstance(value, dict), "expected an object")
    return value


def array(value):
    require(isinstance(value, list), "expected an array")
    return value


def integer(value):
    return type(value) is int


def number(value):
    return type(value) in (int, float) and math.isfinite(value)


def near(actual, expected):
    return number(actual) and abs(actual - expected) <= EPSILON


def near_vector(actual, expected):
    return isinstance(actual, list) and len(actual) == len(expected) and all(
        near(a, e) for a, e in zip(actual, expected)
    )


def step_ids(values, expected):
    return isinstance(values, list) and all(map(integer, values)) and values == expected


def birth_segments(queues):
    segments = {}
    for queue in queues:
        for strip in queue.split("|") if queue else ():
            segment = segments.get(int(strip[0]), int(strip[0]))
            for birth in map(int, strip):
                segments[birth] = segment
    return segments


def width_color(case_id, strip, index, width, color):
    if not case_id.startswith("TR-01"):
        return width, tuple(int(channel == 255) for channel in color)
    # The frozen straight-line fixture has equal-length accepted edges.
    u = {1: (0,), 2: (0, 1), 3: (0, 0.5, 1)}[len(strip)][index]
    return 2 + 2 * u, (1, 1, 1, u) if case_id == "TR-01.alpha" else (u, u, u, 1)


def verify_steps(case_id, values, track, check):
    positions, decisions, queues, width, color = track
    steps = array(values)
    check(len(steps) == len(queues), f"steps count {len(steps)}, expected {len(queues)}")
    segments, seen_ids = birth_segments(queues), {}
    for index, (step, queue) in enumerate(zip(steps, queues)):
        def verify():
            row = obj(step)
            check(step_ids([row.get("step")], [index]), "incorrect step number")
            check(near_vector(row.get("observed_xy"), positions[index]), f"observed_xy expected {positions[index]}")
            check(row.get("decision") == DECISIONS[decisions[index]], f"decision expected {DECISIONS[decisions[index]]}")
            for field, oracle in (("expired_steps", EXPIRED), ("evicted_steps", EVICTED)):
                expected = oracle.get(case_id, {}).get(index, [])
                check(step_ids(row.get(field), expected), f"{field} expected {expected}, got {row.get(field)!r}")
            strips = array(row["strips"])
            expected_strips = queue.split("|") if queue else []
            check(len(strips) == len(expected_strips), f"strips expected birth groups {expected_strips}")
            for strip, births in zip(strips, expected_strips):
                strip = obj(strip)
                samples = array(strip["samples"])
                check(len(samples) == len(births), f"strip sample births expected {list(map(int, births))}")
                segment, strip_id = segments[int(births[0])], strip["id"]
                require(integer(strip_id) and strip_id >= 0 or isinstance(strip_id, str) and strip_id,
                        "invalid strip id")
                if segment not in seen_ids:
                    check(strip_id not in seen_ids.values(), "strip id reused across a segment break")
                    seen_ids[segment] = strip_id
                check(seen_ids[segment] == strip_id, "strip id changed within surviving segment")
                for sample_index, (sample, birth) in enumerate(zip(samples, map(int, births))):
                    sample = obj(sample)
                    expected_width, rgba = width_color(case_id, births, sample_index, width, color)
                    check(step_ids([sample.get("birth_step")], [birth]), f"sample {sample_index} expected birth s{birth}")
                    check(near_vector(sample.get("xy"), positions[birth]), f"s{birth} sample xy expected {positions[birth]}")
                    check(near(sample.get("width"), expected_width), f"s{birth} width expected {expected_width}")
                    check(near_vector(sample.get("rgba_linear"), rgba), f"s{birth} rgba_linear expected {rgba}")
        check.run(f"s{index}", verify)


def read_report(path):
    def unique_object(pairs):
        result = {}
        for key, value in pairs:
            require(key not in result, f"duplicate JSON key {key!r}")
            result[key] = value
        return result

    def invalid_constant(value):
        raise ValueError(f"invalid JSON constant {value}")

    root = obj(json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_object,
                          parse_constant=invalid_constant))
    require(integer(root.get("schema_version")) and root["schema_version"] == 1, "schema_version must be 1")
    cases = obj(root["cases"])
    # The runtime uses separate case names for alternate fixture states.
    for actual, canonical in (("TR-01.multi_step", "TR-01.same_frame"), ("TR-02.reversal", "TR-02.reverse")):
        if actual in cases:
            require(canonical not in cases, f"duplicate case aliases: {actual}, {canonical}")
            cases[canonical] = cases.pop(actual)
    if "TR-06.disabled_group" in cases and "TR-06.same_entity" in cases:
        frames = obj(cases["TR-06"]["frames"])
        frames["group_enabled"] = frames.pop("s3")
        frames["group_disabled"] = cases.pop("TR-06.disabled_group")["frames"]["s3"]
        frames["same_key"] = cases.pop("TR-06.same_entity")["frames"]["s3"]
    if "TR-07" in cases:
        frames = obj(cases["TR-07"]["frames"])
        for actual, canonical in (("s3", "live"), ("last_after_live_change", "last_after_mutation"), ("live_after_release", "unfrozen")):
            if actual in frames:
                require(canonical not in frames, f"duplicate frame aliases: {actual}, {canonical}")
                frames[canonical] = frames.pop(actual)
    return cases


def read_image(report, frame):
    image = Path(frame["image"])
    require(not image.anchor and not image.is_absolute(), "PNG path must be relative")
    root = report.resolve().parent
    path = (root / image).resolve()
    require(path.is_relative_to(root) and path.suffix.lower() == ".png", "PNG path must stay in report directory")
    raw = path.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == frame.get("sha256"), "PNG SHA-256 mismatch")
    with Image.open(io.BytesIO(raw)) as decoded:
        require(decoded.format == "PNG" and decoded.size == SIZE and not decoded.is_animated, "expected a 128×96 PNG")
        require(decoded.mode in ("RGB", "RGBA"), "expected 8-bit RGB or RGBA")
        require(raw[24] == 8, "expected an 8-bit PNG")
        return decoded.convert("RGBA")


def read_draws(values):
    draws = []
    for draw in array(values):
        draw = obj(draw)
        event = draw["event_id"]
        require(integer(event) and event >= 0 and (not draws or event > draws[-1][0]),
                "event_id must increase in encoded draw order")
        sources = []
        for source in array(draw["sources"]):
            source = obj(source)
            if "object" in source:
                stable_id = {3: "trail", 4: "blue", 5: "yellow", 6: "green"}.get(source["object"], str(source["object"]))
                kind = source["type"]
                path = [[{100: "Gameplay", 200: "Foreground"}.get(step["key"][0], str(step["key"][0])), step["key"][1]] for step in source["sort_path"]]
            else:
                stable_id, kind = source["id"], source["kind"]
                path = source["sort_path"]
            require(isinstance(stable_id, str) and stable_id and isinstance(kind, str) and kind,
                    "missing stable source id or kind")
            path = array(path)
            for key in path:
                require(isinstance(key, list) and len(key) == 2 and isinstance(key[0], str)
                        and key[0] and integer(key[1]), "invalid source sort_path entry")
            span = array(source["geometry_range"])
            require(len(span) == 2 and all(map(integer, span)) and 0 <= span[0] < span[1],
                    "geometry_range must be a nonempty [start, end) range")
            sources.append((stable_id, kind, tuple(map(tuple, path)), tuple(span)))
        draws.append((event, tuple(sources)))
    return draws


def read_frame(report, payload, expected, check):
    frame = obj(payload)
    image = read_image(report, frame)
    actual = {}
    for probe in array(frame["probes"]):
        require(isinstance(probe, list) and len(probe) == 6 and all(map(integer, probe)),
                "probe must be [i,j,r,g,b,a] with integer fields")
        x, y, *rgba = probe
        require(0 <= x < SIZE[0] and 0 <= y < SIZE[1] and all(0 <= c <= 255 for c in rgba), "probe out of range")
        require((x, y) not in actual, f"duplicate probe {(x, y)}")
        actual[x, y] = tuple(rgba)
        check(tuple(rgba) == image.getpixel((x, y)), f"probe {(x, y)} differs from PNG")
    for point, rgba in expected.items():
        value = actual.get(point)
        if value is None:
            check(False, f"missing probe {point}")
            continue
        tolerance = 1 if rgba in GRAY.values() else 0
        check(value[3] == rgba[3] and all(abs(a - b) <= tolerance for a, b in zip(value[:3], rgba[:3])),
              f"probe {point}: expected {rgba} (RGB tolerance {tolerance}), got {value}")
    return image, actual, read_draws(frame["draws"])


def flat(draws):
    return [source[:3] for _, sources in draws for source in sources]


def draw_prefix(draws):
    return [(event, [(*source[:3], source[3][1] - source[3][0]) for source in sources])
            for event, sources in draws]


def equal_target(first, second):
    return first[0].tobytes() == second[0].tobytes()


def verify_sorting(frames, check):
    for state, order in DRAW_ORDER.items():
        if state in frames:
            actual = flat(frames[state][2])
            check(actual == list(order), f"{state}: expected source order/paths {order}, got {actual}")
    if "same_key" in frames:
        tied = [(kind, path) for stable_id, kind, path in flat(frames["same_key"][2]) if stable_id == "trail"]
        check(len(tied) == 2 and [kind for kind, _ in tied] == ["Sprite", "Trail"] and tied[0][1]
              and tied[0][1] == tied[1][1], "same_key must encode Sprite before Trail at the identical nonempty path")


def verify_freeze(frames, check):
    if "live" not in frames:
        return
    live = frames["live"]
    draws = live[2]
    check(flat(draws) == list(DRAW_ORDER["group_enabled"]), "live: incorrect source order/paths")
    trail_draws = [i for i, (_, sources) in enumerate(draws) if any(source[:2] == ("trail", "Trail") for source in sources)]
    require(len(trail_draws) == 1, "live: Trail must belong to one identifiable event")
    trail = trail_draws[0]
    check(all(source[1] == "Trail" for source in draws[trail][1]) and trail < len(draws) - 1,
          "live: Trail and subsequent sprites must use different Draws")
    for name, prefix in (("before_trail", draws[:trail]), ("through_trail", draws[:trail + 1]),
                         ("last", draws), ("last_after_mutation", draws)):
        if name in frames:
            check(draw_prefix(frames[name][2]) == draw_prefix(prefix), f"{name}: incorrect encoded Draw prefix")
    for name in ("last", "last_after_mutation"):
        if name in frames:
            check(equal_target(live, frames[name]), f"{name}: frozen target differs from live byte-for-byte")
    if "unfrozen" in frames:
        check(not equal_target(live, frames["unfrozen"]), "unfrozen: live target did not change after mutation")


def verify_corner(case_id, case, check):
    geometry = obj(case["checks"])["join"]
    geometry = obj(geometry)
    if "triangles" in geometry:
        triangles = array(geometry["triangles"])
        require(len(triangles) == 4 and all(isinstance(t, list) and len(t) == 3 and all(isinstance(p, list) and len(p) == 2 and all(map(number, p)) for p in t) for t in triangles), "join: expected four finite XY triangles")
        incoming = [triangles[0][2], triangles[1][1]]
        outgoing = [triangles[2][0], triangles[2][1]]
        check(geometry.get("incoming") == incoming and geometry.get("outgoing") == outgoing, "join: reported sections differ from triangles")
        check(geometry.get("connector_triangles") == len(triangles) - 4, "join: incorrect connector count")
    else:
        incoming, outgoing = array(geometry["incoming"]), array(geometry["outgoing"])
    require(len(incoming) == len(outgoing) == 2 and all(
        isinstance(point, list) and len(point) == 2 and all(map(number, point))
        for point in (*incoming, *outgoing)
    ), "join: expected two finite XY points per cross-section")
    if case_id == "TR-02.reverse":
        check(all(near_vector(actual, expected) for actual, expected in zip(
            (*incoming, *outgoing), ((4, 2), (4, -2), (4, -2), (4, 2))
        )), "join: reverse sections must close/open on each edge normal")
        check(step_ids([geometry.get("connector_triangles")], [0]), "join: reverse emitted connector triangles")
    else:
        check(all(near_vector(a, b) for a, b in zip(incoming, outgoing)), "join: incident edges do not share the section")
        if case_id == "TR-02":
            check(near_vector(incoming[0], (2, 2)) and near_vector(incoming[1], (6, -2)), "join: incorrect right-angle section")
        else:
            check(all(EPSILON < math.dist(point, (4, 0)) <= 4 + EPSILON for point in incoming),
                  "join: acute offset must be positive and capped at 4")


def verify_check(checks, name, check):
    result = obj(checks[name])
    check(result.get("passed") is True, f"{name}: operation did not pass")
    check(bool(result.get("evidence")), f"{name}: missing operation evidence")
    return result.get("evidence")


def verify_track_setup(case_id, case, check):
    checks = obj(case["checks"])
    if case_id == "TR-01.parent":
        offsets = array(checks["child_local_xy"])
        check(len(offsets) == 4 and all(near_vector(offset, (0, 0)) for offset in offsets),
              "child local position must stay at the origin")
    else:
        frame_ids = array(checks["render_frame_ids"])
        check(len(frame_ids) == 4 and all(integer(frame) and frame >= 0 for frame in frame_ids)
              and frame_ids[0] <= frame_ids[1] < frame_ids[2] == frame_ids[3],
              "s2 and s3 must execute in the same render frame after s1")


def verify_archive(case, frames, check):
    checks = obj(case["checks"])
    for name in ("legacy_ron", "legacy_binary"):
        def verify():
            evidence = obj(verify_check(checks, name, check))
            check(isinstance(evidence.get("baseline_sha256"), str)
                  and re.fullmatch(r"[0-9a-fA-F]{64}", evidence["baseline_sha256"]) is not None,
                  f"{name}: missing baseline SHA-256")
            check(isinstance(evidence.get("scene"), str) and bool(evidence["scene"].strip())
                  and "trail" in evidence and evidence["trail"] is None, f"{name}: missing scene or default None evidence")
        check.run(name, verify)
        baseline, loaded = f"{name}_baseline", f"{name}_loaded"
        if {baseline, loaded} <= frames.keys():
            before, after = frames[baseline], frames[loaded]
            check(equal_target(before, after), f"{name}: legacy scene pixels changed")
            check(flat(before[2]) == flat(after[2]), f"{name}: legacy scene Draw order changed")


def verify_editor(case, frames, check):
    checks = obj(case["checks"])
    for name in EDITOR_CHECKS:
        check.run(name, lambda: verify_check(checks, name, check))
    for baseline, names in (("paused_s2", ("pause_1", "pause_2", "pause_3")),
                            ("edit_before", ("stopped", "disabled", "reenabled", "restart", "reattach_empty"))):
        for name in names:
            if baseline in frames and name in frames:
                check(equal_target(frames[baseline], frames[name]), f"{name}: pixels differ from {baseline}")
    if "reattach_empty" in frames:
        check(not any(source[1] == "Trail" for source in flat(frames["reattach_empty"][2])),
              "reattach_empty: removed trail was still drawn")
    # The Editor removes and reinserts the component twice: once with a paused
    # presentation first and once with the fixed simulation first.
    def reattach():
        evidence = obj(checks["paused_remove_reattach"]["evidence"])
        for key, step in (("seed", 7), ("fixed_first", 8)):
            record = obj(evidence[key])
            check(step_ids([record.get("step")], [step]) and record.get("decision") == "seed",
                  f"{key}: expected a new seed at s{step}")
            strips = array(record["strips"])
            births = [obj(sample).get("birth_step") for strip in strips for sample in array(obj(strip)["samples"])]
            check(len(strips) == 1 and step_ids(births, [step]), f"{key}: expected only the sample born at s{step}")
    check.run("paused_remove_reattach", reattach)
    check.run("play_steps", lambda: verify_steps("TR-01", case["steps"], LINE, check))


class Differences:
    def __init__(self):
        self.location = []
        self.items = []

    def __call__(self, condition, message):
        if not condition:
            self.items.append(f"{'/'.join(self.location)}: {message}")

    def run(self, location, operation):
        self.location.append(location)
        try:
            return operation()
        except (KeyError, ValueError, TypeError, OSError, OverflowError) as error:
            self(False, str(error))
        finally:
            self.location.pop()


def verify_case(case_id, report, case, editor, check):
    case = obj(case)
    if case_id in TRACKS:
        check.run("steps", lambda: verify_steps(case_id, case["steps"], TRACKS[case_id], check))
    elif case_id != "TR-08" or not editor:
        steps = check.run("steps", lambda: array(case["steps"]))
        if case_id == "TR-08" and steps is not None:
            check(steps == [], "unexpected Player steps for archive case")
    payload = obj(case["frames"])
    expected = FRAMES.get(case_id, {})
    if editor and case_id == "TR-08":
        expected = expected | EDITOR_FRAMES
    if case_id == "TR-08" and not editor:
        check(not (payload.keys() & EDITOR_FRAMES.keys()), "unexpected Editor-only frames in Player report")
    frames = {}
    for name in sorted(payload.keys() | expected.keys()):
        def read():
            return check.run(name, lambda: read_frame(report, payload[name], expected.get(name, {}), check))
        frame = check.run("author", read) if case_id == "TR-08" and name in EDITOR_FRAMES else read()
        if frame is not None:
            frames[name] = frame
    if case_id in TRACKS:
        for name, (_, _, draws) in frames.items():
            if re.fullmatch(r"s[0-9]+", name):
                step = int(name[1:])
                queues = TRACKS[case_id][2]
                if step < len(queues):
                    visible = any(len(strip) >= 2 for strip in queues[step].split("|"))
                    check(any(source[1] == "Trail" for source in flat(draws)) == visible,
                          f"{name}: Trail Draw presence differs from the surviving segments")
    if case_id in ("TR-02", "TR-02.acute", "TR-02.reverse"):
        check.run("join", lambda: verify_corner(case_id, case, check))
    if case_id in ("TR-01.parent", "TR-01.same_frame"):
        check.run("fixture", lambda: verify_track_setup(case_id, case, check))
    if case_id == "TR-06":
        verify_sorting(frames, check)
    if case_id == "TR-07":
        verify_freeze(frames, check)
    if case_id == "TR-08":
        check.run("archive", lambda: verify_archive(case, frames, check))
        if editor:
            check.run("author", lambda: verify_editor(case, frames, check))
    return frames


def verify_pair(editor, player, check):
    for name in sorted(editor.keys() | player.keys()):
        if name not in editor or name not in player:
            check(False, f"{name}: shared frame missing from {'Editor' if name not in editor else 'Player'}")
            continue
        image_a, probes_a, draws_a = editor[name]
        image_b, probes_b, draws_b = player[name]
        check(probes_a == probes_b, f"{name}: cross-end probe coordinates or RGBA bytes differ")
        check(flat(draws_a) == flat(draws_b), f"{name}: cross-end source order or sorting path differs")
        delta = max(channel[1] for channel in ImageChops.difference(image_a, image_b).getextrema())
        check(delta <= 1, f"{name}: whole-target maximum channel delta is {delta}, expected ≤1")


def compare(editor_path, player_path):
    inputs = {"Editor": editor_path, "Player": player_path}
    check = Differences()
    reports = {side: check.run(side, lambda: read_report(path)) for side, path in inputs.items()}
    result = {"schema_version": 1, "reports": {side: str(path) for side, path in inputs.items()},
              "input_errors": check.items.copy(), "cases": {}}
    case_ids = set(TRACKS) | set(FRAMES)
    for cases in reports.values():
        if cases is not None:
            case_ids.update(cases)
    for case_id in sorted(case_ids):
        check = Differences()
        frames = {}
        for side, path in inputs.items():
            cases = reports[side]
            if cases is None:
                check.items.append(f"{side}: report unavailable")
                continue
            frames[side] = check.run(side, lambda: verify_case(case_id, path, cases[case_id], side == "Editor", check))
        if frames.get("Editor") is not None and frames.get("Player") is not None:
            shared_editor = {name: frame for name, frame in frames["Editor"].items()
                             if case_id != "TR-08" or name not in EDITOR_FRAMES}
            check.run("cross-end", lambda: verify_pair(shared_editor, frames["Player"], check))
        verdict = result["cases"][case_id] = {"passed": not check.items, "differences": check.items}
        if case_id == "TR-08":
            author_errors = [item for item in check.items if item.startswith(("Editor/author:", "Editor/author/"))]
            author_ran = frames.get("Editor") is not None
            verdict["editor_author"] = {"passed": author_ran and not author_errors, "differences": author_errors}
            if not author_ran:
                author_errors.append("Editor author evidence unavailable")
    if result["input_errors"]:
        exit_code = 2
    else:
        exit_code = int(any(not case["passed"] for case in result["cases"].values()))
    return result | {"exit_code": exit_code}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, required=True, help="Editor report.json")
    parser.add_argument("--player", type=Path, required=True, help="Player report.json")
    parser.add_argument("--output", type=Path, help="Write the JSON verdict to this path")
    args = parser.parse_args()
    if args.output and args.output.resolve() in (args.editor.resolve(), args.player.resolve()):
        parser.error("--output must differ from both input reports")
    result = compare(args.editor, args.player)
    encoded = json.dumps(result, ensure_ascii=True, indent=2)
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(encoded + "\n", encoding="utf-8")
        for case_id, case in result["cases"].items():
            print(f"{case_id} {'PASS' if case['passed'] else 'FAIL'} ({len(case['differences'])} differences)")
    else:
        print(encoded)
    return result["exit_code"]


if __name__ == "__main__":
    raise SystemExit(main())

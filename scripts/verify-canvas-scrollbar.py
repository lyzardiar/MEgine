"""Check the shared Canvas Scrollbar replay on a frozen Editor and Player candidate."""

import argparse
from dataclasses import dataclass, field
import hashlib
import json
import math
from pathlib import Path
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "assets/canvas-scrollbar"
SCENE = "assets/scenes/Main.mscene.ron"
LEGACY = ("assets/scenes/Legacy39.mscene.ron", "assets/scenes/Legacy39.mscene.bin")
ROLES = ("editor", "player")
POSITION = 0.01
PROGRESS = 1e-5
TARGET_SIZE = [400, 300]
H, V, MIRROR = 30, 40, 42
LABELS = {H: "Horizontal Scrollbar", V: "Vertical Scrollbar", MIRROR: "Vertical Mirror"}
TRACKS = {H: [40, 160, 200, 24], V: [260, 40, 24, 200], MIRROR: [320, 40, 24, 200]}


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def exact(actual, expected, where):
    if actual != expected or (type(expected) in (int, bool) and type(actual) is not type(expected)):
        raise ValueError(f"{where}: expected {expected!r}, got {actual!r}")


def near(actual, expected, tolerance, where):
    if type(actual) not in (int, float) or not math.isfinite(actual) or abs(actual - expected) > tolerance:
        raise ValueError(f"{where}: expected {expected} within {tolerance}, got {actual!r}")


def vector(actual, expected, tolerance, where):
    if expected is None:
        exact(actual, None, where)
        return
    exact(len(actual), len(expected), f"{where} length")
    for i, (value, truth) in enumerate(zip(actual, expected, strict=True)):
        near(value, truth, tolerance, f"{where}[{i}]")


def change(axis, old, new, source, stable_id=20):
    return dict(stable_id=stable_id, axis=axis, old_progress=old, new_progress=new, source=source)


def action(request, control):
    return f'A11y(Queue({request}, Label("{LABELS[V]}"), {control})), A11y(Dispatch)'


@dataclass
class Step:
    event: str = ""
    edit: str = ""
    offset: tuple = (0, 0)
    height: float = 400
    independent: float = 0.25
    issues: dict = field(default_factory=dict)
    target_live: bool = True
    nested_offset: int = 0
    capture: int | None = None
    scroll_capture: int | None = None
    pointer: tuple | None = None
    cancel: tuple | None = None
    suppressed_release: bool = False
    changes: tuple = ()
    focus: int | None = None
    receipt: tuple | None = None


@dataclass
class Case:
    steps: list
    scene: str = SCENE
    variant: str | None = None
    mirror: bool = False
    fitted: bool = False
    independent: bool = False
    clipped: bool = False
    nested: bool = False
    replacement: bool = False
    legacy: bool = False


def press(x, y, owner, **state):
    return Step(f"Press({float(x)}, {float(y)})", pointer=("Press(Left)", owner, owner is not None),
                focus=owner, **state)


def release(x, y, owner=None, *, consumed=True, focus=None, **state):
    return Step(f"Release({float(x)}, {float(y)})", pointer=("Release(Left)", owner, consumed), focus=focus, **state)


def midpoint(owner, x, y, offset, changes):
    return [
        press(x, y, owner, capture=owner, offset=offset, changes=changes),
        release(x, y, owner, offset=offset, focus=owner),
    ]


def cases():
    result = {
        "SB-01-horizontal": Case([Step(), *midpoint(H, 140, 172, (150, 0), (change("Horizontal", 0, 0.5, "TrackClick"),))]),
        "SB-01-vertical": Case([Step(), *midpoint(V, 272, 140, (0, 150), (change("Vertical", 0, 0.5, "TrackClick"),))]),
        "SB-02-mirror": Case([
            Step(), Step("Wheel(80.0, 80.0, 0.0, -2.0)", offset=(0, 48), changes=(change("Vertical", 0, 0.16, "ViewportWheel"),)),
            press(272, 89, V, capture=V, offset=(0, 48)),
            Step("Move(272.0, 140.0)", offset=(0, 150), focus=V, capture=V, pointer=("Move", V, True),
                 changes=(change("Vertical", 0.16, 0.5, "HandleDrag"),)),
            release(272, 140, V, focus=V, offset=(0, 150)),
            Step("Wheel(272.0, 140.0, 0.0, -2.0)", offset=(0, 198), focus=V, changes=(change("Vertical", 0.5, 0.66, "TrackWheel"),)),
        ], variant="mirror", mirror=True),
        "SB-02-captured-outside": Case([
            Step(), press(272, 65, V, capture=V),
            Step("Move(399.0, 299.0)", offset=(0, 300), focus=V, capture=V, pointer=("Move", None, True),
                 changes=(change("Vertical", 0, 1, "HandleDrag"),)),
            release(399, 299, focus=V, offset=(0, 300)),
            release(399, 299, consumed=False, focus=V, offset=(0, 300)),
        ]),
        "SB-02-nested-orthogonal": Case([
            Step(), press(140, 172, H),
            Step("Move(140.0, 170.0)", focus=H, pointer=("Move", H, True)),
            Step("Move(140.0, 152.0)", scroll_capture=60, nested_offset=20,
                 pointer=("Move", None, True), cancel=(H, "ScrollCapture")),
            release(140, 152, H, nested_offset=20),
        ], variant="nested", nested=True),
        "SB-04-axis": Case([
            Step(), Step("Wheel(80.0, 80.0, 2.0, 0.0)", offset=(48, 0), changes=(change("Horizontal", 0, 0.16, "ViewportWheel"),)),
            press(272, 65, V, capture=V, offset=(48, 0)),
            Step("Move(272.0, 140.0)", offset=(48, 150), focus=V, capture=V, pointer=("Move", V, True),
                 changes=(change("Vertical", 0, 0.5, "HandleDrag"),)),
            release(272, 140, V, offset=(48, 150), focus=V),
            Step(edit="HorizontalAxis(20, false)", offset=(48, 150), issues={H: "ScrollRectAxisDisabled(Horizontal)"}, focus=V),
            Step("Wheel(140.0, 172.0, 2.0, 0.0)", offset=(48, 150), issues={H: "ScrollRectAxisDisabled(Horizontal)"}, focus=V),
            Step("Press(140.0, 172.0)", offset=(48, 150), issues={H: "ScrollRectAxisDisabled(Horizontal)"}),
            Step("Release(140.0, 172.0)", offset=(48, 150), issues={H: "ScrollRectAxisDisabled(Horizontal)"}),
        ]),
        "SB-04-unrestricted": Case([
            Step(issues={H: "ScrollRectUnrestricted", V: "ScrollRectUnrestricted"}),
            Step("Wheel(272.0, 140.0, 0.0, -2.0)", issues={H: "ScrollRectUnrestricted", V: "ScrollRectUnrestricted"}),
            Step("Wheel(80.0, 80.0, 0.0, -2.0)", offset=(0, 48), issues={H: "ScrollRectUnrestricted", V: "ScrollRectUnrestricted"}),
        ], variant="unrestricted"),
        "SB-04-independent": Case([
            Step(), Step(action(1, "Focus"), focus=V, receipt=(1, "applied")),
            Step("Key(Home)", independent=0, focus=V, changes=(change("Vertical", 0.25, 0, "Keyboard", V),)),
            Step("Key(End)", independent=1, focus=V, changes=(change("Vertical", 0, 1, "Keyboard", V),)),
        ], variant="independent", independent=True),
        "SB-06": Case([
            Step(), Step("Key(Tab)", focus=V),
            Step("Key(ArrowDown)", offset=(0, 30), focus=V, changes=(change("Vertical", 0, 0.1, "Keyboard"),)),
            Step("Key(Home)", focus=V, changes=(change("Vertical", 0.1, 0, "Keyboard"),)),
            Step("Key(End)", offset=(0, 300), focus=V, changes=(change("Vertical", 0, 1, "Keyboard"),)),
            Step("Key(ArrowDown)", offset=(0, 300), focus=V),
            Step(action(2, "SetNumber(50.0)"), offset=(0, 150), focus=V, receipt=(2, "applied"),
                 changes=(change("Vertical", 1, 0.5, "Accessibility"),)),
            Step("Key(ArrowLeft)", offset=(0, 150), focus=H),
        ], variant="navigation"),
    }
    for scene in LEGACY:
        result[f"SB-02-legacy-{scene.rsplit('.', 1)[1]}"] = Case([
            Step(), Step("Wheel(80.0, 80.0, 0.0, -2.0)", offset=(0, 48)),
            Step("Press(80.0, 95.0)", offset=(0, 48)),
            Step("Move(80.0, 75.0)", offset=(0, 68), scroll_capture=20),
            Step("Release(80.0, 75.0)", offset=(0, 68)),
        ], scene=scene, legacy=True)
    for fitted in (False, True):
        edit = "FittedHeight" if fitted else "ContentHeight"
        result[f"SB-03-{'fitted' if fitted else 'rect'}"] = Case([
            Step(), *midpoint(V, 272, 140, (0, 150), (change("Vertical", 0, 0.5, "TrackClick"),)),
            press(272, 140, V, capture=V, offset=(0, 150)),
            Step(edit=f"{edit}(22, 250.0)", offset=(0, 75), height=250, focus=V, cancel=(V, "ReceiverInvalid")),
            release(272, 140, offset=(0, 75), height=250, focus=V, suppressed_release=True),
            release(272, 140, V, offset=(0, 75), height=250, focus=V),
            Step(edit=f"{edit}(22, 80.0)", height=80),
            Step("Wheel(80.0, 80.0, 0.0, -2.0)", height=80),
            Step("Wheel(272.0, 140.0, 0.0, -2.0)", height=80),
            Step("Press(272.0, 140.0)", height=80, pointer=("Press(Left)", V, True)),
            release(272, 140, V, height=80),
            Step(edit=f"{edit}(22, 400.0)"),
        ], variant="fitted" if fitted else None, fitted=fitted)
    for deleted in (False, True):
        reason = "Missing(20)" if deleted else "InactiveHierarchy(20)"
        broken = dict(target_live=False, issues={H: reason, V: reason})
        steps = [
            Step(), *midpoint(V, 272, 140, (0, 150), (change("Vertical", 0, 0.5, "TrackClick"),)),
            press(272, 140, V, capture=V, offset=(0, 150)),
            Step(edit="Delete(20)" if deleted else "Active(20, false)", cancel=(V, "ReceiverInvalid"), **broken),
            Step(action(1, "SetNumber(50.0)"), receipt=(1, "rejected"), **broken),
            release(272, 140, suppressed_release=True, **broken),
            release(272, 140, V, **broken),
        ]
        if not deleted:
            steps.append(Step(edit="Active(20, true)", offset=(0, 150)))
        result[f"SB-05-{'delete' if deleted else 'inactive'}"] = Case(steps, variant="same-name" if deleted else None, replacement=deleted)
    for owner, axis, points in (
        (H, "Horizontal", [(40.1, 172.0), (239.9, 172.0), (240.0, 172.0)]),
        (V, "Vertical", [(272.0, 40.1), (272.0, 239.9), (272.0, 240.0)]),
    ):
        start, end, outside = points
        offset = (300, 0) if owner == H else (0, 300)
        result[f"SB-07-{axis.lower()}-start"] = Case([Step(), press(*start, owner, capture=owner), release(*start, owner, focus=owner)])
        result[f"SB-07-{axis.lower()}-tail"] = Case([Step(), *midpoint(owner, *end, offset, (change(axis, 0, 1, "TrackClick"),))])
        result[f"SB-07-{axis.lower()}-outside"] = Case([Step(), press(*outside, None), release(*outside, consumed=False)])
    result["SB-07-clip"] = Case([
        Step(), press(90, 172, None), release(90, 172, consumed=False),
        *midpoint(H, 140, 172, (150, 0), (change("Horizontal", 0, 0.5, "TrackClick"),)),
    ], variant="clip", clipped=True)
    return result


def replace_once(source, old, new):
    exact(source.count(old), 1, f"shared fixture fragment {old!r}")
    return source.replace(old, new, 1)


def append_records(source, records):
    return replace_once(source, "    ],\n)", records + "\n    ],\n)")


TRANSFORM = "translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),"
TOP_LEFT = "anchor_min: (0.0, 1.0), anchor_max: (0.0, 1.0), pivot: (0.0, 1.0),"
TRACK_H = 'stable_id: 30, name: "Horizontal Scrollbar", tag: "", parent_id: Some(10), sibling_index: 1,'
NAV_V = 'stable_id: 40, name: "Vertical Scrollbar", tag: "", parent_id: Some(10), sibling_index: 2,'


def rect_record(id, name, parent, order, x, y, width, height, extra=""):
    return f"""        (
            stable_id: {id}, name: "{name}", tag: "", parent_id: Some({parent}), sibling_index: {order},
            {TRANSFORM}
            rect_transform: Some(({TOP_LEFT} anchored_position: ({float(x)}, {-float(y)}), size_delta: ({float(width)}, {float(height)}))),
            {extra}
        ),
"""


def nested_records(id, name, x, y, width, height, content_width, content_height):
    scroll = (f"ui_scroll_rect: Some((viewport: Entity({id + 1}), content: Entity({id + 2}), "
              "horizontal: false, vertical: true, movement_type: Clamped, normalized_position: (0.0, 1.0))),")
    return (rect_record(id, name, 10, 4, x, y, width, height, scroll)
            + rect_record(id + 1, "Aux Viewport", id, 0, 0, 0, width, height)
            + rect_record(id + 2, "Aux Content", id + 1, 0, 0, 0, content_width, content_height))


def variant(source, name):
    if name == "mirror":
        return append_records(source,
            rect_record(MIRROR, LABELS[MIRROR], 10, 3, 320, 40, 24, 200,
                        "ui_image: Some(()), ui_scrollbar: Some((axis: Vertical, handle_rect: Entity(43), scroll_rect: Entity(20))),")
            + rect_record(43, "Mirror Handle", MIRROR, 0, 0, 0, 24, 50, "ui_image: Some(()),"))
    if name == "fitted":
        fragment = "size_delta: (400.0, 400.0))),"
        return replace_once(source, fragment, fragment + "\n            layout_element: Some((preferred_height: Some(400.0))),"
                            "\n            content_size_fitter: Some((enabled: true, horizontal_fit: Unconstrained, vertical_fit: PreferredSize)),")
    if name == "unrestricted":
        return replace_once(source, "movement_type: Clamped", "movement_type: Unrestricted")
    if name == "independent":
        return replace_once(source, "handle_rect: Entity(41), scroll_rect: Entity(20)", "handle_rect: Entity(41), scroll_rect: Unassigned")
    if name == "navigation":
        return replace_once(source, NAV_V, NAV_V + "\n            ui_navigation: Some((mode: Explicit, select_on_left: Entity(30))),")
    if name == "same-name":
        return append_records(source, nested_records(50, "ScrollRect", 285, 40, 100, 100, 400, 400))
    if name in ("clip", "nested"):
        if name == "clip":
            parent, position = 70, "(-60.0, -10.0)"
            records = rect_record(70, "Track Clip", 10, 4, 100, 150, 120, 44, "ui_rect_mask_2d: Some(()),")
        else:
            parent, position = 62, "(20.0, -10.0)"
            records = nested_records(60, "Orthogonal ScrollRect", 20, 150, 240, 100, 240, 300)
        source = replace_once(source, TRACK_H, TRACK_H.replace("Some(10)", f"Some({parent})").replace("sibling_index: 1", "sibling_index: 0"))
        return append_records(replace_once(source, "anchored_position: (40.0, -160.0)", f"anchored_position: {position}"), records)
    raise ValueError(f"unknown fixture variant {name}")


def replay_script(case):
    commands = []
    for step in case.steps[1:]:
        host = f"host: [ScrollbarEdit({step.edit})], " if step.edit else ""
        commands.append(f"({host}input: {json.dumps('[Frame([' + step.event + '])]')})")
    return "(frames: [\n" + ",\n".join(commands) + "\n])\n"


def scroll_truth(id, offset, viewport, content, fitted=False):
    overflow = [max(size - visible, 0) for size, visible in zip(content, viewport, strict=True)]
    progress = [pos / travel if travel else 0 for pos, travel in zip(offset, overflow, strict=True)]
    return dict(id=id, offset=list(offset), viewport_size=viewport, content_size=content, overflow=overflow,
                normalized_position=[progress[0], 1 - progress[1]], fitted=fitted)


def truth(case, step):
    primary = scroll_truth(20, step.offset, [100, 100], [400, step.height], case.fitted)
    scrolls = [primary] if step.target_live else []
    if case.nested:
        scrolls.append(scroll_truth(60, (0, step.nested_offset), [240, 100], [240, 300]))
    if case.replacement:
        scrolls.append(scroll_truth(50, (0, 0), [100, 100], [400, 400]))
    bars = []
    for id in ([] if case.legacy else [H, V, *([MIRROR] if case.mirror else [])]):
        axis = int(id != H)
        track = TRACKS[id].copy()
        if case.nested and id == H:
            track[1] -= step.nested_offset
        clipped = [100, 160, 120, 24] if case.clipped and id == H else track
        issue = step.issues.get(id)
        independent = case.independent and id == V
        overflow = primary["overflow"][axis]
        target = 20
        if issue or independent:
            target, overflow, fraction = None, 0, 0.4
            progress = step.independent if independent else 0.25
        else:
            fraction = 100 / primary["content_size"][axis] if overflow else 1
            progress = step.offset[axis] / overflow if overflow else 0
        handle = None
        if not issue:
            handle = track.copy()
            length = fraction * track[axis + 2]
            handle[axis] += progress * (track[axis + 2] - length)
            handle[axis + 2] = length
        bars.append(dict(id=id, axis="Vertical" if axis else "Horizontal", handle=id + 1, target=target,
                         track_rect=track, clipped_track_rect=clipped, handle_rect=handle, progress=progress,
                         size=fraction, overflow=overflow, adjustable=handle is not None and fraction < 1,
                         issue=f"TargetBinding({issue})" if issue else None))
    return bars, scrolls


PIXEL_FIELDS = {"track_rect", "clipped_track_rect", "handle_rect", "offset", "overflow", "viewport_size", "content_size"}
PROGRESS_FIELDS = {"progress", "size", "normalized_position", "old_progress", "new_progress", "percent"}


def compare(actual, expected, where, key=None):
    if expected is None:
        exact(actual, None, where)
    elif isinstance(expected, dict):
        exact(sorted(actual), sorted(expected), f"{where} fields")
        for name, value in expected.items():
            compare(actual[name], value, f"{where}.{name}", name)
    elif isinstance(expected, list):
        exact(len(actual), len(expected), f"{where} length")
        for i, (a, b) in enumerate(zip(actual, expected, strict=True)):
            compare(a, b, f"{where}[{i}]", key)
    elif key in PIXEL_FIELDS:
        near(actual, expected, POSITION, where)
    elif key in PROGRESS_FIELDS:
        near(actual, expected, PROGRESS, where)
    else:
        exact(actual, expected, where)


def check_unchanged(actual, expected, previous, where):
    if previous is None:
        return
    before, before_truth = previous
    resized_axes = set()
    for field in ("scroll_rects", "bars"):
        before_by_id = {row["id"]: row for row in before[field]}
        before_truth_by_id = {row["id"]: row for row in before_truth[field]}
        for row, truth_row in zip(actual[field], expected[field], strict=True):
            old_row = before_by_id.get(row["id"])
            old_truth = before_truth_by_id.get(row["id"])
            if old_row is None or old_truth is None:
                continue
            if field == "scroll_rects":
                for axis in range(2):
                    if any(old_truth[name][axis] != truth_row[name][axis] for name in ("content_size", "viewport_size")):
                        resized_axes.add((row["id"], axis))
                        continue
                    for name in ("offset", "normalized_position"):
                        if old_truth[name][axis] == truth_row[name][axis]:
                            exact(row[name][axis], old_row[name][axis], f"{where}.{row['id']}.{name}[{axis}] unchanged")
            else:
                axis = int(truth_row["axis"] == "Vertical")
                if (truth_row["target"], axis) not in resized_axes and all(old_truth[name] == truth_row[name] for name in ("issue", "target", "progress")):
                    exact(row["progress"], old_row["progress"], f"{where}.{row['id']}.progress unchanged")


def check_frames(report, case):
    exact(report["version"], 1, "report version")
    frames = report["frames"]
    exact(len(frames), len(case.steps), "frame count")
    observed = []
    previous = None
    for i, (frame, step) in enumerate(zip(frames, case.steps, strict=True)):
        where = f"sample {i} ({step.event or step.edit or 'initial'})"
        evidence = frame["evidence"]
        raw = evidence["scrollbar"]
        exact(evidence["viewport"]["target_size"], TARGET_SIZE, f"{where} viewport")
        exact(evidence["viewport"]["dpi"], 1.0, f"{where} DPI")
        bars, scrolls = truth(case, step)
        expected = dict(bars=bars, scroll_rects=scrolls)
        compare(raw["bars"], bars, f"{where} bars")
        compare(raw["scroll_rects"], scrolls, f"{where} ScrollRects")
        check_unchanged(raw, expected, previous, where)
        previous = raw, expected
        exact(raw["scrollbar_capture"], step.capture, f"{where} Scrollbar capture")
        exact(raw["scroll_capture"], step.scroll_capture, f"{where} ScrollRect capture")
        compare(raw["changes"], list(step.changes), f"{where} change ledger")
        exact(len(raw["cancels"]), int(step.cancel is not None), f"{where} cancel count")
        if step.cancel:
            owner, reason = step.cancel
            compare(raw["cancels"][0], dict(pointer=0, action="Cancel", hit=None, receiver=owner, capture=owner,
                                           consumed=True, clicked=False, reason=reason), f"{where} cancel")
        pointer_frame = step.event.startswith(("Press(", "Move(", "Release("))
        exact(len(raw["pointers"]), int(pointer_frame), f"{where} routed pointer count")
        if pointer_frame:
            pointer = raw["pointers"][0]
            exact(sorted(pointer), ["action", "capture", "clicked", "consumed", "hit", "pointer", "reason", "receiver"],
                  f"{where} pointer fields")
            exact(pointer["pointer"], 0, f"{where} pointer id")
            exact(pointer["clicked"], False, f"{where} pointer click")
            exact(pointer["reason"], None, f"{where} routed cancel reason")
            action_name = {"Press": "Press(Left)", "Move": "Move", "Release": "Release(Left)"}[step.event.split("(", 1)[0]]
            if step.pointer:
                action_name, hit, consumed = step.pointer
                exact(pointer["hit"], hit, f"{where} hit")
                exact(pointer["consumed"], consumed, f"{where} consumed")
            exact(pointer["action"], action_name, f"{where} routed action")
            last_step = case.steps[i - 1]
            capture = step.capture or step.scroll_capture or last_step.capture or last_step.scroll_capture
            exact(pointer["capture"], capture, f"{where} routed capture")
            if capture or step.suppressed_release:
                exact(pointer["receiver"], capture, f"{where} receiver")
        compare(frame["events"], dict(clicks=0, slider_value_changes=0, toggle_value_changes=0,
                                      text_value_changes=0, text_submits=0), f"{where} callbacks")
        exact(evidence["callbacks"], [], f"{where} callback trace")
        receipts = []
        if step.receipt:
            request, status = step.receipt
            if status == "applied":
                receipts = [dict(request_id=request, outcome={"kind": "queued"}),
                            dict(request_id=request, outcome={"kind": "dispatched", "status": "applied"})]
            else:
                receipts = [dict(request_id=request, outcome={"kind": "rejected", "status": "unsupported"})]
        compare(frame["receipts"], receipts, f"{where} a11y receipts")

        nodes = {node["label"]: node for node in frame["nodes"]}
        exact(len(frame["nodes"]), len(bars), f"{where} semantic node count")
        exact(sorted(nodes), sorted(LABELS[bar["id"]] for bar in bars), f"{where} semantic bar labels")
        semantic = []
        for bar in bars:
            label = LABELS[bar["id"]]
            node = nodes[label]
            exact(node["role"], "ScrollBar", f"{where} {label} role")
            exact(node["disabled"], not bar["adjustable"], f"{where} {label} disabled")
            exact(node["read_only"], not bar["adjustable"], f"{where} {label} read-only")
            exact(node["actions"], ["Focus", "Increment", "Decrement", "SetValue"] if bar["adjustable"] else [], f"{where} {label} actions")
            vector(node["bounds"], bar["clipped_track_rect"], POSITION, f"{where} {label} bounds")
            percent = node["range"]["value"] / 100
            near(percent, bar["progress"], PROGRESS, f"{where} {label} semantic progress")
            if step.event == "Key(ArrowDown)" and bar["id"] == V and bar["progress"] == 0.1:
                exact(node["value"], "10%", f"{where} spoken percentage")
            semantic.append(dict(id=bar["id"], track_rect=node["bounds"], percent=percent))
        expected_focus = nodes[LABELS[step.focus]]["id"] if step.focus is not None else None
        exact(frame["focus"], expected_focus, f"{where} focus")
        observed.append(dict(**raw, semantic=semantic, focus=step.focus, events=frame["events"], receipts=frame["receipts"]))
    return observed


def compare_hosts(editor, player, case, name):
    compare(player, editor, f"{name} cross-host")
    bars, scrolls = truth(case, case.steps[0])
    initial = dict(bars=bars, scroll_rects=scrolls)
    # Both hosts keep unchanged axes exact against their own previous sample in check_frames.
    check_unchanged(player[0], initial, (editor[0], initial), f"{name} cross-host initial sample")


def validate_authoring(data, output):
    exact(data["inspector_px"], 200.0, "authoring Inspector width")
    exact(data["exit_code"], 0, "authoring exit")
    exact(data["failed"], 0, "authoring failures")
    expected_cases = {
        "SB-05 delete, Missing, repair and archive", "SB-07 Create and template axis", "SB-07 Add Component",
        "SB-07 200 px Inspector, rebind and clear",
    }
    passed = {case["case"]: case["steps"] for case in data["cases"] if case["passed"] is True}
    if missing := expected_cases - passed.keys():
        raise ValueError(f"authoring checks missing: {sorted(missing)}")
    names = set()
    for case in expected_cases:
        for step in passed[case]:
            if step["step"] == "offscreen frame":
                path = output / step["data"]["file"]
                if not path.is_file() or path.stat().st_size == 0:
                    raise ValueError(f"offscreen frame missing: {path}")
                names.add(path.name)
    exact(sorted(names), ["inspector-200-bound.png", "inspector-200-missing.png", "inspector-200-rebound.png"], "authoring captures")
    return sorted(expected_cases)


def native(argv, cwd, log, report):
    row = dict(argv=[str(part) for part in argv], cwd=str(cwd), log=str(log), report=str(report), exit_code=None)
    try:
        with log.open("wb") as stream:
            process = subprocess.run(argv, cwd=cwd, stdout=stream, stderr=subprocess.STDOUT, timeout=90,
                                     creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        row["exit_code"] = process.returncode
        exact(process.returncode, 0, f"native exit, see {log.name}")
        row["report_sha256"] = digest(report)
    except (ValueError, OSError, subprocess.TimeoutExpired) as error:
        row.update(verdict="fail", failure=str(error))
    if log.is_file():
        row["log_sha256"] = digest(log)
    return row


def binaries(args):
    if args.candidate:
        manifest = json.loads(args.candidate.read_bytes())
        roles = {}
        for role in ROLES:
            artifact = manifest["artifacts"][f"me-{role}"]
            path = Path(artifact["path"])
            if not path.is_absolute():
                path = args.candidate.parent / path
            path = path.resolve()
            exact(digest(path), artifact["sha256"], f"{role} executable hash")
            roles[role] = path
        for path, expected in manifest.get("fixtures", {}).items():
            path = Path(path)
            exact(digest(path if path.is_absolute() else ROOT / path), expected, f"fixture hash {path}")
        commit = manifest["source"]["commit"]
    else:
        roles, commit = {"editor": args.editor, "player": args.player}, args.commit
    if len(commit) != 40 or any(char not in "0123456789abcdef" for char in commit):
        raise ValueError("candidate commit must be a full Git SHA-1")
    return roles, commit


def run(args, receipt):
    roles, receipt["commit"] = binaries(args)
    if args.candidate:
        receipt.update(candidate=str(args.candidate), candidate_sha256=digest(args.candidate))
    receipt["binaries"] = {role: dict(path=str(path), sha256=digest(path)) for role, path in roles.items()}
    selected = {name: case for name, case in cases().items() if not args.case or name.startswith(tuple(args.case))}
    if not selected:
        raise ValueError("no cases match --case")
    project = args.output / "project"
    fixture_paths = ["meproject.ron", SCENE, *LEGACY, *(path + ".meta" for path in (SCENE, *LEGACY))]
    receipt["fixtures"] = {}
    for relative in fixture_paths:
        path = project / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(FIXTURE / relative, path)
        receipt["fixtures"][relative] = digest(path)
    receipt["legacy_source_commit"] = "8bd5bfafc1beea0fc600f1125ea9a107eb58d207"
    source = (project / SCENE).read_text(encoding="utf-8")
    checks = receipt["checks"]
    for name, case in selected.items():
        scene = case.scene
        if case.variant:
            scene = f"assets/scenes/{name}.mscene.ron"
            (project / scene).write_text(variant(source, case.variant), encoding="utf-8")
        script = args.output / f"{name}.ron"
        script.write_text(replay_script(case), encoding="utf-8")
        observed = {}
        for role, binary in roles.items():
            log = args.output / f"{name}-{role}.log"
            report = log.with_suffix(".json")
            scene_args = ["--mscene", scene, "--canvas-screen-reader-render-scale", "1"] if role == "editor" else ["--project", ".", "--scene", scene]
            row = native([binary, "--nographics", *scene_args, "--width", str(TARGET_SIZE[0]), "--height", str(TARGET_SIZE[1]),
                          "--canvas-screen-reader-script", script, "--canvas-screen-reader-report", report,
                          "--canvas-screen-reader-evidence"], project, log, report)
            row.update(case=name, role=role, scene_sha256=digest(project / scene), input_sha256=digest(script))
            if "failure" not in row:
                try:
                    data = json.loads(report.read_bytes())
                    if data["frames"]:
                        row["viewport"] = data["frames"][0]["evidence"]["viewport"]
                    observed[role] = check_frames(data, case)
                    row.update(samples=len(observed[role]), verdict="pass")
                except (ValueError, KeyError, TypeError, OSError) as error:
                    row.update(verdict="fail", failure=str(error))
            checks.append(row)
            print(name, role, row["verdict"], row.get("failure", ""), flush=True)
        pair = dict(case=name, role="cross-host", verdict="fail")
        try:
            compare_hosts(observed["editor"], observed["player"], case, name)
            pair["verdict"] = "pass"
        except (KeyError, ValueError, TypeError) as error:
            pair["failure"] = f"both hosts must pass and agree: {error}"
            print(name, pair["failure"], flush=True)
        checks.append(pair)
    if any(name.startswith(("SB-05", "SB-07")) for name in selected):
        authoring = args.output / "authoring"
        report = authoring / "scrollbar-authoring.json"
        row = native([roles["editor"], "--nographics", "--verify-canvas-scrollbar-authoring", authoring],
                     ROOT, args.output / "authoring.log", report)
        row.update(case="SB-05/SB-07-authoring", role="editor")
        if "failure" not in row:
            try:
                row.update(covered=validate_authoring(json.loads(report.read_bytes()), authoring), verdict="pass")
            except (OSError, ValueError, KeyError, TypeError) as error:
                row.update(verdict="fail", failure=str(error))
        checks.append(row)
        print(row["case"], row["role"], row["verdict"], row.get("failure", ""), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", type=Path, help="frozen candidate manifest from the build queue")
    parser.add_argument("--editor", type=Path)
    parser.add_argument("--player", type=Path)
    parser.add_argument("--commit", help="full source commit for the supplied executables")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--case", action="append", help="run cases with this prefix")
    args = parser.parse_args()
    if (args.candidate and any((args.editor, args.player, args.commit))) or (not args.candidate and not all((args.editor, args.player, args.commit))):
        parser.error("supply --candidate or all of --editor, --player and --commit")
    for key in ("editor", "player", "candidate", "output"):
        if path := getattr(args, key):
            setattr(args, key, path.resolve())
    if args.output == FIXTURE.resolve() or FIXTURE.resolve() in args.output.parents:
        parser.error("--output must be outside the tracked fixture")
    if args.output.exists() and (not args.output.is_dir() or any(args.output.iterdir())):
        parser.error("--output must be a new or empty directory")
    args.output.mkdir(parents=True, exist_ok=True)
    receipt = dict(driver_sha256=digest(Path(__file__)), coordinate_tolerance_px=POSITION, progress_tolerance=PROGRESS, checks=[])
    try:
        run(args, receipt)
    except (ValueError, TypeError, KeyError, OSError) as error:
        receipt["failure"] = str(error)
        print(f"Scrollbar replay setup failed: {error}", flush=True)
    receipt["exit_code"] = int("failure" in receipt or not receipt["checks"] or any(row["verdict"] != "pass" for row in receipt["checks"]))
    path = args.output / "receipt.json"
    path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    print(f"Scrollbar replay exit={receipt['exit_code']} SHA-256={digest(path)} {path}")
    return receipt["exit_code"]


if __name__ == "__main__":
    raise SystemExit(main())

"""Replay Canvas TO-01 through TO-08 against a frozen native Release pair."""

import argparse
from dataclasses import dataclass
from hashlib import file_digest
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys
from uuid import NAMESPACE_URL, uuid4, uuid5


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "tmp/docs-artifacts"
SPRITES = ROOT / "assets/canvas-text-inline-sprites"
FONTS = ROOT / "assets/canvas-font-assets"
SCENE = "assets/scenes/InlineLink.mscene.ron"
CASES = tuple(f"TO-{number:02}" for number in range(1, 9))
# Per requirement: host/size matrix rows + comparisons + standalone specialists.
EXPECTED_RESULTS = dict(zip(CASES, (26, 6, 18, 18, 6, 24, 6, 7), strict=True))
SIZES = ((320, 180), (640, 360))
ROLES = ("editor", "player")
ORIGINAL = "<link=reward>中<sprite=coin>A</link>"
CLAIM = 'A<link="claim">中<sprite=coin>B</link><link="extra">C</link>'
BACKGROUND = [20, 24, 32, 255]
WHITE = [255, 255, 255, 255]
COIN = [0, 224, 255, 255]
CREATE_NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)
EVIDENCE_ERRORS = (OSError, ValueError, KeyError, TypeError, IndexError, StopIteration)


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def read_json(path):
    return json.loads(path.read_bytes())


def long_path(path):
    value = str(path)
    if os.name != "nt" or value.startswith("\\\\?\\"):
        return path
    return Path("\\\\?\\UNC\\" + value[2:] if value.startswith("\\\\") else "\\\\?\\" + value)


def sha256(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def reference(path):
    return {"path": str(path), "sha256": sha256(path)}


def case_id(name):
    return f"TO-{name[2:4]}"


def text_replace(text, old, new, count=1):
    require(text.count(old) >= count, f"fixture no longer contains {old!r}")
    return text.replace(old, new, count)


def prepare_fonts(project):
    from fontTools.pens.ttGlyphPen import TTGlyphPen
    from fontTools.ttLib import TTFont

    def glyph(boxes, units):
        pen = TTGlyphPen(None)
        for box in boxes:
            left, bottom, right, top = (round(value * units / 20) for value in box)
            pen.moveTo((left, bottom))
            pen.lineTo((left, top))
            pen.lineTo((right, top))
            pen.lineTo((right, bottom))
            pen.closePath()
        return pen.glyph()

    for relative in ("ProjectSettings/FontSettings.ron", "assets/Fonts/MeTestLatin.ttf", "assets/Fonts/MeTestLatin.ttf.meta",
                     "assets/Fonts/MeTestCjk.ttf", "assets/Fonts/MeTestCjk.ttf.meta"):
        dest = project / relative
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(FONTS / relative, dest)

    latin = project / "assets/Fonts/MeTestLatin.ttf"
    with TTFont(latin, recalcTimestamp=False) as font:
        units = font["head"].unitsPerEm
        cmap = font.getBestCmap()
        order = list(font.getGlyphOrder())
        for name, advance, bearing, boxes in (
            ("qaEllipsis", 10, 1, [(1, 0, 3, 2), (4, 0, 6, 2), (7, 0, 9, 2)]),
            ("qaCombiningAcute", 0, -6, [(-6, 14, -4, 16)]),
        ):
            font["glyf"][name] = glyph(boxes, units)
            font["hmtx"][name] = (round(advance * units / 20), round(bearing * units / 20))
            order.append(name)
        font.setGlyphOrder(order)
        for table in font["cmap"].tables:
            if not table.isUnicode():
                continue
            table.cmap.update({code: cmap[ord("A")] for code in range(0x05D0, 0x05D7)})
            table.cmap.update({0x2026: "qaEllipsis", 0x0301: "qaCombiningAcute"})
            if table.format in (12, 13):
                table.cmap.update({code: cmap[ord("A")] for code in (0x1F469, 0x1F4BB, 0x1F1E8, 0x1F1F3)})
        font.save(latin)

    # Keep the 20 px advance and use the flat raster region from the QA TO-02 fixture.
    cjk = project / "assets/Fonts/MeTestCjk.ttf"
    with TTFont(cjk, recalcTimestamp=False) as font:
        units = font["head"].unitsPerEm
        char = font.getBestCmap()[ord("中")]
        font["glyf"][char] = glyph([(1, 1, 19, 14)], units)
        font["hmtx"][char] = (units, round(units / 20))
        font.save(cjk)


def quote(value):
    return json.dumps(value, ensure_ascii=False)


@dataclass(frozen=True)
class Frame:
    name: str
    ron: str
    capture: bool


@dataclass(frozen=True)
class Replay:
    name: str
    project: Path
    scene: str
    script: Path
    frames: tuple[Frame, ...]


def step(name, mode=None, width=None, height=24, points=(), events=None, before=(), local=False, capture=False):
    operations = list(before)
    if mode:
        operations.append(f'Mode("ProbeText", {mode})')
    if width is not None:
        operations.append(f'Size("ProbeText", {float(width)}, {float(height)})')
    fields = [f"id: {quote(name)}", 'texts: ["ProbeText"]', 'semantics: ["ProbeButton"]']
    if operations:
        fields.append(f"before: [{', '.join(operations)}]")
    if events:
        fields.append(f"input: {quote(events)}")
    if local:
        fields.append('input_local: Some("ProbeText")')
    if points:
        space = 'Local("ProbeText", ' if local else "Logical("
        probes = [f"(id: {quote(key)}, at: {space}{float(x)}, {float(y)}))" for key, x, y in points]
        fields.append(f"points: [{', '.join(probes)}]")
    if capture:
        fields.append("capture: true")
    return Frame(name, f"({', '.join(fields)})", capture)


def gestures(*points):
    return "[" + ", ".join(f"{action}({x},{y})" for x, y in points for action in ("Press", "Release")) + "]"


def save_replay(folder, name, project, scene, frames):
    script = folder / f"{name}.ron"
    script.write_text("CanvasTextOverflowReplay(frames: [\n" + ",\n".join(frame.ron for frame in frames) + "\n])\n", encoding="utf-8")
    return Replay(name, project, scene, script, tuple(frames))


def prepare_matrix(folder, selected):
    project = folder / "p"
    for name in ("meproject.ron", SCENE, SCENE + ".meta"):
        target = project / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(SPRITES / name, target)
    shutil.copytree(SPRITES / "assets/Sprites", project / "assets/Sprites")
    prepare_fonts(project)
    template = (project / SCENE).read_text(encoding="utf-8")
    meta = (project / (SCENE + ".meta")).read_text(encoding="utf-8")
    plan = []

    def add(name, source, frames, align="Left", wrap=False, projected=None, legacy=False):
        if case_id(name) not in selected:
            return
        scene = template
        if legacy:
            scene = text_replace(scene, "            ui_text_links:", "            ui_text_overflow: Some(Legacy),\n            ui_text_links:")
        else:
            scene = text_replace(scene, "ConstantPixelSize, scale_factor: 1.0", "ScaleWithScreenSize, reference_resolution: (320.0, 180.0)")
            scene = text_replace(scene, quote(ORIGINAL), quote(source))
            scene = text_replace(scene, "h_align: Left, v_align: Top, wrap: true", f"h_align: {align}, v_align: Top, wrap: {str(wrap).lower()}")
            scene = re.sub(r"(normal_color|hovered_color|pressed_color): \([^)]*\)", r"\1: (1.0, 1.0, 1.0, 1.0)", scene)
        if projected:
            for old, new in (
                ("rotation: (0.0, 0.0, 0.0, 1.0)", "rotation: (0.0, 0.0, 0.04997917, 0.99875027)"),
                ("size_delta: (0.0, 0.0)", "size_delta: (320.0, 180.0)"),
                ("render_mode: ScreenSpaceOverlay, pixel_perfect: true", f"render_mode: {projected}, pixel_perfect: false, camera_binding: Entity(1), world_pixels_per_unit: 18.0"),
                ("size_delta: (36.0, 72.0)", "rotation_degrees: 6.0, size_delta: (36.0, 72.0)"),
                ("ui_rect_mask_2d: Some(()),", 'ui_image: Some((sprite_path: "assets/Sprites/Geometry.png", sprite_slice_id: 1, raycast_target: false)), ui_mask: Some((show_mask_graphic: false)),'),
            ):
                scene = text_replace(scene, old, new)
        relative = f"assets/scenes/{name}.mscene.ron"
        (project / relative).write_text(scene, encoding="utf-8")
        guid = ", ".join(map(str, uuid5(NAMESPACE_URL, f"canvas-overflow/{name}").bytes))
        (project / (relative + ".meta")).write_text(re.sub(r"guid: \(\([^)]*\)\)", f"guid: (({guid}))", meta), encoding="utf-8")
        plan.append(save_replay(folder, name, project, relative, frames))

    legacy = [step("legacy", events=gestures((5, 12)), local=True, capture=True)]
    if "TO-01" in selected:
        plan.append(save_replay(folder, "to01-legacy33", project, SCENE, legacy))
        add("to01-explicit", ORIGINAL, legacy, legacy=True)

    add("to02", "A中B", [
        step("clip", "Clip", 25, points=[("inside", 64, 50), ("outside", 65, 50)], capture=True),
        step("ellipsis", "Ellipsis", 25, points=[("marker-edge", 51, 57), ("marker-dot", 51.5, 57), ("clipped", 64, 50)], capture=True),
        step("restore", "Ellipsis", 40, points=[("restored", 72, 50)], capture=True),
    ])
    add("to03-accent", "Ae\u0301中", [step("width29", "Ellipsis", 29), step("width30", "Ellipsis", 30)])
    for name, cluster in (("zwj", "👩‍💻"), ("flag", "🇨🇳")):
        add(f"to03-{name}", cluster + "AB", [step("under", "Ellipsis", 29), step("over", "Ellipsis", 31)])
    add("to04-rtl", "אבגד", [step("pure", "Ellipsis", 30, capture=True)], align="Right")
    add("to04-bidi", "אב12גד", [step("bidi", "Ellipsis", 50, capture=True)], align="Right")
    add("to04-mixed", 'אב<link="mixed">ג1</link>2דהוז', [
        step("fragments", "Ellipsis", 80, points=[("first", 75, 52), ("gap", 85, 52), ("second", 95, 52)],
             events=gestures((75, 52), (85, 52), (95, 52)), capture=True),
    ], align="Right")

    coin_restore = 'Sprite("ProbeText", "coin", (guid: Some(((95, 203, 70, 151, 227, 212, 86, 173, 168, 31, 36, 185, 14, 123, 233, 54))), path: "assets/Sprites/Geometry.png", slice_id: 1))'
    add("to05", CLAIM, [
        step("w48", "Ellipsis", 48, points=[("claim", 55, 52), ("marker", 75, 52)], events=gestures((55, 52), (75, 52)), capture=True),
        step("w56", "Ellipsis", 56, points=[("edge", 71, 47), ("hole", 77, 52)], events=gestures((77, 52)), capture=True),
        step("missing", points=[("hole", 77, 52)], events=gestures((77, 52)), capture=True,
             before=['Sprite("ProbeText", "coin", (path: "assets/Missing.png"))']),
        step("restored", points=[("edge", 71, 47), ("hole", 77, 52)], events=gestures((77, 52)), before=[coin_restore], capture=True),
    ])
    add("to06-lines", 'A中\n<link="line">B</link>\nC', [
        step("h48", "Ellipsis", 40, 48), step("h47", "Ellipsis", 40, 47), step("h23", "Ellipsis", 40, 23),
        step("narrow", "Ellipsis", 9), step("clip", "Clip", 40, 30, points=[("inside", 45, 69), ("outside", 45, 70)],
                                          events=gestures((45, 69), (45, 70))),
    ])
    add("to06-wrap", "A中<sprite=coin>B", [step("wrap45", "Ellipsis", 45)], wrap=True)
    for mode in ("ScreenSpaceCamera", "WorldSpace"):
        add(f"to06-{mode}", "A中\n<link=b>B</link>\nC", [
            step("projected-clip", "Clip", 40, 30, points=[("inside", 5.5, 29), ("outside", 5.5, 33)],
                 events=gestures((5.5, 29), (5.5, 33)), local=True, capture=True),
        ], projected=mode)
    coin_probes = [("coin-edge", 71, 47), ("coin-hole", 77, 52)]
    add("to07", CLAIM, [
        step("TO-07-press", "Ellipsis", 56, points=coin_probes, events="[Press(77,52)]", capture=True),
        step("TO-07-shrink", width=18, points=[coin_probes[1]], capture=True),
        step("TO-07-restore", width=66, points=coin_probes, capture=True),
        step("TO-07-old-release", events="[Release(77,52)]", capture=True),
        step("TO-07-extra-click", points=[("extra", 101, 52)], events=gestures((101, 52)), capture=True),
    ])
    return plan


def text(frame):
    return frame["texts"][0]


def box(item, scale):
    x, y = zip(*item["target_quad"])
    return [min(x) / scale, min(y) / scale, (max(x) - min(x)) / scale, (max(y) - min(y)) / scale]


def near(actual, expected, tolerance=0.01):
    return actual is not None and len(actual) == len(expected) and all(abs(a - b) <= tolerance for a, b in zip(actual, expected))


def lines(frame):
    visible = text(frame)["visible"]
    return visible["lines"] if visible else []


def marker(frame, index, scale):
    rows = lines(frame)
    return box(rows[index]["marker"]["box"], scale) if len(rows) > index and rows[index]["marker"] else None


def strings(frame, visual=False):
    data = (text(frame)["parsed_text"] or text(frame)["logical_semantic_text"]).encode()
    order = (lambda atom: box(atom["box"], 1)[0]) if visual else (lambda atom: atom["source_bytes"][0])
    return ["".join(data[start:end].decode() for start, end in
                    [atom["source_bytes"] for atom in sorted(row["atoms"], key=order) if atom["kind"] == "text"])
            for row in lines(frame)]


def events(frame, key):
    return [event[key] for event in frame["events"] if event[key] is not None]


def clicks(frame):
    return [(event["link_id"], event["count"]) for event in events(frame, "link_click")]


def name(frame):
    return frame["semantics"]["ProbeButton"]["name"]


def point(frame, key):
    return next(probe for probe in frame["points"] if probe["id"] == key)


def color(frame, key, expected):
    return near(point(frame, key)["rgba"], expected, 1)


def link(frame, key):
    hit = point(frame, key)["link_hit"]
    return hit["link_id"] if hit else None


def check_to02(frames, scale, report, row, check, probes):
    from PIL import Image

    clip, ellipsis, restore = frames
    check(clip["texts"][0]["visible"]["intrinsic_size"][0] == 40 and marker(clip, 0, scale) is None, "Clip 整形宽或标记")
    check(strings(ellipsis) == ["A"] and near(marker(ellipsis, 0, scale), [50, 40, 10, 24]), "Ellipsis 前缀或标记盒")
    check(marker(restore, 0, scale) is None and strings(restore) == ["A中B"], "宽度恢复")
    check(all(name(frame) == "A中B" for frame in frames), "完整语义")
    measured = row["fixed_probes"] = []
    for frame in frames:
        with Image.open(report.parent / frame["png"]) as image:
            rgba = image.convert("RGBA")
            for key, (logical, expected) in probes[frame["id"]].items():
                sample = point(frame, key)
                pixel = [int(value * scale) for value in logical]
                actual = list(rgba.getpixel(tuple(pixel)))
                delta = max(abs(a - b) for a, b in zip(actual, expected, strict=True))
                measured.append(dict(frame=frame["id"], id=key, pixel=pixel, rgba=actual, expected=expected, delta_lsb=delta))
                label = f'{frame["id"]}/{key} {pixel}'
                check(sample["pixel"] == pixel, f'{label}: 原生读点为 {sample["pixel"]}')
                check(sample["rgba"] == actual, f'{label}: 原生 RGBA {sample["rgba"]} 与抓帧 {actual} 不一致')
                check(sample["link_hit"] is None, f'{label}: 出现链接命中 {sample["link_hit"]}')
                check(delta <= 1, f"{label}: 抓帧 {actual} 与预期 {expected} 相差 {delta} LSB")
            if frame is restore:
                pixel = [int(74 * scale), int(49 * scale)]
                actual = list(rgba.getpixel(tuple(pixel)))
                delta = max(abs(a - b) for a, b in zip(actual, WHITE, strict=True))
                measured.append(dict(frame=frame["id"], id="restored-B-ink", pixel=pixel, rgba=actual, expected=WHITE, delta_lsb=delta))
                check(delta <= 1, f"恢复后的 B {pixel}: {actual}")


def assert_frames(case, frames, scale, report, row, probes):
    def check(condition, detail):
        if not condition:
            row["failures"].append(detail)

    first = frames[0]
    if case.startswith("to01-"):
        check(text(first)["mode"] == "Legacy", "旧场景 Legacy 模式")
    elif case == "to02":
        check_to02(frames, scale, report, row, check, probes)
    elif case == "to03-accent":
        check(list(map(strings, frames)) == [["A"], ["Ae\u0301"]], "组合字素原子性")
        check(all(name(frame) == "Ae\u0301中" for frame in frames), "组合字素语义")
    elif case.startswith("to03-"):
        cluster = "👩‍💻" if case.endswith("zwj") else "🇨🇳"
        check(list(map(strings, frames)) in ([[""], [cluster]], [[], [cluster]]), "扩展字素原子性")
        check(all(name(frame) == cluster + "AB" for frame in frames), "扩展字素语义")
    elif case == "to04-rtl":
        atoms = [box(atom["box"], scale) for atom in lines(first)[0]["atoms"]]
        check(strings(first, True) == ["בא"] and near(marker(first, 0, scale), [40, 40, 10, 24]), "纯 RTL 物理次序或标记")
        check(len(atoms) == 2 and all(near(a, b) for a, b in zip(atoms, [[50, 40, 10, 24], [60, 40, 10, 24]])), "RTL 推进盒")
        check(name(first) == "אבגד", "纯 RTL 源逻辑名")
    elif case == "to04-bidi":
        check(strings(first, True) == ["12בא"] and marker(first, 0, scale) is not None, "双向数字物理次序")
        check(name(first) == "אב12גד", "双向源逻辑名")
    elif case == "to04-mixed":
        check(strings(first, True) == ["הד12גבא"] and marker(first, 0, scale) is not None, "混排物理次序")
        boxes = sorted(box(item["box"], scale) for item in text(first)["links"])
        check(len(boxes) == 2 and all(near(a, b) for a, b in zip(boxes, [[70, 40, 10, 24], [90, 40, 10, 24]])), "混排分片盒")
        check([link(first, key) for key in ("first", "gap", "second")] == ["mixed", None, "mixed"], "分片或段间命中")
        check(clicks(first) == [("mixed", 1), ("mixed", 2)] and not events(first, "button_click"), "两次分片派发与段间零点击")
        check(name(first) == "אבג12דהוז", "混排源逻辑名")
    elif case == "to05":
        small, large, missing, restored = frames
        check(strings(small) == ["A中"] and near(marker(small, 0, scale), [70, 40, 10, 24]), "48 px 标记")
        for frame, width in ((small, 20), (large, 36), (missing, 36), (restored, 36)):
            fragments = text(frame)["links"]
            check(len(fragments) == 1 and fragments[0]["link_id"] == "claim" and near(box(fragments[0]["box"], scale), [50, 40, width, 24]), f'{frame["id"]}: claim 分片')
        check(link(small, "claim") == "claim" and link(small, "marker") is None and not events(small, "button_click"), "标记处零点击")
        for frame, state in ((large, "ready"), (missing, "missing"), (restored, "ready")):
            sprites = text(frame)["sprites"]
            check(len(sprites) == 1 and sprites[0]["state"] == state and near(box(sprites[0]["box"], scale), [70, 46, 16, 12]), f'{frame["id"]}: 精灵状态或盒')
            check(link(frame, "hole") == "claim", f'{frame["id"]}: 透明孔命中')
        check(color(large, "edge", COIN) and color(large, "hole", BACKGROUND) and color(restored, "edge", COIN), "精灵边缘或透明孔颜色")
        check(all(clicks(frame) == [("claim", count)] and name(frame) == "A中金币BC"
                  for count, frame in enumerate(frames, 1)), "claim 派发或完整语义")
    elif case == "to06-lines":
        high, low, short, narrow, clip = frames
        check(strings(high) == ["A中", "B"] and near(marker(high, 1, scale), [50, 64, 10, 24]), "48 px 两行标记")
        check(strings(low) == ["A中"] and marker(low, 0, scale) is not None, "47 px 整行阈值")
        check(not any(line["atoms"] or line["marker"] for frame in (short, narrow) for line in lines(frame)), "高或宽不足时零可见项目")
        check(clicks(clip) == [("line", 1)] and link(clip, "inside") == "line" and link(clip, "outside") is None, "纵向半开裁切命中")
        check(color(clip, "inside", WHITE) and color(clip, "outside", BACKGROUND), "纵向半开裁切像素")
    elif case == "to06-wrap":
        check(strings(first) == ["A中"] and marker(first, 0, scale) is not None and not text(first)["sprites"], "软折行末行与隐藏精灵")
    elif case.startswith("to06-"):
        check(text(first)["render_mode"] == case[5:] and text(first)["mask_depth"] > 0, "旋转画布或祖先 Mask")
        check(clicks(first) == [("b", 1)] and link(first, "inside") == "b" and link(first, "outside") is None, "投影裁切命中")
        check(not color(first, "inside", BACKGROUND) and color(first, "outside", BACKGROUND), "投影裁切像素")
    elif case == "to07":
        press, shrink, restore, release, extra = frames
        check(link(press, "coin-hole") == "claim" and color(press, "coin-edge", COIN), "按下帧精灵与命中")
        cancel = [(event["link_id"], event["reason"]) for event in events(shrink, "link_cancel")]
        check(not text(shrink)["links"] and cancel == [("claim", "ClippedOrMovedOut")] and color(shrink, "coin-hole", BACKGROUND), "收缩帧零分片与单次取消")
        check(marker(restore, 0, scale) is None and color(restore, "coin-edge", COIN) and text(restore)["sprites"][0]["state"] == "ready", "恢复帧精灵与标记")
        check(all(name(frame) == "A中金币BC" for frame in frames), "各步完整语义")
        check(not clicks(release) and not events(release, "button_click") and clicks(extra) == [("extra", 1)] and not events(extra, "button_click"), "旧释放零点击与新手势单次派发")
    elif case == "to08":
        check(text(first)["mode"] == "Ellipsis" and clicks(first) == [("reward", 1)], "重开模式与链点击")
        check(name(first) == "中金币A", "重开语义")


def capture_delta(first, second, size):
    from PIL import Image, ImageChops

    with Image.open(first) as left, Image.open(second) as right:
        require(left.size == right.size == tuple(size), "RGBA 抓图尺寸错误")
        return max(upper for _, upper in ImageChops.difference(left.convert("RGBA"), right.convert("RGBA")).getextrema())


def geometry(frame):
    result = []
    for label in frame["texts"]:
        visible = label["visible"]
        rows = [] if not visible else [
            (line["box"]["target_quad"], line["baseline_target"],
             line["marker"]["box"]["target_quad"] if line["marker"] else None,
             [(atom["kind"], atom["source_bytes"], atom["box"]["target_quad"]) for atom in line["atoms"]])
            for line in visible["lines"]
        ]
        result.append((label["mode"], label["target_rect"], rows,
                       [(item["link_id"], item["span"], item["box"]["target_quad"]) for item in label["links"]],
                       [(item["key"], item["state"], item["box"]["target_quad"]) for item in label["sprites"]]))
    return result


def same_geometry(left, right, scale):
    if isinstance(left, (list, tuple)) and isinstance(right, (list, tuple)):
        return len(left) == len(right) and all(same_geometry(a, b, scale) for a, b in zip(left, right))
    if type(left) in (float, int) and type(right) in (float, int):
        return abs(left - right) / scale <= 0.01
    return left == right


def compare_frames(left, right, size, legacy):
    left_report, left_frames = left
    right_report, right_frames = right
    comparisons = []
    for first, second in zip(left_frames, right_frames, strict=True):
        require(first["id"] == second["id"], "对账帧 ID 不一致")
        delta = None
        if first["png"] and second["png"]:
            delta = capture_delta(left_report.parent / first["png"], right_report.parent / second["png"], size)
        matching = {
            "capture": bool(first["png"]) == bool(second["png"]) and delta in (0, None),
            "pixels_and_hits": [(p["id"], p["pixel"], p["rgba"], p["link_hit"]) for p in first["points"]]
                               == [(p["id"], p["pixel"], p["rgba"], p["link_hit"]) for p in second["points"]],
            "geometry": same_geometry(geometry(first), geometry(second), size[0] / 320),
            "semantics": first["semantics"] == second["semantics"],
            "events": all(events(first, key) == events(second, key) for key in ("link_click", "link_cancel", "button_click")),
        }
        if legacy:
            matching["legacy_fields"] = all(first[key] == second[key] for key in ("texts", "points", "semantics", "events"))
        comparisons.append(dict(frame=first["id"], max_channel_delta=delta, match=matching))
    return comparisons


def shell_command(argv):
    # PowerShell quoting also preserves paths containing spaces or apostrophes.
    return " ".join("'" + str(value).replace("'", "''") + "'" if not re.fullmatch(r"[\w./:-]+", str(value)) else str(value) for value in argv)


def rerun(args, manifest, case=None):
    argv = ["crew-build", "--", "python", "scripts/verify-canvas-text-overflow.py",
            "--editor", args.editor, "--player", args.player, "--manifest", manifest, "--output", args.output]
    for selection in (case,) if case else args.case or ():
        argv += ["--case", selection]
    return shell_command(argv)


def process(row, argv, log, timeout=120):
    argv = list(map(str, argv))
    row.update(argv=argv, cwd=str(ROOT), exit_code=None, log=str(log))
    try:
        with log.open("wb") as stream:
            child = subprocess.run(argv, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT, timeout=timeout,
                                   creationflags=CREATE_NO_WINDOW, check=False)
        row["exit_code"] = child.returncode
        if child.returncode:
            row["failures"].append(f"进程退出 {child.returncode}，见 {log}")
    except subprocess.TimeoutExpired:
        row["failures"].append(f"运行超时 {timeout}s，见 {log}")
    except OSError as error:
        row["failures"].append(str(error))
    if log.is_file():
        row["log_sha256"] = sha256(log)


def run_matrix(replays, binaries, folder, result, probes):
    reports = {}
    for number, replay in enumerate(replays):
        for width, height in SIZES:
            for role in ROLES:
                dest = folder / f"{number:02}-{role[0]}{width}"
                dest.mkdir()
                report = dest / "frames.json"
                row = dict(case=case_id(replay.name), scenario=replay.name, role=role, size=[width, height],
                           scene=reference(replay.project / replay.scene), input=reference(replay.script), failures=[])
                result["matrix"].append(row)
                command = [binaries[role], "--project", replay.project, "--scene", replay.scene,
                           "--canvas-event-script", replay.script, "--width", width, "--height", height]
                command += (["--nographics", "--verify-canvas-text-overflow", dest] if role == "editor" else
                            ["--headless-capture", dest / "final.png", "--canvas-text-overflow-report", report])
                process(row, command, dest / "run.log")
                if row["exit_code"] != 0:
                    continue
                try:
                    row["report"] = reference(report)
                    frames = read_json(report)["frames"]
                    require([frame["id"] for frame in frames] == [expected.name for expected in replay.frames], "回放帧 ID 或帧数不一致")
                    row["frames"] = []
                    for frame, expected in zip(frames, replay.frames, strict=True):
                        require(frame["target_size"] == [width, height], f'{frame["id"]}: 回读尺寸错误')
                        require(not expected.capture or frame["png"], f'{frame["id"]}: 缺少抓帧')
                        observed = {"id": frame["id"], "points": frame["points"]}
                        if frame["png"]:
                            observed["capture"] = reference(dest / frame["png"])
                        row["frames"].append(observed)
                    reports[replay.name, role, width] = (report, frames)
                    assert_frames(replay.name, frames, width / 320, report, row, probes)
                except EVIDENCE_ERRORS as error:
                    row["failures"].append(f"回帧校验: {type(error).__name__}: {error}")

    pairs = [(replay.name, "editor", replay.name, "player", size, False) for replay in replays for size in SIZES]
    if any(replay.name == "to01-legacy33" for replay in replays):
        pairs += [("to01-legacy33", role, "to01-explicit", role, size, True) for role in ROLES for size in SIZES]
    for left, left_role, right, right_role, size, legacy in pairs:
        row = dict(case=case_id(left), left=f"{left}/{left_role}", right=f"{right}/{right_role}", size=size,
                   baseline="legacy33" if legacy else "editor", failures=[])
        result["comparisons"].append(row)
        try:
            row["frames"] = compare_frames(reports[left, left_role, size[0]], reports[right, right_role, size[0]], size, legacy)
            for frame in row["frames"]:
                row["failures"].extend(f'{frame["frame"]}: {field}' for field, passed in frame["match"].items() if not passed)
        except EVIDENCE_ERRORS as error:
            row["failures"].append(f"无法完成对账: {type(error).__name__}: {error}")


def author_replay(editor, folder, result):
    author = folder / "au"
    report = author / "editor-authoring-report.json"
    row = dict(case="TO-08", scenario="author", failures=[])
    result["specialists"].append(row)
    process(row, [editor, "--nographics", "--verify-canvas-text-overflow-authoring", author], folder / "author.log")
    try:
        row["report"] = reference(report)
        evidence = read_json(report)
        require(row["exit_code"] == evidence["exit_code"] == 0, f'作者探针: {evidence["error"]}')
        require(evidence["case"] == "TO-08" and evidence["inspector_target_px"] == 200 and evidence["fixture"] == SCENE, "作者探针夹具或 Inspector 宽度不符")
        row["checks"] = len(evidence["checks"])
        steps = {check["step"] for check in evidence["checks"]}
        require({"Undo", "Redo", "same Clip", "Esc cancels preview", "save and reopen", "Stop restored author"} <= steps, "作者事务回执缺项")
        row["saved_scene"] = reference(author / "project" / SCENE)
        return [save_replay(folder, "to08", author / "project", SCENE, [
            step("saved", points=[("body", 5, 12)], events=gestures((5, 12)), local=True, capture=True),
        ])]
    except EVIDENCE_ERRORS as error:
        row["failures"].append(str(error))
        return []


def run_history(binaries, folder, result):
    script = ROOT / "scripts/verify-canvas-text-overflow-history.py"
    for width, height in SIZES:
        for role in ROLES:
            output = folder / f"h-{role[0]}{width}"
            row = dict(case="TO-01", scenario="history-v41", role=role, size=[width, height], failures=[])
            result["specialists"].append(row)
            process(row, [sys.executable, "-B", script, f"--{role}", binaries[role],
                          "--width", width, "--output", output], folder / f"{output.name}.log", timeout=200)
            try:
                receipt = output / "receipt.json"
                row["report"] = reference(receipt)
                evidence = read_json(receipt)
                row["native_runs"] = evidence["runs"]
                require(evidence["exit_code"] == 0, evidence.get("error", "历史基准失败"))
                require(evidence["equivalent_frames"] == 6 and evidence["maximum_channel_difference"] == 0, "历史回执缺少 6 组零差对账")
                row.update(equivalent_frames=6, maximum_channel_difference=0)
            except EVIDENCE_ERRORS as error:
                row["failures"].append(str(error))


def run_regressions(binaries, folder, run_id, commit, result):
    # The IS helper requires its own evidence root. Link its outputs in place.
    inline = EVIDENCE / "canvas-text-inline-sprites" / run_id
    inline_script = ROOT / "scripts/verify-canvas-inline-sprites.py"
    fa = folder / "fp"
    shutil.copytree(FONTS, fa, ignore=shutil.ignore_patterns("Library"))
    for role in ROLES:
        editor = role == "editor"
        binary = binaries[role]
        lk_report = folder / f"lk-{role[0]}.ron"
        fa_output = folder / ("fa-e" if editor else "fa-p.png")
        flag = (["--nographics", "--verify-canvas-font-assets", fa_output] if editor else
                ["--scene", "assets/scenes/Main.mscene.ron", "--width", 1280, "--height", 720,
                 "--canvas-event-script", fa / "scripts/fa_input_notdef.ron", "--headless-capture", fa_output])
        is_output = inline / role[0]
        is_report = is_output / f"{role}.json"
        commands = (
            ("LK", lk_report, [binary, "--nographics", "--verify-canvas-text-links", lk_report]),
            ("FA", None if editor else fa_output, [binary, "--project", fa, *flag]),
            ("IS", is_report, [sys.executable, "-B", inline_script, f"capture-{role}", "--binary", binary,
                               "--candidate", commit, "--output", is_output]),
        )
        for label, report, argv in commands:
            log = folder / f"{label.lower()}-{role[0]}.log"
            row = dict(case="TO-01", scenario=label, role=role, failures=[])
            result["specialists"].append(row)
            process(row, argv, log, timeout=240)
            try:
                if report:
                    row["report"] = reference(report)
                if label == "FA" and editor:
                    row["evidence_dir"] = str(fa_output)
                    require(fa_output.is_dir(), "缺少 FA Editor 回执目录")
                elif label == "IS":
                    evidence = read_json(report)
                    row["native"] = {"argv": evidence["command"], "exit_code": evidence["exit_code"]}
            except EVIDENCE_ERRORS as error:
                row["failures"].append(str(error))


def fingerprint_inputs():
    # Read the versioned roots only. Ignore caches and state created by the native hosts.
    roots = (SPRITES, FONTS)
    tracked = subprocess.check_output(["git", "ls-files", "-z", "--", *(path.relative_to(ROOT).as_posix() for path in roots)],
                                      cwd=ROOT, creationflags=CREATE_NO_WINDOW)
    paths = [ROOT / name for name in tracked.decode("utf-8").split("\0") if name]
    paths.extend(ROOT / "scripts" / name for name in ("verify-canvas-text-overflow.py", "verify-canvas-text-overflow-history.py",
                 "verify-canvas-text-overflow-to02.py", "verify-canvas-inline-sprites.py", "canvas-text-overflow-v41-replay.ron"))
    return {path.relative_to(ROOT).as_posix(): sha256(path) for path in paths}


def load_candidate(manifest, binaries, result):
    candidate = read_json(manifest)
    commit = candidate["source"]["commit"]
    require(re.fullmatch(r"[0-9a-f]{40}", commit), "候选清单缺少完整提交哈希")
    require(candidate["configuration"]["profile"] == "release" and candidate["build"]["exit_code"] == 0, "候选清单缺少 Release 构建成功记录")
    details = result["candidate"] = dict(commit=commit, manifest=reference(manifest), executables={},
                                         configuration=candidate["configuration"], lock_sha256=candidate["source"].get("lock_sha256"))
    for role, path in binaries.items():
        details["executables"][role] = reference(path)
        require(details["executables"][role]["sha256"] == candidate["artifacts"][f"me-{role}"]["sha256"], f"{role} 指纹与冻结清单不符")
    return commit


def summarize(result, selected, args, manifest):
    rows = result["matrix"] + result["comparisons"] + result["specialists"]
    for case in selected:
        items = [row for row in rows if row["case"] == case]
        failures = [failure for row in items for failure in row["failures"]]
        expected = EXPECTED_RESULTS[case]
        if len(items) != expected:
            failures.extend(result["errors"])
            failures.append(f"回执缺项: {len(items)}/{expected}")
        for row in items:
            row["status"] = "failed" if row["failures"] else "passed"
            if row["failures"]:
                row["rerun"] = rerun(args, manifest, case)
        result["cases"][case] = {"status": "failed" if failures else "passed", "results": len(items), "expected_results": expected}
        if failures:
            result["cases"][case].update(first_difference=failures[0], rerun=rerun(args, manifest, case))
        print(f"{case}: {'FAIL' if failures else 'PASS'} ({len(items)} results)" + (f" — {failures[0]}" if failures else ""))
    failed = bool(result["errors"] or any(row["status"] != "passed" for row in result["cases"].values()))
    result["exit_code"] = int(failed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", required=True, type=Path)
    parser.add_argument("--player", required=True, type=Path)
    parser.add_argument("--manifest", type=Path, help="candidate.json (defaults to the manifest beside both binaries)")
    parser.add_argument("--output", type=Path, required=True, help="summary directory under tmp/docs-artifacts")
    parser.add_argument("--case", choices=CASES, action="append", help="rerun a specific requirement (repeatable)")
    args = parser.parse_args()
    args.editor, args.player, args.output = (path.resolve() for path in (args.editor, args.player, args.output))
    if not args.output.is_relative_to(EVIDENCE.resolve()):
        parser.error("--output must be under tmp/docs-artifacts")
    manifest = args.manifest.resolve() if args.manifest else args.editor.parent / "candidate.json"
    if not args.manifest and args.editor.parent != args.player.parent:
        parser.error("--manifest is required when the binaries are in separate directories")

    run_id = uuid4().hex[:10]
    # Native subtools and their nested caches use short roots regardless of the summary path.
    folder = EVIDENCE / "cto" / run_id
    output = args.output / f"report-{run_id}.json"
    long_path(output.parent).mkdir(parents=True, exist_ok=True)
    selected = [case for case in CASES if not args.case or case in args.case]
    binaries = {"editor": args.editor, "player": args.player}
    result = dict(schema_version=1, sizes=SIZES, workdir=str(ROOT), evidence_dir=str(folder), errors=[],
                  cases={}, matrix=[], comparisons=[], specialists=[], command=rerun(args, manifest))
    try:
        folder.mkdir(parents=True)
        commit = load_candidate(manifest, binaries, result)
        result["fixtures"] = fingerprint_inputs()
        probes = runpy.run_path(str(ROOT / "scripts/verify-canvas-text-overflow-to02.py"))["PROBES"]
        plan = prepare_matrix(folder, selected) if set(selected) - {"TO-08"} else []
        if plan:
            result["generated_fonts"] = [reference(path) for path in sorted((folder / "p/assets/Fonts").glob("*.ttf*"))]
        if "TO-08" in selected:
            plan.extend(author_replay(args.editor, folder, result))
        run_matrix(plan, binaries, folder, result, probes)
        if "TO-01" in selected:
            run_history(binaries, folder, result)
            run_regressions(binaries, folder, run_id, commit, result)
        require(all(sha256(path) == result["candidate"]["executables"][role]["sha256"] for role, path in binaries.items()), "候选可执行文件在验收期间发生变化")
    except (*EVIDENCE_ERRORS, ImportError, subprocess.CalledProcessError) as error:
        result["errors"].append(f"{type(error).__name__}: {error}")
        print(result["errors"][-1], file=sys.stderr)
    finally:
        summarize(result, selected, args, manifest)
        long_path(output).write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"Report: {output}")
    return result["exit_code"]


if __name__ == "__main__":
    raise SystemExit(main())

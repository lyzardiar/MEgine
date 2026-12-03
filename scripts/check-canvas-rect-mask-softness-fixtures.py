#!/usr/bin/env python3
"""Generate or check the common RectMask2D scene, Canvas input and pixel fixtures."""

import argparse
import hashlib
import json
import math
import subprocess
from pathlib import Path
from struct import pack
from uuid import NAMESPACE_URL, uuid5
from zlib import compress, crc32


ROOT = Path(__file__).resolve().parents[1]
PACK = ROOT / "assets/canvas-rect-mask-softness"
SCENES = "assets/scenes"
TEXTURE = "assets/Textures/Mask.png"
BASELINE = "de07f23d197372e7f6da6fe08161781a3109eff2"
RENDER_BASELINE = "4e0b94ba5498ae9989ae8f7fb844c3d146deb871"
ARCHIVE_HASHES = {
    "zero": "090546f72e13257157d998a1b1ad08d253a327611b34a4ae03b4c665773fd5e0",
    "x": "162943db71373bd754492db8a8f9d16946e72aa7d9c77649fe0dc893aebea3c4",
}
VIEW = (320, 180)
BOX = (40, 32, 104, 80)
WHITE = (255, 255, 255, 255)
BLACK = (0, 0, 0, 255)
GREEN = (0, 255, 0, 255)
CENTER = (0.5, 0.5)
TOP_LEFT = (0.0, 1.0)


def tup(values):
    return "(" + ", ".join(map(str, values)) + ")"


def color(rgba):
    return tup(channel / 255 for channel in rgba)


def guid(path):
    return f"({tup(uuid5(NAMESPACE_URL, 'assets/canvas-rect-mask-softness/' + path).bytes)})"


def sidecar(path, importer):
    sprite = "    sprite: (mode: Single, filter_mode: Nearest, pixels_per_unit: 1.0),\n" if importer == "Sprite" else ""
    return f"(\n    schema_version: 2,\n    guid: {guid(path)},\n    importer: {importer},\n{sprite})\n"


def rect(x, y, w, h, *, anchor=TOP_LEFT, pivot=TOP_LEFT, angle=0.0):
    return (f"rect_transform: Some((anchor_min: {tup(anchor)}, anchor_max: {tup(anchor)}, pivot: {tup(pivot)}, "
            f"anchored_position: ({x}, {-y}), size_delta: ({w}, {h}), rotation_degrees: {angle}))")


def image(rgba=WHITE, *, raycast=False, sprite=False):
    source = f', sprite_guid: Some({guid(TEXTURE)}), sprite_path: "{TEXTURE}", preserve_aspect: false' if sprite else ""
    return f"ui_image: Some((color: {color(rgba)}, raycast_target: {str(raycast).lower()}{source}))"


def mask(softness, padding=(0, 0, 0, 0)):
    authored = f", softness: {tup(softness)}" if softness is not None else ""
    return f"ui_rect_mask_2d: Some((enabled: true, padding: {tup(padding)}{authored}))"


class Scene:
    def __init__(self, mode="ScreenSpaceOverlay", *, reference=VIEW, perspective=False, underlay=True):
        self.entities = []
        self.schema = 44
        world = mode == "WorldSpace"
        camera = "Perspective" if perspective else "Orthographic"
        fov = math.degrees(2 * math.atan(9 / 16)) if perspective else 60.0
        self.add("MainCamera", None,
                 f"camera: Some((projection: {camera}, orthographic_size: 90.0, fov_y_degrees: {fov}, near: 0.1, "
                 f"far: 500.0, clear_flags: SolidColor, clear_color: {color(BLACK)}, active: true))",
                 translation=(0.0, 0.0, 0.0 if perspective else 10.0))
        # Rotate around +Y and stretch X so one logical X unit maps to (1, 0, -0.5).
        turn = math.atan(0.5) / 2
        rotation = (0.0, math.sin(turn), 0.0, math.cos(turn)) if perspective else (0.0, 0.0, 0.0, 1.0)
        scale = (math.hypot(1, 0.5), 1.0, 1.0) if perspective else (1.0, 1.0, 1.0)
        self.root = self.add("Canvas", None, rect(0, 0, *reference, pivot=CENTER if world else TOP_LEFT),
                             f"ui_canvas: Some((render_mode: {mode}, pixel_perfect: false, camera_binding: Entity(1), "
                             f"scale_mode: ScaleWithScreenSize, reference_resolution: {tup(reference)}, world_pixels_per_unit: {reference[0] / VIEW[0]}))",
                             translation=(0.0, 0.0, -80.0 if perspective else 0.0), rotation=rotation, scale=scale)
        if underlay:
            self.button("Underlay", self.root, rect(0, 0, *reference), BLACK)

    def add(self, name, parent, *components, translation=(0.0, 0.0, 0.0), rotation=(0.0, 0.0, 0.0, 1.0), scale=(1.0, 1.0, 1.0)):
        stable_id = len(self.entities) + 1
        parent_id = "None" if parent is None else f"Some({parent})"
        fields = (f'stable_id: {stable_id}, name: "{name}", tag: "", parent_id: {parent_id}, sibling_index: {stable_id}',
                  f"translation: {tup(translation)}, rotation: {tup(rotation)}, scale: {tup(scale)}", *components)
        self.entities.append("        (\n" + "".join(f"            {field},\n" for field in fields) + "        ),\n")
        return stable_id

    def button(self, name, parent, bounds, rgba=WHITE):
        tints = ", ".join(f"{state}_color: {color(WHITE)}" for state in ("normal", "hovered", "focused", "pressed"))
        return self.add(name, parent, bounds, image(rgba, raycast=True), f"ui_button: Some(({tints}))")

    def ron(self, name):
        return f'(\n    schema_version: {self.schema},\n    name: "RectMask2D Softness {name}",\n    entities: [\n{"".join(self.entities)}    ],\n)\n'


def axis_scene(mode, softness, *, width=64, pad=0, reference=VIEW):
    scene = Scene(mode, reference=reference)
    scale = reference[0] / VIEW[0]
    clip = scene.add("RectMask", scene.root, rect(40 * scale, 32 * scale, width * scale, 48 * scale), mask(softness, (pad, 0, 0, 0)))
    scene.button("Child", clip, rect(-24 * scale, -12 * scale, (width + 48) * scale, 72 * scale))
    return scene


def rotated_scene(soft):
    scene = Scene()
    outer = scene.add("Outer", scene.root, rect(56, 32, 64, 48), mask((11 if soft else 0, 0)))
    angle = math.degrees(math.atan2(0.6, 0.8))
    inner = scene.add("Rotated", outer, rect(16, 24, 20, 10, pivot=CENTER, angle=angle), mask((1 if soft else 0, 0)))
    scene.button("Child", inner, rect(0, 0, 96, 64, anchor=CENTER, pivot=CENTER, angle=-angle))
    return scene


def four_scene():
    scene = Scene()
    parent = scene.root
    for index in range(4):
        bounds = rect(40, 32, 64, 48) if index == 0 else rect(0, 0, 64, 48)
        parent = scene.add(f"RectMask{index + 1}", parent, bounds, mask((9, 0)))
    scene.button("Child", parent, rect(-24, -12, 112, 72))
    return scene


def perspective_scene():
    scene = Scene("WorldSpace", perspective=True, underlay=False)
    clip = scene.add("RectMask", scene.root, rect(160, 78, 40, 24), mask((8, 0)))
    scene.button("Child", clip, rect(-10, -8, 60, 40))
    return scene


def scroll_scene(soft):
    scene = Scene()
    if not soft:
        scene.schema = 10  # Same authored schema as the original Mask/Scroll/Input fixture.
    clip = scene.add("RectMask", scene.root, rect(40, 32, 64, 48), mask((9, 0) if soft else None))
    scroll = len(scene.entities) + 1
    scene.add("Scroll", clip, rect(0, 0, 64, 48),
              f"ui_scroll_rect: Some((viewport: Entity({scroll + 1}), content: Entity({scroll + 2}), horizontal: false, "
              "vertical: true, movement_type: Clamped, scroll_sensitivity: 24.0, normalized_position: (0.0, 1.0)))")
    viewport = scene.add("Viewport", scroll, rect(0, 0, 64, 48), mask(None if not soft else (0, 0)))
    content = scene.add("Content", viewport, rect(0, 0, 64, 96))
    scene.button("Child", content, rect(0, 0, 64, 96))
    scene.add("MovingStripe", content, rect(0, 32, 64, 8), image(GREEN))
    return scene


def template_scene(soft):
    scene = Scene()
    clip = scene.add("RectMask", scene.root, rect(40, 32, 64, 48), mask((9 if soft else 0, 0)))
    stencil = scene.add("Template", clip, rect(0, 0, 64, 48), image(sprite=True),
                        "ui_mask: Some((enabled: true, show_mask_graphic: false, alpha_cutoff: 0.5))")
    scene.button("Child", stencil, rect(-24, -12, 112, 72))
    scene.button("LaterSibling", scene.root, rect(43, 62, 3, 3), GREEN)
    return scene


def template_png():
    def chunk(kind, data):
        return pack(">I", len(data)) + kind + data + pack(">I", crc32(kind + data))

    # Eight-bit alpha quantizes 0.75 to 191. Keep the hole large enough for the three named probes.
    rows = b"".join(b"\0" + b"".join(bytes((255, 255, 255, 0 if 3 <= x < 6 and 26 <= y < 33 else 191))
                                     for x in range(64)) for y in range(48))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", pack(">IIBBBBB", 64, 48, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", compress(rows, 9)) + chunk(b"IEND", b""))


def pixel(x, y, coverage, *, rgba=None, template=None):
    linear = coverage * 12.92 if coverage <= 0.0031308 else 1.055 * coverage ** (1 / 2.4) - 0.055
    gray = round(linear * 255)
    result = dict(xy=[x, y], center=[x + 0.5, y + 0.5], coverage=coverage,
                  rgba=rgba or (gray, gray, gray, 255), max_channel_delta=int(0 < coverage < 1))
    if template is not None:
        result["template"] = template
    return result


def click(x, y, hit):
    point = (float(x), float(y))
    return f"Press{tup(point)}, Release{tup(point)}", dict(pointer=point, click_targets=[hit] if hit else [])


EDGE = [click(40, 56, "Child"), click(39.99, 56, "Underlay"), click(104, 56, "Underlay")]
AXES = [*EDGE[:2], click(104.5, 56, "Underlay"), click(40.25, 56, "Child"), click(44.5, 36.5, "Child")]
ROTATED = [click(61.5, 56.5, "Child"), click(60.5, 56.5, "Underlay")]
TEMPLATE = [click(44.5, 56.5, "Child"), click(44.5, 60.5, "Underlay"), click(44.5, 62.5, "LaterSibling")]
WHEEL = ("Wheel(44.5, 56.5, 0.0, -1.0)", dict(pointer=(44.5, 56.5), wheel_lines=(0, -1), wheel_consumed=True, click_targets=[]))


class Fixtures:
    def __init__(self):
        self.files = {"meproject.ron": ('(\n    schema_version: 1,\n    name: "Canvas RectMask2D Softness",\n'
                                       '    engine_version: "2.0.0-alpha.0",\n    startup_scene: "assets/scenes/zero.mscene.ron",\n)\n')}
        self.cases = []
        self.add(TEXTURE, template_png(), "Sprite")

    def add(self, path, content, importer):
        if path in self.files and self.files[path] != content:
            raise ValueError(f"conflicting fixture content: {path}")
        self.files[path] = content
        self.files[path + ".meta"] = sidecar(path, importer)

    def case(self, case_id, covers, scene, replay, inputs, pixels, clips, *, viewport=VIEW, baseline=False,
             scroll=None, template=None, archive=None, previous_pixels=None, projection=None):
        binary = archive is not None
        scene_path = f"{SCENES}/{archive or case_id}.mscene.{'bin' if binary else 'ron'}"
        if binary:
            self.files[scene_path + ".meta"] = sidecar(scene_path, "Scene")
        else:
            self.add(scene_path, scene.ron(case_id), "Scene")
        replay_path = f"replays/{replay}.ron"
        self.add(replay_path, "[\n" + "".join(f"    Frame([{events}]),\n" for events, _ in inputs) + "]\n", "Raw")
        pixel_sets = {"settled": pixels}
        if previous_pixels is not None:
            pixel_sets["initial"] = previous_pixels
        initial = dict(frame=0, replay_index=None, click_targets=[], pixel_set="initial" if previous_pixels is not None else "settled")
        frames = [initial, *(dict(frame=i + 1, replay_index=i, pixel_set="settled") | truth for i, (_, truth) in enumerate(inputs))]
        if scroll is not None:
            for frame, truth in zip(frames, scroll, strict=True):
                frame["scroll"] = truth
        case = dict(id=case_id, covers=covers.split(), scene=scene_path, viewport=viewport, replay=replay_path,
                    clips=clips, pixel_sets=pixel_sets, frames=frames)
        if baseline:
            case["same_host_baseline"] = {"commit": RENDER_BASELINE, "max_channel_delta": 0}
        if template is not None:
            case["template_comparison"] = template
        if projection is not None:
            case["projection"] = projection
        if binary:
            source = f"{SCENES}/{archive}.mscene.ron"
            case["archive"] = dict(magic="MSCENE44", generated_from_commit=BASELINE,
                                   source_ron=source, source_ron_sha256=hashlib.sha256(self.files[source].encode("utf-8")).hexdigest(),
                                   sha256=ARCHIVE_HASHES[archive])
        self.cases.append(case)


def clip(name, box, authored, effective, *, space="canvas_top_left"):
    return dict(entity=name, rect=box, space=space, authored_softness=authored, effective_softness=effective)


def axes(fixtures):
    rows = [
        ("x", (9, 0), BOX, (9, 0), [pixel(44, 56, 0.5), pixel(99, 56, 0.5), pixel(72, 32, 1), pixel(40, 56, 0.5 / 9)]),
        ("y", (0, 9), BOX, (0, 9), [pixel(72, 36, 0.5), pixel(72, 75, 0.5), pixel(40, 56, 1)]),
        ("xy", (9, 9), BOX, (9, 9), [pixel(44, 36, 0.25), pixel(49, 49, 1), pixel(39, 36, 0)]),
        # A 64-wide frame has a half-width of 32 for the normative 15.5/32 probe.
        ("half-width", (1024, 0), BOX, (32, 0), [pixel(55, 56, 15.5 / 32), pixel(39, 56, 0)]),
        ("narrow-width", (1024, 0), (40, 32, 72, 80), (16, 0), [pixel(55, 56, 15.5 / 16), pixel(72, 56, 0)]),
        ("padding", (9, 0), (48, 32, 104, 80), (9, 0), [pixel(44, 56, 0), pixel(52, 56, 0.5), pixel(48, 56, 0.5 / 9)]),
        ("axis-cap", (4096, 0), (512, 409.6, 3072, 1024), (1024, 0), [pixel(79, 56, 39.5 / 80), pixel(120, 56, 1)]),
    ]
    for mode, prefix in (("ScreenSpaceOverlay", ""), ("ScreenSpaceCamera", "camera-"), ("WorldSpace", "world-")):
        for variant, softness, box, effective, pixels in rows:
            pad = 8 if variant == "padding" else 0
            reference = (4096, 2304) if variant == "axis-cap" else VIEW
            width, replay, inputs = 64, "axes", AXES
            if pad:
                replay = "padding"
                inputs = [click(44.5, 56.5, "Underlay"), click(48, 56, "Child"), click(52.5, 56.5, "Child")]
            elif variant == "axis-cap":
                width, replay = 200, "axis-cap"
                inputs = [click(79.5, 56.5, "Child"), click(239.5, 56.5, "Child"), click(240.5, 56.5, "Underlay")]
            elif variant == "narrow-width":
                width, replay = 32, "narrow-width"
                inputs = [click(55.5, 56.5, "Child"), click(71.5, 56.5, "Child"), click(72.5, 56.5, "Underlay")]
            fixtures.case(prefix + variant, "MS-02 MS-04", axis_scene(mode, softness, width=width, pad=pad, reference=reference),
                          replay, inputs, pixels, [clip("RectMask", box, softness, effective)],
                          projection=dict(mode=mode, target_px_per_logical_px=VIEW[0] / reference[0]))


def fixture_pack():
    f = Fixtures()
    zero = [pixel(39, 56, 0), pixel(40, 56, 1), pixel(103, 56, 1), pixel(104, 56, 0)]
    clips = [clip("RectMask", BOX, (0, 0), (0, 0))]
    f.case("zero", "MS-01", axis_scene("ScreenSpaceOverlay", (0, 0)), "edge", EDGE, zero, clips, baseline=True)
    f.case("legacy-zero-bin", "MS-01", None, "edge", EDGE, zero, clips, baseline=True, archive="zero")
    axes(f)
    x = next(case for case in f.cases if case["id"] == "x")
    f.case("legacy-nonzero-bin", "MS-02", None, "axes", AXES, x["pixel_sets"]["settled"], x["clips"], archive="x")
    x["legacy_ron"] = {"reserved_softness": [9, 0], "schema_version": 44, "paired_archive_case": "legacy-nonzero-bin"}

    for soft in (False, True):
        suffix = "soft" if soft else "zero"
        outer = (11 if soft else 0, 0)
        inner = (1 if soft else 0, 0)
        f.case(f"rotated-{suffix}", "MS-03" if soft else "MS-01", rotated_scene(soft), "rotated", ROTATED,
               [pixel(61, 56, 0.25 if soft else 1), pixel(60, 56, 0), pixel(72, 56, 1)],
               [clip("Outer", (56, 32, 120, 80), outer, outer), clip("Rotated", (61, 46, 83, 66), inner, inner)], baseline=not soft)

        softness = (9 if soft else 0, 0)
        clips = [clip("RectMask", BOX, softness if soft else None, softness), clip("Viewport", BOX, (0, 0) if soft else None, (0, 0))]
        constant = [pixel(44, 56, 0.5 if soft else 1), pixel(39, 56, 0), pixel(72, 31, 0), pixel(72, 80, 0)]
        f.case(f"scroll-{suffix}", "MS-05" if soft else "MS-01", scroll_scene(soft), "scroll", [WHEEL],
               [*constant, pixel(72, 68, 1), pixel(72, 44, 1, rgba=GREEN)], clips, baseline=not soft,
               previous_pixels=[*constant, pixel(72, 68, 1, rgba=GREEN), pixel(72, 44, 1)],
               scroll=[dict(entity="Scroll", viewport="Viewport", content="Content", viewport_rect=BOX,
                            content_offset_top_left=(0, offset), normalized=(0, normalized), change_count=int(offset != 0))
                       for offset, normalized in ((0, 1.0), (-24, 0.5))])

        clips = [clip("RectMask", BOX, softness, softness)]
        f.case(f"template-{suffix}", "MS-05" if soft else "MS-01", template_scene(soft), "template", TEMPLATE,
               [pixel(44, 56, 0.5 if soft else 1, template=dict(texel=(4, 24), alpha_u8=191, stencil_pass=True, cpu_hit=True)),
                pixel(44, 60, 0, template=dict(texel=(4, 28), alpha_u8=0, stencil_pass=False, cpu_hit=False)),
                pixel(44, 62, 1, rgba=GREEN, template=dict(texel=(4, 30), alpha_u8=0, stencil_pass=False, cpu_hit=False, sibling_draws=True))],
               clips, baseline=not soft, template=dict(entity="Template", alpha_cutoff=0.5, sprite=TEXTURE, target_rect=BOX,
                                                        hole_texel_rect=(3, 26, 6, 33),
                                                        same_binary_coverage_as="template-zero" if soft else None))

    f.case("four-layers", "MS-03", four_scene(), "edge", EDGE, [pixel(44, 56, 1 / 16), pixel(72, 56, 1)],
           [clip(f"RectMask{i}", BOX, (9, 0), (9, 0)) for i in range(1, 5)])
    f.case("overlay-2x", "MS-04", axis_scene("ScreenSpaceOverlay", (9, 0)), "double",
           [click(80, 112, "Child"), click(79.98, 112, "Underlay"), click(88.5, 112.5, "Child")],
           [pixel(88, 112, 8.5 / 18), pixel(79, 112, 0), pixel(98, 112, 1)],
           [clip("RectMask", BOX, (9, 0), (9, 0))], viewport=(640, 360), projection=dict(mode="ScreenSpaceOverlay", target_px_per_logical_px=2))
    f.case("world-perspective", "MS-04", perspective_scene(), "perspective",
           [click(167.5, 89.5, "Child"), click(159.5, 89.5, None), click(179.5, 89.5, "Child")],
           [pixel(167, 89, 0.48), pixel(159, 89, 0), pixel(179, 89, 1)],
           [clip("RectMask", (0, -12, 40, 12), (8, 0), (8, 0), space="canvas_plane_uv_y_up")],
           projection=dict(mode="WorldSpace", camera="Perspective", pxx=1, pyy=16 / 9,
                           camera_from_plane_origin=(0, 0, -80), camera_from_plane_u=(1, 0, -0.5), camera_from_plane_v=(0, 1, 0)))

    f.case("held-softness", "MS-06", axis_scene("ScreenSpaceOverlay", (0, 0)), "held-softness",
           [("Press(44.5, 56.5)", dict(pointer=(44.5, 56.5), pointer_actions=["press"], click_targets=[], pixel_set="initial")),
            ("", dict(softness_edit=("RectMask", (9, 0)), click_targets=[])),
            ("Release(44.5, 56.5)", dict(pointer=(44.5, 56.5), pointer_actions=["release"], click_targets=["Child"]))],
           [pixel(44, 56, 0.5)], [clip("RectMask", BOX, (0, 0), (0, 0))],
           previous_pixels=[pixel(44, 56, 1)])

    header = dict(schema_version=1, spec="docs/designs/canvas-rect-mask-softness.md#4-共用双端真值",
                  project="meproject.ron", coordinates="top-left target pixels unless explicitly marked Canvas plane",
                  frame_contract="Frame 0 is initial. Frame N is sampled after replay entry N-1 and its fixed step. Click targets are ordered per-frame deltas.",
                  defaults=dict(viewport=VIEW, dpi=1, render_mode="ScreenSpaceOverlay", target_px_per_logical_px=1,
                                pixel_perfect=False, msaa_samples=1, background_rgba=BLACK, blend_space="linear", encoding="sRGB8", alpha_max_delta=0))
    # Keep one record per frame and one per pixel so Git reviews can target a single assertion.
    cases = []
    for case in f.cases:
        rows = [f"      {json.dumps(key)}: {json.dumps(value, ensure_ascii=False)}" for key, value in case.items() if key not in {"pixel_sets", "frames"}]
        sets = [f"        {json.dumps(name)}: [\n" + ",\n".join(f"          {json.dumps(probe)}" for probe in probes) + "\n        ]"
                for name, probes in case["pixel_sets"].items()]
        rows.append('      "pixel_sets": {\n' + ",\n".join(sets) + "\n      }")
        rows.append('      "frames": [\n' + ",\n".join(f"        {json.dumps(frame)}" for frame in case["frames"]) + "\n      ]")
        cases.append("    {\n" + ",\n".join(rows) + "\n    }")
    header_json = json.dumps(header, ensure_ascii=False, indent=2).removesuffix("\n}")
    f.add("manifest.json", header_json + ',\n  "cases": [\n' + ",\n".join(cases) + "\n  ]\n}\n", "Raw")
    return f


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="Regenerate authored files and sidecars. Preserve the historical binaries.")
    parser.add_argument("--staged", action="store_true", help="Also require every fixture and sidecar to match its Git index contents.")
    args = parser.parse_args()
    fixtures = fixture_pack()
    if args.write:
        for path, content in fixtures.files.items():
            target = PACK / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(content if isinstance(content, bytes) else content.encode("utf-8"))
        return 0

    expected = {path: content if isinstance(content, bytes) else content.encode("utf-8") for path, content in fixtures.files.items()}
    for name, sha256 in ARCHIVE_HASHES.items():
        path = f"{SCENES}/{name}.mscene.bin"
        data = (PACK / path).read_bytes()
        if not data.startswith(b"MSCENE44") or hashlib.sha256(data).hexdigest() != sha256:
            raise SystemExit(f"historical scene magic or SHA-256 mismatch: {path}")
        expected[path] = data
    ids = {case["id"] for case in fixtures.cases}
    if len(ids) != len(fixtures.cases):
        raise SystemExit("duplicate case id")
    samples = 0
    for case in fixtures.cases:
        width, height = case["viewport"]
        for frame in case["frames"]:
            probes = case["pixel_sets"][frame["pixel_set"]]
            samples += len(probes)
            points = {tuple(probe["xy"]) for probe in probes}
            if len(points) != len(probes) or any(not (0 <= x < width and 0 <= y < height) for x, y in points):
                raise SystemExit(f"duplicate or out-of-range probe: {case['id']} frame {frame['frame']}")
    disk = {path.relative_to(PACK).as_posix() for path in PACK.rglob("*") if path.is_file()}
    if disk != expected.keys():
        raise SystemExit(f"missing or extra fixture files: {sorted(disk ^ expected.keys())}")
    for path, content in expected.items():
        if (PACK / path).read_bytes() != content:
            raise SystemExit(f"fixture or sidecar differs from authored truth: {path}")
        if args.staged:
            relative = (PACK / path).relative_to(ROOT).as_posix()
            indexed = subprocess.check_output(["git", "show", f":{relative}"], cwd=ROOT)
            if indexed != content:
                raise SystemExit(f"staged fixture or sidecar differs from authored truth: {path}")
    sidecars = sum(path.endswith(".meta") for path in expected)
    print(f"RectMask2D fixtures OK: {len(ids)} cases, {sum(len(case['frames']) for case in fixtures.cases)} frames, "
          f"{samples} RGBA checks, {sidecars} sidecars, {len(ARCHIVE_HASHES)} MSCENE44 hashes, "
          f"manifest sha256={hashlib.sha256(expected['manifest.json']).hexdigest()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

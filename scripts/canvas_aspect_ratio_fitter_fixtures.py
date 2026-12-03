"""Isolated scene and frame specifications for verify-canvas-aspect-ratio-fitter."""

from dataclasses import dataclass
import json
import math
from pathlib import Path
from shutil import copyfile
from struct import pack, unpack
from uuid import NAMESPACE_URL, uuid5

BACKGROUND = (24, 32, 40)
FILL = (69, 184, 106)
LEGACY_ROOT = Path("assets/canvas-aspect-ratio-fitter-history/scenes")
LEGACY_ENCODER = "830ae826ccee999fde44fe06eb264fd485095e6a"
OVERLAY_SOURCE = "3bb9fb8b5bd9833cd57f66561652c26b505f2997"
LEGACY_HASHES = {
    "ron": "a308b50caaf894f2aaf6e8a1b13b2262836567675c6aad56797f0a5008c244a2",
    "bin": "721c13358f13bb610f77b43413e88244053e879549f2e3cb5a2fe0a80e56eb3f",
}
AUTHORED = "AuthoredRect"
ASPECT = "AspectRatioFitter"
GROUP = "ParentGroup"
FITTER = "SelfFitter"
ASPECT_X = (ASPECT, AUTHORED)
ASPECT_Y = (AUTHORED, ASPECT)
ASPECT_XY = (ASPECT, ASPECT)
FIT_RECT = (0, 37.5, 400, 225)
ENVELOPE_RECT = (-66.666667, 0, 533.333333, 300)
AUTHORED_RECT = (80, 82.5, 320, 90)
FITTED_RECT = (80, 15, 320, 180)
CAMERA = "ScreenSpaceCamera"
WORLD = "WorldSpace"
OVERLAY = "ScreenSpaceOverlay"


@dataclass(frozen=True)
class Probe:
    point: tuple[int, int]
    target: str | None
    rgb: tuple[int, int, int]


def inside(x, y, target="AspectChild"):
    return Probe((x, y), target, FILL)


def outside(x, y):
    return Probe((x, y), None, BACKGROUND)


@dataclass(frozen=True)
class Frame:
    id: str
    nodes: dict
    edits: tuple = ()
    probes: tuple[Probe, ...] = ()
    wheel: tuple | None = None
    scroll: dict | None = None
    text_matches: str | None = None


@dataclass(frozen=True)
class Case:
    id: str
    scene: Path
    frames: tuple[Frame, ...]
    mode: str = OVERLAY
    legacy: bool = False


def node(rect, sources=(AUTHORED, AUTHORED), issue=None, **fields):
    if "position_sources" not in fields:
        if sources == ASPECT_XY or sources == ("ScreenCanvasRoot",) * 2:
            fields["position_sources"] = sources
        else:
            fields["position_sources"] = (GROUP if GROUP in sources else AUTHORED,) * 2
    return {"rect": rect, "size_sources": sources, "issue": issue, **fields}


def floats(values):
    return "(" + ", ".join(str(float(value)) for value in values) + ")"


def rect(size, position=(0, 0), anchor=(0, 0), pivot=(0, 0), angle=0, anchor_max=None):
    maximum = anchor if anchor_max is None else anchor_max
    return (f"(anchor_min: {floats(anchor)}, anchor_max: {floats(maximum)}, pivot: {floats(pivot)}, "
            f"anchored_position: {floats(position)}, size_delta: {floats(size)}, rotation_degrees: {float(angle)})")


def image(color, raycast=False):
    return f"(color: {floats((*[channel / 255 for channel in color], 1))}, raycast_target: {str(raycast).lower()})"


# Match the frozen Overlay receipt's untinted button in every replayed state.
BUTTON = ("(normal_color: (1.0, 1.0, 1.0, 1.0), hovered_color: (1.0, 1.0, 1.0, 1.0), "
          "pressed_color: (1.0, 1.0, 1.0, 1.0), focused_color: (1.0, 1.0, 1.0, 1.0))")
TEXT = ('(text: "Calm waves roll past quiet shores as ocean winds chase white clouds.", '
        "font_size: 16.0, line_height_scale: 1.25, h_align: Left, v_align: Top, wrap: true, raycast_target: false)")
WIDTH = "WidthControlsHeight"
HEIGHT = "HeightControlsWidth"
FIT = "FitInParent"
ENVELOPE = "EnvelopeParent"


def aspect(mode):
    return f"(mode: {mode}, aspect_ratio: 1.777777778)"


def ratio_bits(value):
    return unpack("<I", pack("<f", float(value)))[0]


def group(control_width=False, control_height=False):
    return ("(child_alignment: UpperLeft, kind: Vertical((spacing: 12.0, "
            f"child_control_width: {str(control_width).lower()}, child_control_height: {str(control_height).lower()}, "
            "child_force_expand_width: false, child_force_expand_height: false)))")


def fitter(width=False, height=False):
    x = "PreferredSize" if width else "Unconstrained"
    y = "PreferredSize" if height else "Unconstrained"
    return f"(enabled: true, horizontal_fit: {x}, vertical_fit: {y})"


def entity(id, name, parent=None, *, translation=(0, 0, 0), scale=(1, 1, 1), **components):
    parent = "None" if parent is None else f"Some({parent})"
    fields = ", ".join(f"{key}: Some({value})" for key, value in components.items())
    return (f'(stable_id: {id}, name: "{name}", tag: "", parent_id: {parent}, sibling_index: {id}, '
            f"translation: {floats(translation)}, rotation: (0.0, 0.0, 0.0, 1.0), scale: {floats(scale)}, {fields})")


def scene(project, label, entities):
    path = Path(f"assets/scenes/{label}.mscene.ron")
    file = project / path
    file.parent.mkdir(parents=True, exist_ok=True)
    rows = ",\n    ".join(entities)
    file.write_text(f'(schema_version: 41, name: "{label}", entities: [\n    {rows},\n])\n', encoding="utf-8")
    guid = ", ".join(map(str, uuid5(NAMESPACE_URL, f"MEgine/AR/{label}").bytes))
    file.with_suffix(".ron.meta").write_text(f"(schema_version: 2, guid: (({guid})), importer: Scene)\n", encoding="utf-8")
    return path


def base(mode=OVERLAY, scale=1, root_aspect=None, background=True):
    # Camera half-height 6 makes 100 logical units per world unit project to 50 px.
    camera = entity(1, "Camera", translation=(0, 0, 10),
                    camera="(projection: Orthographic, orthographic_size: 6.0, fov_y_degrees: 60.0, near: 0.1, far: 100.0, "
                           "clear_flags: SolidColor, clear_color: (0.0, 0.0, 0.0, 1.0), active: true)")
    options = {"aspect_ratio_fitter": aspect(root_aspect)} if root_aspect else {}
    size = (320, 90) if root_aspect else (800, 600)
    root = entity(10, "Canvas", scale=(scale * 2, scale * 2, 1) if mode == WORLD else (1, 1, 1),
                  rect_transform=rect(size, anchor=(0.5, 0.5), pivot=(0.5, 0.5)),
                  ui_canvas=(f"(render_mode: {mode}, camera_binding: Entity(1), pixel_perfect: false, "
                             f"scale_mode: ConstantPixelSize, scale_factor: {float(scale)}, plane_distance: 1.0, "
                             "world_pixels_per_unit: 100.0)"), **options)
    result = [camera, root]
    if background:
        result.append(entity(11, "Background", 10, rect_transform=rect((0, 0), anchor_max=(1, 1)),
                             ui_image=image(BACKGROUND)))
    return result


def panel(project, label, mode, *, size=(320, 90), parent_size=(400, 300), scale=1, rendering=OVERLAY,
          angle=0, text=False, group_x=False, has_group=False, preferred=None, sibling=False, parent_preferred=False):
    parent = {"layout_group": group(group_x)} if has_group else {}
    if parent_preferred:
        parent["layout_element"] = "(preferred_height: Some(300.0))"
    child = {"ui_text": TEXT} if text else {}
    if preferred:
        child["layout_element"] = f"(preferred_width: Some(320.0), preferred_height: Some({float(preferred)}))"
    center = rendering != OVERLAY
    entities = base(rendering, scale)
    # Keep the parent centered initially while putting its local origin at the spec's lower-left corner.
    origin = tuple(-0.5 * length for length in parent_size)
    entities += [
        entity(20, "AspectParent", 10, rect_transform=rect(parent_size, origin, anchor=(0.5, 0.5)), **parent),
        entity(30, "AspectChild", 20, rect_transform=rect(size, (160, 150), pivot=(0.5, 0.5) if center else (0.25, 0.75), angle=angle),
               aspect_ratio_fitter=aspect(mode), ui_image=image(FILL, True), ui_button=BUTTON, **child),
    ]
    if sibling:
        entities.append(entity(40, "Sibling", 20, rect_transform=rect((50, 30))))
    return scene(project, label, entities)


def geometry(project):
    path = panel(project, "ar01", WIDTH)
    yield Case("ar01", path, (
        Frame("wide", {"AspectChild": node(FITTED_RECT, ASPECT_Y, author_size=(320, 90))},
              probes=(inside(400, 300), outside(240, 170))),
        Frame("stretch", {"AspectChild": node((180, 15, 320, 180), ASPECT_Y, author_size=(-80, 90))},
              edits=(("stretch_x", "AspectChild", -80),)),
        Frame("resize", {"AspectChild": node((180, -18.75, 400, 225), ASPECT_Y, author_size=(-80, 90))},
              edits=(("size", "AspectParent", (480, 300)),)),
    ))

    path = panel(project, "ar02", "None", size=(160, 180), text=True)
    late = {"AspectChild": node((120, None, 160, None), (AUTHORED, FITTER), "AspectHeightDependency",
                                dependency="AspectChild", text=True)}
    yield Case("ar02", path, (
        Frame("narrow", {"AspectChild": node((120, 15, 160, 180), text=True)}),
        Frame("wide", {"AspectChild": node(FITTED_RECT, ASPECT_X, author_size=(160, 180), text=True)},
              edits=(("mode", "AspectChild", HEIGHT),)),
        Frame("dependency-1", late, edits=(("fitter", "AspectChild", (False, True)),), text_matches="narrow"),
        Frame("dependency-2", late, text_matches="narrow"),
        Frame("recovered", {"AspectChild": node(FITTED_RECT, ASPECT_X, text=True)},
              edits=(("fitter", "AspectChild", (False, False)),), text_matches="wide"),
    ))

    for label, scale in (("ar03", 1), ("ar03-half", 0.5)):
        fit = {"AspectChild": node(FIT_RECT, ASPECT_XY, projected_size=(400 * scale, 225 * scale)),
               "AspectParent": {"rect": (None, None, 400, 300)}}
        path = panel(project, label, FIT, scale=scale)
        frames = [Frame("fit", fit, probes=(outside(400, round(300 + 130 * scale)), inside(400, 300)))]
        if scale == 1:
            frames.append(Frame("resize", {"AspectChild": node((0, 115.625, 300, 168.75), ASPECT_XY)},
                                edits=(("size", "AspectParent", (300, 400)), ("move", "AspectChild", (-91, 32)),
                                       ("anchors", "AspectChild", ((0.25, 0.2), (0.7, 0.8))))))
        yield Case(label, path, tuple(frames))

    for label, rendering, scale, angle in (("ar04", OVERLAY, 1, 0), ("ar04-camera", CAMERA, 0.75, 20),
                                          ("ar04-world", WORLD, 0.625, 20)):
        path = panel(project, label, ENVELOPE, scale=scale, angle=angle, rendering=rendering)
        radians = math.radians(angle)
        projected = (scale * (ENVELOPE_RECT[2] * math.cos(radians) + 300 * math.sin(radians)),
                     scale * (ENVELOPE_RECT[2] * math.sin(radians) + 300 * math.cos(radians)))
        free = {"AspectChild": node(ENVELOPE_RECT, ASPECT_XY, projected_size=projected, angle=angle, scale=scale)}
        clipped = {"AspectChild": {**free["AspectChild"], "clipped": True}}
        overflow_x = round(400 - 220 * scale)
        frames = [
            Frame("unclipped", free, probes=(inside(overflow_x, 300), inside(400, 300))),
            Frame("clipped", clipped, edits=(("clip", "AspectParent", True),),
                  probes=(outside(overflow_x, 300), inside(400, 300))),
        ]
        if rendering == OVERLAY:
            frames.append(Frame("resize", {"AspectChild": node((-205.555556, 0, 711.111111, 400), ASPECT_XY)},
                                edits=(("size", "AspectParent", (300, 400)),)))
        yield Case(label, path, tuple(frames), rendering)


def conflicts(project):
    path = panel(project, "ar05-group", WIDTH, group_x=True, has_group=True, preferred=96, sibling=True)
    valid = {"AspectChild": node((0, 120, 320, 180), (GROUP, ASPECT)), "Sibling": {"rect": (0, 78, 50, 30)}}
    conflict = {"AspectChild": node((0, 204, 320, 96), (GROUP, GROUP), "AspectAxisConflict"),
                "Sibling": {"rect": (0, 162, 50, 30)}}
    yield Case("ar05-group", path, (
        Frame("fitted", valid, probes=(inside(320, 270),)),
        Frame("conflict-1", conflict, edits=(("group", "AspectParent", (True, True)),), probes=(outside(320, 270),)),
        Frame("conflict-2", conflict, probes=(outside(320, 270),)),
        Frame("recovered", valid, edits=(("group", "AspectParent", (True, False)),), probes=(inside(320, 270),)),
    ))

    path = panel(project, "ar05-fitter", WIDTH, size=(160, 90), preferred=72)
    conflict = {"AspectChild": node((120, 96, 160, 72), (AUTHORED, FITTER), "AspectAxisConflict")}
    yield Case("ar05-fitter", path, (
        Frame("conflict-1", conflict, edits=(("fitter", "AspectChild", (False, True)),)),
        Frame("conflict-2", conflict),
        Frame("recovered", {"AspectChild": node(FITTED_RECT, (FITTER, ASPECT))},
              edits=(("fitter", "AspectChild", (True, False)),)),
    ))

    for label, mode, fitted in (("ar05-fit", FIT, FIT_RECT), ("ar05-envelope", ENVELOPE, ENVELOPE_RECT)):
        path = panel(project, label, mode, has_group=True, parent_preferred=True)
        conflict = {"AspectChild": node((0, 210, 320, 90), issue="AspectParentPlacementConflict", position_sources=(GROUP,) * 2)}
        valid = {"AspectChild": node(fitted, ASPECT_XY)}
        late = {"AspectChild": node(AUTHORED_RECT, issue="AspectHeightDependency", dependency="AspectParent"),
                "AspectParent": {"size_sources": (AUTHORED, FITTER)}}
        yield Case(label, path, (
            Frame("placement-1", conflict),
            Frame("placement-2", conflict),
            Frame("placement-recovered", valid, edits=(("ignore_layout", "AspectChild", True),)),
            Frame("dependency-1", late, edits=(("fitter", "AspectParent", (False, True)),)),
            Frame("dependency-2", late),
            Frame("dependency-recovered", valid, edits=(("fitter", "AspectParent", (False, False)),)),
        ))


def scrolling(project):
    for label, movement, offset, visible, exterior in (
        ("ar06-clamped", "Clamped", 80, 178, 198), ("ar06-unrestricted", "Unrestricted", 180, 96, 78),
    ):
        entities = base() + [
            entity(20, "ScrollRect", 10, rect_transform=rect((640, 100), (60, -90), (0, 1), (0, 1)),
                   ui_rect_mask_2d="()", ui_image=image(BACKGROUND, True),
                   ui_scroll_rect=f"(viewport: Entity(20), content: Entity(30), horizontal: false, vertical: true, "
                                  f"movement_type: {movement}, scroll_sensitivity: 24.0, normalized_position: (0.0, 1.0))"),
            entity(30, "Content", 20, rect_transform=rect((640, 90), anchor=(0, 1), pivot=(0, 1)), aspect_ratio_fitter=aspect(WIDTH)),
            entity(40, "Tail", 30, rect_transform=rect((100, 32), (10, -12)), ui_image=image(FILL, True), ui_button=BUTTON),
        ]
        path = scene(project, label, entities)
        wide = {"Content": node((0, -360, 640, 360), ASPECT_Y)}
        narrow = {"Content": node((0, -180, 320, 180), ASPECT_Y, effective_rect=(0, -180 + offset, 320, 180),
                                  projected_rect=(60, 90 - offset, 320, 180))}
        yield Case(label, path, (
            Frame("initial", wide, scroll={"offset": (0, 0), "overflow": (0, 260), "fitted": True}),
            Frame("wheel", wide, wheel=(80, 130, 0, -7.5), scroll={"offset": (0, 180), "overflow": (0, 260), "fitted": True}),
            Frame("resize-first", narrow, edits=(("size", "Content", (320, 90)),),
                  probes=(inside(80, visible, "Tail"), outside(80, exterior)),
                  scroll={"offset": (0, offset), "overflow": (0, 80), "fitted": True}),
            Frame("resize-next", narrow, scroll={"offset": (0, offset), "overflow": (0, 80), "fitted": True}),
        ))


def invalid_and_zero(project):
    path = panel(project, "ar07-invalid", WIDTH)
    frames = []
    for label, ratio in (("zero", "0.0"), ("negative", "-1.0"), ("nan", "NaN"), ("infinity", "inf"), ("overflow", "1.17549435e-38")):
        issue = "AspectSizeOutOfRange" if label == "overflow" else "InvalidAspectRatio"
        fallback = {"AspectChild": node(AUTHORED_RECT, issue=issue, author_size=(320, 90), ratio_bits=ratio_bits(ratio))}
        frames.extend((
            Frame(label, fallback, edits=(("ratio", "AspectChild", ratio),), probes=(outside(400, 265),)),
            Frame(f"{label}-next", fallback),
            Frame(f"{label}-recovered", {"AspectChild": node(FITTED_RECT, ASPECT_Y, author_size=(320, 90), ratio_bits=ratio_bits(16 / 9))},
                  edits=(("ratio", "AspectChild", "1.777777778"),), probes=(inside(400, 265),)),
        ))
    yield Case("ar07-invalid", path, tuple(frames))

    for label, mode, sources, edit, collapsed, restored in (
        ("width", WIDTH, ASPECT_Y, ("AspectChild", (0, 90), (320, 90)), (160, 150, 0, 0), FITTED_RECT),
        ("height", HEIGHT, ASPECT_X, ("AspectChild", (160, 0), (160, 180)), (160, 150, 0, 0), FITTED_RECT),
        ("parent-x", FIT, ASPECT_XY, ("AspectParent", (0, 300), (400, 300)), (0, 150, 0, 0), FIT_RECT),
        ("parent-y", ENVELOPE, ASPECT_XY, ("AspectParent", (400, 0), (400, 300)), (200, 0, 0, 0), ENVELOPE_RECT),
    ):
        label = f"ar07-zero-{label}"
        target, zero_size, size = edit
        path = panel(project, label, mode, size=(160, 180) if mode == HEIGHT else (320, 90))
        yield Case(label, path, (
            Frame("collapsed-1", {"AspectChild": node(collapsed, sources)}, edits=(("size", target, zero_size),),
                  probes=(outside(380, 300),)),
            Frame("collapsed-2", {"AspectChild": node(collapsed, sources)}, probes=(outside(380, 300),)),
            Frame("recovered", {"AspectChild": node(restored, sources)}, edits=(("size", target, size),),
                  probes=(inside(380, 300),)),
        ))
    path = scene(project, "ar07-overlay-root", base(root_aspect=WIDTH))
    yield Case("ar07-overlay-root", path, (
        Frame("unsupported", {"Canvas": node((0, 0, 800, 600), ("ScreenCanvasRoot",) * 2, "UnsupportedScreenCanvasRoot")}),
    ))
    path = scene(project, "ar07-world-root", base(WORLD, 0.5, root_aspect=WIDTH))
    yield Case("ar07-world-root", path, (
        Frame("fitted", {"Canvas": node((-160, -90, 320, 180), ASPECT_Y)}),
    ), WORLD)


def legacy_cases(repo, project):
    for extension in ("ron", "bin"):
        source = repo / LEGACY_ROOT / f"Legacy40.mscene.{extension}"
        path = Path("assets/scenes") / source.name
        (project / path.parent).mkdir(parents=True, exist_ok=True)
        copyfile(source, project / path)
        copyfile(source.with_suffix(f".{extension}.meta"), project / path.with_suffix(f".{extension}.meta"))
        nodes = {"Content": {"rect": (0, -400, 400, 400), "clip_rect": (40, 40, 100, 100), "issue": None},
                 "Aspect Author Rect": {"rect": AUTHORED_RECT, "author_size": (320, 90), "issue": None}}
        yield Case(f"ar08-legacy-{extension}", path, (
            Frame("static", nodes, probes=(Probe((110, 110), "Viewport", (133, 181, 227)),),
                  scroll={"offset": (0, 0), "overflow": (300, 300)}),
            Frame("wheel", nodes, probes=(Probe((110, 110), "Viewport", (59, 79, 105)),), wheel=(80, 80, 0, -2),
                  scroll={"offset": (0, 48), "overflow": (300, 300)}),
        ), legacy=True)


def make_cases(repo, project):
    return list(geometry(project)) + list(conflicts(project)) + list(scrolling(project)) + list(invalid_and_zero(project)) + list(legacy_cases(repo, project))

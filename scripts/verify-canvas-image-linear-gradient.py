"""Offline RGBA8 pixel oracle for Canvas Image linear gradients (CIG-01/03)."""

import argparse
from itertools import combinations
import json
import math
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image


REQUIRED_ROUTES = ("editor_source", "player_source", "player_cook")
OPTIONAL_ROUTES = ("editor_cook", "scene")
BLACK = (0, 0, 0, 255)
WHITE = (1, 1, 1, 1)
RED = (1, 0, 0, 1)
BLUE = (0, 0, 1, 1)


def decode(value):
    return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4


def encode(value):
    return 12.92 * value if value <= 0.0031308 else 1.055 * value ** (1 / 2.4) - 0.055


def quantize(value):
    return math.floor(255 * min(max(value, 0), 1) + 0.5)


def over_black(rgb, alpha, transparent):
    return tuple(quantize(encode(channel * alpha)) for channel in rgb) + (
        quantize(alpha) if transparent else 255,
    )


def gradient(t, start, end, transparent, texture=WHITE, tint=WHITE, group=1, coverage=1):
    rgb = [
        (decode(lo) * (1 - t) + decode(hi) * t) * decode(texel) * decode(tinted)
        for lo, hi, texel, tinted in zip(start[:3], end[:3], texture[:3], tint[:3])
    ]
    alpha = (start[3] * (1 - t) + end[3] * t) * texture[3] * tint[3] * group * coverage
    return over_black(rgb, alpha, transparent)


def expected_pixel(kind, x, y, direction, reverse, transparent, coverage=None):
    if kind in ("shadow", "shadow-outline"):
        shadow_alpha = (x - 4 + 0.5) / 4
        if kind == "shadow-outline" and x == 4:
            outline_alpha = 7 / 8
            red = shadow_alpha * (1 - outline_alpha)
            rgb = tuple(quantize(encode(channel)) for channel in (red, outline_alpha, outline_alpha))
            return rgb + (quantize(red + outline_alpha) if transparent else 255,), 1
        return over_black((1, 0, 0), shadow_alpha, transparent), 1
    if kind == "outline":
        return over_black((0, 1, 1), 7 / 8, transparent), 1
    if kind == "black" or (kind == "hard-clip" and x >= 2):
        return (0, 0, 0, 0) if transparent else BLACK, 0

    t = ((y if direction == "vertical" else x) + 0.5) / 4
    if reverse:
        t = 1 - t
    if kind == "mixed":
        return gradient(t, RED, BLUE, transparent, (1, 1, 128 / 255, 1),
                        (128 / 255, 1, 128 / 255, 0.5), 0.5), 1
    if kind == "white":
        return gradient(t, WHITE, WHITE, transparent), 1
    if kind == "soft-clip":
        coverage = 0.5 if coverage is None else coverage
        if coverage == 0:
            return (0, 0, 0, 0) if transparent else BLACK, 0
        return gradient(t, (1, 1, 1, 0), WHITE, transparent, coverage=coverage), 1
    start = (1, 0, 0, 0) if kind == "alpha" else RED
    return gradient(t, start, BLUE, transparent), 1


def compare(samples, roi, transparent, **labels):
    maximum = [0, 0, 0, 0]
    difference_count = over_limit_count = 0
    first_difference = first_over_limit = None
    for index, (actual, expected, limit) in enumerate(samples):
        if actual == expected:
            continue
        delta = [abs(a - b) for a, b in zip(actual, expected)]
        if transparent:
            delta[:3] = [0, 0, 0]
        maximum = [max(a, b) for a, b in zip(maximum, delta)]
        if any(delta):
            x, y, width, _ = roi
            detail = {"xy": [x + index % width, y + index // width],
                      "actual": actual, "expected": expected, "limit": limit}
            difference_count += 1
            if first_difference is None:
                first_difference = detail
            if max(delta) > limit:
                over_limit_count += 1
                if first_over_limit is None:
                    first_over_limit = detail
    return {**labels, "roi": roi, "channels": "A" if transparent else "RGBA",
            "max_rgba_delta": maximum, "different_pixels": difference_count,
            "first_difference": first_difference, "over_limit_pixels": over_limit_count,
            "first_over_limit": first_over_limit}


def read_image(base, path):
    with Image.open(base / path) as source:
        if source.format != "PNG" or source.mode != "RGBA":
            raise ValueError(f"{path}: expected an 8-bit RGBA PNG")
        with (base / path).open("rb") as raw:
            if raw.read(26)[24:26] != b"\x08\x06":
                raise ValueError(f"{path}: expected an 8-bit RGBA PNG")
        return source.copy()


def read_roi(raw, size):
    if len(raw) != 4 or any(type(value) is not int for value in raw):
        raise ValueError(f"expected ROI [x,y,width,height], got {raw!r}")
    x, y, width, height = raw
    if x < 0 or y < 0 or width <= 0 or height <= 0 or x + width > size[0] or y + height > size[1]:
        raise ValueError(f"ROI {raw} outside image {size}")
    return x, y, width, height


def pixels(image, roi):
    x, y, width, height = roi
    return image.crop((x, y, x + width, y + height)).getdata()


def prepare_probe(probe, base, size, transparent):
    kind = probe["kind"]
    roi = read_roi(probe["roi"], size)
    _, _, width, height = roi
    if kind == "exact":
        reference = read_image(base, probe["reference"])
        ref_roi = read_roi(probe.get("reference_roi", roi), reference.size)
        if ref_roi[2:] != roi[2:]:
            raise ValueError("reference ROI dimensions differ from probe ROI")
        return roi, [(p, 0) for p in pixels(reference, ref_roi)]
    if kind == "black":
        return roi, [expected_pixel(kind, 0, 0, "horizontal", False, transparent)] * (width * height)
    domains = {
        "opaque": (0, 0, 4, 4), "alpha": (0, 0, 4, 4), "white": (0, 0, 4, 4),
        "mixed": (0, 0, 4, 4), "hard-clip": (0, 0, 4, 4), "soft-clip": (0, 0, 4, 4),
        "shadow": (4, 0, 4, 4), "outline": (4, 1, 1, 1), "shadow-outline": (4, 1, 4, 1),
    }
    if kind not in domains:
        raise ValueError(f"unknown probe kind {kind!r}")
    left, top, domain_width, domain_height = domains[kind]
    default = (2, 1) if kind == "soft-clip" and "coverage_image" not in probe else (left, top)
    offset_x, offset_y = probe.get("local", default)
    read_roi((offset_x - left, offset_y - top, width, height), (domain_width, domain_height))
    direction = probe.get("direction", "horizontal")
    reverse = probe.get("reverse", False)
    if direction not in ("horizontal", "vertical") or type(reverse) is not bool:
        raise ValueError("expected direction horizontal/vertical and boolean reverse")
    coverage = [None] * (width * height)
    if "coverage_image" in probe:
        if kind != "soft-clip":
            raise ValueError("coverage_image requires a soft-clip probe")
        control = read_image(base, probe["coverage_image"])
        coverage = [pixel[3] / 255 for pixel in pixels(control, read_roi(roi, control.size))]
    elif kind == "soft-clip" and (offset_x, offset_y, width, height, direction, reverse) != (2, 1, 1, 1, "horizontal", False):
        raise ValueError("soft-clip without a control requires the fixed t=5/8 probe")
    return roi, [
        expected_pixel(kind, offset_x + x, offset_y + y, direction, reverse, transparent, coverage[y * width + x])
        for y in range(height) for x in range(width)
    ]


def compare_images(left, right, roi, transparent, reference_roi=None, **labels):
    samples = ((a, b, 1) for a, b in zip(pixels(left, roi), pixels(right, reference_roi or roi)))
    if reference_roi is not None:
        labels["reference_roi"] = reference_roi
    return compare(samples, roi, transparent, **labels)


def verify_scene_pair(base, frames, size, probes):
    images = {route: read_image(base, path) for route, path in frames.items()}
    if any(image.size != tuple(size) for image in images.values()):
        raise ValueError("Scene parity capture dimensions differ from the fixture")
    if len(probes) != 8 or any(probe["roi"][2:] != [4, 4] for probe in probes):
        raise ValueError("Scene parity requires eight 4×4 probes")

    foreground = {route: image.convert("RGB") for route, image in images.items()}
    results = []
    for probe in probes:
        roi, truth = prepare_probe(probe, base, size, False)
        x, y, width, height = roi
        guard = (x - 1, y - 1, x + width + 1, y + height + 1)
        observed, comparisons = {}, {}
        for route, image in images.items():
            bounds = foreground[route].crop(guard).getbbox()
            observed[route] = ([guard[0] + bounds[0], guard[1] + bounds[1], bounds[2] - bounds[0], bounds[3] - bounds[1]]
                               if bounds else None)
            samples = ((actual, expected, limit) for actual, (expected, limit) in zip(pixels(image, roi), truth))
            comparisons[f"{route}_vs_truth"] = compare(samples, roi, False)
        comparisons["scene_vs_game"] = compare_images(images["scene"], images["editor_source"], roi, False)
        results.append({"name": probe["name"], "roi": roi, "observed_rois": observed,
                        "truth_rgba8_row_major": [rgba for rgba, _ in truth], "comparisons": comparisons,
                        "pass": all(bounds == list(roi) for bounds in observed.values())
                        and all(row["over_limit_pixels"] == 0 for row in comparisons.values())})
    return results


def verify(manifest, base):
    results = []
    frames = manifest["frames"]
    if not isinstance(frames, dict) or not frames:
        raise ValueError("frames must be a nonempty object")
    for frame_name, frame in frames.items():
        routes = frame["routes"]
        if (not isinstance(routes, dict) or set(REQUIRED_ROUTES) - routes.keys()
                or routes.keys() - set(REQUIRED_ROUTES + OPTIONAL_ROUTES)):
            raise ValueError(f"{frame_name}: expected routes {REQUIRED_ROUTES}, optional {OPTIONAL_ROUTES}")
        transparent = frame.get("transparent", False)
        if type(transparent) is not bool or not frame["probes"]:
            raise ValueError(f"{frame_name}: expected boolean transparent and at least one probe")
        images = {route: read_image(base, path) for route, path in routes.items()}
        size = images["editor_source"].size
        runtime_routes = [route for route in REQUIRED_ROUTES + ("editor_cook",) if route in images]
        if any(images[route].size != size for route in runtime_routes):
            raise ValueError(f"{frame_name}: route image sizes differ: " +
                             str({route: images[route].size for route in runtime_routes}))
        full = (0, 0, *size)
        for left, right in combinations(runtime_routes, 2):
            results.append(compare_images(images[left], images[right], full, transparent,
                                          frame=frame_name, route=left, reference_route=right))
        names = set()
        for probe in frame["probes"]:
            name = probe["name"]
            if not isinstance(name, str) or not name or name in names:
                raise ValueError(f"{frame_name}: missing or duplicate probe name {name!r}")
            names.add(name)
            roi, truth = prepare_probe(probe, base, size, transparent)
            for route, image in images.items():
                route_roi = read_roi(probe.get("scene_roi", roi), image.size) if route == "scene" else roi
                if route_roi[2:] != roi[2:]:
                    raise ValueError(f"{frame_name}/{name}: Scene ROI dimensions differ from Game ROI")
                samples = ((actual, expected, limit) for actual, (expected, limit)
                           in zip(pixels(image, route_roi), truth))
                results.append(compare(samples, route_roi, transparent, frame=frame_name, route=route,
                                       probe=name, kind=probe["kind"]))
                if route == "scene":
                    results.append(compare_images(image, images["editor_source"], route_roi, transparent,
                                                  reference_roi=roi, frame=frame_name, route=route,
                                                  reference_route="editor_source", probe=name))
    return results


def self_test():
    # Literal specification values are separate from the formula and the capture pipeline.
    opaque = [(240, 0, 99, 255), (207, 0, 165, 255), (165, 0, 207, 255), (99, 0, 240, 255)]
    alpha = [(93, 0, 34, 255), (133, 0, 105, 255), (133, 0, 168, 255), (93, 0, 227, 255)]
    mixed = [(61, 0, 5, 255), (52, 0, 14, 255), (39, 0, 21, 255), (19, 0, 26, 255)]
    probes = []
    rows = []

    def add(kind, row, height=1, **options):
        y = len(rows)
        rows.extend([row] * height)
        probes.append({"name": f"{kind}-{y}", "kind": kind, "roi": [1, y, len(row), height], **options})

    for kind, sequence in (("opaque", opaque), ("alpha", alpha)):
        for direction in ("horizontal", "vertical"):
            for reverse in (False, True):
                order = sequence[::-1] if reverse else sequence
                if direction == "horizontal":
                    add(kind, order, 4, direction=direction, reverse=reverse)
                else:
                    y = len(rows)
                    rows.extend([[p] * 4 for p in order])
                    probes.append({"name": f"{kind}-{y}", "kind": kind, "roi": [1, y, 4, 4],
                                   "direction": direction, "reverse": reverse})
    add("mixed", mixed, 4)
    add("white", [(255, 255, 255, 255)] * 4)
    add("hard-clip", opaque[:2] + [BLACK, BLACK], 4)
    add("soft-clip", [(152, 152, 152, 255)])
    add("shadow", [(v, 0, 0, 255) for v in (99, 165, 207, 240)], local=[4, 1])
    add("outline", [(0, 240, 240, 255)])
    add("shadow-outline", [(34, 240, 240, 255), (165, 0, 0, 255), (207, 0, 0, 255), (240, 0, 0, 255)])

    def require(condition, message):
        if not condition:
            raise RuntimeError(message)

    with TemporaryDirectory() as directory:
        base = Path(directory)
        image = Image.new("RGBA", (6, len(rows)), BLACK)
        for y, row in enumerate(rows):
            for x, value in enumerate(row, start=1):
                image.putpixel((x, y), value)
        image.save(base / "capture.png")
        scene = Image.new("RGBA", (8, len(rows) + 1), BLACK)
        scene.paste(image, (2, 1))
        scene.save(base / "scene.png")
        coverage = Image.new("RGBA", image.size, (255, 255, 255, 128))
        coverage.save(base / "coverage.png")
        soft = next(probe for probe in probes if probe["kind"] == "soft-clip")
        probes.append({**soft, "name": "soft-control", "coverage_image": "coverage.png", "local": [2, 1]})
        probes.append({"name": "legacy", "kind": "exact", "roi": [1, 0, 4, 4], "reference": "capture.png"})
        for probe in probes:
            x, y, width, height = probe["roi"]
            probe["scene_roi"] = [x + 2, y + 1, width, height]
        capture_routes = dict.fromkeys(REQUIRED_ROUTES + OPTIONAL_ROUTES, "capture.png")
        capture_routes["scene"] = "scene.png"
        rgba = {"routes": capture_routes, "probes": probes}
        translucent = Image.new("RGBA", (4, 2))
        translucent.putdata([(19, 31, 47, a) for a in (32, 96, 159, 223)] * 2)
        translucent.save(base / "transparent.png")
        translucent.putdata([(255, 255, 255, a) for a in (32, 96, 159, 223)] * 2)
        translucent.save(base / "transparent-alt.png")
        alpha_frame = {"routes": dict.fromkeys(REQUIRED_ROUTES, "transparent.png"), "transparent": True,
                       "probes": [{"name": "alpha", "kind": "alpha", "roi": [0, 0, 4, 1]},
                                  {"name": "shadow", "kind": "shadow", "roi": [0, 1, 4, 1], "local": [4, 1]}]}
        alpha_frame["routes"]["player_cook"] = "transparent-alt.png"
        manifest = {"frames": {"opaque": rgba, "transparent": alpha_frame}}
        passed = verify(manifest, base)
        require(all(not result["different_pixels"] for result in passed), "reference pixels differ")

        image.putpixel((1, 0), (239, 0, 99, 255))
        image.putpixel((2, 0), (200, 0, 165, 255))
        clip_y = next(probe["roi"][1] for probe in probes if probe["kind"] == "hard-clip")
        image.putpixel((3, clip_y), (1, 0, 0, 255))
        image.save(base / "bad.png")
        capture_routes["player_cook"] = "bad.png"
        failed = verify(manifest, base)
        cooked = {result["probe"]: result for result in failed
                  if result["route"] == "player_cook" and "probe" in result}
        first = cooked["opaque-0"]
        require(first["max_rgba_delta"] == [7, 0, 0, 0] and first["different_pixels"] == 2
                and first["over_limit_pixels"] == 1 and first["first_difference"]["xy"] == [1, 0]
                and first["first_over_limit"]["xy"] == [2, 0], "difference statistics are incorrect")
        require(cooked[f"hard-clip-{clip_y}"]["over_limit_pixels"] == 1
                and cooked["legacy"]["over_limit_pixels"] == 2, "exact checks accepted a changed pixel")
        require(any(result["over_limit_pixels"] == 1 and result.get("reference_route") == "player_cook"
                    and result["route"] == "editor_source" for result in failed), "route parity missed a change")
    return {"status": "passed", "comparisons": len(passed), "mutated_capture_detected": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--manifest", type=Path, help="JSON manifest; image paths are relative to this file")
    mode.add_argument("--self-test", action="store_true", help="check literal spec pixels and rejection statistics")
    args = parser.parse_args()
    try:
        if args.self_test:
            print(json.dumps(self_test()))
            return 0
        results = verify(json.loads(args.manifest.read_text(encoding="utf-8-sig")), args.manifest.parent)
    except (OSError, ValueError, KeyError, TypeError, RuntimeError) as error:
        parser.exit(2, f"{parser.prog}: {error}\n")
    for result in results:
        print(json.dumps(result, ensure_ascii=True))
    failed = sum(result["over_limit_pixels"] > 0 for result in results)
    print(json.dumps({"status": "failed" if failed else "passed", "comparisons": len(results), "failed": failed}))
    return int(failed != 0)


if __name__ == "__main__":
    raise SystemExit(main())

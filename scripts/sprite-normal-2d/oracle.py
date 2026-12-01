"""Closed-form §2/§4 truth. All expectations are independent of rendered frames."""
from math import floor, sqrt

from PIL import ImageChops

from fixture import GEM, NORMAL, SIZE, require, texel

GRAY = lambda n: (n, n, n)
TABLE = {
    "FlipRotation": {
        (336, 180): GRAY(241), (320, 180): GRAY(198), (303, 180): GRAY(80),
        (289, 149): GRAY(0), (431, 180): GRAY(241), (448, 180): GRAY(197),
        (464, 180): GRAY(80), (384, 132): GRAY(241), (384, 116): GRAY(198),
        (384, 99): GRAY(80), (384, 227): GRAY(241), (384, 244): GRAY(197),
        (384, 260): GRAY(80),
    },
    "MixedOrder": {
        (300, 180): GRAY(80), (324, 180): (147, 222, 147), (332, 180): (177, 241, 177),
        (356, 160): (0, 177, 0), (364, 196): (229, 0, 0), (384, 196): (255, 0, 255),
    },
    "ScaleAndShadow": {
        (384, 100): GRAY(241), (384, 83): GRAY(241),
        (447, 180): GRAY(236), (464, 180): GRAY(216), (480, 180): GRAY(184),
        (384, 243): GRAY(239), (384, 260): GRAY(186), (367, 260): GRAY(104), (384, 276): GRAY(80),
        (320, 180): (0, 0, 241), (240, 180): GRAY(80), (224, 180): GRAY(80), (207, 180): GRAY(80),
    },
    "AtlasFallbackCompat": {
        (272, 180): GRAY(231), (256, 180): GRAY(143), (239, 180): GRAY(80),
        (367, 180): GRAY(230), (383, 180): GRAY(143), (400, 180): GRAY(80), (320, 260): GRAY(241),
    },
}
HUD = (16, 16, 216, 48)
TRANSPARENT = (289, 149)
SHADOW = ((240, 180), (224, 180), (207, 180))


def world(at):
    x, y = at
    return (x + 0.5 - 320) / 32, (180 - (y + 0.5)) / 32


def unit(vec):
    length = sqrt(sum(v * v for v in vec))
    return tuple(v / length for v in vec)


def srgb(value):
    value = min(1.0, max(0.0, value))
    encoded = 12.92 * value if value < 0.0031308 else 1.055 * value ** (1 / 2.4) - 0.055
    return floor(encoded * 255 + 0.5)


def signed(byte):
    return 0.0 if byte == 128 else byte * 2 / 255 - 1


def gem_normal(p, center, flip=(1, 1), rotation=False, scale=1.0, mirrored=False):
    x, y = (a - b for a, b in zip(p, center))
    if rotation:
        x, y = y, -x
    fx, fy = flip
    fx *= -1 if mirrored else 1
    tx, ty = floor(32 + 32 * x * fx), floor(32 - 32 * y * fy)
    if not (0 <= tx < 64 and 0 <= ty < 64 and texel(GEM, tx, ty)[3]):
        return None
    r, g, b, _ = texel(NORMAL, tx, ty)
    nx, ny, nz = unit((signed(r) * fx * scale, signed(g) * fy * scale, max(signed(b), 1e-4)))
    return ((-ny, nx, nz) if rotation else (nx, ny, nz)), (tx, ty), (r, g, b)


def illumination(p, light, height, *, normal=None, scale=1.0, occluded=False):
    direction = unit((light[0] - p[0], light[1] - p[1], height))
    cosine = None if normal is None else sum(a * b for a, b in zip(normal, direction))
    # All specified sample positions lie inside the inner radius. The hard
    # shadow affects point energy only, and scale blends E_flat with E_dir.
    energy = 0.0 if occluded else 0.8
    weight = 0.0 if cosine is None else min(1.0, scale)
    rgb = 0.08 + energy * ((1.0 - weight) + weight * max(0.0, cosine or 0.0))
    return rgb, direction, cosine


def within(p, center, size):
    return all(abs(a - b) < width / 2 for a, b, width in zip(p, center, size))


def wall_blocks(p):
    if p[0] >= -0.5:
        return False
    # Segment from (2,0) to P crosses the right face of the wall.
    y_at_face = p[1] * (2 - 0.5) / (2 - p[0])
    return abs(y_at_face) <= 1.0


def predicted(scene, at, *, variant=None):
    p = world(at)
    light, height = ((0, 0), 0.5) if scene == "AtlasFallbackCompat" else ((2, 0), 1.5)
    linear = [0.0, 0.0, 0.0]
    stack = []

    def blend(name, rgb=(1, 1, 1), alpha=1.0, *, sample=None, scale=1.0, shadow=False, unlit=False):
        normal = None if sample is None else sample[0]
        energy, direction, cosine = illumination(p, light, height, normal=normal, scale=scale, occluded=shadow)
        energy = 1.0 if unlit else energy
        for i in range(3):
            linear[i] = rgb[i] * energy * alpha + linear[i] * (1.0 - alpha)
        stack.append({"entity": name, "texel": sample and sample[1], "normal_rgb": sample and sample[2],
                      "N": normal, "L": direction, "dot": cosine, "irradiance": energy, "alpha": alpha})

    def gem(name, center, *, flip=(1, 1), rotation=False, scale=1.0, mirrored=False, **args):
        sample = gem_normal(p, center, flip, rotation, scale, mirrored)
        if sample is not None:
            blend(name, sample=None if variant == "flat" else sample, scale=scale, **args)

    if scene == "FlipRotation":
        gem("GemWest_FlipX", (0, 0), flip=(-1, 1), mirrored=variant == "mirrored")
        gem("GemEast_Identity", (4, 0))
        gem("GemNorth_FlipY", (2, 2), flip=(1, -1))
        gem("GemSouth_Rot90", (2, -2), rotation=True)
    elif scene == "MixedOrder":
        gem("BottomNormalGem", (0, 0))
        if within(p, (0.75, 0), (2.25, 1.5)):
            blend("MidTranslucentFlat", (0, 1, 0), 0.5)
        gem("TopNormalGem", (1.5, -0.5), rgb=(1, 0, 0))
        if within(p, (2, -0.5), (0.75, 0.75)):
            blend("TopUnlitBadge", (1, 0, 1), unlit=True)
    elif scene == "ScaleAndShadow":
        gem("GemScaleZero", (2, 2.5), scale=0)
        gem("GemScaleHalf", (4.5, 0), scale=0.5)
        gem("GemScaleDouble", (2, -2.5), scale=2)
        if within(p, (0, 0), (1, 2)):
            blend("ShadowWall", (0, 0, 1))
        gem("ShadowedGem", (-3, 0), shadow=wall_blocks(p))
    else:
        gem("AtlasGem", (-2, 0))
        gem("ScatterGem", (2, 0))
        if within(p, (0, -2.5), (1, 1)):
            blend("LegacyFlatFloor")
    return tuple(map(srgb, linear)), {"world": p, "stack": stack, "linear_rgb": linear}


def tolerance(want):
    return tuple(1 if v in (0, 255) else 2 for v in want)


def delta(actual, expected):
    return tuple(a - b for a, b in zip(actual, expected))


def compare_pixels(frame, scene, variant=None):
    require(frame.size == SIZE, f"capture size {frame.size}, expected {SIZE}")
    failures = []
    max_delta = 0
    for at, table in TABLE[scene].items():
        want, derivation = predicted(scene, at, variant=variant)
        actual = frame.getpixel(at)
        error = delta(actual, (*want, 255))
        max_delta = max(max_delta, *map(abs, error))
        if any(abs(d) > limit for d, limit in zip(error, (*tolerance(want), 1))):
            point = {"xy": at, "rgba": actual, "formula_rgb": want, "actual_minus_formula": error, "derivation": derivation}
            if variant is None:
                point.update(table_rgb=table, actual_minus_table=delta(actual, table))
            failures.append(point)

    # These assertions complement tolerance with the exact isolation/order invariants.
    strict = {TRANSPARENT: (0, 0, 0, 255)} if scene == "FlipRotation" else {}
    if scene == "FlipRotation" and variant == "flat":
        pixels = [frame.getpixel(at) for at in TABLE[scene] if at != TRANSPARENT]
        if len(set(pixels)) != 1:
            failures.append({"point": "flat fallback variance", "distinct_rgba": sorted(set(pixels))})
    if scene == "ScaleAndShadow":
        strict.update((at, (80, 80, 80, 255)) for at in SHADOW)
    if scene == "MixedOrder":
        red = frame.getpixel((364, 196))
        if red[1:3] != (0, 0):
            failures.append({"xy": (364, 196), "rgba": red, "point": "opaque top gem leaked green or blue"})
    for at, want in strict.items():
        actual = frame.getpixel(at)
        if actual != want:
            failures.append({"xy": at, "rgba": actual, "strict_rgba": want, "delta": delta(actual, want)})
    return {"samples": len(TABLE[scene]), "max_lsb": max_delta, "failure_points": failures}


def spec_discrepancies():
    result = []
    for scene, samples in TABLE.items():
        for at, table in samples.items():
            want, derivation = predicted(scene, at)
            error = delta(want, table)
            if any(error):
                result.append({"scene": scene, "xy": at, "table_rgb": table, "formula_rgb": want,
                               "formula_minus_table": error, "derivation": derivation,
                               "outside_tolerance": any(abs(d) > limit for d, limit in zip(error, tolerance(table)))})
    return result


def sample_diff(before, after, scene, limit=1):
    require(before.size == after.size == SIZE, "sample diff frames have different sizes")
    differences = [(at, before.getpixel(at), after.getpixel(at)) for at in TABLE[scene]]
    errors = [(at, a, b, delta(b, a)) for at, a, b in differences]
    return {"samples": len(errors), "max_lsb": max(abs(d) for _, _, _, error in errors for d in error),
            "failure_points": [{"xy": at, "before": a, "after": b, "delta": error}
                               for at, a, b, error in errors if max(map(abs, error)) > limit]}


def exact_diff(before, after, area=None):
    require(before.size == after.size, "exact diff frames have different sizes")
    if area is not None:
        before, after = before.crop(area), after.crop(area)
    difference = ImageChops.difference(before, after)
    bounds = difference.getbbox(alpha_only=False)
    if bounds is None:
        return {"changed_pixels": 0, "max_lsb": 0, "failure_points": []}
    x1, y1, x2, y2 = bounds
    x, y = next((x, y) for y in range(y1, y2) for x in range(x1, x2) if any(difference.getpixel((x, y))))
    origin = (0, 0) if area is None else area[:2]
    a, b = before.getpixel((x, y)), after.getpixel((x, y))
    return {"changed_pixels": sum(any(pixel) for pixel in difference.getdata()),
            "max_lsb": max(hi for _, hi in difference.getextrema()),
            "failure_points": [{"xy": (x + origin[0], y + origin[1]), "before": a, "after": b, "delta": delta(b, a)}]}


def hud(before, after):
    result = exact_diff(before, after, HUD)
    cyan = (0, 255, 255, 255)
    count = sum(pixel == cyan for pixel in before.crop(HUD).getdata())
    result["cyan_pixels"] = count
    if count == 0:
        result["failure_points"].append({"point": "HUD has no cyan stroke peak"})
    if before.getpixel((324, 180)) == after.getpixel((324, 180)):
        result["failure_points"].append({"xy": (324, 180), "point": "light toggle control pixel did not change"})
    return result

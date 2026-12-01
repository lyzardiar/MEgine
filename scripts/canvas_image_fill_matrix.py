"""Exhaustive fill cases and a pixel oracle derived from the design's UV rules."""
from itertools import product
from math import atan2, pi


MATRIX_REPLAY = "repros/fill_matrix_events.ron"
METHODS = ("Horizontal", "Vertical", "Radial90", "Radial180", "Radial360")
AMOUNTS = (0.0, 0.25, 0.5, 1.0)
WIDTH, HEIGHT = 18, 44
RADIAL = {
    # Pivot coordinates, half-axis scale, clockwise starting angle in quarter turns.
    "Radial90": (
        (0, 1, 1, 1, 3), (0, 0, 1, 1, 0), (1, 0, 1, 1, 1), (1, 1, 1, 1, 2),
    ),
    "Radial180": (
        (0.5, 1, 0.5, 1, 2), (0, 0.5, 1, 0.5, 3), (0.5, 0, 0.5, 1, 0), (1, 0.5, 1, 0.5, 1),
    ),
    "Radial360": (
        (0.5, 0.5, 0.5, 0.5, 1), (0.5, 0.5, 0.5, 0.5, 0),
        (0.5, 0.5, 0.5, 0.5, 3), (0.5, 0.5, 0.5, 0.5, 2),
    ),
}


def variants():
    for method in METHODS:
        if method in RADIAL:
            for origin, clockwise in product(range(4), (True, False)):
                yield method, origin, clockwise
        else:
            for origin in range(2):
                yield method, origin, True


def cases():
    for row, amount in enumerate(AMOUNTS):
        for col, (method, origin, clockwise) in enumerate(variants()):
            direction = "CW" if clockwise else "CCW"
            name = f"Matrix_{method}_{origin}_{direction}_{int(amount * 100):03}"
            yield name, (632 + col * 22, 492 + row * 54, WIDTH, HEIGHT), (method, origin, amount, clockwise)


def covered(u, v, method, origin, amount, clockwise):
    if amount in (0.0, 1.0):
        return bool(amount)
    if method not in RADIAL:
        progress = (u, 1 - u)[origin] if method == "Horizontal" else (1 - v, v)[origin]
        if abs(progress - amount) > 0.02:
            return progress < amount
        return None
    cx, cy, sx, sy, start = RADIAL[method][origin]
    sweep = {"Radial90": 1, "Radial180": 2, "Radial360": 4}[method]
    angle = atan2((v - cy) / sy, (u - cx) / sx) / (pi / 2)
    distance = (angle - start) % 4 if clockwise else (start + sweep - angle) % 4
    end = sweep * amount
    # Avoid rasterization-sensitive pixels at either limiting ray.
    if min(distance, 4 - distance, abs(distance - end)) > 0.035:
        return distance < end
    return None


def samples(box, config):
    x, y, width, height = box
    for px, py in product((2, 6, 11, 15), (4, 10, 17, 26, 33, 39)):
        u, v = (px + 0.5) / width, (py + 0.5) / height
        inside = covered(u, v, *config)
        if inside is not None:
            quadrant = 2 * (v >= 0.5) + (u >= 0.5) if inside else None
            yield (x + px, y + py), quadrant


def click_frames():
    for index, (name, box, config) in enumerate(cases(), 1):
        # Press the empty region whenever possible, so hit-testing cannot rely on the mesh.
        points = list(samples(box, config))
        ((x, y), _) = next((sample for sample in points if sample[1] is None), points[0])
        yield f"M{index}", name, x, y


def replay():
    rows = [
        f'        (input: "[Press({x}, {y}), Release({x}, {y})]", checks: [(id: "{step}", clicks: [("{name}", 1)])]),'
        for step, name, x, y in click_frames()
    ]
    return "\n".join(("CanvasAcceptance(", "    frames: [", *rows, "    ],", ")", ""))

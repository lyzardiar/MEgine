"""Build or read-only audit the original MEngine Abyssal Garden sample."""

import argparse
import json
import math
import random
import struct
import sys
import uuid
from collections import Counter
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1] / "assets" / "abyssal-garden"
SEED = 20261129
IMPORTERS = {".mscene": "scene", ".glb": "model", ".mmat": "material", ".png": "texture", ".hdr": "texture"}
CAMERAS = (
    ((-4.0, 5.2, 16.0), (1.5, 8.8, -18.0)),
    ((-22.0, 3.8, 4.0), (-14.0, 12.5, -20.0)),
    ((0.5, 4.4, 8.0), (0.0, 9.6, -18.0)),
    ((6.5, 4.2, -26.0), (16.5, 6.8, -47.0)),
)
SUN = (0.280491, 0.911597, -0.300526)


def json_file(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def asset_path(folder, name, extension):
    return f"Assets/{folder}/{name}{extension}"


def guid_for(path):
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"mengine/abyssal-garden/{path.as_posix()}"))


def unit(vector):
    return np.asarray(vector) / np.maximum(np.linalg.norm(vector, axis=-1, keepdims=True), 1e-9)


def rotation_to(source, destination):
    return unit((*np.cross(source, destination), 1 + np.dot(source, destination))).round(8).tolist()


def camera_rotation(eye, at):
    x, y, z = unit(np.subtract(at, eye))
    yaw, pitch = math.atan2(-x, -z) / 2, math.asin(y) / 2
    sy, cy, sp, cp = math.sin(yaw), math.cos(yaw), math.sin(pitch), math.cos(pitch)
    return [sp * cy, sy * cp, -sy * sp, cy * cp]


class Mesh:
    """One indexed primitive. Surfaces have separate UV seams and shared interior vertices."""

    def __init__(self):
        self.surfaces = []

    def grid(self, rows, cols, point, reverse=False, uv_scale=(1, 1)):
        vertices = [point(i / rows, j / cols) for i in range(rows + 1) for j in range(cols + 1)]
        uv = [(j / cols * uv_scale[0], i / rows * uv_scale[1]) for i in range(rows + 1) for j in range(cols + 1)]
        stride = cols + 1
        faces = []
        for i in range(rows):
            for j in range(cols):
                a = i * stride + j
                b, c = a + 1, a + stride
                faces.extend(((a, c, b), (b, c, c + 1)))
        self.add(vertices, uv, np.asarray(faces)[:, ::-1] if reverse else faces)

    def add(self, vertices, uvs, faces):
        self.surfaces.append((np.asarray(vertices, dtype="<f4"), np.asarray(uvs, dtype="<f4"), np.asarray(faces, dtype="<u4")))

    def tube(self, centers, radii, sides, phase=0, oval=1, reverse=False):
        frames = []
        for i, center in enumerate(centers):
            direction = unit(centers[min(i + 1, len(centers) - 1)] - centers[max(0, i - 1)])
            axis = unit(np.cross(direction, (0, 0, 1) if abs(direction[2]) < .96 else (1, 0, 0)))
            frames.append((axis, np.cross(axis, direction)))

        def point(u, v):
            i = round(u * (len(centers) - 1))
            a = v * math.tau + phase
            x, z = frames[i]
            return centers[i] + radii[i] * (math.cos(a) * x + oval * math.sin(a) * z)

        self.grid(len(centers) - 1, sides, point, reverse)

    def write(self, path):
        points = np.concatenate([p for p, _, _ in self.surfaces])
        uv = np.concatenate([u for _, u, _ in self.surfaces])
        face_list, offset = [], 0
        for vertices, _, faces in self.surfaces:
            face_list.append(faces + offset)
            offset += len(vertices)
        faces = np.concatenate(face_list)
        a, b, c = points[faces[:, 0]], points[faces[:, 1]], points[faces[:, 2]]
        raw = np.cross(b - a, c - a)
        nondegenerate = np.linalg.norm(raw, axis=1) > 1e-8
        faces, raw = faces[nondegenerate], raw[nondegenerate]
        normal = np.zeros_like(points)
        for corner in faces.T:
            np.add.at(normal, corner, raw)
        # Repair unused pole vertices so all accessor normals are finite and normalized.
        normal[np.linalg.norm(normal, axis=1) < 1e-8] = (0, 1, 0)
        normal = unit(normal).astype("<f4")
        indices = np.ascontiguousarray(faces.reshape(-1), dtype="<u4")
        arrays = (points, normal, uv, indices)
        payload = b"".join(arr.tobytes() for arr in arrays)
        views, accessors = [], []
        offset = 0
        for index, (arr, kind) in enumerate(zip(arrays, ("VEC3", "VEC3", "VEC2", "SCALAR"))):
            views.append(dict(buffer=0, byteOffset=offset, byteLength=arr.nbytes, target=34963 if index == 3 else 34962))
            accessors.append(dict(bufferView=index, componentType=5125 if index == 3 else 5126, count=len(arr), type=kind))
            offset += arr.nbytes
        accessors[0].update(min=points.min(axis=0).tolist(), max=points.max(axis=0).tolist())
        document = {
            "asset": {"version": "2.0", "generator": "MEngine Abyssal Garden"},
            "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
            "meshes": [{"name": path.stem, "primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}, "indices": 3}]}],
            "buffers": [{"byteLength": len(payload)}], "bufferViews": views, "accessors": accessors,
        }
        header = json.dumps(document, separators=(",", ":")).encode()
        header += b" " * (-len(header) % 4)
        path.write_bytes(struct.pack("<4sII", b"glTF", 2, 28 + len(header) + len(payload))
                         + struct.pack("<I4s", len(header), b"JSON") + header
                         + struct.pack("<I4s", len(payload), b"BIN\0") + payload)


def bed(x, z):
    path_x = 1.5 + 14 / (1 + math.exp((z + 34) / 6))
    bank = min(1.0, ((x - path_x) / 25) ** 2)
    ripple = .12 * math.sin(.62 * x + .27 * z) + .10 * math.sin(.31 * z - .13 * x)
    shelf = .7 * bank * (.55 + .45 * math.sin(x * .28 - z * .19))
    ramp = .48 / (1 + math.exp((z + 30) / 6))
    drop = min(1.0, max(0, (max(abs(x) - 43, -z - 57, z - 33)) / 16))
    return 2.41 + ripple + shelf + ramp - 2.36 * drop ** 2


def ground():
    mesh = Mesh()

    def point(u, v):
        x, z = (v - .5) * 120, u * 120 - 68
        return (x, bed(x, z), z)

    mesh.grid(180, 180, point, uv_scale=(26, 26))
    return mesh


def stone(mesh, center, size, seed, rows=18, cols=32):
    """Stratified irregular ellipsoid. Periodic deformation keeps the longitude seam closed."""
    phase = seed * .723

    def point(u, v):
        a, b = math.pi * u, math.tau * v
        x, y, z = math.sin(a) * math.cos(b), math.cos(a), math.sin(a) * math.sin(b)
        layers = .065 * math.sin(25 * y + 3 * x + phase)
        cracks = .12 * math.sin(9 * x - 2 * y + 4 * z + phase) * math.sin(7 * z + 3 * y)
        facets = .12 * math.sin(4 * x + 3 * y - 5 * z + phase) + .03 * math.sin(33 * z + 7 * y)
        r = 1 + layers + cracks + facets
        return (center[0] + size[0] * (r * x + .15 * y),
                center[1] + size[1] * (y + .13 * math.sin(5 * x + z + phase) * (1 - y * y)),
                center[2] + size[2] * (r * z - .12 * y))

    mesh.grid(rows, cols, point, reverse=True, uv_scale=(3, 2))


def ridge(mesh, points, radial_width, depth, seed, rows, cols):
    """Rock buttress swept through the sill and over the vaulted opening."""
    points = np.asarray(points, dtype=float)
    us = np.linspace(0, 1, len(points))
    tangents = np.gradient(points[:, :2], axis=0)

    def point(u, v):
        a = math.tau * v
        p = np.array([np.interp(u, us, points[:, k]) for k in range(3)])
        dx, dy = unit([np.interp(u, us, tangents[:, k]) for k in range(2)])
        noise = .50 * math.sin(13 * u + seed + 3 * math.cos(a)) + .24 * math.sin(46 * u - 5 * a) + .13 * math.sin(122 * u + 8 * a)
        # Keep the inner silhouette clean and let the buttresses break outward.
        r = math.cos(a) * (radial_width + noise * (.42 if math.cos(a) < 0 else 1))
        p += (-dy * r, dx * r, -(depth + .5 * noise) * math.sin(a))
        return p

    mesh.grid(rows, cols, point, uv_scale=(4, 12))


def rock_arch():
    mesh = Mesh()
    side = [(-12.5, y, -18) for y in (-2.5, .5, 3, 5.2, 7.3, 9.1)]
    crown = [(12.5 * -math.cos(a), 9.1 + 9.35 * math.sin(a), -18 + .28 * math.sin(3 * a))
             for a in np.linspace(0, math.pi, 31)[1:-1]]
    ridge(mesh, side + crown + [(-x, y, z) for x, y, z in reversed(side)], 2.15, 3.35, 3, 176, 80)
    stone(mesh, (-13.6, 4.0, -17.3), (3.4, 5.3, 3.4), 3, 21, 32)
    stone(mesh, (13.9, 4.5, -18.7), (3.9, 5.9, 3.6), 9, 20, 28)
    return mesh


def purple_cave():
    mesh = Mesh()
    # Successive arches, offset toward the northeast, create a navigable, darkening tunnel.
    for index, (x, z) in enumerate(((16.55, -47), (17.4, -50.8), (18.8, -54.7), (20.4, -58.4))):
        y = 7.6 - index * .15
        side = [(x - 8.45 + index * .28, h, z) for h in (-2, 1, 3, 5.3, y)]
        crown = [(x - (8.45 - index * .28) * math.cos(a), y + 6.3 * math.sin(a), z + .8 * math.sin(a))
                 for a in np.linspace(0, math.pi, 22)[1:-1]]
        ridge(mesh, side + crown + [(2 * x - p, h, q) for p, h, q in reversed(side)], 1.65, 2.34, index + 4, 74, 42)
    for i, (center, size) in enumerate((
        ((18.3, 16.5, -47.3), (10.4, 6.5, 5.2)),
        ((25.7, 12.7, -45.5), (5.1, 10.0, 6.0)),
        ((28.8, 9.0, -52.1), (5.8, 9.1, 7.7)),
        ((10.0, 9.5, -52.0), (3.5, 8.5, 7.0)),
        ((20.0, 14.7, -56.2), (9.0, 5.8, 5.4)),
        ((22.1, 7.0, -62), (9.1, 8.8, 3.7)),
    )):
        stone(mesh, center, size, i + 12, 29, 44)
    return mesh


def fluke():
    mesh = Mesh()
    stone(mesh, (0, .45, 0), (1.65, .77, 1.7), 18, 19, 32)
    centers = np.array([(0, .1, .06), (.05, .9, .02), (.32, 2.0, -.12), (.45, 3.3, -.46), (.25, 4.6, -.82), (.05, 5.1, -.74)])
    mesh.tube(centers, [1.15, .82, .67, .69, .98, 1.13], 28, oval=.64)
    for side in (1, -1):
        def fin(u, v):
            a = math.tau * v
            x = side * (.08 + 4.15 * u)
            y = 4.63 + 1.15 * u + 1.55 * u ** 2
            z = -.73 - .96 * u + .4 * math.sin(math.pi * u)
            width = (.72 + .62 * math.sin(math.pi * u)) * (1 - u) + .025
            return (x + side * .15 * math.sin(a) * width,
                    y + width * (.30 * math.cos(a) + .38 * math.sin(a)),
                    z + width * 1.15 * math.cos(a))
        mesh.grid(42, 36, fin, reverse=side > 0, uv_scale=(2, 2))
    return mesh


def rock_cluster(seed, cliff=False):
    mesh = Mesh()
    stone(mesh, (0, 0, 0), (1, 1, 1), seed, 21, 34)
    stone(mesh, (-.65, -.23, .24), (.64, .71, .62), seed + 1, 18, 24)
    stone(mesh, (.54, -.54, -.23), (.65, .41, .54), seed + 3, 15, 22)
    if cliff:
        stone(mesh, (.23, .53, -.36), (.66, .61, .72), seed + 2, 14, 24)
    return mesh


def kelp(seed, height, leaves):
    rng = random.Random(seed)
    mesh = Mesh()
    for branch in range(3):
        phase = branch * math.tau / 3 + rng.uniform(-.3, .3)
        h = height * (1 - .07 * branch)

        def stem(t):
            return np.array((.44 * t * math.cos(phase + 6 * t) + h * .13 * t ** 2,
                             h * t,
                             .45 * t * math.sin(phase + 6 * t) - h * .10 * t ** 2))

        ts = np.linspace(0, 1, 24)
        mesh.tube(np.array([stem(t) for t in ts]), .024 + .11 * (1 - ts), 5)
        for i in range(leaves // 3):
            t = .10 + .889 * (i + rng.random()) / (leaves // 3)
            base = stem(t)
            angle = phase + i * 2.399 + rng.uniform(-.26, .26)
            direction = np.array((math.cos(angle), .7 + rng.random() * .6, math.sin(angle)))
            across = np.array((-math.sin(angle), .18, math.cos(angle)))
            length = rng.uniform(1.1, 2.5) * (.6 + .4 * math.sin(math.pi * t)) * (1.12 if branch == 0 else .86)
            width = rng.uniform(.17, .40)
            curl = rng.uniform(-.8, .8)

            def blade(u, v):
                waviness = 1 + .18 * math.sin(u * 21 + phase)
                half = width * (.05 + math.sin(math.pi * u) ** .85) * waviness
                tip = base + length * (direction * u + np.array((.20, -.29, -.12)) * u * u)
                return tip + across * (2 * v - 1) * half + np.array((0, 1, 0)) * curl * math.sin(math.pi * u) * (2 * v - 1) ** 2 * .27

            mesh.grid(5, 1, blade)
    return mesh


def tendrils():
    mesh = Mesh()
    rng = random.Random(19)
    for i in range(18):
        x, z = rng.uniform(-2, 2), rng.uniform(-.8, .8)
        length, phase = rng.uniform(.65, 3.15), rng.random() * math.tau
        centers = np.array([(x + .15 * math.sin(phase + 6 * t), -t * length, z + .17 * math.cos(phase + 7 * t))
                            for t in np.linspace(0, 1, 8)])
        mesh.tube(centers, np.linspace(.058, .009, len(centers)), 4)
        for t in (.2, .45, .65, .83):
            mesh.grid(3, 1, lambda u, v: (x + .55 * u * math.cos(phase + 5 * t),
                                         -length * t - u * .38 + (v - .5) * .19 * math.sin(math.pi * u),
                                         z + .45 * u * math.sin(phase + 5 * t)))
    return mesh


def turf(seed):
    rng = random.Random(seed)
    mesh = Mesh()
    for _ in range(112):
        angle = rng.uniform(0, math.tau)
        r = 1.65 * math.sqrt(rng.random())
        x, z = math.sin(angle) * r, math.cos(angle) * r
        h = rng.uniform(.12, .66) * (1 - r / 3.6)
        bend = rng.uniform(.17, .55)
        width = rng.uniform(.036, .105)
        dx, dz = math.cos(angle), math.sin(angle)
        mesh.grid(4, 1, lambda u, v: (x + bend * u ** 2 * dx + (v - .5) * dz * width * (1 - .97 * u),
                                     h * (u - .24 * u ** 3),
                                     z + bend * u ** 2 * dz - (v - .5) * dx * width * (1 - .97 * u)))
    return mesh


def sponges():
    mesh = Mesh()
    barrels = ((0, 0, 1.42, .43), (.76, .15, .93, .30), (-.64, .31, .78, .29), (-.16, -.54, 1.09, .38))
    for i, (x, z, h, r) in enumerate(barrels):
        profile = ((.0, .69), (.24, .96), (.59, 1.06), (.88, .94), (1.0, .86), (.99, .61), (.74, .53), (.33, .35))

        def point(u, v):
            fraction, width = profile[round(u * (len(profile) - 1))]
            a = math.tau * v
            radius = r * width * (1 + .12 * math.sin(7 * a + i) + .055 * math.sin(13 * a + 3 * fraction))
            return (x + radius * math.cos(a) + (x + .15) * .27 * fraction,
                    fraction * h + .055 * math.sin(3 * a + i) * fraction,
                    z + radius * math.sin(a) + z * .21 * fraction)

        mesh.grid(len(profile) - 1, 20, point)
        stone(mesh, (x + x * .08, h * .29, z + z * .06), (r * .40, .06, r * .4), i, 5, 10)
    return mesh


def coral():
    mesh = Mesh()
    rng = random.Random(73)
    for i in range(8):
        a = i * 2.399
        end = np.array((math.cos(a) * rng.uniform(.40, 1.05), rng.uniform(.66, 1.62), math.sin(a) * .57))
        centers = np.array([end * t + np.array((-.1, .17, .03)) * math.sin(math.pi * t) for t in np.linspace(0, 1, 6)])
        mesh.tube(centers, np.linspace(.105, .019, 6), 6)
        for j in range(3):
            base = centers[j + 2]
            a += rng.uniform(.84, 2.2)
            tip = base + np.array((math.cos(a) * .43, rng.uniform(.24, .62), math.sin(a) * .38))
            mesh.tube(np.array((base, base * .42 + tip * .58, tip)), [.059, .045, .012], 5)
            split = base * .30 + tip * .70
            mesh.tube(np.array((split, split + (.23 * math.sin(a), .23, .19 * math.cos(a)))), [.034, .009], 4)
    return mesh


def manta():
    mesh = Mesh()
    stone(mesh, (0, 0, -.22), (.74, .18, 1.22), 6, 10, 16)
    for side in (-1, 1):
        def wing(u, v):
            chord = (1 - u) ** .72
            x = side * (.10 + 3.1 * u)
            y = .23 * math.sin(.5 * math.pi * u) + .21 * u ** 3 + .24 * math.sin(math.pi * v) * chord
            z = (v - .42) * 2.46 * chord + .62 * u ** 2
            return (x, y, z)
        mesh.grid(12, 9, wing, reverse=side > 0)
        centers = np.array([(side * .34, -.02, -.9), (side * .44, .04, -1.24), (side * .51, .08, -1.39)])
        mesh.tube(centers, [.135, .092, .02], 7)
    centers = np.array([(.17 * math.sin(3 * t), .03 + .17 * t ** 2, .51 + 2.92 * t) for t in np.linspace(0, 1, 12)])
    mesh.tube(centers, np.linspace(.10, .009, 12), 7)
    return mesh


def school():
    mesh = Mesh()
    rng = random.Random(733)
    for _ in range(32):
        x, y, z = rng.uniform(-3.2, 3.2), rng.uniform(-.92, .98), rng.uniform(-1.7, 1.7)
        s = rng.uniform(.11, .22)
        vertices = [(x - 2 * s, y, z), (x, y + .65 * s, z), (x + 1.10 * s, y, z),
                    (x, y - .65 * s, z), (x, y, z + .28 * s), (x, y, z - .28 * s),
                    (x + 2.1 * s, y + s * .67, z), (x + 2.1 * s, y - s * .67, z)]
        faces = [(a, b, 4) for a, b in ((0, 1), (1, 2), (2, 3), (3, 0))]
        faces += [(b, a, 5) for a, b, _ in faces] + [(2, 6, 7)]
        mesh.add(vertices, [(0, .5), (.5, 0), (.7, .5), (.5, 1), (.5, .5), (.5, .5), (1, 0), (1, 1)], faces)
    return mesh


def canopy():
    mesh = Mesh()
    # The visual backdrop extends beyond the playable seabed to keep its edge out of view.
    mesh.grid(12, 16, lambda u, v: (236 * (v - .5), .28 * math.sin(18 * u + 4 * v) * math.sin(13 * v), 222 * u - 156),
              reverse=True, uv_scale=(11, 11))
    return mesh


def shaft(bottom_width, top_width):
    mesh = Mesh()

    def ribbon(u, v):
        width = bottom_width * (1 - u) + top_width * u
        return ((v - .5) * width, u, .19 * width * math.sin(math.pi * v))

    mesh.grid(12, 12, ribbon)
    return mesh


def glints():
    rng = random.Random(77)
    mesh = Mesh()
    for i in range(64):
        x, y, z = rng.uniform(-2.5, 2.5), rng.uniform(0, 6), rng.uniform(-2.5, 2.5)
        size = rng.uniform(.018, .052) * (2.1 if i % 8 == 0 else 1)
        mesh.grid(1, 1, lambda u, v: (x + size * (2 * v - 1), y + size * (2 * u - 1), z))
        mesh.grid(1, 1, lambda u, v: (x, y + size * (2 * u - 1), z + size * (2 * v - 1)))
    return mesh


def build_models():
    models = {
        "seabed_basin": ground(),
        "hero_rock_arch": rock_arch(),
        "hero_purple_cave": purple_cave(),
        "hero_stone_fluke": fluke(),
        "cliff_wall_modular_a": rock_cluster(13, cliff=True),
        "boulder_cluster_a": rock_cluster(29),
        "boulder_cluster_b": rock_cluster(91),
        "kelp_column_tall_a": kelp(11, 20, 186),
        "kelp_column_tall_b": kelp(12, 19, 174),
        "kelp_column_med": kelp(18, 12, 165),
        "kelp_column_hybrid_purple": kelp(21, 15, 123),
        "cave_tendril_cluster": tendrils(),
        "ground_turf_magenta_a": turf(23),
        "ground_turf_magenta_b": turf(24),
        "sponge_barrel_cluster": sponges(),
        "coral_branch_cluster": coral(),
        "manta_glider": manta(),
        "fish_school_cluster": school(),
        "water_surface_canopy": canopy(),
        "light_shaft_sheet_wide": shaft(7.4, 2.0),
        "light_shaft_sheet_narrow": shaft(4.8, 1.25),
        "plankton_glint_cloud": glints(),
    }
    for name, mesh in models.items():
        mesh.write(ROOT / "Models" / f"{name}.glb")


def png(name, pixels):
    Image.fromarray(np.clip(pixels * 255 + .5, 0, 255).astype("uint8")).save(ROOT / "Textures" / f"{name}.png")


def normal_map(height, strength):
    dx = (np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)) * strength
    dy = (np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)) * strength
    return unit(np.stack((-dx, dy, np.ones_like(dx)), axis=-1)) * .5 + .5


def texture_grid(size):
    return np.meshgrid((np.arange(size) + .5) / size, (np.arange(size) + .5) / size)


def tile_noise(u, v, cells, rng):
    values = rng.random((cells, cells))
    x, y = np.floor(u * cells).astype(int), np.floor(v * cells).astype(int)
    s, t = u * cells - x, v * cells - y
    s, t = s * s * (3 - 2 * s), t * t * (3 - 2 * t)
    ab = values[y, x] * (1 - s) + values[y, (x + 1) % cells] * s
    cd = values[(y + 1) % cells, x] * (1 - s) + values[(y + 1) % cells, (x + 1) % cells] * s
    return ab * (1 - t) + cd * t


def build_textures():
    rng = np.random.default_rng(SEED)
    u, v = texture_grid(1024)
    x, y = u * math.tau, v * math.tau
    s = np.sin
    fine = rng.random(x.shape) - .5
    broad, detail = tile_noise(u, v, 7, rng), tile_noise(u, v, 37, rng)
    moss = np.clip(1.9 * broad + .37 * detail - .82, 0, 1) ** 2
    ripples = s(6 * y + x + 3.1 * broad + 1.30 * detail) * (.23 + .77 * (1 - moss))
    sediment = .44 + .13 * broad + .13 * detail + .04 * ripples + .15 * fine
    sand_color = sediment[..., None] * np.asarray((1.14, 1.06, .90))
    sand_color = sand_color * (1 - moss[..., None] * .88) + moss[..., None] * np.asarray((.13, .24, .16))
    png("sand_moss_base", sand_color)
    png("sand_ripple_normal", normal_map(.28 * ripples + .45 * moss + .55 * detail + fine * .21, 1.5))

    fault = y + .24 * broad + .14 * s(2 * x + y) + .10 * detail
    grain = .32 + .26 * broad + .19 * detail + .04 * s(5 * fault + .7 * s(3 * x)) + .065 * fine
    strata = .72 + .24 * detail + .08 * s(11 * fault + x)
    weathered = (grain * strata)[..., None] * np.asarray((1.09, 1.12, 1.12))
    weathered += moss[..., None] * np.asarray((.15, .28, .09))
    png("basalt_strata_base", weathered)
    png("basalt_fissure_normal", normal_map(2.9 * grain + 1.6 * detail + .7 * strata + fine * .11, 1.7))
    png("basalt_orm", np.stack((.65 + .35 * strata, .59 + .29 * strata, np.full_like(grain, .05)), axis=-1))
    pores = tile_noise(u, v, 67, rng)
    pitted = 1 - .85 * np.clip((.52 - pores) * 2.8, 0, 1) ** 2
    png("sponge_pores", (.64 + .36 * detail[..., None]) * pitted[..., None] * np.ones(3))

    u, v = texture_grid(1024)
    spine = np.exp(-((u - .5) * 42) ** 2)
    veins = np.maximum(0, s((v * 19 - np.abs(u - .5) * 4) * math.tau)) ** 8
    flecks = .045 * s(math.tau * (37 * v + 17 * u)) * s(math.tau * (19 * v - 48 * u))
    leaf = .66 + .13 * veins + .17 * spine + flecks
    serration = .025 + .025 * (1 + s(math.tau * 17 * v)) * .5
    alpha = np.clip((np.minimum(u, 1 - u) - serration) * 127 + .5, 0, 1)
    png("kelp_veined_rgba", np.stack((leaf, .9 * leaf, .67 * leaf, alpha), axis=-1))

    u, v = texture_grid(512)
    drift = tile_noise(u, v, 7, rng)
    flow = s(math.tau * (4 * u + 3 * v + drift * .67))
    stream = s(math.tau * (5 * v - 2 * u + .42 * s(2 * math.tau * u) + drift * .89))
    focus = np.exp(-20 * (flow + .43 * stream) ** 2) * (.42 + .58 * drift)
    tint = .24 + .74 * focus
    png("water_caustics", tint[..., None] * np.asarray((.29, .72, .81)) + np.asarray((.015, .12, .17)))
    beam = s(math.pi * u) ** 2.2 * np.clip(np.minimum(v, 1 - v) / .16, 0, 1) ** 1.6
    beam *= .94 + .06 * s(38 * u + 8 * v)
    png("beam_falloff_rgba", np.dstack((np.ones_like(beam), np.ones_like(beam), np.ones_like(beam), beam)))
    glint = np.exp(-17 * ((u - .5) ** 2 + (v - .5) ** 2)) * np.clip(1.6 - 3.25 * np.hypot(u - .5, v - .5), 0, 1)
    png("plankton_glint_rgba", np.dstack((np.ones_like(glint), np.ones_like(glint), np.ones_like(glint), glint)))
    emit = .20 + .72 * np.clip(v * 1.1, 0, 1) + .08 * s(math.tau * 7 * u)
    png("turf_emission", emit[..., None] * np.asarray((1, .47, .89)))
    build_hdri()


def build_hdri():
    width, height = 2048, 1024
    u, v = np.meshgrid((np.arange(width) + .5) / width, (np.arange(height) + .5) / height)
    p, a = v * math.pi, (u - .5) * math.tau
    directions = np.stack((np.cos(a) * np.sin(p), np.cos(p), np.sin(a) * np.sin(p)), axis=-1)
    sun = np.clip(directions @ np.asarray(SUN), 0, 1)
    sky = np.clip(1 - v * 2, 0, 1) ** .85
    horizon = np.exp(-((v - .48) * 4.3) ** 2)
    water = .78 + .22 * np.sin(15 * a + 12 * p) * np.sin(19 * p + 6 * a)
    rgb = np.asarray((.006, .032, .065)) + horizon[..., None] * (.01, .087, .15)
    rgb += (sky * water)[..., None] * (.092, .51, .63)
    rgb += (sun ** 85)[..., None] * (.55, 1.34, 1.39)
    peak = rgb.max(axis=-1)
    _, exponent = np.frexp(peak)
    scale = np.ldexp(256.0, -exponent)
    rgbe = np.concatenate(((rgb * scale[..., None]).astype("uint8"), (exponent + 128)[..., None].astype("uint8")), axis=-1)
    with (ROOT / "Textures" / "abyssal_water_2k.hdr").open("wb") as out:
        out.write(f"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {height} +X {width}\n".encode("ascii"))
        for row in rgbe:
            out.write(bytes((2, 2, width // 256, width % 256)))
            for channel in row.T:
                for start in range(0, width, 128):
                    out.write(b"\x80" + channel[start:start + 128].tobytes())


def build_materials():
    tex = lambda name: asset_path("Textures", name, ".png")
    basalt = dict(base_color_texture=tex("basalt_strata_base"), normal_texture=tex("basalt_fissure_normal"),
                  metallic_roughness_texture=tex("basalt_orm"), normal_scale=.86)
    leaf = dict(surface="cutout", double_sided=True, alpha_cutoff=.42, base_color_texture=tex("kelp_veined_rgba"))
    materials = {
        "seabed_sand_moss_pbr": dict(base_color=[.28, .42, .40, 1], roughness=.84,
                                    base_color_texture=tex("sand_moss_base"), normal_texture=tex("sand_ripple_normal")),
        "basalt_arch_rock_pbr": dict(base_color=[.24, .33, .35, 1], roughness=.84, **basalt),
        "cave_basalt_violet_pbr": dict(base_color=[.19, .14, .27, 1], roughness=.82, **basalt),
        "stone_fluke_caustic_pbr": dict(base_color=[.43, .65, .66, 1], roughness=.64, emissive=[.014, .038, .039],
                                       normal_texture=tex("basalt_fissure_normal"), normal_scale=.6),
        "kelp_emerald_cutout": dict(base_color=[.29, .54, .17, 1], roughness=.53, emissive=[.03, .056, .016],
                                    emissive_texture=tex("kelp_veined_rgba"), **leaf),
        "kelp_violet_cutout": dict(base_color=[.38, .22, .52, 1], roughness=.55, emissive=[.058, .015, .086], **leaf),
        "magenta_turf_emissive": dict(base_color=[.78, .10, .49, 1], surface="cutout", double_sided=True, alpha_cutoff=.38,
                                     emissive=[.56, .041, .37], emissive_strength=1.6, emissive_texture=tex("turf_emission")),
        "sponge_violet_pbr": dict(base_color=[.57, .20, .66, 1], roughness=.66, emissive=[.12, .021, .15],
                                  base_color_texture=tex("sponge_pores"), emissive_texture=tex("sponge_pores"),
                                  normal_texture=tex("basalt_fissure_normal"), normal_scale=.47),
        "sponge_ochre_pbr": dict(base_color=[.56, .30, .09, 1], roughness=.69, emissive=[.059, .029, .004],
                                 base_color_texture=tex("sponge_pores"), emissive_texture=tex("sponge_pores"),
                                 normal_texture=tex("basalt_fissure_normal"), normal_scale=.53),
        "coral_pink_pbr": dict(base_color=[.62, .28, .41, 1], roughness=.59, emissive=[.058, .017, .031]),
        "water_canopy_trans": dict(base_color=[.16, .65, .74, .39], surface="transparent", roughness=.18,
                                   emissive=[.11, .37, .46], emissive_texture=tex("water_caustics"), base_color_texture=tex("water_caustics")),
        "tyndall_shaft_unlit": dict(shader="unlit", surface="transparent", base_color=[.33, .68, .72, .15],
                                    emissive=[.066, .13, .14], base_color_texture=tex("beam_falloff_rgba")),
        "cave_violet_mist_unlit": dict(shader="unlit", surface="transparent", base_color=[.41, .055, .54, .125],
                                      emissive=[.09, .014, .16], base_color_texture=tex("beam_falloff_rgba")),
        "plankton_glint_unlit": dict(shader="unlit", surface="transparent", base_color=[.58, .9, .7, .46],
                                    emissive=[.18, .41, .22], base_color_texture=tex("plankton_glint_rgba")),
        "manta_hide_pbr": dict(base_color=[.047, .084, .11, 1], roughness=.76, double_sided=True),
        "fish_scales_pbr": dict(base_color=[.36, .55, .62, 1], roughness=.43, metallic=.21, double_sided=True, emissive=[.037, .064, .07]),
    }
    for name, overrides in materials.items():
        material = dict(version=10, name=name, shader="pbr", surface="opaque", base_color=[1, 1, 1, 1],
                        metallic=0, roughness=.75, double_sided=False, emissive=[0, 0, 0])
        material.update(overrides)
        json_file(ROOT / "Materials" / f"{name}.mmat", material)


def build_scene():
    rng = random.Random(SEED)
    entities = []

    def entity(name, pos, components, rotation=(0, 0, 0, 1), scale=(1, 1, 1)):
        transform = dict(position=list(pos), rotation=list(rotation), scale=list(scale))
        entities.append(dict(entity=len(entities) + 1, name=name, parent=None, siblingIndex=len(entities), active=True,
                             components=dict(Transform=transform, **components)))

    def mesh(name, model, material, pos, scale=(1, 1, 1), yaw=0, rotation=None, casts=True, receives=True):
        if rotation is None:
            rotation = (0, math.sin(yaw / 2), 0, math.cos(yaw / 2))
        renderer = dict(mesh=asset_path("Models", model, ".glb"), material=asset_path("Materials", material, ".mmat"),
                        cast_shadows=casts, receive_shadows=receives)
        entity(name, pos, {"MeshRenderer": renderer}, rotation, scale)

    def light(name, pos, color, intensity, reach):
        entity(name, pos, {"PointLight": dict(color=[*color, 1], intensity=intensity, range=reach)})

    pos, target = CAMERAS[0]
    entity("Main Camera", pos, {"Camera3D": dict(fov_y_degrees=56, near=.12, far=320, primary=True, clear_flags="skybox")},
           camera_rotation(pos, target))
    entity("Sun_UnderwaterRays", (0, 28, 0), {"DirectionalLight": dict(color=[.58, .96, 1, 1], intensity=5.8, cast_shadows=True)},
           rotation_to((0, 0, -1), -np.asarray(SUN)))
    environment = dict(texture=asset_path("Textures", "abyssal_water_2k", ".hdr"), diffuse_intensity=.38,
                       specular_intensity=.72, fog_color=[.09, .35, .45, 1], fog_density=.020,
                       ambient_intensity=.38, ibl_intensity=.72, exposure=.08, bloom_intensity=.24,
                       bloom_threshold=1.15, ssao_radius=.48)
    entity("Deep Water Environment", (0, 0, 0), {"EnvironmentLight": environment})

    basalt, cave = "basalt_arch_rock_pbr", "cave_basalt_violet_pbr"
    emerald, violet = "kelp_emerald_cutout", "kelp_violet_cutout"
    mesh("Seabed_Basin", "seabed_basin", "seabed_sand_moss_pbr", (0, 0, 0))
    mesh("Hero_RockArch", "hero_rock_arch", basalt, (0, 0, 0))
    mesh("Hero_PurpleCave", "hero_purple_cave", cave, (0, 0, 0))
    fluke_tilt = math.radians(14) * .5
    mesh("Hero_StoneFluke", "hero_stone_fluke", "stone_fluke_caustic_pbr", (-.8, 2.4, -21.5),
         rotation=(0, 0, math.sin(fluke_tilt), math.cos(fluke_tilt)))

    # Keep the near-camera spheres clear. A cone check rejects props throughout their height.
    views = [(np.asarray(eye), unit(np.subtract(at, eye))) for eye, at in CAMERAS]

    def clear(x, z, height, radius):
        y = bed(x, z)
        for eye, forward in views:
            if math.hypot(x - eye[0], z - eye[2]) < 2.8 + radius:
                return False
            for dy in np.linspace(0, height, 7):
                relative = np.array((x, y + dy, z)) - eye
                depth = relative @ forward
                if 0 < depth < 18 and np.linalg.norm(relative - depth * forward) < depth * .1584 + radius:
                    return False
        return True

    walls = [
        (-36 + rng.uniform(-2, 2), z, rng.uniform(4.2, 6.0), rng.uniform(6.6, 9.5), rng.uniform(3.4, 5.3))
        for z in np.linspace(-52, 20, 14)
    ]
    walls.extend((x, z, w, h, d) for x, z, w, h, d in (
        (-29, -42, 6, 7.5, 5), (-21, -44, 6, 8.9, 4), (-13, -47, 6, 10, 5),
        (-4, -48, 5, 8.7, 4), (1.5, -52, 4, 10, 5), (-21, -55, 7, 10, 5),
        (33.5, -40, 5, 8.9, 5), (31, -32, 4.6, 7.6, 4), (29, -23, 4.5, 7.2, 5),
        (27, -14, 4.4, 7.7, 4), (23, -7, 4.5, 8.0, 4), (27, 2, 5.5, 8.2, 4),
        (34, -61, 7, 10, 6), (12, -64, 6.4, 8, 5), (-5, -64, 7, 7.8, 5), (42, -50, 7, 10, 5),
    ))
    for i, (x, z, w, h, d) in enumerate(walls):
        mesh(f"Basalt_Ridge_{i:02}", "cliff_wall_modular_a", cave if z < -39 and x > 3 else basalt,
             (x, bed(x, z) + h * .75, z), (w, h, d), rng.uniform(-.30, .30))

    for i in range(70 - len(walls)):
        for _ in range(200):
            x, z = rng.uniform(-33, 34), rng.uniform(-59, 17)
            r = rng.uniform(.75, 2.05)
            path_x = 1.5 + 14 / (1 + math.exp((z + 34) / 6))
            if abs(x - path_x) > 8.8 and clear(x, z, 1.6 * r, r * 1.5):
                break
        else:
            raise RuntimeError("Unable to place reef boulder")
        mesh(f"Reef_Boulder_{i:02}", f"boulder_cluster_{'ab'[i % 2]}", cave if z < -35 and x > 1 else basalt,
             (x, bed(x, z) + .40 * r, z), (r, r * rng.uniform(.60, 1.16), r * .81), rng.random() * math.tau)

    planted = []

    def kelp_position(x_range, z_range, height):
        for _ in range(2000):
            x, z = rng.uniform(*x_range), rng.uniform(*z_range)
            if math.hypot(x + 15, z + 16) < 5.5 or not clear(x, z, height, 1.4):
                continue
            if all(math.hypot(x - a, z - b) >= 2.65 for a, b in planted):
                planted.append((x, z))
                return x, z
        raise RuntimeError("Unable to place kelp with camera and spacing clearance")

    for i in range(50):
        tall = i < 28 or i >= 46
        if i < 28:
            x, z = kelp_position((-33.8, -9.7), (-34, .0), 20)
        elif i < 46:
            x, z = kelp_position((-34, -10.3), (-33, 13.4), 12)
        else:
            x, z = ((13.1, 3.0), (15.8, -3.2), (18.8, -8.4), (18.2, -13.8))[i - 46]
        h = rng.uniform(.84, 1.14) if tall else rng.uniform(.86, 1.13)
        model = f"kelp_column_tall_{'ab'[i % 2]}" if tall else "kelp_column_med"
        mesh(f"Kelp_{'Canopy' if tall else 'Fringe'}_{i:02}", model, emerald,
             (x, bed(x, z) - .055, z), (rng.uniform(.81, 1.05), h, rng.uniform(.83, 1.07)), rng.uniform(-.7, .7))

    for i, (x, z) in enumerate(((1.8, -33.6), (2.9, -39.0), (5.1, -44.2), (28.5, -40.2), (30.0, -45.0))):
        mesh(f"Cave_Kelp_{i:02}", "kelp_column_hybrid_purple", violet, (x, bed(x, z), z), (.89, rng.uniform(.89, 1.16), .91))
    for i, (x, y, z) in enumerate(((12.2, 12.0, -45.5), (15.3, 12.2, -46.3), (19.5, 11.8, -46.8),
                                  (22.3, 11.6, -46.9), (13.7, 11.5, -50), (18, 11.7, -51.8),
                                  (22, 10.9, -52), (16.9, 11, -55.5), (22.7, 11.2, -56.0))):
        mesh(f"Cave_Tendrils_{i:02}", "cave_tendril_cluster", violet, (x, y, z), yaw=rng.uniform(-.4, .4))

    # Two cave banks, the rear ledge, and scattered accents along the S-bend.
    for i in range(120):
        for _ in range(200):
            if i < 80:
                z = rng.uniform(-59, -33)
                edge = 9.6 if i % 2 == 0 else 21.6
                x = edge + rng.uniform(-3.5, 3.7) + .075 * (-z - 44)
            else:
                x, z = rng.uniform(-27, 18), rng.uniform(-32, 13)
                if -5 < x < 4:
                    continue
            if clear(x, z, .75, 1.35):
                break
        else:
            raise RuntimeError("Unable to place luminescent turf")
        s = rng.uniform(.49, 1.24) if i < 80 else rng.uniform(.35, .78)
        mesh(f"Bioluminescent_Turf_{i:03}", f"ground_turf_magenta_{'ab'[i % 2]}", "magenta_turf_emissive",
             (x, bed(x, z) - .04, z), (s, s, s), rng.random() * math.tau, casts=False)

    for i in range(160):
        for _ in range(200):
            if i < 72:
                z = rng.uniform(-58, -32)
                x = (8.5 if i % 2 == 0 else 23.7) + rng.uniform(-3.4, 4.2)
            else:
                z = rng.uniform(-36, 17)
                x = (-10.5 if i % 2 == 0 else 13.7) + rng.uniform(-6.3, 5.4)
            s = rng.uniform(.35, 1.28)
            if clear(x, z, 1.8 * s, s):
                break
        else:
            raise RuntimeError("Unable to place reef colony")
        coral_site = i % 5 in (1, 3)
        model = "coral_branch_cluster" if coral_site else "sponge_barrel_cluster"
        material = "coral_pink_pbr" if coral_site else ("sponge_ochre_pbr" if i % 6 < 2 else "sponge_violet_pbr")
        mesh(f"Reef_{'Coral' if coral_site else 'Sponge'}_{i:03}", model, material,
             (x, bed(x, z) - .08, z), (s, s, s), rng.random() * math.tau)

    # Lift the silhouette into the kelp camera's water window above the west arch shoulder.
    mesh("Manta_Glider", "manta_glider", "manta_hide_pbr", (-12.5, 17.8, -15.7), yaw=-.93)
    for i, (x, y, z) in enumerate(((-14, 7.9, -24), (-7, 13.0, -27), (1, 7.6, -29), (7.1, 9.0, -35),
                                   (-19, 11.1, -7), (13, 11.4, -9), (22, 5.1, -51), (7, 7.2, -43), (-21, 6.9, -30))):
        mesh(f"Silverfish_School_{i:02}", "fish_school_cluster", "fish_scales_pbr", (x, y, z),
             yaw=rng.uniform(-.35, .35), casts=False)

    mesh("WaterSurface_Canopy", "water_surface_canopy", "water_canopy_trans", (0, 28, 0), casts=False, receives=False)
    shaft_rotation = rotation_to((0, 1, 0), SUN)
    beams = ((-17.0, 5, -14.6, 1.0), (-21.0, 7, -19.0, .82), (-10.4, 9.2, -20.3, .64),
             (-2.7, 4.2, -16.6, 1.10), (2.6, 7.3, -13.3, .63),
             (7.5, 4.2, -36.9, 1.08), (11.8, 6.2, -37.7, .75))
    for i, (x, y, z, width) in enumerate(beams):
        shape = "wide" if i in (0, 3, 5) else "narrow"
        mesh(f"Tyndall_Shaft_{i:02}", f"light_shaft_sheet_{shape}", "tyndall_shaft_unlit", (x, y, z),
             (width, (27.7 - y) / SUN[1], width), rotation=shaft_rotation, casts=False, receives=False)
    for i, (x, z) in enumerate(((17.2, -51.6), (20.2, -57.8))):
        mesh(f"Cave_Violet_Mist_{i:02}", "light_shaft_sheet_wide", "cave_violet_mist_unlit", (x, 3.4, z),
             (1.52, 9.6, 1.52), yaw=.46, casts=False, receives=False)
    for i, (x, y, z) in enumerate(((-19, 3, -9), (-12, 5, -10), (-24, 7, -17), (-15, 11, -18), (-31, 6, -25),
                                   (-28, 11, -24), (-6, 7, -24), (2, 4, -25), (10.5, 4, -33), (5, 9, -34),
                                   (15, 4, -43), (22, 5, -48), (19.5, 4, -55), (16, 4, -59))):
        mesh(f"Plankton_Glint_{i:02}", "plankton_glint_cloud", "plankton_glint_unlit", (x, y, z),
             yaw=rng.random() * math.tau, casts=False, receives=False)

    lights = (
        ("Kelp Caustic Pool", (-15.5, 7.5, -15.5), (.40, 1, .81), 15, 16),
        ("Fluke Caustic Pool", (-.6, 8.8, -20.8), (.58, .96, 1), 18, 18),
        ("Cave Skylight Pool", (10.2, 8.2, -41.0), (.42, .90, 1), 12, 14),
        ("Grotto Violet Key", (13.8, 6.6, -48), (.68, .22, 1), 22, 18),
        ("Grotto Pink Key", (21.0, 5.1, -50), (1, .20, .62), 19, 18),
        ("Grotto Rear Violet", (20.5, 7.1, -57), (.68, .22, 1), 16, 18),
        ("Grotto Right Rim", (23.6, 9.1, -45.2), (1, .2, .62), 5.5, 12),
        ("Grotto Left Fill", (12.3, 4.8, -43), (.95, .16, .80), 5.5, 17),
        ("Grotto Rear Pink", (18.9, 4.2, -59), (1, .20, .62), 5, 12),
        ("Kelp Foreground Fill", (-22, 6.5, -2.4), (.51, 1, .69), 5.0, 15),
        ("Approach Fill", (-4.0, 6.6, 3.5), (.53, .95, 1), 5.4, 17),
        ("Arch Shoulder Fill", (10.0, 9.5, -8.2), (.47, .82, 1), 5.5, 18),
    )
    for record in lights:
        light(*record)
    json_file(ROOT / "scenes" / "Main.mscene", dict(version=2, name="Abyssal Garden", world=dict(entities=entities)))


def build():
    global np, Image
    import numpy as np
    from PIL import Image

    for name in ("Models", "Materials", "Textures", "scenes"):
        (ROOT / name).mkdir(parents=True, exist_ok=True)
    build_models()
    build_textures()
    build_materials()
    build_scene()
    for asset in sorted(p for p in ROOT.rglob("*") if p.is_file() and p.suffix in IMPORTERS):
        sidecar = asset.with_name(asset.name + ".meta")
        if not sidecar.exists():
            json_file(sidecar, dict(schemaVersion=1, guid=guid_for(asset.relative_to(ROOT)), importer=IMPORTERS[asset.suffix]))


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def mesh_counts(path):
    with path.open("rb") as source:
        magic, version, length = struct.unpack("<4sII", source.read(12))
        size, chunk = struct.unpack("<I4s", source.read(8))
        if magic != b"glTF" or version != 2 or length != path.stat().st_size or chunk != b"JSON" or size > length - 28:
            raise ValueError("invalid GLB header")
        glb = json.loads(source.read(size))
    vertices = indices = 0
    for mesh in glb["meshes"]:
        for primitive in mesh["primitives"]:
            vertices += glb["accessors"][primitive["attributes"]["POSITION"]]["count"]
            indices += glb["accessors"][primitive["indices"]]["count"]
    if not vertices or not indices or indices % 3:
        raise ValueError("invalid mesh counts")
    return vertices, indices


def check():
    errors, guids, meshes = [], {}, {}
    files = {p.relative_to(ROOT).as_posix(): p for p in ROOT.rglob("*") if p.is_file()}
    assets = {name: path for name, path in files.items() if path.suffix.lower() in IMPORTERS}

    def error(path, message):
        relative = path.relative_to(ROOT) if isinstance(path, Path) else path
        errors.append(f"{relative}: {message}")

    def reference(owner, raw, extensions):
        if not isinstance(raw, str) or not raw:
            error(owner, "empty or non-string asset reference")
            return None
        rel = raw.strip().replace("\\", "/")
        if rel.startswith(("Assets/", "assets/")):
            rel = rel[7:]
        path = PurePosixPath(rel)
        target = assets.get(path.as_posix())
        if path.is_absolute() or ".." in path.parts or target is None or path.suffix.lower() not in extensions:
            error(owner, f"unresolved reference {raw!r}")
            return None
        if not target.resolve().is_relative_to(ROOT.resolve()):
            error(owner, f"reference leaves asset pack {raw!r}")
            return None
        return target

    for name, path in sorted(assets.items()):
        sidecar = files.get(name + ".meta")
        if sidecar is None:
            error(path, "missing .meta")
            continue
        try:
            meta = read_json(sidecar)
            if type(meta["schemaVersion"]) is not int or meta["schemaVersion"] != 1 or meta["importer"] != IMPORTERS[path.suffix.lower()]:
                raise ValueError("incorrect schemaVersion or importer")
            guid = uuid.UUID(meta["guid"])
            if guid.variant != uuid.RFC_4122 or str(guid) != meta["guid"].lower():
                raise ValueError("invalid GUID format")
            if guid in guids:
                error(sidecar, f"duplicate GUID {guid}, also in {guids[guid]}")
            else:
                guids[guid] = name + ".meta"
        except (OSError, ValueError, TypeError, KeyError, AttributeError) as exc:
            error(sidecar, f"invalid metadata or GUID: {exc}")

    for name in sorted(files):
        if name.endswith(".meta") and name[:-5] not in assets:
            error(name, "orphan .meta")

    for path in sorted(assets.values()):
        try:
            if path.suffix == ".glb":
                meshes[path] = mesh_counts(path)
            elif path.suffix == ".mmat":
                manifest = read_json(path)
                if manifest.get("version") != 10 or len(manifest.get("base_color", [])) != 4:
                    raise ValueError("expected v10 material and RGBA base_color")
                for field in ("base_color_texture", "normal_texture", "metallic_roughness_texture", "emissive_texture"):
                    if field in manifest:
                        reference(path, manifest[field], {".png", ".hdr"})
        except (OSError, ValueError, KeyError, TypeError, IndexError, AttributeError, struct.error) as exc:
            error(path, str(exc))

    scene = ROOT / "scenes" / "Main.mscene"
    instances = Counter()
    cameras = []
    if {path for path in assets.values() if path.suffix == ".mscene"} != {scene}:
        error(scene, "expected a single Main.mscene")
    try:
        for entity in read_json(scene)["world"]["entities"]:
            parts = entity["components"]
            if "Camera3D" in parts:
                cameras.append((entity["name"], entity["active"], parts["Camera3D"].get("primary")))
            if "EnvironmentLight" in parts:
                reference(scene, parts["EnvironmentLight"]["texture"], {".hdr"})
            if "PointLight" in parts and len(parts["PointLight"]["color"]) != 4:
                error(scene, f"{entity['name']} requires four PointLight.color channels")
            if "MeshRenderer" in parts:
                renderer = parts["MeshRenderer"]
                target = reference(scene, renderer["mesh"], {".glb"})
                reference(scene, renderer["material"], {".mmat"})
                if target in meshes and entity["active"]:
                    instances[target] += 1
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as exc:
        error(scene, str(exc))
    if cameras != [("Main Camera", True, True)]:
        error(scene, "expected one active primary Main Camera")
    triangles = sum(meshes[path][1] // 3 * count for path, count in instances.items())
    vertex_bytes = 48 * sum(meshes[path][0] for path in instances)
    index_bytes = 4 * sum(meshes[path][1] for path in instances)
    if triangles > 950_000 or vertex_bytes > 16 * 1024 ** 2 or index_bytes > 16 * 1024 ** 2:
        error(scene, "triangle or unique mesh buffer budget exceeded")
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"{len(assets)} assets with unique GUIDs and .meta; all scene and material references resolve")
    print(f"{sum(instances.values())} mesh instances, {triangles:,} triangles, {len(instances)} unique meshes; "
          f"{vertex_bytes:,} vertex bytes, {index_bytes:,} index bytes")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="audit the existing package without writing")
    args = parser.parse_args()
    if not args.check:
        build()
    return check()


if __name__ == "__main__":
    raise SystemExit(main())

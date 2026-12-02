"""Check 2D particle collision receipts and 320×180 captures."""
import argparse
import json
import math
from pathlib import Path
from struct import pack

from PIL import Image, ImageChops

FRAMES = (0, 1, 2, 3, 4, 5)
CAPTURES = {
    "SweepAndFilter": FRAMES,
    "TieAndCorner": FRAMES,
    "BudgetAndRegression": FRAMES,
    "BudgetAndRegressionT5b": FRAMES,
    "LegacyMain": (0, 1, 2, 3, 4, 5, 6, 10),
}
COUNTS = ("requested", "spawned", "expired", "dropped_capacity", "alive")
METRICS = ("queries", "hits", "killed", "skipped", "clamped")
COLORS = {"K": (0, 0, 0), "C": (0, 255, 255), "G": (0, 255, 0), "R": (255, 0, 0),
          "Y": (255, 255, 0), "M": (255, 0, 255), "W": (255, 255, 255)}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def close(actual, expected, where, exact=False):
    require(math.isfinite(actual), f"{where}: nonfinite number")
    if exact:
        require(pack("!f", actual) == pack("!f", expected), f"{where}: {actual} != {expected} (bits)")
    else:
        require(abs(actual - expected) <= 1e-4, f"{where}: {actual} != {expected}")


def compare(lhs, rhs, path, exact=True):
    if isinstance(lhs, float) and isinstance(rhs, float):
        close(lhs, rhs, path, exact)
    elif isinstance(lhs, list) and isinstance(rhs, list):
        require(len(lhs) == len(rhs), f"{path}: length differs")
        for index, (a, b) in enumerate(zip(lhs, rhs)):
            compare(a, b, f"{path}/{index}", exact)
    elif isinstance(lhs, dict) and isinstance(rhs, dict):
        require(lhs.keys() == rhs.keys(), f"{path}: keys differ")
        for key, value in lhs.items():
            compare(value, rhs[key], f"{path}/{key}", exact)
    else:
        require(type(lhs) is type(rhs) and lhs == rhs, f"{path}: {lhs!r} != {rhs!r}")


def report(root, case, run):
    path = root / f"{case}-r{run}.json"
    frames = json.loads(path.read_text(encoding="utf-8"))["frames"]
    require([row["frame"] for row in frames] == list(range(CAPTURES[case][-1] + 1)), f"{path}: missing or repeated frame")
    require(all(row["emitters"] for row in frames), f"{path}: missing emitters")
    for row in frames:
        ids = [emitter["id"] for emitter in row["emitters"]]
        require(ids == sorted(set(ids)), f"{path}: duplicate or unordered emitter")
        for emitter in row["emitters"]:
            particles = emitter["particles"]
            ordinals = [p["ordinal"] for p in particles]
            require(ordinals == sorted(set(ordinals)) and len(particles) == emitter["alive"], f"{path}: invalid ordinals or alive count")
            require(emitter["requested"] == emitter["spawned"] + emitter["dropped_capacity"], f"{path}: invalid request count")
            require(emitter["spawned"] == emitter["alive"] + emitter["expired"], f"{path}: invalid lifetime count")
            require(len(emitter["hits"]) == emitter["collision"]["step_hits"], f"{path}: missing ordered hits")
            for particle in particles:
                require(0 <= particle["age"] < particle["life"], f"{path}: invalid age/life")
                for key in ("center", "velocity"):
                    require(len(particle[key]) == 3 and all(math.isfinite(v) for v in particle[key]), f"{path}: invalid {key}")
            for hit in emitter["hits"]:
                for key in ("point", "normal"):
                    require(len(hit[key]) == 2 and all(math.isfinite(v) for v in hit[key]), f"{path}: invalid {key}")
    return frames


def emitter(frames, name, frame):
    matches = [row for row in frames[frame]["emitters"] if row["name"] == name]
    require(len(matches) == 1, f"F{frame}: missing or duplicate {name}")
    return matches[0]


def motion(row, ordinal, expected, where):
    samples = [p for p in row["particles"] if p["ordinal"] == ordinal]
    require(len(samples) == 1, f"{where}: no ordinal {ordinal}")
    actual = samples[0]["center"][:2] + samples[0]["velocity"][:2]
    for index, (observed, wanted) in enumerate(zip(actual, expected)):
        close(observed, wanted, f"{where}/ordinal {ordinal}/component {index}")


def verify_trajectory(frames, name, steps, poses, hits, counters, diagnostic_frames=()):
    totals = [0] * len(METRICS)
    for frame, values in enumerate(steps):
        row = emitter(frames, name, frame)
        path = f"{name}/F{frame}"
        require(tuple(row[k] for k in COUNTS) == counters[frame], f"{path}: lifetime counters differ")
        totals = [a + b for a, b in zip(totals, values)]
        collision = row["collision"]
        require(tuple(collision[f"step_{k}"] for k in METRICS) == values, f"{path}: step counters differ")
        require([collision[f"total_{k}"] for k in METRICS] == totals, f"{path}: totals differ")
        require([hit["name"] for hit in row["hits"]] == hits.get(frame, []), f"{path}: wrong hit sequence")
        require(collision["last_hit"] == (row["hits"][-1] if row["hits"] else None), f"{path}: invalid last hit")
        require((row["diagnostic"] is not None) == (frame in diagnostic_frames), f"{path}: wrong diagnostic")
        require(len(row["particles"]) == len(poses.get(frame, {})), f"{path}: wrong number of live particles")
        for ordinal, expected in poses.get(frame, {}).items():
            motion(row, ordinal, expected, path)


ZERO = (0, 0, 0, 0, 0)
ALIVE = (1, 1, 0, 0, 1)
EXPIRED = (1, 1, 1, 0, 0)
FREE = (1, 0, 0, 0, 0)
ONE_LIFE = [ZERO] + [ALIVE] * 4 + [EXPIRED]


def verify_cpu(case, frames):
    if case == "SweepAndFilter":
        verify_trajectory(frames, "T1_Emitter", [ZERO, ZERO, (2, 1, 0, 0, 0), FREE, FREE, ZERO],
                          {1: {0: (0, 2, 60, 0)}, **{f: {0: (x, 2, -30, 0)} for f, x in enumerate((.0999, -.4001, -.9001), 2)}},
                          {2: ["ThinWall"]}, ONE_LIFE)
        verify_trajectory(frames, "T2_Emitter", [ZERO, ZERO, (1, 1, 1, 0, 0), (1, 1, 1, 0, 0), ZERO, ZERO],
                          {1: {0: (-3, -2, 180, 0)}, 2: {1: (-3, -2, 180, 0)}}, {2: ["Kill_Wall"], 3: ["Kill_Wall"]},
                          [ZERO, ALIVE, (2, 2, 1, 0, 1)] + [(2, 2, 2, 0, 0)] * 3)
    elif case == "TieAndCorner":
        verify_trajectory(frames, "T3a_Emitter", [ZERO, ZERO, (1, 1, 0, 0, 0), ZERO, ZERO, ZERO],
                          {1: {0: (-3, 0, -6, 0)}, 2: {0: (-2.9499, 0, 0, 0)}},
                          {2: ["OverlapBox"]}, [ZERO, ALIVE, ALIVE, EXPIRED, EXPIRED, EXPIRED])
        verify_trajectory(frames, "T3b_Emitter", [ZERO, ZERO, (2, 1, 0, 0, 0), FREE, FREE, ZERO],
                          {1: {0: (-6, 2, 0, -60)}, **{f: {0: (-6, y, 0, 30)} for f, y in enumerate((1.9001, 2.4001, 2.9001), 2)}},
                          {2: ["TieWall_A"]}, ONE_LIFE)
        verify_trajectory(frames, "T4a_Emitter", [ZERO, ZERO, (3, 2, 0, 0, 0), FREE, FREE, ZERO],
                          {1: {0: (2, 2, 60, 60)}, **{f: {0: (1.9949 - .4 * (f - 2), 2.3199 - .4 * (f - 2), -24, -24)} for f in range(2, 5)}},
                          {2: ["Corner_Right", "Corner_Top"]}, ONE_LIFE)
        verify_trajectory(frames, "T4b_Emitter", [ZERO, ZERO, (2, 1, 0, 0, 0), FREE, FREE, ZERO],
                          {1: {0: (2.6, -2, 60, -60)}, **{f: {0: (3.48 + .8 * (f - 2), -2.0999 + .5 * (f - 2), 48, 30)} for f in range(2, 5)}},
                          {2: ["SeamTilemap"]}, ONE_LIFE)
        actual = emitter(frames, "T4b_Emitter", 2)["hits"][0]["normal"]
        close(actual[0], 0, "T4b seam normal X")
        close(actual[1], 1, "T4b seam normal Y")
    elif case == "LegacyMain":
        expected = {0: ZERO, 1: (2, 2, 0, 0, 2), 2: (3, 3, 0, 0, 3), 3: (6, 3, 0, 3, 3),
                    4: (7, 3, 0, 4, 3), 5: (7, 3, 2, 4, 1), 6: (8, 4, 3, 4, 1), 10: (8, 4, 4, 4, 0)}
        for frame, counts in expected.items():
            row = emitter(frames, "MainEmitter", frame)
            require(tuple(row[k] for k in COUNTS) == counts, f"LegacyMain/F{frame}: original lifetime counters changed")
            require(not row["enabled"] and not any(row["collision"].values()), f"LegacyMain/F{frame}: default collision changed")
    elif case.startswith("BudgetAndRegression"):
        t5b = case.endswith("T5b")
        y = (1.4764, .7259, 3.1930, 2.4586)
        f2 = (.0999, .3999 if t5b else .0999, 1, 1)
        poses = {1: {i: (0, yy, 60, 0) for i, yy in enumerate(y)},
                 2: {i: (x, y[i], -30 if i < 2 else 60, 0) for i, x in enumerate(f2)}}
        if t5b:
            row = emitter(frames, "T5_Emitter", 2)
            require(tuple(row["collision"]["step_" + key] for key in METRICS) == (3, 2, 0, 2, 1), "T5b wrong F2 budget")
            require([hit["name"] for hit in row["hits"]] == ["BarrierWall"] * 2 and row["diagnostic"], "T5b missing F2 hits or diagnostic")
            for i, pose in poses[2].items():
                motion(row, i, pose, "T5b/F2")
        else:
            for frame in (3, 4):
                poses[frame] = {i: (x + (-.5 if i < 2 else 1) * (frame - 2), y[i], -30 if i < 2 else 60, 0) for i, x in enumerate(f2)}
            verify_trajectory(frames, "T5_Emitter", [ZERO, ZERO, (4, 2, 0, 2, 0), (4, 0, 0, 0, 0), (4, 0, 0, 0, 0), ZERO],
                              poses, {2: ["BarrierWall", "BarrierWall"]}, [ZERO] + [(4, 4, 0, 0, 4)] * 4 + [(4, 4, 4, 0, 0)], (2,))
        verify_trajectory(frames, "T6_LegacyEmitter", [ZERO] * 6,
                          {f: {0: (f - 1, -2.5, 60, 0)} for f in range(1, 5)}, {}, ONE_LIFE)
        require(not emitter(frames, "T6_LegacyEmitter", 2)["enabled"], "T6 default changed")


def pixel_probes(case, frame):
    if case == "SweepAndFilter":
        x = (160, 160, 162, 152, 142, 142)[frame]
        yield x, 50, "C" if 1 <= frame <= 4 else "K"
        yield 100, 130, "G" if frame in (1, 2) else "K"
        if frame == 2:
            for at in (114, 130, 150, 160):
                yield at, 130, "K"
            yield 180, 50, "K"
        if frame == 3:
            yield 162, 50, "K"
            yield 150, 130, "K"
    if case == "TieAndCorner":
        yield (100 if frame < 2 else 101), 90, "R" if frame in (1, 2) else "K"
        yield 40, (50, 50, 52, 42, 32, 32)[frame], "Y" if 1 <= frame <= 4 else "K"
        yield (200, 200, 200, 192, 184, 184)[frame], (50, 50, 44, 52, 60, 60)[frame], "C" if 1 <= frame <= 4 else "K"
        yield (212, 212, 230, 246, 262, 262)[frame], (130, 130, 132, 122, 112, 112)[frame], "G" if 1 <= frame <= 4 else "K"
        if frame == 2:
            yield 40, 70, "K"
            yield 220, 30, "K"
            yield 214, 132, "K"
    if case == "BudgetAndRegression":
        yield (160, 160, 180, 200, 220, 220)[frame], 140, "W" if 1 <= frame <= 4 else "K"
        for index, y in enumerate((60, 75, 26, 41)):
            x = ((160, 160, 162, 152, 142, 142) if index < 2 else (160, 160, 180, 200, 220, 220))[frame]
            yield x, y, "M" if 1 <= frame <= 4 else "K"
            if frame == 2:
                yield 180 if index < 2 else 162, y, "K"


def read_image(root, case, run, frame):
    path = root / f"{case}-r{run}-f{frame}.png"
    with Image.open(path) as image:
        require(image.size == (320, 180), f"{path}: wrong capture size")
        rgba = image.convert("RGBA")
    for x, y, color in pixel_probes(case, frame):
        actual = rgba.getpixel((x, y))[:3]
        tolerance = 0 if color == "K" else 1
        require(all(abs(a - b) <= tolerance for a, b in zip(actual, COLORS[color])),
                f"{path}: ({x},{y}) {actual} != {COLORS[color]}")
    return rgba


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("editor", type=Path)
    parser.add_argument("player", type=Path)
    parser.add_argument("--legacy-editor", type=Path, required=True)
    parser.add_argument("--legacy-player", type=Path, required=True)
    args = parser.parse_args()
    for case, checkpoints in CAPTURES.items():
        editor = [report(args.editor, case, run) for run in (1, 2)]
        player = [report(args.player, case, run) for run in (1, 2)]
        compare(*editor, f"{case}/Editor repeats")
        compare(*player, f"{case}/Player repeats")
        compare(editor[0], player[0], f"{case}/Editor-Player", exact=False)
        for side in (editor, player):
            verify_cpu(case, side[0])
        for frame in checkpoints:
            editor_frame = read_image(args.editor, case, 1, frame)
            player_frame = read_image(args.player, case, 1, frame)
            require(ImageChops.difference(editor_frame, player_frame).getbbox(alpha_only=False) is None, f"{case}/F{frame}: Editor-Player RGBA changed")
            for side, legacy in ((args.editor, args.legacy_editor), (args.player, args.legacy_player)):
                first = read_image(side, case, 1, frame)
                repeat = read_image(side, case, 2, frame)
                require(ImageChops.difference(first, repeat).getbbox(alpha_only=False) is None, f"{case}/F{frame}: {side} repeat RGBA changed")
                if case == "LegacyMain":
                    frozen = read_image(legacy, case, 1, frame)
                    require(ImageChops.difference(first, frozen).getbbox(alpha_only=False) is None, f"{case}/F{frame}: {side} legacy RGBA changed")
        print(f"{case}: {len(checkpoints)} checkpoints, CPU and pixel checks passed")


if __name__ == "__main__":
    try:
        main()
    except (OSError, KeyError, TypeError, ValueError) as error:
        raise SystemExit(f"Particle collision check failed: {error}") from error

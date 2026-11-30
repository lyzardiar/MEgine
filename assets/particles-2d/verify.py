"""Run the production Editor and Player particle captures and check their receipts."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from uuid import uuid4

from PIL import Image, ImageChops


ROOT = Path(__file__).resolve().parents[2]
PACK = Path("assets/particles-2d")
EVIDENCE = ROOT / "tmp/docs-artifacts"
CONTRACT = json.loads((ROOT / PACK / "contract.json").read_text(encoding="utf-8"))
FIELDS = ("seed", "requested", "spawned", "expired", "dropped_capacity", "alive",
          "quads", "first_ordinal", "last_ordinal")
PARTICLE_LINE = re.compile(r"^Particle2D frame=(\d+) emitter=(\S+) " +
                           " ".join(rf"{field}=(\d+|none)" for field in FIELDS) + r"$")
ADAPTER_LINE = re.compile(r"initialized single GpuDevice.*\badapter=(.*?)\s+backend=(\w+)")
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def world_to_pixel(x, y):
    """Convert a world XY sample to the authored fixture's continuous pixel coordinates."""
    camera = CONTRACT["camera"]
    origin_x, origin_y = camera["origin_px"]
    scale = camera["pixels_per_unit"]
    return origin_x + scale * x, origin_y - scale * y


def near(actual, expected, tolerance):
    return len(actual) == len(expected) and all(abs(a - b) <= tolerance for a, b in zip(actual, expected))


def assert_pixel(image, point, expected, tolerance=None):
    """Compare RGB or RGBA at the interior of a pure-color region."""
    if tolerance is None:
        tolerance = CONTRACT["tolerance"]["channel"]
    actual = image.getpixel(tuple(point))[:len(expected)]
    require(near(actual, expected, tolerance), f"pixel {tuple(point)} is {actual}, expected {expected}")
    return list(actual)


def assert_order(actual, expected):
    """Compare the actual source sequence against painter order supplied by the fixture."""
    actual, expected = tuple(actual), tuple(expected)
    require(actual == expected, f"draw order {actual}, expected {expected}")


def particle_rows(log, frame):
    """Read Player's production receipt, failing on malformed or duplicate emitter rows."""
    rows = {}
    for line in log.splitlines():
        if not line.startswith("Particle2D "):
            continue
        match = PARTICLE_LINE.fullmatch(line)
        require(match is not None, f"malformed particle receipt: {line}")
        tick, name, *values = match.groups()
        require(int(tick) == frame, f"{name} reported F{tick}, expected F{frame}")
        require(name not in rows, f"duplicate emitter {name}")
        rows[name] = {key: int(value) if value != "none" else None for key, value in zip(FIELDS, values)}
    return rows


def check_frame(image, case):
    """Return the actual sampled pixels, coverage and clear count for one capture."""
    camera = CONTRACT["camera"]
    require(image.size == tuple(camera["size"]) and image.mode == "RGBA",
            f"{case['scene']} F{case['frame']}: got {image.size} {image.mode}")
    samples = [[point, assert_pixel(image, point, color)] for point, color in case["samples"]]
    width = None
    if "scanline_width" in case:
        y, color, expected = case["scanline_width"]
        tolerance = CONTRACT["tolerance"]["channel"]
        width = sum(near(image.getpixel((x, y)), color, tolerance) for x in range(image.width))
        require(width == expected, f"scanline y={y} has {width} matching pixels, expected {expected}")
    off_clear = None
    if "clear" in case:
        clear = Image.new("RGBA", image.size, tuple(case["clear"]))
        off_clear = sum(any(pixel) for pixel in ImageChops.difference(image, clear).getdata())
        require(off_clear == 0, f"{off_clear} pixels differ from clear")
    return {"samples": samples, "scanline_width": width, "off_clear": off_clear}


def compare_pixels(editor_image, player_image):
    """Summarize the full-image delta while comparing only the contracted samples."""
    delta = ImageChops.difference(editor_image, player_image)
    return {
        "different_pixels": sum(any(pixel) for pixel in delta.getdata()),
        "max_channel_delta": max(high for _, high in delta.getextrema()),
    }


def sha256(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def run(exe, args, logfile):
    env = dict(os.environ, RUST_LOG="warn,me_gpu::device=info", NO_COLOR="1")
    result = subprocess.run([str(exe), *map(str, args)], cwd=ROOT, env=env, timeout=180,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
    logfile.write_bytes(result.stdout)
    require(result.returncode == 0, f"{exe.name} exited {result.returncode}; see {logfile}")
    return ANSI.sub("", result.stdout.decode("utf-8", errors="replace"))


def write_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def verify(editor, player, output, legacy):
    output.mkdir(parents=True, exist_ok=False)
    bins = {}
    for role, exe in [("editor", editor), ("player", player)]:
        info = run(exe, ["--engine-info"], output / f"{role}-version.log").strip()
        bins[role] = {"path": str(exe), "sha256": sha256(exe), "engine_info": info}
    write_json(output / "binaries.json", bins)

    editor_output = output / "editor"
    run(editor, ["--nographics", "--verify-particles-2d", editor_output], output / "editor.log")
    summary = json.loads((editor_output / "summary.json").read_text(encoding="utf-8"))
    require(summary["failed"] == 0 and summary["passed"] > 0, "Editor summary has no passing run")
    require(summary["size"] == CONTRACT["camera"]["size"] and summary["format"] == CONTRACT["camera"]["format"],
            f"Editor reported {summary['size']} {summary['format']}")
    adapter = summary["adapter"]
    for role in bins:
        info = bins[role]["engine_info"]
        require(f'engine_version:"{summary["engine_version"]}"' in info and f'build_id:"{summary["build_id"]}"' in info,
                f"{role} engine identity differs from the Editor capture")
    project = editor_output / "project"

    results = {}
    width, height = CONTRACT["camera"]["size"]
    for label, case in CONTRACT["frames"].items():
        if not case["player"]:
            continue
        player_png = output / f"{label}.png"
        scene = PACK / "scenes" / f'{case["scene"]}.mscene.ron'
        log = run(player, ["--project", project, "--scene", scene.as_posix(), "--width", width, "--height", height,
                           "--frames", case["frame"], "--headless-capture", player_png], output / f"{label}.log")
        match = ADAPTER_LINE.search(log)
        require(match is not None, f"{label}: Player log has no GPU adapter receipt")
        player_adapter = {"name": match[1].strip('"'), "backend": match[2]}
        require(player_adapter == {key: adapter[key] for key in player_adapter},
                f"{label}: Player adapter {player_adapter}, Editor {adapter}")
        rows = particle_rows(log, case["frame"])
        require(rows == case["emitters"], f"{label}: Player emitters {rows}, expected {case['emitters']}")
        if "submission_order" in case:
            assert_order(rows, case["submission_order"])
        receipt = json.loads((editor_output / f"{label}.json").read_text(encoding="utf-8"))
        require((receipt["scene"], receipt["frame"], receipt["emitters"]) == (case["scene"], case["frame"], rows),
                f"{label}: Editor and Player particle receipts differ")
        with Image.open(editor_output / f"{label}.png") as editor_image, Image.open(player_png) as player_image:
            editor_pixels, player_pixels = check_frame(editor_image, case), check_frame(player_image, case)
            require(all(receipt[key] == value for key, value in editor_pixels.items()), f"{label}: Editor PNG differs from its receipt")
            tolerance = CONTRACT["tolerance"]["channel"]
            for (point, editor_color), (_, player_color) in zip(editor_pixels["samples"], player_pixels["samples"]):
                require(near(player_color, editor_color, tolerance),
                        f"{label}: pixel {point}, Editor {editor_color}, Player {player_color}")
            delta = compare_pixels(editor_image, player_image)
        results[label] = {
            "frame": case["frame"], "scene": case["scene"], "scene_sha256": sha256(project / scene),
            "adapter": player_adapter, "emitters": rows, "editor_pixels": editor_pixels,
            "player_pixels": player_pixels, "image_delta": delta,
        }
        print(f"{label}: {len(rows)} emitters, {delta['different_pixels']} differing pixels")
        write_json(output / "comparison.json", results)

    if legacy:
        legacy_output = output / "legacy-regression"
        log = run(editor, ["--nographics", "--verify-canvas-editor", legacy_output], output / "legacy-regression.log")
        require("Canvas 2D: File menu" in log and "Legacy 3D: PBR Showcase Calibration JSON scene entered Play" in log
                and (legacy_output / "05-legacy-3d-play.png").is_file(), "missing Canvas or legacy 3D regression receipt")
    for role, exe in [("editor", editor), ("player", player)]:
        require(sha256(exe) == bins[role]["sha256"], f"{role} binary changed during the acceptance run")
    write_json(output / "summary.json", {
        "binaries": bins, "adapter": adapter, "format": summary["format"], "size": summary["size"],
        "editor_cases_passed": summary["passed"], "dual_host_frames_passed": len(results),
        "legacy_canvas_and_3d": "passed" if legacy else "skipped",
    })
    print(f"{len(results)} dual-host captures passed; evidence at {output}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, required=True)
    parser.add_argument("--player", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=EVIDENCE / "testing-batches/particles-2d" / uuid4().hex)
    parser.add_argument("--skip-legacy", action="store_true", help="run only the particle fixtures")
    args = parser.parse_args()
    output = args.output.resolve()
    require(output != EVIDENCE and output.is_relative_to(EVIDENCE), f"output must be a new subdirectory of {EVIDENCE}")
    verify(args.editor.resolve(strict=True), args.player.resolve(strict=True), output, not args.skip_legacy)


if __name__ == "__main__":
    try:
        main()
    except (AssertionError, OSError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(f"Particle 2D acceptance failed: {error}")

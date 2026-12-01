"""Compare the Editor and Player fixed-step particle flipbook captures."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from uuid import uuid4

from PIL import Image, ImageChops


ROOT = Path(__file__).resolve().parents[2]
PACK = Path("assets/particles-2d-flipbook")
EVIDENCE = ROOT / "tmp/docs-artifacts/testing-batches/particles-2d-flipbook"
SIZE = (320, 180)
STRIP = PACK / "Textures/FlipbookStrip.png"
LINEAR = PACK / "Textures/FlipbookLinear.png"
ATLAS = PACK / "Flipbook.spriteatlas.ron"
LEGACY = Path("assets/particles-2d/scenes/Main.mscene.ron")
FIELDS = ("seed", "requested", "spawned", "expired", "dropped_capacity", "alive", "quads",
          "first_ordinal", "last_ordinal")
ROWS = re.compile(r"^Particle2D frame=(\d+) emitter=(\S+) " +
                  " ".join(rf"{field}=(\d+|none)" for field in FIELDS) +
                  r"(?: frame_indices=(\[\d*(?:,\s*\d+)*\]))?$")
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
CONTRACT = json.loads((ROOT / PACK / "contract.json").read_text(encoding="utf-8"))


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def sha(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def filesystem_path(path):
    if os.name != "nt":
        return path
    # Atlas generation directories can put page files beyond Win32 MAX_PATH.
    absolute = str(path.absolute())
    if absolute.startswith("\\\\?\\"):
        return path
    if absolute.startswith("\\\\"):
        return Path("\\\\?\\UNC\\" + absolute[2:])
    return Path("\\\\?\\" + absolute)


def sidecar(path):
    return path.with_name(path.name + ".meta")


def scene(name):
    return PACK / "scenes" / f"{name}.mscene.ron"


def load(path):
    return json.loads(path.read_text(encoding="utf-8"))


def source_files():
    paths = [STRIP, LINEAR, ATLAS, *sorted(p.relative_to(ROOT) for p in (ROOT / PACK / "scenes").glob("*.mscene.ron"))]
    return [item for path in paths for item in (path, sidecar(path))]


def source_hashes(project):
    return {p.as_posix(): sha(project / p) for p in source_files() if p != ATLAS}


def check_assets():
    colors = {1: (255, 0, 0, 255), 2: (0, 255, 0, 255), 3: (0, 0, 255, 255), 4: (255, 255, 0, 255)}
    for path, ids, srgb in [(STRIP, [1, 2, 3, 4], "true"), (LINEAR, [2, 4], "false")]:
        meta = (ROOT / sidecar(path)).read_text(encoding="utf-8")
        require(f"srgb: {srgb}" in meta and "pixels_per_unit: 8.0" in meta and "mode: Multiple" in meta
                and "filter_mode: Nearest" in meta, f"{path}: incorrect texture import settings")
        with Image.open(ROOT / path) as img:
            require(img.size == (8 * len(ids), 8) and img.mode == "RGBA", f"{path}: incorrect strip dimensions")
            for x, slice_id in enumerate(ids):
                tile = (x * 8, 0, x * 8 + 8, 8)
                require(re.search(rf"id: {slice_id}, .*?rect_px: \({x * 8}, 0, 8, 8\)", meta)
                        and set(img.crop(tile).getdata()) == {colors[slice_id]}, f"{path}: slice #{slice_id} differs")
    paths = source_files()
    guids = set()
    for path in paths:
        require((ROOT / path).is_file(), f"missing {path}")
        if path.suffix != ".meta":
            continue
        meta = (ROOT / path).read_text(encoding="utf-8")
        match = re.search(r"guid: \(\(([\d, ]+)\)\)", meta)
        require("schema_version: 2," in meta and match is not None, f"invalid sidecar {path}")
        guid = tuple(int(part) for part in match[1].split(","))
        require(len(guid) == 16 and any(guid) and guid not in guids and all(0 <= b <= 255 for b in guid),
                f"{path}: invalid or duplicate GUID")
        guids.add(guid)
    require("padding_px: 2," in (ROOT / ATLAS).read_text(encoding="utf-8"), "atlas must start with padding 2")
    require(set(map(int, CONTRACT["LifetimeLoop"])) == set(range(12)), "A must cover F0 through F11")
    require(set(map(int, CONTRACT["CapacityPhase"])) == {1, 2, 3, 4, 5, 6, 9}, "B is missing a capacity checkpoint")
    for name, frames in CONTRACT.items():
        require((ROOT / scene(name)).is_file() and frames, f"missing scene or oracle for {name}")
        for samples in (case["samples"] for case in frames.values()):
            require(all(0 <= x < SIZE[0] and 0 <= y < SIZE[1] and 0 <= t <= 1 for x, y, *_, t in samples),
                    f"{name}: invalid oracle coordinate or tolerance")
    return {"paired_assets": len(guids), "oracle_frames": sum(map(len, CONTRACT.values())),
            "source_size": [32, 8], "cross_page_source_size": [16, 8]}


def tokens():
    src = ROOT / "crates/me-editor/src"
    inspector = [src / name for name in ("inspector_particle_2d.rs", "inspector_particle_2d_ui.rs",
                                         "inspector_particle_2d_flipbook.rs", "inspector_particle_2d_flipbook_actions.rs")]
    source = "\n".join(file.read_text(encoding="utf-8") for file in inspector if file.is_file())
    expected = ("pk::IC_CANVAS", "pk::OK", "pk::MUTED", "pk::WARN", "pk::ERR", "pk::PINK", "PREFAB_BLUE")
    # Require the bindings in flipbook-specific files or their neighboring flipbook branches.
    flipbook = "\n".join(file.read_text(encoding="utf-8") for file in inspector[2:] if file.is_file())
    local = source.splitlines()
    for i, line in enumerate(local):
        if "flipbook" in line.lower():
            flipbook += "\n" + "\n".join(local[max(i - 3, 0):i + 4])
    inspector_source = inspector[0].read_text(encoding="utf-8")
    focus = re.search(r"fn register_focus\(.*?(?=\npub|\Z)", inspector_source, re.S)
    if focus and "Particle2D" in focus[0] and "pk::PINK" in focus[0]:
        flipbook += "\npk::PINK"
    missing = [token for token in expected if token not in flipbook]
    require(not missing, f"flipbook semantic token bindings are missing: {', '.join(missing)}")
    return {"tokens": list(expected)}


def run(exe, args, commands):
    command = [str(exe), *map(str, args)]
    record = {"command": command, "exit_code": None}
    commands.append(record)
    env = dict(os.environ, RUST_LOG="warn,me_gpu::device=info", NO_COLOR="1")
    try:
        result = subprocess.run(command, cwd=ROOT, env=env, timeout=180, capture_output=True, check=False)
    except (OSError, subprocess.TimeoutExpired) as error:
        record["error"] = str(error)
        raise
    record["exit_code"] = result.returncode
    stdout, stderr = [ANSI.sub("", stream.decode("utf-8", errors="replace")) for stream in (result.stdout, result.stderr)]
    if result.returncode:
        record["diagnostic_tail"] = (stdout + "\n" + stderr).strip().splitlines()[-6:]
    return result.returncode, stdout, stderr


def particle_rows(text, frame):
    rows = {}
    for line in text.splitlines():
        if not line.startswith("Particle2D "):
            continue
        match = ROWS.fullmatch(line)
        require(match is not None, f"malformed Player diagnostic: {line[:300]}")
        tick, name, *values, indices = match.groups()
        require(int(tick) == frame and name not in rows, f"{name}: duplicate row or incorrect F{tick}")
        rows[name] = {key: None if value == "none" else int(value) for key, value in zip(FIELDS, values)}
        rows[name]["frame_indices"] = json.loads(indices) if indices is not None else None
    return rows


def assert_samples(image, samples):
    actual = []
    for x, y, r, g, b, a, tolerance in samples:
        pixel = image.getpixel((x, y))
        expected = (r, g, b, a)
        require(all(abs(left - right) <= tolerance for left, right in zip(pixel, expected)),
                f"({x},{y}) got {pixel}, expected {expected} ±{tolerance}")
        actual.append([x, y, *pixel])
    return actual


def delta(left, right):
    diff = ImageChops.difference(left, right)
    return {"different_pixels": sum(any(pixel) for pixel in diff.getdata()),
            "max_channel_diff": max(high for _, high in diff.getextrema())}


def compare(left, right, samples=()):
    with Image.open(left) as a, Image.open(right) as b:
        require(a.size == b.size == SIZE and a.mode == b.mode == "RGBA", f"invalid RGBA capture pair {left.name}, {right.name}")
        result = delta(a, b)
        require(result["different_pixels"] == 0, f"{left.name} vs {right.name}: {result}")
        editor = assert_samples(a, samples)
        player = assert_samples(b, samples)
    return {"delta": result, "left_samples": editor, "right_samples": player}


def player_commands(player, project, path, frame, png):
    return player, ["--project", project, "--scene", path.as_posix(), "--width", SIZE[0], "--height", SIZE[1],
                    "--frames", frame, "--headless-capture", png]


def pair(player, scratch, editor_out, commands, variant, path, frame, case=None):
    label = f"{variant}-{path.name.split('.')[0]}-f{frame}" if not variant.startswith("legacy-") else f"{variant}-f{frame}"
    project = editor_out / ("legacy" if variant.startswith("legacy-") else variant)
    png = scratch / f"{label}-player.png"
    exe, args = player_commands(player, project, path, frame, png)
    code, stdout, stderr = run(exe, args, commands)
    require(code == 0, f"{label}: Player exited {code}")
    rows = particle_rows(stdout, frame)
    editor = load(editor_out / f"{label}.json")
    require(editor["frame"] == frame, f"{label}: wrong Editor frame")
    require(rows == {name: {key: row[key] for key in (*FIELDS, "frame_indices")} for name, row in editor["emitters"].items()},
            f"{label}: draw diagnostics differ")
    if case is not None:
        require({name: row["frame_indices"] for name, row in rows.items()} == case["indices"],
                f"{label}: wrong frame_indices {rows}")
        for name, row in rows.items():
            if name.endswith("_Capacity"):
                ordinals = case["ordinals"]
                wanted = (ordinals[0], ordinals[-1]) if ordinals else (None, None)
                require([row[field] for field in FIELDS[1:6]] == case["capacity"] and
                        (row["first_ordinal"], row["last_ordinal"]) == wanted, f"{label}: wrong capacity or ordinal bounds")
    warnings = [line for line in (stdout + "\n" + stderr).splitlines() if "WARN" in line and
                re.search(r"particle|flipbook", line, re.IGNORECASE)]
    if variant == "base" and path in (scene("EmptySlotSolid"), scene("EmptyTable")):
        count = int(path == scene("EmptyTable"))
        require(len(warnings) == count and (not count or "EmptyFlipbookTable" in warnings[0] or "0 frames" in warnings[0]),
                f"{label}: expected {count} particle warnings, got {len(warnings)}")
    return {"frame": frame, "scene": path.as_posix(), "exit_code": code, "emitters": rows, "particle_warnings": len(warnings),
            **compare(editor_out / f"{label}.png", png, case["samples"] if case else ())}, png, stdout


def missing_slice(player, scratch, editor_out, commands):
    png = scratch / "missing-f0.png"
    exe, args = player_commands(player, editor_out / "missing-slice", scene("MissingSliceLoop"), 0, png)
    code, stdout, stderr = run(exe, args, commands)
    diagnostic = stdout + "\n" + stderr
    require(code != 0 and not png.exists() and "frames[1]" in diagnostic and re.search(r"missing|slice", diagnostic, re.I),
            f"C2 F0 preflight: exit={code}, png={png.exists()}, missing frames[1] diagnostic")
    return {"exit_code": code, "png_created": False, "frame": 0, "bad_slot": 1}


def repack_hashes(editor_out):
    hashes = source_hashes(ROOT)
    for variant in ("base", "padding8", "missing-page"):
        project = editor_out / variant
        actual = source_hashes(project)
        require(actual == hashes, f"{variant}: modified authored file(s): {[key for key in hashes if hashes[key] != actual[key]]}")
        expected_padding = 2 if variant == "base" else 8
        require(re.search(rf"padding_px:\s*{expected_padding}\b", (project / ATLAS).read_text(encoding="utf-8")),
                f"{variant}: expected padding {expected_padding}")
        has_pages = any(filesystem_path(project / "Library/Cache/sprite-atlas").rglob("*.mcook"))
        require(has_pages == (variant != "missing-page"), f"{variant}: incorrect baked page presence")
    return {"source_sha256": hashes, "modified_source_files": 0, "padding": [2, 8]}


def read_batch(editor_out, frame):
    report = load(editor_out / f"batch-f{frame}.json")
    require(report["bindless_slots_per_page"] == 1, f"B F{frame}: split probe did not use single-slot bindings")
    for name, batches in report["batches"].items():
        expected = [frame, frame - 1] if name == "SortOldest_Emitter" else [frame - 1, frame]
        require(len(batches) == 2 and [batch[3] for batch in batches] == expected and batches[0][0] < batches[1][0]
                and batches[0][1] != batches[1][1] and batches[0][4] != batches[1][4],
                f"B F{frame} {name}: missing adjacent cross-page Draw Calls")
    require(set(report["batches"]) == {"SortOldest_Emitter", "SortYoungest_Emitter"}, "B: missing painter trace")
    return report


def verify(editor, player, baseline, run_id):
    evidence = EVIDENCE.resolve()
    require(evidence == EVIDENCE and evidence.is_relative_to(ROOT), "artifact directory redirects outside the expected path")
    output = evidence / run_id
    output.mkdir(parents=True, exist_ok=False)
    scratch = output / "staging"
    summary = {"candidate": {}, "commands": [], "checks": {}, "untested": []}
    commands = summary["commands"]
    checks = summary["checks"]

    def check(name, function, *args):
        try:
            value = function(*args)
            checks[name] = {"status": "passed", "result": value}
            return value
        except (AssertionError, KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
            checks[name] = {"status": "failed", "error": str(error)}
            return None

    try:
        scratch.mkdir()
        editor_out = scratch / "editor"
        check("fixture-assets", check_assets)
        check("visual-tokens", tokens)
        for role, exe in (("editor", editor), ("player", player), ("baseline-player", baseline)):
            if exe is not None:
                code, stdout, _ = run(exe, ["--engine-info"], commands)
                summary["candidate"][role] = {"path": str(exe), "sha256": sha(exe), "engine_info": stdout.strip(), "exit_code": code}
        code, _, _ = run(editor, ["--nographics", "--verify-particles-2d-flipbook", editor_out], commands)
        receipt = check("editor-receipt", load, editor_out / "summary.json")
        if receipt is not None:
            for item in receipt["cases"]:
                checks[item["name"]] = {"status": "passed" if item["passed"] else "failed", "error": item["error"]}
            def editor_identity():
                require(code == 0 and receipt["failed"] == 0 and receipt["passed"] == len(receipt["cases"])
                        and all(any(case["name"].startswith(f"UE-PF-{n:02}") for case in receipt["cases"]) for n in range(1, 7)),
                        f"Editor exited {code} or did not complete all Editor/UE gates")
                require(receipt["size"] == list(SIZE) and receipt["format"] == "Rgba8UnormSrgb", "wrong Editor target")
                for role in ("editor", "player"):
                    candidate = summary["candidate"][role]
                    require(candidate["exit_code"] == 0 and all(f'{field}:"{receipt[key]}"' in candidate["engine_info"]
                            for field, key in [("engine_version", "engine_version"), ("build_id", "build_id")]),
                            f"{role}: engine identity differs from the Editor capture")
                return {"passed": receipt["passed"], "failed": receipt["failed"], "adapter": receipt["adapter"]}
            check("editor-exit-and-build-identity", editor_identity)

        def run_pair(variant, scene_path, frame, case=None):
            label = f"{variant}/{scene_path.name}/F{frame}"
            result = check(label, pair, player, scratch, editor_out, commands, variant, scene_path, frame, case)
            if result:
                checks[label]["result"] = result[0]
            return result

        if (editor_out / "base").is_dir():
            for name, frames in CONTRACT.items():
                for frame, case in frames.items():
                    run_pair("base", scene(name), int(frame), case)
            for frame in (2, 3, 4):
                check(f"B/single-slot-draw-order/F{frame}", read_batch, editor_out, frame)
        else:
            summary["untested"].append("A/B/C1 matrix and B Draw Call evidence: Editor did not create base project")

        if (editor_out / "missing-slice").is_dir():
            check("C2/player-f0-preflight", missing_slice, player, scratch, editor_out, commands)
        else:
            summary["untested"].append("C2 Player preflight: Editor did not create isolated project")

        if (editor_out / "missing-page").is_dir():
            check("C3/repack-source-sha256", repack_hashes, editor_out)
            for variant in ("padding8", "missing-page"):
                for frame in range(1, 5):
                    case = CONTRACT["LifetimeLoop"][str(frame)]
                    result = run_pair(variant, scene("LifetimeLoop"), frame, case)
                    if result:
                        check(f"C3/{variant}/zero-delta-from-padding2/F{frame}", compare,
                              scratch / f"base-LifetimeLoop-f{frame}-player.png", result[1])
        else:
            summary["untested"].append("C3 padding 8 and missing-page captures: Editor did not prepare both variants")

        legacy_project = editor_out / "legacy"
        if (legacy_project / LEGACY.with_name("Original.mscene.ron")).is_file():
            for frame in range(11):
                original = run_pair("legacy-original", LEGACY.with_name("Original.mscene.ron"), frame)
                reopened = run_pair("legacy-reopened", LEGACY, frame)
                if original and reopened:
                    def same_legacy():
                        lines = lambda text: [line for line in text.splitlines() if line.startswith("Particle2D ")]
                        require(lines(original[2]) == lines(reopened[2]) and all("frame_indices" not in line for line in lines(original[2])),
                                f"legacy F{frame}: particle log changed on save/reopen")
                        rendered = compare(original[1], reopened[1])
                        if baseline is not None:
                            png = scratch / f"pre-flipbook-f{frame}.png"
                            path = LEGACY.with_name("Original.mscene.ron")
                            exe, args = player_commands(baseline, legacy_project, path, frame, png)
                            code, stdout, _ = run(exe, args, commands)
                            require(code == 0 and lines(stdout) == lines(reopened[2]), f"pre-flipbook F{frame}: exit {code} or log changed")
                            rendered["pre_flipbook_delta"] = compare(png, reopened[1])["delta"]
                        return rendered
                    check(f"C4/legacy-byte-comparison/F{frame}", same_legacy)
                elif baseline is not None:
                    summary["untested"].append(f"C4 pre-flipbook F{frame}: current Player comparison did not pass")
        else:
            summary["untested"].append("C4 legacy F0–F10: Editor did not create the original scene copy")
        if baseline is None:
            summary["untested"].append("C4 pre-feature binary delta: supply --baseline-player to compare against the pre-flipbook Player")
    except (OSError, subprocess.SubprocessError, ValueError, AssertionError) as error:
        checks["orchestration"] = {"status": "failed", "error": str(error)}
    finally:
        try:
            if scratch.exists():
                require(scratch.resolve() == scratch and scratch.is_relative_to(output), "staging directory redirected outside the run")
                shutil.rmtree(filesystem_path(scratch))
        except (AssertionError, OSError) as error:
            checks["staging-cleanup"] = {"status": "failed", "error": str(error)}
        else:
            checks["staging-cleanup"] = {"status": "passed"}
        summary["passed"] = sum(item["status"] == "passed" for item in checks.values())
        summary["failed"] = len(checks) - summary["passed"]
        (output / "summary.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"Particle Flipbook: {summary['passed']} passed, {summary['failed']} failed, {len(summary['untested'])} untested; {output / 'summary.json'}")
    return int(summary["failed"] != 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path)
    parser.add_argument("--player", type=Path)
    parser.add_argument("--baseline-player", type=Path)
    parser.add_argument("--run-id", default=uuid4().hex)
    parser.add_argument("--check-assets", action="store_true", help="validate checked-in fixture assets without launching a candidate")
    args = parser.parse_args()
    if args.check_assets:
        print(json.dumps(check_assets()))
        return 0
    if not args.editor or not args.player:
        parser.error("--editor and --player are required")
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", args.run_id):
        parser.error("--run-id must be a single alphanumeric directory name")
    return verify(args.editor.resolve(strict=True), args.player.resolve(strict=True),
                  args.baseline_player.resolve(strict=True) if args.baseline_player else None, args.run_id)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (AssertionError, OSError, ValueError) as error:
        sys.exit(f"Particle Flipbook acceptance failed: {error}")

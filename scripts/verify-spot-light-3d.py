#!/usr/bin/env python3
"""Run 3D Spot Light acceptance against a pinned checkout and fixed host binaries."""

import argparse
from hashlib import file_digest
import json
import os
from pathlib import Path
import re
import subprocess
import sys

from PIL import Image, ImageChops, ImageStat


PACK = Path("assets/spot-light-3d")
SHOWCASE_PROJECT = Path("assets/pbr-showcase")
SHOWCASE_SCENE = "scenes/Main.mscene"
EVIDENCE = Path("tmp/docs-artifacts")
STANDARD = (640, 360)
LARGE = (1280, 720)
CASES = (
    "Main", "Point", "Rotated", "Near", "Far", "BeyondRange", "Shadow", "ShadowsOff",
    "HardEdge", "Scaled", "Degenerate", "ClampedRange", "Angle160", "Angle170",
    "Angle170Off", "Angle170Pair", "ParentOff", "Disabled", "PointParentOff", "Directional",
    "DirectionalParentOff", "Legacy",
)
SHADOW_SLOTS = {"Point": 1, "Legacy": 1, "Shadow": 1, "ShadowsOff": 0,
                "Angle160": 1, "Angle170": 0, "Angle170Off": 0, "Angle170Pair": 0, "ParentOff": 0, "PointParentOff": 0}
WIDE_WARNINGS = {"Angle170": 1, "Angle170Off": 0, "Angle170Pair": 2}
PROBES = {"axis": (0.0, 0.0), "inner": (0.8, 0.0), "transition": (1.65, 0.0),
          "outside": (2.8, 0.0), "negative": (-1.2, 0.0), "hard_in": (2.2, 0.0),
          "hard_out": (2.42, 0.0), "unblocked": (-0.8, 0.0), "positive_z": (0.0, 1.65)}


class VerifyError(Exception):
    pass


def require(condition, message):
    if not condition:
        raise VerifyError(message)


def git(repo, *args):
    return subprocess.check_output(["git", "-C", repo, *args], text=True).strip()


def fingerprint(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def load_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def png(path, size):
    with Image.open(path) as image:
        require(image.mode == "RGBA" and image.size == size, f"{path.name}: expected {size} RGBA capture")
        return image.copy()


def probe(image, name):
    x, z = PROBES[name]
    scale = image.height / 9
    return image.getpixel((round(image.width / 2 + x * scale), round(image.height / 2 + z * scale)))[:3]


def luma(rgb):
    return sum(v * coefficient for v, coefficient in zip(rgb, (0.2126, 0.7152, 0.0722)))


def channel_difference(a, b):
    return max(abs(aa - bb) for aa, bb in zip(a, b))


def image_delta(a, b):
    return tuple(high for _, high in ImageChops.difference(a, b).getextrema())


def sizes(case):
    return (STANDARD, LARGE) if case in ("Main", "Rotated") else (STANDARD,)


def filename(case, size):
    return f"{case}-{size[0]}x{size[1]}.png"


def summary_of(frame):
    rgb = frame.convert("RGB")
    stat = ImageStat.Stat(rgb)
    return {"size": frame.size, "mean_luma": round(luma(stat.mean), 2),
            "channel_span": [hi - lo for lo, hi in stat.extrema]}


class Run:
    def __init__(self, repo, output, candidate, bins):
        self.repo = repo
        self.output = output
        self.bins = bins
        self.report = {"candidate": candidate, "binaries": {}, "commands": [], "checks": {}, "metrics": {}}
        self.env = {**os.environ, "RUST_LOG": "info", "NO_COLOR": "1"}
        (output / "logs").mkdir()

    def check(self, check_name, passed, detail=None):
        self.report["checks"][check_name] = {"passed": bool(passed), "detail": detail}
        return passed

    def invoke(self, name, role, *args, env_overrides=None):
        command = [self.bins[role], *args]
        log = self.output / "logs" / f"{name}.log"
        info = {"args": list(map(str, command)), "log": str(log.relative_to(self.output))}
        if env_overrides:
            info["env_overrides"] = env_overrides
        self.report["commands"].append(info)
        with log.open("xb") as stream:
            try:
                info["exit_code"] = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT,
                                                   cwd=self.repo, env=self.env | (env_overrides or {}), timeout=300).returncode
            except subprocess.TimeoutExpired:
                info["exit_code"] = None
        return info["exit_code"], log

    def identify(self, expected_build):
        for role, binary in self.bins.items():
            status, log = self.invoke(f"{role}-engine-info", role, "--engine-info")
            require(status == 0, f"{role} --engine-info failed; see {log.name}")
            source = log.read_text(encoding="utf-8").strip()
            info = {}
            for key in ("engine_version", "build_id", "host_os", "host_arch"):
                match = re.search(rf'\b{key}:("(?:[^"\\]|\\.)*")', source)
                require(match, f"{role} --engine-info lacks {key}")
                info[key] = json.loads(match[1])
            match = re.search(r"\brole:(\w+)", source)
            require(match, f"{role} --engine-info lacks role")
            info["role"] = match[1]
            require(info["role"].lower() == role, f"{role} has incorrect engine role")
            self.report["binaries"][role] = {"path": str(binary), "sha256": fingerprint(binary), **info}
        editor, player = (self.report["binaries"][host] for host in ("editor", "player"))
        require((editor["engine_version"], editor["build_id"]) == (player["engine_version"], player["build_id"]),
                "Editor and Player engine names or build IDs differ")
        if expected_build is not None:
            require(editor["build_id"] == expected_build, "binary build ID differs from --build-id")

    def capture_player(self, project, case, scene, size):
        width, height = size
        tag = f"player-{case}-{width}x{height}"
        path = self.output / "player" / filename(case, size)
        debugger = self.output / "player" / "frame-debug" / case
        args = ["--project", project, "--scene", scene, "--width", str(width), "--height", str(height),
                "--frames", "0", "--headless-capture", path]
        if case != "Showcase":
            args.append("--dark-room")
        if case in SHADOW_SLOTS:
            args += ["--frame-debug-capture", debugger, "--no-gpu-timestamps"]
        status, log = self.invoke(tag, "player", *args)
        if not self.check(tag, status == 0, {"exit_code": status, "log": log.name}):
            return
        if case in SHADOW_SLOTS:
            evidence = (debugger / "report.ron").read_text(encoding="utf-8")
            slots = set(re.findall(r'pass_label:\s*"shadow_local_pass\[(\d+)\]"', evidence))
            self.check(f"Player {case} local shadow slots", len(slots) == SHADOW_SLOTS[case], sorted(slots))
            self.check(f"Player {case} omits editor overlay", "me-render-overlay" not in evidence)
        if case in WIDE_WARNINGS:
            messages = log.read_text(encoding="utf-8", errors="replace").splitlines()
            count = sum("SpotShadowAngleLimitExceeded" in line for line in messages)
            self.check(f"Player {case} wide-angle diagnostics", count == WIDE_WARNINGS[case],
                       {"expected": WIDE_WARNINGS[case], "observed": count})


def verify_fixture(run):
    repo = run.repo
    paths = ("meproject.ron", "scenes/Main.mscene.ron", "scenes/LegacySpotNamedPointV19.mscene.bin", "assets/PlayProbe.js")
    identities = set()
    for path, expected in zip(paths, ("Raw", "Scene", "Scene", "Script")):
        asset = PACK / path
        sidecar = asset.with_name(asset.name + ".meta")
        require(len(git(repo, "ls-files", "--", asset, sidecar).splitlines()) == 2, f"missing tracked pair {asset}")
        text = (repo / sidecar).read_text(encoding="utf-8")
        guid = re.search(r"guid:\s*\(\(([0-9,\s]+)\)\)", text)
        require(guid and f"importer: {expected}," in text and "schema_version: 2," in text, f"invalid importer or sidecar schema {sidecar}")
        identity = bytes(int(n) for n in re.findall(r"\d+", guid[1]))
        require(len(identity) == 16 and any(identity) and identity not in identities, f"invalid or repeated GUID for {asset}")
        identities.add(identity)
    with (repo / PACK / paths[2]).open("rb") as archive:
        require(archive.read(8) == b"MSCENE19", "frozen point archive header changed")
    run.report["fixture"] = {path: fingerprint(repo / PACK / path) for path in paths}
    require(run.report["fixture"][paths[2]] == "624d49a56f153b59a8cf0d16f747c2e23503c24d3fe20bc098460bfafba928c0",
            "historical MSCENE19 archive bytes changed")
    require(not git(repo, "status", "--porcelain", "--untracked-files=all", "--", PACK, SHOWCASE_PROJECT),
            "fixture and Showcase paths contain uncommitted files")
    run.check("fixture pairs and frozen archive header", True, len(paths))


def photometry(run, host, directory):
    frames = {case: png(directory / filename(case, STANDARD), STANDARD) for case in CASES}
    samples = {case: {name: probe(frame, name) for name in PROBES} for case, frame in frames.items()}
    light = {case: {name: luma(rgb) for name, rgb in probes.items()} for case, probes in samples.items()}

    def check(name, passed, detail=None):
        return run.check(f"{host} {name}", passed, detail)

    def dark(case, name):
        return max(samples[case][name]) <= 1

    def same(case, reference, point):
        return channel_difference(samples[case][point], samples[reference][point]) <= 1

    axis, inner, transition, outside = (light["Main"][p] for p in ("axis", "inner", "transition", "outside"))
    check("cone luma order", axis > inner > transition > outside and axis >= 120)
    check("inner cone equals Point", all(same("Main", "Point", p) for p in ("axis", "inner")))
    check("smooth transition", 0.20 * inner <= transition <= 0.70 * inner and transition < light["Point"]["transition"])
    check("cone outside and Point contrast", dark("Main", "outside") and light["Point"]["outside"] > 40)
    check("rotation tracks local -Z", light["Rotated"]["outside"] >= 80 and dark("Rotated", "negative"))
    check("near/far falloff", light["Near"]["axis"] > axis > light["Far"]["axis"] > 10)
    check("range cutoff", dark("BeyondRange", "axis"))
    check("perspective shadow and unchanged axis", light["Shadow"]["inner"] <= 0.1 * inner and same("Shadow", "Main", "axis"))
    check("shadow switch restores receiver", same("ShadowsOff", "Main", "inner") and same("ShadowsOff", "Main", "axis"))
    check("equal angles hard edge", same("HardEdge", "Point", "hard_in") and dark("HardEdge", "hard_out"))
    check("nonuniform scale retains light", all(same("Scaled", "Main", point) for point in PROBES))
    check("degenerate axis and negative range are dark", all(dark(case, "axis") for case in ("Degenerate", "ClampedRange")))
    check("angle 160 direct lighting", light["Angle160"]["axis"] >= 120)
    check("angle 170 direct lighting without occlusion", light["Angle170"]["outside"] > 40
          and all(same("Angle170", "Angle170Off", point) for point in PROBES))
    check("disabled Spot and inactive ancestor", all(dark(case, "axis") for case in ("Disabled", "ParentOff", "PointParentOff")))
    check("directional light and inactive ancestor", light["Directional"]["axis"] > 40 and dark("DirectionalParentOff", "axis"))
    check("historical Point casts an omnidirectional light and a shadow",
          light["Legacy"]["outside"] > 40 and light["Legacy"]["inner"] <= 0.35 * light["Legacy"]["unblocked"])
    run.report["metrics"][host] = {"probes_rgb": samples}
    print(f"{host} luma | axis={axis:.2f} inner={inner:.2f} transition={transition:.2f} outside={outside:.2f} "
          f"rotated={light['Rotated']['outside']:.2f} near={light['Near']['axis']:.2f} far={light['Far']['axis']:.2f} "
          f"shadow={light['Shadow']['inner']:.2f} wide170={light['Angle170']['outside']:.2f}", flush=True)


def validate_parity(run, editor_dir, player_dir):
    for case in CASES:
        for size in sizes(case):
            name = filename(case, size)
            editor, player = (png(directory / name, size) for directory in (editor_dir, player_dir))
            probes = max(channel_difference(probe(editor, point), probe(player, point)) for point in PROBES)
            detail = {"sample_rgb_max": probes}
            if case in ("Main", "Rotated"):
                detail["frame_rgba_max"] = image_delta(editor, player)
                print(f"{name.removesuffix('.png')} | sample ΔRGB={probes} frame ΔRGBA={detail['frame_rgba_max']}", flush=True)
            run.check(f"dual-host {name}", probes <= 1 and max(detail.get("frame_rgba_max", (0,))) <= 1, detail)
            if size == LARGE:
                for host, frame in (("editor", editor), ("player", player)):
                    if case == "Main":
                        values = [luma(probe(frame, p)) for p in ("axis", "inner", "transition", "outside")]
                        passed = values[0] >= 120 and values[0] > values[1] > values[2] > values[3] and max(probe(frame, "outside")) <= 1
                    else:
                        passed = luma(probe(frame, "outside")) >= 80 and max(probe(frame, "negative")) <= 1
                    run.check(f"{host} {name} absolute probes", passed)


def verify(run):
    verify_fixture(run)
    editor_dir = run.output / "editor"
    player_dir = run.output / "player"
    player_dir.mkdir()
    # Showcase loads from the checkout. Leave its disk cache untouched during this photometry probe.
    status, log = run.invoke("editor-verify", "editor", "--nographics", "--verify-spot-light-3d", editor_dir,
                             env_overrides={"MENGINE_EDITOR_FAST_CACHE_MAX_MIB": "0"})
    run.check("Editor verifier exit", status == 0, {"exit_code": status, "log": log.name})
    require((editor_dir / "summary.json").is_file(), "Editor did not generate its report; see editor-verify.log")
    summary = load_json(editor_dir / "summary.json")
    run.report["editor"] = summary
    identity = run.report["binaries"]["editor"]
    require((summary["version"], summary["build"]) == (identity["engine_version"], identity["build_id"]),
            "Editor report identity differs from --engine-info")
    require(summary["failed"] == sum(not case["passed"] for case in summary["cases"]), "invalid Editor checks summary")
    run.check("Editor structural checks", summary["failed"] == 0, summary["failed"])
    editor_logs = log.read_text(encoding="utf-8", errors="replace").splitlines()
    count = sum("SpotShadowAngleLimitExceeded" in line for line in editor_logs)
    run.check("Editor wide-angle diagnostics", count == sum(WIDE_WARNINGS.values()), count)
    directions = {"Main": "scenes/Main.mscene.ron", "Legacy": "scenes/LegacySpotNamedPointV19.mscene.bin"}
    expected = [{"case": case, "scene": directions.get(case, f"scenes/{case}.mscene.ron"),
                 "sizes": [list(size) for size in sizes(case)]} for case in CASES]
    require(summary["inputs"] == expected and summary["project"] == "project", "Editor produced a different fixture matrix")
    project = editor_dir / "project"
    for entry in expected:
        for size in entry["sizes"]:
            run.capture_player(project, entry["case"], entry["scene"], size)
    run.capture_player(run.repo / SHOWCASE_PROJECT, "Showcase", SHOWCASE_SCENE, STANDARD)
    for host, directory in (("editor", editor_dir), ("player", player_dir)):
        frame = directory / filename("Showcase", STANDARD)
        if frame.is_file():
            stats = summary_of(png(frame, STANDARD))
            run.check(f"{host} PBR Showcase", stats["mean_luma"] > 6 and max(stats["channel_span"]) >= 32, stats)
        photometry(run, host, directory)
    validate_parity(run, editor_dir, player_dir)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1], help="clean checkout of the candidate")
    parser.add_argument("--candidate", required=True, help="Git object ID of the integrated candidate")
    parser.add_argument("--editor", type=Path, required=True, help="fixed me-editor executable")
    parser.add_argument("--player", type=Path, required=True, help="fixed me-player executable")
    parser.add_argument("--output", type=Path, required=True, help="fresh run directory under the candidate's tmp/docs-artifacts")
    parser.add_argument("--build-id", help="optional expected --engine-info build ID")
    args = parser.parse_args()
    run = None
    try:
        repo = args.repo.resolve(strict=True)
        require(re.fullmatch(r"[a-fA-F0-9]{7,40}", args.candidate), "--candidate must be a Git commit SHA")
        candidate = git(repo, "rev-parse", "--verify", f"{args.candidate}^{{commit}}")
        require(candidate == git(repo, "rev-parse", "HEAD") and not git(repo, "status", "--porcelain", "--untracked-files=no"),
                "candidate checkout must have the expected HEAD and no tracked changes")
        evidence = (repo / EVIDENCE).resolve()
        output = args.output if args.output.is_absolute() else repo / args.output
        output = output.resolve()
        require(evidence == repo / EVIDENCE and output != evidence and output.is_relative_to(evidence),
                f"output must be a new run directory under {EVIDENCE}")
        require(subprocess.run(["git", "-C", repo, "check-ignore", "-q", "--", str(output)],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0, "output directory must be Git-ignored")
        binaries = {role: getattr(args, role).resolve(strict=True) for role in ("editor", "player")}
        require(all(path.is_file() for path in binaries.values()), "fixed host executable path must be a file")
        output.mkdir(parents=True, exist_ok=False)
        run = Run(repo, output, candidate, binaries)
        run.identify(args.build_id)
        verify(run)
    except (VerifyError, OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        if run is None:
            print(f"Spot Light verification failed: {error}", file=sys.stderr)
            return 1
        run.check("verification completed", False, str(error))
    if run is None:
        return 1
    for role, identity in run.report["binaries"].items():
        try:
            run.check(f"{role} binary stable", fingerprint(run.bins[role]) == identity["sha256"])
        except OSError as error:
            run.check(f"{role} binary stable", False, str(error))
    checks = run.report["checks"]
    failed = [name for name, outcome in checks.items() if not outcome["passed"]]
    run.report["failed"] = failed
    (run.output / "summary.json").write_text(json.dumps(run.report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"Spot Light | {len(checks) - len(failed)} passed, {len(failed)} failed | {run.output / 'summary.json'}")
    if failed:
        print("Failed: " + ", ".join(failed[:12]), file=sys.stderr)
    return int(bool(failed))


if __name__ == "__main__":
    raise SystemExit(main())

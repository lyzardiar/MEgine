#!/usr/bin/env python3
"""Check a fixed Sprite normal 2D candidate without building or opening a window."""
import argparse
from collections import Counter
from datetime import datetime, timezone
from itertools import combinations
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent / "sprite-normal-2d"))

from PIL import Image
from fixture import ATLAS, GEM, IDS, PACK, SCENES, SIZE, normal_atlas, require, scene_path, validate
from oracle import TABLE, compare_pixels, delta, exact_diff, hud, sample_diff, spec_discrepancies
from projects import COLOR_FALLBACK, DRIVER_PHASES, STAGES, active_atlas, check_atlas, check_draws, io_path, prepare, prepare_legacy

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d"
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
GPU = re.compile(r"initialized single GpuDevice.*?\badapter=(.+?)\s+backend=(\S+)")
ENGINE = re.compile(r'engine_version:\s*"([^"]+)",\s*build_id:\s*"([^"]+)",\s*host_os:\s*"([^"]+)",\s*host_arch:\s*"([^"]+)",\s*role:\s*(\w+)')
WARNINGS = {
    "missing-normal": "SpriteNormalMissing", "mismatch-size": "SpriteNormalSizeMismatch", "srgb": "SpriteNormalColorSpaceMismatch",
}
DESKTOP = {
    "DESK-NL-01": "Drag the normal PNG from Project onto the picker, then draw a full circle with the real mouse in Lit Orbit. Drop binds the draft; the facing facet tracks the light without jumps or dirty flags.",
    "DESK-NL-02": "In the windowed Scene view, drag PointLight across several gems and ShadowWall. Highlight motion is continuous and the hard umbra has no residual point-light highlight.",
    "DESK-NL-03": "Move the window between 100% and 150%/200% DPI displays with a 200 px Inspector. Normal Scale, Fix Now and the atlas preview remain legible, scrollable and reachable by mouse.",
}


def image(path):
    with Image.open(path) as frame:
        return frame.convert("RGBA")


def fingerprint(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def staged_fixture():
    names = subprocess.check_output(["git", "ls-files", "-z", "--", PACK.as_posix()], cwd=ROOT)
    indexed = {name.decode("utf-8") for name in names.split(b"\0") if name}
    files = {str((PACK / name).as_posix()) for name in IDS}
    expected = files | {name + ".meta" for name in files}
    require(indexed == expected, "Git index does not contain exactly ten fixture sidecar pairs")
    for name in sorted(indexed):
        blob = subprocess.check_output(["git", "cat-file", "blob", ":" + name], cwd=ROOT)
        require(blob == (ROOT / name).read_bytes(), f"{name}: Git index differs from the verified fixture")
    print("10 fixture asset/sidecar pairs match the Git index")


def git_revision(expected):
    def rev(spec):
        process = subprocess.run(["git", "rev-parse", "--verify", f"{spec}^{{commit}}"], cwd=ROOT,
                                 capture_output=True, text=True, check=False)
        require(process.returncode == 0, f"cannot resolve Git revision {spec}")
        return process.stdout.strip()
    current = rev("HEAD")
    require(expected is None or current == rev(expected), f"checkout {current} differs from --candidate {expected}")
    return current


class Run:
    def __init__(self, output, binaries, candidate):
        self.output = output
        self.binaries = binaries
        self.receipt = {"candidate": candidate, "binaries": {}, "commands": [], "checks": {},
                        "adapters": {}, "spec_discrepancies": spec_discrepancies(), "desktop_pending": DESKTOP}
        self.env = dict(os.environ, RUST_LOG="warn,me_gpu::device=info,me_render::sprite_assets=debug")
        self.frames = {}
        self.failures = 0
        self.pending = 0

    def invoke(self, tag, role, *args, cwd=ROOT, timeout=120):
        path = self.output / "logs" / f"{tag}.log"
        command = [str(self.binaries[role]), *map(str, args)]
        record = {"tag": tag, "argv": command, "cwd": str(cwd)}
        self.receipt["commands"].append(record)
        with path.open("w", encoding="utf-8") as log:
            try:
                process = subprocess.run(command, cwd=cwd, env=self.env, stdout=log, stderr=subprocess.STDOUT,
                                         timeout=timeout, check=False)
                record["exit_code"] = process.returncode
            except subprocess.TimeoutExpired:
                record["exit_code"] = None
                record["point"] = f"timeout after {timeout}s"
            except OSError as error:
                record["exit_code"] = None
                record["point"] = str(error)
        return record, ANSI.sub("", path.read_text(encoding="utf-8", errors="replace"))

    def good(self, tag, role, *args, **options):
        record, log = self.invoke(tag, role, *args, **options)
        require(record["exit_code"] == 0, f"{tag} exit {record['exit_code']}: {record.get('point', 'see logs/' + tag + '.log')}")
        return log

    def check(self, name, action):
        try:
            data = action() or {}
        except (OSError, ValueError, KeyError, IndexError) as error:
            data = {"failure_points": [{"point": str(error)}]}
        failed = bool(data.get("failure_points"))
        self.failures += failed
        self.receipt["checks"][name] = {"status": "failed" if failed else "passed", **data}
        if failed:
            print(f"{name}: failed ({len(data['failure_points'])} failure point(s))")
        return not failed

    def skip(self, name, reason):
        self.pending += 1
        self.receipt["checks"][name] = {"status": "pending", "point": reason}

    def provenance(self, expected_build):
        identities = set()
        version = re.search(r'^\[workspace.package\][\s\S]+?^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
        for role, binary in self.binaries.items():
            log = self.good(f"info-{role}", role, "--engine-info", timeout=30)
            info = ENGINE.search(log)
            expected_role = role.split("-")[-1].capitalize()
            require(info is not None and info[5] == expected_role, f"{role}: cannot verify binary role")
            if not role.startswith("baseline-"):
                require(info[1] == version, f"{role}: engine version differs from candidate source")
                identities.add(info.groups()[:4])
            self.receipt["binaries"][role] = {"path": str(binary), "sha256": fingerprint(binary), "build_id": info[2]}
        require(len(identities) == 1, f"candidate build/host mismatch: {identities}")
        build = next(iter(identities))[1]
        require(expected_build is None or build == expected_build, f"candidate build {build} differs from --build-id {expected_build}")
        self.receipt["build_id"] = build
        return {"candidate_binaries": sum(not role.startswith("baseline-") for role in self.binaries)}

    def cook(self, project, tag):
        log = self.good(tag, "cli", "cook", project)
        require("Sprite Atlas catalog:" in log, f"{tag}: cook did not report a published Sprite Atlas")
        return log

    def editor(self, phase):
        tag = f"editor-{phase}"
        record, log = self.invoke(tag, "editor", "--nographics", "--verify-sprite-normal-2d", self.output,
                                  "--sprite-normal-2d-probe", phase, timeout=180)
        directory = self.output / phase / "editor"
        summary = json.loads((directory / "summary.json").read_text(encoding="utf-8"))
        require(bool(summary["adapter"]), f"{tag}: missing real adapter")
        self.receipt["adapters"][tag] = summary["adapter"]
        failed = [entry for entry in summary["checks"] if not entry["passed"]]
        if record["exit_code"] != 0 and not failed:
            failed.append({"point": f"{tag} exit {record['exit_code']}"})
        self.check(f"{tag}-probe", lambda: {"passed": summary["passed"], "failed": summary["failed"], "checks": summary["checks"],
                                            "failure_points": failed})
        if phase in WARNINGS:
            self.check(f"{tag}-warning", lambda: diagnostics(log, WARNINGS[phase]))
        for png in directory.glob("*.png"):
            self.frames["editor", phase, png.stem] = image(png)

    def capture_player(self, phase, name, *, project=None, scene=None, size=SIZE, role="player", trace=False, frames=0):
        project = project or self.output / phase / "project"
        path = scene or scene_path(name)
        tag = f"{role}-{phase}-{name}"
        directory = self.output / phase / role
        directory.mkdir(parents=True, exist_ok=True)
        png = directory / f"{name}.png"
        args = ["--project", project, "--scene", path, "--width", size[0], "--height", size[1], "--frames", frames, "--headless-capture", png]
        debug = directory / f"{name}-frame"
        if trace:
            args.extend(("--frame-debug-capture", debug, "--no-gpu-timestamps"))
        log = self.good(tag, role, *args)
        adapter = GPU.search(log)
        require(adapter is not None, f"{tag}: GPU backend/adapter absent from capture")
        self.receipt["adapters"][tag] = f"{adapter[2]} · {adapter[1]}"
        frame = image(png)
        require(frame.size == size, f"{tag}: wrong capture size {frame.size}, expected {size}")
        self.frames[role, phase, name] = frame
        result = {"dimensions": frame.size}
        if phase in WARNINGS:
            result.update(diagnostics(log, WARNINGS[phase]))
        if trace:
            report = (debug / "report.ron").read_text(encoding="utf-8")
            result.update(check_draws(name, report))
        if phase in (*STAGES, COLOR_FALLBACK) and name == "FlipRotation":
            result.update(bindings(log, phase))
        return result

    def pixels(self, role, phase, name, *, expected=None, variant=None):
        def check():
            frame = self.frames[role, phase, name]
            scene = expected or name
            data = compare_pixels(frame, scene, variant)
            if variant is None:
                for item in self.receipt["spec_discrepancies"]:
                    if item["scene"] != scene:
                        continue
                    actual = frame.getpixel(tuple(item["xy"]))[:3]
                    item.setdefault("observed", {})[f"{role}-{phase}-{name}"] = {
                        "rgb": actual, "actual_minus_table": delta(actual, item["table_rgb"]),
                        "actual_minus_formula": delta(actual, item["formula_rgb"]),
                    }
            return data
        self.check(f"{role}-{phase}-{name}-absolute", check)

    def conclude(self):
        checks = len(self.receipt["checks"])
        summary = {"passed": checks - self.failures - self.pending, "failed": self.failures, "pending": self.pending,
                   "spec_discrepancies": len(self.receipt["spec_discrepancies"])}
        self.receipt["summary"] = summary
        (self.output / "receipt.json").write_text(json.dumps(self.receipt, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"Sprite normal 2D: {summary['passed']} passed, {self.failures} failed, {self.pending} pending; "
              f"{summary['spec_discrepancies']} table/formula discrepancies; {self.output / 'receipt.json'}")
        return 1 if self.failures else 2 if self.pending else 0


def diagnostics(log, expected):
    counts = Counter(re.findall(r"\[(SpriteNormal(?:Missing|SizeMismatch|ColorSpaceMismatch))\]", log))
    require(counts == Counter({expected: 1}), f"diagnostics expected one [{expected}], got {dict(counts)}")
    return {"warning_counts": dict(counts)}


def bindings(log, phase):
    guid = bytes(IDS[GEM]).hex()
    atlas = bytes(IDS[ATLAS]).hex()
    own = [line for line in log.splitlines() if f"source_guid={guid}" in line.replace("-", "")]
    mode = "source" if phase in ("scatter", COLOR_FALLBACK) else "atlas"
    require(any(f"Sprite {mode} binding" in line and (mode == "source" or f"atlas={atlas}" in line.replace("-", "")) for line in own)
            and not any(f"Sprite {'atlas' if mode == 'source' else 'source'} binding" in line for line in own),
            f"Player {phase}: albedo did not use expected {mode} binding")
    fallback_page = {"page-fallback": 1, COLOR_FALLBACK: 0}.get(phase)
    if fallback_page is not None:
        require(re.search(rf"Sprite atlas {atlas} generation \S+ page {fallback_page}:.*Using source Sprite", log.replace("-", "")),
                f"Player {phase}: missing runtime fallback for page {fallback_page:02}")
    return {"albedo_binding": mode, "fallback_page": fallback_page}


def compare(run, options):
    roles = ("editor",) if options.editor_only else ("editor", "player")
    for role in roles:
        for name in SCENES:
            for first, second in combinations(STAGES, 2):
                run.check(f"{role}-{name}-{first}-vs-{second}", lambda: sample_diff(
                    run.frames[role, first, name], run.frames[role, second, name], name))
        for first in STAGES:
            run.check(f"{role}-FlipRotation-{first}-vs-{COLOR_FALLBACK}", lambda: sample_diff(
                run.frames[role, first, "FlipRotation"], run.frames[role, COLOR_FALLBACK, "FlipRotation"], "FlipRotation"))
        run.check(f"{role}-HUD-isolation", lambda: hud(run.frames[role, "scatter", "MixedOrder"], run.frames[role, "lights-off", "MixedOrder"]))
        recovery = ("override", "fix-now") if role == "editor" else ("override-recovered", "fix-recovered")
        for phase in ("guid-heal", *recovery):
            frame = "recovered" if role == "editor" and phase != "guid-heal" else "FlipRotation"
            run.check(f"{role}-{phase}-recovery-diff", lambda: sample_diff(
                run.frames[role, "scatter", "FlipRotation"], run.frames[role, phase, frame], "FlipRotation"))
    if not options.editor_only:
        for phase, names, _ in DRIVER_PHASES:
            for name in names:
                run.check(f"dual-{phase}-{name}", lambda: sample_diff(run.frames["editor", phase, name], run.frames["player", phase, name], name))
                if name == "MixedOrder":
                    run.check(f"dual-{phase}-HUD", lambda: exact_diff(
                        run.frames["editor", phase, name], run.frames["player", phase, name], (16, 16, 216, 48)))
        for source, recovered in (("override", "override-recovered"), ("fix-now", "fix-recovered")):
            run.check(f"dual-{recovered}", lambda: sample_diff(
                run.frames["editor", source, "recovered"], run.frames["player", recovered, "FlipRotation"], "FlipRotation"))


def legacy(run, options):
    project, cases = prepare_legacy(ROOT, run.output)
    run.check("legacy-cook", lambda: {"atlas_published": bool(run.cook(project, "legacy-cook"))})
    run.check("legacy-editor-probe-process", lambda: run.editor("legacy"))

    def first_edition(role):
        directory = project / "tmp/docs-artifacts/testing-batches/lighting-2d" / role
        run.good(f"{role}-first-edition", role, "--nographics", "--verify-lighting-2d", directory, cwd=project, timeout=180)
        summary = json.loads((directory / "summary.json").read_text(encoding="utf-8"))
        run.receipt["adapters"][f"{role}-first-edition"] = summary["gpu"]
        require(summary["failed"] == 0, f"{role}: first-edition Light2D checks failed")
        return {"passed": summary["passed"]}

    run.check("legacy-first-edition-editor", lambda: first_edition("editor"))
    if options.baseline_editor:
        run.check("legacy-first-edition-baseline", lambda: first_edition("baseline-editor"))
        root = project / "tmp/docs-artifacts/testing-batches/lighting-2d"
        for tag in ("Main", "TorchOff", "GlobalOff", "AllLightsOff", "OccluderMoved", "SelfShadowOn", "DarkCanvas", "TilemapSeam",
                    "atlas-Main", "pixel-1280x720", "pixel-1024x768"):
            run.check(f"legacy-first-edition-{tag}-zero", lambda: exact_diff(
                image(root / "baseline-editor" / f"{tag}.png"), image(root / "editor" / f"{tag}.png")))
    if options.editor_only:
        return
    for tag, (scene, size) in cases.items():
        run.check(f"{tag}-player", lambda: run.capture_player("legacy", tag, project=project, scene=scene, size=size, trace=True))
        run.check(f"{tag}-dual-zero", lambda: exact_diff(run.frames["editor", "legacy", tag], run.frames["player", "legacy", tag]))
        if not options.baseline_player:
            run.skip(f"{tag}-baseline-zero", "provide pre-feature --baseline-player to verify 0 LSB against the old build")
            continue
        run.check(f"{tag}-baseline-player", lambda: run.capture_player("legacy", tag, project=project, scene=scene, size=size, role="baseline-player"))
        def compare_baseline():
            current, baseline = (run.receipt["adapters"][f"{role}-legacy-{tag}"] for role in ("player", "baseline-player"))
            require(current == baseline, f"{tag}: candidate and baseline adapters differ ({current}; {baseline})")
            return exact_diff(run.frames["baseline-player", "legacy", tag], run.frames["player", "legacy", tag])
        run.check(f"{tag}-baseline-zero", compare_baseline)


def run_matrix(run, options):
    prepare(ROOT, run.output)
    pad2 = run.output / "pad2/project"
    pad8 = run.output / "pad8/project"
    if run.check("cli-pad2", lambda: {"cooked": bool(run.cook(pad2, "cook-pad2"))}):
        run.check("atlas-pad2", lambda: check_atlas(pad2, 2))
        shutil.copytree(pad2 / "Library", run.output / "ui/project/Library")
        shutil.copytree(pad2, pad8)
        (pad8 / PACK / ATLAS).write_text(normal_atlas(8), encoding="utf-8")
        if run.check("cli-pad8", lambda: {"cooked": bool(run.cook(pad8, "cook-pad8"))}):
            run.check("atlas-pad8-repacked", lambda: check_atlas(pad8, 8, previous=pad2))
            for phase, page in (("page-fallback", 1), (COLOR_FALLBACK, 0)):
                fallback = run.output / phase / "project"
                shutil.copytree(pad8, fallback)
                (active_atlas(fallback) / f"page-{page:02}.mcook").unlink()
                run.check(f"atlas-page-{page:02}-only-removed", lambda: check_atlas(fallback, 8, missing_page=page, previous=pad8))

    for phase, scenes, variant in DRIVER_PHASES:
        if not (run.output / phase / "project").is_dir():
            continue
        if not options.editor_only:
            for name in scenes:
                run.check(f"player-{phase}-{name}-capture", lambda: run.capture_player(
                    phase, name, trace=name in ("MixedOrder", "ScaleAndShadow") and phase in STAGES, frames=2 if phase in WARNINGS else 0))
                if phase != "lights-off":
                    run.pixels("player", phase, name, variant=variant)
        run.check(f"editor-{phase}-process", lambda: run.editor(phase))
        if phase != "lights-off":
            for name in scenes:
                run.pixels("editor", phase, name, variant=variant)

    for phase in ("override", "fix-now"):
        run.check(f"editor-{phase}-process", lambda: run.editor(phase))
        run.pixels("editor", phase, "FlipRotation", variant="flat")
        run.pixels("editor", phase, "recovered", expected="FlipRotation")
    if not options.editor_only:
        for phase, origin in (("override-recovered", "override"), ("fix-recovered", "fix-now")):
            source = run.output / origin / "project"
            if source.is_dir():
                shutil.copytree(source, run.output / phase / "project")
                run.check(f"player-{phase}-capture", lambda: run.capture_player(phase, "FlipRotation"))
                run.pixels("player", phase, "FlipRotation")
    run.check("editor-ui-process", lambda: run.editor("ui"))
    compare(run, options)
    legacy(run, options)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--binary-dir", type=Path, default=ROOT / "target/release")
    for role in ("editor", "cli", "player", "baseline-editor", "baseline-player"):
        parser.add_argument(f"--{role}", type=Path)
    parser.add_argument("--candidate", help="require this checkout Git SHA")
    parser.add_argument("--build-id", help="require this embedded engine build ID")
    parser.add_argument("--editor-only", action="store_true", help="run the Editor and CLI subset")
    parser.add_argument("--fixtures-only", action="store_true", help="verify fixed GUID, pixel and RON inputs without launching binaries")
    parser.add_argument("--staged-fixtures", action="store_true", help="verify that all ten fixture pairs match the Git index")
    options = parser.parse_args()
    try:
        validate(ROOT)
        if options.staged_fixtures:
            staged_fixture()
        if options.fixtures_only:
            discrepancies = spec_discrepancies()
            print(f"10 asset pairs verified; {sum(len(items) for items in TABLE.values())} closed-form pixel points; "
                  f"{len(discrepancies)} table/formula discrepancies")
            for item in discrepancies:
                print(json.dumps(item, ensure_ascii=False))
            return 1 if any(item["outside_tolerance"] for item in discrepancies) else 0
        default = EVIDENCE / datetime.now(timezone.utc).strftime("run-%Y%m%dT%H%M%S%fZ")
        output = (options.out or default).resolve()
        require(output.is_relative_to(EVIDENCE.resolve()) and output != EVIDENCE.resolve(), f"--out must name a run under {EVIDENCE}")
        require(not output.exists() or (output.is_dir() and not any(output.iterdir())), "--out must be empty")
        output.mkdir(parents=True, exist_ok=True)
        output = io_path(output)
        (output / "logs").mkdir()
        suffix = ".exe" if os.name == "nt" else ""
        roles = ("editor", "cli") if options.editor_only else ("editor", "cli", "player")
        binaries = {role: (getattr(options, role) or options.binary_dir / f"me-{role}{suffix}").resolve() for role in roles}
        if options.editor_only and options.editor and not options.cli:
            binaries["cli"] = binaries["editor"].with_name(f"me-cli{suffix}")
        for role in ("baseline-editor", "baseline-player"):
            binary = getattr(options, role.replace("-", "_"))
            if binary:
                binaries[role] = binary.resolve()
        run = Run(output, binaries, git_revision(options.candidate))
    except (OSError, ValueError) as error:
        print(f"Sprite normal 2D: {error}", file=sys.stderr)
        return 1
    run.check("spec-table-vs-formula", lambda: {"failure_points": [
        {"scene": item["scene"], "xy": item["xy"], "delta": item["formula_minus_table"]}
        for item in run.receipt["spec_discrepancies"] if item["outside_tolerance"]]})
    if run.check("candidate-identity", lambda: run.provenance(options.build_id)):
        run.check("matrix-setup", lambda: run_matrix(run, options))
        run.check("candidate-binaries-unchanged", lambda: require(
            all(fingerprint(path) == run.receipt["binaries"][role]["sha256"] for role, path in binaries.items()),
            "one or more fixed candidate binaries changed during the run"))
    return run.conclude()


if __name__ == "__main__":
    sys.exit(main())

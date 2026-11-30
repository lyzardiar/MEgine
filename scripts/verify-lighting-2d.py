"""Verify the Lighting 2D fixture through the Release Editor, Player, and cook CLI."""

import argparse
from datetime import datetime
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = Path("assets/lighting-2d-mvp")
SCENES = FIXTURE / "scenes"
TEXTURE = FIXTURE / "Textures/lighting_sheet.png"
ATLAS = FIXTURE / "Atlases/LightingMvp.spriteatlas.ron"
SHEET_GUID = "16295fae-47a9-4b5f-a61b-332660309947"
ATLAS_GUID = "36b1bb4b-324f-4b77-9aac-625ab44377f7"
POINTS = [(96, 42), (96, 90), (136, 90), (160, 90), (224, 90), (96, 130), (90, 124), (72, 82), (256, 42), (40, 28)]
WHITE, GRAY, POINT_ONLY, BLACK = [(level,) * 3 for level in (255, 137, 225, 0)]
RED, CYAN, MAGENTA, GREEN = (255, 0, 0), (0, 255, 255), (255, 0, 255), (0, 255, 0)
EXPECTED = {
    "Main":          [GRAY, WHITE, RED, GRAY, GRAY, CYAN, BLACK, BLACK, MAGENTA, GREEN],
    "TorchOff":      [GRAY, GRAY, (137, 0, 0), GRAY, GRAY, (0, 137, 137), BLACK, BLACK, MAGENTA, GREEN],
    "GlobalOff":     [BLACK, POINT_ONLY, (225, 0, 0), BLACK, BLACK, (0, 225, 225), BLACK, BLACK, MAGENTA, GREEN],
    "AllLightsOff":  [WHITE, WHITE, RED, WHITE, WHITE, CYAN, BLACK, WHITE, MAGENTA, GREEN],
    "OccluderMoved": [GRAY, WHITE, WHITE, WHITE, GRAY, CYAN, BLACK, BLACK, MAGENTA, GREEN],
    "SelfShadowOn":  [GRAY, WHITE, (137, 0, 0), GRAY, GRAY, CYAN, BLACK, BLACK, MAGENTA, GREEN],
}
VARIANTS = [name for name in EXPECTED if name != "Main"] + ["PixelPerfect"]
LEGACY_CANVAS = Path("assets/canvas-2d-mvp")
LEGACY_ATLAS = Path("assets/sprite-atlas-pixel-perfect")
LEGACY_3D = Path("assets/pbr-showcase/scenes/Main.mscene.ron")
ENV = {**os.environ, "RUST_LOG": "info,me_render::sprite_assets=debug", "NO_COLOR": "1"}


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def rgba(rgb):
    return (*rgb, 255)


def diff_metrics(a, b):
    if a.size != b.size:
        raise ValueError(f"Cannot compare frame sizes {a.size} and {b.size}")
    left, right = a.tobytes(), b.tobytes()
    if left == right:
        return {"changed_pixels": 0, "max_channel_delta": 0}
    changed = 0
    max_delta = 0
    for offset in range(0, len(left), 4):
        first, second = left[offset:offset + 4], right[offset:offset + 4]
        if first != second:
            changed += 1
            max_delta = max(max_delta, *(abs(x - y) for x, y in zip(first, second)))
    return {"changed_pixels": changed, "max_channel_delta": max_delta}


class Verification:
    def __init__(self, out, binaries):
        self.out = out
        self.binaries = binaries
        self.report = {"candidate": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                       "release_sha256": {name: sha256(path) for name, path in binaries.items()},
                       "commands": [], "checks": [], "passed": False}

    def save(self):
        data = json.dumps(self.report, ensure_ascii=False, indent=2) + "\n"
        (self.out / "verification.json").write_text(data, encoding="utf-8")

    def check(self, name, passed, **metrics):
        self.report["checks"].append({"name": name, "passed": passed, **metrics})

    def run(self, exe, tag, *args):
        argv = list(map(str, (exe, *args)))
        log = self.out / f"{tag}.log"
        command = {"argv": argv, "cwd": str(ROOT), "log": log.name, "exit_code": None}
        self.report["commands"].append(command)
        with log.open("wb") as stream:
            result = subprocess.run(argv, cwd=ROOT, env=ENV, stdout=stream, stderr=subprocess.STDOUT, timeout=180)
        command["exit_code"] = result.returncode
        self.save()
        if result.returncode:
            raise RuntimeError(f"{tag} exited {result.returncode}, see {log.name}")
        return re.sub(r"\x1b\[[0-9;]*m", "", log.read_text(encoding="utf-8", errors="replace"))

    def capture(self, tag, project, scene, width, height, *args, player=None):
        path = self.out / f"{tag}.png"
        log = self.run(player or self.binaries["me-player.exe"], tag, "--project", project, "--scene", scene,
                       "--width", width, "--height", height, "--headless-capture", path, *args)
        with Image.open(path) as image:
            image.load()
            if image.mode != "RGBA" or image.size != (width, height):
                raise ValueError(f"{tag} returned {image.mode} {image.size}, expected RGBA {width}x{height}")
        gpu = re.search(r"initialized single GpuDevice adapter=(.+?) backend=(\w+)", log)
        draws = re.search(r"headless capture OK .*?\bdraws=(\d+)", log)
        self.report["commands"][-1].update(png=path.name, png_sha256=sha256(path),
                                           gpu=gpu.groups() if gpu else None,
                                           draws=int(draws[1]) if draws else None)
        return image, log

    def samples(self, name, image, expected):
        actual = [image.getpixel(point) for point in POINTS]
        mismatches = []
        maximum = 0
        for point, sample, rgb in zip(POINTS, actual, expected):
            target = rgba(rgb)
            deltas = [abs(a - b) for a, b in zip(sample, target)]
            maximum = max(maximum, *deltas)
            if any(delta > (0 if value in (0, 255) else 1) for delta, value in zip(deltas, target)):
                mismatches.append({"point": point, "actual": sample, "expected": target})
        self.check(name, not mismatches, samples=len(POINTS), max_channel_delta=maximum, mismatches=mismatches)

    def sprite_bindings(self, name, log, origin):
        bindings = {"source": [], "atlas": []}
        for line in log.splitlines():
            match = re.search(r"Sprite (source|atlas) binding.*?\bsource_guid=(\S+).*?\bslice=(\d+)", line)
            if match is None or match[2].lower() != SHEET_GUID:
                continue
            binding = {"slice": int(match[3])}
            if match[1] == "atlas":
                page = re.search(r"\batlas=(\S+).*?\bpage=(\d+)", line)
                binding.update(atlas=page[1].lower(), page=int(page[2]))
            bindings[match[1]].append(binding)
        other = "atlas" if origin == "source" else "source"
        correct_slices = {entry["slice"] for entry in bindings[origin]} == {1, 2}
        correct_atlas = all(entry["atlas"] == ATLAS_GUID for entry in bindings["atlas"])
        self.check(name, correct_slices and correct_atlas and not bindings[other], **bindings)

    def block_alignment(self, name, reference, image, scale, offset):
        dx, dy = offset
        mapped_points = [(dx + scale * x + scale // 2, dy + scale * y + scale // 2) for x, y in POINTS[:-1]]
        point_mismatches = sum(image.getpixel(at) != reference.getpixel(point) for at, point in zip(mapped_points, POINTS[:-1]))
        block_mismatches = 0
        expected_colors = set()
        for y in range(62, 78):
            for x in range(144, 160):
                rx, ry = dx + scale * x, dy + scale * y
                expected = reference.getpixel((x, y))
                expected_colors.add(expected)
                actual = image.crop((rx, ry, rx + scale, ry + scale))
                if actual.tobytes() != bytes(expected) * (scale * scale):
                    block_mismatches += 1
        self.check(name, not point_mismatches and not block_mismatches and len(expected_colors) > 1,
                   world_samples=len(mapped_points), world_mismatches=point_mismatches, compared_blocks=256,
                   block_mismatches=block_mismatches, reference_colors=len(expected_colors))

    def lighting(self):
        fixture_paths = [TEXTURE, ATLAS, SCENES / "Main.mscene.ron"]
        fixture_files = fixture_paths + [path.with_name(path.name + ".meta") for path in fixture_paths]
        source_hashes = {path.as_posix(): sha256(ROOT / path) for path in fixture_files}
        self.report["fixture_sha256"] = source_hashes
        with Image.open(ROOT / TEXTURE) as sprite:
            expected = Image.new("RGBA", (32, 16))
            expected.paste(rgba(WHITE), (0, 0, 16, 16))
            expected.paste(rgba(CYAN), (20, 4, 28, 12))
            self.check("32x16 fixed RGBA source", sprite.size == expected.size and sprite.mode == expected.mode
                       and sprite.tobytes() == expected.tobytes())

        editor_out = self.out / "editor"
        self.run(self.binaries["me-editor.exe"], "editor", "--nographics", "--verify-lighting-2d", editor_out)
        project = editor_out / "project"
        scene_sidecars = [project / SCENES / f"{name}.mscene.ron.meta" for name in ("Main", *VARIANTS)]
        sidecar_hashes = [sha256(path) for path in scene_sidecars]
        self.check("Editor derived six scenes and preserved Main sidecar",
                   sidecar_hashes[0] == source_hashes[(SCENES / "Main.mscene.ron.meta").as_posix()]
                   and len(set(sidecar_hashes)) == len(scene_sidecars),
                   sidecar_sha256=dict(zip((path.name for path in scene_sidecars), sidecar_hashes)))

        main = None
        for name, expected in EXPECTED.items():
            image, log = self.capture(f"source-{name}", project, SCENES / f"{name}.mscene.ron", 320, 180)
            self.samples(f"source-{name}", image, expected)
            self.sprite_bindings(f"source-{name} bindings", log, "source")
            if name == "Main":
                main = image

        self.run(self.binaries["me-cli.exe"], "cook", "cook", project)
        atlas, log = self.capture("atlas-Main", project, SCENES / "Main.mscene.ron", 320, 180)
        self.samples("atlas-Main", atlas, EXPECTED["Main"])
        self.sprite_bindings("atlas-Main bindings", log, "atlas")
        point_delta = max(abs(a - b) for point in POINTS for a, b in zip(main.getpixel(point), atlas.getpixel(point)))
        self.check("source/cook pixel parity", point_delta <= 1 and atlas.getpixel((90, 124)) == rgba(BLACK),
                   sample_max_channel_delta=point_delta, **diff_metrics(main, atlas))

        pixel_scene = SCENES / "PixelPerfect.mscene.ron"
        large, log = self.capture("pixel-1280x720", project, pixel_scene, 1280, 720)
        self.sprite_bindings("pixel-1280x720 bindings", log, "atlas")
        self.block_alignment("1280x720 4x", main, large, 4, (0, 0))
        boxed, log = self.capture("pixel-1024x768", project, pixel_scene, 1024, 768)
        self.sprite_bindings("pixel-1024x768 bindings", log, "atlas")
        self.block_alignment("1024x768 3x at (32,114)", main, boxed, 3, (32, 114))
        bars = [(0, 0, 1024, 114), (0, 654, 1024, 768), (0, 114, 32, 654), (992, 114, 1024, 654)]
        mismatches = 0
        for bounds in bars:
            actual = boxed.crop(bounds)
            expected = Image.new("RGBA", actual.size, rgba(BLACK))
            if bounds[1] == 0:
                expected.paste(rgba(GREEN), (16, 16, 64, 40))
            mismatches += diff_metrics(actual, expected)["changed_pixels"]
        shadow, hud, black = [boxed.getpixel(point) for point in [(513, 385), (40, 28), (900, 20)]]
        self.check("1024x768 black bars and green HUD", mismatches == 0 and shadow == main.getpixel((160, 90)),
                   changed_bar_pixels=mismatches, shadow=shadow, hud=hud, black_bar=black)
        self.check("source fixture bytes unchanged", source_hashes == {path.as_posix(): sha256(ROOT / path) for path in fixture_files})

    def legacy(self, ref_player, reference):
        expected_hash = reference["release_sha256"]["me-player.exe"].lower()
        actual_hash = sha256(ref_player)
        self.report["reference"] = {"candidate": reference["candidate"], "me-player.exe": actual_hash}
        if actual_hash != expected_hash:
            raise ValueError(f"Reference Player SHA-256 {actual_hash} differs from the reference manifest")

        project = self.out / "legacy"
        for folder in (LEGACY_CANVAS, LEGACY_ATLAS):
            shutil.copytree(ROOT / folder, project / folder)
        (project / LEGACY_3D).parent.mkdir(parents=True)
        shutil.copy2(ROOT / LEGACY_3D, project / LEGACY_3D)
        self.run(self.binaries["me-cli.exe"], "legacy-cook", "cook", project)
        cases = [
            ("canvas-1280x720", LEGACY_CANVAS / "scenes/Main.mscene.ron", 1280, 720, ["--simulate-click", "755,661"]),
            ("canvas-1024x768", LEGACY_CANVAS / "scenes/Main.mscene.ron", 1024, 768, ["--simulate-click", "626,713"]),
            ("atlas", LEGACY_ATLAS / "scenes/AtlasPages.mscene.ron", 960, 540, []),
            ("pixel-camera", LEGACY_ATLAS / "scenes/Main.mscene.ron", 1280, 720, []),
            ("pbr-3d", LEGACY_3D, 1280, 720, []),
        ]
        for tag, scene, width, height, args in cases:
            old, old_log = self.capture(f"reference-{tag}", project, scene, width, height, *args, player=ref_player)
            new, new_log = self.capture(f"candidate-{tag}", project, scene, width, height, *args)
            old_capture, new_capture = self.report["commands"][-2:]
            delta = diff_metrics(old, new)
            same_gpu = old_capture["gpu"] is not None and old_capture["gpu"] == new_capture["gpu"]
            self.check(f"legacy {tag} RGBA", delta["changed_pixels"] == 0 and same_gpu, same_gpu=same_gpu, **delta)
            if tag in {"atlas", "pixel-camera"}:
                self.check(f"legacy {tag} both sampled cooked atlas pages",
                           "Sprite atlas binding" in old_log and "Sprite atlas binding" in new_log)
            if tag == "pbr-3d":
                old_draws, new_draws = old_capture["draws"], new_capture["draws"]
                self.check("legacy 3D drew meshes on both Players", old_draws is not None and old_draws == new_draws and old_draws > 0,
                           reference_draws=old_draws, candidate_draws=new_draws)
        self.check("reference Player SHA-256 unchanged", sha256(ref_player) == expected_hash)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", required=True, type=Path, help="single Release directory with me-editor.exe, me-player.exe, me-cli.exe")
    parser.add_argument("--reference-player", required=True, type=Path, help="frozen batch 6 Player executable")
    parser.add_argument("--reference-manifest", required=True, type=Path, help="batch 6 integration.json with candidate and SHA-256")
    parser.add_argument("--out", type=Path,
                        default=ROOT / "tmp/docs-artifacts/testing-batches/lighting-2d" / datetime.now().strftime("%Y%m%d-%H%M%S-%f"))
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    binaries = {name: (args.bin / name).resolve() for name in ("me-editor.exe", "me-player.exe", "me-cli.exe")}
    verify = Verification(out, binaries)
    verify.report["environment"] = {"RUST_LOG": ENV["RUST_LOG"], "NO_COLOR": ENV["NO_COLOR"]}
    try:
        verify.lighting()
        reference = json.loads(args.reference_manifest.read_text(encoding="utf-8-sig"))
        verify.legacy(args.reference_player.resolve(), reference)
        verify.check("candidate Release SHA-256 unchanged",
                     verify.report["release_sha256"] == {name: sha256(path) for name, path in binaries.items()})
        failed = [check["name"] for check in verify.report["checks"] if not check["passed"]]
        if failed:
            raise RuntimeError("Failed checks: " + ", ".join(failed))
        verify.report["passed"] = True
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as err:
        verify.report["error"] = str(err)
        print(f"FAIL {err}", file=sys.stderr)
    finally:
        verify.save()

    checks = verify.report["checks"]
    passed = sum(check["passed"] for check in checks)
    print(f"Lighting 2D: {passed}/{len(checks)} checks passed, {len(verify.report['commands'])} native commands. {out / 'verification.json'}")
    return 0 if verify.report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())

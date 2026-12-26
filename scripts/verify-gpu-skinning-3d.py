"""Run the production Editor and serial Player capture against the 3D skinning fixtures."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops


ROOT = Path(__file__).resolve().parents[1]
DEFAULT_OUT = ROOT / "tmp/docs-artifacts/testing-batches/gpu-skinning-3d"
SCENES = "assets/gpu-skinning-3d/scenes"
SIZE = (640, 360)
PROBES = [
    ("A_body_red", (246, 178)),
    ("B_bent_cyan", (438, 137)),
    ("B_rest_void", (477, 178)),
    ("A_shadow_dark", (261, 205)),
    ("B_shadow_bent", (404, 191)),  # projected visible receiver at x=1.5, z=-1.30625
    ("B_shadow_void", (443, 205)),
    ("Ground_lit_ref", (320, 266)),
]
UI = [
    ("ui-01-glb-importer-anim-preview-1600x900.png", (1600, 900)),
    ("ui-02-multi-instance-f30-and-telemetry-1600x900.png", (1600, 900)),
    ("ui-03-animator-clip-binding-1280x720.png", (1280, 720)),
    ("ui-04-invalid-weights-static-fallback-1024x720.png", (1024, 720)),
    ("ui-05-narrow-880x640-200px-inspector.png", (880, 640)),
    ("ui-06-glb-material-preview-1600x900.png", (1600, 900)),
    ("ui-07-scene-posed-selection-1600x900.png", (1600, 900)),
]


def load(path):
    return json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}


def launch_status(path):
    if not path.is_file():
        return {}
    ron = path.read_text(encoding="utf-8")
    fields = dict(re.findall(r"(?m)^\s*(status|error_code|message): (.+),$", ron))
    result = {"status": fields.get("status")}
    for key in ("error_code", "message"):
        value = fields.get(key, "")
        if value.startswith('Some("') and value.endswith('")'):
            result[key] = json.loads(value[5:-1])
    return result


def capture(path, size):
    with Image.open(path) as image:
        if image.size != size or image.format != "PNG":
            raise ValueError(f"{path}: expected {size} PNG, got {image.size} {image.format}")
        return image.convert("RGB")


def luma(rgb):
    r, g, b = rgb
    return r * 0.2126 + g * 0.7152 + b * 0.0722


def verify_probes(f0, f30, direct, check):
    def red(rgb):
        r, g, b = rgb
        return r > g + 60 and r > b + 60

    def cyan(rgb):
        r, g, b = rgb
        return g > r + 50 and b > r + 50

    def srgb_to_linear(channel):
        value = channel / 255
        return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4

    def linear_cyan(rgb):
        r, g, b = map(srgb_to_linear, rgb)
        return min(g, b) - r > 50 / 255

    def dark(value, ref):
        return value <= 0.65 * ref

    def lit(value, ref):
        return abs(value - ref) <= 0.12 * ref

    samples = [(f0.getpixel(point), f30.getpixel(point)) for _, point in PROBES]
    a, *_, ref = samples
    prod_ref = list(map(luma, ref))
    ref0, ref30 = prod_ref
    # Retain the production images and require the shadow to be visible there.
    # Test its contrast in direct light, isolated from additive environment terms.
    sun = [tuple(direct[i].getpixel(point) for i in (0, 30)) for _, point in PROBES]
    sun_ref = list(map(luma, sun[-1]))

    def cyan_pair(index, expected):
        for frame, present in enumerate(expected):
            production, directional = samples[index][frame], sun[index][frame]
            if linear_cyan(production) != present or cyan(directional) != present:
                return False
            if not present and (not lit(luma(production), prod_ref[frame]) or not lit(luma(directional), sun_ref[frame])):
                return False
        return True

    def shadow_pair(index, expected):
        for frame, is_shadow in enumerate(expected):
            value = luma(samples[index][frame])
            base = (ref0, ref30)[frame]
            direct_value = luma(sun[index][frame])
            if sun_ref[frame] <= 0:
                return False
            if is_shadow:
                if value >= base or lit(value, base) or not dark(direct_value, sun_ref[frame]):
                    return False
            elif not lit(value, base) or not lit(direct_value, sun_ref[frame]):
                return False
        return True

    results = [
        red(a[0]) and red(a[1]),
        cyan_pair(1, (False, True)),
        cyan_pair(2, (True, False)),
        shadow_pair(3, (True, True)),
        shadow_pair(4, (False, True)),
        shadow_pair(5, (True, False)),
        ref0 > 0 and lit(ref30, ref0) and sun_ref[0] > 0 and lit(sun_ref[1], sun_ref[0]),
    ]
    for (name, point), (before, after), passed, directional in zip(PROBES, samples, results, sun, strict=True):
        check("player-" + name, passed, dict(pixel=point, f0=before, f30=after, luma=[luma(before), luma(after)], ground_luma=[ref0, ref30],
              directional_rgb=directional, directional_ground_luma=sun_ref))


def execute(out, editor, player, candidate, static_tests):
    checks, commands = [], []

    def check(name, passed, details):
        checks.append(dict(id=name, passed=bool(passed), detail=details))
        if not passed:
            print(f"FAIL {name}: {details}", file=sys.stderr)

    def run(name, args):
        log = out / (name + ".log")
        command = [str(arg) for arg in args]
        with log.open("wb") as stream:
            env = dict(os.environ, RUST_LOG="warn,me_gpu::device=info,me_scene::skinning_3d=info")
            result = subprocess.run(command, cwd=ROOT, env=env, stdout=stream, stderr=subprocess.STDOUT, check=False)
        commands.append(dict(argv=command, exit=result.returncode, log=str(log)))
        return result.returncode

    provenance = {}
    for binary in (editor, player):
        with binary.open("rb") as stream:
            provenance[binary.name] = dict(path=str(binary), sha256=hashlib.file_digest(stream, "sha256").hexdigest())
    run("fixture", [sys.executable, "scripts/generate-gpu-skinning-3d.py", "--check"])
    check("fixture-deterministic", commands[-1]["exit"] == 0, commands[-1]["log"])
    editor_out = out / "editor"
    editor_exit = run("editor", [editor, "--nographics", "--verify-gpu-skinning-3d", editor_out])
    editor_receipt_path = editor_out / "editor-receipt.json"
    editor_report = load(editor_receipt_path)
    check("editor", editor_exit == 0 and editor_report.get("failed") == 0,
          dict(exit=editor_exit, passed=editor_report.get("passed"), failed=editor_report.get("failed"), receipt=str(editor_receipt_path)))
    for name, size in UI:
        path = editor_out / name
        try:
            capture(path, size)
            passed = editor_report.get("evidence", {}).get(name, {}).get("nodes", 0) > 0
            detail = str(path)
        except (OSError, ValueError) as error:
            passed, detail = False, str(error)
        check(name, passed, detail)

    project = editor_out / "project"
    frames, direct, adapters = {}, {}, []
    for scene, frame in [("MultiInstance", 0), ("MultiInstance", 30), ("InvalidWeights", 0)]:
        name = f"{scene}-f{frame}" if scene == "MultiInstance" else scene
        path, startup = out / (name + ".png"), out / (name + "-startup.ron")
        exit_code = run(name, [player, "--project", project, "--scene", f"{SCENES}/{scene}.mscene.ron",
                              "--width", SIZE[0], "--height", SIZE[1], "--frames", frame, "--headless-capture", path, "--hub-result", startup])
        launch = launch_status(startup)
        log = Path(commands[-1]["log"]).read_text(encoding="utf-8", errors="replace")
        log = re.sub(r"\x1b\[[0-9;]*m", "", log)
        if scene == "InvalidWeights":
            # The startup envelope carries the error, and the renderer preflight carries its typed fields.
            fault = next((line for line in log.splitlines() if "3D skinning startup preflight failed" in line), "")
            check("player-invalid-weights", exit_code != 0 and not path.exists() and launch.get("status") == "Failed"
                  and launch.get("error_code") == "SceneCorruptOrUnsupported" and "UnnormalizedWeights" in launch.get("message", "")
                  and 'fault_code="UnnormalizedWeights"' in fault and "entity_stable_id=4 " in fault
                  and "model_guid=Some(AssetGuid(" in fault and 'model_path="assets/gpu-skinning-3d/Models/InvalidWeightsBar.glb"' in fault,
                  dict(exit=exit_code, startup=str(startup), error_code=launch.get("error_code"), message=launch.get("message"), no_png=not path.exists()))
        else:
            detail = dict(exit=exit_code, path=str(path), startup=str(startup))
            if exit_code == 0 and path.is_file():
                try:
                    frames[frame] = capture(path, SIZE)
                except (OSError, ValueError) as error:
                    detail["error"] = str(error)
            check(name, frame in frames and launch.get("status") == "Ready", detail)
            adapter = re.search(r"initialized single GpuDevice adapter=(.+?) backend=(\w+)", log)
            adapters.append(dict(name=adapter[1], backend=adapter[2]) if adapter else None)
            sun_path = out / f"{name}-direct.png"
            sun_exit = run(f"{name}-direct", [player, "--project", project, "--scene", f"{SCENES}/{scene}.mscene.ron",
                           "--width", SIZE[0], "--height", SIZE[1], "--frames", frame,
                           "--dark-room", "--headless-capture", sun_path])
            if sun_exit == 0 and sun_path.is_file():
                direct[frame] = capture(sun_path, SIZE)
            check(f"{name}-direct", frame in direct, dict(exit=sun_exit, path=str(sun_path)))

    comparison = {}
    editor_adapter = editor_report.get("evidence", {}).get("adapter", {})
    same_adapter = [dict(name=editor_adapter.get("name"), backend=editor_adapter.get("backend"))] * 2
    check("same-adapter", editor_adapter and adapters == same_adapter, dict(editor=editor_adapter, player=adapters))
    if len(frames) == len(direct) == 2:
        verify_probes(frames[0], frames[30], direct, check)
        for frame, player_image in frames.items():
            editor_path = editor_out / f"MultiInstance-F{frame}-editor.png"
            if editor_path.is_file():
                delta = ImageChops.difference(player_image, capture(editor_path, SIZE))
                comparison[f"F{frame}"] = dict(changed_pixels=sum(any(rgb) for rgb in delta.getdata()), max_channel_delta=max(high for _, high in delta.getextrema()))
    else:
        check("player-seven-probes", False, "Both production and directional Player readback pairs are required")
    if static_tests:
        code = run("static-and-animation-tests", ["cargo", "test", "--locked", "-q", "-p", "me-anim", "-p", "me-plugin-gltf-scene"])
        check("static-and-animation-tests", code == 0, commands[-1]["log"])

    passed = sum(row["passed"] for row in checks)
    receipt = dict(candidate=candidate, binaries=provenance, commands=commands, editor_receipt=str(editor_receipt_path),
                   editor_adapter=editor_adapter, player_adapters=adapters,
                   editor_player_diff=comparison, checks=checks, passed=passed, failed=len(checks) - passed)
    path = out / "receipt.json"
    path.write_text(json.dumps(receipt, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"GPU Skinning 3D dual-end: {passed} passed, {receipt['failed']} failed; {path}")
    return int(bool(receipt["failed"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", type=Path, default=ROOT / "target/release")
    parser.add_argument("--candidate", required=True, help="commit or candidate ID for the supplied binaries")
    parser.add_argument("--out", type=Path, help="fresh output directory, defaults to a new directory under the GPU skinning test batch")
    parser.add_argument("--static-tests", action="store_true", help="include the batch's me-anim and static glTF plugin regression suites")
    options = parser.parse_args()
    suffix = ".exe" if os.name == "nt" else ""
    editor, player = [(options.binary_dir / (name + suffix)).resolve(strict=True) for name in ("me-editor", "me-player")]
    if options.out is None:
        DEFAULT_OUT.mkdir(parents=True, exist_ok=True)
        out = Path(tempfile.mkdtemp(prefix="run-", dir=DEFAULT_OUT))
    else:
        out = options.out.resolve()
        out.mkdir(parents=True, exist_ok=False)
    return execute(out, editor, player, options.candidate, options.static_tests)


if __name__ == "__main__":
    raise SystemExit(main())

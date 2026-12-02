#!/usr/bin/env python3
"""Export the pinned animation fixture and verify the WebGPU package and fixed-step dispatch."""

import argparse
from contextlib import contextmanager
from importlib.util import module_from_spec, spec_from_file_location
from io import BytesIO
import json
import math
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys
import tempfile
import time
from urllib.parse import quote
from uuid import uuid4
from zipfile import ZipFile


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = "2b0d06ec2019987efa74691c69a4c0ee3c5efb68"
PACK = "assets/animation-clip-events"
ORACLE = "scripts/animation_event_truth.py"
SCENES = [f"{PACK}/scenes/{name}.mscene.ron" for name in ("ForwardOnce", "AnimatorSwitch")]
CLIP, CONTROLLER, IDLE, ATTACK = (f"{PACK}/Animations/{name}.ron" for name in (
    "ForwardOnce.anim2d", "Combat.controller", "CombatIdle.anim2d", "CombatAttack.anim2d"))
PLAYER, BANNER, CONTROL = (f"{PACK}/Scripts/{name}.js" for name in ("PlayerEvents", "BannerEvents", "EventControl"))
SPRITE = f"{PACK}/Textures/EventStrip.png"
AUTHORED = tuple(name for source in (CLIP, CONTROLLER, IDLE, ATTACK, SPRITE, PLAYER, BANNER, CONTROL)
                 for name in (source, source + ".meta"))
WEB_SPEC = spec_from_file_location("webgpu_browser", Path(__file__).with_name("verify-webgpu-font-first-frame.py"))
WEB = module_from_spec(WEB_SPEC)
WEB_SPEC.loader.exec_module(WEB)
WINDOWLESS = getattr(subprocess, "CREATE_NO_WINDOW", 0)


def git(root, *args):
    return subprocess.check_output(["git", *args], cwd=root, creationflags=WINDOWLESS)


def fixture_files(root):
    archive = git(root, "archive", "--format=zip", FIXTURE, PACK, ORACLE)
    with ZipFile(BytesIO(archive)) as files:
        return {item.filename: files.read(item) for item in files.infolist() if not item.is_dir()}


def stage_project(root, original):
    for name, data in original.items():
        if name == ORACLE:
            continue
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    rows = []
    for scene in SCENES:
        sidecar = original[scene + ".meta"].decode("utf-8")
        guid = re.search(r"\bguid:\s*(\(\([\d,\s]+\)\))", sidecar)
        WEB.require(guid is not None, f"Pinned scene GUID is missing: {scene}")
        rows.append(f'(guid: {guid[1]}, path: "{scene}", enabled: true)')
    (root / "meproject.ron").write_text(
        f'(schema_version: 1, name: "Animation Clip Events", engine_version: "2.0.0-alpha.0",\n'
        f' startup_scene: "{SCENES[0]}", scenes: Some([{", ".join(rows)}]))\n', encoding="utf-8")


@contextmanager
def isolated_directory(prefix, parent=None):
    directory = tempfile.TemporaryDirectory(prefix=prefix, dir=parent)
    try:
        yield Path(directory.name)
    finally:
        # Chromium's GPU subprocess can hold its profile for a moment after Browser.close.
        deadline = time.monotonic() + 5
        while True:
            try:
                directory.cleanup()
                break
            except PermissionError:
                if time.monotonic() >= deadline:
                    raise
                time.sleep(0.1)


def replace_once(data, old, new):
    WEB.require(data.count(old) == 1, f"Expected one fixture marker {old!r}")
    return data.replace(old, new)


def matrix(original):
    clip = original[CLIP]
    scene = original[SCENES[0]]
    return (
        ("forward", 0, None, None),
        ("missing-clip", 3, CLIP, None),
        ("missing-controller", 3, CONTROLLER, None),
        ("missing-controller-state-clip", 3, ATTACK, None),
        ("missing-source-sprite", 3, SPRITE, None),
        ("clip-invalid-header", 3, CLIP, replace_once(clip, b"ticks_per_second: 60", b"ticks_per_second: 0")),
        ("clip-invalid-ron", 3, CLIP, clip.rstrip()[:-1]),
        ("clip-invalid-event-tolerated", 0, CLIP, replace_once(clip, b'function: "onComboWindow"', b'function: ""')),
        ("unbound-slot", 0, SCENES[0], replace_once(scene, b", (slot: 2, target: Entity(520))", b"")),
        ("scriptless-target", 0, SCENES[0], re.sub(
            rb'(?m)^\s*scripts: \[\(slot_id: 1, enabled: true, script_guid: [^\n]+/BannerEvents\.js", fields: \[\]\)\],\r?\n',
            b"\n", scene, count=1)),
    )


def digest(path, blake3):
    hasher = blake3()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            hasher.update(block)
    return {"bytes": path.stat().st_size, "blake3": hasher.hexdigest()}


def read_manifest(bundle, authored, profile, blake3, receipt):
    manifest_path = bundle / WEB.MANIFEST
    manifest = WEB.load(manifest_path)
    receipt["manifest"] = {**digest(manifest_path, blake3), "sha256": WEB.sha(manifest_path)}
    for key, expected in {"schema_version": 1, "target": "web-wasm", "graphics_api": "webgpu"}.items():
        WEB.exact(manifest[key], expected, key)
    entries = manifest["files"]
    names = {}
    for entry in entries:
        name = entry["path"]
        path = bundle / name
        WEB.require(name not in names and not Path(name).anchor and "\\" not in name
                    and all(part not in ("", ".", "..") for part in name.split("/"))
                    and path.resolve().is_relative_to(bundle.resolve()), f"Invalid manifest path {name!r}")
        WEB.require(type(entry["required"]) is bool and type(entry["vfs"]) is bool, f"Invalid entry flags: {name}")
        actual = digest(path, blake3)
        for key, value in actual.items():
            WEB.exact(entry[key], value, f"{name} {key}")
        names[name] = entry
    receipt["files"] = {name: {key: entry[key] for key in ("bytes", "blake3", "required", "vfs")}
                        for name, entry in names.items()}
    WEB.exact(manifest["total_bytes"], sum(e["bytes"] for e in entries), "manifest total_bytes")
    WEB.exact(manifest["required_bytes"], sum(e["bytes"] for e in entries if e["required"]), "manifest required_bytes")
    signature = blake3(names[WEB.WASM]["blake3"].encode())
    for name, entry in sorted(names.items()):
        signature.update(name.encode())
        signature.update(entry["blake3"].encode())
    build_id = f"web-wasm-{profile}-{signature.hexdigest()[:16]}"
    WEB.exact(manifest["build_id"], build_id, "manifest build ID")
    receipt["build_id"] = build_id
    for name in (WEB.WASM, WEB.JS):
        WEB.require(names[name]["required"] and not names[name]["vfs"] and names[name]["bytes"] > 8, f"Invalid binding entry {name}")
    with (bundle / WEB.WASM).open("rb") as stream:
        WEB.exact(stream.read(8), b"\0asm\1\0\0\0", "WASM header")
    bindings = (bundle / WEB.JS).read_text(encoding="utf-8")
    WEB.require(all(symbol in bindings for symbol in ("boot_web_player", "WebBundleBuilder", "verify_raw_blake3")), "Missing production JS ABI")
    WEB.require((bundle / "index.html").is_file() and (bundle / "mengine-web-host.js").is_file(), "Missing production Web host")
    expected_archives = [scene.removesuffix(".ron") + ".bin" for scene in SCENES]
    WEB.exact(manifest["startup_scene"], expected_archives[0], "manifest startup scene")
    WEB.exact([scene["source_path"] for scene in manifest["scenes"]], SCENES, "manifest enabled scenes")
    for index, (scene, archive) in enumerate(zip(manifest["scenes"], expected_archives, strict=True)):
        WEB.exact(scene["bundle_path"], archive, "archived scene path")
        for key in ("bytes", "blake3"):
            WEB.exact(scene[key], names[archive][key], f"archive {key}")
        WEB.require(all(names[name]["vfs"] and names[name]["required"] == (index == 0)
                        for name in (archive, archive + ".meta")), f"Incorrect startup/deferred flags: {archive}")
    for name, expected in authored.items():
        WEB.require(names[name]["vfs"] and names[name]["required"], f"Missing required VFS asset: {name}")
        WEB.exact({key: names[name][key] for key in expected}, expected, f"authored bytes {name}")


def forward_truth(files, temp):
    oracle = temp / Path(ORACLE).name
    oracle.write_bytes(files[ORACLE])
    cases = runpy.run_path(str(oracle))["CASES"]
    head, complete = (cases[key] for key in ("forward-f0", "forward-f60"))
    callbacks = [row for kind, row in complete["rows"] if kind == "AnimEvent2D"]
    WEB.require(len(callbacks) == 5 and head["rows"][1][1] == callbacks[0], "Unexpected pinned ForwardOnce truth")
    return callbacks, [head["rows"][-1][1], complete["rows"][-1][1]]


def observer(cdp, url, files, row):
    cdp.call("Debugger.enable")
    cdp.call("Page.addScriptToEvaluateOnNewDocument", {"source": "globalThis.__animationProbe = {events: [], reads: []};"})
    # False conditions observe the original scripts while leaving their invocation and writes to the engine.
    event_probe = """globalThis.__animationProbe.events.push({
        name, tick: eventCtx.tick, slot: eventCtx.slot, clip: eventCtx.clipName, state: eventCtx.stateName,
        kind: typeof param, param: param ?? null, before: ctx.getText(status),
        text: `${__prefix}:${name}@T${eventCtx.tick}${payload}`
    }), false"""
    read_probe = """globalThis.__animationProbe.reads.push({
        step, text: ctx.getText(ctx.findEntityByName("Status_EventText"))
    }), false"""
    row["breakpoints"] = []
    for name, marker, condition in (
        (PLAYER, "ctx.setText(status,", event_probe.replace("__prefix", '"Player"')),
        (BANNER, "ctx.setText(status,", event_probe.replace("__prefix", '"Banner"')),
        (CONTROL, "if (step === this.replay_step)", read_probe),
    ):
        lines = [i for i, line in enumerate(files[name].decode("utf-8").splitlines()) if marker in line]
        WEB.require(len(lines) == 1, f"Expected one read-only observation point in {name}")
        params = {"url": f"{url}/{quote(name)}", "lineNumber": lines[0], "condition": condition}
        result = cdp.call("Debugger.setBreakpointByUrl", params)
        row["breakpoints"].append({"source": name, "line": lines[0] + 1, "id": result["breakpointId"]})


def validate_events(observed, callbacks):
    text = "Edit:Ready"
    expected, committed = [], [text]
    labels = {"onClipStart": "ClipStart", "onComboWindow": "ComboWindow", "onComboWeight": "ComboWeight",
              "onBannerPulse": "Pulse", "onClipTail": "ClipTail"}
    kinds = {"str": "string", "int": "number", "float": "number", "bool": "boolean"}
    for marker in callbacks:
        function = json.loads(marker["fn"])
        tick, slot = int(marker["tick"]), int(marker["slot"])
        raw = marker["param"]
        kind, _, payload = raw.partition("(")
        value = json.loads(payload[:-1]) if payload else None
        target = "Banner" if slot == 2 else "Player"
        suffix = ":" + (value if kind == "str" else json.dumps(value)) if payload else ""
        next_text = f"{target}:{labels[function]}@T{tick}{suffix}"
        expected.append({"name": labels[function], "tick": tick, "slot": slot, "clip": json.loads(marker["clip"]),
                         "state": None, "kind": kinds.get(kind, "undefined"), "param": value, "before": text, "text": next_text})
        text = next_text
        committed.append(text)
    WEB.exact(len(observed["events"]), len(expected), "total ordered callbacks")
    for index, (actual, event) in enumerate(zip(observed["events"], expected, strict=True), 1):
        WEB.exact(actual, event, f"ordered callback {index} and prior committed text")
    reads = []
    for step in range(1, 62):
        # onFixedUpdate reads committed state before the current step dispatches its events.
        count = sum(int(marker["step"]) < step for marker in callbacks)
        reads.append({"step": step, "text": committed[count]})
    WEB.exact(len(observed["reads"]), len(reads), "total fixed update observations")
    for actual, expected_read in zip(observed["reads"], reads, strict=True):
        WEB.exact(actual, expected_read, f"committed text before F{expected_read['step']}")


def check_browser(cdp, state, callbacks, summary, evidence, row):
    ready = state["report"]
    for key, value in {"status": "Ready", "role": "Player", "platform": "webgpu", "backend": "BrowserWebGpu",
                       "build_id": row["build_id"], "target_size": [320, 180], "dpr": 1, "fixed_steps": 0,
                       "rendered_frames": 1, "error_code": None, "gpu_errors": []}.items():
        WEB.exact(ready[key], value, f"Ready {key}")
    WEB.require(ready["adapter_info"] and ready["session_id"], "Missing running WebGPU identity")
    row["steps"] = []
    previous = 0
    try:
        for step in (0, 1, 14, 15, 16, 29, 30, 31, 59, 60, 61):
            report = ready if step == 0 else cdp.evaluate(f"window.__MENGINE_ADVANCE_FRAMES__({step - previous})")
            observed = cdp.evaluate("globalThis.__animationProbe")
            check = {"fixed_steps": step, "report": report, "observed": observed}
            WEB.save(evidence / f"F{step:02d}.json", check)
            count = sum(int(marker["step"]) <= step for marker in callbacks)
            row["steps"].append({"step": step, "observed_events": len(observed["events"]), "expected_events": count,
                                 "reads": len(observed["reads"])})
            for key, value in {"status": "Ready", "build_id": ready["build_id"], "session_id": ready["session_id"],
                               "fixed_steps": step, "rendered_frames": step + 1, "gpu_errors": []}.items():
                WEB.exact(report[key], value, f"F{step} {key}")
            WEB.exact(len(observed["events"]), count, f"F{step} callback count")
            WEB.exact(len(observed["reads"]), step, f"F{step} fixed-update observation count")
            previous = step
        validate_events(observed, callbacks)
    finally:
        row["expected_summary"] = summary


def build(cli, engine, project, bundle, profile, timeout, evidence, row):
    env = {**os.environ, "ME_ENGINE_ROOT": str(engine)}
    argv = ["crew-build", "--", str(cli), "build", str(project), "--target", "web-wasm", f"--{profile}", "--out", str(bundle)]
    row["argv"] = argv
    row["cwd"] = str(Path.cwd())
    row["engine_root"] = str(engine)
    try:
        with (evidence / "build.log").open("wb") as log:
            process = subprocess.run(argv, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                     timeout=timeout, creationflags=WINDOWLESS, check=False)
        row["build_exit"] = process.returncode
    finally:
        row["publish_dir_exists"] = bundle.exists()
    WEB.exact(row["build_exit"], row["expected_exit"], f"{row['id']} build exit")
    WEB.exact(row["publish_dir_exists"], row["expected_exit"] == 0, f"{row['id']} publish directory")
    if row["expected_exit"] == 3:
        asset = Path(row["mutation"]["path"]).name
        diagnostic = (evidence / "build.log").read_text(encoding="utf-8", errors="replace")
        WEB.require(asset in diagnostic, f"{row['id']} preflight diagnostic omitted {asset}")


def run(args, out, result):
    try:
        from blake3 import blake3
    except ImportError as error:
        raise ValueError("Python BLAKE3 module missing. Install it with python -m pip install blake3.") from error
    engine = args.engine_root.resolve(strict=True)
    cli = args.cli.resolve(strict=True)
    WEB.exact(git(engine, "rev-parse", "HEAD").decode().strip(), args.candidate, "candidate source HEAD")
    files = fixture_files(ROOT)
    result["truth_blake3"] = blake3(files[ORACLE]).hexdigest()
    result["cli"] = {"path": str(cli), **digest(cli, blake3), "sha256": WEB.sha(cli)}
    with isolated_directory("me-anim-web-") as temp:
        callbacks, summary = forward_truth(files, temp)
        for tag, expected_exit, mutated, data in matrix(files):
            evidence = out / tag
            evidence.mkdir()
            row = {"id": tag, "expected_exit": expected_exit, "status": "failed"}
            result["cases"].append(row)
            try:
                with isolated_directory("case-", temp) as case:
                    project, bundle = case / "project", case / "site"
                    stage_project(project, files)
                    if mutated:
                        path = project / mutated
                        row["mutation"] = {"path": mutated, "original": digest(path, blake3)}
                        if data is None:
                            path.unlink()
                        else:
                            WEB.require(data != files[mutated], f"Mutation changed no bytes: {tag}")
                            path.write_bytes(data)
                            row["mutation"]["changed"] = digest(path, blake3)
                    authored = {name: digest(project / name, blake3) for name in AUTHORED} if expected_exit == 0 else None
                    build(cli, engine, project, bundle, args.profile, args.build_timeout, evidence, row)
                    if expected_exit == 0:
                        shutil.copyfile(bundle / WEB.MANIFEST, evidence / WEB.MANIFEST)
                        read_manifest(bundle, authored, args.profile, blake3, row)
                        WEB.exact({name: digest(project / name, blake3) for name in AUTHORED}, authored, "authored export inputs unchanged")
                    if tag == "forward":
                        browser = WEB.browser_path(args.browser)
                        state = WEB.visit(browser, case / "profile", bundle, [320, 180], args.timeout, evidence, row, False,
                                          before_navigate=lambda cdp, url: observer(cdp, url, files, row),
                                          after_ready=lambda cdp, state: check_browser(cdp, state, callbacks, summary, evidence, row))
                        WEB.exact(state["report"]["status"], "Ready", "browser launch")
                row["status"] = "passed"
            except (OSError, ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError) as error:
                row["error"] = f"{type(error).__name__}: {error}"
            print(f"{tag}: {row['status']}" + (f" ({row['error']})" if "error" in row else ""), flush=True)
    return all(row["status"] == "passed" for row in result["cases"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True, help="Frozen integrated me-cli executable")
    parser.add_argument("--engine-root", type=Path, default=ROOT, help="Integrated engine source root")
    parser.add_argument("--candidate", required=True, help="Full integrated source commit SHA")
    parser.add_argument("--profile", choices=("release", "debug"), default="release")
    parser.add_argument("--browser", help="Chromium, Chrome or Edge executable")
    parser.add_argument("--timeout", type=float, default=120, help="Headless browser deadline in seconds")
    parser.add_argument("--build-timeout", type=float, default=1800, help="Per-export deadline in seconds")
    parser.add_argument("--out", type=Path, default=WEB.ARTIFACTS / "testing-batches/animation-clip-events/webgpu" / uuid4().hex)
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9a-f]{40}", args.candidate) or not all(
        math.isfinite(value) and value > 0 for value in (args.timeout, args.build_timeout)
    ):
        parser.error("Expected a full lowercase Git SHA and positive finite deadlines")
    out = args.out.resolve()
    if not any(path.name == "docs-artifacts" and path.parent.name == "tmp" for path in out.parents):
        parser.error("--out must be below tmp/docs-artifacts")
    out.mkdir(parents=True, exist_ok=False)
    result = {"schema_version": 1, "candidate": args.candidate, "fixture": FIXTURE, "profile": args.profile,
              "argv": [sys.executable, *sys.argv], "driver_sha256": WEB.sha(Path(__file__)), "cases": [], "exit": 1}
    try:
        result["exit"] = int(not run(args, out, result))
    except (OSError, ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError) as error:
        result["error"] = f"{type(error).__name__}: {error}"
        print(result["error"], file=sys.stderr)
    finally:
        WEB.save(out / "receipt.json", result)
    print(f"Receipt: {out / 'receipt.json'}")
    return result["exit"]


if __name__ == "__main__":
    raise SystemExit(main())

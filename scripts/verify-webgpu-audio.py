#!/usr/bin/env python3
"""Prepare the audio mixer fixture or verify an exported WebGPU player's audio graph."""

import argparse
from importlib.util import module_from_spec, spec_from_file_location
import json
from pathlib import Path
import re
import shutil
import sys
import time
from uuid import UUID, uuid5, NAMESPACE_URL

sys.dont_write_bytecode = True
SPEC = spec_from_file_location("audio_browser_driver", Path(__file__).with_name("verify-webgpu-animation-events.py"))
DRIVER = module_from_spec(SPEC)
SPEC.loader.exec_module(DRIVER)
WEB = DRIVER.WEB
ROOT = WEB.ROOT
ARTIFACTS = WEB.ARTIFACTS
FIXTURE = ROOT / "assets/audio-mixer-snapshots"
MIXER = "ProjectSettings/AudioMixer.ron"
MIXER_DIR = "Library/Cache/web_audio"
CLIPS = ("dc_step_poshalf.wav", "dc_right_pos040.wav", "bgm_pad_48k.ogg")
CASES = {"Default": (0.25, 0.32), "CombatFocus": (0.50, 0.10), "PauseMenu": (0.00, 0.10)}


def artifact_path(path):
    resolved = path.resolve()
    WEB.require(ARTIFACTS.resolve() in resolved.parents, f"Use an artifact path under {ARTIFACTS}")
    return resolved


def scene_path(name):
    return f"scenes/{name}.mscene.ron"


def named_id(settings, name):
    matches = re.findall(rf'id: (\(\([\d, ]+\)\)), name: "{name}"', settings)
    WEB.require(len(matches) == 1, f"Expected one mixer fixture ID for {name}")
    return matches[0]


RUNTIME_PROBE = """export default {
    onAwake(ctx) {
        globalThis.__audioAwake = ctx.audio.getActiveSnapshot();
        globalThis.__audioWrite = ctx.audio.setGroupMuted("Ui", true, 0);
    },
    onEnable(ctx) { globalThis.__audioEnabled = ctx.audio.isGroupMuted("Ui"); },
    onUpdate(ctx) {
        const audio = ctx.audio;
        const action: string | null = globalThis.__audioAction;
        globalThis.__audioAction = null;
        if (action === "transition") globalThis.__audioAccepted = audio.transitionToSnapshot("CombatFocus", 0.8, "smoothstep");
        if (action === "mute") globalThis.__audioAccepted = audio.setGroupMuted("Sfx", true, 0.05);
        if (action === "route") globalThis.__audioAccepted = audio.setSourceOutputGroup("Music") && audio.setGroupVolume("Music", 0.5, 0.05);
        globalThis.__audioState = {
            snapshot: audio.getActiveSnapshot(), id: audio.getActiveSnapshotId(),
            moving: audio.isSnapshotTransitioning(), muted: audio.isGroupMuted("Sfx"),
            volume: audio.getGroupVolume("Music"), route: audio.getSourceOutputGroup()
        };
    }
};
"""


def stage_project(project, runtime):
    shutil.copytree(FIXTURE, project)
    replace = DRIVER.replace_once
    mixer_path = project / MIXER
    mixer = mixer_path.read_text(encoding="utf-8")
    ui, sfx = (named_id(mixer, group) for group in ("Ui", "Sfx"))
    groups = re.findall(rf'(?m)^ +\(id: {re.escape(ui)}, name: "Ui", output: [^\n]+$', mixer)
    WEB.exact(len(groups), 1, "Ui fixture group")
    group = groups[0]
    mixer = replace(mixer, group, replace(group, "muted: false", "muted: true"))
    mixer = replace(mixer, f"{sfx}: (volume: 0.0, muted: None)", f"{sfx}: (volume: 1.0, muted: Some(true))")
    mixer_path.write_text(mixer, encoding="utf-8")

    template = project / scene_path("MixerVerify")
    scene = template.read_text(encoding="utf-8")
    head, marker, streaming = scene.partition('name: "StreamingMusic"')
    WEB.require(marker and streaming, "Missing Ogg AudioSource fixture")
    streaming = replace(streaming, "bus: Music", "bus: Ui")
    streaming = replace(streaming, "looping: false", "looping: true")
    streaming = replace(streaming, "play_on_awake: false", "play_on_awake: true")
    music = named_id(mixer, "Music")
    streaming = replace(streaming, f'id: {music}, name_hint: "Music"', f'id: {ui}, name_hint: "Ui"')
    scene = head + marker + streaming
    rows = []
    for name in CASES:
        path = scene_path(name)
        guid = "((" + ", ".join(map(str, uuid5(NAMESPACE_URL, "mengine-webgpu-audio:" + name).bytes)) + "))"
        text = replace(scene, 'name: "MixerVerify",', f'name: "{name}",\n    audio_startup_snapshot: Some({named_id(mixer, name)}),')
        if runtime and name == "Default":
            # Keep the fixture's flat asset mount so clips/ remains indexed.
            script = "Scripts/MixerProbe.ts"
            script_id = "((" + ", ".join(map(str, uuid5(NAMESPACE_URL, script).bytes)) + "))"
            (project / script).parent.mkdir(parents=True, exist_ok=True)
            (project / script).write_text(RUNTIME_PROBE, encoding="utf-8")
            (project / (script + ".meta")).write_text(f"(schema_version: 2, guid: {script_id}, importer: Script)\n", encoding="utf-8")
            slot = f'scripts: [(slot_id: 1, enabled: true, script_guid: Some({script_id}), script_path: "{script}", fields: [])],'
            text = replace(text, 'name: "Weapons",', 'name: "Weapons", ' + slot)
        (project / path).write_text(text, encoding="utf-8")
        (project / (path + ".meta")).write_text(f"(schema_version: 2, guid: {guid}, importer: Scene)\n", encoding="utf-8")
        rows.append(f'(guid: {guid}, path: "{path}", enabled: true)')
    template.unlink()
    template.with_suffix(".ron.meta").unlink()
    (project / "meproject.ron").write_text(
        f'(schema_version: 1, name: "WebGPU Audio Mixer Probe", engine_version: "2.0.0-alpha.0",\n'
        f' startup_scene: "{scene_path("Default")}", scenes: Some([{", ".join(rows)}]))\n', encoding="utf-8")


OBSERVER = r"""(() => {
    const url = new URL(location.href);
    url.searchParams.set('scene', SCENE);
    history.replaceState(null, '', url);
    const decoded = new WeakMap();
    const inputLabels = new Map(SOURCES);
    const contexts = [], decodes = [], starts = [], errors = [], taps = [], gestures = [];
    addEventListener('pointerdown', event => {
        gestures.push({trusted: event.isTrusted, active: navigator.userActivation.isActive});
    }, true);
    globalThis.AudioContext = new Proxy(AudioContext, {construct(target, args, newTarget) {
        const context = Reflect.construct(target, args, newTarget);
        contexts.push(context);
        return context;
    }});
    const decode = AudioContext.prototype.decodeAudioData;
    AudioContext.prototype.decodeAudioData = function(bytes, ...args) {
        const size = bytes.byteLength;
        const header = String.fromCharCode(...new Uint8Array(bytes, 0, Math.min(4, size)));
        const label = inputLabels.get(`${header}:${size}`) ?? 'unknown';
        const result = decode.call(this, bytes, ...args);
        result.then(buffer => {
            const pcm = Array.from({length: buffer.numberOfChannels}, (_, channel) =>
                buffer.getChannelData(channel)[Math.floor(buffer.length / 2)]);
            const clip = label === 'WAV' ? (pcm[0] > 0.25 ? LEFT_WAV : RIGHT_WAV) : label;
            const row = {label: clip, header, bytes: size, channels: buffer.numberOfChannels,
                frames: buffer.length, rate: buffer.sampleRate, seconds: buffer.duration, pcm};
            decoded.set(buffer, row);
            decodes.push(row);
        }, error => errors.push(String(error)));
        return result;
    };
    const start = AudioBufferSourceNode.prototype.start;
    AudioBufferSourceNode.prototype.start = function(...args) {
        const result = start.apply(this, args);
        starts.push({label: decoded.get(this.buffer)?.label ?? 'unknown', time: this.context.currentTime, loop: this.loop});
        return result;
    };
    const connect = AudioNode.prototype.connect;
    AudioNode.prototype.connect = function(destination, ...args) {
        const result = connect.call(this, destination, ...args);
        if (destination === this.context.destination) {
            const context = this.context;
            const split = context.createChannelSplitter(2);
            connect.call(this, split);
            const channels = Array.from({length: 2}, (_, channel) => {
                const analyser = context.createAnalyser();
                analyser.fftSize = 1024;
                connect.call(split, analyser, channel, 0);
                return analyser;
            });
            taps.push({context, channels});
        }
        return result;
    };
    globalThis.__mengineAudioProbe = () => ({
        contexts: contexts.map(context => context.state), decodes, starts, errors, gestures,
        taps: taps.map(({context, channels}) => ({
            state: context.state, time: context.currentTime, rate: context.sampleRate,
            pcm: channels.map(analyser => {
                const data = new Float32Array(analyser.fftSize);
                analyser.getFloatTimeDomainData(data);
                const sum = data.reduce((total, sample) => total + sample, 0);
                const squares = data.reduce((total, sample) => total + sample * sample, 0);
                return {samples: data.length, mean: sum / data.length, rms: Math.sqrt(squares / data.length)};
            }),
        })),
    });
})();"""


def inspect_package(bundle, runtime):
    manifest = WEB.load(bundle / WEB.MANIFEST)
    WEB.exact((manifest["target"], manifest["graphics_api"]), ("web-wasm", "webgpu"), "package target")
    scenes = {entry["source_path"]: entry["bundle_path"] for entry in manifest["scenes"]}
    WEB.exact(set(scenes), {scene_path(name) for name in CASES}, "fixture scenes")
    WEB.exact(manifest["startup_scene"], scenes[scene_path("Default")], "default scene")
    WEB.require("audio" in manifest["engine_features"], "The package must contain the Web Audio feature")
    files = {entry["path"]: entry for entry in manifest["files"]}

    def required(path):
        entry = files[path]
        WEB.require(entry["required"] and entry["vfs"] and entry["bytes"] == (bundle / path).stat().st_size > 0,
                    f"Missing or invalid required VFS audio file: {path}")

    if runtime:
        WEB.require("script" in manifest["engine_features"], "Missing script support")
        required("Scripts/MixerProbe.ts.js")
        required("Scripts/MixerProbe.ts.js.meta")
        WEB.require("Scripts/MixerProbe.ts" not in files, "Unexpected TypeScript source in the browser package")
    index = f"{MIXER_DIR}/index.json"
    required(index)
    clips = {str(UUID(bytes=bytes(key))): value for key, value in WEB.load(bundle / index)["clips"]}
    WEB.exact(len(clips), len(CLIPS), "packaged clips")
    labels = []
    for name in CLIPS:
        source = FIXTURE / "clips" / name
        sidecar = source.with_suffix(source.suffix + ".meta").read_text(encoding="utf-8")
        guid = str(UUID(bytes=bytes(map(int, re.search(r"guid: \(\(([\d, ]+)\)\)", sidecar)[1].split(",")))))
        path = f"{MIXER_DIR}/{guid}{source.suffix}"
        required(path)
        WEB.exact(WEB.sha(bundle / path), WEB.sha(source), f"packaged source bytes for {name}")
        wav = source.suffix == ".wav"
        WEB.exact(clips[guid]["format"], "Wav" if wav else "Ogg", f"clip format {name}")
        labels.append([f'{"RIFF" if wav else "OggS"}:{files[path]["bytes"]}', name])
    # The two WAV controls have equal length. Distinguish them from their decoded PCM.
    labels = [[key, label] for key, label in labels if label.endswith(".ogg")] + [[labels[0][0], "WAV"]]
    WEB.exact(labels[-1][0], f'RIFF:{(FIXTURE / "clips" / CLIPS[1]).stat().st_size}', "WAV fixture length equality")
    return manifest, scenes, labels


def runtime_checks(cdp, tick, row):
    # Drive the exported component. Observe actual stereo output independently of its API reads.
    actions = row["runtime"] = {}
    row["startupMixer"] = cdp.evaluate("[globalThis.__audioAwake, globalThis.__audioWrite, globalThis.__audioEnabled]")
    WEB.exact(row["startupMixer"], ["Default", True, True], "mixer before Awake and Enable")
    initial = cdp.evaluate("globalThis.__audioState")
    WEB.require(initial and initial["snapshot"] == "Default" and not initial["moving"], "Missing initial script state")
    for action, target in (("transition", (0.50, 0.10)), ("mute", (0.00, 0.10)), ("route", (0.25, 0.20))):
        cdp.evaluate(f"globalThis.__audioAccepted = false; globalThis.__audioAction = '{action}'")
        windows = actions[action] = []
        deadline = time.monotonic() + min(6, cdp.remaining())
        while time.monotonic() < deadline:
            WEB.exact(cdp.evaluate(tick)["status"], "Ready", "mixer script tick")
            value = cdp.evaluate("({state: __audioState, accepted: __audioAccepted, tap: __mengineAudioProbe().taps[0]})")
            WEB.require(value["accepted"], f"Script rejected {action}")
            tap = value["tap"]
            windows.append(value)
            if not value["state"]["moving"] and tap["time"] >= windows[0]["tap"]["time"] + 0.12 and all(
                abs(channel[metric] - goal) <= 0.008
                for channel, goal in zip(tap["pcm"], target, strict=True) for metric in ("mean", "rms")
            ):
                break
            time.sleep(0.025)
        else:
            raise RuntimeError(f"Unexpected {action} mixer output, expected {target}, got {windows[-1:]}")
        state = windows[-1]["state"]
        WEB.require(state["snapshot"] == "CombatFocus" and state["id"] and state["id"] != initial["id"], "Incorrect snapshot")
        WEB.exact(state["muted"], action != "transition", "Sfx mute")
        if action == "transition":
            WEB.require(any(w["state"]["moving"] and 0.27 < w["tap"]["pcm"][0]["mean"] < 0.48 for w in windows),
                        "No intermediate gain during snapshot transition")
        if action == "route":
            WEB.require(state["route"] and state["route"] != initial["route"] and state["volume"] == 0.5, "Source reroute failed")
    WEB.exact(len(cdp.evaluate("__mengineAudioProbe().starts")), 3, "live routing must not restart clips")


def observe(cdp, name, ready, packaged_scene, manifest, row, runtime):
    report = ready["report"]
    WEB.exact((report["build_id"], report["startup_scene"]), (manifest["build_id"], packaged_scene), "running bundle and scene")
    WEB.require(report["adapter_info"] and report["session_id"] and not report["gpu_errors"], "Missing healthy WebGPU launch evidence")
    sample = "window.__mengineAudioProbe()"
    tick = "window.__MENGINE_ADVANCE_FRAMES__(1)"
    # A synthetic event must not unlock audio, even as the player steps.
    canvas = "document.querySelector('canvas')"
    cdp.evaluate(f"{canvas}.dispatchEvent(new PointerEvent('pointerdown', {{bubbles: true, pointerType: 'mouse'}}))")
    cdp.evaluate(tick)
    before = row["before_gesture"] = cdp.evaluate(sample)
    WEB.require(before["gestures"] == [{"trusted": False, "active": False}] and
                not any(before[field] for field in ("contexts", "taps", "decodes", "starts", "errors")),
                "Untrusted event initialized audio or failed to reach the audio check")
    point = cdp.evaluate(f"(() => {{const r = {canvas}.getBoundingClientRect(); return {{x: r.x + r.width/2, y: r.y + r.height/2}};}})()")
    for kind in ("mousePressed", "mouseReleased"):
        cdp.call("Input.dispatchMouseEvent", {**point, "type": kind, "button": "left", "clickCount": 1, "pointerType": "mouse"})

    windows = row["windows"] = []
    steps = report["fixed_steps"]
    deadline = time.monotonic() + min(15, cdp.remaining())
    while len(windows) < 3 and time.monotonic() < deadline:
        progress = row["last_step"] = cdp.evaluate(tick)
        WEB.require(progress["status"] == "Ready" and progress["fixed_steps"] > steps and
                    not progress["gpu_errors"], "WebGPU session failed while advancing audio frames")
        steps = progress["fixed_steps"]
        current = row["audio"] = cdp.evaluate(sample)
        WEB.require(not current["errors"], f"Browser decode rejected: {current['errors']}")
        if len(current["starts"]) == 3 and len(current["taps"]) == 1:
            tap = current["taps"][0]
            last_start = max(start["time"] for start in current["starts"])
            span = 1024 / tap["rate"]
            if tap["state"] == "running" and tap["time"] >= last_start + max(0.15, span) and (not windows or tap["time"] >= windows[-1]["time"] + max(0.04, span)):
                windows.append(tap)
        time.sleep(0.025)

    WEB.exact(len(windows), 3, "independent post-start PCM windows")
    WEB.require(any(event["trusted"] and event["active"] for event in current["gestures"]), "Missing trusted browser activation")
    WEB.exact(current["contexts"], ["running"], "native WebAudio context")
    WEB.exact(sorted(start["label"] for start in current["starts"] if start["loop"]), sorted(CLIPS), "started decoded loops")
    WEB.exact(sorted(item["label"] for item in current["decodes"]), sorted(CLIPS), "native WebAudio decode completions")
    decoded = {item["label"]: item for item in current["decodes"]}
    for clip, expected in zip(CLIPS[:2], [(0.5, 0.0), (0.0, 0.4)], strict=True):
        item = decoded[clip]
        WEB.require(item["channels"] == 2 and abs(item["seconds"] - 0.1) < 0.003 and
                    all(abs(value - target) <= 0.002 for value, target in zip(item["pcm"], expected, strict=True)), f"Unexpected decoded WAV: {item}")
    ogg = decoded[CLIPS[2]]
    WEB.require(ogg["channels"] >= 1 and ogg["seconds"] > 0.1 and ogg["frames"] > 0, f"Unexpected decoded Ogg: {ogg}")
    for window in windows:
        for channel, target in zip(window["pcm"], CASES[name], strict=True):
            WEB.require(channel["samples"] == 1024 and all(abs(channel[k] - target) <= 0.008 for k in ("mean", "rms")),
                        f"{name} mixer output {window['pcm']} differs from expected stereo {CASES[name]}")
    if runtime and name == "Default":
        runtime_checks(cdp, tick, row)


def verify(args):
    bundle = args.bundle.resolve(strict=True)
    output = artifact_path(args.out)
    WEB.require(not output.is_relative_to(bundle) and not bundle.is_relative_to(output), "Keep the evidence and bundle directories separate")
    output.mkdir(parents=True, exist_ok=False)
    receipt = {"bundle": str(bundle), "status": "failed", "cases": []}
    try:
        manifest, scenes, labels = inspect_package(bundle, args.runtime)
        receipt["manifest_sha256"] = WEB.sha(bundle / WEB.MANIFEST)
        receipt["wasm_sha256"] = WEB.sha(bundle / WEB.WASM)
        browser = WEB.browser_path(args.browser)
        with DRIVER.isolated_directory("browser-", output) as work:
            for name in CASES:
                row = {"name": name, "expected_pcm": CASES[name]}
                receipt["cases"].append(row)
                evidence = output / name
                evidence.mkdir()
                scene = scene_path(name)
                source = OBSERVER.replace("SCENE", json.dumps(scene)).replace("SOURCES", json.dumps(labels))
                source = source.replace("LEFT_WAV", json.dumps(CLIPS[0])).replace("RIGHT_WAV", json.dumps(CLIPS[1]))
                state = WEB.visit(browser, work / name, bundle, [320, 180], args.timeout, evidence, row, False,
                    before_navigate=lambda cdp, _: cdp.call("Page.addScriptToEvaluateOnNewDocument", {"source": source}),
                    after_ready=lambda cdp, state: observe(cdp, name, state, scenes[scene], manifest, row, args.runtime))
                WEB.exact(state["report"]["status"], "Ready", f"{name} boot")
        receipt["status"] = "passed"
    except Exception as error:
        receipt["error"] = str(error)
        raise
    finally:
        WEB.save(output / "summary.json", receipt)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", type=Path, help="Write a fresh test project under the task artifact directory")
    mode.add_argument("--bundle", type=Path, help="Existing directory export of the prepared project with audio enabled")
    parser.add_argument("--out", type=Path, help="Fresh evidence directory under the task artifact directory")
    parser.add_argument("--browser", help="Chrome, Edge or Chromium executable")
    parser.add_argument("--runtime", action="store_true", help="Include the TypeScript mixer probe during both preparation and verification")
    parser.add_argument("--timeout", type=float, default=75, help="Per-scene browser deadline in seconds")
    args = parser.parse_args()
    try:
        if args.prepare:
            stage_project(artifact_path(args.prepare), args.runtime)
        elif args.out and args.timeout > 0:
            verify(args)
        else:
            parser.error("verification needs --out and a positive --timeout")
    except (KeyError, OSError, TypeError, ValueError) as error:
        print(f"WebGPU Audio check failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

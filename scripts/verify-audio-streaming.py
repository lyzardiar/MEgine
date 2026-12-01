"""Fixed-candidate, fail-closed Editor/Player acceptance for AUD-01 through AUD-12."""

import argparse
from copy import deepcopy
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tempfile
import wave

from generate_audio_streaming import MAIN, OGG, PACK, PROOF, ROOT, SWITCH, WAV, ogg_crc, ogg_pages


CASES = [f"AUD-{i:02}" for i in range(1, 13)]
STREAM_STEPS = {
    "S0": ("Playing", 0, 0, 0, 0),
    "S1": ("Playing", 480_000, 0, 600, 480_000),
    "S2": ("Paused", 480_000, 0, 600, None),
    "Step": ("Paused", 480_800, 0, 601, 800),
    "S3": ("Playing", 576_800, 0, 721, 96_000),
    "S4": ("Playing", 144_000, 1, 1021, 240_000),
    "S5": ("Stopped", 0, 0, 1021, 0),
}
STREAM_BUDGET = 512 * 1024
UI_EXPECTED = {
    "AUD-02": {"channels_after_apply": 1, "revert_sidecar_unchanged": True},
    "AUD-03": {"scrub_frame": 768_000, "max_active_streams": 1, "preview_unlock": True, "play_handoff": True},
    "AUD-04": {"one_transaction_each": 6, "duplicate_added": False},
    "AUD-05": {"volume_max": 2.0, "pitch_min": 0.05, "invalid_region_fallback_frame": 800},
    "AUD-06": {"inspector_cursor": 4800, "inspector_loops": 3},
    "AUD-07": {"undo_redo_after_stop": [1, 1]},
    "AUD-08": {"mute_cycles": 2},
    "AUD-09": {"primary": "MainCamera", "shadowed": "SecondaryListener", "deduplicated_warnings": 1},
    "AUD-10": {"missing_reference_round_trip": True, "same_stack_scene_switch": True},
    "AUD-11": {"no_device_mock_hz": 48_000, "no_device_warnings": 1},
    "AUD-12": {"windows": [[1600, 900], [1024, 720], [880, 640]], "narrow_inspector_px": 200, "game_bar_px": 220,
               "waveform_bars": 64},
}
WAV_SAMPLES = {0: (0, 0), 4800: (14987, 3947), 6000: (16384, 8192),
               12000: (0, -16384), 18000: (-16384, 8192), 23999: (-312, 0)}
STREAM_GUID = "a4675a86-7d3e-50d3-937d-601531010002"
DESKTOP = {
    "DESK-AUD-01": "物理声卡实听与空间声像",
    "DESK-AUD-02": "物理设备热拔插与恢复",
    "DESK-AUD-03": "实体鼠标越界拖拽及资源管理器热替换",
    "DESK-AUD-04": "150% / 200% DPI 目视检查",
}


def require(condition, point):
    if not condition:
        raise ValueError(point)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def fixture(root):
    wav = root / WAV
    with wave.open(str(wav), "rb") as reader:
        require(reader.getparams()[:4] == (2, 2, 48_000, 24_000) and wav.stat().st_size == 96_044, "WAV format or frame count")
        pcm = reader.readframes(24_000)
    require(all(struct.unpack_from("<hh", pcm, n * 4) == value for n, value in WAV_SAMPLES.items()), "WAV sample truth")
    require(max(abs(n) for n, in struct.iter_unpack("<h", pcm)) == 16384, "WAV peak")
    data = (root / OGG).read_bytes()
    pages = list(ogg_pages(data))
    require(len(pages) > 2, "missing Ogg pages")
    serial = data[14:18]
    for index, (start, header_end, end) in enumerate(pages):
        stored = struct.unpack_from("<I", data, start + 22)[0]
        page = data[start:start + 22] + bytes(4) + data[start + 26:end]
        require(ogg_crc(page) == stored and data[start + 14:start + 18] == serial, f"Ogg CRC or serial at page {index}")
        require(struct.unpack_from("<I", data, start + 18)[0] == index, f"Ogg sequence at page {index}")
        require(data[start + 5] & 6 == (2 if index == 0 else 4 if index == len(pages) - 1 else 0), f"Ogg BOS/EOS at page {index}")
        if index == 0:
            ident, version, channels, rate = struct.unpack_from("<7sIBI", data, header_end)
            require((ident, version, channels, rate) == (b"\x01vorbis", 0, 2, 48_000), "Vorbis identification header")
    require(struct.unpack_from("<Q", data, pages[-1][0] + 6)[0] == 3_072_000, "Ogg final granule")
    guids = {}
    inputs = {}
    for path in (WAV, OGG, MAIN, SWITCH):
        sidecar = path.with_name(path.name + ".meta")
        meta = (root / sidecar).read_text(encoding="utf-8")
        guid = re.search(r"guid:\s*\(\(([^)]+)\)\)", meta)
        require(guid and "schema_version: 2" in meta, f"invalid sidecar {sidecar}")
        guids[path] = bytes(int(piece.strip()) for piece in guid[1].split(","))
        require(len(guids[path]) == 16 and guids[path] != bytes(16), f"invalid GUID {sidecar}")
        kind = "Scene" if path in (MAIN, SWITCH) else "Audio"
        require(f"importer: {kind}" in meta, f"unexpected importer {sidecar}")
        if kind == "Audio":
            mode = "Streaming" if path == OGG else "DecompressOnLoad"
            require(all(x in meta for x in (f"load_type: {mode}", "force_to_mono: false", "preload_audio_data: true")),
                    f"audio settings {sidecar}")
        for item in (path, sidecar):
            inputs[item.as_posix()] = digest(root / item)
    require(len(set(guids.values())) == len(guids), "fixture sidecars must have unique GUIDs")
    require(guids[OGG].hex() == STREAM_GUID.replace("-", ""), "stream package GUID")
    main = (root / MAIN).read_text(encoding="utf-8")
    for path in (WAV, OGG):
        require(path.as_posix() in main and "(" + ", ".join(map(str, guids[path])) + ")" in main, f"Main binding {path}")
    require("audio_source:" not in (root / SWITCH).read_text(encoding="utf-8"), "Switch must not start any voice")
    return {"inputs": inputs, "wav_frames": 24_000, "wav_samples_i16": WAV_SAMPLES, "ogg_frames": 3_072_000, "ogg_pages": len(pages)}


def count(value, label):
    require(type(value) is int and value >= 0, f"{label}: expected an unsigned integer")
    return value


def point(report, name, state, position, loops, steps=None):
    sample = report["checkpoints"][name]
    require((sample["state"], count(sample["position_frames"], name), count(sample["loops"], name)) == (state, position, loops),
            f"{name} unexpected voice state/cursor/loop count")
    if steps is not None:
        require(count(sample["fixed_steps"], name) == steps, f"{name} unexpected fixed-step count")
    return sample


def stream(point, active=True):
    for field, expected in (("cached_bytes", 0), ("active_streams", int(active)), ("active_voices", int(active))):
        require(count(point[field], field) == expected, f"unexpected {field}")
    reserve = count(point["reserved_bytes"], "reserved_bytes")
    handles = count(point["open_stream_files"], "open_stream_files")
    require(0 < reserve <= STREAM_BUDGET and handles > 0 if active else reserve == handles == 0,
            "stream reservation or backing handle release")
    if active:
        require(count(point["underruns"], "underruns") == 0, "stream underrun")


def rms(point, frames):
    require(count(point["pcm_frames"], "pcm_frames") == frames and point["pcm_source"] == "KiraMockBackend",
            "missing actual fixed-step Kira PCM")
    values = point["rms"]
    require(isinstance(values, list) and len(values) == 2 and all(type(value) in (float, int) and math.isfinite(value)
            and value >= 0 for value in values), "invalid stereo RMS")
    return values


def stream_run(report):
    require(report["scene"] == "Main", "wrong stream scene")
    require(report["backend"] == "MockBackend" and report["sample_rate"] == 48_000, "missing no-device MockBackend evidence")
    payload = count(report["stream_payload_bytes"], "stream_payload_bytes")
    count(report["stream_payload_offset"], "stream_payload_offset")
    backing = report["stream_backing"].replace("\\", "/")
    require(backing and not backing.startswith("/") and ":" not in backing and ".." not in backing.split("/"),
            "stream backing must be relative to the measured project")
    require(count(report["mount_payload_read_bytes"], "mount_payload_read_bytes") == 0, "mount read stream payload")
    previous_reads = []
    previous_peak = 0
    checkpoints = {}
    voice_id = count(report["checkpoints"]["S0"]["voice_id"], "S0 voice id")
    for name, (state, cursor, loops, steps, pcm_frames) in STREAM_STEPS.items():
        sample = point(report, name, state, cursor, loops, steps)
        stream(sample, name != "S5")
        reads = sample["read_ranges"]
        require(isinstance(reads, list) and reads[:len(previous_reads)] == previous_reads, f"{name} lost read history")
        for offset, size in reads[len(previous_reads):]:
            require(count(offset, name) + count(size, name) <= payload and size > 0, f"{name} read outside stream payload")
        require(count(sample["read_bytes"], name) == sum(size for _, size in reads), f"{name} read byte count differs from ranges")
        if name in ("S2", "S5"):
            require(reads == previous_reads, f"{name} added reads while frozen or stopping")
        peak = count(sample["peak_reserved_bytes"], name)
        require(max(sample["reserved_bytes"], previous_peak) <= peak <= STREAM_BUDGET, f"{name} peak stream reservation exceeds budget or regressed")
        previous_reads, previous_peak = reads, peak
        if name == "S2":
            require(count(sample["pause_probe_ticks"], name) == 300, "S2 did not observe five seconds of pause")
            pcm_frames = sample["pcm_frames"]
            require(pcm_frames in (0, 240_000), "S2 unexpected paused PCM duration")
        values = rms(sample, pcm_frames)
        if name in ("S0", "S2", "S5"):
            require(values == [0.0, 0.0], f"{name} expected silence")
        else:
            require(min(values) > 0.01, f"{name} missing streamed PCM")
        require(sample["voice_id"] == voice_id if name != "S5" else sample["voice_id"] is None,
                f"{name} voice identity changed or survived Stop")
        checkpoints[name] = sample

    start, playing, looped, stopped = (checkpoints[name] for name in ("S0", "S1", "S4", "S5"))
    left, right = playing["rms"]
    require(min(left, right) > 0.10 and abs(left - right) > 1e-4, "S1 stream stereo RMS")
    require(0 < start["read_bytes"] < playing["read_bytes"] < payload, "S0/S1 stream did not perform bounded incremental reads")
    require(0 <= looped["seam_delta"] <= 0.05, "Ogg loop seam exceeds 0.05 linear delta")
    require(stopped["backing_overwrite_remove_same_stack"] is True, "Stop did not release the backing file")
    source_probe = True if report["run_kind"] == "project" else None
    require(stopped["source_overwrite_remove_same_stack"] is source_probe, "Stop source file release evidence differs from run kind")
    require(count(stopped["post_stop_open_stream_files"], "post_stop_open_stream_files") == 0 and
            count(stopped["post_stop_read_bytes"], "post_stop_read_bytes") == stopped["read_bytes"], "stale work reopened the stopped stream")


def editor_stream_extras(report):
    resumed = point(report, "S3NoStep", "Playing", 576_000, 0, 720)
    stream(resumed)
    rms(resumed, 96_000)
    replay = point(report, "Replay", "Playing", 0, 0)
    stream(replay)
    require(replay["voice_id"] is not None and replay["voice_id"] != report["checkpoints"]["S0"]["voice_id"],
            "replay reused a retired voice")
    loss = report["device_loss"]
    require((loss["before"], loss["after"], loss["next_step"], loss["loops_before"], loss["loops_after"], loss["sample_rate"])
            == (576_000, 576_000, 576_800, 0, 0, 48_000), "device loss changed fixed-step cursor or loop state")


def wav_run(report):
    evidence = report["decoded_wav"]
    require(evidence["source"] == "KiraStaticSoundData", "missing real Kira static PCM")
    for frame, pair in WAV_SAMPLES.items():
        require(evidence["samples"][str(frame)] == [value / 32768 for value in pair], f"Kira WAV samples at {frame}")
    require((evidence["sample_rate"], evidence["frames"], evidence["peak"]) == (48_000, 24_000, 0.5), "Kira WAV metadata")
    sample = point(report, "Wav96", "Playing", 4800, 3, 96)
    baseline = count(report["pulse_cached_before_mount"], "pulse_cached_before_mount")
    require(count(sample["cached_bytes"], "cached_bytes") - baseline == 192_000, "WAV static cache increase")
    require(sample["active_streams"] == sample["open_stream_files"] == sample["reserved_bytes"] == 0 and
            sample["active_voices"] == 1 and sample["underruns"] == 0, "WAV used stream slots or did not stay active")
    require(min(rms(sample, 76_800)) > 0.05, "WAV mixer output")
    require(0 <= sample["seam_delta"] <= 0.05, "WAV loop seam exceeds 0.05 linear delta")


def mixer_run(report):
    mixer = report["mixer"]
    require(mixer["order"] == ["Master", "Music", "Sfx", "Ui"], "four-bus order")
    for key in ("combined", "music_full", "isolated", "master_half", "ui", "sfx"):
        require(min(rms(mixer[key], 800)) > 0.01, f"{key} bus output")
    isolated = mixer["isolated"]["rms"]
    require(all(abs(a * 0.5 - b) <= 0.015 for a, b in zip(mixer["music_full"]["rms"], isolated)), "Music attenuation")
    require(any(abs(a - b) > 0.01 for a, b in zip(mixer["combined"]["rms"], mixer["music_full"]["rms"])), "Sfx mute had no effect")
    require(all(abs(a * 0.5 - b) <= 0.015 for a, b in zip(isolated, mixer["master_half"]["rms"])),
            "Master attenuation")
    for key in ("mute1", "mute2"):
        require(rms(mixer[key], 800) == [0.0, 0.0], "GameMute output must be zero")
    for key in ("restore1", "restore2"):
        require(all(abs(a - b) <= 0.025 for a, b in zip(isolated, rms(mixer[key], 800))), "GameMute restored mix")
    require(mixer["settings_restored"] is True, "GameMute changed authored bus gain or mute bits")


def corruption_run(report):
    switched = point(report, "Switch", "Stopped", 0, 0)
    before = switched["before_switch"]
    require(tuple(count(before[field], field) for field in ("active_voices", "active_streams", "open_stream_files", "active_static_pcm_bytes"))
            == (2, 1, 1, 192_000), "scene switch did not exercise both active audio paths")
    require(all(count(switched[field], field) == 0 for field in
                ("active_voices", "active_streams", "open_stream_files", "reserved_bytes", "active_static_pcm_bytes")),
            "scene switch retained active audio resources")
    require(switched["overwrite_remove_same_stack"] is True, "scene switch did not release the backing file")
    bad = report["corrupt"]
    require(bad["error"] == "StreamDecodeFailed" and 0 < bad["frame_offset"] < 3_072_000, "missing stream CRC error offset")
    require(bad["active_streams"] == bad["active_voices"] == bad["reserved_bytes"] == bad["open_stream_files"] == 0, "failed stream leaked")
    require(bad["fade_frames"] == 32 and bad["silent_after_fade"] is True and bad["overwrite_remove_same_stack"] is True,
            "corrupt stream fade or file unlock")


class Run:
    def __init__(self, root, output, timeout):
        self.root, self.output, self.timeout = root, output, timeout
        self.report = {"candidate": {}, "commands": {}, "fixtures": {}, "cases": {},
                       "desktop": {key: {"status": "pending", "scope": value} for key, value in DESKTOP.items()}}

    def invoke(self, tag, exe, *arguments, env=None):
        command = [str(exe), *map(str, arguments)]
        record = {"argv": command, "cwd": str(self.root), "env": env or {}, "exit_code": None}
        self.report["commands"][tag] = record
        full_env = dict(os.environ, RUST_LOG="warn")
        for name in ("ME_AUDIO_UE_REPORT", "ME_AUDIO_UE_PROFILE", "ME_AUDIO_UE_RUN_KIND"):
            full_env.pop(name, None)
        full_env.update(env or {})
        try:
            result = subprocess.run(command, cwd=self.root, env=full_env, timeout=self.timeout,
                                    capture_output=True, text=True, encoding="utf-8", errors="replace", check=False)
            record["exit_code"] = result.returncode
            record["tail"] = (result.stdout + result.stderr)[-4000:]
            require(result.returncode == 0, f"{tag} exit {result.returncode}")
            return result.stdout.strip()
        except subprocess.TimeoutExpired as error:
            record["error"] = str(error)
            raise ValueError(f"{tag} timed out") from error
        except OSError as error:
            record["error"] = str(error)
            raise

    def read_json(self, tag, path):
        def reject_constant(value):
            raise ValueError(f"{tag} report contains {value}")

        def unique_keys(pairs):
            data = {}
            for key, value in pairs:
                require(key not in data, f"{tag} duplicate report field {key}")
                data[key] = value
            return data

        def finite_number(value):
            parsed = float(value)
            require(math.isfinite(parsed), f"{tag} report contains a non-finite number")
            return parsed

        return json.loads(path.read_text(encoding="utf-8"), parse_constant=reject_constant,
                          parse_float=finite_number, object_pairs_hook=unique_keys)

    def load(self, tag, path):
        data = self.read_json(tag, path)
        require(data["schema"] == 2, f"{tag} report schema")
        self.report[tag] = data
        return data

    def attempt(self, key, action):
        try:
            return action()
        except (OSError, ValueError, KeyError, TypeError, IndexError) as error:
            self.report.setdefault("errors", {})[key] = str(error)
            return None

    def case(self, name, *actions):
        missing = []
        ok = True
        for label, action in actions:
            if action is None:
                missing.append(label)
            elif self.attempt(f"{name}/{label}", lambda: (action(), True)[1]) is None:
                ok = False
        self.report["cases"][name] = {"status": "passed" if ok and not missing else "failed" if not ok else "missing",
                                      "missing": missing}

    def finish(self):
        for case in CASES:
            self.report["cases"].setdefault(case, {"status": "missing", "missing": ["candidate evidence"]})
        result = self.output / "report.json"
        result.write_text(json.dumps(self.report, ensure_ascii=False, indent=2, allow_nan=False) + "\n", encoding="utf-8")
        results = self.report["cases"]
        print(" ".join(f"{key}={item['status']}" for key, item in results.items()))
        for key, detail in self.report.get("errors", {}).items():
            print(f"{key}: {detail}")
        print(result.relative_to(self.root))
        return int(bool(self.report.get("errors")) or any(item["status"] != "passed" for item in results.values()))


def require_ui(editor, case):
    result = editor["ui"][case]
    require(result["passed"] is True, result.get("error") or f"{case} Editor action assertions failed")
    evidence = result["evidence"]
    require(all(evidence[field] == value for field, value in UI_EXPECTED.get(case, {}).items()), f"{case} Editor evidence differs")
    if case == "AUD-01":
        require(all(isinstance(evidence[name], str) and evidence[name].strip()
                    for name in ("fake.mp3", "rate.wav", "nan.wav", "chain.ogg")), "missing import rejection diagnostics")
    if case == "AUD-02":
        require(abs(evidence["mono_peak_dbfs"] + 6.603823) <= 0.01, "mono importer peak")
    if case == "AUD-07":
        require(-3.5 <= evidence["decoded_peak_dbfs"] <= -2.5 and "Mock" in evidence["device"], "Horizon importer metadata")
    if case == "AUD-08":
        require(abs(evidence["music_gain"] - 0.5) <= 0.001, "Music gain after GameMute")
    if case == "AUD-11":
        current = count(evidence["current_ron_and_bin"], "scene schema version")
        require(current > 24 and evidence["legacy_ron"] == [2, current - 1], "missing current audio schema or legacy RON coverage")
    if case == "AUD-12":
        require(len(evidence["game_mute_px"]) == 2 and all(abs(size - 22) <= 0.5 for size in evidence["game_mute_px"]),
                "narrow Game mute button geometry")


def report_header(report, host, run_kind, profile=None):
    require(count(report["schema"], "schema") == 2 and report["host"] == host and report["run_kind"] == run_kind,
            f"expected schema 2 {host}/{run_kind} evidence")
    require((report["scene"], report["sample_rate"], report["backend"]) == ("Main", 48_000, "MockBackend"), "wrong scene/backend")
    require(count(report["game_audio_widgets"], "game_audio_widgets") == 0, "audio authoring widgets leaked into Game")
    if profile:
        require(report["profile"] == profile, f"wrong isolated fixture: expected {profile}")


def compare_pcm(editor, player, keys):
    for key in keys:
        first, second = (report["checkpoints"][key]["rms"] for report in (editor, player))
        require(all(abs(a - b) <= 1e-5 for a, b in zip(first, second)), f"{key} Editor/Player PCM RMS diverged")


def compare_runs(editor, horizon, pulse, packaged, package_stream):
    report_header(editor, "editor", "project")
    for report, kind in ((horizon, "project"), (packaged, "windows-package")):
        report_header(report, "player", kind, "Horizon")
        stream_run(report)
        compare_pcm(editor, report, STREAM_STEPS)
    report_header(pulse, "player", "project", "Pulse")
    compare_pcm(editor, pulse, ("Wav96",))
    backing = packaged["stream_backing"].replace("\\", "/")
    require(backing == package_stream["path"] and backing.lower().startswith("library/audiostreams/") and
            STREAM_GUID.replace("-", "") in backing.rsplit("/", 1)[-1].lower().replace("-", ""),
            "packaged Player did not open the recorded GUID-keyed stream")
    require(re.fullmatch(r"[a-f0-9]{64}", package_stream["sha256"]) and
            packaged["stream_payload_offset"] + packaged["stream_payload_bytes"] <= count(package_stream["bytes"], "package bytes"),
            "package payload region or fingerprint")


def prepare_project(root, project, profile, version, scene_schema):
    shutil.copytree(root / PACK, project / PACK)
    for relative in (MAIN, SWITCH):
        path = project / relative
        source = path.read_text(encoding="utf-8")
        require(source.count("schema_version: 19,") == 1, f"unexpected original schema in {relative}")
        path.write_text(source.replace("schema_version: 19,", f"schema_version: {scene_schema},", 1), encoding="utf-8")
    main = project / MAIN
    text = main.read_text(encoding="utf-8")
    pattern = r'(?ms)^        \(\n            stable_id: \d+, name: "([^"]+)".*?^        \),\n'
    names = re.findall(pattern, text)
    require(names == ["MainCamera", "Horizon", "Pulse", "SecondaryListener", "MissingClip"], "unexpected Main fixture scene layout")
    main.write_text(re.sub(pattern, lambda match: match[0] if match[1] in ("MainCamera", profile) else "", text), encoding="utf-8")
    unused = project / (WAV if profile == "Horizon" else OGG)
    unused.unlink()
    unused.with_name(unused.name + ".meta").unlink()
    (project / "meproject.ron").write_text(
        f'(schema_version: 1, name: "Audio Streaming QA {profile}", engine_version: {json.dumps(version)}, '
        f'startup_scene: "{MAIN.as_posix()}")\n', encoding="utf-8")


def validate_cases(run):
    editor, horizon, pulse, packaged, package_stream = (run.report.get(key) for key in
        ("editor", "player-horizon", "player-pulse", "packaged-player", "package_stream"))
    for case in CASES:
        checks = [("editor-actions", (lambda: require_ui(editor, case)) if editor else None)]
        actual = {"AUD-06": wav_run, "AUD-08": mixer_run, "AUD-10": corruption_run}.get(case)
        if actual:
            checks.append(("runtime", (lambda: actual(editor)) if editor else None))
        if case == "AUD-06":
            checks.append(("player-pulse", (lambda: wav_run(pulse)) if pulse else None))
        if case == "AUD-07":
            checks.extend((
                ("editor-lifecycle", (lambda: stream_run(editor)) if editor else None),
                ("editor-restoration", (lambda: editor_stream_extras(editor)) if editor else None),
                ("player-lifecycle", (lambda: stream_run(horizon)) if horizon else None),
                ("package-lifecycle", (lambda: stream_run(packaged)) if packaged else None),
            ))
        if case == "AUD-11":
            def legacy_matrix():
                evidence = editor["ui"]["AUD-11"]["evidence"]
                versions = list(range(2, count(evidence["current_ron_and_bin"], "scene schema version")))
                require(evidence["legacy_bin_versions"] == versions,
                        f"provide genuine pre-audio v02..v{versions[-1]:02} .mscene.bin archives")

            checks.append(("legacy-binary-matrix", legacy_matrix if editor else None))
            checks.append(("dual-host-package", (lambda: compare_runs(editor, horizon, pulse, packaged, package_stream))
                           if all((editor, horizon, pulse, packaged, package_stream)) else None))
        run.case(case, *checks)


def drive(run, binaries, legacy):
    scene_source = (run.root / "crates/me-scene/src/format.rs").read_text(encoding="utf-8")
    schema_decl = re.search(r"pub const SCENE_SCHEMA_VERSION: u32 = ([A-Z0-9_]+);", scene_source)
    require(schema_decl, "missing SCENE_SCHEMA_VERSION")
    schema_value = schema_decl[1]
    if not schema_value.isdecimal():
        alias = re.search(rf"\bconst {schema_value}: u32 = (\d+);", scene_source)
        require(alias, f"unresolved scene schema {schema_value}")
        schema_value = alias[1]
    scene_schema = int(schema_value)
    require(scene_schema > 24, "fixed candidate needs the integrated audio scene schema")
    info = {role: {"path": str(exe)} for role, exe in binaries.items()}
    run.report["candidate"]["binaries"] = info
    for role, exe in binaries.items():
        info[role]["sha256"] = digest(exe)
    for role, exe in binaries.items():
        info[role]["engine_info"] = run.invoke("engine-info-" + role, exe, "--engine-info")
    identities = [tuple(re.findall(r'(?:engine_version|build_id):"([^"]+)"', entry["engine_info"])) for entry in info.values()]
    require(all(len(identity) == 2 and identity == identities[0] for identity in identities), "candidate binary identities differ")
    require(identities[0][1] == run.report["candidate"]["commit"], "build candidate with MENGINE_BUILD_ID set to its full commit")
    version = identities[0][0]
    projects = {profile: run.output / f"project-{profile.lower()}" for profile in ("Horizon", "Pulse")}
    for profile, project in projects.items():
        prepare_project(run.root, project, profile, version, scene_schema)

    def editor_run():
        output = run.output / "editor"
        env = {"ME_AUDIO_UE_LEGACY_BIN_DIR": str(legacy)} if legacy else {}
        try:
            run.invoke("editor", binaries["editor"], "--nographics", "--verify-audio-streaming-editor", output, env=env)
        finally:
            if (output / "audio-ue.json").exists():
                run.load("editor", output / "audio-ue.json")
        return run.report["editor"]

    def player_run(tag, player, source, profile, kind, scene=None):
        output = run.output / tag
        output.mkdir()
        report = output / "audio-ue.json"
        steps = 1021 if profile == "Horizon" else 96
        args = ["--nographics", "--project", source, "--frames", steps, "--width", "320", "--height", "180", "--out", output]
        if scene:
            args.extend(("--scene", scene))
        try:
            run.invoke(tag, player, *args, env={"ME_AUDIO_UE_REPORT": str(report), "ME_AUDIO_UE_PROFILE": profile, "ME_AUDIO_UE_RUN_KIND": kind})
            return run.load(tag, report)
        finally:
            (output / "player.png").unlink(missing_ok=True)

    run.attempt("editor", editor_run)
    for profile, project in projects.items():
        tag = f"player-{profile.lower()}"
        run.attempt(tag, lambda: player_run(tag, binaries["player"], project, profile, "project", MAIN))

    def packaged_run():
        with tempfile.TemporaryDirectory(prefix="build-", dir=run.output) as temp:
            package = Path(temp) / "package"
            run.invoke("build", binaries["cli"], "build", projects["Horizon"], "--target", "windows", "--out", package)
            streams = package / "Library/AudioStreams"
            guid = STREAM_GUID.replace("-", "")
            payloads = [p for p in streams.rglob("*") if p.is_file() and guid in p.name.lower().replace("-", "")]
            require(len(payloads) == 1 and payloads[0].stat().st_size > 0, "missing or ambiguous packaged GUID stream")
            require(not (package / OGG).exists() and not (package / WAV).exists(), "packaged Horizon contains source audio")
            bundled = package / "me-player.exe"
            bundled_hash = digest(bundled)
            require(bundled_hash == info["player"]["sha256"], "packaged Player differs from the fixed Player candidate")
            run.report["package_player"] = {"name": bundled.name, "sha256": bundled_hash}
            run.report["package_stream"] = {"path": payloads[0].relative_to(package).as_posix(),
                                             "bytes": payloads[0].stat().st_size, "sha256": digest(payloads[0])}
            return player_run("packaged-player", bundled, package, "Horizon", "windows-package")

    run.attempt("package", packaged_run)
    validate_cases(run)
    require(all(digest(exe) == info[role]["sha256"] for role, exe in binaries.items()), "candidate binary changed during verification")


def test_evidence():
    def pcm(frames, left=0.0, right=0.0):
        return {"pcm_frames": frames, "pcm_source": "KiraMockBackend", "rms": [left, right]}

    def header(host, kind, profile=None):
        return {"schema": 2, "host": host, "run_kind": kind, "profile": profile, "scene": "Main",
                "backend": "MockBackend", "sample_rate": 48_000, "game_audio_widgets": 0, "checkpoints": {}}

    horizon = header("player", "project", "Horizon")
    horizon.update(stream_payload_bytes=214_812, stream_payload_offset=0, stream_backing=OGG.as_posix(), mount_payload_read_bytes=0)
    ranges = []
    for name, (state, position, loops, fixed, frames) in STREAM_STEPS.items():
        active = name != "S5"
        level = (0.2, 0.3) if name in ("S1", "Step", "S3", "S4") else (0.0, 0.0)
        if name in ("S0", "S1", "Step", "S3", "S4"):
            ranges.append([len(ranges) * 4200, 4200])
        horizon["checkpoints"][name] = dict(pcm(frames or 0, *level), state=state, position_frames=position, loops=loops,
            fixed_steps=fixed, cached_bytes=0, active_voices=int(active), active_streams=int(active), reserved_bytes=240_000 if active else 0,
            peak_reserved_bytes=240_000, open_stream_files=int(active), underruns=0, read_ranges=ranges[:], read_bytes=len(ranges) * 4200,
            voice_id=1 if active else None)
    horizon["checkpoints"]["S4"]["seam_delta"] = 0.02
    horizon["checkpoints"]["S2"]["pause_probe_ticks"] = 300
    horizon["checkpoints"]["S5"].update(backing_overwrite_remove_same_stack=True, source_overwrite_remove_same_stack=True,
                                         post_stop_open_stream_files=0, post_stop_read_bytes=21_000)

    package = deepcopy(horizon)
    backing = f"Library/AudioStreams/{STREAM_GUID}.ogg"
    package.update(run_kind="windows-package", stream_backing=backing)
    package["checkpoints"]["S5"]["source_overwrite_remove_same_stack"] = None
    pulse = header("player", "project", "Pulse")
    pulse["pulse_cached_before_mount"] = 0
    pulse["decoded_wav"] = {"source": "KiraStaticSoundData", "sample_rate": 48_000, "frames": 24_000, "peak": 0.5,
                            "samples": {str(index): [value / 32768 for value in pair] for index, pair in WAV_SAMPLES.items()}}
    pulse["checkpoints"]["Wav96"] = dict(pcm(76_800, 0.12, 0.15), state="Playing", position_frames=4800, loops=3,
        fixed_steps=96, cached_bytes=192_000, active_voices=1, active_streams=0, reserved_bytes=0, open_stream_files=0,
        underruns=0, seam_delta=0.01)

    editor = deepcopy(horizon)
    editor.update(host="editor", profile=None, pulse_cached_before_mount=0, decoded_wav=deepcopy(pulse["decoded_wav"]))
    editor["checkpoints"].update(deepcopy(pulse["checkpoints"]))
    editor["checkpoints"]["S3NoStep"] = dict(editor["checkpoints"]["S3"], position_frames=576_000, fixed_steps=720)
    editor["checkpoints"]["Replay"] = dict(editor["checkpoints"]["S0"], voice_id=2)
    editor["checkpoints"]["Switch"] = dict(editor["checkpoints"]["S5"], overwrite_remove_same_stack=True, active_static_pcm_bytes=0,
        before_switch=dict(active_voices=2, active_streams=1, open_stream_files=1, active_static_pcm_bytes=192_000))
    editor["ui"] = {case: {"passed": True, "evidence": deepcopy(UI_EXPECTED.get(case, {}))} for case in CASES}
    extra = {"AUD-01": {name: "rejected" for name in ("fake.mp3", "rate.wav", "nan.wav", "chain.ogg")},
             "AUD-02": {"mono_peak_dbfs": -6.603823}, "AUD-07": {"decoded_peak_dbfs": -3.01, "device": "Mock"},
             "AUD-08": {"music_gain": 0.5}, "AUD-11": {"current_ron_and_bin": 25, "legacy_ron": [2, 24], "legacy_bin_versions": list(range(2, 25))},
             "AUD-12": {"game_mute_px": [22, 22]}}
    for case, values in extra.items():
        editor["ui"][case]["evidence"].update(values)
    editor["device_loss"] = {"before": 576_000, "after": 576_000, "next_step": 576_800,
                             "loops_before": 0, "loops_after": 0, "sample_rate": 48_000}
    editor["corrupt"] = {"error": "StreamDecodeFailed", "frame_offset": 568_000, "fade_frames": 32, "silent_after_fade": True,
                         "overwrite_remove_same_stack": True, "active_streams": 0, "active_voices": 0, "reserved_bytes": 0, "open_stream_files": 0}
    editor["mixer"] = {"order": ["Master", "Music", "Sfx", "Ui"], "settings_restored": True,
                       **{key: pcm(800, level, level) for key, level in {
                           "combined": 0.30, "music_full": 0.20, "isolated": 0.10, "master_half": 0.05, "ui": 0.1, "sfx": 0.1,
                           "mute1": 0.0, "mute2": 0.0, "restore1": 0.1, "restore2": 0.1}.items()}}
    return {"editor": editor, "player-horizon": horizon, "player-pulse": pulse, "packaged-player": package,
            "package_stream": {"path": backing, "bytes": 214_812, "sha256": "1" * 64}}


def self_test(run):
    good = test_evidence()

    def reconcile(evidence):
        test = Run(run.root, run.output, run.timeout)
        test.report.update(evidence)
        validate_cases(test)
        return test.report

    good_result = reconcile(good)
    require(all(case["status"] == "passed" for case in good_result["cases"].values()), str(good_result.get("errors")))
    for profile, wanted, unwanted in (("Horizon", OGG, WAV), ("Pulse", WAV, OGG)):
        project = run.output / profile
        prepare_project(run.root, project, profile, "test", 25)
        main = (project / MAIN).read_text(encoding="utf-8")
        require(wanted.as_posix() in main and unwanted.as_posix() not in main and (project / wanted).is_file()
                and not (project / unwanted).exists() and "MissingClip" not in main and "schema_version: 25," in main,
                f"{profile} fixture isolation")

    failures = [
        ("missing-player-S2", ("player-horizon", "checkpoints", "S2"), None, "AUD-07", "S2"),
        ("missing-package-S5", ("packaged-player", "checkpoints", "S5"), None, "AUD-07", "S5"),
        ("missing-pcm-source", ("player-horizon", "checkpoints", "Step", "pcm_source"), None, "AUD-07", "pcm_source"),
        ("wrong-pcm-source", ("player-horizon", "checkpoints", "S1", "pcm_source"), "reconstructed", "AUD-07", "Kira PCM"),
        ("missing-AUD", ("editor", "ui", "AUD-04"), None, "AUD-04", "AUD-04"),
        ("missing-UI-field", ("editor", "ui", "AUD-02", "evidence", "channels_after_apply"), None, "AUD-02", "channels_after_apply"),
        ("over-budget", ("player-horizon", "checkpoints", "S1", "reserved_bytes"), STREAM_BUDGET + 1, "AUD-07", "reservation"),
        ("over-peak-budget", ("player-horizon", "checkpoints", "S1", "peak_reserved_bytes"), STREAM_BUDGET + 1, "AUD-07", "peak"),
        ("read-all-on-mount", ("player-horizon", "mount_payload_read_bytes"), 214_812, "AUD-07", "mount read"),
        ("read-outside-payload", ("player-horizon", "checkpoints", "S0", "read_ranges"), [[214_812, 4200]], "AUD-07", "outside"),
        ("wrong-read-count", ("player-horizon", "checkpoints", "S2", "read_bytes"), 1, "AUD-07", "byte count"),
        ("paused-read", ("player-horizon", "checkpoints", "S2"), dict(good["player-horizon"]["checkpoints"]["S2"],
            read_ranges=[[0, 4200], [4200, 4200], [8400, 4200]], read_bytes=12_600), "AUD-07", "added reads"),
        ("short-pause", ("player-horizon", "checkpoints", "S2", "pause_probe_ticks"), 299, "AUD-07", "five seconds"),
        ("fixed-step-drift", ("player-horizon", "checkpoints", "Step", "fixed_steps"), 600, "AUD-07", "fixed-step"),
        ("seek-cursor-drift", ("player-horizon", "checkpoints", "S4", "position_frames"), 144_001, "AUD-07", "cursor"),
        ("locked-backing", ("player-horizon", "checkpoints", "S5", "open_stream_files"), 1, "AUD-07", "handle release"),
        ("reopened-backing", ("player-horizon", "checkpoints", "S5", "post_stop_open_stream_files"), 1, "AUD-07", "reopened"),
        ("source-lock-evidence", ("player-horizon", "checkpoints", "S5", "source_overwrite_remove_same_stack"), False, "AUD-07", "source file"),
        ("pulse-cache-delta", ("player-pulse", "checkpoints", "Wav96", "cached_bytes"), 192_001, "AUD-06", "WAV static cache"),
        ("switch-missing-static-voice", ("editor", "checkpoints", "Switch", "before_switch", "active_static_pcm_bytes"), 0, "AUD-10", "both active audio paths"),
        ("switch-retained-static-voice", ("editor", "checkpoints", "Switch", "active_static_pcm_bytes"), 192_000, "AUD-10", "retained active audio"),
        ("package-is-project", ("packaged-player", "run_kind"), "project", "AUD-11", "windows-package"),
        ("package-fallback", ("packaged-player", "stream_backing"), OGG.as_posix(), "AUD-11", "GUID-keyed"),
        ("pcm-divergence", ("player-horizon", "checkpoints", "S4", "rms"), [0.2, 0.31], "AUD-11", "PCM RMS diverged"),
    ]
    rejections = {}
    for name, path, replacement, case, expected in failures:
        bad = deepcopy(good)
        target = bad
        for key in path[:-1]:
            target = target[key]
        if replacement is None:
            del target[path[-1]]
        else:
            target[path[-1]] = replacement
        report = reconcile(bad)
        errors = report.get("errors", {})
        require(report["cases"][case]["status"] == "failed" and any(key.startswith(case) and expected in value
                for key, value in errors.items()), f"{name} did not fail as expected: {errors}")
        rejections[name] = {"case": case, "diagnostic": expected}
    (run.output / "synthetic-evidence.json").write_text(json.dumps(good, allow_nan=False), encoding="utf-8")
    run.report["cases"] = good_result["cases"]
    run.report["self_test_rejections"] = rejections
    print(f"AUD-01..12 synthetic positive; {len(rejections)} negative cases rejected; two isolated projects checked")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--fixture-only", action="store_true")
    modes.add_argument("--self-test", action="store_true", help="Exercise fixture isolation and reconciliation without host binaries")
    modes.add_argument("--reconcile", type=Path, help="Recheck captured report.json without rerunning the binaries")
    parser.add_argument("--candidate", help="candidate commit or ref, which must resolve to the current checkout HEAD")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/release")
    for role in ("editor", "player", "cli"):
        parser.add_argument(f"--{role}", type=Path, help=f"explicit fixed me-{role} executable")
    parser.add_argument("--timeout", type=int, default=240)
    parser.add_argument("--legacy-bin-dir", type=Path, help="genuine v02.mscene.bin through the last pre-audio scene version")
    args = parser.parse_args()
    if args.fixture_only:
        try:
            print(json.dumps(fixture(ROOT), ensure_ascii=False, separators=(",", ":")))
            return 0
        except (OSError, ValueError, wave.Error, struct.error) as error:
            parser.exit(1, f"fixture failed: {error}\n")
    proof = ROOT / PROOF
    proof.mkdir(parents=True, exist_ok=True)
    require(proof.resolve() == proof, "proof directory must resolve to the designated path")
    if args.self_test or args.reconcile:
        mode = "self-test" if args.self_test else "reconcile"
        run = Run(ROOT, Path(tempfile.mkdtemp(prefix=mode + "-", dir=proof)), args.timeout)
        run.report["mode"] = mode
        run.report["fixtures"] = run.attempt("fixtures", lambda: fixture(ROOT))
        if args.self_test:
            run.attempt("self-test", lambda: self_test(run))
        else:
            captured = run.attempt("captured-report", lambda: run.read_json("captured-report", args.reconcile))
            if isinstance(captured, dict):
                for key in ("editor", "player-horizon", "player-pulse", "packaged-player", "package_stream"):
                    if key in captured:
                        run.report[key] = captured[key]
                validate_cases(run)
        return run.finish()
    if not args.candidate or args.timeout <= 0:
        parser.error("--candidate and a positive --timeout are required for dual-host acceptance")
    rev = lambda value: subprocess.check_output(["git", "rev-parse", "--verify", value + "^{commit}"], cwd=ROOT, text=True).strip()
    candidate = rev(args.candidate)
    require(candidate == rev("HEAD"), "candidate and checkout HEAD differ")
    dirty = subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=all", "--",
                                     "Cargo.lock", "Cargo.toml", "crates", PACK.as_posix(),
                                     "scripts/generate_audio_streaming.py", "scripts/generate-audio-streaming-pcm.rs",
                                     "scripts/verify-audio-streaming.py"], cwd=ROOT, text=True)
    require(not dirty, "candidate code, fixture, or driver files are modified")
    output = Path(tempfile.mkdtemp(prefix=candidate[:12] + "-", dir=proof))
    run = Run(ROOT, output, args.timeout)
    run.report["candidate"]["commit"] = candidate
    suffix = ".exe" if os.name == "nt" else ""
    binaries = {role: (getattr(args, role) or (args.bin_dir / f"me-{role}{suffix}")).resolve()
                for role in ("editor", "player", "cli")}
    run.report["fixtures"] = run.attempt("fixtures", lambda: fixture(ROOT))
    if run.report["fixtures"] is not None:
        legacy = args.legacy_bin_dir.resolve() if args.legacy_bin_dir else None
        if legacy:
            run.report["legacy_bin_inputs"] = {p.name: digest(p) for p in sorted(legacy.glob("v*.mscene.bin"))}
        run.attempt("driver", lambda: drive(run, binaries, legacy))
    return run.finish()


if __name__ == "__main__":
    raise SystemExit(main())

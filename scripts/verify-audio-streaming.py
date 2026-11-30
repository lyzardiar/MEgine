"""Fixed-candidate, fail-closed Editor/Player acceptance for AUD-01 through AUD-12."""

import argparse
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


def point(report, name, state, position, loops):
    sample = report["checkpoints"][name]
    require((sample["state"], sample["position_frames"], sample["loops"]) == (state, position, loops),
            f"{name} unexpected voice state/cursor/loop count")
    return sample


def stream(point, active=True):
    require(point["cached_bytes"] == 0 and point["active_streams"] == int(active), "stream cache or active count")
    reserve = point["reserved_bytes"]
    require(0 < reserve <= 524_288 if active else reserve == 0 and point["active_voices"] == 0, "stream reservation or release")
    if active:
        require(point["underruns"] == 0, "stream underrun")


def rms(point, frames):
    require(point["pcm_frames"] == frames and point["pcm_source"] == "KiraMockBackend", "missing actual fixed-step Kira PCM")
    values = point["rms"]
    require(len(values) == 2 and all(math.isfinite(value) and value >= 0 for value in values), "invalid stereo RMS")
    return values


def stream_run(report, full):
    start = point(report, "S0", "Playing", 0, 0)
    playing = point(report, "S1", "Playing", 480_000, 0)
    stream(start)
    stream(playing)
    left, right = rms(playing, 480_000)
    require(min(left, right) > 0.10 and abs(left - right) > 1e-4, "stream stereo RMS")
    require(start["read_bytes"] < playing["read_bytes"] < report["stream_payload_bytes"],
            "stream did not perform bounded incremental reads")
    require(report["backend"] == "MockBackend" and report["sample_rate"] == 48_000, "missing no-device MockBackend evidence")
    if not full:
        return
    frozen = point(report, "S2", "Paused", 480_000, 0)
    step = point(report, "Step", "Paused", 480_800, 0)
    resumed = point(report, "S3", "Playing", 576_800, 0)
    resumed_without_step = point(report, "S3NoStep", "Playing", 576_000, 0)
    looped = point(report, "S4", "Playing", 144_000, 1)
    stopped = point(report, "S5", "Stopped", 0, 0)
    for sample in (frozen, step, resumed, resumed_without_step, looped):
        stream(sample)
    stream(stopped, False)
    require(frozen["read_bytes"] == playing["read_bytes"], "stream read while paused")
    require(frozen["pcm_frames"] in (0, 240_000) and rms(frozen, frozen["pcm_frames"]) == [0.0, 0.0],
            "paused output was not silent")
    rms(step, 800)
    rms(resumed, 96_000)
    rms(resumed_without_step, 96_000)
    rms(looped, 240_000)
    require(looped["seam_delta"] <= 0.05, "Ogg loop seam exceeds 0.05 linear delta")
    require(stopped["overwrite_remove_same_stack"] is True, "Stop did not release the backing file")
    replay = point(report, "Replay", "Playing", 0, 0)
    stream(replay)
    require(replay["voice_id"] is not None and replay["voice_id"] != start["voice_id"], "replay reused a retired voice")


def wav_run(report):
    evidence = report["decoded_wav"]
    require(evidence["source"] == "KiraStaticSoundData", "missing real Kira static PCM")
    for frame, pair in WAV_SAMPLES.items():
        require(evidence["samples"][str(frame)] == [value / 32768 for value in pair], f"Kira WAV samples at {frame}")
    require((evidence["sample_rate"], evidence["frames"], evidence["peak"]) == (48_000, 24_000, 0.5), "Kira WAV metadata")
    sample = point(report, "Wav96", "Playing", 4800, 3)
    require(sample["cached_bytes"] == 192_000 and sample["active_streams"] == 0, "WAV static cache")
    require(min(rms(sample, 76_800)) > 0.05, "WAV mixer output")
    require(sample["seam_delta"] <= 0.05, "WAV loop seam exceeds 0.05 linear delta")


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
    stream(switched, False)
    require(switched["overwrite_remove_same_stack"] is True, "scene switch did not release the backing file")
    bad = report["corrupt"]
    require(bad["error"] == "StreamDecodeFailed" and 0 < bad["frame_offset"] < 3_072_000, "missing stream CRC error offset")
    require(bad["active_streams"] == bad["active_voices"] == bad["reserved_bytes"] == 0, "failed stream leaked")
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
        full_env.pop("ME_AUDIO_UE_REPORT", None)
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

    def load(self, tag, path):
        def reject_constant(value):
            raise ValueError(f"{tag} report contains {value}")

        data = json.loads(path.read_text(encoding="utf-8"), parse_constant=reject_constant)
        require(data["schema"] == 1, f"{tag} report schema")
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


def require_ui(editor, case):
    result = editor["ui"][case]
    require(result["passed"] is True, result.get("error") or f"{case} Editor action assertions failed")


def compare_runs(editor, player, packaged):
    require(editor["game_audio_widgets"] == 0, "audio authoring widgets leaked into Editor Game output")
    for report in (player, packaged):
        stream_run(report, False)
        require(report["scene"] == "Main" and report["sample_rate"] == editor["sample_rate"], "wrong Player scene/backend")
        require(report["game_audio_widgets"] == 0, "audio authoring widgets leaked into Game output")
        for key in ("S0", "S1"):
            for field in ("state", "position_frames", "loops", "active_voices", "active_streams", "reserved_bytes", "cached_bytes"):
                require(report["checkpoints"][key][field] == editor["checkpoints"][key][field], f"{key} Editor/Player {field}")
        require(all(abs(a - b) <= 1e-5 for a, b in zip(report["checkpoints"]["S1"]["rms"], editor["checkpoints"]["S1"]["rms"])),
                "Editor/Player PCM RMS diverged")
    require(packaged["stream_backing"].replace("\\", "/").lower().startswith("library/audiostreams/") and
            STREAM_GUID.replace("-", "") in Path(packaged["stream_backing"]).name.lower().replace("-", ""),
            "packaged Player did not open the GUID-keyed stream")


def drive(run, binaries, legacy):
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
    project = run.output / "project"
    shutil.copytree(run.root / PACK, project / PACK)
    (project / "meproject.ron").write_text(
        f'(schema_version: 1, name: "Audio Streaming QA", engine_version: {json.dumps(version)}, '
        f'startup_scene: "{MAIN.as_posix()}")\n', encoding="utf-8")

    def editor_run():
        output = run.output / "editor"
        env = {"ME_AUDIO_UE_LEGACY_BIN_DIR": str(legacy)} if legacy else {}
        try:
            run.invoke("editor", binaries["editor"], "--nographics", "--verify-audio-streaming-editor", output, env=env)
        finally:
            if (output / "audio-ue.json").exists():
                run.load("editor", output / "audio-ue.json")
        return run.report["editor"]

    def player_run(tag, source, scene=None):
        output = run.output / tag
        output.mkdir()
        report = output / "audio-ue.json"
        args = ["--nographics", "--project", source, "--frames", "600", "--width", "320", "--height", "180", "--out", output]
        if scene:
            args.extend(("--scene", scene))
        try:
            run.invoke(tag, binaries["player"], *args, env={"ME_AUDIO_UE_REPORT": str(report)})
            return run.load(tag, report)
        finally:
            (output / "player.png").unlink(missing_ok=True)

    editor = run.attempt("editor", editor_run)
    if editor is None:
        editor = run.report.get("editor")
    player = run.attempt("player", lambda: player_run("player", project, MAIN))

    def packaged_run():
        with tempfile.TemporaryDirectory(prefix="build-", dir=run.output) as temp:
            package = Path(temp) / "package"
            run.invoke("build", binaries["cli"], "build", project, "--target", "windows", "--out", package)
            streams = package / "Library/AudioStreams"
            guid = STREAM_GUID.replace("-", "")
            payloads = [p for p in streams.rglob("*") if p.is_file() and guid in p.name.lower().replace("-", "")]
            require(len(payloads) == 1 and payloads[0].stat().st_size > 0, "missing or ambiguous packaged GUID stream")
            require(not (package / OGG).exists(), "packaged project used raw Ogg fallback")
            run.report["package_stream"] = {"path": payloads[0].relative_to(package).as_posix(),
                                             "bytes": payloads[0].stat().st_size, "sha256": digest(payloads[0])}
            return player_run("packaged-player", package)

    packaged = run.attempt("package", packaged_run)
    for case in CASES:
        checks = [("editor-actions", (lambda: require_ui(editor, case)) if editor else None)]
        actual = {"AUD-06": wav_run, "AUD-07": lambda report: stream_run(report, True),
                  "AUD-08": mixer_run, "AUD-10": corruption_run}.get(case)
        if actual:
            checks.append(("runtime", (lambda: actual(editor)) if editor else None))
        if case == "AUD-11":
            checks.append(("legacy-binary-matrix", (lambda: require(
                editor["ui"][case]["evidence"]["legacy_bin_versions"] == list(range(2, 19)),
                "provide genuine pre-audio v2–v18 .mscene.bin archives")) if editor and legacy else None))
            checks.append(("dual-host-package", (lambda: compare_runs(editor, player, packaged)) if editor and player and packaged else None))
        run.case(case, *checks)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture-only", action="store_true")
    parser.add_argument("--candidate", help="candidate commit or ref, which must resolve to the current checkout HEAD")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/release")
    for role in ("editor", "player", "cli"):
        parser.add_argument(f"--{role}", type=Path, help=f"explicit fixed me-{role} executable")
    parser.add_argument("--timeout", type=int, default=240)
    parser.add_argument("--legacy-bin-dir", type=Path, help="genuine pre-audio binary scenes named v02.mscene.bin through v18.mscene.bin")
    args = parser.parse_args()
    if args.fixture_only:
        try:
            print(json.dumps(fixture(ROOT), ensure_ascii=False, separators=(",", ":")))
            return 0
        except (OSError, ValueError, wave.Error, struct.error) as error:
            parser.exit(1, f"fixture failed: {error}\n")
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
    proof = ROOT / PROOF
    proof.mkdir(parents=True, exist_ok=True)
    require(proof.resolve() == proof, "proof directory must resolve to the designated path")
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
    for case in CASES:
        run.report["cases"].setdefault(case, {"status": "missing", "missing": ["candidate evidence"]})
    result = output / "report.json"
    result.write_text(json.dumps(run.report, ensure_ascii=False, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    results = run.report["cases"]
    print(" ".join(f"{key}={item['status']}" for key, item in results.items()))
    print(result.relative_to(ROOT))
    return int(bool(run.report.get("errors")) or any(item["status"] != "passed" for item in results.values()))


if __name__ == "__main__":
    raise SystemExit(main())

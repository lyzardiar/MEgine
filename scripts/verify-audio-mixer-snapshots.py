"""Compare Editor and Player master-bus Float32 WAV captures against spec section 4.2.

--editor contains mx01.wav through mx08.wav and mx07-replay.wav. Start each
MX case at frame 0. Capture lengths in order are 2400, 4000, 1600, 5600,
8000, 115200, 9600, and 2400 frames. Capture the first 800 frames of the
second Editor Play in mx07-replay.wav. --player is the separate 9600-frame
MX-07 capture. Input is RIFF IEEE Float32 LE stereo at 48 kHz.

--editor also contains receipt.json with these runtime observations:
  mx03: missing_group_warn_count
  mx06: cached_bytes, underrun_count (from the isolated OGG run)
  mx07: scene_dirty, stream_write_opened, stream_deleted,
        audio_mixer_sha256_before, audio_mixer_sha256_after

All expected PCM samples are computed independently of the engine.
"""

import argparse
import json
import math
from pathlib import Path
import re
import struct
import sys


RATE = 48_000
WAV_TOLERANCE = 1.0e-5
PARITY_TOLERANCE = 1.0e-6
DEFAULT = (0.25, 0.32)
FRAME_COUNTS = {1: 2_400, 2: 4_000, 3: 1_600, 4: 5_600, 5: 8_000, 6: 115_200, 7: 9_600, 8: 2_400}
STEPS = {
    1: (DEFAULT, (0.10, 0.16), (0.25, 0.16)),
    2: (DEFAULT, (0.0, 0.32), (0.0, 0.0), (0.0, 0.32), DEFAULT),
    3: ((0.10, 0.20), (0.25, 0.0)),
    8: (DEFAULT, (0.50, 0.10), (0.0, 0.10)),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_float_wav(path, frames):
    raw = path.read_bytes()
    require(len(raw) >= 12 and raw[:4] == b"RIFF" and raw[8:12] == b"WAVE",
            f"{path}: expected RIFF/WAVE")
    require(struct.unpack_from("<I", raw, 4)[0] == len(raw) - 8, f"{path}: RIFF size mismatch")
    chunks = {}
    offset = 12
    while offset < len(raw):
        require(offset + 8 <= len(raw), f"{path}: truncated chunk header")
        tag, size = struct.unpack_from("<4sI", raw, offset)
        start = offset + 8
        end = start + size
        offset = end + size % 2
        require(offset <= len(raw), f"{path}: truncated {tag!r} chunk")
        if tag in (b"fmt ", b"data"):
            require(tag not in chunks, f"{path}: duplicate {tag!r} chunk")
            chunks[tag] = memoryview(raw)[start:end]

    fmt = chunks.get(b"fmt ", b"")
    require(len(fmt) >= 16 and struct.unpack_from("<HHIIHH", fmt) == (3, 2, RATE, RATE * 8, 8, 32),
            f"{path}: expected 48 kHz stereo IEEE Float32 LE")
    payload = chunks.get(b"data", b"")
    require(len(payload) == frames * 8,
            f"{path}: expected {frames} frames ({frames * 8} PCM bytes), got {len(payload)} PCM bytes")
    pcm = list(struct.iter_unpack("<ff", payload))
    for frame, (left, right) in enumerate(pcm):
        require(math.isfinite(left) and math.isfinite(right), f"{path}: non-finite PCM at frame {frame}")
    return pcm


def expected_sample(case, frame):
    if case in STEPS:
        return STEPS[case][frame // 800]
    if case == 7:
        return DEFAULT
    if case == 4 or frame < 2_400:
        alpha = min(frame / 4_800, 1.0)
        return 0.25 + 0.25 * alpha, 0.32 - 0.22 * alpha
    beta = min((frame - 2_400) / 4_800, 1.0)
    return 0.375 - 0.4375 * beta + 0.0625 * beta**3, 0.210 - 0.115 * beta + 0.005 * beta**2


def check_wav(pcm, case, label):
    maximum = 0.0
    for frame, sample in enumerate(pcm):
        for channel, (actual, expected) in enumerate(zip(sample, expected_sample(case, frame))):
            error = abs(actual - expected)
            tolerance = WAV_TOLERANCE if expected else 0.0
            require(error <= tolerance,
                    f"{label}: frame {frame} channel {'LR'[channel]}, got {actual:.9g}, "
                    f"expected {expected:.9g} (error {error:.3g}, limit {tolerance:.3g})")
            maximum = max(maximum, error)
    print(f"{label}: {len(pcm)} frames, max sample error {maximum:.3g}")
    if case == 5:
        for channel, limit in enumerate((1.5e-4, 1.0e-4)):
            jump = max(abs(a[channel] - b[channel]) for a, b in zip(pcm, pcm[1:]))
            require(jump <= limit, f"{label}: channel {'LR'[channel]} jump {jump:.9g} > {limit:.9g}")
            print(f"{label}: channel {'LR'[channel]} max adjacent jump {jump:.9g}")


def require_count(receipt, key, expected, label):
    value = receipt.get(key)
    require(type(value) is int and value == expected, f"{label}: {key}={value!r}, expected {expected}")


def check_stream(pcm, receipt):
    require_count(receipt, "cached_bytes", 0, "MX-06")
    require_count(receipt, "underrun_count", 0, "MX-06")
    for channel in range(2):
        w1 = math.sqrt(math.fsum(s[channel] ** 2 for s in pcm[9_600:57_600]) / 48_000)
        w2 = math.sqrt(math.fsum(s[channel] ** 2 for s in pcm[67_200:115_200]) / 48_000)
        name = f"MX-06 channel {'LR'[channel]}"
        require(0.185 <= w1 <= 0.215, f"{name}: W1 RMS {w1:.6f} outside [0.185, 0.215]")
        require(0.0475 <= w2 <= 0.0775, f"{name}: W2 RMS {w2:.6f} outside [0.0475, 0.0775]")
        ratio = w2 / w1
        require(abs(ratio - 0.3125) <= 0.010, f"{name}: W2/W1 {ratio:.6f} outside 0.3125 +/- 0.010")
        print(f"{name}: W1 {w1:.6f}, W2 {w2:.6f}, ratio {ratio:.6f}")
    print("MX-06: cached_bytes=0, underrun_count=0")


def check_parity(editor, player, replay, receipt):
    maximum = 0.0
    for frame, (a, b) in enumerate(zip(editor, player, strict=True)):
        for channel in range(2):
            error = abs(a[channel] - b[channel])
            require(error <= PARITY_TOLERANCE,
                    f"MX-07 parity: frame {frame} channel {'LR'[channel]} error {error:.9g} > 1e-6")
            maximum = max(maximum, error)
    hex_samples = tuple(struct.unpack("<I", struct.pack("<f", sample))[0] for sample in replay[0])
    require(hex_samples == (0x3E800000, 0x3EA3D70B), f"MX-07: second Play first sample {replay[0]!r}")
    require(receipt.get("scene_dirty") is False, "MX-07: expected scene_dirty=false")
    require(receipt.get("stream_write_opened") is True and receipt.get("stream_deleted") is True,
            "MX-07: expected successful stream write-open and delete after Stop")
    before = receipt.get("audio_mixer_sha256_before")
    after = receipt.get("audio_mixer_sha256_after")
    require(isinstance(before, str) and re.fullmatch(r"[0-9a-fA-F]{64}", before)
            and isinstance(after, str) and before.lower() == after.lower(), "MX-07: mixer SHA-256 changed or missing")
    print(f"MX-07: {len(editor)} Editor/Player frames, max parity error {maximum:.3g}, second Play restored")


def verify(editor_dir, player_file):
    receipt = json.loads((editor_dir / "receipt.json").read_text(encoding="utf-8-sig"))
    require(isinstance(receipt, dict), "receipt.json: expected an object")
    sections = {}
    for case in ("mx03", "mx06", "mx07"):
        section = receipt.get(case)
        require(isinstance(section, dict), f"receipt.json: missing object {case}")
        sections[case] = section
    for case, frames in FRAME_COUNTS.items():
        filename = f"mx{case:02}.wav"
        label = f"MX-{case:02}"
        pcm = read_float_wav(editor_dir / filename, frames)
        if case == 6:
            check_stream(pcm, sections["mx06"])
            continue
        check_wav(pcm, case, f"{label} Editor")
        if case == 3:
            require_count(sections["mx03"], "missing_group_warn_count", 1, label)
        if case == 7:
            player = read_float_wav(player_file, frames)
            replay = read_float_wav(editor_dir / "mx07-replay.wav", 800)
            check_wav(player, case, f"{label} Player")
            check_parity(pcm, player, replay, sections["mx07"])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--editor", required=True, type=Path, help="directory containing MX-01 through MX-08 WAVs and receipt.json")
    parser.add_argument("--player", required=True, type=Path, help="packaged Player MX-07 WAV")
    args = parser.parse_args()
    try:
        verify(args.editor, args.player)
    except (OSError, ValueError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    print("PASS: MX-01 through MX-08")
    return 0


if __name__ == "__main__":
    sys.exit(main())

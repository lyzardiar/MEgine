"""Exercise the audio mixer verifier with synthetic captures and injected faults."""

from copy import deepcopy
import json
import math
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest


VERIFIER = Path(__file__).with_name("verify-audio-mixer-snapshots.py")
ARTIFACTS = VERIFIER.resolve().parents[1] / "tmp/docs-artifacts/task_2df913a3"


def wav(pcm):
    payload = b"".join(struct.pack("<ff", *frame) for frame in pcm)
    return struct.pack("<4sI4s4sIHHIIHH4sI", b"RIFF", 36 + len(payload), b"WAVE", b"fmt ",
                       16, 3, 2, 48_000, 384_000, 8, 32, b"data", len(payload)) + payload


def render_transition(frames, interrupt=False):
    initial = (1.0, 1.0, 0.5, 0.8)
    combat = (1.0, 1.0, 1.0, 0.25)
    pause = (0.5, 0.0, 1.0, 0.50)
    for frame in range(frames):
        if interrupt and frame >= 2_400:
            start, end, alpha = (1.0, 1.0, 0.75, 0.525), pause, min((frame - 2_400) / 4_800, 1.0)
        else:
            start, end, alpha = initial, combat, min(frame / 4_800, 1.0)
        master, sfx, weapons, music = (a * (1 - alpha) + b * alpha for a, b in zip(start, end))
        yield 0.50 * weapons * sfx * master, 0.40 * music * master


def render_stream(final_gain=0.25):
    for frame in range(115_200):
        phase = frame * math.tau / 48_000
        gain = 0.80 if frame < 60_000 else final_gain
        yield tuple(gain * sum(level * fn(freq * phase) for freq, level in ((200, .25), (300, .20), (500, .15)))
                    for fn in (math.sin, math.cos))


class VerifierTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # 0x3ea3d70b is the result of f32(0.40) * f32(0.80) rounded to f32.
        default = (0.25, struct.unpack("<f", struct.pack("<I", 0x3EA3D70B))[0])
        quiet = (0.0, 0.0)
        cls.captures = {
            "mx01.wav": wav([default] * 800 + [(0.1, 0.16)] * 800 + [(0.25, 0.16)] * 800),
            "mx02.wav": wav([default] * 800 + [(0.0, default[1])] * 800 + [quiet] * 800
                            + [(0.0, default[1])] * 800 + [default] * 800),
            "mx03.wav": wav([(0.1, 0.2)] * 800 + [(0.25, 0.0)] * 800),
            "mx04.wav": wav(render_transition(5_600)),
            "mx05.wav": wav(render_transition(8_000, interrupt=True)),
            "mx06.wav": wav(render_stream()),
            "mx07.wav": wav([default] * 9_600),
            "mx07-replay.wav": wav([default] * 800),
            "mx08.wav": wav([default] * 800 + [(0.5, 0.1)] * 800 + [(0.0, 0.1)] * 800),
        }
        cls.receipt = {
            "mx03": {"missing_group_warn_count": 1},
            "mx06": {"cached_bytes": 0, "underrun_count": 0},
            "mx07": {"scene_dirty": False, "stream_write_opened": True, "stream_deleted": True,
                     "audio_mixer_sha256_before": "a" * 64, "audio_mixer_sha256_after": "a" * 64},
        }

    def setUp(self):
        ARTIFACTS.mkdir(parents=True, exist_ok=True)
        scratch = tempfile.TemporaryDirectory(dir=ARTIFACTS)
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.player = self.root / "player.wav"
        self.player.write_bytes(self.captures["mx07.wav"])
        for name, content in self.captures.items():
            (self.root / name).write_bytes(content)
        self.write_receipt(self.receipt)

    def write_receipt(self, receipt):
        (self.root / "receipt.json").write_text(json.dumps(receipt), encoding="utf-8")

    def run_verifier(self, code, message):
        result = subprocess.run([sys.executable, VERIFIER, "--editor", self.root, "--player", self.player],
                                text=True, capture_output=True, encoding="utf-8",
                                env={**os.environ, "PYTHONIOENCODING": "utf-8"})
        self.assertEqual(result.returncode, code, result.stdout + result.stderr)
        self.assertIn(message, result.stdout + result.stderr)

    def replace_frame(self, path, frame, sample):
        content = bytearray(path.read_bytes())
        struct.pack_into("<ff", content, 44 + frame * 8, *sample)
        path.write_bytes(content)

    def test_correct_capture(self):
        self.run_verifier(0, "PASS: MX-01")

    def test_wrong_frame_count(self):
        payload = self.captures["mx01.wav"][44:-8]
        pcm = struct.iter_unpack("<ff", payload)
        (self.root / "mx01.wav").write_bytes(wav(pcm))
        self.run_verifier(1, "expected 2400 frames")

    def test_one_frame_late(self):
        self.replace_frame(self.root / "mx08.wav", 800, (0.25, 0.32))
        self.run_verifier(1, "MX-08 Editor: frame 800")

    def test_swapped_channels(self):
        self.replace_frame(self.root / "mx01.wav", 0, (0.32, 0.25))
        self.run_verifier(1, "MX-01 Editor: frame 0 channel L")

    def test_wrong_channel_count(self):
        path = self.root / "mx01.wav"
        content = bytearray(path.read_bytes())
        struct.pack_into("<H", content, 22, 1)
        path.write_bytes(content)
        self.run_verifier(1, "expected 48 kHz stereo IEEE Float32")

    def test_nonfinite_sample(self):
        self.replace_frame(self.root / "mx01.wav", 17, (float("nan"), 0.32))
        self.run_verifier(1, "non-finite PCM at frame 17")

    def test_wav_sample_out_of_tolerance(self):
        self.replace_frame(self.root / "mx04.wav", 1_200, (0.31252, 0.265))
        self.run_verifier(1, "MX-04 Editor: frame 1200")

    def test_parity_out_of_tolerance(self):
        self.replace_frame(self.player, 50, (0.250002, 0.32))
        self.run_verifier(1, "MX-07 parity: frame 50")

    def test_stream_ratio_out_of_tolerance(self):
        (self.root / "mx06.wav").write_bytes(wav(render_stream(final_gain=0.27)))
        self.run_verifier(1, "W2/W1")

    def test_nonzero_stream_counters(self):
        for key in ("cached_bytes", "underrun_count"):
            with self.subTest(counter=key):
                receipt = deepcopy(self.receipt)
                receipt["mx06"][key] = 1
                self.write_receipt(receipt)
                self.run_verifier(1, f"{key}=1")

    def test_second_play_must_restore_first_sample(self):
        self.replace_frame(self.root / "mx07-replay.wav", 0, (0.0, 0.1))
        self.run_verifier(1, "second Play first sample")


if __name__ == "__main__":
    unittest.main()

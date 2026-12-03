"""Fast fixture and receipt checks for the dual-host acceptance driver."""

from contextlib import redirect_stderr, redirect_stdout
import copy
import io
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image

DRIVER = Path(__file__).with_name("verify-canvas-rect-mask-softness.py")
VERIFY = runpy.run_path(str(DRIVER))


def write(path, data):
    path.write_text(json.dumps(data), encoding="utf-8")


class VerificationTest(unittest.TestCase):
    def setUp(self):
        parent = VERIFY["ROOT"] / VERIFY["OUTPUT"]
        parent.mkdir(parents=True, exist_ok=True)
        temporary = tempfile.TemporaryDirectory(prefix="driver-test-", dir=parent)
        self.addCleanup(temporary.cleanup)
        self.out = Path(temporary.name)
        self.fixture = self.out / "softness-fixtures"
        self.fixture.mkdir()
        self.baseline = self.out / "softness-baseline"
        self.baseline.mkdir()
        self.frames = {}
        self.history = {"schema_version": 1, "commit": VERIFY["PRE_FEATURE"], "hosts": {}}
        for host in VERIFY["HOSTS"]:
            (self.out / f"{host}.exe").write_bytes(host.encode())
            self.history["hosts"][host] = {"binary_sha256": {"editor": "e", "player": "a"}[host] * 64, "frames": {}}
        for frame_id, truth in VERIFY["matrix"]().items():
            scene = self.fixture / f"{frame_id}.scene"
            archive = truth["archive"]
            scene.write_bytes(b"MSCENE44" if archive and archive["format"] == "binary" else b"(scene: \"mock\")")
            replay = self.fixture / f"{frame_id}.ron"
            replay.write_text("[]", encoding="utf-8")
            samples = []
            for point, (color, weight) in (truth["samples"] or VERIFY["HARD"]).items():
                sample = dict(xy=list(point), rgba=[color] * 3 + [255], coverage=weight)
                if point in (truth["template"] or {}):
                    sample["template"] = truth["template"][point]
                samples.append(sample)
            frame = dict(id=frame_id, project=".", scene=scene.name, replay=replay.name, inputs=[],
                         samples=samples, clips=truth["clips"] or [VERIFY["clip"]([0, 0])],
                         projection=dict(mode=truth["mode"], canvas_points=[
                             VERIFY["projected_point"](sample["xy"], truth["size"], truth["mode"]) for sample in samples]),
                         **{name: truth[name] for name in ("case", "size", "events", "counts")})
            for name in ("archive", "baseline", "scroll"):
                if truth[name] is not None:
                    frame[name] = truth[name]
            self.frames[frame_id] = frame
            if truth["baseline"]:
                for host in VERIFY["HOSTS"]:
                    png = self.baseline / f"{host}-{frame_id}.png"
                    self.image(frame).save(png, compress_level=1)
                    self.history["hosts"][host]["frames"][truth["baseline"]] = {
                        "png": png.name, "sha256": VERIFY["digest"](png), "command": [f"old-{host}", "--headless-capture"],
                        "exit_code": 0, "inputs_sha256": {p.name: VERIFY["digest"](p) for p in (scene, replay)},
                    }

    @staticmethod
    def image(frame):
        image = Image.new("RGBA", frame["size"], (0, 0, 0, 255))
        for sample in frame["samples"]:
            image.putpixel(tuple(sample["xy"]), tuple(sample["rgba"]))
        return image

    def emit(self, host, frame_id, folder):
        if (host, frame_id) == self.missing:
            return
        folder.mkdir(parents=True, exist_ok=True)
        frame = copy.deepcopy(self.frames[frame_id])
        for key in ("project", "scene", "replay", "inputs", "case", "baseline"):
            frame.pop(key, None)
        frame.update(host=host, png="frame.png")
        if self.mutate and (host, frame_id) == self.mutate[:2]:
            self.mutate[2](frame)
        self.image(frame).save(folder / frame["png"])
        if frame_id.startswith("template-"):
            frame["template_planes"] = {key: f"{key}.png" for key in ("stencil", "cpu")}
            for key, name in frame["template_planes"].items():
                plane = Image.new("RGBA", frame["size"], (0, 0, 0, 255))
                plane.putpixel((44, 56), (255, 255, 255, 255))
                if self.plane_fault == (host, frame_id, key):
                    plane.putpixel((44, 60), (255, 255, 255, 255))
                plane.save(folder / name)
        write(folder / "frame.json", frame)

    def verify(self, *, mutate=None, missing=None, plane_fault=None, host_exit=None):
        self.missing, self.mutate, self.plane_fault = missing, mutate, plane_fault
        write(self.fixture / "manifest.json", {"schema_version": 1, "frames": list(self.frames.values())})
        write(self.baseline / "baseline.json", self.history)
        real_run = subprocess.run

        def run(argv, **kwargs):
            if argv[0].endswith("editor.exe"):
                self.assertEqual(argv[1:3], ["--nographics", "--verify-canvas-rect-mask-softness"])
                if host_exit is None:
                    for frame_id in self.frames:
                        self.emit("editor", frame_id, Path(argv[-1]) / frame_id)
                return subprocess.CompletedProcess(argv, host_exit or 0)
            if argv[0].endswith("player.exe"):
                self.assertIn("--headless-capture", argv)
                self.assertIn("--canvas-event-script", argv)
                folder = Path(argv[-1]).parent
                self.emit("player", folder.name, folder)
                return subprocess.CompletedProcess(argv, 0)
            return real_run(argv, **kwargs)

        argv = [str(DRIVER), "--editor", str(self.out / "editor.exe"), "--player", str(self.out / "player.exe"),
                "--output", str(self.out), "--manifest", str(self.fixture / "manifest.json")]
        with patch.object(sys, "argv", argv), patch.object(subprocess, "run", run):
            with redirect_stdout(io.StringIO()) as output, redirect_stderr(io.StringIO()):
                code = VERIFY["main"]()
        path = Path(output.getvalue().strip().split(" report=", 1)[1])
        report = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(report["exit_code"], code)
        return code, report

    def assert_failure(self, expected, **kwargs):
        code, report = self.verify(**kwargs)
        self.assertEqual(1, code)
        self.assertTrue(any(expected in item["error"] for item in report["failures"]), report["failures"])
        self.assertTrue(all(item["retry"][-1] == report["candidate_commit"] for item in report["failures"]))
        return report

    def test_both_hosts_accept_one_lsb_and_exact_decoded_history(self):
        code, report = self.verify(mutate=("player", "overlay-x", lambda frame: frame["samples"][0]["rgba"].__setitem__(0, 189)))
        self.assertEqual(0, code, report["failures"])
        for host in report["hosts"].values():
            self.assertEqual(set(self.frames), set(host["frames"]))
            self.assertEqual(0, host["frames"]["zero"]["historical"]["max_channel_delta"])

    def test_native_held_replay_gates_events_and_cancellation(self):
        fixture = VERIFY["read_json"](VERIFY["FIXTURE_MANIFEST"])
        case = next(case for case in fixture["cases"] if case["id"] == "held-softness")
        steps = [
            {"kind": "press", "xy": [44.5, 56.5], "target": "child"},
            {"kind": "edit", "xy": [44.5, 56.5], "target": "mask", "previous_softness": [0, 0], "softness": [9, 0]},
            {"kind": "release", "xy": [44.5, 56.5], "target": "child"},
        ]
        events, counts = [], dict(VERIFY["COUNTERS"])
        for index, step in enumerate(case["frames"]):
            clicks = ["Child"] if index == 3 else []
            row = dict(events=steps[:index], click_targets=clicks, counts=dict(VERIFY["COUNTERS"], child_clicks=len(clicks)))
            VERIFY["native_input"](row, step, events, counts, [0, 0], f"held F{index}")
        row["counts"]["cancels"] = 1
        with self.assertRaisesRegex(ValueError, "cancels"):
            VERIFY["native_input"](row, {"click_targets": ["Child"]}, events,
                                   dict(VERIFY["COUNTERS"]), None, "held Cancel")
            self.assertEqual(0, host["template_max_channel_delta"])

    def test_missing_receipt(self):
        self.assert_failure("frame.json", missing=("editor", "camera-xy"))

    def test_duplicate_receipt_sample(self):
        self.assert_failure("duplicate (44, 56)", mutate=("player", "overlay-x",
                            lambda frame: frame["samples"].append(frame["samples"][0])))

    def test_gradient_channel_over_tolerance(self):
        self.assert_failure("RGBA [190", mutate=("player", "overlay-x",
                            lambda frame: frame["samples"][0]["rgba"].__setitem__(0, 190)))

    def test_template_plane_hole(self):
        self.assert_failure("stencil at (44, 60)", plane_fault=("editor", "template-soft", "stencil"))

    def test_extra_cancel(self):
        self.assert_failure("counts.cancels", mutate=("editor", "held-edit",
                            lambda frame: frame["counts"].update(cancels=1)))

    def test_wrong_wheel_count(self):
        self.assert_failure("counts.wheels", mutate=("player", "scroll-after",
                            lambda frame: frame["counts"].update(wheels=0)))

    def test_wrong_projection(self):
        self.assert_failure("projection.canvas_points", mutate=("editor", "world-perspective",
                            lambda frame: frame["projection"]["canvas_points"][0].__setitem__(0, 3.5)))

    def test_wrong_clip_chain(self):
        self.assert_failure("clips: wrong list length", mutate=("player", "four-levels",
                            lambda frame: frame["clips"].pop()))

    def test_historical_difference_in_unsampled_alpha(self):
        old = self.history["hosts"]["player"]["frames"]["zero-rotated"]
        path = self.baseline / old["png"]
        image = VERIFY["rgba_frame"](path, [320, 180])
        image.putpixel((0, 0), (0, 0, 0, 254))
        image.save(path)
        old["sha256"] = VERIFY["digest"](path)
        report = self.assert_failure("historical max RGBA channel delta 1")
        self.assertEqual(1, report["hosts"]["player"]["frames"]["zero-rotated"]["historical"]["max_channel_delta"])

    def test_wrong_old_archive_value(self):
        self.assert_failure("archive.authored_softness", mutate=("player", "legacy-binary-nonzero",
                            lambda frame: frame["archive"].update(authored_softness=[0, 0])))

    def test_missing_required_fixture_frame(self):
        del self.frames["four-levels"]
        self.assert_failure("missing ['four-levels']")

    def test_host_exit_retained(self):
        report = self.assert_failure("host exited 7", host_exit=7)
        self.assertEqual(7, report["failures"][0]["host_exit_code"])
        self.assertEqual(len(self.frames), len(report["hosts"]["player"]["frames"]))


if __name__ == "__main__":
    unittest.main()

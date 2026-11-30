"""Run the fixed Canvas standard-controls acceptance on a pair of integrated binaries.

Player reports CanvasTrace.step as usual and adds one line per replay input frame:
    Canvas standard state: {"frame":0,"sliders":[...],"toggles":[...],
                            "dropdowns":[...],"captions":[...],"popup":null}
The popup list is [owner_index, "Below"|"Above", visible_count, highlight, logical_scroll].
Group order is the fixed scene preorder, including disabled controls. A null highlight means
none. The Player publishes one input observation for each frame with axis/button edges:
    Canvas standard input: {"frame":58,"wheel":[0,0],"east":false,"escape":false}
The input observation reports the filtered game-visible snapshot before simulation clears it.
The Editor Game host keeps the same ordered Canvas event lines in its console. The verifier
reads CanvasRuntime::open_dropdown() for the production OpenDropdownState.
"""

import argparse
from decimal import Decimal
import hashlib
import json
import math
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/canvas-standard-controls")
SCENE = PACK / "scenes/Main.mscene.ron"
FIXTURE = ROOT / PACK / "repros"
PROOF = ROOT / "tmp/docs-artifacts/testing-batches/canvas-standard-controls"
SIZES = (("720p", 1280, 720), ("540p", 960, 540))
PREFIX = ("Canvas slider: ", "Canvas toggle: ", "Canvas dropdown: ", "Canvas click: ", "Canvas popup: ")
STATE_PREFIX = "Canvas standard state: "
INPUT_PREFIX = "Canvas standard input: "
QUOTED = r'"(?:\\.|[^"\\])*"'
STEP = re.compile(rf"Canvas step: index=(\d+) entity=(None|{QUOTED}) mode=\w+ size=(\d+)x(\d+) bounds=(.*?) clicks=(\d+) .*")
TEXT = re.compile(rf"Canvas text: step=(\d+) entity=({QUOTED}) text=({QUOTED})")
EVENT = re.compile(r"[A-Za-z]+\([^()]*\)")
ECHOES = ("Volume_Echo", "Degenerate_Echo", "Mix_Echo", "Quality_Echo", "Mute_Echo", "Weapon_Echo", "Under_Echo", "Res_Echo")
RECTS = {
    "Volume_Slider": (80, 100, 380, 132), "Degenerate_Slider": (80, 180, 380, 212),
    "VerticalMix_Slider": (420, 100, 452, 300), "Toggle_High": (80, 428, 300, 460),
    "Mute_Toggle": (80, 496, 300, 528), "Masked_Dropdown": (600, 104, 860, 144),
    "Under_Popup_Btn": (600, 180, 960, 260), "Empty_Dropdown": (80, 560, 340, 600),
    "BottomOverflow_Dropdown": (600, 640, 860, 680),
}
CLOSE = "state=Closed visible_items=0 scroll=0.0"
EXPECTED_RESIZE = [
    'Canvas popup: entity="Masked_Dropdown" state=Open(Below) visible_items=4 scroll=0.0',
    'Canvas dropdown: entity="Masked_Dropdown" value=1 text="Bow" count=1',
    f'Canvas popup: entity="Masked_Dropdown" {CLOSE}',
    'Canvas popup: entity="Masked_Dropdown" state=Open(Below) visible_items=4 scroll=0.0',
    f'Canvas popup: entity="Masked_Dropdown" {CLOSE}',
    'Canvas click: button="Under_Popup_Btn" count=1',
]


def check(got, expected, where):
    if got != expected:
        raise ValueError(f"{where}: expected {expected!r}, got {got!r}")


def check_lines(got, expected, where):
    check(len(got), len(expected), f"{where} line count")
    for index, (line, want) in enumerate(zip(got, expected, strict=True), 1):
        check(line, want, f"{where} line {index}")


def load_truth():
    rows = json.loads((FIXTURE / "steps-truth.json").read_text(encoding="utf-8"))
    logs = (FIXTURE / "events-truth.txt").read_text(encoding="utf-8").splitlines()
    check(len(logs), 29, "fixed event line count")
    check([row["step"] for row in rows], list(range(34)), "fixed logical steps")
    check(rows[-1]["counts"], [8, 4, 2, 1], "fixed final callbacks")
    check(rows[-1]["log_end"], len(logs), "last log boundary")
    counted = [0, 0, 0, 0]
    prior = 0
    for row in rows:
        end = row["log_end"]
        if end < prior:
            raise ValueError(f"step {row['step']} log boundary decreased")
        for line in logs[prior:end]:
            kind = next(i for i, prefix in enumerate(PREFIX) if line.startswith(prefix))
            if kind < 4:
                counted[kind] += 1
        check(counted, row["counts"], f"step {row['step']} accumulated callbacks")
        prior = end
    return rows, logs


def input_steps(path):
    result = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if match := re.fullmatch(r"\s*(.*), // step (\d+)", line):
            result.append(EVENT.findall(match[1]))
            check(", ".join(result[-1]), match[1], f"{path.name} event syntax")
            check(int(match[2]), len(result), f"{path.name} step ordering")
    return result


def static_checks(rows):
    wide, small = (input_steps(FIXTURE / f"events-{label}.ron") for label, _, _ in SIZES)
    check([len(wide), len(small)], [33, 33], "fixture step counts")
    frame = 0
    for row, w_step, s_step in zip(rows[1:], wide, small, strict=True):
        check(len(s_step), len(w_step), f"step {row['step']} frame count")
        frame += len(w_step)
        check(frame, row["frame"], f"step {row['step']} frame boundary")
        for left, right in zip(w_step, s_step, strict=True):
            a, b = left.split("(", 1)
            c, d = right.split("(", 1)
            check(c, a, f"step {row['step']} input type")
            if a in {"Press", "Release", "Move", "Wheel"}:
                x, y, *rest = b[:-1].split(", ")
                sx, sy, *srest = d[:-1].split(", ")
                check([Decimal(sx), Decimal(sy)], [Decimal(x) * Decimal(".75"), Decimal(y) * Decimal(".75")], f"step {row['step']} 0.75 scaling")
                check(srest, rest, f"step {row['step']} wheel deltas")
            else:
                check(d, b, f"step {row['step']} non-coordinate input")
    assets = [SCENE, *(path.relative_to(ROOT) for path in FIXTURE.iterdir() if not path.name.endswith(".meta"))]
    guids = set()
    for asset in assets:
        sidecar = Path(f"{asset}.meta")
        data = (ROOT / sidecar).read_text(encoding="utf-8")
        match = re.search(r"guid: \(\(([\d, ]+)\)\)", data)
        guid = bytes(int(value) for value in match[1].split(","))
        if len(guid) != 16 or not any(guid) or guid in guids:
            raise ValueError(f"{sidecar} invalid, empty or duplicate GUID")
        guids.add(guid)
        importer = "Scene" if asset == SCENE else "Raw"
        if f"importer: {importer}," not in data:
            raise ValueError(f"{sidecar} importer must be {importer}")
        subprocess.run(["git", "ls-files", "--error-unmatch", "--", asset, sidecar], cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    print(f"Fixture: 33 steps, {frame} input frames at both sizes, 29 log lines, {len(guids)} tracked sidecar pairs")
    return wide, small


class Candidate:
    def __init__(self, output):
        self.output = output
        self.calls = []

    def run(self, label, command):
        log = self.output / f"{label}.log"
        with log.open("wb") as capture:
            result = subprocess.run(list(map(str, command)), cwd=ROOT, stdout=capture, stderr=subprocess.STDOUT, check=False)
        self.calls.append({"job": label, "exit_code": result.returncode, "log": str(log.relative_to(ROOT))})
        (self.output / "exit-codes.json").write_text(json.dumps(self.calls, indent=2) + "\n", encoding="utf-8")
        if result.returncode:
            raise ValueError(f"{label} exit {result.returncode}; {log.relative_to(ROOT)}")
        return log.read_text(encoding="utf-8", errors="replace").splitlines()


def events(lines):
    return [line for line in lines if line.startswith(PREFIX)]


def trace(lines):
    frames, states, inputs, event_lines = [], {}, {}, []
    for line in lines:
        if line.startswith(PREFIX):
            event_lines.append(line)
        elif match := STEP.fullmatch(line):
            index, focus, width, height, rect, clicks = match.groups()
            check(int(index), len(frames), "Player shared trace frame")
            frames.append({"focus": None if focus == "None" else json.loads(focus),
                           "size": (int(width), int(height)), "rect": None if rect == "None" else json.loads(rect[5:-1]),
                           "clicks": int(clicks), "texts": {}, "log_end": len(event_lines)})
        elif match := TEXT.fullmatch(line):
            frames[int(match[1])]["texts"][json.loads(match[2])] = json.loads(match[3])
        elif line.startswith((STATE_PREFIX, INPUT_PREFIX)):
            prefix, target = (STATE_PREFIX, states) if line.startswith(STATE_PREFIX) else (INPUT_PREFIX, inputs)
            state = json.loads(line.removeprefix(prefix))
            index = state.pop("frame")
            if index in target:
                raise ValueError(f"duplicate {prefix.strip()} at frame {index}")
            target[index] = state
    if any(line.startswith("Canvas navigation cancel:") for line in lines):
        raise ValueError("Player forwarded popup cancel to the outer navigation host")
    return frames, states, inputs, event_lines


def verify_player(lines, rows, expected, label, width, height):
    frames, states, inputs, actual = trace(lines)
    check(len(frames), rows[-1]["frame"] + 1, f"Player {label} native frame count")
    echoes = {}
    previous_frame = -1
    for row in rows:
        step, end = row["step"], row["frame"]
        where = f"Player {label} step {step} frame {end}"
        for index in range(previous_frame + 1, end + 1):
            echoes.update(frames[index]["texts"])
        previous_frame = end
        observed = frames[end]
        for key in ("focus", "log_end"):
            check(observed[key], row[key], f"{where} {key}")
        check(observed["size"], (width, height), f"{where} viewport")
        check(observed["clicks"], row["counts"][3], f"{where} button callback count")
        check([echoes.get(name) for name in ECHOES], row["echoes"], f"{where} echoes")
        if geometry := RECTS.get(row["focus"]):
            expected_rect = [coord * width / 1280 for coord in geometry]
            if observed["rect"] is None or any(abs(a - b) > 0.01 for a, b in zip(observed["rect"], expected_rect, strict=True)):
                raise ValueError(f"{where} focused rect: expected {expected_rect}, got {observed['rect']}")
        state = states.get(end)
        if state is None:
            raise ValueError(f"{where} missing {STATE_PREFIX.strip()} from CanvasTrace")
        for key in ("sliders", "toggles", "dropdowns", "captions", "popup"):
            check(state.get(key), row[key], f"{where} {key}")
        if any(not math.isfinite(x) or (x == 0 and math.copysign(1, x) < 0) for x in state["sliders"]):
            raise ValueError(f"{where} non-canonical slider value")
        check_lines(actual[:row["log_end"]], expected[:row["log_end"]], f"{where} ordered stdout")
        if step in (28, 29, 30):
            edge = end - 1 if row["cancel"] else end
            filtered = inputs.get(edge)
            if filtered is None:
                raise ValueError(f"{where} missing filtered Game input at frame {edge}")
            check(filtered["wheel"], [0, 0], f"{where} modal wheel consumption")
            check(filtered["east"], False, f"{where} modal East consumption")
            check(filtered["escape"], False, f"{where} modal Escape consumption")
    check_lines(actual, expected, f"Player {label} exact log")
    return actual


def prefix_script(path, steps, end):
    tokens = [event for group in steps[:end] for event in group]
    path.write_text("[\n    " + ",\n    ".join(tokens) + ",\n]\n", encoding="utf-8")


def verify_pixels(output, label, width, height):
    from PIL import Image

    def sample(path, x, y):
        with Image.open(output / path) as source:
            check(source.size, (width, height), path)
            return source.convert("RGB").getpixel((x * width // 1280, y * height // 720))

    for closed, opened, inside, outside in (
        (16, 17, ((820, 160), (820, 220), (820, 270)), ((910, 220), (820, 286))),
        (26, 27, ((820, 512), (820, 575), (820, 626)), ((870, 580), (820, 688))),
    ):
        for point in inside + outside:
            open_pixels = []
            for host in ("editor", "player"):
                before = sample(f"{host}-{label}-step{closed}.png", *point)
                after = sample(f"{host}-{label}-step{opened}.png", *point)
                if point in inside:
                    if sum(abs(a - b) for a, b in zip(before, after)) < 12 or not after[0] < after[1] < after[2]:
                        raise ValueError(f"{host} {label} step {opened} popup pixel {point}: {before} -> {after}")
                else:
                    check(after, before, f"{host} {label} step {opened} outside popup {point}")
                open_pixels.append(after)
            if max(abs(a - b) for a, b in zip(*open_pixels)) > 8:
                raise ValueError(f"Editor/Player {label} step {opened} pixel {point}: {open_pixels}")


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify_candidate(args, rows, expected, steps):
    PROOF.mkdir(parents=True, exist_ok=True)
    candidate = Candidate(PROOF)
    editor, player = args.editor.resolve(strict=True), args.player.resolve(strict=True)
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    (PROOF / "candidate.json").write_text(json.dumps({
        "commit": revision, "editor": {"file": str(editor), "sha256": digest(editor)},
        "player": {"file": str(player), "sha256": digest(player)}, "scene_sha256": digest(ROOT / SCENE),
    }, indent=2) + "\n", encoding="utf-8")
    editor_output = PROOF / "editor"
    lines = candidate.run("editor-verify", [editor, "--nographics", "--verify-canvas-standard-controls", editor_output])
    check(sum(line.startswith("Canvas standard Editor group ") and line.endswith(" PASS") for line in lines), 6, "Editor groups")
    check(digest(editor_output / "project" / SCENE), digest(ROOT / SCENE), "Player copied scene bytes")
    for (label, width, height), logical_steps in zip(SIZES, steps, strict=True):
        actual = json.loads((editor_output / f"editor-{label}-steps.json").read_text(encoding="utf-8"))
        check(len(actual), len(rows), f"Editor {label} receipt count")
        for observed, row in zip(actual, rows, strict=True):
            for field, value in row.items():
                check(observed[field], value, f"Editor {label} step {row['step']} {field}")
        check_lines((editor_output / f"editor-{label}-events.txt").read_text(encoding="utf-8").splitlines(), expected, f"Editor {label} exact log")
        command = [player, "--project", editor_output / "project", "--scene", SCENE, "--width", width, "--height", height]

        def render(name, *extra):
            return candidate.run(name, [*command, *extra, "--headless-capture", editor_output / f"{name}.png"])

        check(events(render(f"player-{label}-initial", "--frames", "0")), [], f"Player {label} silent initialization")
        lines = render(f"player-{label}-final", "--canvas-event-script", FIXTURE / f"events-{label}.ron")
        verify_player(lines, rows, expected, label, width, height)
        for step in (16, 17, 26, 27):
            partial = PROOF / f"events-{label}-prefix-{step}.ron"
            prefix_script(partial, logical_steps, step)
            render(f"player-{label}-step{step}", "--canvas-event-script", partial)
        verify_pixels(editor_output, label, width, height)
        print(f"Editor + Player {label}: 33 steps each, 29 exact lines, 2 popup pixel checkpoints")

    resize = candidate.run("player-resize", [player, "--project", editor_output / "project", "--scene", SCENE,
        "--width", 1280, "--height", 720, "--canvas-event-script", FIXTURE / "events-resize.ron",
        "--headless-capture", PROOF / "player-resize-540p.png"])
    check_lines(events(resize), EXPECTED_RESIZE, "Player E09 resize and restored click")
    frames, states, _, _ = trace(resize)
    check(frames[3]["size"], (960, 540), "Player E09 nonzero viewport")
    check(frames[3]["rect"], [450, 78, 645, 108], "Player E09 exact host reprojection")
    check(states[3]["popup"], [0, "Below", 4, 0, 0], "Player E09 nonzero popup")
    check(frames[8]["size"], (0, 0), "Player E09 zero viewport")
    check(states[8]["popup"], None, "Player E09 zero popup")
    check(frames[-1]["size"], (960, 540), "Player E09 restored viewport")
    check(frames[-1]["clicks"], 1, "Player E09 restored click")
    (PROOF / "pending-desktop.txt").write_text(
        "Physical XInput / DualSense hot-plug and center drift\n"
        "Alt+Tab and cross-DPI drag with popup and pointer capture\n"
        "Native Windows Typematic repeat\n"
        "Windowed Editor Game focus across panels and shortcut isolation\n",
        encoding="utf-8",
    )
    print(f"PASS: four 33-step host/size runs, 6 Editor groups, E09 Player resize, {len(candidate.calls)} exit codes")


def main():
    default = ROOT / "target" / "release"
    extension = ".exe" if sys.platform == "win32" else ""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--static", action="store_true", help="check fixed inputs, linked logs, sidecars and scale only")
    parser.add_argument("--editor", type=Path, default=default / f"me-editor{extension}")
    parser.add_argument("--player", type=Path, default=default / f"me-player{extension}")
    args = parser.parse_args()
    rows, logs = load_truth()
    steps = static_checks(rows)
    if not args.static:
        verify_candidate(args, rows, logs, steps)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, KeyError, IndexError, TypeError, subprocess.CalledProcessError) as error:
        print(f"Canvas standard controls FAIL: {error}", file=sys.stderr)
        raise SystemExit(1)

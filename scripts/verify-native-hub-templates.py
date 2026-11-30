#!/usr/bin/env python3
"""Verify a fixed me-cli/me-hub/me-editor/me-player candidate (see --help)."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
from collections import Counter


ROOT = Path(__file__).resolve().parents[1]
ARTIFACTS = ROOT / "tmp/docs-artifacts/testing-batches/native-hub-extra-templates"
STARTUP = "assets/scenes/Main.mscene.ron"
SIDECAR = STARTUP + ".meta"
SCRIPT = "scripts/main.js"
TEMPLATES = {"2d": ("Canvas2D", 12), "pixel-2d": ("Pixel2D", 10), "3d": ("Basic3D", 4), "empty": ("Empty", 1)}
TEXTURES = {
    "2d": ("canvas-2d-mvp", ("bg_checker", "prop_crate", "hero_sentinel", "fg_shield_badge")),
    "pixel-2d": ("pixel-2d-template", ("px_sky_hills", "px_hero_knight", "px_coin_gem", "px_hud_frame")),
}
PIXEL_SAMPLES = (
    ("sky", 160, 20, (23, 28, 46, 255), 1),
    ("above ridge", 14, 126, (23, 28, 46, 255), 1),
    ("ridge", 14, 127, (53, 80, 124, 255), 0),
    ("hill", 14, 128, (30, 45, 74, 255), 0),
    ("plume", 127, 126, (224, 70, 70, 255), 0),
    ("armor", 128, 138, (199, 214, 232, 255), 0),
    ("transparent over hill", 116, 144, (30, 45, 74, 255), 0),
    ("shrine trim", 200, 91, (247, 200, 68, 255), 0),
    ("shrine core", 208, 98, (34, 48, 76, 255), 0),
    ("gem core", 207, 77, (247, 200, 68, 255), 0),
    ("grass", 160, 149, (60, 163, 77, 255), 0),
    ("earth", 10, 154, (122, 75, 50, 255), 0),
)
HUB_UI = {
    "HUB-T05": "PX badge and Pixel 2D details",
    "HUB-T06": "EMP badge, Empty details and absent HubScriptMissing",
    "HUB-T07": "create and open through the wizard",
    "HUB-T08": "path preview, conflict styling and disabled buttons",
    "HUB-T09": "draft retention and recovery controls",
    "HUB-T10": "Create & Open, retained selection, launch diagnostics and Retry Launch",
}
DESKTOP = ("native IFileOpenDialog", "drag and resize", "real DPI", "real IME", "windowed Editor Ready", "windowed Player Ready")
RON_STRING = r'"(?:\\.|[^"\\])*"'
GUID = r"\(\(\s*((?:\d+\s*,\s*){15}\d+\s*,?)\s*\)\)"
SCRIPT_WARNING = re.compile(
    r"HubScriptMissing|ScriptEntryMissing|missing script entry|script (?:warning|fault|error)"
    r"|(?:WARN|ERROR)\s+me_script\b|GameNoCameraWarning|no (?:active |scene )?camera", re.I,
)
LEGACY_CLI = r"""
use std::{env, ffi::OsStr, process::{Command, ExitCode}};
fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args == ["--engine-info"] { println!("{}", env!("FIXTURE_LEGACY_INFO")); return ExitCode::SUCCESS; }
    if let Some(value) = args.windows(2).find(|pair| pair[0] == "--template").map(|pair| pair[1].as_os_str()) {
        if value != OsStr::new("2d") && value != OsStr::new("3d") {
            eprintln!("InvalidArgument: expected 2d or 3d, got {value:?}");
            return ExitCode::from(2);
        }
    }
    let status = Command::new(env::var_os("FIXTURE_CLI").unwrap()).args(args).status().unwrap();
    ExitCode::from(status.code().unwrap_or(1) as u8)
}
"""


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def field(text, name, pattern):
    # Serde flatten serializes Hub failures as maps with quoted keys.
    match = re.search(rf'(?<!\w)(?:"{name}"|{name}):\s*({pattern})', text)
    require(match is not None, f"missing or invalid RON field {name}")
    return match[1]


def string(text, name):
    return json.loads(field(text, name, RON_STRING))


def optional_string(text, name):
    value = field(text, name, rf"None|Some\(\s*{RON_STRING}\s*,?\s*\)")
    return None if value == "None" else json.loads(re.search(RON_STRING, value)[0])


def number(text, name):
    return int(field(text, name, r"\d+"))


def ron(path):
    return path.read_text(encoding="utf-8")


def guid(value):
    return bytes(int(part) for part in value.strip().rstrip(",").split(","))


def normalized(path):
    return os.path.normcase(os.path.normpath(os.fspath(path).removeprefix("\\\\?\\")))


def tree(path):
    files, directories = set(), set()
    for entry in path.rglob("*"):
        require(not entry.is_symlink(), f"unexpected symlink {entry.name}")
        (directories if entry.is_dir() else files).add(entry.relative_to(path).as_posix())
    return files, directories


def sprite_signature(meta):
    sprite = re.search(r"\bsprite:\s*\(", meta)
    meta = meta[sprite.end():] if sprite else ""
    signature = []
    for key, pattern, default in (
        ("pixels_per_unit", r"[\d.]+", "100.0"), ("filter_mode", r"\w+", "Linear"),
        ("srgb", r"\w+", "true"), ("pivot", r"\([^()]+\)", "(0.5,0.5)"),
        ("border", r"\([^()]+\)", "(0.0,0.0,0.0,0.0)"), ("mode", r"\w+", "Single"),
        ("next_slice_id", r"\d+", "1"), ("slices", r"\[[^\]]*\]", "[]"),
    ):
        match = re.search(rf"(?<!\w){key}:\s*({pattern})", meta)
        value = re.sub(r"\s+", "", match[1]) if match else default
        signature.append(re.sub(r",(?=[)\]])", "", value))
    return signature


def bindings(scene):
    return Counter((json.loads(path), guid(value)) for value, path in re.findall(
        rf"sprite_guid:\s*Some\(\s*{GUID}\s*,?\s*\)\s*,\s*sprite_path:\s*({RON_STRING})", scene
    ))


def check_scaffold(project, flag, name, identity):
    variant, entities = TEMPLATES[flag]
    files = {"meproject.ron", STARTUP, SIDECAR}
    dirs = {"assets", "assets/scenes"}
    if flag != "empty":
        files |= {SCRIPT, "scripts/sdk/mengine.d.ts"}
        dirs |= {"scripts", "scripts/sdk", "assets/textures"}
    if flag in ("2d", "3d"):
        dirs.add("assets/models")
    assets = {STARTUP: None}
    source_guids = set()
    expected_bindings = Counter()
    if flag in TEXTURES:
        source_pack, textures = TEXTURES[flag]
        source = ROOT / "assets" / source_pack
        assets[STARTUP] = source / "scenes/Main.mscene.ron"
        for texture in textures:
            relative = f"assets/textures/{texture}.png"
            assets[relative] = source / "Textures" / f"{texture}.png"
            files.update((relative, relative + ".meta"))
        for path, _ in bindings(ron(assets[STARTUP])).elements():
            expected_bindings[f"assets/textures/{Path(path).name}"] += 1
    observed_files, observed_dirs = tree(project)
    require(project.is_dir() and (files, dirs) == (observed_files, observed_dirs),
            f"{project.name}: file delta={sorted(files ^ observed_files)}, directory delta={sorted(dirs ^ observed_dirs)}")
    manifest = ron(project / "meproject.ron")
    require(number(manifest, "schema_version") == 1 and string(manifest, "name") == name
            and string(manifest, "startup_scene") == STARTUP
            and string(manifest, "script_entry") == ("" if flag == "empty" else SCRIPT)
            and field(manifest, "template", r"Some\(\w+\)") == f"Some({variant})"
            and string(manifest, "engine_version") == identity["engine_version"]
            and optional_string(manifest, "engine_build") == identity["build_id"],
            f"{project.name}: scaffold manifest mismatch")
    scene = ron(project / STARTUP)
    names = [json.loads(value) for value in re.findall(rf"stable_id:\s*\d+,\s*name:\s*({RON_STRING})", scene)]
    require(len(names) == entities, f"{project.name}: expected {entities} entities, got {len(names)}")
    if flag == "3d":
        require(set(names) == {"MainCamera", "Sun", "Ground", "HeroCube"}, "Basic 3D starter entities changed")
    if flag == "pixel-2d":
        # The authored v12 template upgrades when loaded and saved by the scaffolder.
        schema_source = ron(ROOT / "crates/me-scene/src/format.rs")
        schema = int(field(schema_source, r"SCENE_SCHEMA_VERSION", r"u32\s*=\s*\d+").split("=")[1])
        require(number(ron(assets[STARTUP]), "schema_version") == 12
                and number(scene, "schema_version") == schema and set(names) == {
            "MainCamera", "Bg_FarHills", "Ground_Main", "Platform_Shrine", "Hero_Knight", "Prop_CoinGem",
            "HUD_Canvas", "HUD_Frame", "HUD_Title", "HUD_Details",
        }, "Pixel 2D starter entities or schema changed")
    if flag == "empty":
        require(names == ["MainCamera"] and re.search(r"stable_id:\s*1,", scene)
                and field(scene, "parent_id", r"\w+") == "None"
                and field(scene, "projection", r"\w+") == "Orthographic"
                and field(scene, "orthographic_size", r"[\d.]+") == "5.0"
                and field(scene, "pixel_perfect_2d", r"\w+") == "None"
                and field(scene, "clear_flags", r"\w+") == "SolidColor"
                and re.search(r"translation:\s*\(0\.0,\s*0\.0,\s*10\.0,?\s*\)", scene)
                and not re.search(r"(?:mesh|sprite|ui_canvas|dir_light|point_light):\s*Some", scene),
                "Empty must contain only its root orthographic camera")
    ids = {}
    for relative, source in assets.items():
        meta = ron(project / (relative + ".meta"))
        value = guid(field(meta, "guid", GUID)[2:-2])
        ids[relative] = value
        importer = "Scene" if relative == STARTUP else "Sprite"
        require(number(meta, "schema_version") == 2 and field(meta, "importer", r"\w+") == importer
                and value[6] >> 4 == 4 and value[8] >> 6 == 2, f"{relative}: invalid sidecar or v4 GUID")
        if source:
            source_meta = ron(source.with_name(source.name + ".meta"))
            source_guids.add(guid(field(source_meta, "guid", GUID)[2:-2]))
            if importer == "Sprite":
                require(source.read_bytes() == (project / relative).read_bytes(), f"{relative}: source sprite changed")
                require(sprite_signature(meta) == sprite_signature(source_meta), f"{relative}: sprite import settings changed")
    require(len(set(ids.values())) == len(ids) and not source_guids.intersection(ids.values()), f"{project.name}: repeated or source GUID")
    actual = bindings(scene)
    require(actual == Counter({(path, ids[path]): count for path, count in expected_bindings.items()}),
            f"{project.name}: scene sprite GUID/path bindings differ from paired sidecars")
    for raw in re.findall(GUID, scene):
        require(guid(raw) not in source_guids, f"{project.name}: source GUID remained in scene")
    return set(ids.values())


def check_pixel_frame(image, scale):
    from PIL import Image, ImageChops

    width, height = image.size
    x, y = (width - 320 * scale) // 2, (height - 180 * scale) // 2
    require((width, height, x, y) == {4: (1280, 720, 0, 0), 3: (1024, 768, 32, 114)}[scale], "wrong Pixel 2D frame geometry")
    world = image.crop((x, y, x + 320 * scale, y + 180 * scale))
    reconstructed = world.resize((320, 180), Image.Resampling.NEAREST).resize(world.size, Image.Resampling.NEAREST)
    # The HUD is rendered at physical resolution and owns this area of the 720p frame.
    hud = (12, 12, 292, 60)
    top = image.crop((0, 0, 320, 80)).convert("RGB")
    background = Image.new("RGB", top.size, top.getpixel((0, 0)))
    require(ImageChops.difference(top, background).getbbox() == hud, "HUD does not occupy its fixed physical bounds")
    for point, color in [((250, 15), (247, 200, 68, 255)), ((250, 34), (34, 48, 76, 255)), ((250, 55), (201, 134, 30, 255))]:
        require(image.getpixel(point) == color, f"HUD nine-slice color differs at {point}")
    if scale == 4:
        reconstructed.paste(world.crop(hud), hud[:2])
        for box in [(0, 0, width, 1), (0, height - 1, width, height), (0, 0, 1, height), (width - 1, 0, width, height)]:
            require((0, 0, 0, 255) not in image.crop(box).getdata(), "720p world has black at the frame edge")
    else:
        bars = image.copy()
        bars.paste((0, 0, 0, 255), (x, y, x + 320 * scale, y + 180 * scale))
        bars.paste((0, 0, 0, 255), hud)
        require(bars.getextrema() == ((0, 0), (0, 0), (0, 0), (255, 255)), "768p bars outside HUD must be opaque pure black")
    require(all(high == 0 for _, high in ImageChops.difference(world, reconstructed).getextrema()),
            f"Pixel 2D world contains a nonuniform {scale}x{scale} block outside HUD")
    for label, rx, ry, expected, tolerance in PIXEL_SAMPLES:
        left, top = x + rx * scale, y + ry * scale
        extrema = image.crop((left, top, left + scale, top + scale)).getextrema()
        require(all(lo == hi and abs(lo - value) <= (tolerance if channel < 3 else 0)
                    for channel, ((lo, hi), value) in enumerate(zip(extrema, expected))),
                f"{scale}x {label}: expected {expected} (RGB tolerance {tolerance}), observed {extrema}")
    return {"size": [width, height], "scale": scale, "validated_samples": len(PIXEL_SAMPLES), "bars_lrtb": [x, x, y, y], "hud_bounds": hud}


def check_empty_frame(image):
    expected = (33, 41, 51, 255)
    extrema = image.getextrema()
    require(all(lo == hi and abs(lo - value) <= (1 if channel < 3 else 0)
                for channel, ((lo, hi), value) in enumerate(zip(extrema, expected))),
            f"Empty frame expected one slate color, observed channel ranges {extrema}")
    return {"size": list(image.size), "draws": 0, "unique_colors": 1, "rgba": [lo for lo, _ in extrema]}


def receipt(text):
    return {
        **{key: number(text, key) for key in ("schema_version", "pid")},
        **{key: string(text, key) for key in ("engine_version", "build_id", "project", "scene")},
        **{key: field(text, key, r"\w+") for key in ("role", "status")},
        **{key: optional_string(text, key) for key in ("error_code", "message")},
    }


class Fixture:
    def __init__(self, args, output, links):
        self.args = args
        self.output = output
        self.links = links
        self.state = output / "Hub 状态"
        self.projects = output / "本地 工程" / "深层 中文 与空格" / "创建与启动 验收目录"
        self.projects.mkdir(parents=True)
        scratch = output / "process-temp"
        scratch.mkdir()
        self.suffix = ".exe" if os.name == "nt" else ""
        self.binaries = {role: args.bin_dir / f"me-{role}{self.suffix}" for role in ("hub", "cli", "editor", "player")}
        self.env = dict(os.environ, TEMP=str(scratch), TMP=str(scratch), TMPDIR=str(scratch),
                        RUST_LOG="info", FIXTURE_CLI=str(self.binaries["cli"]))
        self.install = links / "候选 安装"
        self.catalog = self.state / "hub_projects.ron"
        self.identity = {}
        self.hashes = {}
        self.rows = []
        self.receipts = []

    def record(self, name, check):
        try:
            metrics = check()
        except (AssertionError, OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
            detail = " ".join(str(error).split())[:900]
            self.rows.append({"check": name, "status": "failed", "detail": detail})
            print(f"FAIL {name} | {detail}", flush=True)
            return False
        self.rows.append({"check": name, "status": "passed", "metrics": metrics})
        print(f"PASS {name} | {json.dumps(metrics, ensure_ascii=False, separators=(',', ':'))}", flush=True)
        return True

    def command(self, executable, *args, expected=0):
        argv = [os.fspath(arg) for arg in (executable, *args)]
        with subprocess.Popen(argv, cwd=self.output, env=self.env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8", errors="replace") as child:
            try:
                stdout, stderr = child.communicate(timeout=self.args.timeout)
            except subprocess.TimeoutExpired:
                child.kill()
                child.communicate()
                raise AssertionError(f"{Path(executable).name} {args[0]} exceeded {self.args.timeout}s") from None
        require(child.returncode == expected,
                f"{Path(executable).name} {args[0]} exit={child.returncode}, expected={expected}: {(stderr or stdout)[-650:]}")
        return child.pid, stdout, stderr

    def hub(self, *args, expected=0):
        return self.command(self.binaries["hub"], "--state-dir", self.state, *args, expected=expected)[1]

    def cli(self, *args, expected=0):
        return self.command(self.binaries["cli"], *args, expected=expected)

    def project(self, host, flag):
        return self.projects / host / f"{flag} 中文 项目"

    def hub_new(self, path, flag, engine=None, expected=0):
        return self.hub("project", "new", path, "--template", flag, "--name", path.name,
                        "--engine", engine or self.install, expected=expected)

    def preflight(self):
        for path in self.binaries.values():
            require(path.is_file(), f"fixed candidate binary missing: {path}")
            with path.open("rb") as binary:
                self.hashes[path.name] = hashlib.file_digest(binary, "sha256").hexdigest()
        manifest = self.hub("engine", "describe")
        self.identity = {"schema_version": number(manifest, "schema_version"),
                         **{key: string(manifest, key) for key in ("engine_version", "build_id", "host_os", "host_arch")}}
        require(self.identity["schema_version"] == 1 and self.identity["build_id"].strip(), "invalid candidate identity")
        self.install.mkdir()
        for role in ("cli", "editor", "player"):
            binary = self.binaries[role]
            _, stdout, _ = self.command(binary, "--engine-info")
            actual = {"schema_version": number(stdout, "schema_version"),
                      **{key: string(stdout, key) for key in ("engine_version", "build_id", "host_os", "host_arch")}}
            require(actual == self.identity and field(stdout, "role", r"\w+") == role.title(), f"{role} identity differs from Hub")
            self.link(binary, self.install / binary.name)
        (self.install / "me-engine.ron").write_text(manifest, encoding="utf-8")
        self.hub("engine", "add", self.install)
        return self.identity

    @staticmethod
    def link(source, destination):
        try:
            os.link(source, destination)
        except OSError as error:
            raise AssertionError(f"cannot hard-link {source.name}; candidate and checkout must share a hard-link-capable volume: {error}") from error

    def scaffolds(self):
        seen = set()
        counts = {}
        for host in ("Hub", "CLI"):
            (self.projects / host).mkdir()
            for flag in TEMPLATES:
                path = self.project(host, flag)
                if host == "Hub":
                    self.hub_new(path, flag)
                else:
                    self.cli("new", path, "--template", flag, "--name", path.name)
                ids = check_scaffold(path, flag, path.name, self.identity)
                require(not ids & seen, f"{path.name}: GUID collision across projects")
                seen.update(ids)
                counts[flag] = len(tree(path)[0])
        default = self.project("CLI", "default")
        self.cli("new", default)
        default_ids = check_scaffold(default, "3d", default.name, self.identity)
        require(not default_ids & seen, "default CLI scene GUID collided")
        return {"projects": 9, "files_per_template": counts, "unique_guids": len(seen | default_ids), "default": "Basic3D"}

    def conflicts(self):
        before = self.catalog.read_bytes()
        for with_file in (False, True):
            target = self.projects / ("已有 文件" if with_file else "已有 空目录")
            target.mkdir()
            marker = target / "existing.txt"
            if with_file:
                marker.write_bytes(b"keep\n")
            for host in ("Hub", "CLI"):
                prior_parent = tree(self.projects)
                if host == "Hub":
                    output = self.hub_new(target, "2d", expected=3)
                    require(string(output, "code") == "DestinationExists", "Hub conflict code")
                else:
                    _, _, stderr = self.cli("new", target, "--template", "2d", expected=3)
                    require(stderr.startswith("DestinationExists:"), "CLI conflict code")
                require(tree(self.projects) == prior_parent and self.catalog.read_bytes() == before
                        and (not with_file or marker.read_bytes() == b"keep\n"),
                        f"{host} modified a conflict destination, left staging files or changed the catalog")
        return {"DestinationExists": 4, "exit": 3, "catalog_unchanged": True}

    def legacy(self):
        old = self.links / "模拟 旧版"
        old.mkdir()
        version = "0.0.1"
        build = "fixture-legacy-template-args"
        identity = {**self.identity, "engine_version": version, "build_id": build}
        fields = ", ".join(f'{key}:{json.dumps(value)}' for key, value in identity.items())
        executable = old / f"legacy-cli{self.suffix}"
        source = old / "legacy_cli.rs"
        source.write_text(LEGACY_CLI, encoding="utf-8")
        self.env["FIXTURE_LEGACY_INFO"] = f"({fields},role:Cli)"
        self.command(self.args.rustc, source, "--edition=2021", "-C", "strip=symbols", "-o", executable)
        (old / "me-engine.ron").write_text(f'({fields},editor:"unused",cli:"{executable.name}",player:None)', encoding="utf-8")
        _, stdout, _ = self.command(executable, "--engine-info")
        require(string(stdout, "build_id") == build and field(stdout, "role", r"\w+") == "Cli", "legacy stub identity mismatch")
        for flag in ("pixel-2d", "empty"):
            target = self.projects / f"旧版 检查 {flag}"
            _, _, stderr = self.command(executable, "new", target, "--template", flag, expected=2)
            require(stderr.startswith("InvalidArgument:"), "legacy stub must reproduce InvalidArgument")
            before = (self.catalog.read_bytes(), tree(self.projects), tree(self.state))
            output = self.hub_new(target, flag, old, expected=4)
            require(string(output, "code") == "UnsupportedTemplate", f"{flag}: wrong normalized legacy rejection")
            require(before == (self.catalog.read_bytes(), tree(self.projects), tree(self.state)) and not target.exists(),
                    f"{flag}: legacy rejection changed the catalog or directories")
            self.hub_new(target, flag)
            check_scaffold(target, flag, target.name, self.identity)
        return {"legacy_cli_exit": 2, "UnsupportedTemplate": 2, "hub_exit": 4, "retry_with_candidate": 2}

    def validate_receipt(self, data, role, project, status="Ready", pid=None):
        require(data["schema_version"] == 1 and data["pid"] > 0 and (pid is None or data["pid"] == pid)
                and data["role"] == role.title() and data["status"] == status
                and all(data[key] == self.identity[key] for key in ("engine_version", "build_id"))
                and normalized(data["project"]) == normalized(project.resolve(strict=True))
                and normalized(data["scene"]) == normalized(STARTUP),
                f"{role} {status} receipt differs from expected identity, PID, project or scene")
        if status == "Ready":
            require(data["error_code"] is None and data["message"] is None, f"{role} Ready carries an error")

    def hub_open(self, project, role, fails=False):
        root = self.state / "launches"
        before = set(root.iterdir()) if root.is_dir() else set()
        output = self.hub("project", "open", project, "--target", role, "--engine", self.install, "--headless",
                          expected=5 if fails else 0)
        attempts = {entry for entry in root.iterdir() if entry.is_dir()} - before
        require(len(attempts) == 1, f"expected one new {role} launch attempt")
        attempt = attempts.pop()
        data = receipt(ron(attempt / "result.ron"))
        self.validate_receipt(data, role, project, "Failed" if fails else "Ready")
        if fails:
            require(string(output, "code") == data["error_code"] == "SceneLoadFailed" and data["message"],
                    "expected real scene-load failure")
        else:
            # A successful headless Hub open checks the child's actual PID and exit status in Attempt::read_report/poll.
            require(receipt(output) == data, f"{role} Hub stdout receipt differs from result.ron")
        require(any(normalized(json.loads(value)) == normalized(attempt) for value in re.findall(RON_STRING, output)),
                f"{role} Hub stdout omitted the attempt directory")
        self.record_receipt(attempt / "result.ron", project, data, "Hub child PID")
        return attempt

    def record_receipt(self, path, project, data, pid_source):
        self.receipts.append({"path": path.relative_to(self.output).as_posix(), "project": project.name,
                              "role": data["role"], "status": data["status"], "pid": data["pid"], "pid_source": pid_source})

    def last_opened(self, project):
        entries = re.findall(rf"root:\s*({RON_STRING})\s*,(?:(?!\broot:).)*?\blast_opened_at:\s*(None|Some\(\s*\d+\s*,?\s*\))",
                             ron(self.catalog), re.S)
        matches = [value for path, value in entries if normalized(json.loads(path)) == normalized(project)]
        require(len(matches) == 1, f"expected one catalog entry for {project.name}")
        return matches[0]

    def recovery(self):
        for flag in ("pixel-2d", "empty"):
            project = self.project("Hub", flag)
            scene = project / STARTUP
            original = scene.read_bytes()
            before = self.catalog.read_bytes()
            files = tree(project)
            require(self.last_opened(project) == "None", f"{flag}: creation updated last_opened_at")
            scene.write_text("invalid scene for retry fixture\n", encoding="utf-8")
            try:
                self.hub_open(project, "editor", fails=True)
                require(self.catalog.read_bytes() == before and tree(project) == files, f"{flag}: failed launch changed project registration")
            finally:
                scene.write_bytes(original)
            self.hub_open(project, "editor")
            require(self.last_opened(project).startswith("Some("), f"{flag}: successful retry did not update last_opened_at")
        return {"SceneLoadFailed": 2, "retry_ready": 2, "failed_catalog_changes": 0}

    def dual_ready(self, recovered):
        for flag in (("2d", "3d") if recovered else TEMPLATES):
            self.hub_open(self.project("Hub", flag), "editor")
        captures = {}
        for flag in TEMPLATES:
            attempt = self.hub_open(self.project("Hub", flag), "player")
            captures[flag] = (attempt / "capture.png", ron(attempt / "stdout.log"), ron(attempt / "stderr.log"))
        self.captures = captures
        return {"editor_ready": 4, "player_ready": 4, "pid": "verified by Hub",
                "editor_pixel_empty": "HUB-T10 retry" if recovered else "normal launch"}

    def direct_player(self, project, label, width, height, *args):
        path = self.output / f"{label}.png"
        result = self.output / f"{label}.ron"
        pid, stdout, stderr = self.command(self.binaries["player"], "--project", project,
                                           "--width", str(width), "--height", str(height),
                                           "--headless-capture", path, "--hub-result", result, *args)
        data = receipt(ron(result))
        self.validate_receipt(data, "player", project, pid=pid)
        self.record_receipt(result, project, data, "direct subprocess PID")
        return path, stdout, stderr

    @staticmethod
    def frame(capture, size, draws=None):
        from PIL import Image

        path, stdout, _ = capture
        samples = re.findall(r"(?m)^me-player headless capture OK -> .* \((\d+)x(\d+), draws=(\d+),", stdout)
        require(len(samples) == 1 and tuple(map(int, samples[0][:2])) == size, "missing or invalid Player capture summary")
        if draws is not None:
            require(int(samples[0][2]) == draws, f"expected {draws} draws, observed {samples[0][2]}")
        with Image.open(path) as image:
            require(image.size == size and image.mode == "RGBA", "unexpected capture dimensions or PNG mode")
            return image.copy()

    def pixel(self):
        project = self.project("Hub", "pixel-2d")
        a = check_pixel_frame(self.frame(self.captures["pixel-2d"], (1280, 720)), 4)
        capture = self.direct_player(project, "pixel-1024x768", 1024, 768)
        b = check_pixel_frame(self.frame(capture, (1024, 768)), 3)
        return {"frames": [a, b]}

    def empty(self):
        project = self.project("Hub", "empty")
        large = self.captures["empty"]
        small = self.direct_player(project, "empty-default-1024x768", 1024, 768)
        results = []
        for capture, size in ((large, (1280, 720)), (small, (1024, 768))):
            require(not SCRIPT_WARNING.search(capture[1] + "\n" + capture[2]), "Empty Player emitted a camera/script warning")
            results.append(check_empty_frame(self.frame(capture, size, draws=0)))
        return {"frames": results, "direct_player_scene": "omitted", "warnings": 0}

    def old_frames(self):
        self.frame(self.captures["3d"], (1280, 720), draws=2)
        baseline = self.frame(self.captures["2d"], (1280, 720))
        clicked = self.direct_player(self.project("Hub", "2d"), "canvas-click", 1280, 720, "--simulate-click", "640,666")
        counts = re.findall(r'(?m)^Canvas click: button="([^"]+)" count=(\d+)$', clicked[1])
        require(counts == [("BottomCenter_SwapBtn", "1")], "click did not dispatch exactly once to the Canvas starter button")
        require(self.frame(clicked, (1280, 720)).tobytes() != baseline.tobytes(), "Canvas click did not change rendered output")
        return {"canvas_clicks": 1, "click_xy": [640, 666], "basic_3d_draws": 2}

    def save_and_build(self):
        project = self.project("Hub", "empty")
        manifest = project / "meproject.ron"
        original = manifest.read_bytes()
        _, stdout, stderr = self.command(self.binaries["editor"], "--verify-empty-project-save", project)
        require("Empty save/reopen OK:" in stdout and not SCRIPT_WARNING.search(stdout + "\n" + stderr),
                "missing successful Editor save/reopen summary or unexpected warning")
        require(manifest.read_bytes() == original, "Editor save changed the project manifest")
        _, stdout, stderr = self.cli("cook", project)
        require("Cooked 0 textures, 0 meshes (0 tris," in stdout and not SCRIPT_WARNING.search(stdout + "\n" + stderr),
                "Empty cook counts or warnings differ")
        # The native build bundles me-player if it is beside me-cli. Use the exact same CLI
        # via a private hard link so that packaging data never copies the large executable.
        cli = self.links / self.binaries["cli"].name
        self.link(self.binaries["cli"], cli)
        package = self.links / "Package"
        _, stdout, stderr = self.command(cli, "build", project, "--out", package)
        require(not SCRIPT_WARNING.search(stdout + "\n" + stderr), "Empty build reported a script/camera warning")
        build_path = package / "build-manifest.ron"
        build = ron(build_path)
        counts = {key: number(build, key) for key in ("textures_cooked", "meshes_cooked", "total_triangles")}
        startup = STARTUP.replace(".ron", ".bin")
        require(not any(counts.values()) and not (package / "scripts").exists()
                and not (package / self.binaries["player"].name).exists()
                and string(build, "startup_scene") == startup and (package / startup).is_file(),
                "unexpected Empty build counts, payload or startup scene")
        shutil.copyfile(build_path, self.output / build_path.name)
        return {"editor_save_reopen": True, "camera_warning": 0, "script_warning": 0, "cook": "passed", "build": counts}

    def run(self):
        if not self.record("fixed candidate", self.preflight):
            return
        self.record("HUB-T01/T05/T06/T07 scaffold", self.scaffolds)
        self.record("HUB-T08 directory conflicts", self.conflicts)
        self.record("HUB-T09 legacy CLI rejection", self.legacy)
        recovered = self.record("HUB-T10 background failure/retry", self.recovery)
        if self.record("Editor/Player background Ready", lambda: self.dual_ready(recovered)):
            self.record("HUB-T05 Pixel 2D first frames", self.pixel)
            self.record("HUB-T06 Empty first frames", self.empty)
            self.record("HUB-T07 Canvas 2D and Basic 3D", self.old_frames)
        self.record("HUB-T06 Empty save, reopen, cook and build", self.save_and_build)


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="Requires Pillow and rustc with a native linker. Run from the integrated checkout with the template source assets. "
        "Build once with cargo build --offline -p me-cli -p me-hub -p me-editor -p me-player --message-format=short. "
        "Then run: python scripts/verify-native-hub-templates.py --bin-dir target/debug. "
        "The fixture creates a unique state and evidence directory per run and hard-links binaries on the same volume. "
        "Run me-hub --state-dir <separate-ui-state> --verify-hub-ui <ui-evidence> separately. "
        "Run native desktop checks separately and record observed results.",
    )
    parser.add_argument("--bin-dir", type=Path, required=True, help="directory containing the four fixed candidate executables")
    parser.add_argument("--rustc", default="rustc", help="compiler for the tiny legacy argument stub (default: rustc)")
    parser.add_argument("--timeout", type=int, default=90, help="per-process timeout in seconds (minimum 40, default 90)")
    args = parser.parse_args()
    if args.timeout < 40:
        parser.error("--timeout must be at least 40 seconds")
    try:
        from PIL import Image
    except ImportError:
        parser.error("Pillow is required (python -m pip install pillow)")
    args.bin_dir = args.bin_dir.resolve()
    ARTIFACTS.mkdir(parents=True, exist_ok=True)
    output = Path(tempfile.mkdtemp(prefix="run-", dir=ARTIFACTS))
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(errors="backslashreplace")
    with tempfile.TemporaryDirectory(prefix="transient-", dir=output) as temporary:
        fixture = Fixture(args, output, Path(temporary))
        fixture.run()
    failures = sum(row["status"] == "failed" for row in fixture.rows)
    report = {"candidate": str(args.bin_dir), "candidate_sha256": fixture.hashes, "checks": fixture.rows, "receipts": fixture.receipts,
              "hub_ui_selfcheck": {test: {"status": "not_run", "scope": scope} for test, scope in HUB_UI.items()},
              "native_desktop": dict.fromkeys(DESKTOP, "not_run")}
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"{len(fixture.rows) - failures} passed, {failures} failed | {output / 'report.json'}")
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())

"""Verify FA frame 0 in an exported WebGPU Player, using only Python 3.11+.

Ready reports carry canvas_font_first_frame with frame_no, mount_seq,
snapshot_seq, frame_seq, font_epoch, frame_font_epoch, mounted_assets (paths
read from MemoryMount), font_diagnostics, and nodes keyed by the FA truth's
node names. Each node reports stack, lines (text/width pairs), line_height,
preferred, rect and node_missing_codepoints, in target pixels. Sequence
numbers come from one monotonic counter. frame_font_epoch is the epoch
actually used to lay out and draw the captured frame.
"""
from __future__ import annotations

import argparse
import base64
from contextlib import contextmanager
import functools
import hashlib
import http.server
import json
import math
import os
from pathlib import Path
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import urlencode
from urllib.request import urlopen
import uuid
import zlib

ROOT = Path(__file__).resolve().parents[1]
ARTIFACTS = ROOT / "tmp/docs-artifacts"
TRUTH_PATH = ROOT / "assets/canvas-font-assets/scripts/fa_truth.json"
TRUTH_SHA256 = "1c6e1dc9bbe0c93dcd05e5f23a3132ee8ed2a01cebe47732a7cf404b85048193"
MANIFEST = "mengine-web-manifest.json"
WASM = "pkg/me_web_player_bg.wasm"
JS = "pkg/me_web_player.js"
SETTINGS = "ProjectSettings/FontSettings.ron"
HASH = re.compile(r"[a-f0-9]{64}")
MAX_MESSAGE = 16 * 1024 * 1024


def require(condition, message):
    if not condition:
        raise ValueError(message)


def load(path):
    return json.loads(path.read_text(encoding="utf-8"))


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def save(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2, allow_nan=False) + "\n", encoding="utf-8")


def inventory(directory):
    result = {}
    pending = [directory]
    while pending:
        for path in pending.pop().iterdir():
            is_reparse = getattr(path.lstat(), "st_file_attributes", 0) & 0x400
            require(not is_reparse and not path.is_symlink(), f"Bundle link is unsupported: {path.relative_to(directory)}")
            if path.is_dir():
                pending.append(path)
            else:
                require(path.is_file(), f"Bundle entry is not a regular file: {path}")
                result[path.relative_to(directory).as_posix()] = sha(path)
    return dict(sorted(result.items()))


class Cdp:
    """Loopback Chrome DevTools WebSocket with per-case deadlines."""

    def __init__(self, url, deadline):
        match = re.fullmatch(r"ws://127\.0\.0\.1:(\d+)(/devtools/page/[\w-]+)", url)
        require(match, f"Unexpected CDP page endpoint: {url}")
        port, path = match.groups()
        self.deadline = deadline
        self.socket = socket.create_connection(("127.0.0.1", int(port)), self.remaining())
        self.socket.settimeout(self.remaining())
        self.stream = self.socket.makefile("rb")
        self.serial = 0
        self.console = []
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        try:
            self.socket.sendall((
                f"GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
                "Upgrade: websocket\r\nConnection: Upgrade\r\n"
                f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
            ).encode("ascii"))
            require(self.stream.readline(4096).startswith(b"HTTP/1.1 101 "), "CDP WebSocket upgrade failed")
            expected = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest())
            headers = {}
            for _ in range(32):
                line = self.stream.readline(4096)
                if line == b"\r\n":
                    break
                name, value = line.split(b":", 1)
                headers[name.lower()] = value.strip()
            require(headers.get(b"sec-websocket-accept") == expected, "Invalid CDP WebSocket handshake")
        except Exception:
            self.close()
            raise

    def remaining(self):
        seconds = self.deadline - time.monotonic()
        if seconds <= 0:
            raise TimeoutError("Chromium case timed out")
        return seconds

    def exact(self, size):
        self.socket.settimeout(self.remaining())
        data = self.stream.read(size)
        require(len(data) == size, "CDP socket closed early")
        return data

    def send(self, data, opcode=1):
        size = len(data)
        header = bytes([0x80 | opcode])
        if size < 126:
            header += bytes([0x80 | size])
        elif size < 65536:
            header += b"\xfe" + struct.pack(">H", size)
        else:
            header += b"\xff" + struct.pack(">Q", size)
        mask = os.urandom(4)
        self.socket.settimeout(self.remaining())
        self.socket.sendall(header + mask + bytes(byte ^ mask[i % 4] for i, byte in enumerate(data)))

    def message(self):
        data = bytearray()
        while True:
            first, second = self.exact(2)
            opcode = first & 15
            require(not second & 128, "Masked CDP server frame")
            size = second & 127
            if size in (126, 127):
                size = struct.unpack(">H" if size == 126 else ">Q", self.exact(2 if size == 126 else 8))[0]
            require(size + len(data) <= MAX_MESSAGE, "CDP response exceeds size limit")
            payload = self.exact(size)
            if opcode == 9:
                self.send(payload, 10)
            elif opcode == 8:
                raise ValueError("CDP WebSocket closed")
            elif opcode in (0, 1):
                data.extend(payload)
                if first & 128:
                    return json.loads(data)

    def call(self, method, params=None):
        self.serial += 1
        self.send(json.dumps({"id": self.serial, "method": method, "params": params or {}}).encode())
        while True:
            message = self.message()
            if message.get("method") == "Runtime.consoleAPICalled":
                for arg in message["params"].get("args", []):
                    value = arg.get("value")
                    if isinstance(value, str) and value.startswith("[MENGINE_WEB_REPORT] "):
                        self.console.append(json.loads(value.split(" ", 1)[1]))
            if message.get("id") == self.serial:
                require("error" not in message, f"CDP {method}: {message.get('error')}")
                return message["result"]

    def evaluate(self, code):
        result = self.call("Runtime.evaluate", {"expression": code, "awaitPromise": True, "returnByValue": True})
        require("exceptionDetails" not in result, f"Browser JavaScript error: {result.get('exceptionDetails')}")
        return result["result"].get("value")

    def close(self):
        self.stream.close()
        self.socket.close()


class StaticHandler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map, ".wasm": "application/wasm"}

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_message(self, *args):
        pass


@contextmanager
def serve(bundle):
    handler = functools.partial(StaticHandler, directory=str(bundle))
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}"
        finally:
            server.shutdown()
            thread.join()


def browser_path(value):
    if value:
        return Path(shutil.which(value) or value).resolve(strict=True)
    for name in ("chrome", "chromium", "msedge"):
        if path := shutil.which(name):
            return Path(path)
    for root in filter(None, (os.getenv("PROGRAMFILES"), os.getenv("PROGRAMFILES(X86)"))):
        for name in ("Google/Chrome/Application/chrome.exe", "Microsoft/Edge/Application/msedge.exe"):
            if (path := Path(root) / name).is_file():
                return path
    raise ValueError("Chromium executable missing; pass --browser")


def page_endpoint(profile, process, deadline):
    while time.monotonic() < deadline:
        require(process.poll() is None, f"Chromium exited early: {process.returncode}")
        try:
            port = int((profile / "DevToolsActivePort").read_text().splitlines()[0])
            with urlopen(f"http://127.0.0.1:{port}/json/list", timeout=0.25) as response:
                for target in json.load(response):
                    if target["type"] == "page":
                        return target["webSocketDebuggerUrl"]
        except (OSError, ValueError, IndexError):
            pass
        time.sleep(0.05)
    raise TimeoutError("Chromium DevTools endpoint timed out")


PAGE_STATE = """(() => {
  const report = window.__MENGINE_LAUNCH_REPORT__ ?? null;
  const visible = id => {
    const el = document.getElementById(id);
    return !!el && getComputedStyle(el).display !== 'none' &&
      getComputedStyle(el).visibility === 'visible';
  };
  const error = document.getElementById('me-error-overlay');
  return {report, frozen: Object.isFrozen(report),
          event: window.__qaLastLaunch ?? null,
          boot: visible('me-boot-overlay'), hud: visible('me-hud'),
          alert: visible('me-error-overlay') && error.getAttribute('role') === 'alert',
          code: error?.dataset.errorCode ?? null, stage: error?.dataset.bootStage ?? null};
})()"""


def visit(browser, profile, bundle, size, timeout, evidence, row, capture, *, before_navigate=None, after_ready=None):
    width, height = size
    argv = [str(browser), "--headless=new", f"--user-data-dir={profile}",
            "--remote-debugging-address=127.0.0.1", "--remote-debugging-port=0",
            "--no-first-run", "--no-default-browser-check", "--mute-audio",
            "--enable-unsafe-webgpu", "--ignore-gpu-blocklist", "about:blank"]
    row["browser_argv"] = argv
    deadline = time.monotonic() + timeout
    with serve(bundle) as url, (evidence / "browser.log").open("wb") as log:
        process = subprocess.Popen(argv, stdout=log, stderr=subprocess.STDOUT,
                                   creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        cdp = None
        try:
            cdp = Cdp(page_endpoint(profile, process, deadline), deadline)
            row["browser_version"] = cdp.call("Browser.getVersion")["product"]
            cdp.call("Page.enable")
            cdp.call("Runtime.enable")
            cdp.call("Page.addScriptToEvaluateOnNewDocument", {
                "source": """addEventListener('mengine:launch-report', event => {
                    window.__qaLastLaunch = structuredClone(event.detail);
                });"""})
            cdp.call("Emulation.setDeviceMetricsOverride",
                     {"width": width, "height": height, "deviceScaleFactor": 1, "mobile": False})
            row["url"] = f"{url}/?{urlencode(dict(frames=0, width=width, height=height, dpr=1))}"
            if before_navigate:
                before_navigate(cdp, url)
            reply = cdp.call("Page.navigate", {"url": row["url"]})
            require(not reply.get("errorText"), f"Navigation failed: {reply.get('errorText')}")
            while True:
                state = cdp.evaluate(PAGE_STATE)
                report = state["report"]
                row["last_status"] = report.get("status") if isinstance(report, dict) else None
                if row["last_status"] in ("Ready", "Failed"):
                    save(evidence / "launch.json", report)
                    state["console_matches"] = report in cdp.console
                    row["launch_sha256"] = sha(evidence / "launch.json")
                    save(evidence / "channels.json", state)
                    require(state["frozen"] and state["event"] == report and state["console_matches"],
                            "Terminal launch property, event and console disagree")
                    require(not state["boot"], "Boot overlay covers a terminal frame")
                    if capture and report["status"] == "Ready":
                        raw = cdp.evaluate("window.__MENGINE_CAPTURE_PNG__()")
                        png = base64.b64decode(raw.removeprefix("data:image/png;base64,"), validate=True)
                        (evidence / "first-frame.png").write_bytes(png)
                        row["png_sha256"] = sha(evidence / "first-frame.png")
                    if after_ready and report["status"] == "Ready":
                        after_ready(cdp, state)
                    return state
                time.sleep(min(0.05, cdp.remaining()))
        finally:
            if cdp:
                try:
                    cdp.call("Browser.close")
                except (OSError, ValueError, TimeoutError):
                    pass
                finally:
                    cdp.close()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.terminate()
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=3)
            row["browser_exit"] = process.returncode


def decode_png(data, size):
    require(data.startswith(b"\x89PNG\r\n\x1a\n"), "Capture is not PNG")
    offset = 8
    chunks = bytearray()
    ended = False
    bpp = 0
    while offset + 12 <= len(data):
        length, kind = struct.unpack_from(">I4s", data, offset)
        end = offset + 8 + length
        require(end + 4 <= len(data), "Truncated PNG chunk")
        payload = data[offset + 8:end]
        require(zlib.crc32(kind + payload) == struct.unpack_from(">I", data, end)[0], "Invalid PNG CRC")
        if kind == b"IHDR":
            width, height, depth, color, comp, filt, interlace = struct.unpack(">IIBBBBB", payload)
            require((width, height) == tuple(size) and depth == 8 and color == 6 and not any((comp, filt, interlace)),
                    f"Expected noninterlaced RGBA8 PNG at {size}; got {width}x{height}, type {color}")
            bpp = 4
        elif kind == b"IDAT":
            chunks.extend(payload)
        elif kind == b"IEND":
            ended = True
            break
        offset = end + 4
    require(bpp and ended and chunks, "Incomplete PNG")
    width, height = size
    stride = width * bpp
    limit = height * (stride + 1)
    decoder = zlib.decompressobj()
    raw = decoder.decompress(chunks, limit + 1)
    require(len(raw) == limit and decoder.eof and not decoder.unused_data, "Unexpected PNG scanline size")
    previous = bytearray(stride)
    out = bytearray()
    for start in range(0, len(raw), stride + 1):
        kind = raw[start]
        require(kind <= 4, f"Unsupported PNG row filter {kind}")
        line = bytearray(raw[start + 1:start + stride + 1])
        if kind:
            for i in range(stride):
                left, up = (line[i - bpp] if i >= bpp else 0), previous[i]
                if kind == 4:
                    corner = previous[i - bpp] if i >= bpp else 0
                    p = left + up - corner
                    adjust = min((left, up, corner), key=lambda v: abs(p - v))
                else:
                    adjust = (left, up, (left + up) // 2)[kind - 1]
                line[i] = (line[i] + adjust) & 255
        out.extend(line)
        previous = line
    return out


def exact(actual, expected, label):
    if isinstance(expected, (int, float)) and not isinstance(expected, bool):
        require(type(actual) in (int, float) and math.isfinite(actual) and actual == expected,
                f"{label}: expected {expected}, got {actual!r}")
    elif isinstance(expected, list):
        require(isinstance(actual, list) and len(actual) == len(expected), f"{label}: wrong list shape")
        for i, (a, b) in enumerate(zip(actual, expected)):
            exact(a, b, f"{label}[{i}]")
    else:
        require(type(actual) is type(expected) and actual == expected, f"{label}: expected {expected!r}, got {actual!r}")


def ready(report, state, size, truth, required, evidence, row):
    for name, expected in {"status": "Ready", "backend": "BrowserWebGpu", "target_size": size,
                           "canvas_size_css": size, "dpr": 1, "fixed_steps": 0,
                           "rendered_frames": 1, "gpu_errors": [], "error_code": None}.items():
        exact(report[name], expected, name)
    require(report["boot_stage"] in ("first_frame", "running"), "Ready has an invalid boot stage")
    require(report["render_format"] in ("rgba8unorm-srgb", "bgra8unorm-srgb"), "Unexpected color format")
    require(isinstance(report["adapter_info"], dict) and report["adapter_info"], "Missing WebGPU adapter evidence")
    require(not state["hud"] and not state["alert"], "Launch overlays cover the capture")
    row["adapter"] = report["adapter_info"]
    frame = report["canvas_font_first_frame"]
    exact(frame["frame_no"], 0, "Font frame")
    for name in ("mount_seq", "snapshot_seq", "frame_seq", "font_epoch", "frame_font_epoch"):
        require(type(frame[name]) is int and frame[name] >= 0, f"Invalid {name}")
    require(frame["mount_seq"] < frame["snapshot_seq"] < frame["frame_seq"], "VFS, font snapshot and frame order disagree")
    require(frame["font_epoch"] > 0 and frame["font_epoch"] == frame["frame_font_epoch"], "Frame used a different font epoch")
    mounted = frame["mounted_assets"]
    require(isinstance(mounted, list) and required <= set(mounted), "Required fonts, sidecars or settings were not mounted")
    diagnostics = frame["font_diagnostics"]
    for key, expected in truth["diagnostics"]["main_baseline"].items():
        exact(diagnostics[key], expected, f"diagnostics.{key}")
    rgba = decode_png((evidence / "first-frame.png").read_bytes(), size)
    row["fa"] = []
    for key in truth["cases"]["FA-08"]["same_at_both_sizes"]:
        expected = truth["cases"][key]
        item = {"id": key, "node": expected["node"], "status": "failed"}
        row["fa"].append(item)
        actual = frame["nodes"][expected["node"]]
        for field in ("stack", "lines", "line_height", "preferred", "rect", "node_missing_codepoints"):
            exact(actual[field], expected[field], f"{key}.{field}")
        for x, y, color in expected.get("pixels", []):
            index = (y * size[0] + x) * 4
            rgb = truth["units"]["foreground" if color == "FG" else "background"]
            exact(list(rgba[index:index + 4]), [*rgb, 255], f"{key} pixel ({x}, {y})")
        item.update(status="passed", pixel_probes=len(expected.get("pixels", [])))


def failed(report, state, asset, expected_code, manifest_entry):
    for key, expected in {"status": "Failed", "boot_stage": "asset_preload", "rendered_frames": 0,
                          "error_code": expected_code, "failed_asset": asset}.items():
        exact(report[key], expected, key)
    error = report["error_detail"]
    exact(error["asset_path"], asset, "error_detail.asset_path")
    require(state["alert"] and state["code"] == expected_code and state["stage"] == "asset_preload",
            "Failure overlay disagrees with launch diagnostics")
    if expected_code == "AssetMissing":
        exact(error["http_status"], 404, "error_detail.http_status")
        require(error["url"], "Missing asset URL")
    else:
        exact(error["expected_hash"], manifest_entry["blake3"], "Expected BLAKE3")
        require(HASH.fullmatch(error["actual_hash"]) and error["actual_hash"] != error["expected_hash"],
                "Expected an actual different BLAKE3 hash")


def run(args, out, result):
    truth = load(TRUTH_PATH)
    require(sha(TRUTH_PATH) == TRUTH_SHA256, "FA truth differs from approved 0a0a2c7")
    browser = browser_path(args.browser)
    bundle = args.bundle.resolve(strict=True)
    require(bundle.is_dir() and not out.is_relative_to(bundle), "Evidence directory must be outside the supplied bundle")
    original = inventory(bundle)
    result.update(truth={"path": str(TRUTH_PATH), "sha256": TRUTH_SHA256},
                  bundle=str(bundle), browser=str(browser), bundle_sha256=original)
    for path in ("index.html", MANIFEST, JS, WASM):
        require(path in original, f"Production bundle missing {path}")
    require((bundle / WASM).stat().st_size >= 8, "Missing WASM module bytes")
    with (bundle / WASM).open("rb") as stream:
        require(stream.read(8) == b"\x00asm\x01\x00\x00\x00", "Invalid WASM header")
    files = load(bundle / MANIFEST)["files"]
    manifest = {item["path"]: item for item in files}
    require(len(files) == len(manifest), "Duplicate manifest paths")
    fonts = [f"assets/Fonts/{name}" for name in truth["cases"]["FA-08"]["manifest_fonts"]]
    required = {SETTINGS, *fonts, *(f"{font}.meta" for font in fonts)}
    for name in sorted(required):
        require(name in original and name in manifest, f"Missing required VFS entry: {name}")
        entry = manifest[name]
        require(entry["required"] is True and entry["vfs"] is True and HASH.fullmatch(entry["blake3"])
                and entry["bytes"] == (bundle / name).stat().st_size, f"Invalid manifest entry: {name}")
    latin = "assets/Fonts/MeTestLatin.ttf"
    cases = [(f"fa-{w}x{h}", [w, h], None, None) for w, h in truth["resolutions"]]
    cases.extend((tag, truth["resolutions"][0], asset, code) for tag, asset, code in (
        ("missing-font", latin, "AssetMissing"),
        ("missing-sidecar", latin + ".meta", "AssetMissing"),
        ("missing-settings", SETTINGS, "AssetMissing"),
        ("same-length-font-tamper", latin, "AssetIntegrityMismatch"),
    ))
    for tag, size, asset, code in cases:
        evidence = out / tag
        evidence.mkdir()
        row = {"id": tag, "size": size, "status": "failed", "expected_error": code}
        result["cases"].append(row)
        temp = None
        try:
            with tempfile.TemporaryDirectory(prefix=f"{tag}-", dir=out) as temp:
                temp = Path(temp)
                copy = Path(shutil.copytree(bundle, temp / "bundle"))
                require(inventory(copy) == original, "Staging changed bundle files")
                if asset:
                    path = copy / asset
                    row["mutation"] = {"path": asset, "original_sha256": sha(path), "bytes": path.stat().st_size}
                    if code == "AssetMissing":
                        path.unlink()
                    else:
                        data = path.read_bytes()
                        require(data, "Cannot mutate an empty font")
                        path.write_bytes(data[:-1] + bytes([data[-1] ^ 1]))
                        row["mutation"]["mutated_sha256"] = sha(path)
                        require(path.stat().st_size == len(data), "Tamper changed asset length")
                    staged = inventory(copy)
                    changed = {name for name in original.keys() | staged.keys() if original.get(name) != staged.get(name)}
                    require(changed == {asset}, "Fault changed more than its target file")
                state = visit(browser, temp / "profile", copy, size, args.timeout, evidence, row, not asset)
                report = state["report"]
                for name, expected in {"schema_version": 1, "role": "Player", "platform": "webgpu"}.items():
                    exact(report[name], expected, name)
                require(bool(report["session_id"] and report["build_id"]), "Incomplete launch identity")
                if asset:
                    failed(report, state, asset, code, manifest[asset])
                else:
                    ready(report, state, size, truth, required, evidence, row)
            row["status"] = "passed"
        except (OSError, ValueError, TypeError, KeyError, IndexError, struct.error, zlib.error) as exc:
            row["error"] = f"{type(exc).__name__}: {exc}"
        row["cleanup"] = temp is None or not temp.exists()
        if not row["cleanup"]:
            row.update(status="failed", error="Temporary bundle or browser profile remains")
        print(f"{tag}: {row['status']}" + (f" ({row['error']})" if "error" in row else ""), flush=True)
    require(inventory(bundle) == original, "Source bundle changed during verification")
    result["source_unchanged"] = True
    return all(row["status"] == "passed" for row in result["cases"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle", type=Path, required=True, help="Existing WebGPU export")
    parser.add_argument("--browser", help="Chromium, Chrome or Edge executable")
    parser.add_argument("--candidate", required=True, help="Source identity of the supplied export")
    parser.add_argument("--build-receipt", type=Path, help="Existing build receipt to fingerprint")
    parser.add_argument("--timeout", type=float, default=60, help="Per-case deadline in seconds")
    parser.add_argument("--out", type=Path, default=ARTIFACTS / "testing-batches/webgpu-player-build" / uuid.uuid4().hex)
    args = parser.parse_args()
    out = args.out.resolve()
    if (not out.is_relative_to(ARTIFACTS.resolve()) or out == ARTIFACTS.resolve()
            or out.is_relative_to(args.bundle.resolve())):
        parser.error("--out must be below tmp/docs-artifacts and outside the bundle")
    if not math.isfinite(args.timeout) or args.timeout <= 0:
        parser.error("--timeout must be a positive finite number")
    try:
        out.mkdir(parents=True, exist_ok=False)
    except OSError as exc:
        parser.error(str(exc))
    result = {"schema_version": 1, "candidate": args.candidate, "argv": [sys.executable, *sys.argv],
              "python_version": sys.version.split()[0], "driver_sha256": sha(Path(__file__)), "cases": [], "exit": 1}
    try:
        if args.build_receipt:
            result["build_receipt"] = {"path": str(args.build_receipt.resolve()), "sha256": sha(args.build_receipt)}
        result["exit"] = int(not run(args, out, result))
    except (OSError, ValueError, TypeError, KeyError, IndexError) as exc:
        result["error"] = f"{type(exc).__name__}: {exc}"
        print(result["error"], file=sys.stderr)
    finally:
        save(out / "receipt.json", result)
    print(f"Receipt: {out / 'receipt.json'}")
    return result["exit"]


if __name__ == "__main__":
    sys.exit(main())

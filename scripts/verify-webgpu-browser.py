"""Verify a browser's WebGPU adapter or a single-JS MEgine export over loopback."""

import argparse
import hashlib
import json
import secrets
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


EXIT_CODES = {"passed": 0, "failed": 1, "unsupported": 2, "timeout": 3, "launch_error": 3}
MAX_REPORT = 64 * 1024
CSP = (
    "default-src 'none'; script-src 'self'{player_scripts}; "
    "style-src 'unsafe-inline'; connect-src 'self' blob:; frame-src 'self' about:; "
    "img-src data: blob:; media-src blob:; worker-src blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
)
PAGE = """<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>MEgine WebGPU check</title>
<link rel="icon" href="data:,"><style>body{{font:1rem system-ui;margin:1rem}}
main{{width:384px;max-width:100%;aspect-ratio:16/9;overflow:hidden}}</style>
<body data-mode="{mode}" data-safari="{safari}" data-budget="{budget}">
<p id="status" role="status">Starting WebGPU check. Keep this tab in the foreground.</p>
<main aria-label="MEgine test canvas"></main><script type="module" src="./check.mjs"></script></body></html>"""


def verify(args, receipt):
    if args.safari and sys.platform != "darwin":
        receipt.update(status="launch_error", phase="launch", reason="safari_requires_macos")
        return
    try:
        script = Path(__file__).with_suffix(".mjs").read_bytes()
        bundle = args.bundle.read_bytes() if args.bundle else None
    except OSError:
        receipt.update(status="failed", phase="setup", reason="unable_to_read_input")
        return
    if bundle == b"" or not script:
        receipt.update(status="failed", phase="setup", reason="empty_input")
        return
    if bundle is not None:
        receipt["bundle"] = {"bytes": len(bundle), "sha256": hashlib.sha256(bundle).hexdigest()}

    token = secrets.token_urlsafe(18)
    prefix = f"/{token}/"
    receipt["requests"] = requests = {"page": 0, "script": 0, "bundle": 0}
    resources = {prefix + "check.mjs": ("script", script)}
    if bundle is not None:
        resources[prefix + "game.js"] = ("bundle", bundle)
    finished = threading.Event()
    lock = threading.Lock()

    class Handler(BaseHTTPRequestHandler):
        def setup(self):
            self.request.settimeout(5)
            super().setup()

        def log_message(self, format, *args):
            pass

        def reply(self, code, content_type=None, body=b""):
            try:
                self.send_response(code)
                self.send_header("Cache-Control", "no-store")
                self.send_header("Content-Length", str(len(body)))
                self.send_header("Referrer-Policy", "no-referrer")
                self.send_header("X-Content-Type-Options", "nosniff")
                if content_type:
                    self.send_header("Content-Type", content_type)
                if self.path == prefix:
                    # The Web player loads an inline frame and evaluates project modules in mengine:host.
                    self.send_header("Content-Security-Policy", CSP.format(player_scripts=" blob: 'unsafe-inline' 'unsafe-eval'" if bundle else ""))
                self.end_headers()
                if body:
                    self.wfile.write(body)
            except OSError:
                self.close_connection = True

        def do_GET(self):
            if self.headers.get("Host") != host or self.path not in (prefix, *resources):
                self.reply(404)
                return
            name, body = ("page", None) if self.path == prefix else resources[self.path]
            with lock:
                allowed = not finished.is_set() and (requests["page"] == 0 if name == "page" else requests["page"] == 1)
                if allowed:
                    requests[name] += 1
            if not allowed:
                self.reply(410)
                return
            if name == "page":
                budget = max(1, int((deadline - time.monotonic() - 3) * 1000))
                body = PAGE.format(mode=receipt["mode"], safari=int(args.safari), budget=budget).encode("utf-8")
                self.reply(200, "text/html; charset=utf-8", body)
            else:
                self.reply(200, "text/javascript; charset=utf-8", body)

        def do_POST(self):
            if self.path != prefix + "result" or self.headers.get("Host") != host:
                self.reply(404)
                return
            if self.headers.get("Origin") != origin or self.headers.get_content_type() != "application/json":
                self.reply(403)
                return
            try:
                size = int(self.headers.get("Content-Length", "0"))
                if not 0 < size <= MAX_REPORT:
                    self.reply(413)
                    return
                report = json.loads(self.rfile.read(size))
                if (not isinstance(report, dict) or report.get("schema") != 1
                        or report.get("status") not in ("passed", "failed", "unsupported", "timeout")
                        or not isinstance(report.get("phase"), str)):
                    raise ValueError("Invalid browser report")
            except (OSError, ValueError, RecursionError):
                self.reply(400)
                return
            with lock:
                if not requests["page"] or finished.is_set():
                    self.reply(410)
                    return
                receipt.update(status=report["status"], phase=report["phase"], browser=report)
                self.reply(204)
                finished.set()

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        server.timeout = 0.2
        host = f"127.0.0.1:{server.server_port}"
        origin = f"http://{host}"
        deadline = time.monotonic() + args.timeout
        url = origin + prefix
        if args.safari:
            try:
                opened = subprocess.run(["open", "-a", "Safari", url], capture_output=True, timeout=min(args.timeout, 15))
            except (OSError, subprocess.TimeoutExpired):
                receipt.update(status="launch_error", phase="launch", reason="safari_open_failed")
                return
            if opened.returncode:
                receipt.update(status="launch_error", phase="launch", reason="safari_open_failed", open_exit=opened.returncode)
                return
        else:
            print(f"PORT={server.server_port}\nURL={url}", flush=True)
        while not finished.is_set() and time.monotonic() < deadline:
            server.handle_request()
        with lock:
            receipt["requests"] = requests.copy()
            if not finished.is_set():
                phase = "launch" if not requests["page"] else "browser"
                reason = "page_not_requested" if not requests["page"] else "browser_report_missing"
                receipt.update(status="timeout", phase=phase, reason=reason)
            finished.set()
    return token


def main():
    parser = argparse.ArgumentParser(description=__doc__, epilog="The browser tab may remain open after the server exits.")
    parser.add_argument("--safari", action="store_true", help="Open the test page in Safari on macOS and verify Safari identity")
    parser.add_argument("--timeout", type=int, default=90, help="Maximum runtime in seconds (default: 90)")
    parser.add_argument("--out", type=Path, required=True, help="Write the JSON receipt to this path")
    parser.add_argument("--bundle", type=Path, help="Trusted single-JS game export with a nonuniform scene, such as pixel-2d or TPS")
    args = parser.parse_args()
    if args.timeout <= 0:
        parser.error("--timeout must be positive")
    source = Path(__file__)
    inputs = [source, source.with_suffix(".mjs")]
    if args.bundle:
        inputs.append(args.bundle)
    try:
        output = args.out.resolve()
        for path in inputs:
            if output == path.resolve() or (output.exists() and path.exists() and output.samefile(path)):
                print("The JSON receipt must have a different path from its inputs", file=sys.stderr)
                return 1
    except (OSError, RuntimeError):
        print("Unable to resolve the output path", file=sys.stderr)
        return 1
    receipt = {"schema": 1, "mode": "bundle" if args.bundle else "probe", "safari": args.safari}
    started = time.monotonic()
    token = None
    try:
        token = verify(args, receipt)
    except OSError:
        receipt.update(status="failed", phase="setup", reason="loopback_server_failed")
    except KeyboardInterrupt:
        receipt.update(status="timeout", phase="server", reason="interrupted")
    code = receipt["exit_code"] = EXIT_CODES[receipt["status"]]
    receipt["elapsed_ms"] = round((time.monotonic() - started) * 1000)
    serialized = json.dumps(receipt, indent=2, ensure_ascii=True)
    if token:
        serialized = serialized.replace(token, "[redacted]")
    try:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(serialized + "\n", encoding="utf-8")
    except OSError:
        print("Unable to write the JSON receipt", file=sys.stderr)
        return 1
    print(f"STATUS={receipt['status']}\nRESULT={args.out}", flush=True)
    return code


if __name__ == "__main__":
    raise SystemExit(main())

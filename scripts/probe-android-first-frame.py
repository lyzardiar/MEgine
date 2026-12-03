"""Replay Android Player first-frame and recovery checks in a headless AVD."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import time

from PIL import Image, ImageStat


MODES = {
    "host-vulkan": ["-gpu", "host"],
    "host-vulkan-submit-override": ["-gpu", "host", "-feature", "-VulkanQueueSubmitWithCommands"],
    "swiftshader-vulkan": ["-gpu", "swiftshader"],
    "lavapipe-vulkan": ["-gpu", "lavapipe"],
    "host-gles": ["-gpu", "host", "-feature", "-Vulkan"],
    "swiftshader-gles": ["-gpu", "swiftshader", "-feature", "-Vulkan"],
    "swangle": ["-gpu", "swangle", "-feature", "-Vulkan"],
    "swangle-guest-composition": ["-gpu", "swangle", "-feature", "-Vulkan,-HostComposition"],
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def records(log, tag):
    marker = f"{tag} "
    return [json.loads(line.split(marker, 1)[1]) for line in log.splitlines() if marker in line]


def probe(args, mode, port, production):
    out = args.out / mode
    out.mkdir(parents=True, exist_ok=False)
    manifest = production["apk"]["manifest"]
    package = manifest["package_id"]
    component = manifest["launch_component"]
    build_id = production["environment"]["MENGINE_BUILD_ID"]
    sdk = Path(production["environment"]["ANDROID_HOME"])
    apk = Path(production["apk"]["path"])
    emulator = sdk / "emulator/emulator.exe"
    adb = sdk / "platform-tools/adb.exe"
    serial = f"emulator-{port}"
    ordinary = args.ordinary_scene is not None
    env = {**os.environ, "ANDROID_HOME": str(sdk), "ANDROID_SDK_ROOT": str(sdk), "ANDROID_AVD_HOME": str(args.avd_home.resolve())}
    argv = [str(emulator), "-avd", args.avd, "-port", str(port), "-no-window", "-no-audio",
            "-no-snapshot", "-no-boot-anim", "-read-only", *MODES[mode]]
    row = {"mode": mode, "argv": argv, "serial": serial, "apk_sha256": production["apk"]["sha256"], "commands": [], "frames": {},
           "avd_home": env["ANDROID_AVD_HOME"],
           "scene_fixture": args.ordinary_scene or ("ordinary" if ordinary else "animation-events"),
           "vulkan_loader_env": {key: env[key] for key in ("VK_DRIVER_FILES", "VK_ICD_FILENAMES", "VK_LOADER_DRIVERS_SELECT") if key in env}}

    def run(name, *command, timeout=15, required=True):
        cmd = [str(part) for part in command]
        entry = {"argv": cmd}
        if name:
            row["commands"].append(entry)
        try:
            result = subprocess.run(cmd, env=env, capture_output=True, timeout=timeout, creationflags=subprocess.CREATE_NO_WINDOW)
        except subprocess.TimeoutExpired as error:
            entry["timeout_seconds"] = timeout
            if name:
                (out / f"{name}.log").write_bytes((error.stdout or b"") + (error.stderr or b""))
            if required:
                raise
            return ""
        entry["exit_code"] = result.returncode
        if name:
            (out / f"{name}.log").write_bytes(result.stdout + b"\n" + result.stderr)
        if required:
            result.check_returncode()
        return result.stdout.decode(errors="replace")

    def device(name, *command, **kwargs):
        return run(name, adb, "-s", serial, *command, **kwargs)

    def capture(name, focused_package=package):
        focus = device(f"{name}-focus", "shell", "dumpsys", "window", "displays")
        cmd = [str(adb), "-s", serial, "exec-out", "screencap", "-p"]
        result = subprocess.run(cmd, env=env, capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
        row["commands"].append({"argv": cmd, "exit_code": result.returncode})
        result.check_returncode()
        frame = Image.open(io.BytesIO(result.stdout)).convert("RGB")
        w, h = frame.size
        gray = frame.crop((w // 10, h // 10, w - w // 10, h - h // 10)).convert("L")
        bright_pixels = sum(gray.histogram()[16:])
        (out / f"{name}.png").write_bytes(result.stdout)
        matches = [line.strip() for line in focus.splitlines() if "mCurrentFocus" in line]
        row["frames"][name] = {"size": [w, h], "rgb_extrema": frame.getextrema(), "center_rgb": frame.getpixel((w // 2, h // 2)),
                               "mean_luma": round(ImageStat.Stat(frame.convert("L")).mean[0], 3),
                               "center_bright_fraction": round(bright_pixels / (gray.width * gray.height), 6),
                               "center_luma": round(ImageStat.Stat(gray).mean[0], 3), "sha256": digest(result.stdout), "focus": matches,
                               "app_focused": any(f" {focused_package}/" in line for line in matches)}
        return row["frames"][name]

    emu = None
    try:
        for reserved in (port, port + 1):
            with socket.socket() as probe_socket:
                probe_socket.bind(("127.0.0.1", reserved))
        with (out / "emulator.log").open("wb") as log:
            emu = subprocess.Popen(argv, env=env, stdout=log, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW)
        deadline = time.monotonic() + 180
        while device(None, "shell", "getprop", "sys.boot_completed", timeout=5, required=False).strip() != "1":
            if emu.poll() is not None or time.monotonic() >= deadline:
                raise RuntimeError(f"AVD boot failed (emulator exit {emu.poll()})")
            time.sleep(2)
        for prop in ("ro.build.fingerprint", "ro.build.version.sdk", "ro.product.cpu.abi", "ro.hardware.vulkan", "ro.hardware.egl"):
            row[prop] = device(prop, "shell", "getprop", prop).strip()
        if args.gles_layer:
            if device("debuggable", "shell", "getprop", "ro.debuggable").strip() != "1":
                raise RuntimeError("GLES layer needs a dedicated debuggable AVD")
            device("root", "root")
            device("wait-root", "wait-for-device", timeout=60)
            device("layer-permissive", "shell", "setenforce", "0")
            device("layer-mkdir", "shell", "mkdir", "-p", "/data/local/debug/gles")
            device("layer-push", "push", args.gles_layer.resolve(), f"/data/local/debug/gles/{args.gles_layer.name}")
            device("layer-enable", "shell", "settings", "put", "global", "enable_gpu_debug_layers", "1")
            device("layer-app", "shell", "settings", "put", "global", "gpu_debug_app", package)
            device("layer-name", "shell", "settings", "put", "global", "gpu_debug_layers_gles", args.gles_layer.name)
        device("unlocked", "shell", "wm", "dismiss-keyguard", required=False)
        device("size", "shell", "wm", "size", args.display_size)
        device("install", "install", "-r", "-t", apk, timeout=120)
        device("fixed-rotation", "shell", "wm", "fixed-to-user-rotation", "enabled", required=args.rotation is not None)
        device("rotation", "shell", "wm", "user-rotation", "lock", args.rotation if args.rotation is not None else 1)
        device("force-stop", "shell", "am", "force-stop", package)
        device("log-buffer", "logcat", "-b", "all", "-G", "8M", required=False)
        device("clear-log", "logcat", "-c")
        started = time.monotonic()
        launch = device("launch", "shell", "am", "start", "-W", "-n", component, required=False)
        terminal = []
        startup = ""
        # Keep sampling slow backends after the five-second gate for diagnosis.
        while not terminal and time.monotonic() - started < 12:
            startup = device(None, "logcat", "-d", "-s", "MEnginePlayer:V", "MEngineGlesProbe:V")
            terminal = [report for report in records(startup, "MENGINE_LAUNCH_REPORT") if report["status"] != "Booting"]
            if not terminal:
                time.sleep(0.15)
        row["terminal_observed_seconds"] = round(time.monotonic() - started, 3) if terminal else None
        row["ready_observed_within_5s"] = bool(terminal and terminal[-1]["status"] == "Ready" and row["terminal_observed_seconds"] <= 5)
        time.sleep(0.15)
        first = capture("initial")
        pid = device("pid-initial", "shell", "pidof", "-s", package, required=False).strip()
        cold = "\n".join(dict.fromkeys((*startup.splitlines(), *device("cold", "logcat", "-b", "all", "-d").splitlines())))
        device("layers", "shell", "dumpsys", "SurfaceFlinger")
        row["stages"] = re.findall(r'Android startup progress stage="([^"]+)"', cold)
        row["launch_reports"] = records(cold, "MENGINE_LAUNCH_REPORT")
        ready = [report for report in row["launch_reports"] if report["status"] == "Ready"]
        if not ready and pid:
            device("native-threads", "shell", "debuggerd", "-b", pid, timeout=12, required=False)
            device("late-log", "logcat", "-b", "all", "-d")
        device("home", "shell", "input", "keyevent", "KEYCODE_HOME")
        time.sleep(1.5)
        home = capture("home")
        pid_home = device("pid-home", "shell", "pidof", "-s", package, required=False).strip()
        restored = None
        pid_after = ""
        if ready:
            device("resume", "shell", "am", "start", "-W", "-n", component, required=False)
            time.sleep(1)
            restored = capture("restored")
            pid_after = device("pid-restored", "shell", "pidof", "-s", package, required=False).strip()
        resumed = device("resumed", "logcat", "-b", "all", "-d")
        log = "\n".join(dict.fromkeys((*cold.splitlines(), *resumed.splitlines())))
        row["pids"] = [pid, pid_home, pid_after]
        row["lifecycle"] = records(log, "MENGINE_LIFECYCLE")
        if args.gles_layer:
            row["gles_layer_sha256"] = digest(args.gles_layer.read_bytes())
            row["gles_samples"] = [line.split("MEngineGlesProbe:", 1)[1].strip()
                                   for line in log.splitlines() if "MEngineGlesProbe:" in line]
        row["startup_events"] = [[int(step), callback] for step, callback in re.findall(r'AnimEvent2D .*?\bstep=([01]) .*?\bfn="([^"]+)"', log)]
        row["same_pid_restore"] = bool(pid and pid == pid_home == pid_after
            and any(item["pid"] == int(pid) and item["event"] == "Suspended" and item.get("surface_dropped") for item in row["lifecycle"])
            and any(item["pid"] == int(pid) and item["event"] == "Resumed" and item.get("frame_restored") for item in row["lifecycle"]))
        def visible(frame):
            if ordinary:
                return frame["center_bright_fraction"] >= 0.001
            return (15 < frame["mean_luma"] < 240 and frame["center_luma"] > 4
                    and any(low < high for low, high in frame["rgb_extrema"]))

        row["visible"] = restored is not None and not home["app_focused"] and all(
            frame["app_focused"] and visible(frame) for frame in (first, restored))
        expected_events = [] if ordinary else [[0, "onClipStart"], [1, "onComboWindow"]]
        row["passed"] = bool("Status: ok" in launch and row["ready_observed_within_5s"] and len(ready) == 1 and pid
            and ready[0]["build_id"] == build_id and ready[0]["package_id"] == package and ready[0]["pid"] == int(pid)
            and ready[0]["graphics_backend"] == ("Vulkan" if "vulkan" in mode else "Gl") and ready[0]["rendered_frames"] >= 1
            and ready[0]["platform"] == "android" and ready[0]["error_code"] is None
            and row["visible"] and row["same_pid_restore"] and row["startup_events"] == expected_events
            and (not args.ordinary_scene or ready[0]["startup_scene"] == args.ordinary_scene)
            and (not args.gles_layer or any("stage=egl_window " in sample for sample in row["gles_samples"])))
        if args.vulkan_control:
            vk_package = "com.mengine.vkprobe"
            control = args.vulkan_control.resolve()
            with control.open("rb") as file:
                row["vulkan_control"] = {"apk_sha256": hashlib.file_digest(file, "sha256").hexdigest(), "modes": {}}
            device("vulkan-install", "install", "-r", control, timeout=120)
            for vk_mode in ("bare", "binary", "timeline", "timeline-padded"):
                tag = f"vulkan-{vk_mode}"
                device(f"{tag}-force-stop", "shell", "am", "force-stop", vk_package)
                device(f"{tag}-clear-log", "logcat", "-c")
                device(f"{tag}-launch", "shell", "am", "start", "-W", "-n", f"{vk_package}/.VulkanProbeActivity", "--es", "mode", vk_mode)
                deadline = time.monotonic() + 7
                while time.monotonic() < deadline:
                    trace = device(None, "logcat", "-d", "-s", "VulkanFrameProbe:I", "DEBUG:F", "AndroidRuntime:E")
                    if re.search(r'VulkanFrameProbe: (complete|stopped)', trace) or "backtrace:" in trace:
                        break
                    time.sleep(0.25)
                trace = device(f"{tag}-render", "logcat", "-d", "-s", "VulkanFrameProbe:I", "DEBUG:F", "AndroidRuntime:E")
                row["vulkan_control"]["modes"][vk_mode] = {"complete": "VulkanFrameProbe: complete" in trace,
                                                           "pid": device(f"{tag}-pid", "shell", "pidof", "-s", vk_package, required=False).strip()}
                if vk_mode != "bare":
                    capture(tag, vk_package)
        if args.egl_control:
            egl_package = "com.mengine.eglprobe"
            device("egl-stop-player", "shell", "am", "force-stop", package)
            device("egl-install", "install", "-r", args.egl_control.resolve(), timeout=120)
            row["egl_control_sha256"] = digest(args.egl_control.read_bytes())
            for egl_mode, rgb565 in (("direct", True), ("blit", True), ("flipped", True), ("flipped", False)):
                tag = f"egl-{'565' if rgb565 else '888'}-{egl_mode}"
                device(f"{tag}-force-stop", "shell", "am", "force-stop", egl_package)
                device(f"{tag}-clear-log", "logcat", "-c")
                device(f"{tag}-launch", "shell", "am", "start", "-W", "-n", f"{egl_package}/.EglProbeActivity",
                       "--es", "mode", egl_mode, "--ez", "rgb565", str(rgb565).lower())
                deadline = time.monotonic() + 5
                while time.monotonic() < deadline:
                    trace = device(None, "logcat", "-d", "-s", "EglFrameProbe:I", "AndroidRuntime:E")
                    if f"mode={egl_mode} " in trace or "FATAL EXCEPTION" in trace:
                        break
                    time.sleep(0.25)
                time.sleep(0.15)
                capture(tag, egl_package)
                device(f"{tag}-render", "logcat", "-d", "-s", "EglFrameProbe:I", "AndroidRuntime:E")
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        row["error"] = str(error)
    finally:
        if emu is not None:
            try:
                if emu.poll() is None:
                    device("stop-emulator", "emu", "kill", required=False)
                emu.wait(timeout=20)
            except subprocess.TimeoutExpired:
                emu.kill()
                emu.wait(timeout=15)
            row["emulator_exit"] = emu.returncode
        (out / "receipt.json").write_text(json.dumps(row, indent=2) + "\n", encoding="utf-8")
    passed = row.get("passed", False) and "error" not in row
    print(f"{mode}: pass={passed} stages={row.get('stages', [])} "
          f"first_luma={row['frames'].get('initial', {}).get('mean_luma')} pids={row.get('pids')} {row.get('error', '')}", flush=True)
    return passed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("production", type=Path, help="Existing android-production.json with APK path, SHA256 and environment")
    parser.add_argument("--avd-home", type=Path, required=True)
    parser.add_argument("--avd", required=True)
    parser.add_argument("--port", type=int, default=5580, help="First even emulator port")
    parser.add_argument("--out", type=Path, default=Path("tmp/docs-artifacts/android-first-frame"))
    parser.add_argument("--egl-control", type=Path, help="Optional standalone EGL probe APK built from scripts/android-first-frame")
    parser.add_argument("--gles-layer", type=Path, help="Sample GLES framebuffers on a dedicated read-only userdebug AVD")
    parser.add_argument("--vulkan-control", type=Path, help="Optional standalone Vulkan probe APK built from scripts/android-first-frame")
    parser.add_argument("--ordinary-scene", nargs="?", const="", metavar="SCENE",
                        help="Expect no animation callbacks and optionally require this startup scene")
    parser.add_argument("--display-size", default="720x1280", help="Physical display override in WIDTHxHEIGHT")
    parser.add_argument("--rotation", type=int, choices=range(4), help="Force the display to this rotation")
    parser.add_argument("--mode", choices=MODES, action="append", required=True)
    args = parser.parse_args()
    if args.port < 5554 or args.port % 2 or args.port + 2 * (len(args.mode) - 1) > 5682:
        parser.error("emulator ports must be even and within 5554–5682")
    production = json.loads(args.production.read_text(encoding="utf-8-sig"))
    with Path(production["apk"]["path"]).open("rb") as apk:
        if hashlib.file_digest(apk, "sha256").hexdigest() != production["apk"]["sha256"]:
            parser.error("APK SHA256 differs from the production receipt")
    results = [probe(args, mode, args.port + 2 * index, production) for index, mode in enumerate(args.mode)]
    return int(not all(results))


if __name__ == "__main__":
    raise SystemExit(main())

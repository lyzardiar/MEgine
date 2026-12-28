"""Generate an asset-free font fixture or verify its exported WebGPU site."""

import argparse
import base64
import importlib.util
import json
import math
from pathlib import Path
import re
import sys
import tempfile
import uuid


def load_driver():
    spec = importlib.util.spec_from_file_location(
        "webgpu_font_driver", Path(__file__).with_name("verify-webgpu-font-first-frame.py"))
    driver = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(driver)
    return driver


web = load_driver()
ARTIFACTS = web.ARTIFACTS / "hub_32826711/browser-font"
VIEWPORT = (800, 600)
ROI = (40, 100, 480, 440)
SAMPLES = {"English": "English layout", "Chinese": "中文测试", "Arabic": "العربية", "Emoji": "😀🚀"}
WRAP_WORD = "والمستشفياتوالاستراتيجياتوالمجتمعات"
WRAP_ROI = (545, 100, 116, 305)
RICH_ROI = (545, 419, 254, 62)
DIGIT_ROI = (545, 502, 254, 64)
PROJECT_NAME = "WebGPU Browser Font Probe"
SCENE = "assets/scenes/BrowserFont.mscene.ron"
PROJECT = f'''(
    schema_version: 1,
    name: "{PROJECT_NAME}",
    engine_version: "2.0.0-alpha.0",
    template: Some(Canvas2D),
    startup_scene: "{SCENE}",
)\n'''
TRANSFORM = "translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)"


def rect(x, y, width, height):
    return ("rect_transform: Some((anchor_min: (0.0, 1.0), anchor_max: (0.0, 1.0), pivot: (0.0, 1.0), "
            f"anchored_position: ({x:.1f}, {-y:.1f}), size_delta: ({width:.1f}, {height:.1f})))")


def button(id_, name, x, template, target="Echo"):
    template_ron = json.dumps(template, ensure_ascii=False)
    return f'''(
            stable_id: {id_}, name: "{name}", tag: "", parent_id: Some(10), sibling_index: {id_ - 20},
            {TRANSFORM},
            {rect(x, 40, 120, 40)},
            ui_image: Some((color: (0.17, 0.27, 0.42, 1.0), raycast_target: true)),
            ui_button: Some((on_click: SetText(target_name: "{target}", template: {template_ron}))),
        )'''


def label(id_, name, bounds, *, size=32, wrap=False, rich=False):
    return f'''(
            stable_id: {id_}, name: "{name}", tag: "", parent_id: Some(10), sibling_index: {id_ - 30},
            {TRANSFORM},
            {rect(*bounds)},
            ui_text_overflow: Some(Legacy),
            ui_text: Some((text: "", font_size: {size:.1f}, line_height_scale: 1.8, color: (1.0, 1.0, 1.0, 1.0), h_align: Left, v_align: Top, wrap: {json.dumps(wrap)}, raycast_target: false, rich_text: {json.dumps(rich)})),
        )'''


def generate(project, extended=False):
    scene = project / SCENE
    scene.parent.mkdir(parents=True, exist_ok=False)
    entities = [button(20, "Show", 40, "\n".join(SAMPLES.values())), button(21, "Clear", 180, ""), label(40, "Echo", ROI)]
    if extended:
        entities.extend([
            button(22, "Wrap", 320, WRAP_WORD, "Wrapped"), label(41, "Wrapped", WRAP_ROI, size=27, wrap=True),
            button(23, "Rich", 460, "Plain <b><color=#FF3355>BOLD</color></b>", "Styled"), label(42, "Styled", RICH_ROI, rich=True),
            button(24, "Digits", 600, "0123456789{clickCount}", "DigitsEcho"), label(43, "DigitsEcho", DIGIT_ROI, size=26),
        ])
    dynamic = ",\n        ".join(entities)
    scene.write_text(f'''(
    schema_version: 43,
    name: "{PROJECT_NAME}",
    entities: [
        (
            stable_id: 1, name: "Main Camera", tag: "",
            translation: (0.0, 0.0, 10.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            camera: Some((projection: Orthographic, orthographic_size: 5.0, fov_y_degrees: 60.0, near: 0.1, far: 100.0, clear_flags: SolidColor, clear_color: (0.05, 0.07, 0.1, 1.0), active: true)),
        ),
        (
            stable_id: 10, name: "Canvas", tag: "",
            {TRANSFORM},
            rect_transform: Some((anchor_min: (0.0, 0.0), anchor_max: (1.0, 1.0), pivot: (0.0, 1.0), size_delta: (0.0, 0.0))),
            ui_canvas: Some((render_mode: ScreenSpaceOverlay, pixel_perfect: true, scale_mode: ConstantPixelSize, scale_factor: 1.0)),
        ),
        {dynamic},
    ],
)\n''', encoding="utf-8")
    guid = ", ".join(str(part) for part in uuid.uuid5(uuid.NAMESPACE_URL, f"mengine/{SCENE}").bytes)
    scene.with_suffix(scene.suffix + ".meta").write_text(
        f"(schema_version: 2, guid: (({guid})), importer: Scene)\n", encoding="utf-8")
    (project / "meproject.ron").write_text(PROJECT, encoding="utf-8")


CANVAS_PROBE = r'''(() => {
    const evidence = {offscreen: null, dom: null, offscreenAvailable: typeof OffscreenCanvas === 'function', pointerEvents: []};
    for (const type of ['pointerdown', 'pointerup']) {
        addEventListener(type, event => evidence.pointerEvents.push({type, x: event.clientX,
            y: event.clientY, trusted: event.isTrusted, target: event.target.id}), true);
    }
    for (const [kind, constructor] of [['offscreen', globalThis.OffscreenCanvasRenderingContext2D],
                                       ['dom', globalThis.CanvasRenderingContext2D]]) {
        if (!constructor) continue;
        const counts = evidence[kind] = {measureText: 0, fillText: 0, getImageData: 0, samples: []};
        for (const name of ['measureText', 'fillText', 'getImageData']) {
            const original = constructor.prototype[name];
            constructor.prototype[name] = function (...args) {
                const result = Reflect.apply(original, this, args);
                counts[name]++;
                if (name === 'fillText' && counts.samples.length < 512) {
                    counts.samples.push({text: String(args[0]), font: this.font, direction: this.direction});
                }
                return result;
            };
        }
    }
    if (FORCE_DOM) Object.defineProperty(globalThis, 'OffscreenCanvas', {value: undefined, configurable: true});
    evidence.offscreenDisabled = typeof OffscreenCanvas !== 'function';
    globalThis.__browserFontProbe = evidence;
})()'''


def screenshot_roi(cdp, evidence, stage, roi=ROI):
    result = cdp.evaluate(f'''(async () => {{
        const [x, y, w, h] = {json.dumps(roi)};
        const {{width, height, rgba8}} = await window.__MENGINE_CAPTURE_RGBA8__();
        let bytes = '';
        for (let row = y; row < y + h; row++) {{
            const offset = 4 * (row * width + x);
            bytes += String.fromCharCode(...rgba8.subarray(offset, offset + 4 * w));
        }}
        return {{width, height, bytes: btoa(bytes)}};
    }})()''')
    web.require((result["width"], result["height"]) == VIEWPORT, "Unexpected GPU capture size")
    pixels = base64.b64decode(result["bytes"], validate=True)
    web.require(len(pixels) == 4 * roi[2] * roi[3], "Truncated GPU readback")
    (evidence / f"{stage}.rgba").write_bytes(pixels)
    return pixels


def changed_lines(before, after, roi=ROI):
    width, height = roi[2:]
    stride = width * 4
    bands = []
    for y in range(height):
        start = stride * y
        row_a, row_b = before[start:start + stride], after[start:start + stride]
        if row_a == row_b:
            continue
        pixels = sum(row_a[x:x + 4] != row_b[x:x + 4] for x in range(0, stride, 4))
        if not bands or y - bands[-1]["last_y"] > 12:
            bands.append({"first_y": y, "last_y": y, "changed_pixels": 0})
        bands[-1]["last_y"] = y
        bands[-1]["changed_pixels"] += pixels
    return bands


def click(cdp, x, y, current, row):
    point = cdp.evaluate(f'''(() => {{
        const canvas = document.getElementById('me-canvas');
        const rect = canvas.getBoundingClientRect();
        const x = rect.left + {x} * rect.width / {VIEWPORT[0]};
        const y = rect.top + {y} * rect.height / {VIEWPORT[1]};
        return document.elementFromPoint(x, y) === canvas ? {{x, y}} : null;
    }})()''')
    web.require(point, "Click coordinates do not hit the player canvas")
    events_before = len(canvas_probe(cdp)["pointerEvents"])
    for kind, buttons in (("mousePressed", 1), ("mouseReleased", 0)):
        cdp.call("Input.dispatchMouseEvent", dict(point, type=kind, buttons=buttons,
                                                pointerType="mouse", button="left", clickCount=1))
        current = advance(cdp, 1, current, row)
    events = canvas_probe(cdp)["pointerEvents"][events_before:]
    row.setdefault("clicks", []).append({"target": point, "events": events})
    web.require([event["type"] for event in events] == ["pointerdown", "pointerup"]
                and all(event["target"] == "me-canvas" and event["trusted"] for event in events),
                f"Unexpected browser pointer events: {events}")
    return current


def advance(cdp, frames, current, row):
    report = cdp.evaluate(f"window.__MENGINE_ADVANCE_FRAMES__({frames})")
    row.setdefault("frames", []).append({key: report[key] for key in
                                         ("fixed_steps", "rendered_frames", "canvas_font_first_frame", "gpu_errors") if key in report})
    web.require(report["status"] == "Ready" and report["fixed_steps"] == current + frames
                and report["rendered_frames"] == current + frames + 1, "Unexpected fixed-frame report")
    web.require(report.get("gpu_errors", []) == [], f"GPU errors after frame advance: {report.get('gpu_errors')}")
    return report["fixed_steps"]


def canvas_probe(cdp):
    return cdp.evaluate("window.__browserFontProbe")


def new_samples(before, after):
    return after["samples"][len(before["samples"]):]


def same_raster_count(before, after):
    return all(after[name] == before[name] for name in ("fillText", "getImageData"))


def verify_extended(cdp, evidence, row, kind, current):
    baseline = {name: screenshot_roi(cdp, evidence, f"{name}-blank", roi)
                for name, roi in (("wrap", WRAP_ROI), ("rich", RICH_ROI), ("digits", DIGIT_ROI))}
    before = canvas_probe(cdp)[kind]
    current = click(cdp, 380, 60, current, row)
    wrapped = screenshot_roi(cdp, evidence, "wrap-active", WRAP_ROI)
    row["wrapped_word"] = bands = changed_lines(baseline["wrap"], wrapped, WRAP_ROI)
    after = canvas_probe(cdp)[kind]
    row["wrapped_raster_runs"] = rtl = [call["text"] for call in new_samples(before, after) if call["direction"] == "rtl"]
    web.require(len(bands) >= 2 and all(band["changed_pixels"] >= 24 for band in bands)
                and any(len(text) > 1 for text in rtl) and all(text in WRAP_WORD and text != WRAP_WORD for text in rtl)
                and all(char in "".join(rtl) for char in set(WRAP_WORD)),
                f"Continuous RTL word did not wrap and rasterize in the narrow box: {bands}, {rtl}")

    current = click(cdp, 520, 60, current, row)
    styled = screenshot_roi(cdp, evidence, "rich-active", RICH_ROI)
    styled_probe = canvas_probe(cdp)[kind]
    calls = new_samples(after, styled_probe)
    row["rich_calls"] = calls
    row["rich_color_pixels"] = red = sum(r > 105 and r > g * 1.5 and r > b * 1.5
                                         for r, g, b, _ in zip(styled[0::4], styled[1::4], styled[2::4], styled[3::4]))
    bold = re.compile(r"\b(?:bold|700)\b")
    web.require(styled != baseline["rich"] and red >= 24
                and any(call["text"] == "Plain" and not bold.search(call["font"]) for call in calls)
                and any(call["text"] == "BOLD" and bold.search(call["font"]) for call in calls),
                f"Rich text did not rasterize plain/bold runs and draw the requested tint: {calls}, red={red}")

    current = click(cdp, 660, 60, current, row)
    first = screenshot_roi(cdp, evidence, "digits-first", DIGIT_ROI)
    row["digit_cache_before"] = warmed = canvas_probe(cdp)[kind]
    warmed_digits = {call["text"] for call in new_samples(styled_probe, warmed)}
    web.require(first != baseline["digits"] and warmed_digits == set("0123456789"),
                f"Expected each ASCII digit to warm separately: {warmed_digits}")
    current = click(cdp, 660, 60, current, row)
    second = screenshot_roi(cdp, evidence, "digits-updated", DIGIT_ROI)
    row["digit_cache_after"] = updated = canvas_probe(cdp)[kind]
    web.require(second != first and second != baseline["digits"] and same_raster_count(warmed, updated),
                "Changing the number did not reuse rasterized digits and update GPU pixels")
    return current


def verify_ready(cdp, launch, evidence, row, kind, extended):
    report = launch["report"]
    web.require(report["backend"] == "BrowserWebGpu" and report["project_name"] == PROJECT_NAME
                and report["fixed_steps"] == 0 and report["rendered_frames"] == 1, "Unexpected launch report")
    web.require(report.get("gpu_errors") == [], f"Unexpected GPU error state at launch: {report.get('gpu_errors')}")
    baseline = screenshot_roi(cdp, evidence, "blank")
    row["initial_canvas"] = initial = canvas_probe(cdp)
    web.require(initial["offscreenAvailable"] and initial["offscreenDisabled"] == (kind == "dom"),
                "OffscreenCanvas is unavailable or the forced fallback was not installed")

    current = click(cdp, 100, 60, 0, row)
    row["display_canvas"] = displayed = canvas_probe(cdp)
    changed = screenshot_roi(cdp, evidence, "multilingual")
    row["line_bands"] = bands = changed_lines(baseline, changed)
    samples = "".join(call["text"] for call in new_samples(initial[kind], displayed[kind]))
    web.require(displayed[kind]["fillText"] > initial[kind]["fillText"]
                and displayed[kind]["getImageData"] > initial[kind]["getImageData"],
                f"Dynamic text did not rasterize through {kind} Canvas2D")
    other = "dom" if kind == "offscreen" else "offscreen"
    web.require(displayed[other] is None or displayed[other]["fillText"] == initial[other]["fillText"],
                f"Unexpected dynamic rasterization through {other} Canvas2D")
    for language, text in SAMPLES.items():
        web.require(all(char in samples for char in set(text) if not char.isspace()),
                    f"{language} sample did not reach browser rasterization")

    web.require(len(bands) == len(SAMPLES) and all(band["changed_pixels"] >= 24 for band in bands),
                f"Expected four separate lines of GPU-rendered text, observed {bands}")
    for band, language in zip(bands, SAMPLES):
        band["sample"] = language

    row["cached_before"] = cached = canvas_probe(cdp)[kind]
    current = advance(cdp, 3, current, row)
    web.require(screenshot_roi(cdp, evidence, "cached") == changed, "Text GPU pixels changed across three idle frames")
    row["cached_after"] = later = canvas_probe(cdp)[kind]
    web.require(same_raster_count(cached, later) and later["measureText"] == cached["measureText"],
                f"{kind} Canvas2D measured or rasterized cached text in an idle frame")

    current = click(cdp, 240, 60, current, row)
    web.require(screenshot_roi(cdp, evidence, "cleared") == baseline, "Clearing text did not restore blank GPU pixels")
    row["fixed_steps"] = verify_extended(cdp, evidence, row, kind, current) if extended else current


def verify(args, out):
    bundle = args.bundle.resolve(strict=True)
    web.require(not out.is_relative_to(bundle), "Output must be outside the served site")
    manifest_path = bundle / web.MANIFEST
    manifest = web.load(manifest_path)
    web.require(manifest["target"] == "web-wasm" and not manifest.get("script_entry"), "Expected a scriptless WebGPU site")
    features = manifest["engine_features"]
    web.require("font" in features and "font-assets" not in features, f"Expected browser font backend: {features}")
    files = [Path(entry["path"].lower()).name for entry in manifest["files"]]
    scene_files = {name for name in files if ".mscene." in name}
    web.require(scene_files == {"browserfont.mscene.bin", "browserfont.mscene.bin.meta"}
                and not any(name.removesuffix(".meta") == "fontsettings.ron" or name.removesuffix(".meta").endswith(
                    (".ttf", ".ttc", ".otf", ".otc", ".woff", ".woff2")) for name in files),
                "Fixture contains a custom font, font settings or another scene")
    browser = web.browser_path(args.browser)
    web.require(browser.name.lower() in ("msedge.exe", "msedge", "microsoft-edge"), "Pass a Microsoft Edge executable")
    out.mkdir(parents=True, exist_ok=False)
    receipt = {"bundle": str(bundle), "manifest_sha256": web.sha(manifest_path), "wasm_sha256": web.sha(bundle / web.WASM),
               "roi": ROI, "viewport": VIEWPORT, "samples": SAMPLES, "extended": args.extended, "engine_features": features, "cases": []}
    if args.extended:
        receipt["extra_rois"] = {"wrap": WRAP_ROI, "rich": RICH_ROI, "digits": DIGIT_ROI}
    for kind in ("offscreen", "dom"):
        evidence = out / kind
        evidence.mkdir()
        row = {"backend": kind, "status": "failed"}
        receipt["cases"].append(row)
        try:
            with tempfile.TemporaryDirectory(prefix="edge-profile-", dir=out, ignore_cleanup_errors=True) as profile:
                source = CANVAS_PROBE.replace("FORCE_DOM", json.dumps(kind == "dom"))
                launch = web.visit(browser, Path(profile), bundle, VIEWPORT, args.timeout, evidence, row, False,
                    before_navigate=lambda cdp, _url: cdp.call("Page.addScriptToEvaluateOnNewDocument", {"source": source}),
                    after_ready=lambda cdp, state: verify_ready(cdp, state, evidence, row, kind, args.extended))
                web.require(launch["report"]["status"] == "Ready", f"Player boot failed: {launch['report']}")
            row["status"] = "passed"
        except (OSError, ValueError, KeyError, TypeError) as exc:
            row["error"] = str(exc)
            print(f"{kind}: {exc}", file=sys.stderr)
    receipt["exit"] = int(any(row["status"] != "passed" for row in receipt["cases"]))
    web.save(out / "receipt.json", receipt)
    return receipt["exit"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    fixture = actions.add_parser("fixture", help="Generate a standalone RON project")
    fixture.add_argument("--project", type=Path, help="Defaults to project or project-final for --extended")
    fixture.add_argument("--extended", action="store_true", help="Add wrap, rich text and changing numbers")
    browser = actions.add_parser("verify", help="Render an already exported site in Edge")
    browser.add_argument("--bundle", type=Path, required=True)
    browser.add_argument("--browser", required=True, help="Path to Microsoft Edge (msedge.exe)")
    browser.add_argument("--timeout", type=float, default=90, help="Deadline in seconds per mode")
    browser.add_argument("--out", type=Path, default=ARTIFACTS / "runs" / uuid.uuid4().hex)
    browser.add_argument("--extended", action="store_true", help="Verify all cases from the extended fixture")
    args = parser.parse_args()
    try:
        if args.action == "fixture":
            path = (args.project or ARTIFACTS / ("project-final" if args.extended else "project")).resolve()
        else:
            path = args.out.resolve()
        root = ARTIFACTS.resolve()
        web.require(path.is_relative_to(root) and path != root, f"Output must be below {root}")
        if args.action == "fixture":
            web.require(not path.exists(), f"Project directory already exists: {path}")
            generate(path, args.extended)
            print(f"Project: {path}")
            return 0
        web.require(math.isfinite(args.timeout) and args.timeout > 0, "Timeout must be positive and finite")
        result = verify(args, path)
        print(f"Receipt: {path / 'receipt.json'}")
        return result
    except (OSError, ValueError, KeyError, TypeError) as exc:
        print(exc, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())

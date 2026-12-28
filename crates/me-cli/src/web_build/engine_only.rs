//! Standalone Web engine artifact builder (`me-cli build-engine --target web-wasm`).

use super::{
    Profile, WasmOptLevel, WebBuildError, WebOptLevel,
    features::{EnginePreset, parse_feature_csv, resolve_features},
    resolve_output,
};
use crate::toolchain_check::{BINDINGS_JS, BINDINGS_WASM, WebToolchain};
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, write::GzEncoder};
use me_project::StagingDir;
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(crate) const USAGE: &str = "me-cli build-engine --target web-wasm [--preset full|game-3d|game-2d|minimal-scene|render-core] [--features <csv>] [--without <csv>] [--single-js] [--release | --debug] [--opt-level z|s] [--wasm-opt auto|Oz|Os|O2|O3|off] --out <dir|file.js|file.mjs>";

const RENDER_CORE_JS: &str = "pkg/me_web_render_core.js";
const RENDER_CORE_WASM: &str = "pkg/me_web_render_core_bg.wasm";

#[derive(Debug)]
struct EngineBuildOptions {
    preset: EnginePreset,
    explicit_features: Vec<String>,
    without_features: Vec<String>,
    features_only: bool,
    single_js: bool,
    profile: Profile,
    opt_level: WebOptLevel,
    wasm_opt: WasmOptLevel,
    output: PathBuf,
}

impl EngineBuildOptions {
    fn parse(args: &[String]) -> Result<Self, WebBuildError> {
        let invalid = |msg: String| WebBuildError::new(2, "InvalidCliArguments", msg, USAGE);
        let mut target_seen = false;
        let mut preset: Option<EnginePreset> = None;
        let mut explicit_features = Vec::new();
        let mut without_features = Vec::new();
        let mut single_js = false;
        let mut profile: Option<Profile> = None;
        let mut opt_level: Option<WebOptLevel> = None;
        let mut wasm_opt: Option<WasmOptLevel> = None;
        let mut output: Option<PathBuf> = None;

        let mut iter = args.iter();
        while let Some(flag) = iter.next() {
            match flag.as_str() {
                "--target" | "--preset" | "--features" | "--without" | "--opt-level" | "--wasm-opt" | "--out" => {
                    let value = iter
                        .next()
                        .filter(|v| !v.starts_with("--"))
                        .ok_or_else(|| invalid(format!("{flag} requires a value")))?;
                    match flag.as_str() {
                        "--target" if !target_seen && crate::export::ExportTarget::parse(value) == Ok(crate::export::ExportTarget::WebWasm) => {
                            target_seen = true;
                        }
                        "--preset" if preset.is_none() => {
                            let parsed = EnginePreset::parse(value)
                                .ok_or_else(|| invalid(format!("invalid --preset {value:?}")))?;
                            if parsed == EnginePreset::Auto {
                                return Err(invalid("--preset auto requires a project; use full, game-3d, game-2d, minimal-scene or render-core".into()));
                            }
                            preset = Some(parsed);
                        }
                        "--features" => {
                            explicit_features.extend(parse_feature_csv(value).map_err(invalid)?);
                        }
                        "--without" => {
                            without_features.extend(parse_feature_csv(value).map_err(invalid)?);
                        }
                        "--opt-level" if opt_level.is_none() => {
                            opt_level = Some(
                                WebOptLevel::parse(value)
                                    .ok_or_else(|| invalid(format!("invalid --opt-level {value:?} (expected z or s)")))?,
                            );
                        }
                        "--wasm-opt" if wasm_opt.is_none() => {
                            wasm_opt = Some(
                                WasmOptLevel::parse(value)
                                    .ok_or_else(|| invalid(format!("invalid --wasm-opt {value:?}")))?,
                            );
                        }
                        "--out" if output.is_none() => output = Some(PathBuf::from(value)),
                        _ => return Err(invalid(format!("duplicate or invalid {flag}"))),
                    }
                }
                "--single-js" if !single_js => single_js = true,
                "--release" | "--debug" if profile.is_none() => {
                    profile = Some(if flag == "--release" { Profile::Release } else { Profile::Debug });
                }
                "--release" | "--debug" => {
                    return Err(WebBuildError::new(
                        2,
                        "MutuallyExclusiveProfileFlags",
                        "multiple build profile flags",
                        "Pass exactly one of --release or --debug.",
                    ));
                }
                _ => return Err(invalid(format!("unknown build-engine argument {flag:?}"))),
            }
        }

        if !target_seen {
            return Err(invalid("--target web-wasm is required".into()));
        }
        let output = output.ok_or_else(|| WebBuildError::new(2, "MissingOutDir", "--out is required", USAGE))?;
        if single_js && !matches!(output.extension().and_then(|ext| ext.to_str()), Some("js" | "mjs")) {
            return Err(invalid("--single-js requires a .js or .mjs file as --out".into()));
        }
        let features_only = preset.is_none() && !explicit_features.is_empty();
        let resolved_preset = preset.unwrap_or(EnginePreset::Full);
        if resolved_preset == EnginePreset::RenderCore && (!explicit_features.is_empty() || !without_features.is_empty()) {
            return Err(invalid("--preset render-core has no optional features; omit --features and --without".into()));
        }

        Ok(Self {
            preset: resolved_preset,
            explicit_features,
            without_features,
            features_only,
            single_js,
            profile: profile.unwrap_or(Profile::Release),
            opt_level: opt_level.unwrap_or(WebOptLevel::Z),
            wasm_opt: wasm_opt.unwrap_or(WasmOptLevel::Auto),
            output,
        })
    }

    fn effective_features(&self) -> Vec<String> {
        if self.preset == EnginePreset::RenderCore {
            return Vec::new();
        }
        let base_preset = if self.features_only {
            EnginePreset::Auto
        } else {
            self.preset
        };
        resolve_features(base_preset, &self.explicit_features, &self.without_features, &BTreeSet::new())
    }
}

pub(crate) fn run(args: &[String]) -> Result<(), WebBuildError> {
    let options = EngineBuildOptions::parse(args)?;
    let output = resolve_output(&options.output).map_err(WebBuildError::io)?;
    let features = options.effective_features();
    let toolchain = WebToolchain::probe()?;

    let parent = if options.single_js {
        output.parent().ok_or_else(|| WebBuildError::io("missing output parent"))?.to_path_buf()
    } else {
        fs::create_dir_all(&output).map_err(WebBuildError::io)?;
        output.clone()
    };
    fs::create_dir_all(&parent).map_err(WebBuildError::io)?;
    let stage = StagingDir::new(&parent).map_err(WebBuildError::io)?;

    let (js_rel, wasm_rel, applied_opt) = if options.preset == EnginePreset::RenderCore {
        let wasm = toolchain.compile_package(
            "me-web-render-core",
            "me_web_render_core.wasm",
            options.profile,
            options.opt_level,
            None,
        )?;
        let opt = toolchain.bindings_for(
            &wasm,
            stage.path(),
            "me_web_render_core",
            RENDER_CORE_JS,
            RENDER_CORE_WASM,
            &["WebRenderCore"],
            options.profile,
            options.wasm_opt,
        )?;
        (RENDER_CORE_JS, RENDER_CORE_WASM, opt)
    } else {
        let wasm = toolchain.compile(options.profile, options.opt_level, Some(&features))?;
        let opt = toolchain.bindings(&wasm, stage.path(), options.profile, options.wasm_opt)?;
        (BINDINGS_JS, BINDINGS_WASM, opt)
    };

    let glue = fs::read_to_string(stage.path().join(js_rel)).map_err(WebBuildError::io)?;
    let wasm_bytes = fs::read(stage.path().join(wasm_rel)).map_err(WebBuildError::io)?;
    let wasm_gz = gzip_bytes(&wasm_bytes, options.profile)?;

    if options.single_js {
        let module = if options.preset == EnginePreset::RenderCore {
            encode_render_core_single_js(&glue, &wasm_bytes, &wasm_gz)?
        } else {
            encode_player_single_js(&glue, &wasm_bytes, &wasm_gz)?
        };
        me_project::atomic_bytes_checked(&output, stage.path(), module.as_bytes(), output.exists(), || Ok(())).map_err(WebBuildError::io)?;
        println!(
            "Built Web engine ES module ({}) at {} ({} bytes; wasm {} B, gzip {} B, opt={})",
            options.preset.slug(),
            output.display(),
            module.len(),
            wasm_bytes.len(),
            wasm_gz.len(),
            applied_opt.unwrap_or("none"),
        );
    } else {
        let pkg_out = output.join("pkg");
        fs::create_dir_all(&pkg_out).map_err(WebBuildError::io)?;
        let js_name = Path::new(js_rel).file_name().expect("js filename");
        let wasm_name = Path::new(wasm_rel).file_name().expect("wasm filename");
        fs::copy(stage.path().join(js_rel), pkg_out.join(js_name)).map_err(WebBuildError::io)?;
        fs::copy(stage.path().join(wasm_rel), pkg_out.join(wasm_name)).map_err(WebBuildError::io)?;
        if options.preset == EnginePreset::RenderCore {
            fs::write(output.join("index.html"), render_core_demo_html()).map_err(WebBuildError::io)?;
        }
        let manifest = serde_json::json!({
            "schema_version": 1,
            "target": "web-wasm",
            "preset": options.preset.slug(),
            "features": features,
            "profile": options.profile.name(),
            "wasm_opt": applied_opt,
            "js_file": js_rel,
            "wasm_file": wasm_rel,
            "js_bytes": glue.len(),
            "wasm_bytes": wasm_bytes.len(),
            "wasm_gzip_bytes": wasm_gz.len(),
        });
        fs::write(
            output.join("mengine-engine-manifest.json"),
            serde_json::to_vec_pretty(&manifest).map_err(WebBuildError::io)?,
        )
        .map_err(WebBuildError::io)?;
        println!(
            "Built Web engine package ({}) at {} (wasm {} B, gzip {} B, opt={})",
            options.preset.slug(),
            output.display(),
            wasm_bytes.len(),
            wasm_gz.len(),
            applied_opt.unwrap_or("none"),
        );
    }
    Ok(())
}

fn gzip_bytes(bytes: &[u8], profile: Profile) -> Result<Vec<u8>, WebBuildError> {
    let level = if profile == Profile::Release {
        Compression::default()
    } else {
        Compression::fast()
    };
    let mut encoder = GzEncoder::new(Vec::new(), level);
    encoder.write_all(bytes).map_err(WebBuildError::io)?;
    encoder.finish().map_err(WebBuildError::io)
}

fn adapt_glue_for_single_js(glue: &str) -> Result<String, WebBuildError> {
    if glue.contains("export { initSync, __wbg_init as default };") {
        return Ok(glue.replace(
            "export { initSync, __wbg_init as default };",
            "export { initSync };\nconst __me_wbg_init = __wbg_init;",
        ));
    }
    if glue.contains("export default __wbg_init;") {
        return Ok(glue.replace("export default __wbg_init;", "const __me_wbg_init = __wbg_init;"));
    }
    Err(WebBuildError::io("unexpected wasm-bindgen glue: missing `__wbg_init` default export"))
}

fn wasm_payload_block(wasm_bytes: &[u8], wasm_gz: &[u8]) -> String {
    let (compressed, payload) = if wasm_gz.len() < wasm_bytes.len() {
        (true, wasm_gz)
    } else {
        (false, wasm_bytes)
    };
    let mut encoded = String::with_capacity(payload.len().div_ceil(3) * 4);
    STANDARD.encode_string(payload, &mut encoded);
    format!(
        r#"const __ME_WASM_GZIP = {compressed};
const __ME_WASM_B64 = "{encoded}";
async function __me_decode_wasm() {{
  const bin = atob(__ME_WASM_B64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  if (!__ME_WASM_GZIP) return bytes.buffer;
  if (typeof DecompressionStream !== "function") {{
    throw new Error("Browser lacks DecompressionStream('gzip') support");
  }}
  const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"));
  return await new Response(stream).arrayBuffer();
}}
let __me_init_promise = null;
async function __me_ensure_init() {{
  if (!__me_init_promise) {{
    __me_init_promise = __me_decode_wasm().then((buf) => __me_wbg_init({{ module_or_path: buf }}));
  }}
  return __me_init_promise;
}}
"#
    )
}

pub(crate) fn encode_render_core_single_js(
    glue: &str,
    wasm_bytes: &[u8],
    wasm_gz: &[u8],
) -> Result<String, WebBuildError> {
    let adapted = adapt_glue_for_single_js(glue)?;
    let mut out = String::with_capacity(adapted.len() + wasm_gz.len() * 2 + 1024);
    out.push_str("// MEngine WebRenderCore self-contained ES module\n");
    out.push_str(&adapted);
    out.push('\n');
    out.push_str(&wasm_payload_block(wasm_bytes, wasm_gz));
    out.push_str(
        r#"export async function initRenderCore() {
  return await __me_ensure_init();
}
export async function createRenderCore(canvas) {
  await __me_ensure_init();
  return await WebRenderCore.create(canvas);
}
"#,
    );
    if !glue.contains("export class WebRenderCore") && !glue.contains("export { WebRenderCore") {
        out.push_str("export { WebRenderCore };\n");
    }
    Ok(out)
}

pub(crate) fn encode_player_single_js(
    glue: &str,
    wasm_bytes: &[u8],
    wasm_gz: &[u8],
) -> Result<String, WebBuildError> {
    let adapted = adapt_glue_for_single_js(glue)?;
    let mut out = String::with_capacity(adapted.len() + wasm_gz.len() * 2 + 1024);
    out.push_str("// MEngine WebPlayer pure engine self-contained ES module\n");
    out.push_str(&adapted);
    out.push('\n');
    out.push_str(&wasm_payload_block(wasm_bytes, wasm_gz));
    out.push_str(
        r#"export async function initEngine() {
  return await __me_ensure_init();
}
"#,
    );
    Ok(out)
}

fn render_core_demo_html() -> &'static str {
    r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>MEngine WebRenderCore Demo</title>
  <style>
    html, body { margin: 0; height: 100%; background: #10141c; overflow: hidden; }
    canvas { display: block; width: 100vw; height: 100vh; }
  </style>
</head>
<body>
  <canvas id="me-canvas" width="960" height="540"></canvas>
  <script type="module">
    import init, { WebRenderCore } from "./pkg/me_web_render_core.js";
    await init();
    const canvas = document.getElementById("me-canvas");
    const core = await WebRenderCore.create(canvas);
    const resize = () => core.resize(window.innerWidth, window.innerHeight);
    resize();
    window.addEventListener("resize", resize);
    core.set_camera(new Float32Array([2.6, 2.0, 3.2]), new Float32Array([0, 0.2, 0]), 48, 0.1, 100, new Float32Array([0.08, 0.11, 0.16, 1.0]));
    core.set_directional_light(new Float32Array([-0.5, -0.9, -0.4]), new Float32Array([1.0, 0.96, 0.88]), 3.5, true);
    core.set_environment(0.8, 0.9, 0.0);
    const box = core.create_box_mesh();
    const plane = core.create_plane_mesh();
    const cube = core.spawn_mesh(box, new Float32Array([0.85, 0.35, 0.28, 1.0]), 0.35, 0.35, 0);
    const floor = core.spawn_mesh(plane, new Float32Array([0.45, 0.48, 0.54, 1.0]), 0.05, 0.85, 0);
    core.set_transform(floor, new Float32Array([0, -0.55, 0]), new Float32Array([0, 0, 0, 1]), new Float32Array([0.6, 1, 0.6]));
    const start = performance.now();
    const frame = () => {
      const t = (performance.now() - start) * 0.001;
      const half = t * 0.4;
      core.set_transform(cube, new Float32Array([0, 0.15, 0]), new Float32Array([0, Math.sin(half), 0, Math.cos(half)]), new Float32Array([1, 1, 1]));
      core.render_frame();
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  </script>
</body>
</html>
"#
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_engine_build_options_handles_presets_features_and_guards() {
        let opts = EngineBuildOptions::parse(&[
            "--target".into(), "web-wasm".into(),
            "--preset".into(), "render-core".into(),
            "--single-js".into(),
            "--out".into(), "dist/render-core.js".into(),
        ])
        .unwrap();
        assert_eq!(opts.preset, EnginePreset::RenderCore);
        assert!(opts.single_js);
        assert!(opts.effective_features().is_empty());

        let custom = EngineBuildOptions::parse(&[
            "--target".into(), "web-wasm".into(),
            "--features".into(), "image-png,font".into(),
            "--out".into(), "dist/engine".into(),
        ])
        .unwrap();
        assert!(custom.features_only);
        assert_eq!(custom.effective_features(), vec!["font", "image-png", "ui"]);

        // Auto preset is rejected for project-less build-engine.
        assert!(
            EngineBuildOptions::parse(&[
                "--target".into(), "web-wasm".into(),
                "--preset".into(), "auto".into(),
                "--out".into(), "dist/engine".into(),
            ])
            .is_err()
        );
        // RenderCore rejects optional features.
        assert!(
            EngineBuildOptions::parse(&[
                "--target".into(), "web-wasm".into(),
                "--preset".into(), "render-core".into(),
                "--features".into(), "audio".into(),
                "--out".into(), "dist/rc".into(),
            ])
            .is_err()
        );
        // Single JS requires .js / .mjs output extension.
        assert!(
            EngineBuildOptions::parse(&[
                "--target".into(), "web-wasm".into(),
                "--single-js".into(),
                "--out".into(), "dist/engine".into(),
            ])
            .is_err()
        );
    }

    #[test]
    fn render_core_single_js_embeds_gzip_and_avoids_duplicate_exports() {
        let glue = "export class WebRenderCore { static async create(c) { return c; } }\nasync function __wbg_init(arg) { return arg; }\nexport default __wbg_init;\n";
        let mut wasm = b"\0asm\x01\0\0\0".to_vec();
        wasm.extend(std::iter::repeat_n(b'A', 2048));
        let gz = gzip_bytes(&wasm, Profile::Release).unwrap();
        assert!(gz.len() < wasm.len());
        let js = encode_render_core_single_js(glue, &wasm, &gz).unwrap();
        assert!(js.contains("DecompressionStream(\"gzip\")"));
        assert!(js.contains("export async function createRenderCore(canvas)"));
        assert!(js.contains("const __me_wbg_init = __wbg_init;"));
        assert!(!js.contains("export default __wbg_init;"));
        assert_eq!(js.matches("export class WebRenderCore").count(), 1);
        assert!(!js.contains("export { WebRenderCore };"));
        assert!(js.contains("const __ME_WASM_GZIP = true;"));

        let player_js = encode_player_single_js(glue, &wasm, &gz).unwrap();
        assert!(player_js.contains("export async function initEngine()"));
    }
}

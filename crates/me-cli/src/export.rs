//! M6 cross-platform export targets (`web-wasm` WebGPU shell + `android` Gradle/NDK scaffold).

use crate::build_cmd::{BuildError, copy_asset_with_meta, copy_scene_assets};
use crate::cook::CookSummary;
use crate::sprite_normals::SpritePayload;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportTarget {
    Windows,
    WebWasm,
    Android,
}

impl ExportTarget {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "windows" | "win64" | "native" => Ok(Self::Windows),
            "web" | "web-wasm" | "wasm" => Ok(Self::WebWasm),
            "android" | "android-arm64" => Ok(Self::Android),
            other => Err(format!(
                "unsupported target `{other}` (expected: windows, web-wasm, android)"
            )),
        }
    }
}

#[derive(Serialize)]
struct AssetFileHash {
    path: String,
    bytes: u64,
    blake3: String,
}

#[derive(Serialize)]
struct WebManifest {
    project: String,
    engine_version: String,
    target: &'static str,
    graphics_api: &'static str,
    startup_scene: String,
    files: Vec<AssetFileHash>,
}

#[derive(Serialize)]
struct AndroidAssetIndex {
    schema_version: u32,
    startup_scene: String,
    files: Vec<AssetFileHash>,
}

/// Export a self-contained WebGPU/WebGL2 browser package with BLAKE3 integrity manifest.
pub fn export_web_wasm(project_dir: &Path, out_dir: &Path) -> Result<(CookSummary, PathBuf), BuildError> {
    let (summary, payload) = SpritePayload::cook(project_dir)?;
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    stage_export_assets(project_dir, out_dir, &summary, &payload)?;

    let project_name = project_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("MEngineWebApp")
        .to_string();

    let index_html = format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>{project_name} — MEngine v2 WebGPU</title>
  <style>
    html,body,#me-canvas{{margin:0;width:100%;height:100%;background:#0e1016;color:#e4e8f0;font-family:system-ui,sans-serif;overflow:hidden;}}
    #me-hud{{position:fixed;left:12px;top:12px;padding:8px 12px;border-radius:8px;background:rgba(16,20,28,.82);font-size:12px;}}
  </style>
</head>
<body>
  <canvas id="me-canvas"></canvas>
  <div id="me-hud">Booting MEngine v2 WebGPU…</div>
  <script type="module" src="./mengine-web-host.js"></script>
</body>
</html>
"#
    );
    std::fs::write(out_dir.join("index.html"), index_html).map_err(|e| e.to_string())?;

    let host_js = r#"// MEngine v2 WebGPU / WebGL2 runtime host bootstrap
export async function bootMEngineWeb() {
  const hud = document.getElementById("me-hud");
  const hasWebGpu = typeof navigator !== "undefined" && !!navigator.gpu;
  const manifest = await fetch("./mengine-web-manifest.json").then((r) => r.json());
  if (hud) {
    hud.textContent = `${manifest.project} · API=${hasWebGpu ? "WebGPU" : "WebGL2-Fallback"} · Files=${manifest.files.length}`;
  }
  return { hasWebGpu, manifest };
}
bootMEngineWeb();
"#;
    std::fs::write(out_dir.join("mengine-web-host.js"), host_js).map_err(|e| e.to_string())?;

    let manifest_path = out_dir.join("mengine-web-manifest.json");
    let manifest = WebManifest {
        project: project_name,
        engine_version: "2.0.0-alpha.0".into(),
        target: "web-wasm",
        graphics_api: "webgpu-with-webgl2-fallback",
        startup_scene: payload.authored.startup.to_string_lossy().replace('\\', "/"),
        files: asset_hashes(out_dir, &manifest_path)?,
    };
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    std::fs::write(&manifest_path, json).map_err(|e| e.to_string())?;
    Ok((summary, manifest_path))
}

/// Export a clean Android NDK/Gradle project shell ready for `cargo-ndk` + Vulkan/GLES3 packaging.
pub fn export_android(project_dir: &Path, out_dir: &Path) -> Result<(CookSummary, PathBuf), BuildError> {
    let (summary, payload) = SpritePayload::cook(project_dir)?;
    let app_src = out_dir.join("app").join("src").join("main");
    let kotlin_dir = app_src.join("java").join("dev").join("mengine").join("player");
    let assets_dir = app_src.join("assets/mengine");
    std::fs::create_dir_all(&kotlin_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&assets_dir).map_err(|e| e.to_string())?;

    stage_export_assets(project_dir, &assets_dir, &summary, &payload)?;
    let index_path = assets_dir.join("asset-index.ron");
    let index = AndroidAssetIndex {
        schema_version: 1,
        startup_scene: payload.authored.startup.to_string_lossy().replace('\\', "/"),
        files: asset_hashes(&assets_dir, &index_path)?,
    };
    me_project::atomic_ron(&index_path, &index, true).map_err(|error| error.to_string())?;

    let project_name = project_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("MEngineAndroid")
        .to_string();

    let android_manifest = format!(
        r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="dev.mengine.player">
  <uses-feature android:glEsVersion="0x00030000" android:required="true" />
  <application android:label="{project_name}">
    <activity android:name=".MainActivity" android:exported="true" android:configChanges="orientation|screenSize|keyboardHidden">
      <intent-filter>
        <action android:name="android.intent.action.MAIN" />
        <category android:name="android.intent.category.LAUNCHER" />
      </intent-filter>
    </activity>
  </application>
</manifest>
"#
    );
    let manifest_path = app_src.join("AndroidManifest.xml");
    std::fs::write(&manifest_path, android_manifest).map_err(|e| e.to_string())?;

    let main_activity = r#"package dev.mengine.player

import android.app.Activity
import android.os.Bundle
import android.view.SurfaceHolder
import android.view.SurfaceView

class MainActivity : Activity(), SurfaceHolder.Callback {
    companion object {
        init { System.loadLibrary("me_player") }
    }
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val view = SurfaceView(this)
        view.holder.addCallback(this)
        setContentView(view)
    }
    override fun surfaceCreated(holder: SurfaceHolder) {}
    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}
    override fun surfaceDestroyed(holder: SurfaceHolder) {}
}
"#;
    std::fs::write(kotlin_dir.join("MainActivity.kt"), main_activity).map_err(|e| e.to_string())?;

    let gradle = format!(
        "// MEngine v2 Android Gradle build descriptor for {project_name}\n// Build native lib: cargo ndk -t arm64-v8a -o app/src/main/jniLibs build --release -p me-player\n"
    );
    std::fs::write(out_dir.join("app").join("build.gradle.kts"), gradle)
        .map_err(|e| e.to_string())?;
    Ok((summary, manifest_path))
}

fn stage_export_assets(project: &Path, output: &Path, summary: &CookSummary, payload: &SpritePayload) -> Result<(), BuildError> {
    let scene_dir = payload.authored.scene_dir.as_path();
    copy_scene_assets(&project.join(scene_dir), &output.join(scene_dir))?;
    let scripts = project.join("scripts");
    if scripts.is_dir() { copy_dir(&scripts, &output.join("scripts"))?; }
    let startup = &payload.authored.startup;
    if !startup.starts_with(scene_dir) { copy_asset_with_meta(&project.join(startup), &output.join(startup))?; }
    payload.stage(project, output, summary)
}

fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else if from.is_file() {
            std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn asset_hashes(root: &Path, index: &Path) -> Result<Vec<AssetFileHash>, String> {
    let mut files = Vec::new();
    collect_hashes(root, root, index, &mut files)?;
    files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn collect_hashes(root: &Path, dir: &Path, index: &Path, out: &mut Vec<AssetFileHash>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_hashes(root, &p, index, out)?;
        } else if p.is_file() && p != index {
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
            let hash = blake3::hash(&bytes).to_hex().to_string();
            out.push(AssetFileHash {
                path: rel,
                bytes: bytes.len() as u64,
                blake3: hash,
            });
        }
    }
    Ok(())
}

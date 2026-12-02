//! Build target names and Android Gradle/NDK export.

use crate::{font_pack::FontPack, package_scenes::PackageScenes};
use crate::cook::CookSummary;
use crate::sprite_normals::SpritePayload;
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

pub fn export_android(project_dir: &Path, out_dir: &Path) -> Result<(CookSummary, PathBuf), String> {
    let scenes = PackageScenes::read(project_dir, true)?;
    let fonts = FontPack::collect(project_dir, true, scenes.iter())?;
    let (mut summary, payload) = SpritePayload::cook(project_dir, &scenes, false).map_err(String::from)?;
    summary.fonts_packaged = fonts.count();
    summary.font_bytes = fonts.bytes();
    let app_src = out_dir.join("app").join("src").join("main");
    let kotlin_dir = app_src.join("java").join("dev").join("mengine").join("player");
    let assets_dir = app_src.join("assets");
    std::fs::create_dir_all(&kotlin_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&assets_dir).map_err(|e| e.to_string())?;

    stage_export_assets(project_dir, &assets_dir, &summary, &payload, &scenes)?;
    fonts.stage(&assets_dir)?;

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

fn stage_export_assets(project: &Path, output: &Path, summary: &CookSummary, payload: &SpritePayload, scenes: &PackageScenes) -> Result<(), String> {
    let scripts = project.join("scripts");
    if scripts.is_dir() { copy_dir(&scripts, &output.join("scripts"))?; }
    scenes.archive(project, output)?;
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

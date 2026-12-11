use super::{AndroidBuildError, AndroidToolchain, Result, process::{absolute, command, home, run}};
use me_project::cache_paths::to_display_path;
use std::{env, fs, io, path::{Path, PathBuf}};

const KEY_HINT: &str = "Use a writable PKCS12 debug keystore with alias androiddebugkey and password android, or unset ME_ANDROID_DEBUG_KEYSTORE.";
const ALIGN_HINT: &str = "Use SDK Build-Tools 35.0.0 and keep native libraries uncompressed with 16 KB ZIP alignment.";
const SIGN_HINT: &str = "Check the Android debug keystore and rerun with SDK Build-Tools 35.0.0.";

pub(super) fn align_and_sign(tools: &AndroidToolchain, gradle: &Path, unsigned: &Path, apk: &Path) -> Result<()> {
    let key = debug_key(tools, gradle)?;
    let aligned = apk.with_extension("aligned.apk");
    run(command(&tools.zipalign).args(["-P", "16", "-f", "4"]).arg(unsigned).arg(&aligned), 5, "ApkZipalignFailed", ALIGN_HINT)?;
    // Java's file canonicalization rejects Windows verbatim paths from the staging directory.
    let mut sign = command(&tools.apksigner);
    tools.java_env(&mut sign);
    sign.args(["sign", "--ks"]).arg(to_display_path(&key)).args([
        "--ks-pass", "pass:android", "--key-pass", "pass:android", "--ks-key-alias", "androiddebugkey",
        "--v1-signer-name", "CERT", "--v1-signing-enabled", "true", "--v2-signing-enabled", "true",
        "--v3-signing-enabled", "false", "--v4-signing-enabled", "false", "--out",
    ]).arg(to_display_path(apk)).arg(to_display_path(&aligned));
    run(&mut sign, 5, "ApkSignVerifyFailed", SIGN_HINT)?;
    run(command(&tools.zipalign).args(["-c", "-P", "16", "-v", "4"]).arg(apk), 5, "ApkZipalignFailed", ALIGN_HINT)?;
    let mut verify = command(&tools.apksigner);
    tools.java_env(&mut verify);
    // Include a platform that only supports v1 so apksig exercises both schemes.
    let output = run(verify.args(["verify", "--verbose", "--min-sdk-version", "23"]).arg(to_display_path(apk)), 5, "ApkSignVerifyFailed", SIGN_HINT)?;
    for required in ["Verified using v1 scheme (JAR signing): true", "Verified using v2 scheme (APK Signature Scheme v2): true"] {
        if !output.lines().any(|line| line.trim() == required) {
            return Err(AndroidBuildError::new(5, "ApkSignVerifyFailed", format!("apksigner did not report {required}"), SIGN_HINT));
        }
    }
    fs::OpenOptions::new().write(true).open(apk).and_then(|file| file.sync_all()).map_err(AndroidBuildError::io)?;
    Ok(())
}

fn debug_key(tools: &AndroidToolchain, gradle: &Path) -> Result<PathBuf> {
    let fail = |error: io::Error| AndroidBuildError::new(5, "DebugKeystoreGenFailed", error, KEY_HINT);
    let generated = gradle.join("debug.keystore");
    let target = env::var_os("ME_ANDROID_DEBUG_KEYSTORE").filter(|value| !value.is_empty()).map(|path| absolute(Path::new(&path)))
        .or_else(|| home().map(|home| home.join(".android/debug.keystore")).filter(|key| key.is_file()))
        .unwrap_or(generated);
    if target.is_file() { return Ok(target); }
    let parent = target.parent().expect("absolute debug keystore path");
    fs::create_dir_all(parent).map_err(fail)?;
    let pending = me_project::StagingDir::new(parent)
        .map_err(|error| AndroidBuildError::new(5, "DebugKeystoreGenFailed", error, KEY_HINT))?;
    let key = pending.path().join("debug.keystore");
    run(command(&tools.keytool).args(["-genkeypair", "-keystore"]).arg(to_display_path(&key)).args([
        "-storetype", "PKCS12", "-storepass", "android", "-keypass", "android", "-alias", "androiddebugkey",
        "-keyalg", "RSA", "-keysize", "2048", "-sigalg", "SHA256withRSA", "-validity", "10950",
        "-dname", "CN=Android Debug,O=Android,C=US", "-noprompt",
    ]), 5, "DebugKeystoreGenFailed", KEY_HINT)?;
    // Publishing the complete file without replacing an independently generated key preserves install identity.
    match fs::hard_link(&key, &target) {
        Ok(()) => Ok(target),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && target.is_file() => Ok(target),
        Err(error) => Err(fail(error)),
    }
}

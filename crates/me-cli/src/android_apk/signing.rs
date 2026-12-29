use super::{AndroidBuildError, AndroidToolchain, Result, process::{absolute, command, home, run}};
use me_project::cache_paths::to_display_path;
use std::{env, ffi::OsString, fs, io, path::{Path, PathBuf}, process::{Command, Stdio}};

const KEY_HINT: &str = "Use a writable PKCS12 debug keystore with alias androiddebugkey and password android, or unset ME_ANDROID_DEBUG_KEYSTORE.";
const ALIGN_HINT: &str = "Use SDK Build-Tools 35.0.0 and keep native libraries uncompressed with 16 KB ZIP alignment.";
const DEBUG_SIGN_HINT: &str = "Check the Android debug keystore and rerun with SDK Build-Tools 35.0.0.";
const RELEASE_KEYSTORE: &str = "ME_ANDROID_RELEASE_KEYSTORE";
const RELEASE_KEY_ALIAS: &str = "ME_ANDROID_RELEASE_KEY_ALIAS";
const RELEASE_STORE_PASSWORD: &str = "ME_ANDROID_RELEASE_STORE_PASSWORD";
const RELEASE_KEY_PASSWORD: &str = "ME_ANDROID_RELEASE_KEY_PASSWORD";
pub(super) const RELEASE_ENV: [&str; 4] = [RELEASE_KEYSTORE, RELEASE_KEY_ALIAS, RELEASE_STORE_PASSWORD, RELEASE_KEY_PASSWORD];
const RELEASE_HINT: &str = "Set ME_ANDROID_RELEASE_KEYSTORE to an existing keystore and provide ME_ANDROID_RELEASE_KEY_ALIAS, ME_ANDROID_RELEASE_STORE_PASSWORD and ME_ANDROID_RELEASE_KEY_PASSWORD.";
const SIGN_CODE: &str = "ApkSignVerifyFailed";
const REQUIRED_SCHEMES: [&str; 2] = ["Verified using v1 scheme (JAR signing): true", "Verified using v2 scheme (APK Signature Scheme v2): true"];

pub(super) struct ReleaseSigning {
    keystore: PathBuf,
    alias: OsString,
    store_password: OsString,
    key_password: OsString,
}

impl ReleaseSigning {
    pub(super) fn load() -> Result<Self> {
        Self::read(env::var_os)
    }

    fn read(get: impl Fn(&'static str) -> Option<OsString>) -> Result<Self> {
        let required = |name| get(name).filter(|value| !value.is_empty()).ok_or_else(|| {
            AndroidBuildError::new(4, "AndroidReleaseSigningConfig", format!("{name} is required for an Android Release APK"), RELEASE_HINT)
        });
        let keystore = absolute(Path::new(&required(RELEASE_KEYSTORE)?));
        let alias = required(RELEASE_KEY_ALIAS)?;
        let store_password = required(RELEASE_STORE_PASSWORD)?;
        let key_password = required(RELEASE_KEY_PASSWORD)?;
        if !keystore.is_file() {
            return Err(AndroidBuildError::new(4, "AndroidReleaseSigningConfig", format!("{RELEASE_KEYSTORE} must point to an existing file"), RELEASE_HINT));
        }
        Ok(Self { keystore, alias, store_password, key_password })
    }

    fn configure(&self, sign: &mut Command) {
        // The APK inventory requires META-INF/CERT.* regardless of the keystore alias.
        sign.arg(to_display_path(&self.keystore)).arg("--ks-key-alias").arg(&self.alias).args(["--v1-signer-name", "CERT"])
            .arg("--ks-pass").arg(format!("env:{RELEASE_STORE_PASSWORD}"))
            .arg("--key-pass").arg(format!("env:{RELEASE_KEY_PASSWORD}"))
            .env(RELEASE_STORE_PASSWORD, &self.store_password).env(RELEASE_KEY_PASSWORD, &self.key_password);
    }
}

pub(super) fn align_and_sign(tools: &AndroidToolchain, gradle: &Path, unsigned: &Path, apk: &Path, release: Option<&ReleaseSigning>) -> Result<()> {
    let hint = if release.is_some() { RELEASE_HINT } else { DEBUG_SIGN_HINT };
    let mut sign = command(&tools.apksigner);
    tools.java_env(&mut sign);
    sign.args(["sign", "--ks"]);
    if let Some(release) = release {
        release.configure(&mut sign);
    } else {
        let key = debug_key(tools, gradle)?;
        sign.arg(to_display_path(&key)).args(["--ks-pass", "pass:android", "--key-pass", "pass:android",
            "--ks-key-alias", "androiddebugkey", "--v1-signer-name", "CERT"]);
    }
    let aligned = apk.with_extension("aligned.apk");
    run(command(&tools.zipalign).args(["-P", "16", "-f", "4"]).arg(unsigned).arg(&aligned), 5, "ApkZipalignFailed", ALIGN_HINT)?;
    // Java's file canonicalization rejects Windows verbatim paths from the staging directory.
    sign.args(["--v1-signing-enabled", "true", "--v2-signing-enabled", "true",
        "--v3-signing-enabled", "false", "--v4-signing-enabled", "false", "--out",
    ]).arg(to_display_path(apk)).arg(to_display_path(&aligned));
    if release.is_some() {
        run_release_signer(&mut sign)?;
    } else {
        run(&mut sign, 5, SIGN_CODE, hint)?;
    }
    run(command(&tools.zipalign).args(["-c", "-P", "16", "-v", "4"]).arg(apk), 5, "ApkZipalignFailed", ALIGN_HINT)?;
    let mut verify = command(&tools.apksigner);
    tools.java_env(&mut verify);
    // Include a platform that only supports v1 so apksig exercises both schemes.
    verify_signatures(verify.args(["verify", "--verbose", "--min-sdk-version", "23"]).arg(to_display_path(apk)), hint)?;
    fs::OpenOptions::new().write(true).open(apk).and_then(|file| file.sync_all()).map_err(AndroidBuildError::io)?;
    Ok(())
}

fn run_release_signer(sign: &mut Command) -> Result<()> {
    // A tool failure can echo its environment. Only expose the exit status.
    let status = sign.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()
        .map_err(|error| AndroidBuildError::new(5, SIGN_CODE, format!("could not start apksigner: {error}"), RELEASE_HINT))?;
    if !status.success() {
        return Err(AndroidBuildError::new(5, SIGN_CODE, format!("apksigner could not sign the Release APK ({status})"), RELEASE_HINT));
    }
    Ok(())
}

fn verify_signatures(verify: &mut Command, hint: &str) -> Result<()> {
    let output = run(verify, 5, SIGN_CODE, hint)?;
    for required in REQUIRED_SCHEMES {
        if !output.lines().any(|line| line.trim() == required) {
            return Err(AndroidBuildError::new(5, SIGN_CODE, format!("apksigner did not report {required}"), hint));
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    const STORE_PASSWORD: &str = "fixture-store-only";
    const KEY_PASSWORD: &str = "fixture-key-only";

    fn fixture_env(name: &str) -> Option<OsString> {
        match name {
            RELEASE_KEYSTORE => Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml").into_os_string()),
            RELEASE_KEY_ALIAS => Some("fixture alias".into()),
            RELEASE_STORE_PASSWORD => Some(STORE_PASSWORD.into()),
            RELEASE_KEY_PASSWORD => Some(KEY_PASSWORD.into()),
            _ => None,
        }
    }

    #[test]
    fn release_signing_requires_all_values_and_existing_keystore() {
        for missing in RELEASE_ENV {
            for value in [None, Some(OsString::new())] {
                let error = ReleaseSigning::read(|name| if name == missing { value.clone() } else { fixture_env(name) }).err().unwrap();
                assert_eq!(error.code, "AndroidReleaseSigningConfig");
                assert!(error.message.contains(missing));
            }
        }
        let key = Path::new(env!("CARGO_MANIFEST_DIR"));
        let error = ReleaseSigning::read(|name| if name == RELEASE_KEYSTORE { Some(key.into()) } else { fixture_env(name) }).err().unwrap();
        assert_eq!(error.code, "AndroidReleaseSigningConfig");
        assert!(error.message.contains(RELEASE_KEYSTORE));
    }

    #[test]
    fn release_signing_supplies_passwords_only_in_signer_environment() {
        let signing = ReleaseSigning::read(fixture_env).unwrap();
        let mut signer = command("apksigner");
        for name in RELEASE_ENV {
            assert!(signer.get_envs().any(|(key, value)| key == OsStr::new(name) && value.is_none()));
        }
        signing.configure(&mut signer);
        let args = signer.get_args().map(|arg| arg.to_string_lossy()).collect::<Vec<_>>();
        assert_eq!(args[1..], ["--ks-key-alias", "fixture alias", "--v1-signer-name", "CERT", "--ks-pass", "env:ME_ANDROID_RELEASE_STORE_PASSWORD",
            "--key-pass", "env:ME_ANDROID_RELEASE_KEY_PASSWORD"]);
        let passwords = signer.get_envs().filter(|(_, value)| value.is_some()).collect::<Vec<_>>();
        assert_eq!(passwords.len(), 2);
        assert!(passwords.contains(&(OsStr::new(RELEASE_KEY_PASSWORD), Some(OsStr::new(KEY_PASSWORD)))));
        assert!(passwords.contains(&(OsStr::new(RELEASE_STORE_PASSWORD), Some(OsStr::new(STORE_PASSWORD)))));
    }

    #[test]
    fn release_signing_failure_omits_subprocess_output() {
        let mut signer = fixture_command(&[STORE_PASSWORD, KEY_PASSWORD], 3);
        let error = run_release_signer(&mut signer).unwrap_err();
        assert_eq!(error.code, SIGN_CODE);
        assert!(error.message.contains("sign the Release APK"));
        assert!(!error.to_string().contains(STORE_PASSWORD));
        assert!(!error.to_string().contains(KEY_PASSWORD));
    }

    #[test]
    fn release_signing_requires_successful_verifier_and_both_schemes() {
        verify_signatures(&mut fixture_command(&REQUIRED_SCHEMES, 0), RELEASE_HINT).unwrap();
        for (lines, status) in [(&REQUIRED_SCHEMES[..], 1), (&REQUIRED_SCHEMES[..1], 0), (&REQUIRED_SCHEMES[1..], 0)] {
            assert_eq!(verify_signatures(&mut fixture_command(lines, status), RELEASE_HINT).unwrap_err().code, SIGN_CODE);
        }
    }

    fn fixture_command(lines: &[&str], status: u8) -> Command {
        if cfg!(windows) {
            let script = lines.iter().map(|line| format!("echo {line}")).collect::<Vec<_>>().join(" & ");
            let mut shell = command("cmd");
            shell.args(["/d", "/c"]).arg(format!("{script} & exit /b {status}"));
            return shell;
        }
        let script = lines.iter().map(|line| format!("printf '%s\\n' '{line}'")).collect::<Vec<_>>().join("; ");
        let mut shell = command("sh");
        shell.arg("-c").arg(format!("{script}; exit {status}"));
        shell
    }
}

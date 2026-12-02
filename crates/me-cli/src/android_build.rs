use crate::{android_payload::{AndroidPayload, validate_package}, export::ExportTarget,
    web_build::{Profile, WebBuildError as BuildError, resolve_output}};
use std::{fs, path::PathBuf};
#[cfg(not(has_android_apk))]
use std::path::Path;

#[cfg(has_android_apk)]
mod backend;

pub(crate) const USAGE: &str = "Usage: me-cli build <project> --target android-apk --out <dir> [--debug | --release] [--abi <list>] [--package-id <id>] [--scene <rel_path>]";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Abi { Arm64V8a, X86_64 }

pub(super) struct Options {
    project: PathBuf,
    output: PathBuf,
    scene: Option<PathBuf>,
    #[cfg_attr(not(any(has_android_apk, test)), allow(dead_code))]
    pub(super) profile: Profile,
    #[cfg_attr(not(any(has_android_apk, test)), allow(dead_code))]
    pub(super) abis: Vec<Abi>,
    package_id: Option<String>,
}

pub(crate) fn invalid(message: impl Into<String>) -> BuildError {
    BuildError::new(2, "InvalidCliArguments", message, USAGE)
}

impl Options {
    fn parse(args: &[String]) -> Result<Self, BuildError> {
        let project = args.first().filter(|path| !path.starts_with("--") && !path.is_empty()).ok_or_else(|| invalid("missing <project>"))?;
        let (mut output, mut scene, mut profile, mut abis, mut package_id, mut target) = (None, None, None, None, None, false);
        let mut args = args[1..].iter();
        while let Some(flag) = args.next() {
            if matches!(flag.as_str(), "--release" | "--debug") {
                if profile.is_some() {
                    return Err(BuildError::new(2, "MutuallyExclusiveProfileFlags", "multiple build profile flags", "Pass either --release (default) or --debug, not both."));
                }
                profile = Some(if flag == "--release" { Profile::Release } else { Profile::Debug });
                continue;
            }
            if !matches!(flag.as_str(), "--target" | "--out" | "--scene" | "--abi" | "--package-id") {
                return Err(invalid(format!("unknown build argument {flag:?}")));
            }
            let value = args.next().filter(|value| !value.starts_with("--")).ok_or_else(|| invalid(format!("{flag} requires a value")))?;
            match flag.as_str() {
                "--target" if !target && ExportTarget::parse(value) == Ok(ExportTarget::AndroidApk) => target = true,
                "--out" if output.is_none() && !value.is_empty() => output = Some(PathBuf::from(value)),
                "--scene" if scene.is_none() => scene = Some(PathBuf::from(value)),
                "--abi" if abis.is_none() => abis = Some(parse_abis(value)?),
                "--package-id" if package_id.is_none() => { validate_package(value, 2)?; package_id = Some(value.clone()); }
                _ => return Err(invalid(format!("duplicate or invalid {flag}"))),
            }
        }
        let output = output.ok_or_else(|| BuildError::new(2, "MissingOutDir", "--out is required for Android APK", "Pass an explicit output directory outside the project root."))?;
        Ok(Self { project: PathBuf::from(project), output, scene, profile: profile.unwrap_or(Profile::Release),
            abis: abis.unwrap_or_else(|| vec![Abi::Arm64V8a]), package_id })
    }
}

fn parse_abis(value: &str) -> Result<Vec<Abi>, BuildError> {
    let mut abis = Vec::new();
    for item in value.split(',') {
        abis.push(match item {
            "arm64-v8a" => Abi::Arm64V8a,
            "x86_64" => Abi::X86_64,
            _ => return Err(BuildError::new(2, "UnsupportedAndroidAbi", format!("unsupported Android ABI {item:?}"),
                "Supported 64-bit Android ABIs are arm64-v8a (default) and x86_64.")),
        });
    }
    abis.sort_unstable();
    abis.dedup();
    Ok(abis)
}

pub(crate) fn run(args: &[String]) -> Result<(), BuildError> {
    let options = Options::parse(args)?;
    let root = options.project.canonicalize().map_err(|error| BuildError::scene("SceneFileMissing", format!("{}: {error}", options.project.display())))?;
    let output = resolve_output(&options.output).map_err(BuildError::io)?;
    if output.starts_with(&root) || root.starts_with(&output) {
        return Err(BuildError::new(2, "UnsafeOutDirInsideProject", output.display().to_string(), "Choose an --out directory disjoint from the project."));
    }
    if fs::symlink_metadata(&options.output).is_ok_and(|meta| !meta.is_dir() || crate::font_pack::reparse(&meta)) {
        return Err(BuildError::io(format!("{}: expected a regular package output directory", options.output.display())));
    }
    let plan = AndroidPayload::preflight(&root, options.scene.as_deref(), options.package_id.as_deref())?;
    run_backend(&root, &output, &options, plan)
}

#[cfg(has_android_apk)]
use backend::run as run_backend;

#[cfg(not(has_android_apk))]
fn run_backend(_: &Path, _: &Path, _: &Options, _: AndroidPayload) -> Result<(), BuildError> {
    Err(BuildError::new(4, "AndroidPackagingUnavailable", "the Android APK packaging module is missing from this CLI build",
        "Build me-cli together with the Android APK packaging module."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_aliases_use_the_apk_parser_and_canonical_abis() {
        for alias in ["android-apk", "ANDROID", "apk", "android-arm64"] {
            let args = ["project", "--target", alias, "--out", "output", "--debug", "--abi", "x86_64,arm64-v8a,x86_64", "--package-id", "com.test.player"].map(str::to_owned);
            let options = Options::parse(&args).unwrap();
            assert_eq!(options.abis, [Abi::Arm64V8a, Abi::X86_64]);
            assert!(options.profile == Profile::Debug);
            assert_eq!(options.package_id.as_deref(), Some("com.test.player"));
        }
    }
}

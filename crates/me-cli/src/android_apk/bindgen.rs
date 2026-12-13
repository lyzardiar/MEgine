//! QuickJS needs host libclang to parse the *target* NDK headers. CFLAGS
//! is read by cc-rs, but does not configure bindgen's separate invocation.
use super::{AndroidAbi, AndroidBuildError, MIN_SDK, Result};
use std::{collections::BTreeMap, env, ffi::OsString, path::Path};

const EXTRA: &str = "BINDGEN_EXTRA_CLANG_ARGS";
const HINT: &str = "Check BINDGEN_EXTRA_CLANG_ARGS and its target overrides for invalid quoting. Use UTF-8 paths for the NDK.";

pub(super) fn arguments(llvm: &Path, abis: &[AndroidAbi]) -> Result<BTreeMap<String, String>> {
    // r27c ships Clang 18. Clang's builtin headers must be from the same
    // toolchain as the sysroot, even with another version of host libclang.
    let resource = llvm.join("lib/clang/18");
    let stddef = resource.join("include/stddef.h");
    if !stddef.is_file() {
        return Err(AndroidBuildError::new(4, "AndroidNdkMissing", format!("missing {}", stddef.display()),
            "Set ANDROID_NDK_ROOT to the complete r27c NDK (27.2.12479018)."));
    }
    abis.iter().map(|abi| target_args(*abi, &llvm.join("sysroot"), &resource, |key| env::var_os(key))).collect()
}

fn target_args(abi: AndroidAbi, sysroot: &Path, resource: &Path, get: impl Fn(&str) -> Option<OsString>) -> Result<(String, String)> {
    let triple = abi.triple();
    let key = format!("{EXTRA}_{triple}");
    // Match bindgen's precedence. Set only the most specific key on the
    // Cargo child so host build scripts keep their own include directories.
    let inherited = get(&key).or_else(|| get(&key.replace('-', "_"))).or_else(|| get(EXTRA)).unwrap_or_default();
    let invalid = || AndroidBuildError::new(4, "AndroidBindgenArgumentsInvalid", format!("invalid clang arguments for {triple}"), HINT);
    let mut args = shlex::split(inherited.to_str().ok_or_else(invalid)?).ok_or_else(invalid)?;
    args.push(format!("--target={triple}{MIN_SDK}"));
    args.push(format!("--sysroot={}", sysroot.to_str().ok_or_else(invalid)?));
    args.push(format!("-resource-dir={}", resource.to_str().ok_or_else(invalid)?));
    let encoded = shlex::try_join(args.iter().map(String::as_str)).map_err(|_| invalid())?;
    Ok((key, encoded))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_abis_use_ndk_headers_with_spaces_and_embedded_quotes() {
        let root = Path::new(r"C:\Mobile Tools\团队's NDK\sysroot");
        let resource = Path::new(r"C:\Mobile Tools\团队's NDK\lib\clang\18");
        for (abi, triple) in [(AndroidAbi::Arm64V8a, "aarch64-linux-android"), (AndroidAbi::X86_64, "x86_64-linux-android")] {
            let (key, args) = target_args(abi, root, resource, |k| (k == EXTRA).then(|| "-DNAME='game dev'".into())).unwrap();
            assert_eq!(key, format!("{EXTRA}_{triple}"));
            assert_eq!(shlex::split(&args).unwrap(), [
                "-DNAME=game dev".to_string(), format!("--target={triple}26"),
                format!("--sysroot={}", root.display()), format!("-resource-dir={}", resource.display()),
            ]);
        }
    }

    #[test]
    fn bindgen_target_overrides_win_without_forwarding_the_other_abi() {
        let mut vars = BTreeMap::from([
            (EXTRA.to_owned(), "-DGLOBAL"),
            (format!("{EXTRA}_aarch64_linux_android"), "-DARM"),
            (format!("{EXTRA}_aarch64-linux-android"), "-DOVERRIDE"),
        ]);
        let first = |abi, vars: &BTreeMap<String, &str>| {
            let (_, args) = target_args(abi, Path::new("root"), Path::new("builtin"), |k| vars.get(k).map(OsString::from)).unwrap();
            let args = shlex::split(&args).unwrap();
            assert_eq!(args.len(), 4);
            args[0].clone()
        };
        assert_eq!(first(AndroidAbi::Arm64V8a, &vars), "-DOVERRIDE");
        assert_eq!(first(AndroidAbi::X86_64, &vars), "-DGLOBAL");
        vars.remove(&format!("{EXTRA}_aarch64-linux-android"));
        assert_eq!(first(AndroidAbi::Arm64V8a, &vars), "-DARM");
    }

    #[test]
    fn broken_quoting_stops_preflight_without_echoing_flags() {
        let error = target_args(AndroidAbi::Arm64V8a, Path::new("root"), Path::new("builtin"),
            |_| Some("-DPRIVATE='incomplete".into())).unwrap_err();
        assert_eq!((error.exit, error.code), (4, "AndroidBindgenArgumentsInvalid"));
        assert!(!error.to_string().contains("PRIVATE"));
    }
}

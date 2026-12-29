use super::{AndroidAbi, AndroidBuildError, AndroidNativeLibInfo, AndroidProfile, AndroidToolchain, MIN_SDK, PAGE_SIZE, PLAYER_LIB, Result,
    build_lock, process::{command, executable, run}};
use std::{env, fs, io::{self, Read, Seek, SeekFrom}, path::Path, process::Command};

const CXX_SHARED: &str = "libc++_shared.so";
const SYSTEM_LIBS: &[&str] = &[
    "libc.so", "libm.so", "libdl.so", "liblog.so", "libandroid.so", "libaaudio.so",
    "libvulkan.so", "libEGL.so", "libGLESv2.so", "libGLESv3.so", "libOpenSLES.so", "libjnigraphics.so",
];
const CARGO_HINT: &str = "Inspect me-android-player compiler and linker diagnostics and retry with the managed Cargo target cache.";
const ELF_HINT: &str = "Rebuild with NDK r27c and -Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384.";
const NEEDED_HINT: &str = "Link third-party libraries statically and use only Android API 26 public system libraries or the verified NDK libc++_shared.so.";

pub(super) fn build(tools: &AndroidToolchain, abis: &[AndroidAbi], profile: AndroidProfile, jni: &Path, ktx2: bool) -> Result<Vec<AndroidNativeLibInfo>> {
    fs::create_dir_all(&tools.target).map_err(AndroidBuildError::io)?;
    // Keep the shared artifact stable until this build snapshots it into the Gradle tree.
    let _lock = build_lock(&tools.target.join(".mengine-android-player.lock"))?;
    let mut libraries = Vec::new();
    for &abi in abis {
        let directory = jni.join(abi.name());
        fs::create_dir(&directory).map_err(AndroidBuildError::io)?;
        let triple = abi.triple();
        let mut cargo = cargo_command(tools, abi, profile, ktx2);
        run(&mut cargo, 5, "AndroidCargoBuildFailed", CARGO_HINT)?;
        let artifact = tools.target.join(triple).join(profile.name()).join(PLAYER_LIB);
        let player = directory.join(PLAYER_LIB);
        // Keep debugging information in Cargo's artifact while shipping a deployable APK copy.
        let strip = executable(&tools.llvm.join("bin"), "llvm-strip");
        run(command(strip).arg("--strip-debug").arg("-o").arg(&player).arg(&artifact), 5, "AndroidNativeStripFailed", ELF_HINT)?;
        let (info, needs_cxx) = inspect(tools, abi, &player)?;
        libraries.push(info);
        if needs_cxx {
            let source = tools.llvm.join("sysroot/usr/lib").join(triple).join(CXX_SHARED);
            let destination = directory.join(CXX_SHARED);
            fs::copy(&source, &destination).map_err(|error| AndroidBuildError::new(5, "UnresolvedNativeSharedDep", format!("{}: {error}", source.display()), NEEDED_HINT))?;
            let (info, _) = inspect(tools, abi, &destination)?;
            libraries.push(info);
        }
    }
    Ok(libraries)
}

fn cargo_command(tools: &AndroidToolchain, abi: AndroidAbi, profile: AndroidProfile, ktx2: bool) -> Command {
    let triple = abi.triple();
    let target = format!("--target={triple}{MIN_SDK}");
    let prefix = format!("CARGO_TARGET_{}", triple.replace('-', "_").to_ascii_uppercase());
    let rustflags = format!("{prefix}_RUSTFLAGS");
    let clang = executable(&tools.llvm.join("bin"), "clang");
    let clangxx = executable(&tools.llvm.join("bin"), "clang++");
    let ar = executable(&tools.llvm.join("bin"), "llvm-ar");
    let flags = ["-C", &format!("link-arg={target}"), "-C", "link-arg=-Wl,-z,max-page-size=16384", "-C", "link-arg=-Wl,-z,common-page-size=16384"];
    let mut cargo = command("cargo");
    cargo.current_dir(&tools.workspace).args(["build", "-p", "me-android-player", "--lib", "--target", triple, "--locked", "--offline", "--message-format=short", "-q"]);
    if ktx2 { cargo.args(["--features", "ktx2"]); }
    if profile == AndroidProfile::Release { cargo.arg("--release"); }
    if env::var_os("CARGO_TARGET_DIR").is_some_and(|path| Path::new(&path).is_relative()) {
        // Preserve the queue's directory when Cargo changes working directory to the engine.
        cargo.env("CARGO_TARGET_DIR", &tools.target);
    }
    // Use the exact host library validated before baking, even after chdir.
    cargo.env("LIBCLANG_PATH", &tools.host_libclang);
    if let Some(search) = &tools.bindgen_path { cargo.env("PATH", search); }
    cargo.env("CLANG_PATH", &clang).envs(&tools.bindgen_args);
    cargo.env(format!("{prefix}_LINKER"), &clang);
    if let Ok(encoded) = env::var("CARGO_ENCODED_RUSTFLAGS") {
        let mut inherited: Vec<_> = encoded.split('\x1f').filter(|flag| !flag.is_empty()).collect();
        inherited.extend(flags);
        cargo.env("CARGO_ENCODED_RUSTFLAGS", inherited.join("\x1f"));
    } else {
        let inherited = env::var("RUSTFLAGS").or_else(|_| env::var(&rustflags)).unwrap_or_default();
        cargo.env_remove("RUSTFLAGS").env(rustflags, [inherited.trim(), &flags.join(" ")].join(" "));
    }
    for suffix in [triple.to_owned(), triple.replace('-', "_")] {
        for (variable, tool) in [("CC", &clang), ("CXX", &clangxx), ("AR", &ar)] {
            cargo.env(format!("{variable}_{suffix}"), tool);
        }
        for variable in ["CFLAGS", "CXXFLAGS"] {
            let key = format!("{variable}_{suffix}");
            let previous = env::var(&key).unwrap_or_default();
            cargo.env(key, format!("{} {target}", previous.trim()));
        }
    }
    cargo
}

fn inspect(tools: &AndroidToolchain, abi: AndroidAbi, path: &Path) -> Result<(AndroidNativeLibInfo, bool)> {
    let mut file = fs::File::open(path).map_err(AndroidBuildError::io)?;
    let bytes = file.metadata().map_err(AndroidBuildError::io)?.len();
    let min_pt_load_align = elf_alignment(&mut file, abi, bytes)
        .map_err(|(code, error)| AndroidBuildError::new(5, code, format!("{}: {error}", path.display()), ELF_HINT))?;
    let readelf = executable(&tools.llvm.join("bin"), "llvm-readelf");
    let dynamic = run(command(readelf).arg("--dynamic").arg(path), 5, "UnresolvedNativeSharedDep", NEEDED_HINT)?;
    let needs_cxx = needed(&dynamic).map_err(|error| {
        AndroidBuildError::new(5, "UnresolvedNativeSharedDep", format!("{}: {error}", path.display()), NEEDED_HINT)
    })?;
    file.rewind().map_err(AndroidBuildError::io)?;
    let mut digest = blake3::Hasher::new();
    digest.update_reader(file).map_err(AndroidBuildError::io)?;
    let name = path.file_name().and_then(|name| name.to_str()).expect("fixed native filename");
    Ok((AndroidNativeLibInfo {
        abi: abi.name().into(), apk_entry: format!("lib/{}/{name}", abi.name()), bytes,
        blake3: digest.finalize().to_hex().to_string(), min_pt_load_align,
    }, needs_cxx))
}

fn needed(output: &str) -> std::result::Result<bool, String> {
    if !output.lines().any(|line| line.trim_start().starts_with("Dynamic section at offset")) {
        return Err("expected a readable ELF dynamic section".into());
    }
    let mut cxx = false;
    for entry in output.lines().filter(|line| line.contains("(NEEDED)")) {
        let library = entry.split_once('[').and_then(|(_, rest)| rest.split_once(']')).map(|(name, _)| name)
            .ok_or_else(|| format!("cannot read DT_NEEDED entry: {}", entry.trim()))?;
        if library == CXX_SHARED { cxx = true; }
        else if !SYSTEM_LIBS.contains(&library) { return Err(format!("unexpected DT_NEEDED library {library}")); }
    }
    Ok(cxx)
}

fn elf_alignment(file: &mut (impl Read + Seek), abi: AndroidAbi, bytes: u64) -> std::result::Result<u64, (&'static str, String)> {
    let malformed = |message: &str| ("InvalidAndroidElf", message.to_owned());
    let read_err = |error: io::Error| ("InvalidAndroidElf", error.to_string());
    let mut header = [0; 64];
    file.read_exact(&mut header).map_err(read_err)?;
    let u16_at = |offset| u16::from_le_bytes(header[offset..offset + 2].try_into().unwrap());
    let machine = match abi { AndroidAbi::Arm64V8a => 183, AndroidAbi::X86_64 => 62 };
    if &header[..7] != b"\x7fELF\x02\x01\x01" || u16_at(16) != 3 || u16_at(18) != machine {
        return Err(malformed("expected a little-endian ELF64 shared object matching the selected ABI"));
    }
    let offset = u64::from_le_bytes(header[32..40].try_into().unwrap());
    let entry_size = u16_at(54);
    let count = u16_at(56);
    if entry_size != 56 || offset < 64 || count == u16::MAX
        || offset.checked_add(u64::from(count) * u64::from(entry_size)).is_none_or(|end| end > bytes) {
        return Err(malformed("invalid ELF program header table"));
    }
    file.seek(SeekFrom::Start(offset)).map_err(read_err)?;
    let mut loads = 0;
    for index in 0..count {
        let mut segment = [0; 56];
        file.read_exact(&mut segment).map_err(read_err)?;
        if u32::from_le_bytes(segment[..4].try_into().unwrap()) != 1 { continue; }
        loads += 1;
        let u64_at = |offset| u64::from_le_bytes(segment[offset..offset + 8].try_into().unwrap());
        let (file_offset, address, file_size, mem_size, align) = (u64_at(8), u64_at(16), u64_at(32), u64_at(40), u64_at(48));
        if align != PAGE_SIZE || file_offset % PAGE_SIZE != address % PAGE_SIZE {
            return Err(("ElfPageAlignmentViolation", format!("PT_LOAD[{index}] p_align={align:#x}, p_offset={file_offset:#x}, p_vaddr={address:#x}")));
        }
        if file_size > mem_size || file_offset.checked_add(file_size).is_none_or(|end| end > bytes) {
            return Err(malformed("PT_LOAD range is outside the ELF or exceeds p_memsz"));
        }
    }
    if loads == 0 { return Err(malformed("missing PT_LOAD segments")); }
    Ok(PAGE_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn elf_checks_machine_and_every_load_segment() {
        let mut elf = [0u8; 176];
        elf[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        elf[16..18].copy_from_slice(&3u16.to_le_bytes());
        elf[18..20].copy_from_slice(&183u16.to_le_bytes());
        elf[32..40].copy_from_slice(&64u64.to_le_bytes());
        elf[54..56].copy_from_slice(&56u16.to_le_bytes());
        elf[56..58].copy_from_slice(&2u16.to_le_bytes());
        for offset in [64, 120] {
            elf[offset..offset + 4].copy_from_slice(&1u32.to_le_bytes());
            elf[offset + 48..offset + 56].copy_from_slice(&PAGE_SIZE.to_le_bytes());
        }
        let check = |elf, abi| elf_alignment(&mut Cursor::new(elf), abi, 176);
        assert_eq!(check(elf, AndroidAbi::Arm64V8a), Ok(PAGE_SIZE));
        assert_eq!(check(elf, AndroidAbi::X86_64).unwrap_err().0, "InvalidAndroidElf");
        elf[168..176].copy_from_slice(&4096u64.to_le_bytes());
        assert_eq!(check(elf, AndroidAbi::Arm64V8a).unwrap_err().0, "ElfPageAlignmentViolation");
    }

    #[test]
    fn needed_accepts_only_public_system_libraries_or_ndk_cxx() {
        let section = "Dynamic section at offset 0x20 contains 2 entries:\n";
        assert_eq!(needed(&format!("{section}0x1 (NEEDED) Shared library: [libaaudio.so]")), Ok(false));
        assert_eq!(needed(&format!("{section}0x1 (NEEDED) Shared library: [libc++_shared.so]")), Ok(true));
        assert!(needed(&format!("{section}0x1 (NEEDED) Shared library: [libfake.so]")).is_err());
        assert!(needed("").is_err());
    }
}

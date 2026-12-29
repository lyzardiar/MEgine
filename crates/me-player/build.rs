fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Windowed startup and headless capture both activate scene scripts on
    // the main thread. Match the editor's reserve for nested JS/host calls.
    let (stack, keep_abi) = match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => ("/STACK:8388608", "/INCLUDE:"),
        Ok("gnu") => ("-Wl,--stack,8388608", "-Wl,--undefined="),
        _ => return,
    };
    println!("cargo:rustc-link-arg-bin=me-player={stack}");
    let prefix = if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86") { "_" } else { "" };
    println!("cargo:rustc-link-arg-bin=me-player={keep_abi}{prefix}ME_PLAYER_SCENE_ABI");
}

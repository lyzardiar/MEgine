fn main() {
    const VERIFIER: &str = "src/headless_script_hot_reload.rs";
    println!("cargo:rustc-check-cfg=cfg(script_hot_reload_verifier)");
    if std::path::Path::new(VERIFIER).is_file() {
        println!("cargo:rerun-if-changed={VERIFIER}");
        println!("cargo:rustc-cfg=script_hot_reload_verifier");
    } else {
        println!("cargo:rerun-if-changed=src");
    }
}

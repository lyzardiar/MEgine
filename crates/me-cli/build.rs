fn main() {
    println!("cargo:rustc-check-cfg=cfg(has_android_apk)");
    println!("cargo:rerun-if-changed=src/android_apk");
    if std::path::Path::new("src/android_apk/mod.rs").is_file() {
        println!("cargo:rustc-cfg=has_android_apk");
    }
}

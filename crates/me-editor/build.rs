fn main() {
    // The Scene tool and its verifier land as separate changes. An early invocation
    // reports the missing production module instead of entering the desktop Editor.
    println!("cargo:rustc-check-cfg=cfg(polygon_scene_tool)");
    const SOURCE: &str = "src/polygon_vertices.rs";
    if std::path::Path::new(SOURCE).is_file() {
        println!("cargo:rerun-if-changed={SOURCE}");
        println!("cargo:rustc-cfg=polygon_scene_tool");
    } else {
        println!("cargo:rerun-if-changed=src");
    }
}

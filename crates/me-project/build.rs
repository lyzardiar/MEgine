fn main() {
    println!("cargo:rerun-if-env-changed=MENGINE_BUILD_ID");
    println!("cargo:rustc-env=MENGINE_HOST_ID={}", std::env::var("TARGET").expect("Cargo target"));
}

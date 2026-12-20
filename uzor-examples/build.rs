fn main() {
    // Windows GUIs enter the GPU host on the main thread.
    // Debug adapter initialization can exhaust the default MSVC stack.
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!("cargo:rustc-link-arg-bin=uzor-studio=/STACK:16777216");
        println!("cargo:rustc-link-arg-bin=uzor-boring=/STACK:16777216");
    }
}

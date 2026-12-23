fn main() {
    // Folder with the libSDL3.so taken from the SDL3 Android package.
    println!("cargo::rerun-if-env-changed=SDL3_LIB_DIR");
    if let Ok(root) = std::env::var("SDL3_LIB_DIR") {
        let abi = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
            Ok("aarch64") => "arm64-v8a",
            Ok("arm") => "armeabi-v7a",
            Ok("x86") => "x86",
            Ok("x86_64") => "x86_64",
            other => panic!("no Android ABI for {other:?}"),
        };
        println!("cargo::rustc-link-search=native={root}/{abi}");
    }
}

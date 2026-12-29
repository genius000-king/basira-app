fn main() {
    // A Windows computer without a graphics driver has no vulkan-1.dll; the app must start there all the same.
    if std::env::var_os("CARGO_FEATURE_VULKAN").is_some() && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-lib=delayimp");
        println!("cargo:rustc-link-arg=/DELAYLOAD:vulkan-1.dll");
    }
    tauri_build::build()
}

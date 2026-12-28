fn main() {
    // Keep the app and FFmpeg usable on Windows N without the Media Feature Pack.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-lib=delayimp");
        for dll in ["mfplat.dll", "mfreadwrite.dll", "mf.dll"] {
            println!("cargo:rustc-link-arg-bin=VideoShrink=/DELAYLOAD:{dll}");
        }
    }
    println!("cargo:rerun-if-changed=../build/ffmpeg.json");
    tauri_build::build()
}

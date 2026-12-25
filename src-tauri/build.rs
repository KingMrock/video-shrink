fn main() {
    println!("cargo:rerun-if-changed=../build/ffmpeg.json");
    tauri_build::build()
}

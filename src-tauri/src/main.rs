#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod batch;
mod encode;
#[cfg(windows)]
mod mf;
mod mp4;
#[cfg(test)]
mod native_tests;
mod plan;
mod platform;
mod probe;
mod process;
mod setup;
mod smoke;
#[cfg(test)]
mod tests;
mod video;

use batch::{Request, State};
use tauri::{Manager, WebviewWindow};

#[tauri::command]
async fn dispatch(window: WebviewWindow, request: Request) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        window
            .state::<State>()
            .dispatch(&window, request)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
fn main() {
    let context = tauri::generate_context!();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|s| s == "--smoke") {
        for name in [
            "index.html",
            "style.css",
            "renderer.js",
            "tauri-bridge.js",
            "icon.png",
            "icon.ico",
        ] {
            if context.assets().get(&name.into()).is_none() {
                eprintln!("Missing embedded UI asset: {name}");
                std::process::exit(1)
            }
        }
        match smoke::run(&args[1..]) {
            Ok(row) => println!("{row}"),
            Err(e) => {
                eprintln!("{e:#}");
                std::process::exit(1)
            }
        }
        return;
    }
    if args.first().is_some_and(|s| s == "--bench") {
        match smoke::bench(&args[1..]) {
            Ok(row) => println!("{row}"),
            Err(e) => {
                eprintln!("{e:#}");
                std::process::exit(1)
            }
        }
        return;
    }
    let app = tauri::Builder::default()
        .manage(State::default())
        .invoke_handler(tauri::generate_handler![dispatch])
        .build(context)
        .expect("Cannot start Video Shrink");
    let files = args
        .into_iter()
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
        .collect();
    app.state::<State>().open(app.handle(), files);
    app.run(|app, event| match event {
        tauri::RunEvent::ExitRequested { api, .. } => {
            if app.state::<State>().close() {
                api.prevent_exit();
            }
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Opened { urls } => app.state::<State>().open(
            app,
            urls.iter().filter_map(|u| u.to_file_path().ok()).collect(),
        ),
        _ => {}
    });
}

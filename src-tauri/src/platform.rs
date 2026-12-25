use anyhow::{ensure, Result};
use std::path::{Path, PathBuf};
use tauri::WebviewWindow;

pub fn pick(window: &WebviewWindow) -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .set_parent(window)
        .add_filter(
            "Videos",
            &[
                "mp4", "mov", "mkv", "webm", "avi", "m4v", "wmv", "flv", "mpg", "mpeg", "ts",
                "mts", "m2ts", "3gp", "ogv", "gif",
            ],
        )
        .add_filter("All files", &["*"])
        .pick_files()
        .unwrap_or_default()
}
pub fn reveal(file: &Path) -> Result<()> {
    #[cfg(windows)]
    let mut c = crate::setup::command(
        &PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
            .join("explorer.exe"),
    );
    #[cfg(windows)]
    c.arg("/select,").arg(file);
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut c = std::process::Command::new("/usr/bin/open");
        c.arg("-R").arg(file);
        c
    };
    #[cfg(target_os = "linux")]
    let mut c = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(file.parent().unwrap());
        c
    };
    let mut child = c.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
pub fn drag_out(window: WebviewWindow, files: Vec<PathBuf>) -> Result<()> {
    window.clone().run_on_main_thread(move || {
        #[cfg(target_os = "linux")]
        let Ok(window) = window.gtk_window() else {
            return;
        };
        let _ = drag::start_drag(
            &window,
            drag::DragItem::Files(files),
            drag::Image::Raw(include_bytes!("../../src/icon.png").to_vec()),
            |_, _| {},
            Default::default(),
        );
    })?;
    Ok(())
}

#[cfg(windows)]
fn drop_files(files: &[PathBuf]) -> Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    // DROPFILES with offset 20, zero point, fNC false and fWide true, then a double-NUL-terminated list.
    let mut data = vec![20, 0, 0, 0, 0, 0, 0, 0, 1, 0];
    for file in files {
        let wide: Vec<_> = file.as_os_str().encode_wide().collect();
        ensure!(
            file.is_absolute() && !wide.contains(&0),
            "Invalid clipboard path"
        );
        data.extend(wide);
        data.push(0);
    }
    data.push(0);
    Ok(data)
}
#[cfg(windows)]
pub fn copy(window: &WebviewWindow, files: &[PathBuf]) -> Result<usize> {
    use windows_sys::Win32::{
        Foundation::GlobalFree,
        System::{DataExchange::*, Memory::*},
    };
    const CF_HDROP: u32 = 15;
    let owner = window.hwnd()?.0;
    let data = drop_files(files)?;
    let bytes = std::mem::size_of_val(data.as_slice());
    // SAFETY: the movable allocation is exactly as large as data and stays locked during
    // the copy. Ownership transfers to Windows only on successful SetClipboardData.
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        ensure!(!mem.is_null(), "Clipboard allocation failed");
        let dst = GlobalLock(mem);
        if dst.is_null() {
            GlobalFree(mem);
            anyhow::bail!("Cannot lock clipboard memory")
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), dst.cast::<u16>(), data.len());
        GlobalUnlock(mem);
        let mut ok = false;
        for _ in 0..10 {
            if OpenClipboard(owner) != 0 {
                ok = EmptyClipboard() != 0 && !SetClipboardData(CF_HDROP, mem).is_null();
                CloseClipboard();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        if !ok {
            GlobalFree(mem);
            anyhow::bail!("The clipboard is busy. Please try again.")
        }
    }
    Ok(files.len())
}

#[cfg(any(test, target_os = "macos"))]
fn mac_copy(files: &[PathBuf]) -> std::process::Command {
    let mut c = std::process::Command::new("/usr/bin/osascript");
    c.args(["-l","JavaScript","-e",r#"ObjC.import("AppKit"); function run(files) { const board = $.NSPasteboard.generalPasteboard; board.clearContents; if (!board.writeObjects($(files.map(f => $.NSURL.fileURLWithPath(f))))) throw new Error("refused"); }"#]).args(files);
    c
}
#[cfg(target_os = "macos")]
pub fn copy(_window: &WebviewWindow, files: &[PathBuf]) -> Result<usize> {
    ensure!(
        mac_copy(files).status()?.success(),
        "Cannot copy to the pasteboard"
    );
    Ok(files.len())
}
#[cfg(any(test, target_os = "linux"))]
fn uri_list(files: &[PathBuf]) -> Result<String> {
    let mut out = String::new();
    for path in files {
        let url = url::Url::from_file_path(path)
            .map_err(|_| anyhow::anyhow!("Invalid clipboard path"))?;
        out.push_str(url.as_str());
        out.push_str("\r\n");
    }
    Ok(out)
}
#[cfg(target_os = "linux")]
pub fn copy(_window: &WebviewWindow, files: &[PathBuf]) -> Result<usize> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let list = uri_list(files)?;
    for (exe, args) in [
        ("wl-copy", &["--type", "text/uri-list"][..]),
        (
            "xclip",
            &["-selection", "clipboard", "-t", "text/uri-list"][..],
        ),
    ] {
        if exe == "wl-copy" && std::env::var_os("WAYLAND_DISPLAY").is_none() {
            continue;
        }
        if let Ok(mut child) = Command::new(exe).args(args).stdin(Stdio::piped()).spawn() {
            let sent = child.stdin.take().unwrap().write_all(list.as_bytes());
            if child.wait()?.success() && sent.is_ok() {
                return Ok(files.len());
            }
        }
    }
    anyhow::bail!("Install wl-clipboard or xclip to copy files, or drag from the list.")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literal_paths() {
        let files = [PathBuf::from(if cfg!(windows) {
            r"C:\clips\$() ' 🎞 # % &.mp4"
        } else {
            "/clips/$() ' 🎞 # % &.mp4"
        })];
        let cmd = mac_copy(&files);
        assert_eq!(cmd.get_args().last(), Some(files[0].as_os_str()));
        let uris = uri_list(&files).unwrap();
        assert!(uris.contains("%23") && uris.contains("%25") && uris.ends_with("\r\n"));
        #[cfg(windows)]
        {
            let data = drop_files(&files).unwrap();
            assert_eq!(&data[0..10], &[20, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
            assert_eq!(&data[data.len() - 2..], &[0, 0]);
            assert_eq!(
                String::from_utf16(&data[10..data.len() - 2]).unwrap(),
                files[0].to_str().unwrap()
            );
            assert!(drop_files(&[PathBuf::from("C:\\bad\0path")]).is_err());
        }
    }
}

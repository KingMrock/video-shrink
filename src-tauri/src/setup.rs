use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    env,
    fs::{self, File},
    io::{self, Read, Seek},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

pub const MANIFEST: &str = include_str!("../../build/ffmpeg.json");
#[derive(Deserialize)]
struct Source {
    files: Vec<Archive>,
}
#[derive(Deserialize)]
struct Archive {
    url: String,
    sha256: String,
    folder: String,
}

#[derive(Clone, Debug)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}
#[cfg(test)]
pub static COMMANDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn command(exe: &Path) -> Command {
    #[cfg(test)]
    COMMANDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut c = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c.stdin(std::process::Stdio::null());
    c
}
fn validate(version: &str, name: &str, pinned: bool) -> Result<()> {
    ensure!(
        version.starts_with(&format!("{name} version ")) && version.contains("configuration:"),
        "Cannot check {name} configuration"
    );
    ensure!(
        !version.contains("--enable-nonfree"),
        "Nonfree {name} build refused"
    );
    if pinned {
        ensure!(
            ["--enable-gpl", "--enable-version3"]
                .iter()
                .all(|flag| version.split_whitespace().any(|x| x == *flag)),
            "Expected GPLv3+ {name}"
        );
    }
    Ok(())
}
fn check(dir: &Path, pinned: bool) -> Result<Tools> {
    let tool = |name: &str| -> Result<PathBuf> {
        let path = dir.join(format!("{name}{}", env::consts::EXE_SUFFIX));
        ensure!(path.is_file(), "Missing {name}");
        let v = crate::process::capture(command(&path).arg("-version"), Duration::from_secs(8))?;
        validate(&String::from_utf8_lossy(&v), name, pinned)?;
        Ok(path)
    };
    Ok(Tools {
        ffmpeg: tool("ffmpeg")?,
        ffprobe: tool("ffprobe")?,
    })
}
pub fn cache() -> Result<PathBuf> {
    let root = dirs::data_local_dir().context("Cannot locate app data folder")?;
    Ok(root
        .join(if cfg!(target_os = "linux") {
            "video-shrink"
        } else {
            "VideoShrink"
        })
        .join("bin"))
}
pub fn resolve(resource: Option<&Path>) -> Option<Tools> {
    let mut paths = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("bin"));
            paths.push(dir.join("resources/bin"));
        }
    }
    if let Some(dir) = resource {
        paths.push(dir.join("bin"));
    }
    #[cfg(debug_assertions)]
    paths.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../bin"));
    if let Ok(dir) = cache() {
        paths.push(dir)
    }
    paths.extend(
        env::split_paths(&env::var_os("PATH").unwrap_or_default()).filter(|p| p.is_absolute()),
    );
    #[cfg(unix)]
    paths.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    let mut seen = std::collections::HashSet::new();
    paths
        .into_iter()
        .filter(|p| seen.insert(p.clone()))
        .find_map(|dir| check(&dir, false).ok())
}

fn verify(mut input: impl Read, expected: &str) -> Result<()> {
    let mut hash = Sha256::new();
    io::copy(&mut input, &mut hash)?;
    ensure!(
        format!("{:x}", hash.finalize()) == expected,
        "SHA-256 mismatch. The video engine download was discarded."
    );
    Ok(())
}
// Use only regular files in the exact pinned subdirectory. Never unpack paths supplied by the archive.
fn extract_entry(path: &Path, folder: &str, dest: &Path, mut data: impl Read) -> Result<()> {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return Ok(());
    };
    let root = if folder == "." {
        Path::new("")
    } else {
        Path::new(folder)
    };
    if path.parent() != Some(root)
        || !(matches!(name, "ffmpeg" | "ffprobe" | "ffmpeg.exe" | "ffprobe.exe")
            || (name.ends_with(".dll")
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))))
    {
        return Ok(());
    }
    let mut out = File::create_new(dest.join(name))?;
    io::copy(&mut data, &mut out)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}
fn extract(file: File, a: &Archive, dest: &Path) -> Result<()> {
    #[cfg(target_os = "linux")]
    if a.url.ends_with(".tar.xz") {
        let mut tar = tar::Archive::new(xz2::read::XzDecoder::new(file));
        for e in tar.entries()? {
            let e = e?;
            if e.header().entry_type().is_file() {
                let name = e.path()?.into_owned();
                extract_entry(&name, &a.folder, dest, e)?;
            }
        }
        return Ok(());
    }
    let mut zip = zip::ZipArchive::new(file)?;
    for n in 0..zip.len() {
        let e = zip.by_index(n)?;
        if let Some(name) = e.enclosed_name() {
            if e.is_file() && !e.is_symlink() {
                extract_entry(&name, &a.folder, dest, e)?;
            }
        }
    }
    Ok(())
}
fn platform() -> String {
    let os = match env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        other => other,
    };
    let arch = match env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{os}-{arch}")
}
pub fn install(dest: &Path) -> Result<Tools> {
    let pins: HashMap<String, Source> = serde_json::from_str(MANIFEST)?;
    let source = pins
        .get(&platform())
        .context("Please install FFmpeg and ffprobe for this platform.")?;
    let root = dest.parent().context("Missing cache parent")?;
    fs::create_dir_all(root)?;
    let stage = tempfile::Builder::new()
        .prefix(".setup-")
        .tempdir_in(root)?;
    let bin = stage.path().join("bin");
    fs::create_dir(&bin)?;
    for a in &source.files {
        let mut data = tempfile::tempfile_in(stage.path())?;
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        let agent = ureq::Agent::config_builder()
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_global(Some(Duration::from_secs(600)))
            .build()
            .new_agent();
        let response = agent.get(&a.url).call()?;
        io::copy(
            &mut response.into_body().into_reader().take(512 * 1024 * 1024),
            &mut data,
        )?;
        data.rewind()?;
        verify(&data, &a.sha256)?;
        data.rewind()?;
        extract(data, a, &bin)?;
    }
    check(&bin, true)?;
    // Stage on the cache volume so only a complete, verified pair ever becomes visible.
    if dest.exists() {
        if let Ok(valid) = check(dest, false) {
            return Ok(valid);
        }
        let old = tempfile::Builder::new()
            .prefix("previous-")
            .tempdir_in(root)?;
        let backup = old.path().join("bin");
        fs::rename(dest, &backup)?;
        if let Err(e) = fs::rename(&bin, dest) {
            if fs::rename(&backup, dest).is_err() {
                let _ = old.keep();
            }
            bail!(e)
        }
        // An existing directory may contain user-supplied files. Preserve it.
        let _ = old.keep();
    } else {
        fs::rename(&bin, dest)?;
    }
    check(dest, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_nonfree_and_wrong_license() {
        let v = "ffmpeg version test\nconfiguration: --enable-gpl --enable-version3";
        assert!(validate(v, "ffmpeg", true).is_ok());
        assert!(validate(&format!("{v} --enable-nonfree"), "ffmpeg", false).is_err());
        assert!(validate(&v.replace("--enable-version3", ""), "ffmpeg", true).is_err());
        assert!(validate(v, "ffprobe", true).is_err());
    }
    #[test]
    fn exact_sha256() {
        let sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify(&b"abc"[..], sha).is_ok());
        assert!(verify(&b"abd"[..], sha).is_err());
    }
    #[test]
    fn pins_documented() {
        let notices = include_str!("../../THIRD_PARTY_NOTICES.txt");
        let pins: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
        assert_eq!(pins.as_object().unwrap().len(), 4);
        for src in pins.as_object().unwrap().values() {
            for k in ["from", "source", "scripts"] {
                assert!(notices.contains(src[k].as_str().unwrap()))
            }
            for a in src["files"].as_array().unwrap() {
                for k in ["url", "sha256"] {
                    assert!(notices.contains(a[k].as_str().unwrap()))
                }
            }
        }
    }
    #[cfg(feature = "verify-download")]
    #[test]
    fn pinned_download_installs_and_reopens_offline() -> Result<()> {
        let dir = tempfile::tempdir()?;
        // CI can keep a fresh install for subsequent tests. Never replace existing developer tools.
        let dest = std::env::var_os("SHRINK_NEW_TEST_BIN")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.path().join("bin"));
        ensure!(!dest.exists(), "Test destination must be new");
        let tools = install(&dest)?;
        let reopened = check(&dest, true)?;
        assert_eq!(tools.ffmpeg, reopened.ffmpeg);
        assert_eq!(tools.ffprobe, reopened.ffprobe);
        Ok(())
    }
    #[test]
    fn only_expected_entries() {
        let d = tempfile::tempdir().unwrap();
        for p in [
            "bin/ffmpeg.exe",
            "bin/ffplay.exe",
            "bin/../ffprobe",
            "other/tool.dll",
            "bin/avcodec-63.dll",
        ] {
            extract_entry(Path::new(p), "bin", d.path(), io::empty()).unwrap()
        }
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
    }
}

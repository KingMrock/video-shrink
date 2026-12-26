"""Check and label the Tauri WiX MSI installer and build a portable Windows ZIP."""
import hashlib
import json
from pathlib import Path
import shutil
import zipfile


root = Path(__file__).resolve().parents[1]
dist = root / "dist"
release = root / "src-tauri/target/release"
version = json.loads((root / "src-tauri/tauri.conf.json").read_text(encoding="utf-8"))["version"]
base = f"VideoShrink-{version}-win-x64"
msis = sorted((release / "bundle/msi").glob("*.msi"))
if not msis:
    raise SystemExit("Expected a WiX .msi installer under target/release/bundle/msi/")
installer = msis[0]
binary = release / "VideoShrink.exe"
msi_bytes = installer.read_bytes()
if len(msi_bytes) >= 15_000_000:
    raise SystemExit(f"Expected an MSI installer below 15 MB, got {len(msi_bytes):,} bytes")
for image in [binary.read_bytes(), msi_bytes]:
    for path in (root, Path.home()):
        for encoding in ("utf-8", "utf-16le"):
            if str(path).encode(encoding) in image:
                raise SystemExit("Remap local paths with CARGO_ENCODED_RUSTFLAGS before packaging")

dist.mkdir(exist_ok=True)
msi_out = dist / f"{base}.msi"
archive = dist / f"{base}.zip"
shutil.copyfile(installer, msi_out)
shutil.copyfile(binary, dist / binary.name)
with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as portable:
    portable.write(binary, binary.name)
    for name in ("LICENSE", "THIRD_PARTY_NOTICES.txt", "licenses/GPL-3.0.txt"):
        portable.write(root / name, name)
sums = "".join(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n"
               for path in (msi_out, archive))
(dist / "SHA256SUMS.txt").write_text(sums, encoding="ascii", newline="\n")
print(f"MSI installer: {len(msi_bytes):,} bytes")
print(sums, end="")

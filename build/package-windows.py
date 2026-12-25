"""Check and label the Tauri NSIS installer and build a portable Windows ZIP."""
import hashlib
import json
from pathlib import Path
import re
import shutil
import zipfile


root = Path(__file__).resolve().parents[1]
dist = root / "dist"
release = root / "src-tauri/target/release"
version = json.loads((root / "src-tauri/tauri.conf.json").read_text(encoding="utf-8"))["version"]
base = f"VideoShrink-{version}-win-x64"
installer = release / "bundle/nsis" / f"Video Shrink_{version}_x64-setup.exe"
binary = release / "VideoShrink.exe"
pe = installer.read_bytes()
if len(pe) >= 10_000_000 or not re.search(rb'<requestedExecutionLevel\s+level="asInvoker"', pe):
    raise SystemExit("Expected an asInvoker installer below 10 MB")
for image in [binary.read_bytes(), pe]:
    for path in (root, Path.home()):
        for encoding in ("utf-8", "utf-16le"):
            if str(path).encode(encoding) in image:
                raise SystemExit("Remap local paths with CARGO_ENCODED_RUSTFLAGS before packaging")

dist.mkdir(exist_ok=True)
setup = dist / f"{base}-setup.exe"
archive = dist / f"{base}.zip"
shutil.copyfile(installer, setup)
shutil.copyfile(binary, dist / binary.name)
with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as portable:
    portable.write(binary, binary.name)
    for name in ("LICENSE", "THIRD_PARTY_NOTICES.txt", "licenses/GPL-3.0.txt"):
        portable.write(root / name, name)
sums = "".join(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n"
               for path in (setup, archive))
(dist / "SHA256SUMS.txt").write_text(sums, encoding="ascii", newline="\n")
print(f"Installer: {len(pe):,} bytes, asInvoker")
print(sums, end="")

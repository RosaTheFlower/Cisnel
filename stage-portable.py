# SPDX-License-Identifier: GPL-3.0-or-later
"""Build the offline Windows payload with py -3.13 -B stage-portable.py [--publico] [--reaproveitar].

--publico leaves Inkscape and Ghostscript out and writes target/publico/portable.zip.
--reaproveitar keeps the current package, or converts the one an older version made.
"""
from pathlib import Path
import os
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parent
TARGET = ROOT / "target"
PYTHON = Path(sys.base_prefix)
DRIVER = "inkscape-silhouette-308df83e4e2fb90bfd009b256c8d450971620552"
LIBS = ("vision-libs", "plotter-libs", "embroidery-libs")
CONVERTERS = ("ghostscript", "inkscape")
# libusb_package only carried the DLL, which now travels alone. OpenCV loads the video DLL on demand.
LEFT_OUT = ("plotter-libs/libusb_package", "plotter-libs/importlib_resources",
            "vision-libs/cv2/opencv_videoio_ffmpeg")
OLD_DLL, DLL = "plotter-libs/libusb_package/libusb-1.0.dll", "plotter-libs/libusb-1.0.dll"
CACHES = {"__pycache__", ".git", ".pytest_cache", ".mypy_cache", ".ruff_cache"}


def notices():
    """Our own licence files, by name inside the package."""
    files = [ROOT / "LICENSE", ROOT / "CREDITOS.md",
             *sorted((ROOT / "licencas").glob("*.txt")), *sorted((ROOT / "licencas").glob("*.md"))]
    return {f.relative_to(ROOT).as_posix(): f for f in files}


def placed(name, public):
    """Where a component file goes in the package. None leaves it out."""
    if name == OLD_DLL:
        return DLL
    if name.startswith(LEFT_OUT) or (public and name.split("/")[0] in CONVERTERS):
        return None
    return name


def tree(archive, root, prefix, stdlib=False):
    if not root.is_dir():
        raise FileNotFoundError(root)
    skip = CACHES | ({"site-packages", "test", "tests"} if stdlib else set())
    for base, dirs, files in root.walk():
        dirs[:] = sorted(d for d in dirs if d not in skip)
        if any((base / d).is_junction() or (base / d).is_symlink() for d in dirs):
            raise ValueError(f"Unexpected directory link in {base}")
        for name in sorted(files):
            path = base / name
            if path.suffix.lower() in {".pyc", ".pyo"}:
                continue
            if stdlib and name.startswith(("_test", "_ctypes_test")):
                continue
            if path.is_symlink():
                raise ValueError(f"Unexpected link: {path}")
            place = placed(prefix + "/" + path.relative_to(root).as_posix(), False)
            if place and place not in archive.NameToInfo:
                archive.write(path, place)


def package(archive, public):
    for name in ("python.exe", "python313.dll", "python3.dll", "LICENSE.txt"):
        archive.write(PYTHON / name, "python/" + name)
    for dll in PYTHON.glob("vcruntime*.dll"):
        archive.write(dll, "python/" + dll.name)
    # OpenCV needs MSVCP140.dll by its original name. NumPy includes the
    # Microsoft runtime under a hash-qualified filename for its own modules.
    msvcp, = (TARGET / "vision-libs/numpy.libs").glob("msvcp140-*.dll")
    archive.write(msvcp, "python/msvcp140.dll")
    archive.writestr("python/python313._pth", ".\nLib\nDLLs\n")
    for name in ("Lib", "DLLs"):
        tree(archive, PYTHON / name, "python/" + name, stdlib=True)
    for name in (*LIBS, DRIVER, *(() if public else CONVERTERS)):
        print("Packing", name, flush=True)
        tree(archive, TARGET / name, name)
    if public:
        return
    # A fresh Ghostscript extraction may omit the VC runtime. Use the same
    # local files as the private Python distribution in that case.
    for name in ("msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"):
        if not (TARGET / "ghostscript/bin" / name).is_file():
            source = msvcp if name == "msvcp140.dll" else PYTHON / name
            archive.write(source, "ghostscript/bin/" + name)


def convert(archive, old, public):
    """Copy the components of a package made by an older version."""
    own = notices()
    for item in old.infolist():
        name = placed(item.filename, public)
        if item.is_dir() or not name or name in own or name in archive.NameToInfo:
            continue
        copy = zipfile.ZipInfo(name, item.date_time)
        copy.compress_type, copy.file_size = zipfile.ZIP_DEFLATED, item.file_size
        copy.compress_level = archive.compresslevel
        with old.open(item) as source, archive.open(copy, "w") as target:
            shutil.copyfileobj(source, target, 1 << 20)


def current(path, public):
    """Whether this version can use the package as it is."""
    try:
        with zipfile.ZipFile(path) as archive:
            check_names(archive, public)
            return all(archive.read(name) == file.read_bytes() for name, file in notices().items())
    except (OSError, ValueError, KeyError, zipfile.BadZipFile):
        return False


CHECK = """
from pathlib import Path
import sys, ctypes
base = Path.cwd()
assert Path(sys.base_prefix).resolve() == (base / "python").resolve()
assert all(Path(p).resolve().is_relative_to(base) for p in sys.path), sys.path
sys.path[:0] = sys.argv[1:]
import numpy as np
import cv2, pyembroidery
assert cv2.countNonZero(np.eye(3, dtype=np.uint8)) == 3
assert np.linalg.det(np.eye(3)) == 1
import usb.core, usb.backend.libusb1
dll = str(base / "plotter-libs" / "libusb-1.0.dll")
assert usb.backend.libusb1.get_backend(find_library=lambda _: dll) is not None
from bleak.backends.winrt.client import BleakClientWinRT
from bleak.backends.winrt.scanner import BleakScannerWinRT
from silhouette.BLETransport import BLETransport
from silhouette.Transport import USBTransport
from silhouette.Graphtec import SilhouetteCameo
print("Verified Python", sys.version.split()[0], "NumPy", np.__version__,
      "OpenCV", cv2.__version__, "pyembroidery, PyUSB, libusb, Bleak, WinRT and Graphtec")
"""


def check_names(archive, public):
    names = archive.namelist()
    needed = ["python/python.exe", "python/LICENSE.txt", "python/vcruntime140.dll",
              "python/vcruntime140_1.dll", "python/msvcp140.dll", DLL, DRIVER + "/LICENSE", *notices()]
    if not public:
        needed += ["inkscape/bin/inkscape.com", "inkscape/share/inkscape/doc/COPYING",
                   "ghostscript/bin/gswin64c.exe", "ghostscript/bin/gsdll64.dll",
                   "ghostscript/doc/COPYING"]
    for name in needed:
        archive.getinfo(name)
    if len(names) != len(set(names)):
        raise ValueError("Repeated name in the package")
    for name in names:
        if placed(name, public) != name:
            raise ValueError("Should stay out of the package: " + name)
    for dll in () if public else ("MSVCP140.dll", "VCRUNTIME140.dll", "VCRUNTIME140_1.dll"):
        if not any(n.lower() == "ghostscript/bin/" + dll.lower() for n in names):
            raise FileNotFoundError("ghostscript/bin/" + dll)
    for name in names:
        if name.startswith(LIBS) and name.endswith(".dist-info/METADATA"):
            prefix = name.removesuffix("METADATA")
            if not any(n.startswith(prefix) and Path(n).name.upper().startswith("LICENSE")
                       for n in names):
                raise ValueError("Missing license in " + prefix)
    return names


def verify(archive, public):
    names = check_names(archive, public)
    corrupt = archive.testzip()
    if corrupt:
        raise ValueError("CRC failed: " + corrupt)
    with tempfile.TemporaryDirectory(dir=TARGET) as temp:
        root = Path(temp)
        for name in names:
            if not name.startswith("inkscape/"):
                archive.extract(name, root)
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith("PYTHON")}
        env["PATH"] = str(Path(os.environ["SystemRoot"]) / "System32")
        if not public:
            subprocess.run([root / "ghostscript/bin/gswin64c.exe", "--version"],
                           cwd=root, env=env, check=True, timeout=30)
        subprocess.run([root / "python/python.exe", "-I", "-B", "-c", CHECK,
                        *(root / name for name in (*LIBS, DRIVER))],
                       cwd=root, env=env, check=True, timeout=90)
    print(len(names), "files verified", flush=True)


def make_room(folder, old, public):
    """Drop what earlier runs left behind and stop early when the disk is short."""
    for name in folder.iterdir():
        if name.name == "candidate.zip" or re.fullmatch(r"portable-[0-9A-F]{16}\.o", name.name):
            name.unlink()
    if not old:
        return
    with zipfile.ZipFile(old) as source:
        items = [i for i in source.infolist() if placed(i.filename, public)]
    # The new package beside the old one, and the copy unpacked for the check.
    # Later the resource and the program take about three packages, with the check copy gone.
    package = sum(i.compress_size for i in items)
    unpacked = sum(i.file_size for i in items if not i.filename.startswith("inkscape/"))
    need = max(package + unpacked, 3 * package) + 300_000_000
    free = shutil.disk_usage(folder).free
    if free < need:
        raise SystemExit(f"Falta espaço no disco {folder.anchor} Livre: {free / 1e9:.1f} GB. "
                         f"Necessário: {need / 1e9:.1f} GB. Nada foi alterado no pacote.")


def build(public, reuse, check=verify):
    folder = TARGET / "publico" if public else TARGET
    output, candidate = folder / "portable.zip", folder / "candidate.zip"
    folder.mkdir(exist_ok=True)
    if reuse and current(output, public):
        make_room(folder, None, public)
        print("Pacote mantido:", output)
        return
    old = next((p for p in (TARGET / "portable.zip", output) if reuse and p.is_file()), None)
    make_room(folder, old, public)
    try:
        with zipfile.ZipFile(candidate, "w", zipfile.ZIP_DEFLATED, compresslevel=4) as archive:
            if old:
                print(f"Atualizando {old} com os componentes que ele já tem.", flush=True)
                with zipfile.ZipFile(old) as source:
                    convert(archive, source, public)
            else:
                package(archive, public)
            for name, file in notices().items():
                archive.write(file, name)
        with zipfile.ZipFile(candidate) as archive:
            check(archive, public)
        candidate.replace(output)
    finally:
        candidate.unlink(missing_ok=True)
    print(output, output.stat().st_size, "bytes")


if __name__ == "__main__":
    if sys.platform != "win32" or sys.version_info[:2] != (3, 13) or sys.maxsize <= 2**32:
        raise SystemExit("Requires 64-bit CPython 3.13 for Windows")
    options = set(sys.argv[1:])
    if options - {"--publico", "--reaproveitar"}:
        raise SystemExit(__doc__)
    build("--publico" in options, "--reaproveitar" in options)

# SPDX-License-Identifier: GPL-2.0-or-later
"""Offline Windows USBPRINT tests. Never access a plotter."""
import io
import json
import runpy
import sys
from unittest.mock import Mock, patch
import tempfile
from pathlib import Path
from multiprocessing.connection import Pipe
import unittest

transport = runpy.run_path(str(Path(__file__).with_name("usbprint.py")))
Device = transport["_UsbPrint"]
windows = unittest.skipUnless(sys.platform == "win32", "Só no Windows")
SCRIPT = Path(__file__).with_name("plotter.py")
TARGET = SCRIPT.parents[1] / "target"
sys.path.insert(0, str(TARGET / "plotter-libs"))
import usb.backend.libusb1
import usb.core


def run_plotter(request, base=TARGET, find=None, **names):
    """Runs the adapter with PyUSB's search replaced. Returns the exit code and both outputs."""
    out, err, code = io.StringIO(), io.StringIO(), 0
    with patch.object(usb.core, "find", find or Mock(return_value=[])), \
         patch.object(sys, "argv", [str(SCRIPT), str(base)]), \
         patch.object(sys, "path", sys.path.copy()), \
         patch.object(sys, "stdin", io.StringIO(json.dumps(request))), \
         patch.object(sys, "stdout", out), patch.object(sys, "stderr", err):
        try:
            runpy.run_path(str(SCRIPT), run_name="__main__", init_globals=names)
        except SystemExit as error:
            code = error.code
    return code, out.getvalue(), err.getvalue()


class WindowsTransport(unittest.TestCase):
    @windows
    def test_roundtrip(self):
        a, b = Pipe()
        with a, b:
            device = Device.__new__(Device)
            device.handle = a.fileno()
            self.assertEqual(device.write(1, b"hello", timeout=500), 5)
            self.assertEqual(b.recv_bytes(), b"hello")
            b.send_bytes(b"reply")
            self.assertEqual(device.read(130, 64, timeout=500), b"reply")
            with self.assertRaises(TimeoutError):
                device.read(130, 64, timeout=10)
            b.send_bytes(b"again")
            self.assertEqual(device.read(130, 64, timeout=500), b"again")

    @windows
    def test_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "test.bin"
            path.touch()
            device = Device(str(path), 0x3844, 1)
            try:
                self.assertEqual(device.write(1, b"abc"), 3)
            finally:
                device.close()
                device.close()
            self.assertEqual(path.read_bytes(), b"abc")

    def test_ambiguous(self):
        open_device = transport["open_usbprint"]
        for matches in [[], ["a", "b"]]:
            open_device.__globals__["_usbprint_paths"] = lambda *args: matches
            if matches:
                with self.assertRaises(ValueError):
                    open_device(0x3844, 1)
            else:
                self.assertIsNone(open_device(0x3844, 1))


class StatusQuery(unittest.TestCase):
    def query(self, reply, model="Silhouette_Cameo5_Alpha"):
        request = {"status": "USB", "address": "3844:0001:1:17", "model": model}
        dev = Mock(idVendor=0x3844, idProduct=1, bus=1, address=17)
        find = Mock(side_effect=lambda find_all, backend, idVendor, idProduct: (
            [dev] if (idVendor, idProduct) == (0x3844, 1) else []))
        self.native = Mock(bus=1, address=17)
        self.native.read.side_effect = [TimeoutError(), reply]
        self.native.write.return_value = 2
        # On Windows the adapter opens USBPRINT. Elsewhere it wraps the PyUSB device.
        with patch.object(sys, "platform", "win32"):
            self.code, output, _ = run_plotter(
                request, find=find, open_usbprint=Mock(return_value=self.native))
        return json.loads(output) if output else None

    def test_status_only(self):
        for reply, state in [(b"0\x03", "ready"), (b"1\x03", "moving"),
                             (b"2\x03", "unloaded"), (b"9\x03", "unknown"),
                             (TimeoutError(), "unknown")]:
            with self.subTest(state=state):
                self.assertEqual(self.query(reply), state)
                self.native.write.assert_called_once_with(1, b"\x1b\x05", timeout=10000)
                self.native.close.assert_called()

    def test_wrong_model(self):
        self.query(b"0\x03", model="other")
        self.assertEqual(self.code, 1)
        self.native.write.assert_not_called()
        self.native.close.assert_called()


class UsbLibrary(unittest.TestCase):
    """The scan uses PyUSB alone. The DLL is a loose file, in the new place or in the old one."""

    def scan(self, *places, find=None):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            for place in places:
                path = base / "plotter-libs" / place
                path.parent.mkdir(parents=True, exist_ok=True)
                path.touch()
            driver = next(TARGET.glob("inkscape-silhouette-*/silhouette")).parent
            find = find or Mock(return_value=[])
            with patch.object(usb.backend.libusb1, "get_backend", Mock(return_value="libusb")) as load, \
                 patch.object(sys, "path", [str(driver), *sys.path]), \
                 patch.dict(sys.modules, {"libusb_package": None}):
                code, out, err = run_plotter({"scan": "USB"}, base, find)
                used = [Path(c.kwargs["find_library"]("usb-1.0")).relative_to(base / "plotter-libs").as_posix()
                        for c in load.call_args_list]
            backends = {c.kwargs["backend"] for c in find.call_args_list}
            return code, out.strip(), err, used, backends

    def test_place(self):
        new, old = "libusb-1.0.dll", "libusb_package/libusb-1.0.dll"
        for places, used in [([new], new), ([old], old), ([new, old], new)]:
            with self.subTest(places=places):
                self.assertEqual(self.scan(*places), (0, "[]", "", [used], {"libusb"}))

    def test_missing(self):
        # Without the DLL, PyUSB may still find a copy installed in the system.
        self.assertEqual(self.scan(), (0, "[]", "", [], {None}))
        code, out, err, _, _ = self.scan(find=Mock(side_effect=usb.core.NoBackendError("none")))
        self.assertEqual((code, out), (1, ""))
        self.assertIn("libusb-1.0.dll falta ou não abriu", err)


if __name__ == "__main__":
    unittest.main()

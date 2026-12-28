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


class FakeAlpha:
    """Answers like a Cameo 5 Alpha and keeps every command it receives."""
    bus, address = 1, 17

    def __init__(self, tools, marks=b"    0\x03"):
        self.tools, self.marks, self.got, self.answers = tools, marks, b"", []

    def write(self, endpoint, data, timeout=None):
        data = bytes(data)
        self.got += data
        if data == b"\x1b\x05":
            self.answers.append(b"0\x03")
        elif data == b"\x1b\x15":
            self.answers.append(self.tools + b"\x03")
        elif data.startswith(b"TB12"):
            self.answers.append(self.marks)
        elif data == b"FG\x03":
            self.answers.append(b"CAMEO 5 ALPHA V1.02\x03")
        return len(data)

    def read(self, endpoint, size, timeout=None):
        if not self.answers:
            raise TimeoutError()
        return self.answers.pop(0)

    def close(self):
        pass


class CutSettings(unittest.TestCase):
    """What reaches the machine for force, speed and depth."""

    def cut(self, tools=b"2,0", marks=False, reply=b"    0\x03", **changes):
        stage = dict(action="Cut", holder=1, auto=False, knife="Standard", corners=False, overcut=[0.1, 0.1],
                     blade=3, speed=5, pressure=12, passes=1, paths=[[[60, 60], [90, 60], [90, 90]]])
        stage.update(changes)
        job = dict(link="USB", address="3844:0001:1:17", model="Silhouette_Cameo5_Alpha", mat="cameo_12x12",
                   size=[210, 297], marks=marks, quad=marks, registration=[[10, 10], [190, 277]],
                   track=False, feed=False, feed_margin=0, stages=[stage])
        dev = Mock(idVendor=0x3844, idProduct=1, bus=1, address=17)
        find = Mock(side_effect=lambda find_all, backend, idVendor, idProduct: (
            [dev] if (idVendor, idProduct) == (0x3844, 1) else []))
        self.native = FakeAlpha(tools, reply)
        with patch.object(sys, "platform", "win32"):
            code, out, err = run_plotter(job, find=find, open_usbprint=Mock(return_value=self.native))
        return code, self.native.got.split(b"\x03"), err, out

    def test_values_arrive(self):
        for force, speed, blade in [(1, 1, 1), (12, 5, 3), (33, 10, 10), (34, 20, 4), (40, 30, 7)]:
            with self.subTest(force=force):
                code, got, err, _ = self.cut(pressure=force, speed=speed, blade=blade, auto=True)
                self.assertEqual((code, err), (0, ""))
                # The last force is the one that counts.
                self.assertEqual([c for c in got if c.startswith(b"FX")][-1], b"FX%d,1" % force)
                self.assertIn(b"!%d,1" % speed, got)
                self.assertEqual(got.count(b"TF%d,1" % blade), 1)
                cut = next(i for i, c in enumerate(got) if c.startswith(b"D"))
                self.assertLess(got.index(b"TF%d,1" % blade), cut)

    def test_slow_speed_follows_a_whole_one(self):
        for speed, whole in [(0.1, 1), (0.9, 1), (2.5, 2), (29.9, 29)]:
            with self.subTest(speed=speed):
                code, got, err, _ = self.cut(speed=speed)
                self.assertEqual((code, err), (0, ""))
                sent = [c for c in got if c.startswith(b"!")]
                self.assertEqual(sent, [b"!%d,1" % whole, b"!%g,1" % speed])
        self.assertEqual([c for c in self.cut(speed=5)[1] if c.startswith(b"!")], [b"!5,1"])

    def test_autoblade_found(self):
        # The person left "Lâmina manual" chosen, but the machine sees an AutoBlade.
        self.assertIn(b"TF3,1", self.cut(b"2,0")[1])
        for tools in [b"1,0", b"3,0", b"0,0", b"?"]:
            self.assertNotIn(b"TF3,1", self.cut(tools)[1])
        # Without a clear answer, or with an unknown code, the choice in the screen holds.
        for tools in [b"0,0", b"9,0", b"?"]:
            code, got, _, out = self.cut(tools, auto=True)
            self.assertEqual(code, 0, tools)
            self.assertIn(b"TF3,1", got)
            self.assertTrue(json.loads(out)["tools"][0]["sent"])

    def test_wrong_tool_stops_before_moving(self):
        code, got, err, _ = self.cut(b"1,0", auto=True)
        self.assertEqual(code, 1)
        self.assertIn("catraca", err)
        self.assertFalse([c for c in got if c[:1] in (b"M", b"D")])
        code, got, err, _ = self.cut(pressure=41)
        self.assertEqual(code, 1)
        self.assertIn("limite do modelo, que é 40", err)

    def test_other_actions_never_send_depth(self):
        for changes in [dict(action="Draw"), dict(action="Score"), dict(holder=2)]:
            code, got, err, _ = self.cut(b"2,2", **changes)
            self.assertEqual((code, err), (0, ""))
            self.assertFalse([c for c in got if c.startswith(b"TF")])

    def test_marks_not_found(self):
        code, got, err, _ = self.cut(marks=True, reply=b"    1\x03")
        self.assertEqual(code, 1)
        self.assertIn("não encontrou as marcas", err)
        self.assertIn(b"TB51,400", got)
        self.assertIn(b"TB53,10", got)
        self.assertFalse([c for c in got if c.startswith(b"D")])
        self.assertEqual(self.cut(marks=True)[0], 0)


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

# SPDX-License-Identifier: GPL-2.0-or-later
"""Windows USB printer-class transport. Uses the existing usbprint.sys binding."""
def _usbprint_paths(vid, pid):
    import ctypes as c
    import uuid
    cm = c.WinDLL("cfgmgr32")
    guid = c.create_string_buffer(uuid.UUID("28d78fad-5a12-11d1-ae5b-0000f803a8c2").bytes_le)
    size = c.c_ulong()
    for _ in range(3):
        code = cm.CM_Get_Device_Interface_List_SizeW(c.byref(size), guid, None, 0)
        if code:
            raise RuntimeError(f"Falha ao enumerar USBPRINT ({code}).")
        data = c.create_unicode_buffer(max(1, size.value))
        code = cm.CM_Get_Device_Interface_ListW(guid, None, data, size, 0)
        if code == 26:  # CR_BUFFER_SMALL after hotplug
            continue
        if code:
            raise RuntimeError(f"Falha ao localizar USBPRINT ({code}).")
        prefix = rf"\\?\usb#vid_{vid:04x}&pid_{pid:04x}"
        return [s for s in data[:].split("\0") if s.lower().startswith((prefix+"#",prefix+"&"))]
    raise RuntimeError("Dispositivos USB mudaram durante a busca. Repita a busca.")


class _UsbPrint:
    def __init__(self, path, vid, pid):
        import _winapi as w
        self.idVendor, self.idProduct = vid, pid
        self.handle = w.CreateFile(path, 0xc0000000, 3, 0, 3, w.FILE_FLAG_OVERLAPPED, 0)

    def close(self):
        import _winapi as w
        if self.handle is not None:
            handle, self.handle = self.handle, None
            w.CloseHandle(handle)

    def _transfer(self, value, timeout, writing):
        import _winapi as w
        fn = w.WriteFile if writing else w.ReadFile
        op, status = fn(self.handle, value, overlapped=True)
        if status == w.ERROR_IO_PENDING:
            if w.WaitForSingleObject(op.event, max(1, int(timeout or 5000))) == w.WAIT_TIMEOUT:
                op.cancel()
        count, code = op.GetOverlappedResult(True)
        if code == 995 and not writing:
            raise TimeoutError("Sem resposta da máquina via USB.")
        if code:
            raise RuntimeError(f"USBPRINT Windows ({code}). Verifique a máquina antes de repetir.")
        if writing:
            if count != len(value):
                raise RuntimeError("Escrita USB incompleta. Confira a máquina antes de repetir.")
            return count
        if not count:
            raise TimeoutError("Resposta USB vazia.")
        return op.getbuffer()[:count]

    def write(self, endpoint, data, timeout=None, **kwargs):
        try:
            return self._transfer(bytes(data), timeout, True)
        except OSError as exc:
            # Graphtec retries ETIMEDOUT, unsafe after a potentially partial write.
            raise RuntimeError(f"Envio USB interrompido. Confira a máquina. {exc}") from exc

    def read(self, endpoint, size, timeout=None, **kwargs):
        return self._transfer(size, timeout, False)


def open_usbprint(vid, pid):
    paths = _usbprint_paths(vid, pid)
    if not paths:
        return None
    if len(paths) != 1:
        raise ValueError("Mais de uma máquina USBPRINT do mesmo modelo. Conecte uma por vez.")
    return _UsbPrint(paths[0], vid, pid)

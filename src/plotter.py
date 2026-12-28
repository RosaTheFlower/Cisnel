# SPDX-License-Identifier: GPL-2.0-or-later
# Estende o driver inkscape-silhouette (GPLv2), de seus autores: jw@suse.de,
# juewei@fabmail.org, Alexander Wenger, Johann Gail e colaboradores.
"""Process adapter for the pinned inkscape-silhouette driver. One invocation per device."""
import io
import json
import sys
from pathlib import Path

base = Path(sys.argv[1])
sys.path[:0] = [str(base / "plotter-libs"), str(base / "inkscape-silhouette-308df83e4e2fb90bfd009b256c8d450971620552")]
from silhouette.Transport import USBTransport
from silhouette.Graphtec import (SilhouetteCameo, DEVICE, CAMEO_MATS,
                                  PRODUCTS_WITH_TWO_TOOLS, PRODUCTS_WITH_AUTOBLADE_DEPTH,
                                  PRODUCT_LINE_CAMEO4, SILHOUETTE_CAMEO4_TOOL_AUTOBLADE,
                                  SILHOUETTE_CAMEO4_TOOL_ROTARYBLADE, SILHOUETTE_CAMEO4_TOOL_PEN)


def libusb():
    """The DLL stays a separate, replaceable file. Older folders keep it inside libusb_package."""
    import usb.backend.libusb1
    for place in ("libusb-1.0.dll", "libusb_package/libusb-1.0.dll"):
        dll = base / "plotter-libs" / place
        if dll.is_file():
            return usb.backend.libusb1.get_backend(find_library=lambda _: str(dll))
    return None  # PyUSB then looks for a copy installed in the system.


def usb_devices():
    import usb.core
    backend = libusb()
    for model in DEVICE:
        try:
            found = usb.core.find(find_all=True, backend=backend,
                                  idVendor=model["vendor_id"], idProduct=model["product_id"])
        except usb.core.NoBackendError as error:
            raise ValueError("O componente USB libusb-1.0.dll falta ou não abriu. "
                             "Bluetooth e simulação continuam funcionando.") from error
        for dev in found:
            key = f"{dev.idVendor:04x}:{dev.idProduct:04x}:{dev.bus}:{dev.address}"
            yield key, model, dev


class Offline(SilhouetteCameo):
    def _find_usb_device(self):
        self.hardware = {"name": "Simulador"}
        return None


class USBPrintTransport(USBTransport):
    def close(self):
        # The upstream USBTransport relies on PyUSB garbage collection.
        self.dev.close()


class SelectedUSB(SilhouetteCameo):
    def __init__(self, address, **options):
        self.address = address
        super().__init__(**options)

    def _find_usb_device(self):
        devices = list(usb_devices())
        matches = [(m, d) for key, m, d in devices if key == self.address]
        if len(matches) != 1:
            raise ValueError("A máquina escolhida não está mais no USB. Confira o cabo e procure de novo em Conexão.")
        self.hardware, device = matches[0]
        if sys.platform == "win32":
            # USBPRINT paths identify the model but lack the PyUSB bus/address.
            # Never guess between identical machines or retry after a write.
            ids = device.idVendor, device.idProduct
            if sum((d.idVendor, d.idProduct) == ids for _, _, d in devices) == 1:
                native = open_usbprint(*ids)
                if native is not None:
                    self.transport = USBPrintTransport(native)
                    return None  # Graphtec wraps only non-None returns in PyUSB.

        from usb.core import USBError
        try:
            configuration = device.get_active_configuration()
        except NotImplementedError as error:
            if sys.platform != "win32":
                raise
            raise ValueError("O USB desta máquina não abriu. Confira o cabo e deixe só uma "
                             "máquina deste modelo conectada.") from error
        except USBError as error:
            if "Configuration not set" not in str(error):
                raise
            configuration = None
        if configuration is None:
            device.set_configuration()
        return device


def usb_status(request):
    device = SelectedUSB(request["address"], log=io.StringIO(), dry_run=True)
    try:
        if device.hardware["name"] != request["model"]:
            raise ValueError(wrong_model(device.hardware))
        if device.transport is None:
            raise ValueError("A máquina não abriu pelo USB. Confira o cabo e se ela está ligada.")
        state = device.status()
        return state if state in ("ready", "moving", "unloaded") else "unknown"
    finally:
        if device.transport is not None:
            device.transport.close()


def check_knife(device, knife, holder, offline):
    """The rotary and kraft blades exist from the Cameo 4 line on. Trust the machine's own detection."""
    if stage_blade_unavailable(device, knife, holder):
        raise ValueError("Esta lâmina não serve neste suporte ou modelo de máquina.")
    if offline:
        return
    # "none" means that the machine did not answer. Holder values follow the pinned driver.
    answer = device.get_tool_setup()
    if answer == "none":
        return
    try:
        found = int(answer.split(",")[holder - 1])
    except (ValueError, IndexError):
        return
    wrong = found != SILHOUETTE_CAMEO4_TOOL_ROTARYBLADE if knife == "Rotary" else found in (
        SILHOUETTE_CAMEO4_TOOL_AUTOBLADE, SILHOUETTE_CAMEO4_TOOL_ROTARYBLADE, SILHOUETTE_CAMEO4_TOOL_PEN)
    if wrong:
        name = "rotativa" if knife == "Rotary" else "kraft"
        raise ValueError(f"A máquina não encontrou a lâmina {name} no suporte {holder}. "
                         "Confira a ferramenta e a trava antes de enviar.")


def stage_blade_unavailable(device, knife, holder):
    product = device.product_id()
    if knife == "Rotary" or holder == 2:
        return holder != 2 or product not in PRODUCT_LINE_CAMEO4 or product not in PRODUCTS_WITH_TWO_TOOLS
    return knife != "Kraft" or product not in PRODUCTS_WITH_AUTOBLADE_DEPTH


MANUAL_TOOLS = {1: "uma lâmina de catraca", 3: "uma lâmina de corte profundo", 4: "uma lâmina kraft",
                5: "uma lâmina rotativa", 7: "uma caneta"}


NOT_READY = {"moving": "A máquina ainda está em movimento. Espere ela parar e envie de novo.",
             "unloaded": "Não há material carregado. Coloque a folha, carregue pelo botão da máquina e envie de novo."}


def wrong_model(hardware):
    name = hardware["name"].removeprefix("Silhouette_").replace("_", " ")
    return f"A máquina conectada é outra: {name}. Escolha esse modelo em Trocar, no alto do Enviar."


def tool_in(device, holder):
    """Code of the tool the machine sees in this holder, or None without a clear answer."""
    try:
        return int(device.get_tool_setup().split(",")[holder - 1])
    except (ValueError, IndexError):
        return None


def sends_depth(device, stage, found):
    """Only an AutoBlade takes its depth from the machine. The other blades are set by hand."""
    if (stage["holder"] != 1 or stage["action"] != "Cut" or stage.get("knife", "Standard") != "Standard"
            or device.product_id() not in PRODUCTS_WITH_AUTOBLADE_DEPTH):
        return stage["auto"]
    if stage["auto"] and found in MANUAL_TOOLS:
        raise ValueError(f"O suporte 1 tem {MANUAL_TOOLS[found]}, e não a AutoBlade. Troque a ferramenta "
                         f"ou escolha Lâmina manual e ajuste a profundidade {stage['blade']} nela.")
    return stage["auto"] or found == SILHOUETTE_CAMEO4_TOOL_AUTOBLADE


def configure(device, stage, depth, tool, **options):
    """Tool settings. The pinned driver lowers the force to 33 on its second pass, even on machines
    that take 40, and drops the depth without a word when it doesn't know the tool."""
    holder, force = stage["holder"], stage["pressure"]
    send, sent = device.send_command, []

    # Only whole speeds are documented. The whole one goes first, so that a machine that refuses the
    # fraction stays slow instead of keeping whatever speed it had.
    speed, whole = stage["speed"], max(1, int(stage["speed"]))
    plain = [f"!{whole}", f"!{whole},{holder}"] if speed != whole else []

    def relay(command, *args, **kwargs):
        if command in plain:
            send(command, *args, **kwargs)
            sent.append(command)
            command = command.replace(f"!{whole}", f"!{speed:g}", 1)
        if force > 33 and command == f"FX33,{holder}":
            command = f"FX{force},{holder}"
        sent.extend(command if isinstance(command, list) else [command])
        return send(command, *args, **kwargs)

    device.send_command = relay
    if tool is None:
        # The driver would stop at an answer that it can't read.
        device.get_tool_setup = lambda: "none"
    try:
        device.setup(media=300, speed=whole, pressure=force, depth=stage["blade"], autoblade=depth,
                     pen=stage["action"] == "Draw", toolholder=holder, sharpencorners=stage["corners"],
                     sharpencorners_start=stage["overcut"][0], sharpencorners_end=stage["overcut"][1], **options)
    finally:
        del device.send_command
        vars(device).pop("get_tool_setup", None)
    if depth and (command := f"TF{stage['blade']},{holder}") not in sent:
        device.send_command(command)


def plot(job):
    link, address = job["link"], job["address"]
    offline = link == "Sim"
    log = io.StringIO()
    stream = io.BytesIO()
    options = dict(log=log, cmdfile=stream, dry_run=offline)
    if offline:
        device = Offline(force_hardware=job["model"], **options)
    elif link == "USB":
        device = SelectedUSB(address, **options)
    elif link == "BLE" and address:
        device = SilhouetteCameo(bluetooth_le=True, bluetooth_identifier=address, **options)
    elif link == "RFCOMM" and address:
        device = SilhouetteCameo(bluetooth_addr=address, **options)
    else:
        raise ValueError("Escolha a máquina de novo em Conexão.")
    try:
        hardware = device.hardware
        if hardware["name"] != job["model"]:
            raise ValueError(wrong_model(hardware))
        width, height = job["size"]
        quad = bool(job["marks"] and job.get("quad"))
        # The driver silently falls back to three marks on other models.
        if quad and not hardware.get("quadregmarks"):
            raise ValueError("Esta máquina não lê quatro marcas de registro. Ajuste em Marcas e impressão e imprima de novo.")
        (left, top), (reg_width, reg_height) = job["registration"]
        if job["marks"] and not (0 <= left and 0 <= top and
                                 40 < reg_width <= width - left + 0.001 and
                                 40 < reg_height <= height - top + 0.001):
            raise ValueError("As marcas de registro estão fora da folha ou perto demais umas das outras.")
        if width > hardware["width_mm"] + 0.001 or height > hardware["length_mm"]:
            raise ValueError("A folha é maior do que a máquina alcança. Diminua em Folha e base.")
        _, mat_h, mat_w = CAMEO_MATS[job["mat"]]
        if mat_w and (width > mat_w * 25.4 + 0.001 or height > mat_h * 25.4 + 0.001):
            raise ValueError("A folha é maior que a base escolhida. Troque a base ou diminua a folha em Folha e base.")
        if not offline and (state := device.status()) != "ready":
            raise ValueError(NOT_READY.get(state, "A máquina não está pronta. Veja se a tampa está fechada e se há "
                                                  "algum aviso no painel dela."))
        stages = job.get("stages", [job])
        if not stages:
            raise ValueError("Não há nada para cortar.")
        for stage in stages:
            holder = stage["holder"]
            if holder not in (1, 2) or (holder == 2 and device.product_id() not in PRODUCTS_WITH_TWO_TOOLS):
                raise ValueError("Esta máquina só tem o suporte 1. Passe as linhas do suporte 2 para ele.")
            knife = stage.get("knife", "Standard")
            if knife != "Standard":
                check_knife(device, knife, holder, offline)
            if stage["auto"] and (holder != 1 or device.product_id() not in PRODUCTS_WITH_AUTOBLADE_DEPTH):
                raise ValueError("A AutoBlade só funciona no suporte 1, da Cameo 3 em diante. Escolha Lâmina manual.")
            if stage["pressure"] > hardware.get("max_pressure", 33):
                raise ValueError(f"A força passa do limite do modelo, que é {hardware.get('max_pressure', 33)}.")
        # Everything is checked before the first command that moves the machine.
        found = [None if offline else tool_in(device, stage["holder"]) for stage in stages]
        depths = [sends_depth(device, stage, tool) for stage, tool in zip(stages, found)]
        path_count = point_count = 0
        bottom = max(point[1] for stage in stages for path in stage["paths"] for point in path)
        for index, stage in enumerate(stages):
            first, last = index == 0, index + 1 == len(stages)
            configure(device, stage, depths[index], found[index], cuttingmat=job["mat"], mediawidth=width, mediaheight=height,
                      trackenhancing=job["track"] and first, skip_init=not first)
            paths = [path for path in stage["paths"] for _ in range(stage["passes"])]
            # The driver bases the final feed on the bottom of its last path list only.
            extra = bottom - max(point[1] for path in paths for point in path)
            result = device.plot(mediawidth=width, mediaheight=height, pathlist=paths,
                                 regmark=job["marks"], regsearch=job["marks"], quadregmarks=quad,
                                 regoriginx=left, regoriginy=top, regwidth=reg_width, reglength=reg_height,
                                 skip_init=not first, skip_reset=not last,
                                 endposition="below" if job["feed"] else "start",
                                 end_paper_offset=extra + job["feed_margin"])
            if result["bbox"].get("clip", {}).get("count", 0):
                raise ValueError("Uma parte do corte cai fora da área da máquina. Traga as peças para dentro da folha.")
            if not offline and device.wait_for_ready(timeout=3600) != "ready":
                raise ValueError("A máquina não avisou que terminou. Veja na folha até onde ela cortou antes de enviar de novo.")
            path_count += len(paths)
            point_count += result["bbox"]["count"]
        data = stream.getvalue()
        if offline:
            commands = data.split(b"\x03")
            if job["marks"]:
                search = device.automatic_quad_regmark_test_mm_cmd if quad else device.automatic_regmark_test_mm_cmd
                expected = search(
                    reg_height, reg_width, max(top - 10, 0), max(left - 10, 0))
                if expected.encode() not in commands:
                    raise ValueError("A simulação falhou ao procurar as marcas de registro. Nada foi enviado à máquina.")
            if device.product_id() in PRODUCTS_WITH_TWO_TOOLS:
                for stage in stages:
                    expected = f"J{stage['holder']}".encode()
                    if expected not in commands:
                        raise ValueError("A simulação falhou ao escolher o suporte. Nada foi enviado à máquina.")
                    wanted = [f"FX{stage['pressure']},{stage['holder']}", f"!{stage['speed']:g},{stage['holder']}"]
                    if stage["auto"]:
                        wanted.append(f"TF{stage['blade']},{stage['holder']}")
                    if missing := [w for w in wanted if w.encode() not in commands]:
                        raise ValueError(f"A simulação não mandou estes ajustes: {', '.join(missing)}. Nada foi enviado à máquina.")
        tools = [{"holder": stage["holder"], "force": stage["pressure"], "speed": stage["speed"],
                  "blade": stage["blade"], "sent": depth, "found": tool}
                 for stage, depth, tool in zip(stages, depths, found)]
        return {"bytes":len(data), "paths":path_count, "points":point_count, "tools":tools}
    finally:
        if device.transport is not None:
            device.transport.close()


if __name__ == "__main__":
    try:
        request = json.load(sys.stdin)
        if "status" in request:
            if request["status"] != "USB":
                raise ValueError("O estado da máquina só pode ser consultado por USB.")
            answer = usb_status(request)
        elif request.get("scan") == "BLE":
            from silhouette.Graphtec import _match_bluetooth_hardware
            from silhouette.BLETransport import BLETransport
            from bleak.exc import BleakBluetoothNotAvailableError
            try:
                devices = BLETransport.discover(timeout=6)
            except BleakBluetoothNotAvailableError as exc:
                raise ValueError("O Bluetooth do computador está desligado ou não existe. Ligue nas configurações do Windows.") from exc
            answer = [[address, model["name"]]
                      for address, name in devices
                      if (model := _match_bluetooth_hardware(name))]
        elif request.get("scan"):
            answer = [[key, model["name"]] for key, model, _ in usb_devices()]
        else:
            answer = plot(request)
        print(json.dumps(answer))
    except Exception as exc:
        if "Couldn't find registration marks" in str(exc):
            exc = ValueError("A máquina não encontrou as marcas de registro. Confira se a folha foi impressa em "
                             "100%, com as marcas deste modelo, e se está no canto da base como na tela.")
        print(f"{type(exc).__name__}: {exc}", file=sys.stderr)
        sys.exit(1)





# Onde está o código-fonte

Itens do programa com licença que pede o código-fonte. Os textos das licenças estão nesta pasta.

| Item | Versão exata | Licença | Código-fonte |
|---|---|---|---|
| RustCut | a da janela Sobre | GPL-3.0 ou posterior | O endereço da janela Sobre, ou quem passou a cópia |
| Módulo de comunicação (`src/plotter.py` e `src/usbprint.py`) | a do RustCut | GPL-2.0 ou posterior | Junto com o do RustCut. Dentro do EXE ele já está em texto |
| inkscape-silhouette | commit `308df83e4e2fb90bfd009b256c8d450971620552` | GPL-2.0 | <https://codeload.github.com/fablabnbg/inkscape-silhouette/zip/308df83e4e2fb90bfd009b256c8d450971620552>. O pacote leva o próprio código, sem mudanças |
| libusb (`plotter-libs/libusb-1.0.dll`) | 1.0.30, arquivo 1.0.30.12037 | LGPL-2.1 ou posterior | <https://github.com/libusb/libusb>. A DLL veio pronta do libusb-package 1.0.30.1, <https://github.com/pyocd/libusb-package> |
| Dicionário português VERO | o de `dicionarios/dicionarios.zip` | LGPL-3.0 ou MPL | Os arquivos `pt.aff` e `pt.dic` são o próprio código |
| spellbook | 0.4.2 | MPL-2.0 | <https://github.com/helix-editor/spellbook>, sem mudanças |
| Ghostscript, só no pacote completo | 10.08.1 | AGPL-3.0 | <https://github.com/ArtifexSoftware/ghostpdl-downloads>, versão `gs10081` |
| Inkscape, só no pacote completo | 1.4.4, 2026-05-05, dcaf3e7 | GPL-3.0 no conjunto | <https://inkscape.org/release/inkscape-1.4.4/> |

**Trocar a libusb.** A DLL é um arquivo separado. Em uma pasta de componentes, basta pôr outra `libusb-1.0.dll` compatível em `plotter-libs`. No EXE portátil, refaça o pacote com `package-portable.ps1`.

## Pendente de conferência

- **Endereços.** Os da libusb, do Ghostscript e do Inkscape apontam para o projeto certo, mas não foi aberta a página do código da versão exata. Confira antes de publicar um EXE.
- **Bibliotecas da Microsoft.** O pacote leva `vcruntime140*.dll` e `msvcp140.dll`, que vêm do Python e do NumPy. `stage-portable.py` grava a do NumPy de novo com o nome original. Falta confirmar se os termos da Microsoft permitem essa cópia com outro nome.
- **Python.** `PSF-Python.txt` é o texto do Python 3.13 para Linux. O instalador do Windows traz um `LICENSE.txt` com mais avisos. Ele vai no pacote e aparece no fim da aba Licenças do EXE portátil.
- **studio3svg.** A especificação foi consultada. O texto da licença MIT do repositório ainda não foi copiado para cá.
- **cameo-cut.** O `BLETransport.py` do inkscape-silhouette cita esse projeto como referência e diz que é MIT. O texto da licença não acompanha o driver nem está aqui.

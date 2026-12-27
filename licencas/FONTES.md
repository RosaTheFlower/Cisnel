# Onde está o código-fonte

Itens do programa com licença que pede o código-fonte. Os textos das licenças estão nesta pasta.

| Item | Versão exata | Licença | Código-fonte |
|---|---|---|---|
| Cisnel | a da janela Sobre | GPL-3.0 ou posterior | <https://github.com/RosaTheFlower/Cisnel>, na marca da versão |
| Módulo de comunicação (`src/plotter.py` e `src/usbprint.py`) | a do Cisnel | GPL-2.0 ou posterior | Junto com o do Cisnel. Dentro do EXE ele já está em texto |
| inkscape-silhouette | commit `308df83e4e2fb90bfd009b256c8d450971620552` | GPL-2.0 | <https://codeload.github.com/fablabnbg/inkscape-silhouette/zip/308df83e4e2fb90bfd009b256c8d450971620552>. O pacote leva o próprio código, sem mudanças |
| libusb (`plotter-libs/libusb-1.0.dll`) | 1.0.30, arquivo 1.0.30.12037 | LGPL-2.1 ou posterior | <https://github.com/libusb/libusb/releases/download/v1.0.30/libusb-1.0.30.tar.bz2>. A DLL veio pronta do libusb-package 1.0.30.1, <https://github.com/pyocd/libusb-package> |
| Dicionário português VERO | o de `dicionarios/dicionarios.zip` | LGPL-3.0 ou MPL | Os arquivos `pt.aff` e `pt.dic` são o próprio código |
| spellbook | 0.4.2 | MPL-2.0 | <https://github.com/helix-editor/spellbook>, sem mudanças |
| Ghostscript, só no pacote completo | 10.08.1 | AGPL-3.0 | <https://github.com/ArtifexSoftware/ghostpdl-downloads/releases/download/gs10081/ghostpdl-10.08.1.tar.gz> |
| Inkscape, só no pacote completo | 1.4.4, 2026-05-05, dcaf3e7 | GPL-3.0 no conjunto | <https://inkscape.org/release/inkscape-1.4.4/> |

**Trocar a libusb.** A DLL é um arquivo separado. Em uma pasta de componentes, basta pôr outra `libusb-1.0.dll` compatível em `plotter-libs`. No EXE portátil, os componentes ficam em um ZIP gravado como recurso do executável. Troque a DLL dentro dele e grave o recurso de volta, ou use o Cisnel compilado do código com uma pasta de componentes.

**Python.** `PSF-Python.txt` é o texto do Python 3.13 para Linux. O `LICENSE.txt` do instalador de Windows, com mais avisos, vai no pacote e aparece no fim da aba Licenças do EXE portátil.

## Pendente de conferência

- **Inkscape.** O endereço é o da página da versão. Falta o do arquivo de código. Só afeta o pacote completo.
- **Bibliotecas da Microsoft.** O pacote leva `vcruntime140*.dll` e `msvcp140.dll`, sem mudança no conteúdo, vindas do Python e do NumPy. O NumPy muda o nome do arquivo, e o pacote leva também uma cópia com o nome original. O fórum da Microsoft não confirma nem proíbe a troca de nome e manda perguntar ao setor de licenças deles: <https://learn.microsoft.com/answers/a/12927432>. A saída sem dúvida é pedir o Visual C++ Redistributable a quem instala.
- **Scripts de montagem do EXE.** Não ficam no repositório. Vão junto de cada versão publicada, no `Cisnel-montagem.zip`, porque as licenças GPL dos componentes pedem o que é preciso para refazer o pacote. Conferir se o arquivo está na página antes de publicar.

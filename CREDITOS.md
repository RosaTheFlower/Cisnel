# Créditos

## Cisnel

**Criação, direção e testes:** Rosa ([RosaTheFlower](https://github.com/RosaTheFlower)).

**Código:** escrito por Rosa com ajuda do Claude, da Anthropic. As contribuições aparecem no histórico do repositório.

**Marca e desenhos:** o cisne de papel dobrado, os ícones e os desenhos da tela de Início foram feitos para este projeto e seguem a licença dele.

O programa também usa trabalho de muitas outras pessoas, de código aberto. Obrigada a todas. Os textos completos das licenças ficam em [`licencas/`](licencas/).

## Remover fundo

| O quê | Autoria | Versão | Licença | O que faz aqui |
|---|---|---|---|---|
| [U²-Net](https://github.com/xuebinqin/U-2-Net) | Xuebin Qin, Zichen Zhang, Chenyang Huang, Masood Dehghan, Osmar R. Zaiane e Martin Jagersand | `u2net`, 2020 | [Apache-2.0](licencas/Apache-2.0-U2-Net.txt) | Rede neural que acha a figura principal da foto |
| [rten e rten-tensor](https://github.com/robertknight/rten) | Robert Knight e colaboradores | 0.24.0 | MIT ou Apache-2.0. Usamos a [MIT](licencas/MIT-rten.txt) | Roda a rede no próprio computador |
| Retrato de teste | NASA, pela coleção do [scikit-image](https://scikit-image.org/) | reduzido para 224 × 224 | Domínio público | Só para os testes. Não entra no programa |

**De onde veio o arquivo da rede.** O modelo em ONNX foi baixado da [publicação v0.0.0 do rembg](https://github.com/danielgatis/rembg/releases/tag/v0.0.0), de Daniel Gatis. MD5 `60024c5c889badc19c04ad937298a77b`, o mesmo que o rembg confere. O código do rembg não é usado.

**O que mudamos.** O gráfico foi simplificado, ficou só a saída principal e os pesos passaram de 32 para 8 bits, sem novo treino. O arquivo caiu de 176 MB para 46,9 MB. Para refazer: [`modelos/preparar-u2net.py`](modelos/preparar-u2net.py). SHA-256 do resultado: `95292ed347795280e8590ffdd39e238fcc4e01536561fb0717b3075fc5cd80d9`.

**Ressalva sobre os pesos.** O repositório dos autores traz a licença Apache-2.0 e aponta para os pesos no README, mas não cita os pesos em separado. A rede foi treinada com o conjunto de imagens [DUTS](http://saliencydetection.net/duts/), que reserva os direitos aos autores e não publica termos de uso claros. O conjunto não vem junto. Quem preferir não depender disso pode compilar sem a rede. O recorte pelas cores continua:

```powershell
cargo build --locked --release --no-default-features
```

**O que ficou de fora.** IS-Net e BiRefNet, por causa do conjunto de treino DIS5K, que proíbe uso comercial. RMBG, da BRIA, que exige contrato pago para uso comercial. A versão reduzida "silueta", publicada sem licença própria.

## Demais bibliotecas usadas diretamente

| Biblioteca | Autoria | Versão | Licença | O que faz aqui |
|---|---|---|---|---|
| [egui e eframe](https://github.com/emilk/egui) | Emil Ernerfeldt e colaboradores | 0.31.1 | MIT ou Apache-2.0. [MIT](licencas/MIT-egui.txt) | Janela e controles |
| [geo](https://github.com/georust/geo) | GeoRust | 0.31.0 | MIT ou Apache-2.0 | Operações com formas |
| [kurbo](https://github.com/linebender/kurbo) | Raph Levien | 0.11.3 | Apache-2.0 ou MIT | Curvas |
| [contour](https://github.com/mthh/contour-rs) | Matthieu Viry | 0.13.1 | MIT ou Apache-2.0 | Contornos do rastreio e do desenho das imagens |
| [resvg](https://github.com/linebender/resvg) | Linebender | 0.45.1 | Apache-2.0 ou MIT | Desenha SVG |
| [svg2pdf](https://github.com/typst/svg2pdf) | Laurenz Stampfl e Martin Haug | 0.13.0 | MIT ou Apache-2.0 | Exporta PDF |
| [pdf-writer](https://github.com/typst/pdf-writer) | Laurenz Mädje | 0.12.1 | MIT ou Apache-2.0 | Junta páginas em um PDF, no Conversor |
| [hayro](https://github.com/LaurenzV/hayro) | Laurenz Stampfl | 0.10.0 | Apache-2.0 ou MIT | Desenha PDF em imagem, no Conversor |
| [png](https://github.com/image-rs/image-png) | image-rs | 0.18.1 | MIT ou Apache-2.0 | Grava PNG com a resolução |
| [ttf-parser](https://github.com/harfbuzz/ttf-parser) | Caleb Maclennan, Laurenz Stampfl e Yevhenii Reizner | 0.25.1 | MIT ou Apache-2.0 | Lê fontes |
| [image](https://github.com/image-rs/image) | image-rs | 0.25.10 | MIT ou Apache-2.0 | Lê e grava imagens |
| [qrcodegen](https://github.com/nayuki/QR-Code-generator) | Project Nayuki | 1.8.0 | [MIT](licencas/MIT-qrcodegen.txt) | QR Code |
| [spellbook](https://github.com/helix-editor/spellbook) | Michael Davis | 0.4.2 | MPL-2.0 | Ortografia |
| [rfd](https://github.com/PolyMeilex/rfd) | Poly | 0.15.4 | MIT | Janelas de abrir e salvar |
| [zip](https://github.com/zip-rs/zip2) | Mathijs van de Nes, Marli Frost e Ryan Levick | 2.6.1 | MIT | Arquivos ZIP |
| [csv](https://github.com/BurntSushi/rust-csv) | Andrew Gallant | 1.4.0 | Unlicense ou MIT | Dados variáveis |
| [serde](https://github.com/serde-rs/serde) e [serde_json](https://github.com/serde-rs/json) | Erick Tryzelaar e David Tolnay | 1.0.230 e 1.0.157 | MIT ou Apache-2.0 | Projetos e preferências |
| [anyhow](https://github.com/dtolnay/anyhow) | David Tolnay | 1.0.105 | MIT ou Apache-2.0 | Mensagens de erro |
| [base64](https://github.com/marshallpierce/rust-base64) | Marshall Pierce | 0.22.1 | MIT ou Apache-2.0 | Imagens dentro do projeto |
| [tempfile](https://github.com/Stebalien/tempfile) | Steven Allen e colaboradores | 3.27.0 | MIT ou Apache-2.0 | Arquivos temporários |
| [windows-sys](https://github.com/microsoft/windows-rs) | Microsoft | 0.61.2 | MIT ou Apache-2.0 | Chamadas do Windows |

A lista completa, com as bibliotecas que estas usam, as fontes do egui e os textos que cada pacote publica, está em [`licencas/BIBLIOTECAS-RUST.txt`](licencas/BIBLIOTECAS-RUST.txt). Para refazer: `python licencas/gerar.py`.

**Consultado, sem cópia.** A apresentação do [PhotoCraft](https://github.com/storytold/photocraft), da equipe ArtCraft (MIT ou Apache-2.0), ajudou a escolher o que a aba Avançado devia ter. O código e a tela daqui foram escritos para este projeto. As misturas seguem as fórmulas públicas do [W3C](https://www.w3.org/TR/compositing-1/). O preenchimento pelo contexto segue a ideia do artigo *PatchMatch*, de Barnes, Shechtman, Finkelstein e Goldman (2009). A leitura e a gravação de PSD e ORA seguem as especificações públicas da [Adobe](https://www.adobe.com/devnet-apps/photoshop/fileformatashtml/) e do [OpenRaster](https://www.openraster.org/). O leitor foi conferido com o [psd-tools](https://github.com/psd-tools/psd-tools) (MIT) e as amostras dele, que não acompanham o programa.

## Letra da interface

| O quê | Autoria | Versão | Licença | O que faz aqui |
|---|---|---|---|---|
| [Instrument Sans](https://github.com/Instrument/instrument-sans) | The Instrument Sans Project Authors, 2022 | pesos 400 e 600, do pacote `@expo-google-fonts/instrument-sans` 0.4.2 | [OFL-1.1](licencas/OFL-Instrument-Sans.txt) | Textos e títulos da janela. Os arquivos em `fontes/` são os originais, sem mudanças |

## Dicionários

| Idioma | Autoria | Licença |
|---|---|---|
| Português, projeto VERO | Raimundo Santos Moura e equipe | LGPL-3.0 ou MPL. [Texto](dicionarios/LICENCA-pt.txt) |
| Inglês, SCOWL | Ver o texto | MIT e BSD. [Texto](dicionarios/LICENCA-en.txt) |

O texto da LGPL-3.0 está em [`licencas/LGPL-3.0.txt`](licencas/LGPL-3.0.txt).

## Comunicação com a máquina

Roda em um processo Python separado do editor. O módulo próprio, `src/plotter.py`, estende o driver e segue a GPL-2.0 ou posterior.

| O quê | Autoria | Versão | Licença | O que faz aqui |
|---|---|---|---|---|
| [inkscape-silhouette](https://github.com/fablabnbg/inkscape-silhouette) | jw@suse.de, juewei@fabmail.org, Alexander Wenger, Johann Gail e colaboradores | commit 308df83 | GPL-2.0. [Texto](licencas/GPL-2.0.txt) | Fala com a máquina e simula o corte |
| [cameo-cut](https://github.com/bob-takuya/cameo-cut) | bob-takuya | sem cópia aqui | [MIT](licencas/MIT-cameo-cut.txt) | Referência que o driver cita para o Bluetooth |
| [libusb](https://github.com/libusb/libusb) | Equipe do libusb | 1.0.30 | LGPL-2.1 ou posterior. [Texto](licencas/LGPL-2.1.txt) | Acesso USB. A DLL fica separada e pode ser trocada |
| [PyUSB](https://github.com/pyusb/pyusb) | Wander Lairson Costa, Jonas Malaco e colaboradores | 1.3.1 | [BSD](licencas/BSD-PyUSB.txt) | USB em Python |
| [Bleak](https://github.com/hbldh/bleak) | Henrik Blidh | 3.1.0 | [MIT](licencas/MIT-bleak.txt) | Bluetooth |
| [PyWinRT](https://github.com/pywinrt/pywinrt), nove módulos `winrt` | David Lechner e Microsoft | 4.2.1 e 10.0.28000.3231 | [MIT](licencas/MIT-PyWinRT.txt) | Bluetooth do Windows |
| [typing_extensions](https://github.com/python/typing_extensions) | Guido van Rossum, Jukka Lehtosalo, Łukasz Langa e Michael Lee | 4.16.0 | [PSF-2.0](licencas/PSF-typing_extensions.txt) | Usado pelo PyWinRT |

## Outros componentes do pacote portátil

| O quê | Autoria | Versão | Licença | O que faz aqui |
|---|---|---|---|---|
| [Python](https://github.com/python/cpython) | Python Software Foundation | 3.13 | [PSF](licencas/PSF-Python.txt) | Executa os módulos de máquina, câmera e bordado |
| [OpenCV](https://github.com/opencv/opencv-python), sem a parte de vídeo | Equipe do OpenCV e Olli-Pekka Heinisuo | 4.12.0.88 | Apache-2.0, com terceiros. [Textos](licencas/OpenCV-e-terceiros.txt) e [MIT](licencas/MIT-opencv-python.txt) | Câmera e correção da folha |
| [NumPy](https://github.com/numpy/numpy) | NumPy Developers | 2.2.6 | BSD e outras. [Textos](licencas/NumPy.txt) | Cálculo para o OpenCV |
| [pyembroidery](https://github.com/EmbroidePy/pyembroidery) | Tatarize | 1.5.1 | [MIT](licencas/MIT-pyembroidery.txt) | Lê bordado |
| [Inkscape](https://inkscape.org/), só no pacote completo | Projeto Inkscape | 1.4.4 | GPL-3.0 no conjunto. [Aviso](licencas/Inkscape-COPYING.txt) e [texto](LICENSE) | Converte PDF, AI, EPS e CDR |
| [Ghostscript](https://ghostscript.com/), só no pacote completo | Artifex Software | 10.08.1 | [AGPL-3.0](licencas/AGPL-3.0-Ghostscript.txt) | Lê EPS e AI em PostScript |
| Bibliotecas de execução do Visual C++ | Microsoft | as do Python e do NumPy | Termos da Microsoft, ainda por conferir | DLLs que o Python, o NumPy e o Ghostscript usam |
| [Inno Setup](https://jrsoftware.org/isinfo.php), só no instalador | Jordan Russell e Martijn Laan | 7.1.1 | [Licença do Inno Setup](https://jrsoftware.org/files/is/license.txt) | Monta o instalador e a desinstalação |

Os componentes que o Inkscape traz dentro da pasta dele mantêm os próprios arquivos de licença lá.

## Formato STUDIO3

A leitura e a gravação foram escritas para este projeto. A especificação pública [studio3svg](https://github.com/zaydmulani09/studio3svg), de Zayd Mulani, descreve os registros usados e tem licença [MIT](licencas/MIT-studio3svg.txt).

## Código-fonte e pendências

[`licencas/FONTES.md`](licencas/FONTES.md) diz onde está o código-fonte de cada item GPL, LGPL, AGPL e MPL, e o que ainda falta conferir.

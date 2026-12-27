<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/imagens/topo-claro.png">
  <img src="docs/imagens/topo-escuro.png" alt="Cisnel. Editor vetorial e de corte para Windows, em português e livre." width="100%">
</picture>

<p align="center">
  <a href="https://github.com/RosaTheFlower/Cisnel/releases"><b>Baixar</b></a> &nbsp;•&nbsp;
  <a href="#veja-funcionando"><b>Vídeos</b></a> &nbsp;•&nbsp;
  <a href="docs/MANUAL.md"><b>Manual</b></a> &nbsp;•&nbsp;
  <a href="#atalhos"><b>Atalhos</b></a> &nbsp;•&nbsp;
  <a href="docs/COMPILAR.md"><b>Compilar</b></a> &nbsp;•&nbsp;
  <a href="TERMOS.md"><b>Termos</b></a>
</p>

O Cisnel desenha, prepara a impressão com marcas de registro e envia o corte para plotters de mesa. Serve para adesivos, etiquetas, convites, caixas, topos de bolo, cartões, strass e o que mais couber na folha.

**De uma imagem ao caminho da lâmina, em menos de meio minuto:**

<a href="docs/videos/adesivo.mp4"><img src="docs/videos/adesivo.webp" alt="Vídeo: um cisne em PNG ganha uma borda paralela sem bicos, e a tela Enviar mostra a lâmina percorrendo a linha" width="100%"></a>

<p align="center"><sub>Os vídeos deste README são gravações do programa. Clique em um para ver em qualidade maior, ou veja <a href="docs/videos/cisnel.mp4">todos em seguida</a>, em dois minutos e sem som.</sub></p>

## Por que ele existe

Fazer um adesivo costuma pedir vários programas: um para tirar o fundo da foto, outro para desenhar, outro para converter o arquivo e mais um para cortar. O Cisnel nasceu para juntar esse caminho em um lugar só, em português, sem conta, sem assinatura e sem mandar o trabalho de ninguém para a internet.

Ele também é livre. Se um dia o projeto parar, o código continua aqui, e os seus arquivos continuam abrindo.

## O que ele tem de diferente

<table>
  <tr>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-imagem.svg" width="40" alt=""><br>
      <b>Imagem é peça</b><br>
      Em um PNG, a parte transparente não conta. Seleção, borda, faca e corte seguem o desenho, sem o quadrado em volta.
    </td>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-encaixe.svg" width="40" alt=""><br>
      <b>Encaixe pelo formato</b><br>
      Arruma as peças pelo contorno real, gira e testa várias arrumações para gastar menos folha.
    </td>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-verificador.svg" width="40" alt=""><br>
      <b>Verificador de corte</b><br>
      Acha contorno aberto, linha repetida, parte fina demais e corte fora da folha antes de gastar material.
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-fundo.svg" width="40" alt=""><br>
      <b>Remover fundo</b><br>
      Uma rede neural recorta a figura no seu computador. Também recorta arte de cor lisa.
    </td>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-avancado.svg" width="40" alt=""><br>
      <b>Pintura em camadas</b><br>
      A aba Avançado pinta, retoca e aplica efeitos. Cada camada volta ao desenho como uma peça solta.
    </td>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-pranchetas.svg" width="40" alt=""><br>
      <b>Várias pranchetas</b><br>
      Muitas páginas no mesmo projeto, com um mapa para organizar e exportar todas.
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-linhas.svg" width="40" alt=""><br>
      <b>Linha por linha</b><br>
      Separe os lados de uma forma, mude a cor, a espessura e o tracejado de cada um e junte de novo sem perder nada.
    </td>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-enviar.svg" width="40" alt=""><br>
      <b>Prévia do corte</b><br>
      Toque o caminho da lâmina, mude força e velocidade ali mesmo e mande um teste antes do trabalho.
    </td>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-ajuda.svg" width="40" alt=""><br>
      <b>Manual em cada botão</b><br>
      Clique na interrogação e depois em qualquer coisa da tela. A página dela abre com passos e exemplos.
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-conversor.svg" width="40" alt=""><br>
      <b>Conversor de arquivos</b><br>
      Troca o formato de um ou de muitos arquivos, sem gravar por cima.
    </td>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-formatos.svg" width="40" alt=""><br>
      <b>Abre muita coisa</b><br>
      SVG, DXF, PDF, PSD, ORA, STUDIO3, PLT, bordado e imagens.
    </td>
    <td width="33%" valign="top">
      <img src="docs/imagens/c-privado.svg" width="40" alt=""><br>
      <b>Tudo fica com você</b><br>
      Sem conta, sem anúncio e sem rastreador. A internet só serve para procurar versão nova, e isso pode ser desligado.
    </td>
  </tr>
</table>

## Veja funcionando

**Cada lado da forma com o próprio estilo.** São 12 tipos de linha, com as medidas do traço em milímetros. Juntar as linhas não apaga o que você mudou.

<a href="docs/videos/linhas.mp4"><img src="docs/videos/linhas.webp" alt="Vídeo: um quadrado é separado em quatro lados, dois ganham tracejados diferentes e tudo volta a ser uma forma só" width="100%"></a>

**Encaixe de Peças.** Neste exemplo, 12 peças que ocupavam 297 mm de altura passam a usar 75 mm.

<a href="docs/videos/encaixe.mp4"><img src="docs/videos/encaixe.webp" alt="Vídeo: doze peças espalhadas na folha são arrumadas no alto dela" width="100%"></a>

**A aba Avançado pinta em camadas, e as camadas são peças do desenho.**

<a href="docs/videos/avancado.mp4"><img src="docs/videos/avancado.webp" alt="Vídeo: traços coloridos são pintados em volta de um cisne e depois movidos como uma peça no Desenhar" width="100%"></a>

**Pergunte ao programa.** A interrogação destaca tudo o que dá para usar, e <kbd>F1</kbd> abre o manual com busca.

<a href="docs/videos/ajuda.mp4"><img src="docs/videos/ajuda.webp" alt="Vídeo: a tela destaca os botões, um clique abre a página Borda paralela do manual, e a busca encontra strass" width="100%"></a>

<table>
  <tr>
    <td width="50%" valign="top">
      <b>Início</b><br>
      Folhas prontas para cada tipo de trabalho e os arquivos recentes em miniatura.<br><br>
      <picture>
        <source media="(prefers-color-scheme: light)" srcset="docs/imagens/inicio-claro.png">
        <img src="docs/imagens/inicio-escuro.png" alt="Tela de Início do Cisnel, com folhas prontas e arquivos recentes" width="100%">
      </picture>
    </td>
    <td width="50%" valign="top">
      <b>Verificador de Corte</b><br>
      Clique em um aviso para ir até ele. O que tem conserto seguro ganha o botão Corrigir.<br><br>
      <picture>
        <source media="(prefers-color-scheme: light)" srcset="docs/imagens/verif-claro.png">
        <img src="docs/imagens/verif-escuro.png" alt="Janela Verificador de Corte com seis avisos" width="100%">
      </picture>
    </td>
  </tr>
</table>

## Do arquivo ao corte

1. **Abra ou desenhe.** Arraste o arquivo para a janela, cole com <kbd>Ctrl</kbd> + <kbd>V</kbd> ou escolha uma folha pronta no Início.
2. **Prepare.** Remova o fundo, crie a borda e encaixe as peças.
3. **Imprima**, se for o caso, com as marcas de registro ligadas e sempre em 100%.
4. **Confira.** Rode o Verificador de Corte e a simulação.
5. **Corte um teste** em uma sobra do mesmo material e só depois produza.

## Antes de usar para valer

> [!IMPORTANT]
> **O corte físico ainda não foi validado.** A simulação cobre as CAMEO 1 a 5, com as variantes Plus, Pro e Alpha, e as Portrait 1 a 4. Faça sempre um corte de teste. O que falta conferir está em [ROADMAP.md](ROADMAP.md).

- Precisa de Windows 10 ou 11, de 64 bits. O `Cisnel.exe` é um arquivo só e roda sem instalar. O `Cisnel-Instalador.exe` põe o mesmo programa no menu Iniciar.
- O EXE não tem assinatura digital paga, e o Windows pode avisar que não conhece o programa. Para abrir, clique em **Mais informações** e em **Executar assim mesmo**. Baixe só da página de [Releases](https://github.com/RosaTheFlower/Cisnel/releases).
- PDF e AI abrem direto, já como peças. EPS pede o Ghostscript instalado, e CDR pede o Inkscape.
- Projetos são salvos em `.cisnel`. Gravar em STUDIO3 é experimental.

## Atalhos

<table>
<tr><td valign="top">

**Projeto**

| Tecla | O que faz |
|---|---|
| <kbd>Ctrl</kbd> + <kbd>N</kbd> | Novo |
| <kbd>Ctrl</kbd> + <kbd>O</kbd> | Abrir |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>O</kbd> | Inserir na página |
| <kbd>Ctrl</kbd> + <kbd>S</kbd> | Salvar |
| <kbd>Ctrl</kbd> + <kbd>P</kbd> | Imprimir |
| <kbd>Ctrl</kbd> + <kbd>I</kbd> | Enviar para a máquina |
| <kbd>Ctrl</kbd> + <kbd>W</kbd> | Fechar aba |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>K</kbd> | Buscar função |
| <kbd>Ctrl</kbd> + <kbd>K</kbd> | Preferências |
| <kbd>F1</kbd> | Manual |
| <kbd>Shift</kbd> + <kbd>F1</kbd> | Perguntar o que um botão faz |

</td><td valign="top">

**Editar**

| Tecla | O que faz |
|---|---|
| <kbd>Ctrl</kbd> + <kbd>Z</kbd> | Desfazer |
| <kbd>Ctrl</kbd> + <kbd>Y</kbd> | Refazer |
| <kbd>Ctrl</kbd> + <kbd>D</kbd> | Duplicar |
| <kbd>Ctrl</kbd> + <kbd>T</kbd> | Transformar |
| <kbd>Ctrl</kbd> + <kbd>F</kbd> | Colar no mesmo lugar |
| <kbd>Ctrl</kbd> + <kbd>G</kbd> | Agrupar |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>G</kbd> | Separar grupo |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>W</kbd> | Unir formas |
| <kbd>Ctrl</kbd> + <kbd>E</kbd> | Juntar forma vazada |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>F</kbd> | Encher a folha |

</td><td valign="top">

**Ferramentas**

| Tecla | O que faz |
|---|---|
| <kbd>V</kbd> | Seleção |
| <kbd>A</kbd> | Editar pontos |
| <kbd>R</kbd> | Retângulo |
| <kbd>E</kbd> | Elipse |
| <kbd>P</kbd> | Polilinha |
| <kbd>C</kbd> | Curva |
| <kbd>F</kbd> | Lápis |
| <kbd>T</kbd> | Texto |
| <kbd>I</kbd> | Conta-gotas |
| <kbd>K</kbd> | Faca |
| <kbd>Shift</kbd> + <kbd>E</kbd> | Borracha |

</td></tr>
</table>

<kbd>Shift</kbd> ou <kbd>Ctrl</kbd> com o clique soma peças à seleção, e <kbd>Alt</kbd> e arrastar leva uma cópia. Segure <kbd>Espaço</kbd> e arraste para mover a vista. As setas movem 1 mm, 10 mm com <kbd>Shift</kbd> e 0,1 mm com <kbd>Alt</kbd>. <kbd>Ctrl</kbd> com uma seta copia para aquele lado. <kbd>.</kbd> aumenta e <kbd>,</kbd> diminui a peça, com as mesmas teclas de apoio.

Todos podem ser trocados em **Preferências → Atalhos**, menos recortar, copiar e colar. A lista completa está em **Ajuda → Atalhos de teclado…**.

## Formatos

| Abre | Grava |
|---|---|
| `.cisnel`, SVG, SVGZ, DXF, PLT e HPGL | `.cisnel`, SVG, DXF e PLT |
| PNG, JPEG, WebP, TIFF, BMP e GIF | PNG, JPEG, WebP, TIFF e BMP |
| PDF, AI, EPS e CDR | PDF e EPS |
| PSD e ORA, com camadas | PSD e ORA, pelo Avançado |
| STUDIO3 | STUDIO3, experimental |
| Bordado em PES, DST, EXP, JEF e XXX | |

Os limites de cada um estão no [Manual](docs/MANUAL.md#formatos-e-limites).

## Para quem programa

O Cisnel é escrito em Rust, com [egui](https://github.com/emilk/egui) na interface. Com o Rust 1.97 e as [ferramentas do Windows no `PATH`](docs/COMPILAR.md):

```powershell
git clone https://github.com/RosaTheFlower/Cisnel.git
cd Cisnel
cargo run --release --locked
```

Achou um problema? Abra uma [issue](https://github.com/RosaTheFlower/Cisnel/issues) com a versão, o que você fez e o que apareceu. Se puder, anexe um arquivo que repita o caso. Para mandar código, rode antes `cargo fmt`, `cargo clippy` e `cargo test`.

## Licença, termos e créditos

Copyright © 2026 Rosa ([RosaTheFlower](https://github.com/RosaTheFlower)). Software livre sob a [GPL-3.0](LICENSE) ou posterior, sem garantia. O módulo que fala com a máquina, `src/plotter.py` e `src/usbprint.py`, segue a [GPL-2.0](licencas/GPL-2.0.txt) ou posterior, porque estende o [inkscape-silhouette](https://github.com/fablabnbg/inkscape-silhouette).

- [TERMOS.md](TERMOS.md): termos de uso e privacidade.
- [CREDITOS.md](CREDITOS.md): quem fez o que o Cisnel usa.
- [licencas](licencas/): textos completos e endereços do código-fonte.

**Programa independente.** O Cisnel não tem vínculo com os fabricantes das máquinas. Nomes de máquinas e de formatos são de seus donos e aparecem só para indicar compatibilidade.

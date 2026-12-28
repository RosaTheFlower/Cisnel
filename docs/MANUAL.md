# Manual do Cisnel

Versão 0.16.1. A lista completa de atalhos está em **Ajuda → Atalhos de teclado…**, e cada um pode ser trocado em **Preferências → Atalhos**.

## Compatibilidade

**Máquinas:** CAMEO 1 a 5, variantes Plus, Pro e Alpha, e Portrait 1 a 4, pelo driver livre [inkscape-silhouette](https://github.com/fablabnbg/inkscape-silhouette). A simulação cobre os modelos do driver. **Corte físico ainda não validado:** faça um teste antes.

**Arquivos:** abre SVG, DXF, PDF, AI, EPS, CDR, STUDIO3, PSD, ORA, bordado e imagens. A gravação de STUDIO3 é experimental.

## Usar

O programa abre no **Início**. Escolha uma folha pronta, digite outra medida, clique em um arquivo recente ou use **Abrir arquivo…**. Os recentes têm filtro por tipo e busca pelo nome. Também dá para arrastar um arquivo para a janela ou colar com Ctrl+V uma imagem, um arquivo de arte ou um SVG copiado em outro programa.

- Projetos são salvos em `.cisnel`. Os antigos, `.rustcut` e `.srust`, abrem e salvam igual. **Arquivo → Salvar** guarda a cópia editável e **Arquivo → Exportar** gera os arquivos finais.
- **Cricut (Joy, Joy Xtra, Explore e Maker):** aparecem na mesma lista das outras máquinas. Elas só aceitam trabalhos do programa do fabricante, então no lugar de **Enviar para a máquina** fica **Salvar para o Design Space…**. O arquivo leva as linhas de corte, vinco e caneta da folha em uso, sem imagens. Material, força e velocidade são escolhidos lá. O passo a passo está em **Enviar → Conexão**.
- No Windows, os projetos aparecem com um ícone próprio, um papel com o cisne branco e vermelho, e abrem com dois cliques. Isso vale para a cópia portátil e para a instalada, e se ajusta sozinho quando você abre o Cisnel de outra pasta. Se há uma cópia instalada, ela continua dona dos projetos. Para desligar, use **Preferências → Geral → Abrir arquivos .cisnel com este programa**.
- Cada projeto abre em uma aba, com histórico e zoom próprios. As abas continuam à vista no Início e na Biblioteca, e um clique leva de volta ao desenho. **Arquivo → Inserir arquivo na página…** junta um desenho ao projeto atual.
- As ferramentas ficam à esquerda. À direita, o índice abre as seções no inspetor. Arraste a borda dele para alargar. Solto em uma janela, ele gruda de leve nos lados e nos cantos, e isso pode ser desligado em **Preferências → Aparência**. Se faltar espaço, as últimas seções ficam em **Mais**, e todas estão no menu **Painéis**.
- **Toda mudança vale na hora.** Mexa no controle e veja a peça mudar. **Cancelar** volta ao que era, e Ctrl+Z desfaz o ajuste inteiro de uma vez.
- **Buscar função** (a lupa ou Ctrl+Shift+K) acha painéis, ferramentas e comandos pelo nome, com ou sem acento.
- **O que é isto?** (a interrogação ou Shift+F1) destaca tudo o que se pode usar na tela. Clique em qualquer coisa e o manual abre na explicação dela, com passos e exemplo. **F1** abre o manual direto, ou na página do botão que está sob o ponteiro.
- **Histórico** (o relógio, ao lado da lupa) lista os últimos 60 passos do projeto. Clique em um para voltar a ele.
- O botão direito mostra os comandos da peça. **Ajuda → Atalhos de teclado…** traz a lista completa.
- O programa abre no tema **Preto**. **Exibir → Tema** troca para o **Branco**, com uma passagem suave. **Editar → Preferências…** tem um menu ao lado com Geral, Folha nova, Aparência, Área de desenho, Mouse e ferramentas, Enviar, Atalhos e Avançado. O que você muda já fica guardado. Sem escolha sua, as animações seguem o ajuste do Windows.
- Em **Preferências → Atalhos**, clique em uma tecla e aperte a nova. Se ela já era de outro comando, o programa avisa e aquele fica sem tecla. Dá para voltar um atalho ou todos ao padrão. Recortar, copiar e colar não mudam.
- **Atualizações:** ao abrir, o programa vê se há uma versão nova e pergunta se quer instalar. Ele baixa, confere o arquivo, fecha e abre na versão nova, sem mexer em projetos e preferências. **Não procurar mais** desliga o aviso. Em **Preferências → Geral** dá para ligar de novo ou usar **Procurar agora…**, que também está no menu **Ajuda**.
- O programa guarda cópias das abas alteradas a cada 20 segundos. Depois de uma interrupção, ele oferece a recuperação ao abrir. **Arquivo → Recuperar projetos…** procura de novo.
- **Instalado ou portátil.** O `Cisnel.exe` roda direto, de qualquer pasta sua. O `Cisnel-Instalador.exe` põe o mesmo programa no menu Iniciar, só para o seu usuário e sem pedir administrador. Para tirar, use **Configurações → Aplicativos** do Windows. Projetos e preferências não são apagados. Os dois se atualizam do mesmo jeito.
- Preferências, biblioteca, histórico e recuperação ficam em `%LOCALAPPDATA%\Cisnel`. Na primeira vez, os dados de uma versão anterior são copiados para lá e a pasta antiga fica como estava.

## Desenhar

**Imagens são peças como as outras.** Em um PNG, a parte transparente não conta: clique, seleção, alinhamento, borda, faca, borracha, combinação de formas, sombra e corte seguem só o que está desenhado. **Criar contorno da imagem** transforma essa borda em uma forma solta. Uma foto sem transparência continua valendo pelo retângulo dela. Use **Remover fundo** para soltar a figura.

- **Formas prontas:** são 33, como estrela, polígono, triângulo, coração, flor, engrenagem, seta, nuvem, balão, etiqueta e moldura. O botão das formas mostra todas em um quadro. Pontas, lados, profundidade e cantos mudam em **Formas prontas**, antes ou depois de desenhar, enquanto você não editar os nós.
- **Desenhar à mão livre ou por linhas:** linha, polilinha, curva, arco pelo centro, arco por três pontos, onda, ziguezague e lápis. A medida e o ângulo aparecem ao lado do ponteiro. No arco, arraste do centro até o começo, mova a mão para abrir e clique. Depois, as bolinhas mudam o raio e a abertura. Shift iguala os lados ou prende o ângulo. Alt desenha a partir do centro. Depois de desenhar, o programa volta para a Seleção. **Preferências → Mouse e ferramentas → Continuar desenhando** mantém a ferramenta.
- **Lápis** segue o caminho do mouse, sem prender à grade, e vira uma curva editável com as quinas da mão. **Lápis suave** também tira o tremor. Os dois continuam selecionados depois de cada traço. Tecle V para voltar à Seleção.
- **Selecionar:** arraste em volta. Uma peça entra quando pelo menos metade dela está dentro, e um grupo conta inteiro. Vale também para o laço.
- **Mudar o tamanho pelas alças:** o canto mantém a proporção. **Shift** solta a proporção, **Alt** cresce a partir do centro e **Ctrl** inclina pelo lado ou distorce pelo canto. Ao mover, **Shift** prende em um eixo e **Ctrl** solta do ímã.
- **Transformar** (Ctrl+T) usa as mesmas alças do Avançado: tamanho, giro, inclinação, distorção, perspectiva e malha. **Ponto central** mostra o alvo em volta do qual a peça gira, e dá para arrastá-lo para qualquer lugar. Ele também vale para a alça de giro comum.
- **Conta-gotas** (I) pega a cor de uma peça ou do ponto clicado em uma imagem. As peças selecionadas recebem a cor.
- **Selecionar várias e duplicar:** **Shift** ou **Ctrl** com o clique soma ou tira peças da seleção. **Alt** e arrastar leva uma cópia. As teclas mudam em **Preferências → Mouse e ferramentas**.
- **Mudar o tamanho pelo teclado:** ponto aumenta 1 mm e vírgula diminui. Com **Shift** são 10 mm, com **Alt** 0,1 mm e com **Ctrl** 10%. As setas movem 1 mm, 10 mm com **Shift** e 0,1 mm com **Alt**.
- **Réguas** (Ctrl+R) aparecem no Desenhar e no Avançado, na unidade das Preferências.
- **Posição e tamanho** alinha, distribui, gira, inclina e redimensiona. X e Y mostram o centro da seleção. Grupos contam como uma peça.
- **Combinar formas** trabalha com duas peças ou mais, e as curvas continuam curvas. **Unir** faz uma peça só com a cor da que está na frente, e em um texto junta as letras que se encostam. **Interseccionar** deixa o que todas têm em comum. **Subtrair** usa as peças da frente para cortar a de trás. **Manter sobreposição** guarda as partes cobertas. **Subtrair tudo** faz cada peça cortar as de trás. **Dividir** separa cada pedaço. **Furar onde se cruzam** vaza o cruzamento. Um grupo conta como uma peça. **Borda paralela** cria contornos por fora ou por dentro. **Vivas simplificadas** e **Redondas simplificadas** tiram os bicos que aparecem entre partes separadas, preenchem os furos pequenos e arredondam os vãos. **Suavizar** diz quanto.
- **Vincular:** arraste um texto, uma imagem ou outra peça sobre uma forma, segure **U** e solte. A peça fica dentro da forma, reduzida se não couber, e acompanha tudo o que você fizer com ela. Com as duas selecionadas, **U** também vincula. Sem a tecla, arrastar só move. **Shift+U** desvincula e mantém as mudanças. As duas teclas podem ser trocadas nos Atalhos.
- **Papel de fundo:** uma imagem vinculada a uma forma, ou unida com ela, vira o papel dela. A seção está sempre à vista e funciona com uma peça vinculada ou unida. Ela muda tamanho, ângulo, posição e opacidade do papel, troca a imagem e a transforma em padrão, lado a lado, em tijolo ou espelhado. **Mexer no papel pelo desenho** mostra as alças. Esc termina.
- **Padrões:** em **Preenchimento → Textura** há 17 padrões, com as cores que você quiser, e também dá para usar uma imagem sua. Um padrão não estica com a forma: ela cresce e aparece mais papel.
- **Nós e caminhos** mostra cada linha da peça em uma lista. Clique em uma, na lista ou no desenho, e arraste para mover só ela. Dá para duplicar, apagar, abrir, fechar, emendar pelas pontas ou tirar da peça. **Separar linhas** transforma todas em peças próprias, e **Separar trechos** faz o mesmo com cada pedaço entre dois pontos. **Juntar linhas** emenda de volta, e cada lado guarda a cor, a espessura e o tracejado que tinha. Com um ponto escolhido, **Trecho depois do ponto** muda o estilo só daquele pedaço.
- **Simplificar pontos**, na mesma seção, tira os pontos que não mudam o desenho e diz quantos ficaram. Aumente o **Desvio aceito** para tirar mais.
- **Configurações de ferramenta** reúne os ajustes das ferramentas de linha, da faca (reta, livre, retângulo e elipse) e da borracha (redonda ou quadrada).
- **Texto** continua editável, na horizontal ou na vertical, com ortografia em português e inglês. Se a fonte faltar, os contornos ficam e dá para escolher outra.
- **Preenchimento** e **Contorno** trazem cores, degradês, texturas e opacidade. O quadrado riscado tira a cor ou o contorno. A linha tem 12 estilos, de contínua a picote, com as medidas do traço em milímetros. A barra de cima traz a cor, a espessura e o estilo em desenhos, para a peça escolhida ou para as próximas formas. Uma imagem pintada volta às cores dela.
- **Ajustes e sombra** muda cor, brilho e contraste de imagens. A sombra continua editável até **Transformar em peça**.
- **Vetorizar imagem** transforma foto ou desenho em contorno. **Traço à mão e pontos** cria esboço, hachura e pontilhado.
- **Repetir** copia ao lado, em grade, em círculo ou ao longo de uma linha.
- **Mais ferramentas** reúne deformação, cartão com dobra, quebra-cabeça, relevo, códigos de barras e QR Code e criação de fonte, entre outras.
- **Camadas** organiza, oculta, trava e renomeia peças e grupos. Arraste uma linha para mudar a ordem. **Sempre à vista** deixa o painel ao lado do desenho.
- **Pranchetas:** um projeto pode ter várias páginas na mesma tela. Clique em uma para trabalhar nela, arraste o nome para mudá-la de lugar e solte uma peça em outra prancheta para passá-la adiante. Ao enviar ou imprimir com mais de uma, o programa pergunta qual.

## Avançado

A aba **Avançado** pinta e edita imagens em camadas, uma prancheta por vez. Quem não usa pode desligá-la em **Extensões → Desligar o Avançado** ou nas Preferências.

**As camadas são as peças do Desenhar.** Ao voltar para lá, cada camada pintada é uma peça solta: mova, gire, redimensione e ordene como qualquer outra. Ela sai na impressão, não é cortada e, de volta ao Avançado, continua com máscara e efeitos. Formas e textos do Desenhar também aparecem como camadas e seguem editáveis. Para pintar em cima de uma, use **Camada → Transformar em pintura**.

- **Pintar:** pincel com pontas prontas, variações, simetria e firmeza da mão. Há também borracha, borracha mágica e de cor, balde, degradê em cinco formas, formas, carimbo e pincel do histórico.
- **Retocar:** corretor automático e com origem, tirar olho vermelho, preencher pelo contexto, borrar, desfocar, dar nitidez, clarear, escurecer, esponja de cor e empurrar a pintura.
- **Selecionar:** retângulo, oval, laço livre, de pontos e magnético, varinha, pincel de seleção, por cor e **Figura principal**, que usa a mesma rede do Remover fundo. Uma seleção pode virar linha de corte.
- **Camadas:** grupos, máscaras, 27 misturas, opacidade, trava e camada presa à de baixo. Arraste para mudar a ordem. O painel fica preso ao lado ou em janela solta.
- **Ajustes** mudam a cor do que está embaixo sem mexer na pintura: níveis, curvas, matiz, exposição, temperatura e outros. Com uma seleção, valem só dentro dela.
- **Efeitos e filtros:** sombras, brilhos, relevo, desfoques, distorções e estilos artísticos, vistos na hora. São 45 efeitos, que podem ficar presos à camada, e 16 filtros aplicados direto.
- **Transformar** (Ctrl+T) muda tamanho, giro e posição, inclina, distorce, põe em perspectiva e deforma por uma malha.
- **Texto** é escrito na página e continua editável nas duas abas.
- **Recortar** muda o tamanho da prancheta. **Ver** abre o histórico e o histograma.
- Abre e grava **PSD** e **ORA** com as camadas. A resolução de fábrica é 150 dpi e muda no menu com o nome da prancheta.

## Informações da foto

Selecione uma foto, ou uma forma com uma foto vinculada, e clique no ícone de **i** no índice da direita. O mesmo painel é o último item do botão direito na foto.

- **Resumo** traz arquivo, resolução original e atual, DPI na folha, qualidade para imprimir, tamanho, X e Y, transparência e a paleta. Clique em um valor ou em uma cor para copiar.
- **Metadados** traz câmera, data, lente e exposição, quando o arquivo tem. Vale para fotos importadas a partir da 0.16.1.
- O lugar em que a foto foi tirada só aparece na hora. Ele não é gravado no projeto.

## Imprimir e cortar

1. Em **Folha e base**, escolha a máquina, a base e o tamanho.
2. Em **Marcas e impressão**, ative as marcas de registro. Modelos que leem quatro marcas usam **4 marcas**. Os outros usam **3 marcas**. Trocar o tipo exige imprimir de novo. **Só medidas que a máquina lê** vem ligado e prende o tipo, o comprimento, a espessura e a distância da borda ao que a máquina escolhida lê. Antes de imprimir, salvar em PDF, abrir o Enviar e cortar, o programa confere as marcas. Se a máquina não for ler, ele diz por quê e oferece o ajuste.
3. Imprima pelo Cisnel ou pelo PDF, sempre em 100%. **Sangria na impressão** alarga só o que é impresso, nunca o corte, e aparece na folha como vai sair. A linha branca mostra onde a peça acaba. Em peças com contorno, a sangria usa a cor do contorno. **Sangria em formas** vale para formas e textos; sem ela, só as imagens são alargadas. Os ajustes ficam guardados com a sangria desligada.
4. Em **Enviar → Conexão**, escolha USB ou Bluetooth e conecte. Sem máquina, use a simulação.
5. Em **Enviar → Corte**, escolha para cada suporte o material, a ação e a lâmina. Lâmina, força, velocidade e passadas mudam ali mesmo: clique no número e digite. Com **Lâmina automática (AutoBlade)** no suporte 1, a máquina ajusta a profundidade. Em lâmina manual, gire a tampa até o número. A força vai até 33, ou 40 na linha Cameo 5 Alpha, e a velocidade vai de 0,1 até 30 na linha Cameo 4 em diante, ou até 10 nos outros. Velocidade com vírgula ainda não foi confirmada em máquina: se ela não aceitar, corta no número inteiro logo abaixo, e nunca a menos de 1. No fim do envio, o programa mostra os valores que mandou. **Todas**, **Só a borda** e **Não cortar** valem para as peças selecionadas. Se houver linhas tracejadas, **Seguir o tracejado das linhas** faz a máquina parar nos espaços, para picote e dobra. Sem essa opção, ela faz a linha inteira.
6. Use os botões no alto da prévia para tocar, pausar e repetir o caminho da lâmina. Arraste uma peça na prévia para mudá-la de lugar.
   - **Áreas de corte:** o ícone de camadas, embaixo do botão de tocar, divide a folha em partes com velocidade, força, passadas e lâmina próprias. Arraste na folha para criar uma, ou escolha peças e use **Em volta das peças**. Clique na área para mudar os valores no painel da esquerda, e use **Ajustes gerais** para voltar. A área pega as peças que têm o centro dentro dela, e onde duas se cruzam vale a mais nova. Escolha **Ligadas** para valer. Elas começam sempre desligadas, não são gravadas no projeto e não passam para outro arquivo, mas continuam lá se você sair do Enviar e voltar. Um trabalho posto na fila leva as áreas com ele. Em lâmina manual, uma área com outra profundidade faz o corte parar para você regular. Clique de novo no ícone para fechar.
7. Clique em **Teste**, escolha uma forma e o tamanho e arraste-a até uma sobra do material. **Enviar o teste** corta só essa forma, com os ajustes escolhidos e sem marcas de registro. Depois, envie o trabalho.

- **Mostrar imagens**, no fim da barra de cima, põe a parte impressa na prévia. O número ao lado muda a força dela.
- **Todos os ajustes** traz etapas por camada ou cor, pausa para trocar ferramenta, passadas, ordem dos cortes, espelhamento e predefinições em `.srcut`.
- As lâminas rotativa e kraft desenham laços e ganchos fora da peça. Eles também cortam, então deixe espaço entre as peças. Ainda não foram testadas em máquina.
- A **fila** guarda cópias dos projetos com a configuração de cada máquina. Toda folha passa pela simulação antes do envio. Filas são salvas em `.srqueue`.
- **Montagem da folha** repete a arte em grade, encaixa peças e cria linhas de depilação. Se algo não couber, a folha continua à vista com um aviso em vermelho. **Dividir em folhas** corta trabalhos grandes em partes, com sobreposição e mapa de montagem.
- **Dados variáveis** lê CSV ou TSV e gera etiquetas, abas, fila ou arquivos, com até 500 registros por lote. Escreva `{nome}` no texto para usar a coluna `nome`.
- **Encaixe e strass** aproveita a folha e distribui pedras. Padrões são salvos em `.srgems`.
- **Foto da folha** corrige a perspectiva de uma foto e pode calibrar a câmera, ou usar um scanner WIA. Confira a escala antes de cortar.

## Extensões

**Extensões → Remover fundo…** recorta a figura de uma foto. **Foto** usa uma rede neural. **Arte ou cor lisa** é para logotipos, ícones e desenhos em fundo liso: a borda sai limpa, o miolo das letras fica vazado e os detalhes claros desenhados por cima continuam. **Fundo que aparece dentro da figura** muda essa escolha. O programa reconhece o tipo ao abrir e já recorta. **Desfazer o automático**, ou Ctrl+Z, volta para a imagem inteira. Se errar, risque o que manter ou apagar. Ao fechar, o recorte fica na imagem, e **Cancelar** descarta. Ele também entra como cópia, vira PNG transparente ou cria o contorno de corte. Tudo roda no computador, sem internet.

**Extensões → Mapa de Pranchetas…** cria, duplica, exclui, renomeia, move, alinha e espaça as páginas do projeto, e exporta todas de uma vez. Clique em uma prancheta no mapa e use o **+** de um dos quatro lados dela: a nova entra ali, do mesmo tamanho. **Duplicar** fica na lista, ao lado do nome. Mudar a medida de uma folha afasta ou aproxima as vizinhas, então nenhuma fica por cima da outra, e **Usar esta medida em todas** leva o tamanho para as demais. Excluir tira só a folha. As peças ficam onde estavam e passam para a prancheta em uso. Enquanto estiverem fora de uma folha, elas não vão para a máquina.

**Extensões → Conversor de Arquivos…** troca o formato de um ou vários arquivos: PDF, imagens, SVG, DXF, projetos e outros para PNG, JPEG, WebP, TIFF, PDF, SVG e mais. Escolhe páginas, resolução e pasta, junta imagens em um PDF e nunca grava por cima. PDF e AI viram imagem ou contornos sem programa de fora. EPS pede o Ghostscript, e CDR pede o Inkscape.

**Extensões → Encaixe de Peças…** arruma os desenhos para gastar menos folha. Ele usa o formato real de cada peça, gira, faz cópias e abre pranchetas novas quando falta espaço. O resultado entra na folha na hora, e **Cancelar** traz tudo de volta.

**Extensões → Verificador de Corte…** procura contornos abertos, linhas repetidas, partes finas ou pequenas demais, peças que se cruzam e cortes fora da folha. Clique em um aviso para ir até ele. **Corrigir** resolve os casos que têm conserto seguro. O mesmo aviso aparece em **Enviar**. Se as peças se cortam de propósito, **Ignorar verificador de corte** tira os avisos daquele projeto. Ele não substitui o corte de teste.

## Biblioteca

Escolha uma pasta e veja os arquivos em miniaturas ou em lista. Há busca por nome, pasta e palavra-chave, filtros salvos, favoritos, coleções e ações em lote. Renomear, mover e duplicar mantêm junto o arquivo auxiliar do STUDIO3. A biblioteca é local.

## Formatos e limites

| Formato | Abrir | Gravar | Limites |
|---|---|---|---|
| `.cisnel` | Sim | Sim | É o formato do projeto. Projetos antigos em `.rustcut` e `.srust` abrem igual |
| SVG, SVGZ | Sim | SVG | Efeitos e máscaras complexos podem mudar |
| DXF | Sim | Sim | Linhas, arcos, polilinhas, elipses, splines e blocos no plano. Sem unidade no arquivo, vale mm |
| PDF, AI | Sim | PDF | Abre a primeira página, com curvas, cores, degradês, imagens e recortes. O texto vira contorno, uma peça por linha. Misturas e máscaras entram como imagem dentro da forma. As outras páginas saem pelo Conversor |
| EPS | Pelo Ghostscript, como AI em PostScript | Sim | Transparência pode virar imagem |
| CDR | Pelo Inkscape | Não | |
| STUDIO3 | Sim | Experimental | Ver abaixo |
| PES, DST, EXP, JEF, XXX | Sim | Não | Cada fio vira uma camada |
| PNG, JPEG, BMP, WebP, TIFF | Sim | Sim | Recorte de até 64 megapixels |
| GIF | Sim | Não | |
| PSD, ORA | Sim | Pelo Avançado | RGB ou cinza, 8 ou 16 bits, gravado em 8. Camadas, grupos, máscaras, formas, efeitos e ajustes comuns do PSD entram editáveis. O que não tem par aqui aparece em um aviso. Ao gravar, efeitos e máscaras vão aplicados na pintura |
| PLT, HPGL | Parcial | PLT | 40 unidades por milímetro |

**STUDIO3.** A leitura recupera página, curvas, estilos, grupos, camadas, textos e imagens, inclusive as que preenchem uma forma. Um texto com várias fontes vira um texto por fonte, no mesmo grupo. De um objeto desconhecido vem o contorno, quando existe, e a barra de estado diz quantos ficaram incompletos. Se nada for lido, abre a imagem da prévia. Os efeitos de furos, ziguezague, linhas concêntricas e preenchimento são refeitos pelos parâmetros guardados. Os demais são avisados pelo nome. A gravação leva curvas, cores lisas, tracejado, quinas, grupos, camadas e imagens. Textos viram contornos, e degradê e sombra só ficam no arquivo ao lado. Ao gravar, o Cisnel cria ao lado um arquivo `.studio3.cisnel.zip` com o projeto completo. Mantenha os dois juntos. Confira escala, curvas e posição antes de cortar.

**Conversores.** O pacote completo leva Inkscape e Ghostscript. No pacote público, instale o Ghostscript se precisar de EPS e o Inkscape se precisar de CDR. O Cisnel os procura em `C:\Program Files`.

O que ainda falta validar está em [ROADMAP.md](../ROADMAP.md).

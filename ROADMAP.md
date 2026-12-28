# O que falta

| Assunto | Estado | Como verificar |
|---|---|---|
| Corte físico | Na Cameo 5 Alpha, a 0.16.0 cortou com as passadas certas e sem ajustar a lâmina. A 0.16.1 manda a profundidade, e falta cortar com ela | Ligar a AutoBlade, cortar um quadrado de 50 mm e medir. Comparar com a lâmina 1 e a 5 na mesma sobra. Repetir com cada suporte e material |
| Velocidade com vírgula | O programa manda o inteiro e depois o valor de 0,1 em 0,1. O protocolo conhecido só descreve inteiros, e isso só foi conferido com uma máquina simulada | Cortar a mesma linha de 100 mm com velocidade 1, 0,5 e 0,1 e marcar o tempo. Se os tempos forem iguais, a máquina ignora a vírgula |
| Áreas de corte | Os valores de cada área, a pausa para regular a lâmina e a fila foram conferidos com o driver em simulação. Nada foi cortado | Cortar três quadrados na mesma folha, dois em áreas com força e velocidade diferentes, e comparar com o corte de cada um sozinho |
| SVG para Cricut | A escala de 72 por polegada, os furos e as cores foram conferidos no arquivo, não no Design Space | Enviar um quadrado de 50 mm com um furo, conferir se a medida chega igual e cortar em uma Joy |
| Corte direto na Cricut | Não há driver aberto para a Joy. Os que existem para Explore Air 2 e Maker usam uma chave tirada do programa do fabricante | Decidir com orientação jurídica antes de qualquer código. Testar exige uma máquina |
| Força acima de 33 e velocidade acima de 10 | Os comandos foram conferidos com uma máquina simulada. O limite de 40 da linha Alpha vem do driver, e o fabricante só publica 33 | Fazer o Teste em uma sobra, subindo aos poucos |
| Lâminas rotativa e kraft | Só simuladas | Conferir laços, ganchos e cantos em sobra de material |
| Marcas de registro | O programa só deixa imprimir as medidas que informa à máquina: 20 mm por 0,5 mm. Outras medidas pedem teste. O desvio não foi medido | Imprimir em 100%, cortar e medir o desvio nos quatro cantos |
| USB | Uma Cameo 5 Alpha respondeu à consulta de estado na versão anterior. A busca foi trocada e precisa de novo teste | Procurar a máquina e consultar o estado, sem cortar |
| Bluetooth em máquina | Não testado | Procurar, conectar, simular e fazer um corte de teste |
| Várias máquinas ao mesmo tempo | Só simulado | Enviar uma fila para duas máquinas com folhas de teste |
| Câmera e scanner reais | Testados com imagens sintéticas | Calibrar com fotos do padrão impresso e medir uma folha conhecida |
| Escala impressa | Documento conferido, papel não | Imprimir a página de calibração e medir os quadrados de 25 mm |
| Computador limpo | Não testado nesta versão | Abrir o EXE em um Windows sem Python nem Inkscape |
| Novidades da 0.10.0 no Windows | Início, imagens pelo desenho, Encaixe e Verificador foram testados só no Linux, com mouse simulado | Usar cada um no Windows e conferir a tela em 125% e 150% |
| Novidades da 0.11.0 no Windows | Ajustes em tempo real, atalhos trocados, réguas do Avançado, Preferências e a nova prévia de Enviar foram testados só no Linux, com mouse simulado | Usar cada um no Windows. Trocar um atalho em teclado ABNT2 e conferir ponto e vírgula |
| Novidades da 0.13.0 no Windows | Vincular, Papel de fundo, Formas prontas, recorte de logotipos, PDF e troca de tema foram testados só no Linux, com mouse simulado | Usar cada um no Windows, com projetos do dia a dia |
| Novidades da 0.14.0 no Windows | Nós e caminhos, arco, onda, Transformar com ponto central, manual com F1, teclas de selecionar e duplicar e medida das pranchetas foram testados só no Linux, com mouse simulado | Usar cada um no Windows. Conferir se Alt e arrastar não abre o menu da janela |
| Novidades da 0.15.0 no Windows | Estilo por lado, juntar linhas sem perder o estilo, bordas simplificadas, seleção em fundo escuro e janela que gruda na borda foram testados só no Linux, com mouse simulado | Usar cada um no Windows, com projetos do dia a dia |
| Novidades da 0.16.1 no Windows | Conferência das marcas, sangria na tela, Informações da foto e resultado do envio foram testados só no Linux. Os comandos de corte foram conferidos com uma máquina simulada | Usar cada um no Windows com a máquina ligada. Conferir se o cartão do resultado mostra a lâmina ajustada |
| Ícone dos projetos e instalador | Instalar, abrir um `.cisnel` pelo registro, atualizar por cima e desinstalar foram testados no Wine, que imita o Windows. No Windows, não | Abrir a cópia portátil e olhar um projeto na pasta. Instalar, dar dois cliques em um projeto, desinstalar e ver se o ícone sai |
| Aviso do SmartScreen | O EXE não tem assinatura, e o Windows avisa que não conhece o programa | Publicar, enviar o arquivo ao VirusTotal e pedir a assinatura gratuita da SignPath Foundation para código aberto |
| Máquina seguindo o tracejado | Os traços são conferidos por conta e na simulação. Nada foi cortado, vincado nem desenhado | Cortar uma linha em Picote em papel e ver se ela destaca sem rasgar |
| Simplificar pontos em corte | O desvio máximo é conferido por conta: 0,02 mm de fábrica. Nada foi cortado | Cortar a mesma peça antes e depois e comparar |
| PDFs do dia a dia | 19 PDFs foram comparados com a página pronta por conta, e três deles vistos lado a lado. Peças meio transparentes no mesmo grupo mostram o cruzamento, que no PDF não aparece | Abrir PDFs e AIs seus e comparar com outro leitor |
| Recorte de logotipos | Medido em cinco logotipos feitos para o teste, também depois de JPEG. Sombra suave em volta do logotipo não foi medida | Recortar logotipos de clientes e olhar as bordas sobre um fundo escuro |
| Strass e corte | A grade com 8.838 pedras sai em centésimos de segundo e a prévia do Enviar voltou a responder. Nada foi cortado | Cortar uma grade pequena e conferir o encaixe das pedras |
| Botão Teste em máquina | A forma e os ajustes enviados são conferidos por conta e na simulação. Nada foi cortado | Mandar cada forma em uma sobra e ver se ela sai onde a prévia mostra |
| Atualização no Windows | O caminho inteiro foi testado no Linux com um servidor local: procurar, baixar, conferir, trocar e abrir. No Windows e com uma versão publicada, não | Publicar uma versão de teste e atualizar uma cópia anterior a ela, também com um projeto sem salvar |
| Lápis no Windows | Traços testados com mouse simulado | Escrever à mão com mouse e com caneta, em 100% e com zoom |
| Encaixe em corte real | A distância entre as peças é conferida por conta. Nada foi cortado | Encaixar, cortar em papel e medir o espaço entre as peças |
| Verificador com arquivos reais | Testado com desenhos feitos para isso | Rodar nos projetos do dia a dia e anotar aviso que sobra ou que falta |
| Contorno de fotos com transparência suave | A borda fica onde a transparência passa da metade. Sombras claras ficam de fora | Aplicar borda em PNGs com sombra e brilho |
| Conversores instalados | Escolha da versão testada, conversão não | Abrir EPS com o Ghostscript e CDR com o Inkscape no EXE público |
| STUDIO3 gravado aqui | 226 amostras regravadas e lidas de volta sem mudança, também por um leitor de outro projeto nas de curvas. No programa de origem, só três páginas simples abriram, na versão anterior | Abrir lá um arquivo com tracejado, grupos, camadas e imagem |
| Efeitos de STUDIO3 | Quatro refeitos e comparados com a prévia. Na amostra de furos, o espaço da prévia é 6,4 mm e o do arquivo é 6,8 mm. Vale o do arquivo | Conferir um furo impresso. Conseguir arquivos com outros efeitos |
| Desempenho com arquivos grandes | 6.000 peças: abre em 0,03 s e desenha a 30 quadros por segundo, sem placa de vídeo | Medir no Windows com imagens grandes. O teste `time_a_large_project` mostra os tempos |
| Vidro fosco das janelas | Visto no Linux com vídeo por software. No Windows e em placas de vídeo reais, não | abrir Preferências e um menu sobre o desenho, nos dois temas. Se a placa recusar, o fundo deve ficar liso |
| Colar de outros programas | Imagem e SVG testados no Linux. No Windows, não | Copiar um recorte de tela e colar com Ctrl+V na página |
| Aba Avançado no Windows | Testada no Linux com mouse simulado: um traço em 40 quadros levou 0,4 s em 13 megapixels e 9 camadas, sem placa de vídeo | Pintar em uma folha a 300 dpi e ver se o traço acompanha a mão |
| Caneta com pressão | O código lê a força, mas nenhuma caneta foi usada | Pintar com uma mesa digitalizadora |
| Impressão no Windows | O preparo saiu da janela principal e a caixa de impressão passou a abrir na frente. Só o preparo foi testado, no Linux | Imprimir uma foto grande e ver se a janela continua respondendo |
| PSD de outros programas | Das 642 amostras de teste do psd-tools, 587 abriram e 55 foram recusadas por usarem CMYK, Lab ou outra profundidade. Entre as 535 que trazem uma imagem para comparar, 208 ficaram iguais. As outras testam casos raros ou usam estampas, vazados e misturas de efeito que não existem aqui. O psd-tools também leu um PSD gravado pelo Cisnel | Abrir PSDs do dia a dia, e abrir em outro programa um PSD gravado aqui |
| Retoque em fotos reais | Corretor, contexto e olho vermelho testados com imagens sintéticas | Retocar fotos suas e comparar |
| O que o Avançado não tem | 16 e 32 bits, CMYK e perfis de cor, objetos inteligentes, máscara vetorial, tabelas de cor `.cube`, ponta e estampa feitas de uma seleção, recorte em perspectiva, gravação de ações, leitura de XCF e KRA | Escolher o que faz falta e pedir |
| Conversor com arquivos reais | Cinco PDFs reais viraram imagem sem erro e foram comparados por conta com outro leitor. Um deles também foi visto lado a lado. EPS e CDR dependem do Ghostscript e do Inkscape e não foram convertidos aqui | Converter PDFs, EPS e CDR do dia a dia e comparar |
| Acessibilidade por teclado | Tab dá a volta em 37 telas, sem se perder. O desenho na página ainda pede o mouse | Usar com um leitor de telas |
| Licenças a conferir | Pendências em [licencas/FONTES.md](licencas/FONTES.md) | Resolver antes de publicar um EXE |

# O que falta

| Assunto | Estado | Como verificar |
|---|---|---|
| Corte físico | Só simulado | Cortar um quadrado de 50 mm e medir. Repetir com cada suporte, lâmina e material |
| Lâminas rotativa e kraft | Só simuladas | Conferir laços, ganchos e cantos em sobra de material |
| Marcas de registro | Leitura óptica não testada | Imprimir em 100%, cortar e medir o desvio nos quatro cantos |
| USB | Uma Cameo 5 Alpha respondeu à consulta de estado na versão anterior. A busca foi trocada e precisa de novo teste | Procurar a máquina e consultar o estado, sem cortar |
| Bluetooth em máquina | Não testado | Procurar, conectar, simular e fazer um corte de teste |
| Várias máquinas ao mesmo tempo | Só simulado | Enviar uma fila para duas máquinas com folhas de teste |
| Câmera e scanner reais | Testados com imagens sintéticas | Calibrar com fotos do padrão impresso e medir uma folha conhecida |
| Escala impressa | Documento conferido, papel não | Imprimir a página de calibração e medir os quadrados de 25 mm |
| Computador limpo | Não testado nesta versão | Rodar `test-portable.ps1` e abrir o EXE em um Windows sem Python nem Inkscape |
| Conversores instalados | Escolha da versão testada, conversão não | Abrir PDF e EPS no EXE público com Inkscape e Ghostscript instalados |
| STUDIO3 gravado aqui | 226 amostras regravadas e lidas de volta sem mudança, também por um leitor de outro projeto nas de curvas. No programa de origem, só três páginas simples abriram, na versão anterior | Abrir lá um arquivo com tracejado, grupos, camadas e imagem |
| Efeitos de STUDIO3 | Quatro refeitos e comparados com a prévia. Na amostra de furos, o espaço da prévia é 6,4 mm e o do arquivo é 6,8 mm. Vale o do arquivo | Conferir um furo impresso. Conseguir arquivos com outros efeitos |
| Desempenho com arquivos grandes | 6.000 peças: abre em 0,03 s e desenha a 30 quadros por segundo, sem placa de vídeo | Medir no Windows com imagens grandes. O teste `time_a_large_project` mostra os tempos |
| Vidro fosco das janelas | Visto no Linux com vídeo por software. No Windows e em placas de vídeo reais, não | Abrir Preferências e um menu sobre o desenho, nos três temas. Se a placa recusar, o fundo deve ficar liso |
| Colar de outros programas | Imagem e SVG testados no Linux. No Windows, não | Copiar um recorte de tela e colar com Ctrl+V na página |
| Acessibilidade por teclado | Tab dá a volta em 31 telas, sem se perder. O desenho na página ainda pede o mouse | Usar com um leitor de telas |
| Licenças a conferir | Pendências em [licencas/FONTES.md](licencas/FONTES.md) | Resolver antes de publicar um EXE |

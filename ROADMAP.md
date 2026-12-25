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
| STUDIO3 gravado aqui | Três páginas simples abriram em outro programa na versão anterior | Conferir textos, camadas, imagens e grupos em mais arquivos |
| Efeitos de STUDIO3 | O nome é avisado, o desenho não | Conseguir arquivos com cada efeito e comparar com a prévia |
| Desempenho com arquivos grandes | Sem medição recente | Abrir projetos com milhares de peças e imagens grandes e anotar os tempos |
| Vidro fosco das janelas | Visto no Linux com vídeo por software. No Windows e em placas de vídeo reais, não | Abrir Preferências e um menu sobre o desenho, nos três temas. Se a placa recusar, o fundo deve ficar liso |
| Acessibilidade por teclado | Parcial | Percorrer cada tela só com Tab, setas, Enter e Esc |
| Licenças a conferir | Pendências em [licencas/FONTES.md](licencas/FONTES.md) | Resolver antes de publicar um EXE |

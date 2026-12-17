# Medições da sessão real — 16 de dezembro de 2026

Medições exploratórias feitas no desktop em uso, sem reiniciar ou substituir a
sessão. O executável instalado era o pacote `axia-de-0.8.7-3`, revisão
`6633c976`; os commits posteriores no checkout ainda não estavam instalados. A
composição usava a GPU AMD Radeon RX 5700 XT, com scissor desativado.
`debugTiming` estava ligado. As capturas não incluem conteúdo de janelas nem
argumentos de outros processos.

- Em 15 s de uso normal, os contadores de `/proc` mostraram 16,3% de um núcleo
  na thread principal do compositor e cerca de 394 trocas voluntárias de
  contexto por segundo. Aplicativos e conteúdo de janelas estavam ativos.
- Durante 30 s sem entrada de mouse ou teclado e com vídeos pausados, a mesma
  thread usou 2,8% de um núcleo e teve cerca de 115 trocas voluntárias por
  segundo. Outros processos continuaram abertos e havia uma compilação limitada
  a dois jobs em paralelo; isso não é um teste de repouso isolado. Uma troca de
  contexto não é necessariamente um despertar causado por temporizador.
- A amostra `perf` de 20 s de uso normal acompanhou somente a thread principal,
  com `task-clock:u`, frequência de 99 Hz e `--no-inherit`. Foram 180 amostras,
  sem perdas registradas. `glass_render::up_avx2` apareceu em 11,1%, `memmove`
  em 9,4%, `axia_canvas_rrect` em 6,7%, `gradient_row_avx2` em 6,1% e
  `canvas_shadow::blend_avx2` em 5,0%. São proporções das amostras de CPU dessa
  thread, não de tempo total, energia, FPS ou uso de todos os núcleos. A carga
  variou e a amostra é curta; não indica causa única.
- Uma amostra de 20 s durante o intervalo sem entrada teve apenas 41 amostras;
  `axia_shadow_mask`, `external_glass_walk` e `memmove` apareceram, mas a
  quantidade é insuficiente para ordenar gargalos com confiança. O `perf`
  permitiu amostras de funções sem pilhas; a captura de pilhas foi recusada
  pelas permissões do ambiente.

## Experimentos descartados

A partir da amostra do vidro, foram compilados os módulos de vidro e backdrop
com `rustc -O --test` e executado o benchmark existente
`sidebar_glass_benchmark` no mesmo desktop. Ele mede uma barra lateral fixa,
serial e sintética, sem composição ou apresentação física. Antes e depois
foram alternados para reduzir o viés da ordem; todos os checksums foram
`1f576189f7a3638b`.

- Pré-cálculo da distância vertical: 16 amostras por variante; medianas de
  0,989 e 0,986 ms/quadro, com intervalos sobrepostos. Alteração descartada.
- Cópia de blocos opacos: após refatoração para acrescentar um teste de pixels
  opacos e translúcidos, 24 amostras por variante; medianas de 0,985 e
  0,987 ms/quadro. Alteração descartada.

Até esse ponto nenhum patch de desempenho havia sido validado. Os próximos experimentos
são medir `external_glass_walk` com mais amostras e cenários controlados,
comparar a sessão com e sem `debugTiming` e reproduzir arrastes com a mesma
janela, resolução, efeitos e carga. Mudanças no caminho de vidro exigem testes
para conteúdo atualizado, transparência, cantos, dano e paridade de pixels,
além de comparação de quadros e latência na sessão instalada.

## Criação de máscaras de sombra

Em seguida foi investigada `axia_shadow_mask`, presente em quatro das 41
amostras do intervalo sem entrada. Isso sugere um ponto para testar, mas não
prova um custo frequente ou uma regressão em repouso. A criação da máscara
passou a pular a região comprovadamente opaca dentro da janela, onde o buffer
já contém zeros; as bordas mantêm o cálculo anterior.

No mesmo desktop, duas versões dos mesmos módulos Rust foram compiladas com
`rustc -O` e executadas alternadamente em 12 rodadas cada. Em cada rodada,
20 máscaras de uma janela 1920 × 1000 foram geradas com o cache limpo e
percorridas para o checksum. A mediana passou de 14,107 ms/máscara (faixa
13,410–16,294) para 5,021 ms/máscara (4,470–5,092); ambos produziram o
checksum `153718142`. É um teste sintético de cache frio, incluindo a leitura
para o checksum, e não estabelece redução equivalente no compositor ou no FPS.

O teste Rust compara cada pixel com o algoritmo anterior em 7.560 cenários
pequenos e três dimensões maiores, cobrindo raios, desfoques e deslocamentos.
`shadow_mask_benchmark` permanece ignorado por padrão para medição manual.
A comparação da sessão física após instalar a alteração permanece pendente.

## Busca dos intervalos não transparentes

A criação da máscara também determina, em cada linha, o maior trecho de zeros
que pode ser ignorado na composição. A busca passou a avançar em blocos de oito
bytes enquanto encontra zeros, terminando byte a byte para conservar os limites
e o desempate originais. Testes Rust verificam linhas vazias, empates, trechos
longos, 300 linhas geradas e a paridade da pintura em 300 máscaras de sombra.

No mesmo desktop, compilando antes e depois com `rustc -O`, foram feitas 12
rodadas alternadas por dimensão. Cada rodada limpa o cache, gera e lê a máscara
para o checksum; a mediana em milissegundos por máscara foi:

| Janela | Antes | Depois |
| --- | ---: | ---: |
| 250 × 40 | 0,338 | 0,327 |
| 800 × 600 | 1,914 | 1,427 |
| 1920 × 1000 | 5,003 | 3,434 |

Os checksums coincidiram em cada tamanho. Essas são medidas sintéticas de
cache frio e incluem a leitura para o checksum, sem teste de quadros ou latência
na sessão gráfica; o efeito no uso cotidiano ainda precisa ser medido.

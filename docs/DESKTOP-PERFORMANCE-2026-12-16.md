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

Não há patch de desempenho validado nesta rodada. Os próximos experimentos
são medir `external_glass_walk` com mais amostras e cenários controlados,
comparar a sessão com e sem `debugTiming` e reproduzir arrastes com a mesma
janela, resolução, efeitos e carga. Mudanças no caminho de vidro exigem testes
para conteúdo atualizado, transparência, cantos, dano e paridade de pixels,
além de comparação de quadros e latência na sessão instalada.

# Roadmap: shell, SDK e temas em Rust

**Direção atual (2026-11-30):** o usuário pediu a migração integral de C,
JavaScript e JSX para Rust, incluindo testes. Isso amplia o escopo deste plano e
substitui a decisão histórica abaixo de manter um host JavaScript para `.lpk`;
o caminho de compatibilidade e as dependências ainda precisam ser planejados e
implementados. Nenhuma remoção é considerada concluída apenas por essa decisão.

O cliente de testes de documentos foi migrado para `cargo xtask doc-test`,
com transporte Linux em Rust (`SOCK_SEQPACKET`, `SCM_RIGHTS` e JSON em
`memfd`). A suíte `doc-evil-check` usa esse cliente diretamente, sem compilação
do antigo `doc_test.c`. A validação no Fedora/WSL cobriu extração, confinamento,
ZIP, PDF, miniaturas e fontes com o helper real; formatos opcionais da suíte
continuam condicionados às ferramentas e amostra disponíveis.

Nesta entrega passaram seis testes unitários relacionados a documentos e 39
verificações da suíte com `axia-doc` real, no Fedora/WSL como usuário sem
privilégios. PDF (abertura, renderização, busca e cópia anotada), miniaturas,
fonte e ZIP foram exercitados separadamente; o ZIP também passou em `unzip -t`.
Os cinco formatos opcionais e a amostra fixa de PDF da suíte foram pulados por
ausência de `bsdtar` e da amostra esperada. Nenhuma fase inteira foi concluída.

As regras de segurança de caminhos da extração também passaram a Rust em
`axia-codecs::arcpath`, incluindo testes e ABI para o helper ainda em C. O helper
reconstruído passou 39 verificações reais de extração/confinamento; uma comparação
temporária em Rust cobriu 100 mil entradas contra o C anterior. Detalhes em
`SERVER-RUST-MIGRATION.md`; a migração do helper inteiro continua pendente.

Identificação de apps por cgroup, usada nas notificações e na proteção do
PipeWire, também passou a Rust em `axia-codecs::appid`. A comparação com o C
anterior cobriu 100 mil caminhos gerados e três PIDs; testes Rust e os testes
existentes dos consumidores passaram. Notificações e PipeWire ainda têm outras
partes em C/JS no escopo da migração.

A aplicação das restrições de recursos também passou a Rust em
`axia-codecs::restrictions`: consultas ao firewall, precedência sobre permissões
e revogação imediata de câmera/microfone. O broker real passou 58 verificações;
50 mil cenários foram comparados com o C anterior. O compositor foi ligado com
`GPU=1` no Fedora/WSL, sem teste gráfico ou medição em hardware. Broker, stores
e interfaces ainda têm código e testes em C/JS a migrar.

O armazenamento de permissões por aplicativo também passou a Rust em
`axia-codecs::permissions`, mantendo a leitura e a gravação de `permisos.json`
e a ABI dos consumidores. Cinco testes Rust e as regressões do broker,
notificações e PipeWire passaram; 250 sequências foram comparadas com o C
anterior. Os consumidores e outros testes em C/JS permanecem no escopo.

O teste C do leitor de fusos TZif foi substituído por testes Rust acionados
por `make -C server test-tzif`. Permanecem a cobertura dos limites de horário
de verão, todos os prefixos truncados de um arquivo sintético, índices inválidos
e a comparação com libc em 24 zonas; cada zona roda em processo isolado para
evitar disputa pela variável global `TZ`. Passaram sete testes neste ambiente;
nenhuma fase inteira foi concluída.

O adaptador de administração da sessão standalone agora tem suas funções não
variádicas em `axia-platform`, com teste Rust para a indisponibilidade das
ações, `ENOTSUP`, callbacks e buffer de captura. O teste de contrato anterior
foi ligado à biblioteca real e passou, assim como 192 verificações de hardware
de Configurações. Duas funções variádicas legadas continuam em C; o helper
privilegiado histórico também permanece fora dessa migração parcial. A compilação
gráfica completa não foi executada por falta dos pacotes de desenvolvimento
neste ambiente. Nenhuma fase inteira foi concluída.

As rotinas de pastas padrão e arquivos `xdg-user-dirs` passaram de C para
`axia-platform`, preservando a ABI, os idiomas, a propriedade, a criação sem
sobrescrita e a proteção contra links simbólicos. Os testes agora são Rust;
o teste C anterior também foi executado temporariamente contra a ABI Rust.
Nenhum consumidor atual do servidor chama essa ABI; a migração não ativa uma
nova criação de pastas. A inicialização do sistema e outros trechos em C
continuam pendentes.

Este roadmap acompanha **uma migração específica**: tirar React e JavaScript da
sessão da Axia (`sdk/`, `runtime/` e `themes/`, 16.368 linhas em 2026-11-18)
e substituí-los por Rust. Ele complementa:

- `ROADMAP.md`: o roadmap geral do produto, desde o LordOS;
- [`SERVER-RUST-MIGRATION.md`](SERVER-RUST-MIGRATION.md): a migração do servidor
  em C para Rust (outra frente, com critérios próprios);
- [`SDK-RUST-ASSESSMENT.md`](SDK-RUST-ASSESSMENT.md): inventário e estimativas
  de esforço (13/11/2026) que servem de base a este plano;
- [`RUST.md`](RUST.md) ("Visões nativas") e [`STORE.md`](STORE.md): o host
  nativo e a primeira loja feita nele.

Marque as caixas conforme o trabalho for concluído, no mesmo commit que o conclui.

**Decisão do usuário em 2026-11-19:** deixar as medições em hardware real para
o encerramento do roadmap. Elas permanecem pendentes, mas não bloqueiam o início
da Fase 1. Manter os testes Rust/headless e os limites já impostos no CI durante
a migração; não declarar medições físicas concluídas sem executá-las.

## Objetivo e decisões

Correção prévia à retomada em 2026-11-23: franjas azuis no contorno de vidro da
Dock/alternador vinham da divisão conjunta dos canais vermelho/azul ao aplicar
cobertura parcial. O erro já existia no C e foi preservado na migração. Canais
agora são escalados separadamente, sem alterar o material. Falhas unitária e
gráfica reproduzidas antes da correção; passaram 717 testes da shell (sete
ignorados), 160 verificações de referência C/bordas neutras, plataforma/ABI,
build GPU=1 e 16 cenários gráficos (quatro materiais, oito alternador e quatro
comandos de janela). Referências atualizadas por C histórico corrigido, após
confirmar os 32 hashes antigos com o C original. Captura equivalente à enviada
pelo usuário inspecionada sem os traços azuis. Evidências em
`build/validation/glass-border`; detalhes em `RUST-DESKTOP-MATERIALS.md`.
Nenhuma fase inteira concluída por esta correção; sessão física não reinstalada.

**Objetivo:** a sessão principal (`axia-server`) roda sem QuickJS, sem React e sem
timers JavaScript. Ganho esperado: menos memória residente (o heap JS e o código
parseado no arranque), menos despertares em ociosidade e menos conversões JSON na
fronteira. A troca de linguagem sozinha não garante isso: cada fatia é medida.

| # | Decisão | Escolha | Data |
| --- | --- | --- | --- |
| 1 | Apps `.lpk` de terceiros | **A.** Mantêm o host JavaScript, só no processo isolado de cada app. A sessão não carrega QuickJS. Não se reescreve o contrato dos `.lpk` agora. | 2026-11-18 |
| 2 | Temas de terceiros | **Não haverá.** O visual da shell é só do projeto, em Rust. Não se cria uma segunda forma (JS/React ou dados) de terceiros descreverem a interface. Claro/escuro, cor de destaque e papéis de parede seguem como configurações do usuário, não como temas. | 2026-11-18 |
| 3 | Chaves de transição | Cada fatia nativa fica atrás de uma chave (`...NativeView`) só até passar nos testes; depois o caminho React é apagado. | 2026-11-18 |

Descartado por ora: apps de terceiros como clientes Wayland comuns com um crate
Rust opcional (opção C da conversa). É o destino natural se a plataforma ganhar
desenvolvedores de fora; levaria meses e hoje não há quem dependa dela. A opção A
não a impede: o manifesto, as permissões e a assinatura dos `.lpk` ficam
independentes da forma como o app executa.

## Onde estamos (2026-11-23)

**Já em Rust, sem React:** Monitor, Calculadora, Axia Store, Sobre, Ajuda, Relógio,
Caracteres, Notas, Lembretes, Contatos, Calendário, Câmera, Fotos, Gravador,
Scanner, Backup, Registros, Fontes, Force Quit, Configurações, Arquivos e
Informações do Sistema e Discos. Host em `rust/axia-shell/src/native_view/`.

**Menus definitivos em Rust:** barra de menus e menus de contexto da sessão;
as chaves `menuBarNativeView` e `menuNativeView` não selecionam mais caminhos.
O menu React dos apps `.lpk` é mantido somente no bundle do host isolado.

**Banners definitivos no host Rust:** a apresentação das notificações da sessão
não consulta mais `notificationsNativeView`. Estado, histórico, política,
prazos, toque e apresentação já pertencem ao contexto Rust. Callbacks e
consumidores de compatibilidade ainda usam adaptadores JS; o banner React
fica somente no host `.lpk` para compatibilidade da API.

**Partes da Dock definitivas no host Rust:** dicas e fantasma de arraste não
consultam mais `dockNativeView`. Montagem da barra, estado e prévias ainda
usam adaptadores JS/React e permanecem no escopo das fases seguintes.

**Spotlight definitivo no host Rust:** painel e entrada nativos, com catálogo
de ícones. Estado da sessão, provedores e efeitos ainda passam pelo adaptador JS.

**Launcher definitivo no host Rust:** grade, entrada, menus e rolagem por
viewport. O adaptador JS ainda executa abertura de apps e efeitos da Dock.

**Barra de título definitiva no host Rust:** título e controles nos estilos
Axia e Adwaita; a moldura e os efeitos do gerenciador ainda usam adaptadores JS.

**Arquivos definitivo no host Rust:** navegador, ícone, diálogos de abrir,
salvar e escolher pasta e janela de transferências, sem chave de transição.
Efeitos e serviços seguem no adaptador JS até as fases seguintes.

**Fase 1 concluída:** as chaves listadas foram retiradas dos caminhos ativos.
O item `lordNativeView` foi auditado e documentado abaixo: não existe como
preferência no código atual. O trabalho atual abrange as Fases 2 e 5; validação física
e medições continuam reservadas ao encerramento.

**Já em Rust no lado dos modelos:** lista de janelas, desktops e encaixe
(`winmodel/`, `snap/`), política da Dock, launcher e busca, clipboard, rede,
brilho e energia, método de entrada, aparência.

**Ainda em JavaScript:**

- Nenhum app de `apps/`: todas as janelas dos apps nativos são Rust (ficam só os
  adaptadores de sessão em `runtime/`).
- `sdk/`: 122 arquivos JS/JSX na árvore de 2026-11-23. A divisão histórica da Fase 0 está em
  `LPK-SDK-BOUNDARY.md`; os módulos novos continuam no escopo da migração.
- `themes/default/` (a montagem da shell) e `runtime/` (reconciler React e eventos).
- A captura da Fase 0 encontrou 386 caminhos `lord.*` distintos na AST do JS
  e 491 entradas ao incluir wrappers, manifestos e o prelude. São métodos,
  propriedades e testes de capacidade, não uma nova contagem das funções C
  expostas. Classificação em [SHELL-RUST-API-INVENTORY.md](SHELL-RUST-API-INVENTORY.md).

O tema Classic já foi removido; resta o `default`.

## Definição de pronto de uma fatia

Uma fatia (um app, um painel ou um serviço) só é marcada como concluída quando
**todos** estes pontos valem:

1. A chave de transição foi removida e o código React/JS antigo foi **apagado**.
2. Testes unitários em Rust cobrem a regra; um teste de integração headless
   também em Rust cobre o fluxo real. Novos testes e coletores não usam Python
   nem scripts shell.
3. Capturas de tela nos modos claro e escuro, na largura padrão e na mínima,
   iguais ou melhores que as anteriores.
4. As métricas da Fase 0 não pioram: despertares por segundo em ociosidade,
   memória, tempo de quadro.
5. O estado passa por referência: sem cópia de listas ou de árvores JSON só para
   cruzar a fronteira (por exemplo `Arc` no lugar de `clone`).
6. A documentação da fatia foi atualizada e o commit descreve o que mudou.

## Fase 0: decisões, inventário e linha de base

- [x] Decisão 1 (`.lpk`): opção A.
- [x] Decisão 2 (temas de terceiros): não haverá.
- [x] Inventariar as chamadas `lord.*` usadas pelo JS e classificar cada uma como
      *ativa*, *usada pelos `.lpk`*, *compatibilidade*, *indisponível no Fedora*
      ou *retirar*. Registrar a tabela em `docs/` (herança do LordOS: parte já
      está desligada, como `updates.js` e `smart.js`). Tabela e pontos dinâmicos
      em [SHELL-RUST-API-INVENTORY.md](SHELL-RUST-API-INVENTORY.md); a API de
      hardware ativa não foi confundida com o antigo motor de pacotes.
- [ ] Linha de base de desempenho, registrada em tabela neste arquivo:
      despertares por segundo com a sessão parada (`strace -c -e poll` ou `perf`),
      memória residente da sessão, tempo até a primeira janela, tempo de quadro
      (o benchmark do mouse na Dock já existe) e custo do ciclo de janelas.
      Referência headless inicial registrada abaixo; primeira apresentação e
      frame completo em hardware ficam para o encerramento, por decisão do usuário.
- [x] Teste que falha se a atividade ociosa passar de um orçamento:
      `cargo xtask idle-check` compara três amostras de poll/RSS; coletor e
      testes implementados em Rust.
      O Actions foi calibrado com seis amostras de dois workflows e agora
      impõe 15 poll/s e 120 MiB por padrão; veja `SHELL-RUST-BASELINE.md`.
- [x] Opções de compilação do Rust (`lto`, `codegen-units`) em `rust/Cargo.toml`,
      medidas contra a linha de base.
      Três builds frios e integração real concluídos em
      [RUST-PROFILE-COMPARISON.md](RUST-PROFILE-COMPARISON.md): vínculo,
      nove amostras ociosas e paridade de pixels/texto. Mantidas as flags Fedora.
- [x] Lista de arquivos do `sdk/` que o host dos `.lpk` (`runtime/app-host.js`)
      precisa: [LPK-SDK-BOUNDARY.md](LPK-SDK-BOUNDARY.md). O grafo atual traz
      **114/114 arquivos**: nenhum é exclusivamente da shell no bundle de hoje.
      Separar os exports e efeitos de inicialização antes de remover módulos.

### Referência inicial, 2026-11-18

Fedora 44 no WSL, usuário `nobody`, `nice -n 19`, sem GPU, sem rede, três
execuções sequenciais. Medianas entre execuções; condições, faixas e evidências
em [SHELL-RUST-BASELINE.md](SHELL-RUST-BASELINE.md). Nenhuma flag Rust foi alterada.

| Métrica | Referência local | Limite da medição |
| --- | ---: | --- |
| Chamadas de poll da thread principal, ociosa | 12,293/s | Indicador do laço; não soma todos os despertares/threads |
| RSS mediano da sessão ociosa | 101,352 MiB | Não inclui os helpers |
| Processo → marcador da primeira janela | 747,325 ms | Calculadora + duas callbacks de frame; não mede apresentação física |
| Layout + pintura médios no fixture da Dock | 3,12 ms/render | Não é frame completo nem p99 |
| Extra por movimento na Dock | 0,345 / 2,926 ms | Sem/com magnificação; não é tempo de quadro |
| Ciclo síncrono WM/JSON/espelho, 50 janelas | p50 0,8120 / p99 1,3074 ms | Alteração de título; sem pintura posterior |

O orçamento inicial proposto para o mesmo ambiente é 15 chamadas de poll/s
e 120 MiB de RSS. Após conferir os artifacts de dois workflows, o coletor no CI
impõe esses limites por padrão (`AXIA_IDLE_ENFORCE=false` permite calibração
explícita). A comparação de `lto`/`codegen-units` foi concluída, mantendo as flags
Fedora; os números estão no relatório específico. A coleta física permanece
pendente para o encerramento; a Fase 1 está liberada pela decisão de 2026-11-19.

**Saída:** decisões fechadas, números registrados, orçamento de ociosidade no CI.

### Ponto de retomada — 2026-11-18

O desligamento interrompeu a primeira tentativa de comparar os perfis; aqueles
registros parciais não entram nos resultados. A retomada concluiu três builds
frios de `c5e595f1`, sem artefatos reaproveitados, em clone isolado Fedora 44 com
Rust 1.99.1. Continuamos na **Fase 0**; nenhuma chave nativa foi removida e a
Fase 1 não começou.

- `fedora`: 389,76 s e pico individual de 2,520 GiB; `thin`: 420,24 s e
  2,961 GiB; `cgu8`: 426,73 s e 1,677 GiB. Uma compilação por variante.
- Integração Rust real concluída: três vínculos, nove amostras ociosas válidas,
  pixels idênticos entre perfis/threads e mesmas métricas de texto. Os arquivos
  da shell medidos permaneceram inalterados durante o vínculo e os instrumentos.
- **Decisão: manter as flags Fedora.** Oito unidades reduzem a memória do
  compilador, mas aumentam tempo, artefatos e RSS da sessão; a pequena vantagem
  de vazão precisa de rodadas independentes. Thin LTO não mostrou vantagem.
- Calibração dos limites do runner concluída com seis amostras de dois
  workflows. O CI impõe 15 poll/s e 120 MiB por padrão.
- O RPM de referência do Actions passou: comando `rpmbuild` em 17min09s,
  pico individual de 2,576 GiB e árvore de 4,534 GiB. Não é o tempo total do
  workflow; veja [RUST-BUILD.md](RUST-BUILD.md).

Protocolo e tabelas em [RUST-PROFILE-COMPARISON.md](RUST-PROFILE-COMPARISON.md).
O clone local é `/var/tmp/axia-phase0-20261118-resume`, com relatórios em
`build/validation/profile-compare-resume/`. Esses diretórios **não acompanham
o push** e podem ser recriados. Não houve novo RPM completo nesta retomada;
o RPM usado como referência é o artifact do Actions em `c5e595f1`.

Continuam pendentes também:

- Medir primeira apresentação e frame completo em hardware real.
- Migrar os testes Python antigos restantes; novos testes e coletores são Rust.
- Iniciar a Fase 1 depois dos critérios da Fase 0, começando por uma fatia
  completa com remoção do React, testes Rust, capturas e comparação de métricas.

### Última entrega concluída antes da pausa

Inicialização da sessão e seus testes migrados para `rust/axia-session`:
`fedora-session` e o comando `axia-session` são executáveis Rust, sem os scripts
Python/shell anteriores. Instalação e ISO usam os novos binários. Passaram 18
testes automáticos, a recusa de root e a integração instalada com compositor e
Calculadora reais. Protocolo em [RUST-SESSION.md](RUST-SESSION.md).

Esta fatia está concluída; a sessão física existente não foi reiniciada.
O trabalho foi pausado a pedido do usuário após a validação e o commit.
Ao retomar, continuam faltando as medições físicas acima e os testes antigos
de Copr, clipboard/rede e verificações gerais de empacotamento. A Fase 1 não
foi iniciada nesta entrega.

## Fase 1: terminar o que já começou

Retomada em 2026-11-19: comparação de perfis e calibração do CI já concluídas;
não repeti-las. O usuário adiou as medições físicas para o encerramento e
liberou a Fase 1 com validação Rust/headless. Também foi iniciada a parte
independente da Fase 7: declaração e documentação da API JavaScript dos `.lpk`.

Para cada chave de transição: ligar de vez, apagar o caminho React e os `.jsx`
correspondentes, remover a chave.

- [x] `menuBarNativeView` e `menuNativeView` (barra de menus e menus).
      Barra já definitiva na revisão recebida; menus de contexto passam a ser
      Rust independentemente das preferências antigas. O menu React pertence
      ao host `.lpk` e é excluído do bundle da shell. Interação e quatro capturas
      headless cobertas por driver Rust; detalhes em `NATIVE-SHELL.md`.
- [x] `notificationsNativeView`: apresentação sempre nativa na sessão, renderer
      React excluído do bundle da shell e preservado apenas no host `.lpk`.
      Integração Rust cobre ações, fechamento, agrupamento, Não Perturbe,
      expiração e posição inferior/RTL em claro/escuro, 640/1000 px.
- [x] `dockNativeView`: dicas e fantasma de arraste sempre nativos; caminhos
      React dessas partes removidos. Integração Rust cobre as três posições,
      cancelamento, itens fixos, remoção e ícones com IDs tipados em claro/escuro,
      640/1000 px. A montagem restante da Dock continua para as fases seguintes.
- [x] `spotlightNativeView`: painel sempre no host Rust, widgets React
      substituídos removidos; catálogo de ícones e transferência/restauração de
      foco corrigidos. Integração com teclado, ponteiro e quatro capturas, além
      da regressão residente de busca, documentadas em `NATIVE-SHELL.md`.
- [x] `launcherNativeView`: grade sempre no host Rust, renderer React removido.
      Rolagem por viewport substitui a faixa fixa de 16.384 px; integração com
      2.048 apps alcança e abre o último, com seis capturas (640/1000/1920 px).
      Grade ampliada a pedido do usuário: sem limite de 780 px, até 14 colunas
      em 1920 px, respeitando margens laterais. Cache, categorias,
      menus, teclado, drag, pacotes, idioma, Unicode e redimensionamento cobertos.
- [x] `titleBarNativeView`: cabeçalho sempre nativo; fallback React removido.
      Oito cenários com os dois estilos, claro/escuro e 640/1000 px verificam
      foco, título, arraste, maximizar/restaurar, minimizar, fechamento com
      guarda e exceções CSD/ownFrame. Corrigido duplo clique nos controles.
- [x] `filesNativeView`: navegador e ícone sempre nativos; escolha por
      preferência e renderer React do navegador removidos. Oito cenários
      Axia/Adwaita, claro/escuro e 640/1000 px cobrem arquivos privados reais,
      navegação, busca, criação, renomeação, prévia PDF e volumes simulados.
      Pixels comprovam página inteira; seletores de abrir/salvar/pasta também
      passam. Seletores e transferências continuam pendentes na Fase 3.
- [x] `lordNativeView`: auditoria do estado atual não encontra essa preferência
      em `sdk/`, `runtime/`, `themes/` ou no host. Apps compilados montam
      `nativeView: 'rust'` diretamente; o navegador Arquivos tinha a chave
      separada acima. `__lordNativeView` é o despachante de efeitos do host,
      ainda necessário nesta fase, e não uma chave de transição. Portanto,
      não há um segundo renderer a promover sob esse nome.

**Saída:** nenhuma chave `...NativeView` restante para esses itens.

## Fase 2: estado e serviços, sem interface

**Reorganização (2026-12-09).** Os modelos, agendadores e vigilâncias que não têm consumidor
em React já são Rust (janelas, Dock, configurações, notificações, relógio, energia, SMART,
Luz Noturna, lixeira). O que sobra nesta fase é estado lido por componentes React: `windows.js`
é importado por 50 arquivos de `sdk/` e do tema, `i18n.js` por 51, `settings.js` por 36 e
`notify.js` por 15, e os temporizadores restantes de 2 s ou menos (`netstatus.jsx`;
`tray.jsx`, `network.jsx`, `brightness.jsx` e `cooling.jsx` saíram em 2026-12-09) são consultas dessas telas ao Rust. Esses
itens só terminam junto com a interface que os consome e, por isso, passam a ser critério de
saída das Fases 3 e 6: cada fatia da Fase 3 apaga o espelho e o temporizador que ela deixa sem
uso. Os itens abaixo continuam abertos por esse motivo, não por falta de modelo em Rust.

Os módulos de lógica de `sdk/` (54 na captura da Fase 0). O trabalho central é um **mecanismo de
estado em Rust** que substitua `createStore` e `useSyncExternalStore`, para as
views nativas lerem direto, sem JSON.

- [ ] Mecanismo de estado observável em Rust, com notificação de mudança.
      Base `axia-state` implementada e usada pelo proprietário do modelo de
      janelas: leitura por empréstimo, revisão numérica, assinaturas canceláveis
      e invalidações agrupadas, sem dependências externas. Ainda falta ligar
      os demais consumidores e substituir os stores JS dos serviços. O host
      já agenda sincronização imediata de revisões pendentes; a barra de título
      e o conteúdo dos apps nativos leem seu foco diretamente do modelo.
      Contrato e limites em `STATE-RUST.md`.
      O cálculo da área útil do tema, incluindo barra e Dock nos monitores, já
      está em Rust; o adaptador mantém um cache por geometria e preferências.
      O Overview nativo agora chama a mesma função Rust tipada diretamente,
      sem montar um pedido JSON interno; a API de compatibilidade continua
      usando a mesma regra para temas e apps. O teste compara as duas rotas
      em monitores principais e secundários, Dock nas três posições e áreas
      pequenas. As áreas úteis de temas externos continuam no adaptador.
      Passaram 1.028
      testes da shell e a integração headless do Overview em claro e escuro;
      o build do compositor foi validado com GPU=0.
      Os padrões e a normalização das preferências do Dock também são Rust,
      com transporte limitado aos campos usados e cache para leituras repetidas.
      O mesmo cálculo usa o serviço puro já disponível aos hosts isolados.
      A resolução do monitor atribuído ao app também é Rust, com prioridade ao
      conector, recusa de nomes ambíguos e cache invalidado ao mudar as telas.
      A ordem das entradas da Dock (fixados, apps abertos sem fixar na ordem de
      abertura, recentes) também é Rust (`dock_model.rs`, operação `order`); o
      hook `useDockEntries` só monta os objetos de cada entrada. A lista de apps
      recentes (`recent`) e as regras do arraste (`dragState`: quando aparece o aviso
      de remoção; `drop`: desafixar, mover ou fixar ao soltar) também; a Dock do tema
      só entrega o alvo sob o ponteiro e o temporizador. Quinze testes Rust e 132
      casos do teste Node do modelo passaram.
- [ ] Lista de janelas: trocar o espelho em JS (`sdk/windows.js`) e o ciclo
      `JSON.stringify` / `JSON.parse` por revisões numéricas (o campo `rev` já
      existe) lidas pelo Rust.
      `Session.reader()` já expõe o estado diretamente para consumidores Rust;
      ordem, remoção, desktops e overview também invalidam essa revisão.
      ABI JSON, espelho JS e envio de fatos às views continuam pendentes.
      O menu de contexto CSD/ownFrame também lê linhas, coordenadas, marcação
      de maximização e desktops no modelo Rust. O tema envia somente o ID;
      preparar revisões antes da entrada preserva o primeiro hover. Montagem
      condicional permanece no tema. Escape, minimizar, alternar maximização e
      mover/criar executam e limpam o menu numa transação nativa; o SDK recebe
      apenas o snapshot. Foco, cálculo visual da área útil e guardas de fechar
      continuam nos adaptadores.
      Título e foco dos cabeçalhos já são lidos diretamente do modelo; o mount
      valida e vincula o proprietário do contexto. A integração altera título
      com o espelho JS parado para comprovar esse caminho. Minimizar/maximizar
      pelos controles e maximizar por duplo clique também executam no Session
      nativo, sem wrappers JS; retorno atualiza só o espelho de compatibilidade.
      Arraste, área útil e guardas continuam nos adaptadores. Restam moldura,
      overview, catálogos de janelas e demais consumidores.
      O conteúdo nativo recebe identidade e permissão de entrada, sem foco
      dinâmico no JSON. Quatro cenários gráficos verificam troca direta do
      foco e prioridade de campos JS e sobreposições, com capturas no CI.
      O painel Forçar encerramento também lê a lista por referências Rust;
      retirados sua assinatura do espelho e o envio de `windows` pelo mount.
      Metadados de apps também vêm do Store compartilhado do Session, sem
      registry/catalog nos fatos da view. Revisões atualizam nomes e classificação,
      preservando seleção válida e revalidando o grupo antes de encerrar.
      Fatos locais continuam disponíveis no host isolado. Apresentação dos menus,
      APIs de compatibilidade e efeitos ainda usam adaptadores JS.
      O controlador `groups`/`quit` da sessão também lê o modelo Rust, sem
      `appControlFacts` nem janelas nos pedidos. Metadados são importados
      só quando muda o catálogo/idioma e emprestados à view. `runningApps`
      ainda adapta IDs para objetos do espelho; os consumidores dessa API e
      a execução final dos efeitos permanecem em JS.
      O alternador também lê esse modelo: histórico de foco, grupos, escolha
      de janela, seleção e cena ficam em Rust. O adaptador envia comandos e
      ciclo de abertura; metadados e aparência são emprestados de fontes nativas,
      sem registry/catalog por view. Revisões preservam seleção ao renomear e
      revalidam grupos removidos antes de confirmar, sem acordar o alternador
      encerrado.
      A geometria também vem da fonte física observável: posição, tamanho e
      colunas seguem o principal sem mainDisplay ou dimensões JS no mount.
      Conexão/desconexão e redimensionamento preservam seleção e geração;
      fonte vazia oculta a cena até reconectar, sem fallback antigo.
      Confirmação e restauração da origem montada executam foco no
      Session nativo, sem wrapper wm; efeito mantém só snapshot e encerramento.
      Gerações nativas impedem uma view antiga de focar após outra assumir;
      nonce também protege o snapshot antes de entregá-lo ao JS. Preparação da abertura
      resolve a superfície atual e minimiza no Rust; origem inválida recusa abrir.
      Cancelar antes do mount também restaura pelo proprietário nativo, sem
      wrappers wm nem fatos de janelas. A indicação de tela cheia também é lida
      diretamente do compositor no Rust, sem fullscreen/surface JS nos pedidos.
      Campos antigos são ignorados. Identidade da abertura, origem, direção e
      modificadores mantidos pertencem ao Session; o SDK envia somente intenções.
      O pedido `switcherKey` decide avanço,
      retorno, confirmação e cancelamento no Rust, validando o nonce contra a
      abertura atual. A fila anterior ao mount também é Rust; teclas de aberturas
      canceladas não são consumidas. O serviço do Session cria e descarta o host
      diretamente na camada compartilhada da cena, sem componente React,
      store, handle ou fila JS. O proprietário é fraco, com gerações de nós;
      trocar a raiz cancela a abertura e não destrói portais irmãos.
      A proteção do snapshot atrasado também acontece no drain nativo.
      A entrada física agora abre e controla o alternador antes do Wayland,
      IME e dispatcher JS, sem pedidos JSON por tecla. Perfil, cancelamento por
      mudança de perfil, repetição e solturas tardias são decididos no Rust;
      o `grab_hold` C foi retirado. O getter de modificadores mantém ponteiros
      atuais mesmo quando as teclas não passam pelo JS. A tabela JS conserva
      somente o rótulo do atalho e os helpers explícitos de compatibilidade.
      A raiz geral, portais e despacho geral de atalhos continuam no runtime JS.
      Não assina a lista nem envia itens/índice. O comando
      separado `cycleAppWindows` agora também resolve grupo e foco no Rust.
      Os atalhos físicos de ciclar janelas, minimizar, ocultar app/outros e
      mostrar área de trabalho também usam o serviço nativo antes do Wayland e
      de `__lordKey`. Seguem o perfil nativo e o layout, conservam repetições e
      solturas e compartilham a seleção de alvos dos comandos explícitos.
      Suas entradas JS guardam somente os rótulos; fechar e encaixar janelas,
      demais atalhos e o espelho de compatibilidade continuam no escopo.
      Ocultar app/outros, mostrar todos e mostrar área de trabalho executam uma
      mutação nativa por comando; a memória por desktop pertence ao modelo.
      A resposta ainda atualiza o espelho para a interface legada, mas não envia
      janelas ao Rust para decidir os alvos. Menus consultam `groupInfo`, que
      devolve somente nome e chave. A escolha dos alvos de Sair nos menus de app,
      da Dock e no atalho também é nativa, preservando guardas e IPC de saída.
      `appGroup`/`runningApps` mantêm objetos do espelho por compatibilidade;
      apresentação da barra, callbacks e execução de efeitos continuam em JS.
      O menu Janela da barra agora monta comandos, lista, títulos e desktops
      diretamente no host Rust. Não pede linhas a `barBridge` nem envia uma
      lista de janelas; revisões atualizam o menu aberto.
      O catálogo importado também pertence ao Session e é emprestado pelo menu;
      nomes e classificação builtin não viajam nos fatos da view. Recriar o
      controlador mantém a fonte e revisões atualizam o menu com fatos JS antigos.
      Importação inicial do catálogo continua no SDK.
      A lista de monitores também é emprestada da fonte física observável,
      sem geometria nos fatos JS; conexão/desconexão atualiza o menu aberto e
      comandos enfileirados para monitor ausente são descartados. A execução
      final do movimento e áreas úteis continuam no adaptador. Minimizar, alternar
      maximização, focar e mover/criar desktop também executam por comando
      tipado no Session da barra, sem wrappers wm ou fatos pelo JS. O retorno
      só mantém o espelho de compatibilidade. Arranjos e trazer
      todas à frente escolhem alvos atuais em uma transação nativa. A API
      `windowMenuItems` continua disponível por compatibilidade; não é usada
      pela barra da sessão. Outros menus e serviços seguem pendentes.
      Alternador com integração Rust e capturas Axia/Adwaita em claro/escuro e
      640/1000 px; comandos com quatro cenários gráficos. Detalhes em `STATE-RUST.md`.
- [ ] Desktops, sessão e restauração (`desktops.js`, `windowmemory.js`,
      `sessionrestore.jsx`).
      Indicador de troca de desktop agora lê o modelo Rust diretamente: nome,
      posição e pontos são nativos, assim como a expiração de 800 ms. Retirados
      o store, a assinatura JS de apresentação e o temporizador desse indicador.
      Posição também vem da fonte física de telas por empréstimo, incluindo
      revisões do monitor principal; não há geometria nem assinatura React de
      tela para o indicador na sessão. Trocar/desconectar monitores preserva
      o prazo; fatos antigos não substituem a fonte nativa.
      Avançar/voltar, criar e mostrar, e fechar o desktop ativo também escolhem
      os alvos no proprietário Rust, com uma revisão por comando. Setas físicas
      e criar/fechar desktop no perfil Linux executam antes do Wayland/IME/JS,
      sem pedidos JSON por tecla. Perfil, desktopArrows, RTL, repetições e
      solturas pertencem ao Rust. O indicador também é montado pelo serviço
      da cena na camada 80; o tema não monta componente ou conserva handle.
      Limites de comandos explícitos, gestos e teclas mostram o indicador no
      Rust. SDK conserva metadados dos atalhos e compatibilidade do host isolado.
      Gestos horizontais também decidem no Rust entre trocar desktops e
      alternar janelas, com RTL e limites; não leem o espelho JS da lista.
      Acumulação, limiar de 60 px, eixo dominante, cancelamento e direção dos
      swipes reservados ao sistema agora pertencem ao Session. A rota de touch
      decide sistema/app antes da entrada nativa; o gesto de sistema não passa
      por `__lordGesture`. Horizontais executam no Rust; verticais publicam
      somente intenção reconhecida para as telas JS restantes. Gerações da
      raiz descartam conclusões antigas e o alternador aberto tem prioridade.
      `lastSwipe` mantém somente observação de compatibilidade. Configuração
      do driver, vigilância de dispositivos e ações verticais continuam no SDK.
      Atalhos Linux de Arquivos, Configurações e Monitor (Meta+E, Meta+I e
      Ctrl+Shift+Escape) também são reconhecidos antes de Wayland/IME/JS, com
      perfil nativo, layout, repetições e solturas tratados no Rust. A intenção
      `shellLaunch` é descartada se a raiz foi destruída/substituída antes da
      drenagem. JS mantém metadados e carrega/abre o app solicitado; registro,
      carregamento e montagem geral continuam pendentes.
      Gesto e setas também consultam o locale atual no serviço Rust, sem RTL
      nos pedidos da sessão. A política desktopArrows/flowGrabs lê o perfil
      nativo; espelhos de idioma e configurações não decidem esses caminhos.
      Mover uma janela para desktop existente/novo usa uma transação tipada
      Rust com revalidação de destino/janela/capacidade, sem fatos de geometria.
      Criação e movimento publicam uma revisão; janela fechada não cria desktop
      órfão. Barra e callbacks legados usam esse comando; construção das linhas
      dos menus legados continua no SDK.
      Animação também escolhe janelas e acompanha término no Rust, com
      ligações tipadas de molduras e gerações de nós. Não usa assinatura ou
      callbacks JS na sessão; o compositor restaura o frame final.
      A memória de geometria (`windowmemory.js`) também coleta posições e
      conta instâncias diretamente do modelo Rust, com prazo e deduplicação
      nativos. Mesclagem, limite de 200 apps e persistência leem/escrevem o perfil
      Rust diretamente. A ordem de uso é persistida junto do mapa numa única
      revisão; abertura consulta somente a posição necessária por empréstimo,
      sem lista de posições ou memoryMerge pelo JS. Coleta e cache pertencem ao
      contexto, atendidos pelo loop sem view; WindowMemory e shell:window-memory
      foram retirados. O catálogo é emprestado do controlador, e telas físicas
      vêm de eventos nativos do compositor por fonte observável compartilhada.
      Não há transporte de telas/catálogo na ativação nem assinatura React de
      telas para coleta; alterações da cópia JS não afetam a posição gravada.
      Áreas e opções do tema na restauração ainda vêm do adaptador.
      Restauração também pertence ao serviço Rust do contexto: snapshot por
      assinatura, prazos, plano de abertura, posições, confirmação nativa e
      marcadores de saída. O loop nativo atende seus prazos e assinaturas sem
      montar a confirmação; a view apenas apresenta o estado e recebe entrada.
      Contextos usam um proprietário compartilhado e registro fraco de serviços;
      leitores de janelas não retêm o contexto. Remontar não reinicia o serviço.
      Inicialização, opções e marcadores de recuperação/saída já leem/gravam
      o proprietário de preferências do perfil no Rust, com gravação durável.
      Comandos não enviam settings/revisão e não há efeito JS de save da sessão.
      Consultas/edições das opções também usam esse proprietário, com espelho
      antigo; o host LPK mantém as opções locais. O adaptador ainda abre apps
      e executa a política de navegador. Inicialização, contagem e posições na troca de tema agora
      pertencem a `desktop_session.rs`, atendido pelo loop residente Rust.
      O observador invisível shell:desktops foi retirado. Não dependem do
      indicador montado pelo tema nem de assinatura da lista JS. Contagem, hand-off de tema e movimento reduzido usam o perfil
      Rust; o SDK não envia configurações no start nem reduceMotion nos fatos.
      Patches de persistência JS foram retirados desses serviços. Molduras,
      metadados de geometria do tema, comandos legados e efeitos seguem pendentes.
- [ ] Configurações, idioma e regiões (`settings.js`, `i18n.js`).
      Configurações já têm proprietário observável Rust por perfil, com padrões
      compartilhados, schemas 1–3, patches, substituições e leitores nativos.
      O SDK é um espelho por revisão, publicado pelo serviço do contexto no loop
      nativo, sem view observadora, fatos de apresentação ou polling;
      preserva referências de campos inalterados e descarta snapshots antigos.
      Dados pendentes sobrevivem à recriação do adaptador. Carregamento, prazo
      monotônico de 300 ms e serialização/gravação já pertencem ao modelo;
      o loop nativo atende o prazo sem depender de views. API legada de arquivo
      e primitivas C atômicas/duráveis preservadas. Views da sessão já leem
      preferências por empréstimo; demais consumidores de serviços ainda pendentes.
      Serviços de notificações/alarmes já usam fonte observável nativa de locale:
      preferência salva, LANG dos arquivos do perfil/sistema, fallback inglês e
      revisão dos catálogos, com recargas por eventos do host. Store público já
      espelha essa fonte por revisão; overrides temporários e bootstrap são
      nativos, com idioma/direção aplicados diretamente pela ABI C. O publicador
      do contexto transmite revisões sem polling e sem hosts visuais; updaters usam estado atual e
      respostas antigas são descartadas. Tradução (t/tOptional) e nomes dos apps
      usam o resolvedor compartilhado Rust com o idioma atual, incluindo fallback,
      interpolação e plural sem truncar frações. Formatação de datas/horas/números,
      nomes de meses/dias e enumeração dos idiomas agora consultam o proprietário
      Rust, inclusive com espelho JS antigo. Formatos são resolvidos por revisão;
      lista de idiomas usa metadados limitados e cache invalidado pela recarga.
      Views da sessão também assinam esse proprietário: lang, região, direção,
      separadores e revisão não entram nos fatos JS de NativeBridge. Mudanças
      acordam o host nativo sem polling, com cache de formatos compartilhado por
      perfil. Montagem exige o proprietário validado do contexto; o host LPK
      preserva fatos locais. `settings` e `preferenceRevision` também saíram do
      transporte de NativeBridge; modelos interessados recebem uma referência
      ao perfil durante sync e acordam por assinatura nativa, sem cópia completa
      por view. Relógio retém somente região/12–24 h; Monitor guarda seu bloco;
      Configurações mantém os blocos editáveis e os valores pendentes. Restauração
      também usa essa leitura. Retomar por bootstrap/consumidores de preferências
      dos serviços e por tema/escala ainda calculados em JS. Troca de tema grava
      pela API nativa. A geração das cores, destaques e materiais da Dock
      já pertence a `shell_theme.rs`, usando as primitivas de vidro do compositor.
      O adaptador do tema guarda o resultado entre renderizações; envia somente
      modo, destaque e efeitos e associa o catálogo compartilhado de papéis de
      parede. O portal agora recebe modo, destaque e botões diretamente do serviço
      residente Rust, por leitura do perfil e sem provider/JSON. Revisões sem
      mudança relevante não repetem aplicação; cores não regravam os arquivos
      externos. O efeito syncPortal e a ponte lord.portal.set foram apagados;
      seleção de arquivos do portal e backend D-Bus C preservados. Montagem do
      tema, fatos das views e escala seguem pendentes. A publicação de tokens e
      idioma para LPK já é residente no Rust: projeção do perfil, paleta/estilo
      compartilhados, catálogo compilado emprestado e cache dos campos relevantes.
      Não depende de provider e preserva estado de arranque no broker. Removidos
      publishTokens, publishLocale de privacy.js e lord.broker.publish; catálogo
      do tema também deixou de ser montado no JS. Os apps isolados conservam o
      contrato dos tokens e recebem mudanças mesmo com espelhos JS antigos.
      A aparência do Relógio também vem diretamente de fonte observável Rust por
      perfil, compartilhada com o publicador LPK. O app retém Rc do plano, sem
      copiar a árvore de cores em cada sync. SDK não consulta useTheme nem envia
      theme para essa view; o host ignora fatos antigos. Scale sem consumidores
      saiu do transporte da sessão, preservado no host LPK. A capacidade também
      atende as views de sessão de Notas, Caracteres, Ajuda, Backup, Contatos,
      Calendário, Lembretes, Gravador, Câmera, Scanner, Logs, Fontes e Fotos.
      Notas invalida regiões retidas; Fontes retira rasters de modo anterior.
      Hosts isolados preservam tokens locais pelo contrato JSON/SDK.
      Configurações também recebe Rc da paleta e referências estáticas aos
      catálogos compilados, sem theme/scale nos fatos JS. Controles compartilham
      Rc e a tela de papel de parede combina referências aos metadados pessoais
      e compilados, preservando o catálogo local do host isolado. O navegador de
      Arquivos usa Rc diretamente; seu serviço vincula por referência fraca a
      paleta publicada pelo contexto. Seletores e transferências da sessão não
      enviam cores JS e seguem o proprietário mesmo após o navegador fechar.
      Paleta separada saiu das respostas internas; a moldura de compatibilidade
      ainda contém cores e é recalculada só na mudança de cor. Tema local do
      host isolado preservado. Calculadora, Monitor, Sobre o Axia, Loja, Encerrar
      Forçadamente, Sobre o App e o fallback de Sandbox Probe também leem Rc.
      Monitor empresta cores/fatos separadamente e invalida cache somente para
      referência nova; Monitor e Loja mantêm paletas próprias. Probe isolado e
      fatos locais do LPK preservados. Barra de menus e launcher recebem uma
      variante compartilhada da paleta da shell, independente do estilo Adwaita
      dos apps, sem theme/scale JS. Menus abertos, seleção, busca e viewport de
      rolagem sobrevivem às mudanças; o launcher passa Rc diretamente ao modelo.
      Cabeçalhos por janela também derivam cores e botões da fonte nativa,
      sem tokens/chrome/controls JS; layout da moldura não copia a paleta.
      Hover, foco e título são preservados. Contorno e sombra externos ainda
      pertencem à montagem do tema.
      Banners, alternador e indicador de desktops também recebem Rc da variante
      de shell; material e raio do alternador são calculados em Rust, sem
      theme/scale/surface/radius JS. Trocas preservam seleção/origem, identidade
      e prazos das notificações e vencimento do indicador, sem reabri-lo.
      O indicador de alarmes/temporizador lê menuText da mesma fonte, sem cor
      JS; syncs de aparência preservam a fase da contagem, alinhada à próxima
      mudança do texto. Host isolado conserva a apresentação local.
      Confirmação de restauração também retém a paleta; catálogo é emprestado
      do leitor nativo, sem cópia no serviço nem registry/catalog/theme/scale
      nos fatos da view. Revisões atualizam nomes e a execução lê flags atuais;
      pergunta e prazos sobrevivem às trocas. Geometria segue no adaptador.
      Senhas, demais cenas, subpainéis internos e montagem do tema seguem
      pendentes; esta etapa não conclui a migração de aparência. Montagem JS dos seletores e
      transferências continua pendente na Fase 3.
- [ ] Notificações, relógio e alarmes (`notify.js`, `alarms.js`).
      Lista, histórico limitado, agrupamento, Não Perturbe, entrega, IDs e
      prazos de notificações pertencem ao contexto Rust. A view monta os
      banners diretamente desse proprietário, sem árvore/lista JS e sem
      timer JS. Posição também é escolhida na view: topo/base pelo State nativo,
      lado pelo locale vinculado ao host e limite inferior pelas telas físicas
      emprestadas. SDK não assina placement/locale para posicionar; apenas área
      útil ainda vem do tema. Cliques fora dos banners atravessam a camada.
      Ações revalidam IDs e índices antes dos callbacks; o host
      LPK preserva o comportamento local. Entrega, agrupamento e toque agora
      leem o proprietário de configurações do perfil, com assinatura nativa;
      o registro de apps vistos também é escrito diretamente nesse proprietário.
      Consultas/edições do SDK também usam o proprietário atual, sem preferências
      nos pedidos e sem reaplicar patches em JS; a gravação precede os avisos
      dos controles legados. A identidade de acesso também lê o catálogo
      observável compartilhado do controlador; mudanças invalidam o toque,
      sem source/notificationPolicy nos pedidos. Descoberta/importação de
      metadados, callbacks e stores de compatibilidade ainda usam o adaptador.
      Nome, seleção do ícone e horário de notificações também são resolvidos
      no Rust; timestamp/minuto de entrega são nativos, e a formatação lê o
      perfil mesmo com espelho JS antigo. Contexto/revisão de idioma para esses
      serviços já vêm da fonte nativa, sem esses fatos nos pedidos do SDK.
      O relógio publica invalidações Rust. O serviço do contexto é atendido
      pelo loop nativo e agenda a próxima ocorrência sem view ou setTimeout JS;
      o observador invisível shell:clock foi retirado. Expiração e toque de
      notificações usam esse loop mesmo sem banner, com assinatura das
      preferências e catálogo. A fila do contexto entrega os efeitos e agrupa
      snapshots de notificações sem repetir callbacks;
      o indicador da barra consulta o engine diretamente e atualiza a contagem
      no host, sem store/fatos de relógio ou intervalo JS de apresentação.
      Consultas não invalidam consumidores; remontagens preservam o engine.
      A configuração do engine também lê o perfil nativo; alarmes/cidades são
      gravados diretamente no proprietário, sem transporte de config ou efeitos
      de gravação JS. Uma assinatura nativa reage às mudanças sem depender do
      espelho ou de comandos. A lista pública de alarmes consulta o engine.
      Comandos da sessão também usam o horário nativo, ignorando now antigo;
      consultas sem argumento de temporizador/cronômetro leem o engine sem
      copiar stores JS. Referências de tempo/estado explícitas permanecem nas
      consultas de cálculo, e o contrato local do host isolado é preservado.
      Idioma/região, fatos gerais da janela, callbacks genéricos e consumidores
      dos espelhos continuam pendentes.
      Correção pontual: toque repetido só é armado para banner entregue e
      audível, e é cancelado na retirada, silêncio, recusa ou no prazo de
      um minuto. Após a confirmação de que o Actions foi corrigido e a meta
      foi retomada, avançou o agendamento acima. A repetição do toque agora
      também pertence ao serviço Rust de notificações: prazo monotônico de
      60 segundos, cadência de 2,5 segundos, cancelamento e revalidação de
      pulsos antes do som, sem intervalo ou seleção de banners JS na sessão.
      Templates e ações Parar/Adiar/Repetir agora pertencem ao serviço Rust,
      inclusive no histórico. Repetir consulta a duração atual do engine;
      entrega e pulsos verificam o firewall nativo atual. Catálogos do usuário,
      fallback e revisão de idioma preservados. Callbacks genéricos,
      avisos de compatibilidade e espelhos continuam no adaptador. O serviço Rust agora
      também executa o som diretamente no cliente de áudio nativo: fila tipada,
      validação na drenagem e descarte de tentativas sem conexão, sem efeito
      de som ou chamada de reprodução JS na sessão. Saída física no encerramento.
      Padrões, opções por app, precedência da permissão de pacotes e mesclagem
      de alterações de notificações agora são resolvidos no Rust; entrega e
      toque leem as configurações atuais do perfil. APIs de consulta não invalidam o
      modelo nem drenam efeitos. Controles, metadados e consumidores dos espelhos
      continuam pendentes. A leitura
      de permissões e firewall agora consulta os armazenamentos nativos na
      entrega e nos pulsos, sem fatos calculados pelo JS. Escopos de apps e
      exceções preservados; revogação sem alterar settings cancela o toque.
      A escrita de permissões de notificações, validação do ID e revogação
      após sucesso agora são compartilhadas no Rust pelo SDK e pela entrada
      pública usada por Configurações. O aviso de revisão para controles de
      privacidade permanece no adaptador, com mesclagem após alterações de assinantes.
- [ ] Busca: retirar estado/timers do adaptador `search.js`, manter os provedores
      e substituir ícones descritos por funções JS por recursos serializáveis;
      o host nativo ainda usa placeholder para esses ícones personalizados.
      Worker completion delivery now uses a Rust-owned event descriptor in the
      compositor poll set, replacing the 16 ms JavaScript polling loop. Replies
      are coalesced under the worker queue lock; closing clears obsolete replies
      and the last client removes the descriptor from the poll set. Rust tests
      cover acknowledgement, multiple clients, cancellation and reopening; the
      real-session regression requires zero JS search-poll calls and no idle
      completion packets. Query/preview generations remain authoritative in Rust.
      Validation (2026-11-27): 741 shell tests passed (seven ignored), eight LPK
      contracts, four capture cases and the 160-cycle real-session probe passed.
      The previous adapter required 1,259 JS polls in the diagnostic control;
      the event path required zero. The control also exceeded the old 45 s
      fixture deadline; the larger functional deadline preserves workloads and
      resource budgets. Single-run timings/RSS and limits are in `SPOTLIGHT.md`;
      no physical-performance or causal-gain claim is made.
      Compatibility stores, fact transport, provider scheduling/callbacks, custom
      icons and panel mounting still remain; this does not complete the search migration item.
- Notas: o armazenamento compartilhado publica revisões por `axia-state`;
  cada janela nativa observa e consome sua própria invalidação, acordando o
  host sem esperar o próximo refresh após alterações em outra janela. Leitura
  não publica revisão e alterações consecutivas são agrupadas. Passaram 22 testes
  de Notas e 758 da shell (sete ignorados), incluindo a cena nativa e seu prazo.
  O worker de persistência e as cópias sinalizam conclusão por `eventfd`;
  revisões também acordam o adaptador dos widgets, e o loop Rust agenda somente
  gravações pendentes. Na sessão principal o intervalo JS de 200 ms foi retirado;
  fallback periódico permanece no host isolado ou se `eventfd` falhar. Mudanças
  de tela ainda atualizam a geometria; a montagem e o snapshot dos widgets seguem
  em React/JS. A revisão da lista agora é separada da revisão do conteúdo:
  edições de texto e cor, e alterações de notas ocultas, não enviam nova lista
  nem acordam diretamente o adaptador (a conclusão da gravação ainda o acorda); criação, remoção, fixação e geometria de cartões
  visíveis continuam invalidando-a. Passaram 24 testes de Notas, 758 da shell
  (sete ignorados) e a geração dos bundles. O teste Rust cobre carga, sinalização, prazo e gravação
  real sem sondagem ociosa. O compositor CPU foi reconstruído em Fedora 44 e
  um teste headless real, integrado ao CI, verificou carga, criação e remoção do
  widget, entrega do sinal, edição sem republicar a lista, ausência do intervalo
  de 200 ms e estabilidade por 500 ms após concluir as gravações. A captura é de um cenário claro em 1000 px;
  hardware gráfico e medição de despertares permanecem pendentes.
- [ ] Correio, calendário e contatos (`mail.js`, `calendar.js`, `contacts.js`).
      A fila de respostas e eventos do helper na sessão agora aciona um
      `eventfd` de propriedade Rust no poll do compositor. O adaptador JS drena
      a fila quando acordado, sem os intervalos de 12 ms e 500 ms; respostas,
      erros e assinaturas anteriores à primeira entrega permanecem suportados.
      O broker dos aplicativos isolados usa descritor separado, e hosts sem a
      capacidade continuam com o fallback anterior. Dois testes Rust exercitam concorrência
      e rearme; integração headless com `axia-maild` real cobriu 43 pedidos,
      eventos, erro, assinante tardio, ociosidade e nova resposta após repouso.
      A montagem dos fragmentos e a fila local dos quatro apps isolados agora
      pertencem ao Rust; o loop do app entrega lotes completos mesmo quando
      chegaram durante uma chamada síncrona. Sem os timers de 12 ms e 500 ms,
      os quatro processos reais passaram com `axia-maild`, incluindo restrições
      por app, isolamento de respostas, evento e assinante tardio. Testes Rust
      cobrem limites, lotes parciais, UTF-8 fragmentado e rearme; hosts antigos
      conservam o fallback, também simulado. As filas da sessão e do broker,
      proprietários, rotas, IDs e pedidos pendentes agora pertencem ao Rust;
      respostas tardias são descartadas mesmo após reutilização de proprietário.
      A entrega e a limpeza de imagens compartilham a proteção do fechamento.
      Seis testes Rust cobrem isolamento, concorrência, filtros, limites, crash e
      reutilização; os testes com helper real passaram para sessão e quatro apps.
      A validação do JSON recebido, o filtro de eventos PIM e a montagem das
      respostas também pertencem ao Rust. As filas mantêm eventos com tipo e
      dados validados, compartilhando broadcasts; JSON só é montado ao drenar
      a interface de compatibilidade. A política do conector (servidores de
      contas, concessões temporárias de imagens e checagem de endereços IPv4,
      IPv6 e encapsulados) e seus testes agora são Rust. O agendamento de
      alarmes PIM, lista, adiamentos, deduplicação e prazos também pertencem ao
      Rust; um timerfd CLOCK_BOOTTIME integrado ao poll substitui o timer JS
      durante operação normal, com fallback se o descritor falhar. A confirmação
      dos alarmes também é mesclada e gravada pelo perfil Rust, sem depender do
      espelho de settings ou aceitar dados antigos do adaptador; configurações
      não relacionadas são preservadas. Testes Rust cobrem perfis, inicialização,
      deduplicação e gravação pendente; a sessão headless com o helper real
      verificou gravação em disco, sincronização do espelho, ausência de escrita
      JS e repetição com espelho antigo, além do adiamento e fallback do timer.
      O adaptador ainda consulta o helper e apresenta notificações. Modelos e
      demais transportes ainda precisam migrar; este item permanece aberto.
- [ ] Rede, discos e hardware: modelos e vigilância (`netmodel.js`,
      `hardware.jsx`; a vigilância de discos já é residente em Rust).
      **Avanço parcial:** o indicador de tráfego tem amostragem de `/proc/net/dev`,
      cálculo de taxas, histórico limitado a 300 amostras e valores da barra em
      Rust. Um worker dorme quando o indicador está oculto e sinaliza a sessão
      quando a barra muda ou o painel precisa de atualizações; os dois intervalos
      de um segundo do indicador deixam de existir no caminho nativo. O tema ainda
      mantém um espelho de apresentação e o fallback JS para hosts antigos.
      Testes Rust cobriram contadores, histórico e reinício; sessão headless cobriu
      ativação, sinalização com painel solicitado, parada e rearme, além do fallback
      simulado. Não foi medida redução de consumo em hardware físico. Os demais
      modelos e a interface do painel continuam pendentes. As regras de busca,
      endereços CIDR, filtros, agrupamento e normalização da lista de rede do
      Monitor agora estão em Rust. A API compartilhada funciona também em apps
      isolados e preserva referências aos fluxos e os callbacks de regras e
      países; ordenação por locale, descritores e operações pequenas continuam
      no adaptador JS. A suíte Node anterior foi substituída por testes Rust
      com 65 casos derivados da suíte de 43 verificações da referência;
      regressões adicionais cobrem IPv6 mapeado e espaços Unicode. Uma sessão
      headless e um app isolado real verificam a ponte, callbacks e referências.
- [ ] Sugestões, atualizações e `smart.js`, conforme o inventário da Fase 0
      (parte está indisponível no Fedora). O motor de sugestões de hardware
      agora pertence ao Rust: condições, pacotes, dispositivos USB, firmware,
      prioridades, dispensas e novidades. O adaptador coleta fatos da API de
      pacotes e verifica planos; a persistência, varredura e notificações ainda
      usam a camada existente. O módulo e os testes JavaScript de regras foram
      removidos. Testes Rust verificam 59 casos capturados da implementação
      anterior, integridade dos dados, traduções e ABI; a sessão headless usa
      fatos e pacotes simulados para conferir planos, dispensa e novidades.
      O backend de pacotes Debian e hardware real não foram validados no Fedora;
      hosts sem a nova capacidade não oferecem essas sugestões.
- Perfis de atalhos: as combinações explícitas macOS e Linux pertencem ao Rust,
  acessíveis pelo serviço puro do launcher na sessão e em apps isolados. O SDK
  conserva callbacks e identidade das entradas sem sobrescrita, e consulta as
  tabelas uma vez por contexto. O dispatcher, registro e execução dos atalhos
  continuam em JS; esta entrega não conclui a migração dos atalhos ou da fase.
  O teste Node anterior foi substituído por teste de política Rust e integração
  headless Rust da sessão e de um app isolado, incluindo a política de vidro.
  Validação: 1.026 testes da shell, integração headless dos perfis, nove testes
  de compatibilidade LPK e integração dos comandos de janela; build com GPU=0.
- O Alt+F4 do perfil Linux também é reconhecido no controlador de entrada Rust,
  que seleciona a janela pelo foco nativo e conserva posse da tecla até a
  liberação. O efeito de fechar ainda passa pelo adaptador de janelas para
  respeitar guardas de documentos e o fechamento de clientes externos.
  A suíte da shell passou com 1.027 testes e a integração headless verificou
  perfil defasado, repetição e guarda recusando e aceitando o fechamento.
- No perfil Linux, Super+setas do tema padrão agora é reconhecido pelo
  controlador Rust, que seleciona a janela focada e executa o encaixe no
  modelo sem enviar cada tecla ao dispatcher JS. Área útil e tamanhos mínimos
  ainda são sincronizados pelo adaptador quando mudam e interpretados uma vez;
  Snap Assist continua
  sendo aberto pelo adaptador após o modelo atualizar o espelho. Temas que
  não habilitam esse caminho preservam o dispatcher anterior. O teste Rust
  cobre repetição, mudança de área e limites, e a integração headless cobre
  área personalizada, Snap Assist, perfil defasado e fallback do tema.
  Passaram 1.029 testes da shell, nove contratos LPK e integrações de atalhos,
  Overview e comandos de janela; build GPU=0. Outros atalhos e o Snap Assist
  continuam pendentes.
- [ ] Timers JS de 2 s ou menos (`netstatus`, `useStats`, `system.js`,
      outros adaptadores restantes): trocar por eventos empurrados do Rust.
      Impressão e scanner também entregam conclusões por `eventfd` do worker Rust;
      a fila conserva valores estruturados até a fronteira de compatibilidade.
      O adaptador da sessão não usa mais o intervalo de 50 ms; hosts antigos o
      mantêm. Testes Rust cobrem conclusões anteriores à inicialização, rearme,
      concorrência, impressora e scanner simulados; o fluxo de sessão headless
      exercita o worker real e uma simulação do fallback. Modelos da interface,
      transporte JSON na fronteira e validação em dispositivos físicos permanecem.
      Documentos e PDFs agora armazenam eventos de conclusão, progresso, imagem,
      blob e falha numa fila Rust, com sinalização nativa para a sessão; o timer
      de 8 ms fica apenas no fallback de hosts antigos. Testes Rust cobrem a fila,
      concorrência e ABI; o fluxo headless usa `axia-doc` real e também simula o
      fallback. O gerenciador dos processos auxiliares e a fronteira JSON ainda
      precisam migrar; esta etapa não conclui o serviço de documentos.
      O cofre da sessão sinaliza sua fila por um descritor Rust, eliminando os
      intervalos JS de 8 ms e 600 ms no caminho nativo. O sinal não contém dados;
      buffers sensíveis continuam na fila C e são apagados como antes. Respostas
      privadas do broker seguem em fila separada. O loop Rust do processo isolado
      de Senhas também observa o socket dedicado, sem timers JS de 8 ms e 600 ms;
      hosts antigos mantêm o fallback. Testes Rust cobrem concorrência, rearme e
      fechamento do canal; integração headless usa `axia-vault`, um cliente `.lpk`
      e um processo Senhas reais com dados fictícios, além de fallback simulado.
      O transporte, o estado e o processo auxiliar do cofre continuam pendentes.
      Os casos de temperatura, gama, horários solares, transição noturna e
    coordenadas passaram do teste C de hardware para testes Rust da ABI em
    `axia-codecs`; `make test` e `test-platform` executam `test-night`; com
    `SKIP_RUST_TESTS=1` (o `%check` do RPM) ele fica a cargo do CI de desktop. A transação de modo de tela,
    incluindo prazo monotônico e reversão, roda no serviço residente Rust; a
    confirmação é montada na cena nativa; a transação sobrevive à troca do
    controlador e solicita reversão no encerramento antes de liberar o DRM. O
    agendamento de Luz Noturna também é residente em Rust. A consulta solar e
    a leitura limitada das tabelas de fusos agora são compartilhadas em Rust
    pelo agendador e pela ABI do compositor; os espelhos do SDK e a aplicação
    de temperatura por ABI C ainda permanecem. A decisão dos alertas de
    temperatura dos discos, incluindo histerese, intervalo entre avisos e
    agendamento da coleta no worker do Monitor e criação das notificações,
    está em Rust. A abertura da janela usa o executor de efeitos existente;
    a vigilância SMART também agenda, lê pelo UDisks e avalia resultados em Rust,
    sem o adaptador JS periódico. Uma ponte ainda publica resumos para o SDK;
    a tela SMART completa e os comandos administrativos seguem pendentes.
      Feito: a lixeira da Dock (stat a cada 2 s no JS) virou o serviço residente
      `session_trash.rs`, que publica `trashState` só quando muda; o intervalo JS
      saiu e a Dock só lê o estado. Três testes do serviço, um de `trash::any` e
      873 da shell passaram. Restam `system.js` e outros adaptadores.

**Saída:** nenhum estado de janelas atravessa JSON; os serviços têm só um
adaptador fino para os `.lpk`; os despertares ociosos caem na tabela da Fase 0.

## Fase 3: o resto da interface da shell

Antes, completar os widgets de `native_view/`. Lacunas conhecidas:

- [ ] Composição do IME nos campos e editores nativos.
      **Avanço parcial:** os campos `input` do host nativo têm composição
      própria, candidatos, confirmação e descarte ao perder foco. Dicionários
      são compartilhados com o motor da sessão; campos seguros não entram no
      IME. Editor e Notas agora recebem a composição por um contrato tipado
      entre o host e o app, sem os serviços JS `inputMethod.context` e
      `inputMethod.state`; Correio isolado mantém o adaptador próprio. A caixa
      permanece aberta para outros editores, destaque de segmentos e validação
      física. Em Fedora 44 passaram 749
      testes da shell (sete ignorados), testes adicionais de posicionamento e
      alteração externa do valor, build GPU=1 e quatro cenários headless com
      coreano, japonês e chinês; oito cenários adicionais cobrem Editor e Notas.
      O render headless usa CPU. Capturas em `build/validation/native-ime-final2`
      e `build/validation/native-editor-ime-final`; detalhes em `NATIVE-SHELL.md`.
- [ ] Arrastar e soltar entre views.
- [ ] Navegação por teclado e anel de foco.
- [ ] Listas virtualizadas.
- [ ] Acessibilidade e leitura por tecnologias assistivas (avaliar o que a
      sessão oferece hoje).

Fatias de interface (cada uma completa, com seus chamadores):

- [ ] Moldura de janela (`windowshell.jsx`, `Window.jsx`).
      Primeira fase feita: borda, raio, sombra e fundo da moldura do tema são
      pintados pela sessão (`window_frame.rs`) no nó que `bindFx` já entrega,
      a partir do estado da janela e da paleta; o `Window.jsx` só informa o
      plano (`frame={{ own, transparent }}`) e o estilo antigo ficou como
      reserva para o app host e para temas de terceiros. No quadro nativo, a
      sessão também controla a visibilidade conforme desktop, minimização e
      posição no Overview; o tema informa apenas a animação de saída. Hosts
      antigos e temas sem plano de moldura conservam o cálculo anterior. Capturas das duas
      aparências e dos dois modos idênticas byte a byte antes e depois
      (`window_frame_runtime`). As oito áreas de redimensionamento são nós
      residentes da sessão Rust, com cursores e ordem de pressão preservados;
      a sessão também foca a janela e prepara os limites e as janelas ligadas
      para o redimensionamento e inicia o arraste pelo controlador Rust. A
      sessão valida os vínculos e revisões após publicar o foco, conclui o
      arraste nativo e aplica as janelas ligadas; o adaptador recebe a
      atualização do modelo. O movimento da barra de título também prepara,
      valida, inicia e conclui o arraste na sessão. A prévia de encaixe do tema
      padrão é um nó nativo abaixo da janela, com a geometria e aparência do
      tema. Quando o controlador principal não inicia, a barra nativa também
      acompanha o ponteiro; os ouvintes JS da reserva são instalados somente
      quando necessários, inclusive na perda dos dados sincronizados. O caminho
      antigo fica para vínculos ou hosts incompatíveis. Hosts
      anteriores, vínculos desatualizados ou dados indisponíveis usam a reserva. O plano
      identifica a revisão das janelas e dos dados do tema para descartar
      alterações que aconteçam enquanto o foco é publicado. Hosts
      antigos e temas sem quadro nativo mantêm as áreas React. A sessão também
      controla a passagem do ponteiro pelas janelas no Overview, restaurando o
      nó ao desvinculá-lo; hosts anteriores mantêm o estilo React. A posição,
      o tamanho e as margens da moldura nativa são calculados pela sessão a
      partir das janelas e das áreas úteis sincronizadas; temas com posições
      internas próprias e hosts antigos mantêm a geometria React.
      Pendentes: retirar esse adaptador, a coordenação restante do Overview e o
      `WindowShell`.
      Antes das próximas fases, o comportamento atual está travado por testes de
      execução que pressionam o ponteiro na cena real: `window_grips_runtime` (as 8
      áreas pedem a aresta certa, o miolo e a janela maximizada não pedem nada) e
      `overview_runtime` (grade, clique, setas/Enter, Esc e arrastar para um desktop novo).
- [ ] Overview e alternador de apps (`overview.jsx`, `appswitcher.jsx`).
      **Chrome do Overview feito (2026-12-09):** a faixa de desktops (miniaturas, papel de parede,
      remover, adicionar), o título de cada janela com o botão de fechar, o contorno da janela sob o
      ponteiro ou as teclas e o que é arrastado são a view nativa `native_view/overview.rs`
      (`shell:overview`), sobre a tela inteira; ela recebe o ponteiro e executa no proprietário Rust
      seleção de janela, arraste para desktop, troca, criação e remoção de desktops e fechamento do
      Overview comum. No Snap Assist, a escolha, o avanço para a próxima região e o cancelamento
      também são executados pelo serviço Rust. O fechamento de janelas com guardas ainda usa efeitos para o JS.
      Saíram do `overview.jsx`
      `Labels`, `Card`, `Strip`, `Ghost`, a cobertura de cada janela e os ouvintes de ponteiro. 14 testes da
      view e `overview_runtime.rs` (que já travava o comportamento antes). Restam partes da apresentação
      e o espelho de compatibilidade; o cálculo, o fundo, o serviço e as teclas avançaram abaixo.
      **Cálculo feito:** a lista de janelas, a grade e a faixa de desktops vêm da sessão
      (`overview_model.rs`, pedido `overview` do `windowList`): filtra painéis do tema, tela cheia,
      picture-in-picture e outros desktops (e, por app, a identidade do lançador), desenha a janela
      maximizada no tamanho da área útil do monitor dela, e posiciona a grade sob a faixa. Lê o estado
      das janelas, o catálogo, os monitores, as preferências do Dock e o sentido de leitura da própria
      sessão; o `compute` do JS virou só a tradução do resultado. 7 testes novos. A área útil agora é
      sempre a da política Rust (no teste de execução o Overview deixou de seguir o `workArea` fixo do
      `configureWindows`, e a captura mudou de acordo).
      **Transformação das janelas feita:** no tema padrão, o serviço Rust grava diretamente no modelo
      as transformações do Overview e do Snap Assist, inclusive para janelas maximizadas. Temas que
      não sincronizam sua área útil conservam `setOverviewPlaces` no JS como compatibilidade.
      O serviço Rust também limpa as posições ao fechar o Snap Assist ou perder
      sua janela de origem, sem apagar o layout de um Overview comum mais novo;
      `overviewClose` limpa o layout do próprio Overview. A sessão pinta a transformação no nó da
      janela (`window_frame.rs`). As capturas do Overview ficaram idênticas byte a byte, e o
      `overview_runtime` agora confere que, depois de abrir e fechar o Overview, as janelas voltam
      exatamente como estavam.
      **Abrir e fechar feito:** quem diz se o Overview está aberto é a sessão (operações `overviewOpen` e
      `overviewClose` do modelo de janelas, que já respondem com o que ele mostra). Quando as janelas, os
      desktops ou os monitores mudam, ela recalcula e avisa o JS (efeito `overviewState`, só quando algo
      mudou); o `overview.jsx` deixou de assinar a lista de janelas, o desktop ativo e a lista de desktops
      para o Overview comum. Os comandos públicos do SDK para abrir, fechar,
      alternar e mostrar o aplicativo em foco também delegam a decisão à sessão;
      ela usa o foco e o estado atuais e publica os efeitos para o espelho JS.
      Hosts antigos mantêm os comandos anteriores. O Snap Assist calcula agora a próxima zona, os
      candidatos e a grade a partir do modelo de janelas Rust; a interface JS
      recebe IDs e posições e monta os componentes. O serviço residente Rust
      acompanha a abertura, as revisões das janelas e mudanças de área útil,
      enviando atualizações somente quando o resultado muda; o JS mantém um espelho
      para a apresentação. O atalho físico de encaixe abre o assistente diretamente
      na sessão, respeitando tela cheia e a opção do tema. Encaixes solicitados pelo
      SDK, o atalho de compatibilidade e o fim do arraste também pedem à sessão que
      abra o assistente, preservando o monitor e o layout escolhido. Hosts antigos,
      apps isolados e temas com gancho próprio conservam o adaptador.
      A sessão ativa o estado
      de Overview ao abrir o assistente e o encerra automaticamente quando a origem
      ou os candidatos desaparecem, ou quando outro comando fecha o Overview.
      Cada escolha recebe um novo token, impedindo que eventos de uma região anterior
      alterem a seguinte. A confirmação
      revalida a zona e a janela no modelo Rust e
      executa encaixe, desminimização e foco em uma transação; opções desatualizadas
      não alteram janelas. As áreas úteis e os metadados do tema continuam
      atravessando a ponte, e a apresentação ainda depende do adaptador JS.
      Testes Rust cobrem até 12 candidatos, zonas ocupadas, várias telas e
      layouts escolhidos. A integração headless escolhe uma janela e consulta
      outra que ainda não existe no espelho JS; roda no CI GPU=1. Passaram
      1.040 testes da shell, nove contratos LPK e as integrações de Overview,
      atalhos e comandos de janela; build GPU=0. O caminho anterior do Overview
      comum já produziu capturas idênticas. A integração verifica que a escolha
      não chama os wrappers JS de encaixe e foco; teste de modelo cobre uma
      janela minimizada, revisão única e seleção que ficou desatualizada. A
      integração também cobre atualização por mudança de geometria sem nova
      consulta JS e a sequência de múltiplas zonas até fechar o assistente.
      Durante a abertura e a atualização do Snap Assist, a integração verifica
      que nenhuma operação JS `setPlaces` é enviada; testes Rust conferem também
      a origem das transformações para janelas maximizadas. O encerramento foi
      testado por Escape, perda da janela de origem, token antigo e troca para
      outro Overview, sem pedir ao JS para limpar as transformações do assistente.
      A integração verifica abertura e encerramento automático sem chamadas JS
      `setOverview` ou `overviewClose`; testes Rust cobrem fechamento externo e
      transferência para um Overview comum sem perder sua disposição.
      O cancelamento explícito também encerra o assistente e o estado de Overview
      em uma única solicitação à sessão, sem `overviewClose` no JS; tokens antigos
      e um Overview comum mais recente não são afetados.
      O teste do atalho físico confere abertura sem pedido JS `snapAssistOpen` e a
      opção de desativar o assistente; testes Rust cobrem seleção do monitor,
      tela cheia e descarte da abertura quando sua geração já foi encerrada.
      Testes Rust cobrem os três comandos do SDK e o retorno para hosts isolados;
      a integração confere abertura e atalho do SDK sem pedido `snapAssistOpen`.
      A integração também cobre o Overview comum sem `setPlaces`, o fallback de
      temas externos e o retorno visual após fechar; teste Rust cobre mudança da
      área útil durante o Overview e verifica que o serviço volta a ficar ocioso.
      As miniaturas da faixa de desktops são calculadas na sessão a partir das
      janelas atuais e das áreas úteis de cada monitor, inclusive para janelas em
      outros desktops e maximizadas. Mudanças nessas janelas atualizam a faixa;
      temas sem fatos nativos mantêm o cálculo de compatibilidade no JavaScript.
      A sessão também resolve os ícones das miniaturas a partir do catálogo,
      observando suas mudanças sem polling, inclusive para pacotes e aplicativos
      Linux; uma integração verifica a troca com o Overview aberto. Os títulos,
      ícones e posições das janelas principais também vêm do modelo Rust, tanto
      no Overview comum quanto no Snap Assist; o JavaScript mantém o fallback
      para metadados ausentes e hosts antigos. Testes cobrem atualização de título
      e ícone, janelas inicialmente ausentes do espelho JS e compatibilidade de
      metadados. Quando o host anuncia suporte e os dados estão completos, a view
      vinculada à sessão monta as janelas e a faixa diretamente da projeção Rust;
      a view também monta os rótulos traduzidos e escolhe o wallpaper do tema
      padrão diretamente das preferências e do catálogo nativos. O JavaScript
      informa os dados específicos do tema; temas com catálogo próprio ainda
      fornecem seu wallpaper. A view assina diretamente a projeção da sessão e
      atualiza títulos, ícones, seleção e geometria sem uma revisão enviada pelo
      React; o caminho anterior permanece disponível para hosts sem assinatura.
      Com dados nativos completos e o catálogo padrão, a sessão também monta e
      remove o chrome na camada de overlay; o componente do tema só registra a
      integração e continua apresentando o fallback para metadados incompletos,
      catálogos próprios e hosts antigos. A view usa proprietário fraco e os
      pedidos de fechar janela continuam atravessando as guardas existentes.
      O fundo sob as janelas, incluindo área, escurecimento, mensagem de desktop
      vazio e fechamento normal ou do Snap Assist, é uma view Rust que assina a
      mesma projeção. O tema registra uma âncora para preservar a ordem de camadas;
      a sessão monta e remove a view conforme o Overview abre e fecha, sem manter
      a sessão viva após seu encerramento. A troca de raiz, a destruição de nós e
      pedidos antigos de desvinculação são protegidos por geração. Hosts antigos
      conservam a montagem anterior e o fundo React de compatibilidade.
      A prévia de uma superfície minimizada é montada e desenhada em Rust pelo
      quadro da janela, usando título, ícone, escala e estado da sessão. Temas próprios, ícones
      React sem equivalente nativo, cores próprias e escalas fora do limite da
      view mantêm o componente anterior. A integração usa uma superfície
      simulada, compara as duas apresentações em claro e escuro e verifica a
      atualização do título e a troca de tema. Hosts antigos conservam a
      montagem anterior. Falta teste físico.
      Hosts antigos e temas sem dados completos continuam usando o formato anterior.
      A montagem e a negociação de compatibilidade são verificadas nos testes;
      a integração verifica troca de idioma com a view aberta, catálogo próprio e
      mudança de título sem novos fatos JS. Testes Rust cobrem seleção entre
      desktops vazios, alterações equivalentes e o encerramento da projeção.
      Passaram 1.069 testes da shell (11 ignorados), incluindo o fechamento com
      guarda, as integrações de Overview,
      atalhos e gestos e o build GPU=0. As novas capturas clara e escura também
      são idênticas byte a byte às da entrega anterior.
      As capturas headless antes e
      depois ficaram idênticas byte a byte nos temas claro e escuro; testes também
      cobrem alterações de área útil e da classificação dos aplicativos do tema.
      A view vinculada à sessão executa as ações comuns sem wrappers JS; a escolha
      fecha o Overview e foca em uma revisão, e ignora janelas desatualizadas.
      Passaram 1.038 testes da shell e as integrações headless verificaram clique,
      teclado e arraste sem os wrappers de foco ou movimentação; build GPU=0.
      A seleção e o Escape no Snap Assist também passam diretamente pela view e
      pelo serviço nativos. Testes verificam avanço, conclusão e rejeição de
      token antigo; a integração injeta um evento atrasado entre duas regiões e
      verifica que não há pedido JS de escolha ou de fechamento nesses caminhos.
      No perfil tipo macOS, os atalhos físicos Ctrl+↑ e Ctrl+↓ abrem ou fecham
      o Overview diretamente na sessão, inclusive a visão do aplicativo em foco.
      A preferência `desktopArrows`, tela cheia, Snap Assist e temas sem a view
      nativa continuam respeitados; o adaptador de teclas permanece para hosts
      antigos e temas que não habilitam essa integração.
      O tema padrão também delega à sessão a abertura por gesto de quatro dedos
      para cima e o fechamento pelo gesto para baixo. O JavaScript ainda recebe o
      gesto para controlar o lançador; registros personalizados de gestos e hosts
      antigos preservam suas próprias ações. O encerramento do registro desativa
      a delegação nativa.
      **Teclas feitas:** a view nativa do Overview recebe as teclas (setas e Tab movem o contorno, Enter
      escolhe a janela contornada, Escape fecha); o `overview.jsx` deixou de ouvir `keydown` e de guardar o
      `hoverStore`, e o efeito `hover` deixou de existir.
      Alternador nativo implementado, sem a antiga faixa React; abertura,
      atalhos e aplicação do foco ainda têm adaptador JS. Overview e a retirada
      desses adaptadores permanecem pendentes; esta caixa não está concluída.
- [ ] Central de Controle e bandeja (`ControlCenter.jsx`, `tray.jsx`).
      **Central de Controle feita (2026-12-09):** `ControlCenter.jsx` foi removido. O painel
      (modo escuro, transparência, brilho, som, "tocando agora", cor de destaque,
      Ajustes e Sair) é a view de cena `native_view/control_center.rs`, montada pela
      sessão abaixo da barra (`shell_scene.rs`, camada 50). Som pelo cliente de áudio
      da sessão, brilho por `brightness::request`, ajustes pelo perfil; Esc, clique fora,
      troca de monitor e troca de raiz fecham o painel. O JS ficou com `sdk/controlcenter.js`:
      o botão da barra pede abrir/fechar, o estado volta como efeito `controlCenter`, a
      entrada de `nowPlaying` é repassada ao painel e as teclas de mídia, Ajustes e Sair
      voltam como efeitos. 13 testes novos (11 da view, 2 da cena) e o teste de execução
      `control_center_runtime.rs`. `BrightnessControl` e `NowPlayingTile` seguem
      exportados só para os `.lpk`; o tema não os usa mais.
      **Painel de rede feito (2026-12-09):** o popover do ícone de rede (`NetworkPopover`) é a view
      de cena `native_view/network_panel.rs`, montada pela sessão sob o ícone no mesmo slot da Central
      de Controle (um painel da barra por vez; `sdk/controlcenter.js` guarda qual em `barPanel`).
      A lógica continua em `network.rs`; `panel_nodes.rs` converte a árvore que ele descreve
      para os nós do host nativo, sem o `PanelWidget` e sem o temporizador de 500 ms do JS. Com o
      painel aberto, o teclado é da shell (campo de senha). 8 testes novos (4 da view, 3 do
      conversor, 1 da cena) e o teste de execução `network_panel_runtime.rs`. Faltam a bandeja
      (`tray.jsx`), o ícone de rede da barra e `netstatus.jsx`.
      **Bandeja e ícones da barra feitos (2026-12-09):** o painel da bandeja é a view de cena
      `native_view/tray_panel.rs` (mesmo slot dos outros painéis; ícones, nomes completos e
      menus dos aplicativos, com o clique-direito e a linha de menu testados num host real). O botão
      da bandeja e o ícone de rede da barra são nós de `native_view/tree.rs` (`trayButton`,
      `networkIcon`, `"when": "tray"`) que o Rust preenche e revisa a cada segundo, sem
      temporizador JS. `tray.jsx`, `network.jsx` e `panelwidgets.js` foram removidos. As ações do host
      agora levam o resto do vetor em `rest`. Falta `netstatus.jsx`.
- [ ] Diálogos de energia, confirmação e `powerbox` (`power.jsx`,
      `powerbox.jsx`).
      **Energia feita (2026-11-30):** a cena residente Rust possui montagem,
      contagem, estados, teclado, textos, animação e salvamento/retomada da sessão.
      `power.jsx` importa catálogo e transporta o pedido/resposta do host.
      Saíram as linhas sobre outros usuários e administrador, que nunca apareciam no Fedora (a lista era sempre vazia). Faltam confirmação e
      `powerbox`.
      A fila do Powerbox, a ordem dos pedidos, o cancelamento pelo portal e a
      rejeição de respostas atrasadas agora pertencem ao Rust. A preparação dos
      filtros, validação de caminhos e entrega da resposta ao broker ou portal
      também são chamadas diretamente do Rust. A moldura, o fundo e a geometria
      modal do seletor são montados em Rust. A cena da sessão agora acompanha a
      fila e monta a view na camada do sistema, sem o componente React; troca de
      raiz remonta o mesmo pedido e o foco é retomado ao fechar.
      O registro de pedidos D-Bus do seletor também está em Rust, incluindo
      propriedade por aplicativo, limites e substituições. O transporte C
      envia respostas e encaminha abertura/fechamento diretamente ao Rust, sem
      chamar funções JavaScript; o aviso para remontar a view segue temporário.
      Os pedidos do broker de aplicativos isolados e da câmera também entram
      diretamente na mesma fila Rust, sem o evento JavaScript `__lordBrokerPick`.
      O modo de abertura/salvamento e o nome sugerido do broker são preparados
      na fila Rust, assim como os parâmetros dos pedidos do portal. O título dos
      aplicativos isolados também é preparado em Rust, com o catálogo e idioma
      da sessão; títulos fornecidos pelo portal são preservados.
      A interpretação e entrega das respostas de escolha, cancelamento e
      fechamento ocorrem diretamente entre o host do seletor e a fila Rust,
      incluindo seleção múltipla e descarte de respostas antigas. Montagens
      isoladas não podem tomar posse da fila; o callback JS permanece como
      compatibilidade para montagens que não pertencem à sessão.
      Uma recusa da fila encerra o pedido imediatamente. A compatibilidade do
      seletor ainda existe no SDK, e um adaptador JS executa efeitos do Arquivos
      ainda não migrados. A listagem, extração, criação,
      abertura e prévia de itens de compactados das views da sessão já usam o
      helper confinado diretamente em Rust, com uma sessão por pedido. Criações
      e extrações continuam ao fechar a view; o resultado é descartado ao terminar.
      As miniaturas de vídeo também são solicitadas e acompanhadas em Rust; o
      transporte de mídia ainda é C e notifica diretamente a view ao terminar.
      A reprodução de prévias de áudio e vídeo também é iniciada em Rust,
      com os recursos de reprodução liberados ao fechar a prévia ou a view.
      Endereços de rede abertos pelo Arquivos são enviados diretamente ao
      lançador Rust, que valida o esquema e a associação do aplicativo.
      A escolha explícita de um aplicativo Linux ou de um padrão definido pelo
      usuário/sistema também usa esse lançador, incluindo padrões da categoria;
      a escolha de apps declarados ou nativos consulta o catálogo compartilhado
      da sessão em Rust. A criação da janela do app nativo ainda passa pelo
      gerenciador em JS; a publicação do catálogo também usa uma ponte temporária.
      Aplicativos Linux da pasta de apps são iniciados diretamente em Rust;
      recusas acionáveis geram uma notificação nativa da sessão.
      O início do arraste de arquivos das views da sessão também usa o protocolo
      Rust diretamente, com cancelamento vinculado à vida da view; apps isolados
      continuam usando a ponte de compatibilidade.
      Nos seletores e na janela principal da sessão, montagem e ejeção de volumes já são iniciadas e
      acompanhadas em Rust; o estado da operação retorna à view com os discos
      atualizados. Montagens isoladas ainda utilizam a ponte JS. Operações em andamento conservam seu limite de concorrência ao
      fechar o seletor e descartam o resultado após terminar. Enquanto uma
      operação está ativa, o worker sinaliza sua conclusão por `eventfd` e o
      compositor acorda a view correspondente; uma consulta a cada 80 ms só é
      usada como contingência se a criação do descritor falhar. O Arquivos
      conserva sua própria atualização periódica independente para listagens.
      O teste de restrições do broker passou (59/59); no Fedora 44 passaram os
      nove testes Rust da fila e 817 testes da shell (nove ignorados); a suíte
      do Arquivos passou com 132 testes e três ignorados. Um teste nativo usa
      um volume simulado e confirma navegação sem efeito de montagem no JS.
      O compositor CPU compilou e a integração headless abriu e salvou pelo
      portal com `zenity`, sem encaminhar as escolhas por JavaScript; o seletor compartilhado também passou em oito
      cenários de aparência, tema e tamanho.
      A janela principal também usa esse executor: testes Rust simulam montagem,
      navegação e ejeção nas duas views e verificam a compatibilidade das montagens
      legadas. A regressão headless usa um dispositivo inexistente, verifica a
      exibição do erro e exige zero chamadas JavaScript de volume; não testa
      montagem ou ejeção de dispositivos físicos.
      A ação de copiar o caminho selecionado também escreve diretamente na área
      de transferência Rust da sessão, com origem e marcação de privacidade
      equivalentes às da shell; montagens legadas continuam enviando o efeito ao
      adaptador. Os demais efeitos do Arquivos ainda precisam migrar.
      O host das views da sessão também copia e cola campos e efeitos de apps
      diretamente na área de transferência Rust, sem a ponte JS; aplicativos
      isolados mantêm o broker e suas permissões. A fila preserva a ordem e
      limita sequências recursivas. Testes cobrem seleção, senha, ordenação e
      isolamento; o portal real valida copiar e colar no campo de salvamento,
      e quatro cenários do Editor verificam o caminho de seu editor nativo.
      A espera pela descoberta de rede da sessão agora pertence ao host Rust:
      resultado em cache é imediato, conclusão acorda por `eventfd` e o prazo
      continua limitado a 30 segundos. Se o descritor falhar, há consulta a cada
      500 ms enquanto a busca estiver ativa. A descoberta ainda usa o backend C,
      e montagens legadas conservam o adaptador JS. Testes Rust cobrem múltiplas
      views, gerações antigas, prazo, contingência e entrega à view real com
      backend simulado; não foi executada uma varredura de rede real.
      A lista de volumes da janela e dos seletores da sessão agora é lida e
      atualizada no host Rust, sem assinatura JavaScript por view. O observador
      de udev e mountinfo é compartilhado com os consumidores legados e só fecha
      após a última assinatura; se não puder abrir, a view tenta novamente a
      cada dois segundos. Testes Rust cobrem assinaturas simultâneas, revisões,
      falhas e atualização de uma view com discos simulados. A integração
      headless verifica ausência da assinatura JS; não comprova hotplug físico.
      Na montagem residente passaram 832 testes da shell (nove ignorados); o
      portal headless abriu e salvou com `zenity` sem montar o componente React
      nem encaminhar respostas por JS. O mesmo teste verificou foco e uma
      miniatura PDF, nas
      larguras de 640 e 1000 pixels. As duas capturas foram inspecionadas;
      passaram também os nove contratos LPK. Os fluxos reais de aplicativos
      isolados e de dispositivos físicos não foram exercitados nesta etapa.
      Miniaturas PDF e prévias PDF/fontes agora são solicitadas e acompanhadas
      pelo host Rust, mantendo o helper `axia-doc` confinado. Uma fila separada
      preserva respostas do SDK e sinaliza o compositor por `eventfd`; se o
      descritor falhar, há contingência periódica enquanto houver pedidos.
      Respostas atrasadas de janelas fechadas liberam suas imagens. A prévia de
      fontes também ganhou fundo claro e texto visível. Passaram 839 testes da
      shell e integrações headless com PDF, fonte e solicitação simultânea pelo
      SDK; o aplicativo PDF também passou pela regressão com o helper real.
      O transporte do helper e os demais efeitos ainda precisam migrar.
- [ ] Teclado virtual (`osk.jsx`). O modelo, as transições de Shift/páginas, o ajuste da tela de login e as teclas da view nativa são Rust, com suíte de layouts e posicionamento. A repetição das teclas nativas também usa o agendador Rust. O envio das teclas nativas usa a fila Rust com a mesma validação de AltGr do SDK; cliques de Shift e páginas e a liberação do Shift após teclas nativas também são decididos na view Rust. Os prazos de ajuste após toques, replanejamento, abertura e verificação de redimensionamento também são nativos. A moldura visual, a geometria do painel, a decisão de posicionamento e as dicas de campos remotos também são nativas; a sessão consulta diretamente a janela focada e sua identidade; a sessão também decide o posicionamento com dados do modelo, mantém a janela deslocada e aplica/restaura sua geometria. As áreas úteis dos monitores são reaproveitadas pela sessão no posicionamento e nas dicas de campos quando a topologia física coincide; o adaptador coleta os dados como reserva quando necessário. A montagem com `keepFocus`, os demais fatos e o armazenamento observável ainda usam JS/React. Hosts antigos conservam o painel e os timers anteriores.
- [ ] Painéis de rede, hardware, refrigeração e telas (`network.jsx`, `cooling.jsx` e
      `brightness.jsx` — feitos e removidos em 2026-12-09, sem consumidor depois da Central de
      Controle e de Configurações em Rust; restam `hardware.jsx` e `displaysui.js`).
      Identificação de monitores agora monta números e escurecimento na camada
      nativa da sessão, com prazo de dois segundos em Rust. O comando aceita IDs,
      enumera o principal primeiro, recusa espelhamento e acompanha mudanças da
      fonte física sem recomeçar o prazo. A cena é descartada com a raiz e não
      recebe cliques. Configurações agora chama diretamente o serviço da própria
      sessão por referência fraca, sem `desktop.call` ou fila JS; respostas falsas
      preservam o tratamento de erro. O componente JSX e seu temporizador foram
      removidos: o adaptador público retorna `false` no host isolado, que não tem
      serviço de telas, e encaminha a intenção na sessão. Passaram nove contratos
      LPK, 21 testes de Configurações, 761 da shell (sete ignorados), build CPU no
      Fedora 44 e quatro cenários headless claro/escuro em 640/1000 px, incluindo
      chamada direta, ausência do transporte, repetição e expiração. Capturas
      mínimas inspecionadas e teste adicionado ao CI. Demais painéis e medição
      em hardware continuam pendentes.
- [ ] Diálogo de impressão e seletor de arquivos (`printdialog.jsx`,
      `filepicker.jsx`). O modelo do diálogo de impressão já decide em Rust o papel
      padrão regional, os intervalos da prévia, as capacidades da impressora e
      as opções de envio. A view Rust consulta as impressoras pelo worker de
      impressão e espelha o resultado para o adaptador. Ela desenha e recebe a
      entrada da área de opções, mantém as escolhas e envia trabalhos à
      impressora pelo worker Rust. A view desenha a prévia, navega pelas páginas e solicita
      a renderização na mesma sessão de documentos do SDK, gerenciando as
      imagens retornadas. A navegação e a altura da prévia ficam na view quando
      o host e o adaptador oferecem esse recurso. A view também salva PDFs em
      um worker Rust e aguarda a conclusão. A view abre e encerra a sessão do
      helper para PDFs por caminho ou blob, solicita ao helper a conversão
      de texto e imagem e obtém uma cópia dos PDFs já abertos sem fechar a
      sessão de origem. A moldura, prévia e opções compõem uma única view Rust;
      nos caminhos nativos, a view mantém a sessão e calcula a seleção da
      prévia sem espelhá-las no adaptador. A view também conserva as escolhas
      e a consulta nativa de impressoras, além do estado ocupado e erros; a
      view constrói o resultado final e o adaptador o entrega ao chamador. Aparência e rótulos usam as
      fontes nativas, as opções iniciais usam a região da sessão em Rust e o
      nome padrão do PDF usa a tradução nativa vigente no salvamento.
      A sessão monta diretamente o diálogo de `print.open` para texto, imagem,
      PDF por caminho e documento aberto; o SDK conserva apenas a promessa e
      a reserva React para fontes ou hosts incompatíveis. Escape, a geometria
      do monitor principal e o ciclo de vida do modal pertencem à cena Rust.
      Editor, Notas, Fotos, Scanner e a página de teste de impressora dos
      Ajustes também abrem a cena diretamente, sem o trabalho assíncrono JS.
      Hosts antigos
      conservam a interface e o modelo anteriores. A prévia limita uma
      seleção a um milhão de páginas para evitar alocação ilimitada.
- [x] Widgets compartilhados dos seletores e da janela de transferências de
      Arquivos (`sdk/rustfiles.js`): preservar callbacks de abrir/salvar/pasta,
      múltipla seleção e a sessão dona dos trabalhos de transferência. O
      navegador já é nativo; isso não conclui os diálogos compartilhados.
      **Diálogos feitos (2026-11-28):** abrir, salvar e pasta são a própria view
      nativa do Arquivos numa moldura modal; título, menus e moldura da janela de
      baixo ficam intactos, e a escolha volta pelos efeitos `choose`, `cancel` e
      `close`. Valem para o portal dos apps Linux (testado com o `zenity` real),
      os apps nativos e o `FilePicker` da sessão. Em app isolado o `FilePicker`
      responde cancelado (o processo nunca teve acesso ao seletor; usa
      `openFile`/`saveFile`).
      **Transferências feitas (2026-11-28):** a janela se liga à sessão que
      iniciou a cópia, só cancela ou dispensa trabalhos, sobrevive ao navegador
      e fecha se a sessão sumir. Com isso saíram os widgets React de Arquivos e
      o envio incremental da árvore. O que a rede e a bandeja usavam virou
      `sdk/panelwidgets.js`, que saiu com esses painéis (2026-12-09).
- [x] Aviso de restauração de sessão: interface e teclado nativos, com serviço
      persistente no contexto e bloqueio de entrada somente enquanto visível.
- [ ] Emoji e pré-visualizações da Dock.
      **Seletor de emoji feito (2026-12-10):** o painel (busca, grupos, recentes, tom de pele, setas, Tab,
      Enter e Escape) é a view de cena `native_view/emoji_panel.rs`, montada pela sessão sobre a tela do
      cursor de texto (`shell_scene.rs`, camada 50, `panel: "emoji"`), sobre os mesmos dados e a mesma
      busca do app Caracteres (`characters::App`, sem uma segunda cópia). O `emoji.jsx` perdeu o painel
      React: ficou só o que depende do JS (guardar onde estava o foco e digitar a escolha, colar no app
      Linux ou copiar; `emojiBridge` recebe `pick`, `more` e `state`), mais a API pública `emoji`,
      `EmojiGrid` e `EmojiToneBar`. Cobertura: 10 testes da view e `emoji_panel_runtime.rs` (abre, digita
      "gato", escolhe, lembra nos recentes, copia, reabre nos recentes, Escape e clique fora fecham, com
      captura clara e escura). Nas pré-visualizações da Dock, a sessão agora seleciona as últimas 128
      janelas por identidade do aplicativo, excluindo PiP e usando o catálogo sincronizado. Hosts antigos
      ou catálogo indisponível conservam a seleção anterior. O Rust também mantém os destinos das
      miniaturas e escolhe em rodízio a próxima captura, preservando o orçamento agregado; o compositor
      ainda pinta as imagens e hosts antigos usam o laço anterior. Os cartões, títulos, botões e paginação
      são montados pelo host Rust para ícones nativos; ícones React personalizados usam a apresentação
      anterior. A sessão Rust foca a janela e muda de página após validar a view e as revisões; uma
      view desatualizada volta ao caminho anterior. O adaptador JS ainda entrega os dados, coordena
      os timers e consulta as guardas de fechamento; a migração da prévia permanece aberta.

## Fase 4: o tema

- [ ] Substituir `themes/default/index.jsx` (papel de parede, janelas, barra de
      menus, Dock, camadas e modais) por uma view de shell em Rust.
- [ ] Tokens (cores, medidas, claro/escuro, cor de destaque) como dados internos
      lidos pelo Rust, no lugar de `tokens.js` e `theme.json`.
- [ ] Remover o mecanismo de trocar de tema: `lord.themes`, o seletor "Estilo da
      área de trabalho" nas Configurações, a proteção contra tema quebrado e o
      carregamento de bundles por `--theme`.
- [ ] Aposentar `startShell` e o `LocaleRoot` do `sdk/index.js`.
- [ ] Apagar `examples/theme-minimal`, `themes/README.md` e `THEMES-GUIDE.md`, ou
      deixá-los marcados como históricos, e ajustar os documentos que os citam
      (`DESIGN.md`, `LAYERS.md`).
- [ ] Manter como configurações: modo claro/escuro, cor de destaque e papéis de
      parede, e tudo o que o usuário já escolhe hoje.

## Fase 5: os apps que ainda são JSX

**Concluída (2026-12-09).** Todos os apps de `apps/` são Rust, sem JSX, JS nem manifesto
JSON, e a validação manual em máquina real foi feita pelo dono do projeto. As pendências
citadas nos itens abaixo (teste GPU do Player, contas reais do Mail, validação gráfica do
Editor) ficam cobertas por essa validação. Só restam, nos transportes de `runtime/`, os
adaptadores de sessão, que pertencem às Fases 2 e 6.

Do mais simples ao mais difícil. Podem andar em paralelo com a Fase 3.

- [x] `sysinfo`: seis abas, ícone, comandos, consultas privadas, testes de
      sandbox/benchmark, relatórios e prévia de compartilhamento no host Rust.
      JSX e manifesto JSON retirados; ferramentas de relatório ficam em
      `tools/hwreport` e adaptadores históricos somente nos testes. Coletores,
      efeitos e montagem geral da janela continuam nos transportes da sessão.
      Ver [RUST-SYSINFO.md](RUST-SYSINFO.md).
- [x] `disks`: lista, seleção, políticas, confirmações, progresso e SMART no
      host Rust; JSX e manifesto JSON retirados. Modelo SMART compartilhado em
      `axia-hw`; efeitos e eventos passam pelo adaptador da sessão. O helper
      privilegiado ausente no desktop continua pendente, sem restaurar o código
      antigo. Ver [RUST-DISK.md](RUST-DISK.md).
- [x] `screenshots`: geometria de seleção, janela sob o ponteiro, coordenadas,
      ferramentas e histórico do editor, ícone, seletor PrintScreen e janelas
      auxiliares, painel, interface do editor e estado/histórico da gravação em
      Rust. Controlador residente com prazos, cancelamento, gerações e política
      de nomes/destinos dos arquivos em Rust; recusas, roteamento de atalhos e
      classificação dos eventos de gravação também nativos.
      Metadados compilados; JSX e manifesto JSON retirados. A montagem das
      janelas e o I/O de captura/gravação passam pelo adaptador de sessão
      `runtime/native_capture.js` (sem política nem interface), a ser removido na Fase 6.
      Ver [RUST-SCREENSHOTS.md](RUST-SCREENSHOTS.md).
- [x] `pdf`: janela nativa completa (estados, barra, sidebar, páginas, seleção,
      busca, anotações, campos, desfazer, salvar cópia, impressão e menus); JSX, os
      adaptadores JS e o manifesto JSON retirados. Serviços do helper em
      `runtime/native_pdf_services.js`. Ver [RUST-PDF.md](RUST-PDF.md).
- [x] `terminal` (native window and real-shell integration complete; plan and transport contract in
      [RUST-TERMINAL.md](RUST-TERMINAL.md)). Feito e commitado: nó nativo do terminal (1), modelo
      do workspace (2a), caminho de teclas (2b-1), janela com abas/painéis/divisores/teclado/mouse
      (2b), toasts, confirmação de fechar, copiar/colar e busca (3a), popups, compositor,
      broadcast, toolbelt, replay e modo de cópia (3b), menus, menu de contexto, links, guarda de
      fechar e linhas digitadas (3c), importador do iTerm2 (4a), janela nativa de Preferências
      (4b: perfis, sete seções, editor de teclas e atalhos, gatilhos, painel de importação,
      persistência por efeito `settings`, todas as sessões reconfiguradas), gatilhos de perfil, troca
      automática de perfil e eventos da sessão (4c: sino visual, notify, attention, profile, copy,
      host, alerta ao terminar o comando, saída capturada) e cliente tmux em modo de controle (5).
      Stage 6 also includes arrangements, live layouts and new-window geometry:
      - **6** feito: `manifest.rs`, registro, `runtime/native_terminal_services.js`, JSX/JS removidos,
        arranjos, layout vivo e tamanho da janela nova (`restore.rs`).
      - **Validation (2026-11-27):** `terminal_runtime` exercises the compiled app
        over real login-shell PTYs, keyboard execution, split-pane input, tabs,
        minimize/remount, search, geometry, close-guard cancellation/confirmation
        and release of all sessions. Four light/dark cases cover 360/1000 px app
        widths (the minimum app is inside a 640 px headless screen). Rust owns
        assertions, process/account lifetime and capture checks; the embedded
        driver reaches the current session adapter. Required by GPU=1 CI with
        logs/captures. The compositor is built with GPU=1; headless rendering is
        on the CPU. Physical desktop/device checks and performance measurements
        remain deferred to roadmap closure.
- [x] `player` (plano e estado em [RUST-PLAYER.md](RUST-PLAYER.md)): janela nativa completa
      (biblioteca por músicas/artistas/álbuns/vídeos, fila, shuffle e repeat, barras de tempo e
      volume, legendas `.srt` e da faixa, faixa de áudio, tela cheia, picture in picture, soltar
      arquivos, "Abrir com" e Central de Controle), registrada e sem JSX, JS nem manifesto JSON.
      Serviços novos de transporte: `media.probe`, `media.nowPlaying`, `windows.screen`,
      `windows.pip`. Falta: teste GPU com arquivo real (`player_runtime`) e validação gráfica.
- [x] `mail` (processo isolado): três painéis, lista virtual, leitura do HTML saneado,
      folhas de conta, certificado, senha e link, e a janela de escrever (o corpo usa o
      editor do Notes) em Rust; JSX, JS e manifesto JSON retirados. O transporte está em
      `runtime/native_mail_services.js`; o lado da sessão continua em `sdk/mail.js`.
      Falta a validação com contas reais (IMAP, SMTP, chaveiro) e a gráfica. Ver
      [MAIL.md](MAIL.md).
- [x] `editor`: documento com vários cursores e desfazer, comandos de edição, realce,
      busca e substituição, painel de projeto, abas, diálogos e acesso confinado a
      arquivos em Rust; JSX, JS e manifesto JSON retirados. Falta a validação gráfica
      (ponteiro, método de entrada, claro e escuro). Ver [EDITOR.md](EDITOR.md).
- [x] `passwords` (processo isolado; fronteira de segurança mantida): metadados
      compilados, JSX e manifesto JSON retirados. Cofre, arquivos escolhidos,
      FIDO e área de transferência secreta passam por
      `runtime/native_vault_services.js` (sem UI nem lógica do cofre).

## Fase 6: sem JavaScript na sessão

- [ ] Remover `react-reconciler`, `runtime/index.js` e `runtime/events.js` da
      sessão.
- [ ] Remover as pontes `server/src/ui/js*.c` que só a sessão usava; manter só as
      funções que o host dos `.lpk` chama.
- [ ] A sessão sobe sem QuickJS. Refazer as medições da Fase 0 e registrar a
      comparação aqui.

**Saída:** processo da sessão sem QuickJS; ganho de memória e de despertares
medido e documentado.

## Fase 7: host dos `.lpk` (opção A)

Aqui não se reescreve nada: mantém-se e congela-se.

- [ ] Separar o SDK dos `.lpk` (`runtime/app-host.js` e o que ele importa) do
      resto do `sdk/`, com a lista da Fase 0.
- [x] Declarar um número de versão para a API dos `.lpk` e documentar o que ela
      garante (`NATIVE-APPS.md`). API JavaScript versão 1, publicada pelo host
      e pelo SDK; resolução de módulos e identidade dos stores cobertas por
      teste Rust exigido no CI. A separação dos entry points continua pendente.
- [ ] Manter o manifesto, as permissões e a assinatura independentes da forma de
      execução do app.
- [ ] O QuickJS fica no binário, carregado só quando um app `.lpk` é aberto.

## Ordem e paralelismo

As Fases 0, 1 e 2 vêm primeiro, nessa ordem; a 2 é a que mais rende em consumo.
As Fases 3 e 5 andam juntas depois que os widgets estiverem completos. As Fases 4
e 6 dependem das anteriores. A Fase 7 pode começar assim que o inventário da
Fase 0 existir.

## Riscos

1. **Dois caminhos por tempo demais.** Daí a decisão 3: a chave vive só até a
   fatia passar nos testes.
2. **Paridade de entrada:** IME, RTL, atalhos, vários monitores e escalas. Só se
   confirma em máquina real.
3. **Edição em paralelo.** Vários agentes mexem nos mesmos arquivos (já houve
   conflito em `native_view/host.rs` e `mod.rs`). Dividir as fatias por arquivo e
   commitar cada fatia sozinha.
4. **Cópias na fronteira** Rust ↔ C ↔ JS (um snapshot ou um catálogo copiado a
   cada consulta). Passar por referência.
5. **Regressão visual silenciosa.** O teste de pixels do `engine-test` já pegou
   uma quebra das sombras; manter esse tipo de teste em cada fatia.
6. **Compatibilidade dos `.lpk`.** A API congelada na Fase 7 existe para não
   quebrar quem já criou apps.

## Esforço

[`SDK-RUST-ASSESSMENT.md`](SDK-RUST-ASSESSMENT.md) estima 1.000 a 1.800 h para
entregar as responsabilidades do SDK em Rust e 1.800 a 3.200 h para substituí-lo
por completo, com confiança baixa a média. Parte da shell (barra de menus,
notificações, Dock, launcher) avançou depois dessa estimativa, então o número real
deve ficar na parte baixa das faixas. O prazo de calendário depende do ritmo de
validação em hardware, que não é automatizável.

## Registro de progresso


O coletor auxiliar de CPU de mídia foi migrado de `server/tests/media_cpu.py`
para `cargo xtask media-cpu`. Ele amostra processos do usuário atual (ou do UID
indicado), detecta reutilização de PID e tem testes Rust para interpretação de
`/proc` e seleção dos processos. Três testes passaram em contêiner Fedora 44;
esta entrega não conclui uma fase nem substitui medições em hardware real.

Acrescente uma linha por fatia concluída: data, fatia, commit e o que as medições
mostraram.

| Data | Fatia | Commit | Medição |
| --- | --- | --- | --- |
| 2026-11-18 | Roadmap criado; decisão 1 (opção A) | | |
| 2026-11-18 | Fase 0: inventário classificado, dependências do host .lpk e referência headless | Commit desta linha (`git log -- docs/ROADMAP-SHELL-RUST.md`) | 491 entradas; 114/114 módulos no host; 12,293 poll/s; 101,352 MiB; detalhes em `SHELL-RUST-BASELINE.md`. CI, flags e apresentação física pendentes. |
| 2026-11-18 | Fase 0: coletor de orçamento ocioso e calibração no CI | Commit desta linha | 40 testes Python; sessão real: 12,400 poll/s e 102,539 MiB; regressão forçada recusada com relatório. Calibração do runner e imposição obrigatória pendentes. |
| 2026-11-18 | Fase 0: coletor e testes migrados para Rust (`cargo xtask idle-check`) | Commit desta linha | 30 testes automáticos e integração real Rust; 13,050 poll/s e 102,547 MiB. Regressão forçada verificada com imposição e em calibração; removidos o coletor e os testes Python desta fatia. |
| 2026-11-18 | Fase 0: telemetria de compilação e seus testes em Rust (`cargo xtask build-memory`) | Commit desta linha | 41 testes Rust; coleta validada em compilação real do xtask com dois jobs. Desktop/RPM usam o coletor Rust; comparação de LTO/codegen-units permanece pendente. |
| 2026-11-18 | Fase 0: protocolo e ferramentas para comparar perfis; ponto de parada | Commit desta linha | 43 testes Rust passaram; primeira compilação cancelada para desligamento. Thin LTO, cgu8 e integração comparativa não executados. Nenhuma flag alterada. |
| 2026-11-18 | Fase 0: calibração confirmada no runner e orçamento obrigatório por padrão | Commit desta linha | Seis amostras válidas em dois workflows: medianas de 12,550/12,300 poll/s e 102,969/103,148 MiB. Mantidos os limites de 15 poll/s e 120 MiB. |
| 2026-11-18 | Fase 0: comparação de perfis concluída com instrumentos e testes Rust | Commit desta linha | Três builds frios e três vínculos reais; nove amostras ociosas e paridade de pixels/texto. Mantidas as flags Fedora. Primeira apresentação e frame completo em hardware continuam pendentes. |
| 2026-11-18 | Fase 0: testes da divisão de build migrados para Rust | Commit desta linha | Três verificações reais de Cargo/Make passaram; removido `test_rust_build_partition.py`. Os testes dependentes do ambiente são exigidos explicitamente no CI. Suíte leve: 47 testes passaram no host e no container. |
| 2026-11-18 | Inicialização da sessão e testes migrados para Rust | Commit desta linha | 18 testes automáticos, recusa de root e integração real instalada passaram. Removidos os dois scripts e testes Python da inicialização; memória observada do lançador: 2,555 MiB em sessão privada. Pausa solicitada pelo usuário após concluir esta entrega. |
| 2026-11-19 | Fase 7: API JavaScript dos `.lpk` declarada como versão 1 | Commit desta linha | 47 testes leves e contrato adicional Rust/Node passaram; bundles reconstruídos. Módulos e stores preservados, versão do host imutável; nenhum campo obrigatório ou alteração de assinatura/permissões. Separação dos entry points pendente. Medições físicas adiadas para o encerramento a pedido do usuário. |
| 2026-11-19 | Fase 1: menus da sessão sempre em Rust | Commit desta linha | Removida a escolha por preferência e o menu React do bundle da shell; compatibilidade `.lpk` selecionada no build. Testes Rust verificam a separação, cliques, submenus, itens desabilitados, Escape e clique externo em quatro combinações de modo/largura, com PNGs. Sem nova medição física ou alteração de flags. |
| 2026-11-19 | Fase 1: apresentação das notificações sempre no host Rust | Commit desta linha | Removido o fallback React da shell e a escolha por preferência; compatibilidade `.lpk` mantida no host. Quatro cenários reais e capturas, contratos de bundle e regressão dos menus passaram. Estado e timers continuam para a Fase 2; medições físicas para o encerramento. |
| 2026-11-19 | Fase 1: dicas e fantasma da Dock sempre no host Rust | Commit desta linha | Removida a chave e os dois renderers React substituídos. Corrigida a resolução de IDs tipados no ícone arrastado. Integração Rust real passou em quatro casos, cobrindo as três posições e política de arraste; capturas publicadas pelo CI. A Dock completa ainda depende de JS/React; métricas físicas seguem para o encerramento. |
| 2026-11-19 | Fase 1: Spotlight sempre no host Rust | Commit desta linha | Removido o renderer React substituído e a chave; catálogo de ícones enviado ao host e foco anterior suspenso/restaurado. Testes Rust cobrem entrada, seleção, provedores, clique externo e quatro capturas; regressão de busca residente preservada. Launcher continua pendente, incluindo a faixa fixa de rolagem. |
| 2026-11-19 | Fase 1: launcher sempre no host Rust | Commit desta linha | Removido o renderer React; rolagem monta apenas viewport e margem, alcançando o fim de 2.048 apps. Corrigidos catálogo dinâmico, menu por teclado e conflito entre clique no fundo e encerramento do host. A pedido do usuário, grade sem limite de 780 px e com colunas conforme a tela. Seis capturas em 640/1000/1920 px e regressão ampla com 1.029 apps; testes Rust também cobrem touchpad e barra. Efeitos ainda usam o adaptador JS; métricas físicas continuam adiadas. |
| 2026-11-19 | Fase 1: barra de título sempre no host Rust | Commit desta linha | Removida a escolha por preferência e o renderer React substituído. Corrigida a maximização indevida por duplo clique num controle, reproduzida e verificada em Rust. Oito cenários Axia/Adwaita, claro/escuro e 640/1000 px, com janelas reais e PNGs. A moldura, o fallback de arraste e os efeitos ainda usam o adaptador JS; validação de grab físico e métricas ficam para o encerramento. |
| 2026-11-19 | Fase 1: navegador Arquivos sempre nativo; chaves encerradas | Commit desta linha | Removidos o renderer React do navegador e sua preferência; ícone nativo. Corrigido o recorte de PDFs com contain, reproduzido no compositor anterior e verificado por pixels do centro/topo/rodapé. Oito cenários em Rust cobrem arquivos privados, navegação, renomeação, PDF, seletores e volumes simulados. Smoke JS/Python substituído pela integração Rust exigida no CI. lordNativeView auditado como preferência inexistente no código atual; o despachante __lordNativeView permanece até as fases seguintes. Seletores e transferências registrados na Fase 3; validação física adiada ao encerramento. |
| 2026-11-19 | Fase 2 iniciada: base observável e proprietário do estado de janelas | Commit desta linha | Crate axia-state sem dependências externas; leitores por empréstimo, revisões e assinaturas canceláveis com invalidações agrupadas. Session guarda WindowState nessa base e expõe leitura nativa. Testes distinguem mutações, ordem e remoção de leituras, resync e operações sem efeito. ABI JSON, espelho JS e consumidores gráficos ainda pendentes; sem nova medição física. |
| 2026-11-19 | Fase 2: cabeçalhos consomem título e foco do estado observável | Commit desta linha | Mount vincula leitor Rust à lista de janelas do contexto, validando o objeto opaco sem reter ponteiro C/JS. Revisões pendentes pedem tick imediato; não há timer de assinatura após consumo. Removidos título/foco dinâmicos dos fatos JSON do cabeçalho. Oito cenários gráficos comprovam título atualizado com espelho JS parado e fonte inválida rejeitada; 108 testes do host, 34 do modelo, contratos LPK e integração dos apps passaram. Espelho JS, ABI JSON e demais consumidores continuam pendentes; sem medição física. |
| 2026-11-19 | Fase 2: conteúdo nativo lê foco do modelo Rust | Commit desta linha | Apps com janela recebem leitor tipado e identidade; o JS só fornece bloqueios de entrada para campos e painéis. Troca de foco vale antes do próximo quadro, sem foco dinâmico nos fatos. Quatro cenários gráficos e capturas, 109 testes do host, integração dos apps, dois contratos LPK e oito cenários de Arquivos e de cabeçalhos passaram. CI GPU=1 exige native_focus_runtime e publica as capturas. Espelho JS, moldura e demais serviços continuam pendentes; medições físicas no encerramento. |
| 2026-11-19 | Fase 2: lista nativa do Forçar encerramento | Commit desta linha | Leitura emprestada do modelo por contexto, sem enviar lista de janelas à view. Retirado windowFacts do NativeView; catálogo de apps resolve nomes, ícones e identidade desktop com a regra compartilhada do launcher. Host revalida seleção antes de ações com revisões pendentes. Passaram 12 testes do app, 110 do host, 34 do modelo, 51 do launcher, contrato desktop, quatro cenários novos, regressões de foco/launcher, integração dos apps e dois contratos LPK. CI publica axia-forcequit. Efeitos de encerramento, menus, runningApps, espelho JS e demais serviços continuam pendentes. |
| 2026-11-19 | Fase 2: controlador da sessão consulta janelas Rust | Commit desta linha | O serviço groups/quit usa leitor do próprio contexto; removido appControlFacts e o transporte de janelas nos pedidos. Catálogo compartilhado com a view e atualizado apenas quando os metadados mudam, inclusive após desmontar a interface. Passaram 13 testes do app, três da ponte, quatro cenários gráficos com superfície atual e janela ausente do espelho, integração dos apps, regressões de Arquivos/launcher/foco e dois contratos LPK. Execução final dos efeitos, adaptador de objetos de runningApps, menus e espelho JS seguem pendentes. |
| 2026-11-19 | Fase 2: menu Janela lê o modelo diretamente | `8b37287d` | Lista, títulos, desktops e comandos montados pelo host Rust, com revisões enquanto aberto. Arranjar e trazer todas à frente escolhem alvos atuais em uma transação; preservada a API legada dos apps. 525 testes unitários, três contratos LPK, quatro cenários gráficos do novo menu e regressões aprovados; instalação e alternador instalado verificados. |
| 2026-11-19 | Fase 2: indicador de desktop e prazo nativos | `16ebe870` | Eliminados store e timer JS do indicador. Fonte tipada, legenda, pontos e prazo monotônico de 800 ms no host; sem polling oculto. 526 testes unitários, quatro cenários gráficos e três contratos LPK aprovados. Animação e restauração permanecem pendentes. |
| 2026-11-19 | Fase 2: navegação e ciclo de vida dos desktops no proprietário Rust | `8058267b` | Avançar/voltar, criar e mostrar, fechar o ativo consultam o estado atual sem lista/seleção JS nos pedidos. Uma revisão por operação, limites sem mutação e destino das janelas preservados. 527 testes unitários, quatro contratos LPK e integrações do indicador/comandos de janela aprovados; instalação e alternador instalado verificados. Persistência, restauração e demais serviços ainda pendentes; medições físicas reservadas ao encerramento. |
| 2026-11-19 | Fase 2: memória de geometria lê o proprietário Rust | Commit desta linha | Coleta, prazo de 800 ms, deduplicação, identidade, contagem de instâncias e mesclagem ordenada limitadas a 200 apps no Rust. Retirados timer e leitura/assinatura do espelho JS dessa função; adaptador ainda persiste preferências. 531 testes unitários da shell, quatro cenários reais com acesso ao espelho bloqueado, quatro contratos LPK e regressões aprovados. Restauração e migração das configurações continuam pendentes. |
| 2026-11-19 | Fase 2: serviço e confirmação da restauração no Rust | Commit desta linha | Snapshot nativo, fila, prazos, geometria, desktops, claims e marcadores pertencem ao contexto; remontagem não reinicia o serviço. Adaptador executa abertura, gravação e política de navegador. 539 testes unitários, quatro contratos LPK e 16 cenários gráficos de restauração/foco/indicador/memória passaram; instalação temporária e switcher-check aprovados. Configurações, efeitos e demais consumidores JS continuam pendentes; medições físicas no encerramento. |
| 2026-11-19 | Correção do aborto no encerramento detectado no Actions | Commit desta linha | Registro de views encerrado explicitamente antes dos serviços e do contexto JS, eliminando acesso ao serviço TLS de Arquivos já destruído. Regressão Rust reproduziu SIGABRT antes da correção; depois passaram timeout/SIGTERM em GPU=0 e GPU=1, 540 testes unitários, quatro contratos LPK e regressões de Arquivos/restauração. CI exige o novo teste em ambas as variantes e publica logs. |
| 2026-11-19 | Fase 2: inicialização e persistência dos desktops no contexto Rust | Commit desta linha | Inicialização única e atômica, contagem por assinatura, consultas posicionais e associação de superfícies na troca de tema sem ler o espelho JS. Observador sem interface no root, independente do indicador do tema e sem polling ocioso; adaptador grava patches. 547 testes unitários, quatro contratos LPK, quatro cenários ampliados do indicador e regressões de restauração/comandos/encerramento passaram. Instalação e switcher-check aprovados; animação e demais serviços continuam pendentes. |
| 2026-11-19 | Fase 2: seleção e conclusão da animação de desktops no Rust | Commit desta linha | Ligações de molduras validadas por geração, seleção nativa, montagem tardia e restauração automática sem callbacks JS. Reversões, RTL, movimento reduzido, Overview e edições explícitas de estilo preservados. 552 testes unitários, quatro cenários gráficos com pixels, quatro do indicador, quatro contratos LPK e encerramento instalado aprovados. Molduras, interfaces legadas e demais serviços ainda pendentes. |
| 2026-11-19 | Correção do smoke agregado desatualizado no Actions | Commit desta linha | Run 44595705926 falhou porque a fixture não registrava a janela após a migração de título/foco nativos em e77d3bc5. Reproduzido localmente; fixture agora usa janela real e a encerra após os cliques. Executor/assertivas agregadas migrados do check.py para shell_surfaces_runtime em Rust, obrigatório no make check para GPU=0/1, com sete etapas e captura. Ambas as variantes e saída normal/SIGTERM aprovadas; removido o bundle antigo do build. |
| 2026-11-19 | Fase 2: decisão dos gestos horizontais no proprietário Rust | Commit desta linha | Troca de desktops ou ciclo de janelas escolhidos pelo estado atual, com RTL, limites e filtragem compartilhada com a API legada. 553 testes unitários, quatro contratos LPK, oito cenários gráficos de indicador/animação, encerramento instalado e smoke agregado passaram em GPU=1. Integração bloqueia leitura do espelho da lista; fixtures agora definem RTL explicitamente, sem depender de catálogo árabe ausente. Reconsultado Actions: última execução ainda é 44595705926, cuja fixture de título foi corrigida em 796b6a89; confirmação remota aguarda push. |
| 2026-11-19 | Fase 2: serviço e banners de notificações no contexto Rust | Commit desta linha | Lista/histórico limitados, IDs, agrupamento, DND, política de entrega, ações e prazos monotônicos no proprietário nativo; a view não recebe árvore/lista JS. 558 testes unitários, cinco contratos LPK, quatro cenários gráficos com fonte opaca, espelho parado e remontagem, encerramento instalado e smoke agregado passaram em GPU=1. Captura inspecionada; callbacks e consumidores de compatibilidade, preferências, permissões/firewall, som e alarmes continuam pendentes. |
| 2026-11-19 | Correção pontual do toque de alarmes, sem migrar o relógio | Commit desta linha | Reproduzidos som repetido para entrega recusada/DND/silenciosa, retirada do banner e estado preso no prazo final. Guardas e cancelamento do intervalo existente corrigidos, com liberação das assinaturas. Seis testes Rust/Node do contrato, quatro cenários gráficos reais, encerramento instalado e smoke agregado aprovados em GPU=1. Migração do relógio adiada a pedido; push permanece com o usuário. |
| 2026-11-20 | Fase 2: agendamento e indicador do relógio no host Rust | Commit desta linha | Invalidações nativas do engine, prazo único no observador independente do tema e indicador que lê timer/alarmes por empréstimo, sem estado nos fatos nem timer JS de agendamento/apresentação. Engine preservado na remontagem; símbolos vetoriais. Passaram oito testes do core, 566 da shell, seis contratos LPK, quatro cenários novos com espelho parado, quatro de notificações, encerramento instalado, smoke agregado e integração dos apps compilados. Captura inspecionada; CI GPU=1 exige native_clock_runtime e publica evidências. Toque repetido, preferências, callbacks/templates e efeitos continuam pendentes. Alterações da Dock de 54d0e9ed preservadas. |
| 2026-11-20 | Fase 2: repetição do toque no serviço Rust de notificações | Commit desta linha | Cadência de 2,5 s e prazo monotônico de 60 s vinculados ao banner; sem intervalo JS na sessão. Política, dispensa, ação e retirada cancelam o toque; pulsos atrasados são revalidados e não formam rajadas. Reproduzido e corrigido snapshot antigo que ressuscitava itens do espelho, agora protegido por revisão numérica. Passaram 571 testes unitários, seis contratos de compatibilidade, oito cenários gráficos de relógio/notificações, encerramento instalado, smoke agregado e integração dos apps compilados. Captura inspecionada. Templates, callbacks, preferências e execução final do som permanecem pendentes. |
| 2026-11-20 | Fase 2: templates e ações de alarmes no serviço Rust | Commit desta linha | Conclusões do observador e comandos do SDK criam notificações diretamente no proprietário nativo. Textos, hora, catálogos do usuário e revisões de idioma no Rust; Parar/Adiar/Repetir são ações privadas, inclusive no histórico. Repetir usa a duração atual do engine. Reproduzida entrega após bloqueio tardio de firewall; corrigida com consulta ao armazenamento nativo na entrega e nos pulsos. Passaram 578 testes unitários, seis contratos LPK, oito cenários gráficos de relógio/notificações, encerramento instalado por timeout/SIGTERM e integração dos apps compilados. Evidências em build/validation/clock-delivery; captura inspecionada. Preferências, callbacks genéricos, espelhos e execução final do som continuam pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: execução nativa do som de notificações | Commit desta linha | Serviço Rust guarda IDs/tipo dos pulsos em fila privada e chama snd_play diretamente, validando retirada e firewall antes da reprodução. Eliminados efeito de som e reconsulta ringAudible pelo JS da sessão; host LPK preservado. Falha de áudio descarta a tentativa sem adicionar timer de recuperação. Passaram 578 testes unitários, 17 testes focados após reforço da guarda, seis contratos LPK, oito cenários gráficos com ausência de efeitos/chamadas JS de som e encerramento instalado por timeout/SIGTERM. Captura inspecionada; evidências em build/validation/native-notification-audio. Preferências, callbacks genéricos e espelhos continuam pendentes; áudio físico no encerramento. |
| 2026-11-20 | Fase 2: resolução nativa das preferências de notificações | Commit desta linha | Padrões globais e por app, precedência da permissão de pacotes e mesclagem das edições no Rust. SDK transporta preferências brutas e estado da permissão; entrega não aceita opções efetivas pré-calculadas. Consultas/mesclagem não expiram banners, drenam efeitos ou invalidam leitores. Passaram 583 testes unitários, seis contratos LPK, oito cenários gráficos e encerramento instalado por timeout/SIGTERM. Integração verifica padrões JS alterados sem influência no resultado nativo, edição sem perda de outras opções e ausência de appPrefs no transporte. Evidências em build/validation/native-notification-preferences. Persistência/transporte de configurações, acesso a permissões, metadados, callbacks genéricos e espelhos permanecem pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: consulta nativa das permissões e do firewall de notificações | Commit desta linha | Rust consulta perm_get e restrict_blocks nos armazenamentos reais, deriva escopos de apps internos/pacotes/isolados e preserva exceções de Configurações, app vazio e namespace Linux. Removidos fatos permission/blocked dos pedidos JS. Pulsos reconsultam a permissão atual e descartam tentativas enfileiradas após revogação, sem atualização de settings e sem retomar toque cancelado. Passaram 586 testes unitários, seis contratos LPK, oito cenários gráficos e encerramento instalado por timeout/SIGTERM. Integração usa permissões/firewall reais com consultas JS simulando liberação; catálogo do cenário mantém identidade coerente. Evidências em build/validation/native-notification-access. Escrita de permissões, catálogo, configurações, callbacks genéricos e espelhos ainda pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: gravação nativa das permissões de notificações | Commit desta linha | SDK e entrada pública usada por Configurações compartilham escrita Rust, com validador de ID existente, perm_set protegido e aviso ao broker somente após sucesso ao negar/retornar a ask. API do SDK não chama setters JS; aviso de revisão mantém os controles legados atualizados. Mesclagem considera alterações de assinantes durante a atualização de permissão. Passaram 590 testes unitários, seis contratos LPK, oito cenários gráficos e encerramento instalado por timeout/SIGTERM em GPU=1. Integração verifica armazenamento real, revisões, setters JS bloqueados e ID inválido recusado. Evidências em build/validation/native-notification-permission-write. Configurações, catálogo, avisos/espelhos de compatibilidade e callbacks genéricos ainda pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: proprietário observável das configurações por perfil | Commit desta linha | Padrões compartilhados por JSON de dados, schemas 1–3 e mutações no Rust; leitor nativo e observador sem polling no root. SDK é espelho por revisão, preserva referências inalteradas, descarta snapshots antigos e usa o proprietário atual em updaters/gravação. Inicialização única mantém dados pendentes; confirmações antigas não limpam alterações novas. Corrigida a identidade de campos na API pública de migração, exigida por Arquivos. Passaram 595 testes unitários, seis contratos LPK, vinte cenários gráficos de configurações/Arquivos/notificações/relógio, encerramento instalado e integração dos apps compilados. CI GPU=1 exige native_settings_runtime e publica captura; evidências em build/validation/native-settings. Gravação de 300 ms, persistência/serialização de arquivo, idioma/região e demais consumidores de preferências ainda pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: carregamento e persistência das configurações no Rust | Commit desta linha | Bootstrap lê o perfil privado; modelo controla prazo monotônico de 300 ms, serialização e confirmação, com primitivas C existentes de limite/rename/fsync. Loop atende a gravação mesmo sem views; falhas conservam dados sem repetição por quadro. API legada sincroniza o proprietário após sucesso. Passaram 599 testes unitários, seis contratos LPK, vinte cenários gráficos de configurações/Arquivos/notificações/relógio, encerramento instalado por timeout/SIGTERM e integração dos apps compilados em GPU=1. Teste bloqueia I/O JS desde os imports, exige ausência de timers JS de gravação e salva antes da primeira view; captura inspecionada. Evidências em build/validation/native-settings-io. Idioma/região e consumidores de preferências continuam pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: notificações leem as configurações nativas do perfil | Commit desta linha | Controlador e views vinculam leitor/assinatura ao proprietário privado; entrega, agrupamento e toque ignoram preferências antigas do transporte. Removidos agrupamento nos fatos, preferências nos pedidos de entrega e assinatura JS de política do toque. Registro de apps vistos é escrito no modelo Rust e publica snapshot por revisão. Passaram 601 testes unitários, dois testes focados após revisão, seis contratos LPK, doze cenários gráficos de notificações/relógio/configurações, encerramento instalado por timeout/SIGTERM, smoke agregado e integração dos apps compilados em GPU=1. Integração altera agrupamento/DND diretamente no Rust com espelho JS antigo; captura inspecionada. Evidências em build/validation/native-notification-settings. Consultas/edições legadas, configuração do engine do relógio, catálogo, callbacks genéricos e espelhos ainda pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: configuração do relógio vinculada ao perfil Rust | Commit desta linha | Engine lê preferências por empréstimo e grava alarmes/cidades diretamente no proprietário, com setter de campo sem snapshot completo para descarte. Pedidos SDK não transportam config; startAlarms não assina/serializa settings na sessão e a lista pública consulta o engine. Assinatura nativa atualiza o agendamento mesmo com espelho JS antigo; reversão para valor anterior e remoção da configuração preservadas. Passaram 602 testes da shell, nove do core, cinco do app, seis contratos LPK, doze cenários gráficos de relógio/notificações/configurações, encerramento instalado por timeout/SIGTERM, smoke agregado e integração dos apps compilados em GPU=1. Captura inspecionada; evidências em build/validation/native-clock-settings. Idioma/região, fatos gerais da janela, consultas/edições legadas de notificações, catálogo, callbacks e consumidores dos espelhos continuam pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: consultas e edições de notificações no proprietário Rust | Commit desta linha | notifyPrefs/appNotifyPrefs/dndActive leem o perfil atual por empréstimo; pedidos SDK não transportam prefs. setAppNotifyPrefs mescla/grava antes dos avisos de compatibilidade, sem setter/rebase JS; removida a operação privada preferencesPatch. Consultas não expiram banners nem drenam efeitos, e edições sem efeito não regravam o perfil. Snapshot opcional continua local ao host LPK. Passaram 603 testes unitários da shell, seis contratos LPK, doze cenários gráficos de notificações/relógio/configurações, encerramento instalado por timeout/SIGTERM, smoke agregado e integração dos apps compilados em GPU=1. Integração verifica consultas com espelho antigo, edição preservando campos exclusivos do Rust, ausência de prefs e alterações feitas por assinantes de permissões. Captura inspecionada; evidências em build/validation/native-notification-edit. Catálogo, controles/avisos de compatibilidade, callbacks genéricos e consumidores dos espelhos continuam pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: identidade de notificações no catálogo observável compartilhado | Commit desta linha | Metadados do controlador passam a axia-state::Store; notificações retêm leitor/assinatura, sem outra cópia da lista. Permissão, firewall e gravação de permissões consultam a identidade atual do catálogo e ignoram source do pedido. Removidos source/notificationPolicy do SDK; importação centralizada por geração para controles, notificações e relógio, com assinatura sem timer. Mudança de identidade invalida e cancela toque bloqueado. Passaram 604 testes da shell, 13 do Forçar encerramento, seis contratos LPK, 28 cenários gráficos de notificações/Forçar encerramento/menu/memória/restauração/relógio/configurações, encerramento instalado por timeout/SIGTERM, smoke agregado e integração dos apps compilados em GPU=1. Captura inspecionada; evidências em build/validation/native-notification-catalog. Descoberta/importação do catálogo, fatos próprios da view, controles de compatibilidade, callbacks e consumidores dos espelhos continuam pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: apresentação e horário de notificações no Rust | Commit desta linha | Nome/seleção do ícone são resolvidos no catálogo emprestado com tradução/fallback nativos; relógio civil e minuto de entrega vêm do host. Formatador compartilhado com alarmes lê idioma/região/12–24 h do perfil, prevalecendo sobre contexto JS antigo. SDK não calcula nem transporta hasApp/displayLabel/timeLabel/timestamp/minuto na entrega; entradas falsas são ignoradas. Passaram 605 testes da shell, seis contratos LPK, doze cenários gráficos de notificações/relógio/configurações, encerramento instalado por timeout/SIGTERM, smoke agregado e integração dos apps compilados em GPU=1. Integração exige nome português visível no banner e horário de 24 h com contexto JS inglês antigo; captura inspecionada. Evidências em build/validation/notification-presentation. Contexto/revisão e bootstrap completos de i18n, descoberta/importação do catálogo, controles, callbacks genéricos e consumidores dos espelhos continuam pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: fonte nativa de locale para notificações e alarmes | Commit desta linha | Proprietário observável por perfil/assets escolhe preferência salva ou LANG validado dos arquivos do usuário/sistema, com leitura de 8 KiB e fallback inglês. Serviços leem idioma/região/revisão sem fatos de locale do SDK; escritas de configuração, instalação de arquivos e recarga explícita invalidam a fonte, inclusive em alteração parcial. Troca de tema passou a saveSettingsNow nativo. Passaram 608 testes da shell, seis contratos LPK, doze cenários gráficos de notificações/relógio/configurações, encerramento instalado por timeout/SIGTERM, smoke agregado e integração dos apps compilados em GPU=1. Integração instala pacote e altera locale.conf com locale.get JS bloqueado, exigindo atualização dos banners e nenhum contexto de locale nos pedidos. Captura inspecionada; evidências em build/validation/native-locale-source. Store público do SDK, observador do root, aplicação de idioma/direção na interface, tradução/formatação e demais consumidores continuam pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: locale público e idioma/direção da sessão no Rust | Commit desta linha | Store do SDK espelha proprietário nativo por revisão; overrides temporários e bootstrap no Rust, aplicação direta pela ABI C apenas no contexto ativo. Observador do root transmite localeState sem fatos/polling, respostas síncronas de settings preservam atualização imediata, updaters leem estado atual e respostas antigas são descartadas. Revisão de catálogos invalida caches JS; host LPK mantém contrato local. Passaram 610 testes da shell, sete contratos LPK, 24 cenários gráficos de locale/configurações/notificações/relógio/Forçar encerramento/menu, encerramento instalado, smoke e apps compilados em GPU=1. Compositor/bundles recompilados, captura inspecionada; evidências em build/validation/native-locale-session. CI GPU=1 exige native_locale_runtime e publica axia-native-locale. Tradução/formatação, outros consumidores e demais serviços continuam pendentes; medições físicas no encerramento. |
| 2026-11-20 | Fase 2: tradução pública do SDK pelo resolvedor Rust | Commit desta linha | t/tOptional/appName usam catálogos e idioma atuais do proprietário, mesmo com espelho antigo. Resolução, fallback e plural compartilhados com serviços/views; SDK só adapta interpolação/coerção. Corrigido truncamento de frações no plural nativo. Testes cobrem sete regras, NaN/infinito, contagem textual preservada, fallback de manifesto e recarga. Passaram 611 testes da shell, sete contratos LPK, 24 cenários gráficos de locale/configurações/notificações/relógio/Forçar encerramento/menu, encerramento instalado, smoke e apps compilados em GPU=1; compositor/bundles recompilados e captura inspecionada. Integração bloqueia leitores JS durante tradução e verifica texto do pacote instalado. Evidências em build/validation/native-translation; CI usa native_locale_runtime/axia-native-locale. Pausa solicitada após esta entrega. Retomar por formatação de datas/horas/números e enumeração de idiomas do SDK; demais consumidores e medições físicas continuam pendentes. |
| 2026-11-21 | Fase 2: formatos e lista pública de idiomas no Rust | Commit desta linha | formatDate/formatTime/formatNumber/monthName/weekdayName/languages consultam o proprietário atual, com cache por revisão e sem ler catálogos/configurações no JS. Precisão fixa preserva arredondamento binário, até 100 casas e RangeError; metadados limitados a 4 KiB, duplicatas e ordenação NFC do QuickJS preservadas. Host LPK mantém implementação local. Passaram 617 testes da shell, 17 do toolkit, sete contratos LPK e 16 cenários gráficos de locale/configurações/relógio/notificações. Integração compara 570 combinações numéricas por cenário e bloqueia toFixed durante as chamadas migradas; capturas inspecionadas. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,200 poll/s e 104,770 MiB de RSS; sem medição física ou comparação antes/depois. Evidências em build/validation/native-formats. Retomar pelos fatos de locale/preferências de NativeBridge (sdk/nativeview.js) e demais consumidores; a Fase 2 permanece aberta. |
| 2026-11-21 | Fase 2: locale direto no host das views | Commit desta linha | NativeBridge da sessão deixa de assinar locale JS e transportar lang/região/direção/separadores/revisão. Host retém leitor/assinatura do proprietário por perfil e acorda sem polling; fatos antigos não sobrepõem estado atual. Separadores usam o cache compartilhado, sem catálogo de formatos por janela. Montagem nativa exige proprietário validado do contexto; ABI anterior e fatos locais preservados para isolados. Passaram 619 testes da shell, sete contratos LPK, integração dos apps compilados e 32 cenários gráficos de locale/menu/foco/configurações/relógio/notificações/barras de título. Relógio muda para português com espelho inglês e sem novos fatos; recarga atualiza texto aberto; capturas inspecionadas. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram: 12,350 poll/s e 104,582 MiB de RSS, com limites impostos. Evidências em build/validation/native-view-locale. Retomar pelos snapshots de settings/preferenceRevision e leitores tipados de preferências nos consumidores; sem introduzir cópia completa do perfil por view. Medições físicas permanecem para o encerramento. |
| 2026-11-22 | Fase 2: preferências das views lidas por empréstimo Rust | Commit desta linha | NativeBridge da sessão deixa de assinar/serializar settings e preferenceRevision. Host associa leitor/assinatura apenas aos modelos interessados, empresta o perfil durante sync e usa a revisão nativa; fatos antigos não sobrescrevem o estado. Migrados 14 apps e a view de restauração; Relógio conserva escalares, Monitor seu bloco e Configurações apenas blocos editáveis/pendências. Passaram 1.268 testes do workspace (620 da shell), sete contratos LPK, integração dos apps compilados e 40 cenários gráficos. Relógio alterna 12/24 h com espelho JS congelado e sem novos fatos; captura inspecionada. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram: 12,350 poll/s e 104,566 MiB de RSS, com limites impostos. Evidências em build/validation/native-view-preferences. Retomar pelo bootstrap/consumidores de preferências dos serviços e por tema/escala ainda calculados em JS. Medições físicas permanecem para o encerramento. |
| 2026-11-22 | Fase 2: bootstrap e marcadores de restauração no perfil Rust | Commit desta linha | Serviço do contexto possui leitor/assinatura de configurações. Startup e consultas usam o proprietário; comandos do SDK não enviam settings/revisão. Opções são validadas/editadas no Rust; marcadores de início/autosave/saída/retomada/tema usam gravação durável antes dos efeitos, sem save JS. Snapshot por revisão mantém consumidores legados; host LPK preserva opções locais. Empréstimos terminam antes da escrita; falhas conservam dados sem I/O repetido em frames quietos. Passaram 623 testes da shell, oito contratos LPK, 20 cenários gráficos e encerramento instalado por timeout/SIGTERM. Fixture inicia com modo JS off e nativo ask, proíbe campos removidos e gravação JS e consulta/edita com espelho congelado. Confirmação inspecionada. Compositor/bundles e instalação privada gerados; três amostras de ociosidade passaram: 12,500 poll/s e 104,520 MiB de RSS, com limites impostos. Evidências em build/validation/restore-preferences. Adaptador ainda executa abertura/política e fornece geometria do tema; agendamento ainda atendido pelo host da view. Retomar por preferências/persistência de desktops e memória de posições. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: preferências/persistência de desktops e posições no Rust | Commit desta linha | Bootstrap e hand-off de desktops leem/escrevem o perfil; contagem e movimento reduzido têm fonte nativa, sem settings no start nem reduceMotion nos fatos. Coleta de posições mescla no proprietário e grava mapa/ordem em uma única revisão; windowPlacesOrder preserva recência e limite de 200 após snapshots com chaves ordenadas. Abertura empresta somente a posição solicitada; removidos efeito windowPlaces, memoryMerge e lista de posições nos pedidos JS. Publicações por revisão mantêm consumidores legados; inicialização local LPK preservada. Passaram 627 testes da shell, oito contratos LPK, 24 cenários gráficos e encerramento instalado por timeout/SIGTERM. Integrações usam espelhos antigos, proíbem escrita/transporte removidos e verificam movimento reduzido por pixels sem novos fatos. Captura inspecionada. Compositor/bundles e instalação privada gerados; três amostras de ociosidade passaram: 12,350 poll/s e 104,699 MiB de RSS, com limites impostos. Evidências em build/validation/native-desktop-memory-preferences. Metadados de telas/tema, espelhos e atendimento dos serviços por observadores do root continuam pendentes; medições físicas no encerramento. |
| 2026-11-22 | Fase 2: serviços de desktops e restauração no loop Rust | Commit desta linha | Contexto compartilhado com registro fraco; revisões e prazos são atendidos sem hosts visuais e sem snapshot alocado por frame. Removido observador invisível de desktops; confirmação só apresenta estado. Catálogo nativo por assinatura e fila de efeitos por contexto, com snapshots agrupados e drenagem silenciosa restrita ao controlador do root. Passaram 631 testes da shell, oito contratos LPK, 44 cenários gráficos e encerramento instalado por timeout/SIGTERM. Regressões exigem confirmação e autosave sem view; vida útil e isolamento cobertos em Rust. Compositor, bundles e instalação privada gerados. Mensagens da shell usam Axia nos três idiomas; captura de confirmação inspecionada. Três amostras de ociosidade do binário final passaram com limites impostos: 12,450 poll/s e 105,016 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/resident-session-services. Relógio, notificações e memória de posições ainda dependem de views; adaptadores JS de efeitos permanecem. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: relógio e notificações atendidos sem views | Commit desta linha | Agendador do contexto no loop Rust; retirados ClockSession, shell:clock e árvore invisível. Banner residente não agenda expiração/toque; preferências, catálogo e prazos são atendidos sem apresentação. Fila do contexto publica clockReply/notificações, agrupa snapshots e preserva callbacks. Três testes novos verificam expiração sem banner, conclusão única/vida útil e toque/política sem view; testes do agendador realocados. Passaram 634 testes da shell, oito contratos LPK, 24 cenários gráficos e encerramento instalado por timeout/SIGTERM. Integração exige conclusão com indicador/banner desmontados e expiração/callback antes da remontagem; capturas inspecionadas. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,450 poll/s e 104,754 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/resident-clock-notifications. Memória de posições ainda usa observador; espelhos, callbacks e demais consumidores JS permanecem no escopo. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: memória de posições residente com fonte física de telas | Commit desta linha | Coletor/cache no contexto e prazo no loop Rust, sem NativeApp, WindowMemory ou shell:window-memory. Catálogo emprestado do controlador; eventos físicos do compositor atualizam fonte observável antes do JS, sem nova ponte de geometria do tema. Campos projetados, limite de 16 telas, equivalência/validação da ABI e leitores sem ponteiros C/JS. Bootstrap envia só ativação; perfil/ordem preservam escrita atômica e limite de 200 apps. Cinco testes novos; passaram 639 testes da shell, oito contratos LPK, 40 cenários gráficos e encerramento instalado por timeout/SIGTERM. Integração exige coleta sem observador/conteúdo e mantém fonte física com cópia JS adulterada; catálogo/disposição mudam sem fatos de janela nos testes Rust. Capturas geradas e confirmação inspecionada. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,450 poll/s e 104,891 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/resident-window-memory. Política inicial de sessão/live, restauração com áreas/opções do tema, efeitos e espelhos seguem pendentes. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: publicação de preferências e idioma sem observador | Commit desta linha | Serviço por contexto retém leitores/assinaturas e revisões; atende alterações depois dos demais serviços, agrupa snapshots de configurações/locale e preserva revisões ao religar o controlador. Removidos SettingsSession, sdk/settingssession.js, shell:settings e o antigo NativeApp observador. Fonte inativa não gera polling; bridges existentes mantêm consumidores de compatibilidade. Três testes novos; passaram 642 testes da shell, oito contratos LPK, 44 cenários gráficos e encerramento instalado por timeout/SIGTERM. Integrações exigem publicação antes da primeira renderização e com relógio desmontado; fixtures de espelho antigo congelam explicitamente as pontes. Capturas inspecionadas, compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,500 poll/s e 104,785 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/resident-preference-publications. Adaptadores, callbacks, consumidores JS e tema permanecem no escopo; Fase 2 continua aberta. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: paleta e materiais da shell no Rust | Commit desta linha | Cores, destaques ordenados, superfícies e materiais da Dock saem do JS para shell_theme.rs; vidro usa as primitivas do compositor e CSS independente do locale. Adaptador envia somente modo/destaque/efeitos por mudança, guarda um plano e associa o catálogo compartilhado. Quatro testes novos; passaram 646 testes da shell, oito contratos LPK, 24 cenários gráficos e encerramento instalado por timeout/SIGTERM. Integração exige fonte nativa sem antiga chamada JS de material, reaproveitamento de identidade em mil chamadas, atualizações de destaque/efeitos e pedidos abaixo de 128 bytes sem catálogos/janelas. Oito capturas de Arquivos idênticas byte a byte às anteriores, com claro/escuro inspecionados. Compositor/bundles e instalação privada gerados; três amostras de ociosidade passaram com limites impostos: 12,500 poll/s e 104,590 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-shell-theme. Retomar por integração do portal, tokens/escala e demais consumidores de preferências; árvore do tema e host JS seguem pendentes. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: integração do portal a partir do perfil Rust | Commit desta linha | Serviço residente resolve modo, destaque e botões por empréstimo do perfil e aplica diretamente no backend C, sem provider nem JSON. Paleta compartilhada; cache ignora revisões sem mudança relevante, e cor não regrava arquivos externos. Deduplicação de modo/disposição preservada entre contextos. Apagados syncPortal, mapa/cache JS e parser/ponte lord.portal.set; seleção de arquivos e D-Bus C preservados. Dois testes novos; passaram 648 testes da shell, oito contratos LPK, 36 cenários gráficos e encerramento instalado por timeout/SIGTERM. Nova integração incluída no CI exige aplicação antes da renderização/com provider antigo/após desmontagem, espelho JS antigo, ponte ausente, nenhuma chamada JS e grupo customizado preservado no keyfile real. Capturas claro/escuro inspecionadas; oito capturas de Arquivos idênticas às anteriores. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,550 poll/s e 104,840 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/resident-portal. Fixture sem barramento não valida sinais D-Bus ou apps GTK físicos. Retomar por tokens/escala e consumidores restantes; tema/host JS ainda pendentes. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: tokens e idioma publicados aos LPK pelo contexto Rust | Commit desta linha | Publicador projeta preferências/locale nativos e entrega diretamente ao broker; cache ignora campos sem relação. Paleta/Adwaita compartilhados, catálogo compilado emprestado na serialização e ordem de destaques preservada. Removidos publishTokens, publishLocale, assinatura de privacy.js e ponte lord.broker.publish; tokens.js não monta mais catálogo no JS. Primeira publicação independe de alterações e ativação de locale notifica mesmo com valores iguais, sem polling inativo. Cinco testes unitários novos; passaram 653 testes da shell, oito contratos LPK, teste incremental do índice, 48 cenários gráficos e encerramento instalado por timeout/SIGTERM. Nova integração CI inicia dois apps isolados reais por variante e exige estado inicial/live, Axia/Adwaita, controles/efeitos, catálogo, idioma/região/RTL com espelhos antigos e tema desmontado. Capturas claro/escuro inspecionadas; oito capturas de Arquivos idênticas às anteriores. Compositor/bundles default/app-host e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,550 poll/s e 104,672 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/resident-theme-tokens. Root JSX, providers, helpers legados e transporte de aparência às views seguem pendentes. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: aparência compartilhada e ligação direta do Relógio | Commit desta linha | Fonte derivada por perfil com Store de Rc, chave dos campos relevantes e registro fraco; publicador LPK e Relógio usam o mesmo plano imutável. Relógio não consulta useTheme nem envia theme; host ignora theme/scale antigos, usa referência para widgets e invalida por assinatura. NativeApp tem capacidade/setter explícitos; root scale sem consumidores retirado, contrato LPK mantido. Ícones não vinculam fontes de janela. Três testes novos; passaram 656 testes da shell, cinco do app Relógio, oito contratos LPK, 48 cenários gráficos e encerramento instalado por timeout/SIGTERM. Nova integração CI exige metadado compilado, troca sem novos fatos JS, espelho antigo, rejeição de aparência injetada e pixels da cor atual. Capturas mínimas claro/escuro inspecionadas; oito capturas de Arquivos idênticas às anteriores. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,550 poll/s e 104,992 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-appearance-source. Só o Relógio está ligado ao novo caminho; demais apps/cenas, fatos restantes e montagem do tema continuam pendentes. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: aparência compartilhada em treze apps adicionais | Commit desta linha | Notas, Caracteres, Ajuda, Backup, Contatos, Calendário, Lembretes, Gravador, Câmera, Scanner, Logs, Fontes e Fotos retêm Rc do plano nativo nas views da sessão, sem useTheme ou theme/scale nos fatos. Notas invalida regiões retidas; Fontes retira rasters antigos e rejeita conclusões atrasadas; Câmera preserva captura. Backup deixa de copiar a paleta por linha. Hosts isolados mantêm contrato local JSON/SDK; integração força a view de sessão dos PIM empacotados e testa tokens isolados reais separadamente. Passaram 656 testes da shell, 184 dos apps, oito contratos LPK, 52 cenários novos e 36 de regressão, além de encerramento instalado por timeout/SIGTERM. CI com capturas por app; variantes de Notas/Fontes, Fotos e Câmera inspecionadas. Oito capturas de Arquivos idênticas às anteriores. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,450 poll/s e 104,619 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-appearance-apps. Configurações, Arquivos, Senhas, cenas da shell, montagem de tema e demais fatos JS continuam pendentes. Nenhuma caixa da fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: Configurações lê paleta e catálogos por referência | Commit desta linha | Corpo e controles de Configurações retêm Rc da fonte nativa, sem theme/scale nos fatos JS; host vincula separadamente os catálogos compilados de destaques e papéis de parede por referências estáticas. Lista de papéis combina referências pessoais/compiladas sem copiar metadados; contrato local do host isolado preservado. Teste novo cobre identidade e catálogos sem tema; teste do host exige os próprios catálogos e teste do catálogo cobre os seis destaques. Passaram 656 testes da shell, 20 de Configurações, oito contratos LPK, oito cenários novos e 80 de regressão, além do encerramento instalado por timeout/SIGTERM. Integração CI exige cores nativas, catálogos, espelho congelado, troca sem novos fatos, rejeição de aparência antiga e escolha por clique atualizando preferência nativa. Capturas de aparência/papel de parede em claro/escuro inspecionadas; oito capturas de Arquivos idênticas às anteriores. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,500 poll/s e 104,906 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-settings-appearance. Arquivos, Senhas, cenas, subpainéis internos de rede/privacidade e montagem de tema continuam pendentes. Nenhuma caixa da fase inteira concluída; medições físicas no encerramento. |
| 2026-11-22 | Fase 2: aparência nativa no serviço de Arquivos | Commit desta linha | Navegador retém Rc diretamente, sem theme/scale JS. Serviço usa ligação fraca à paleta do contexto residente, cobrindo seletores e transferências órfãs; SDK da sessão não consulta provider nem envia cores, host isolado mantém tema local. Cache de respostas retém Rc e omite aparência separada no navegador; moldura de compatibilidade ainda contém cores, recalculada só quando mudam. Dois testes novos cobrem os quatro modos, cores antigas, transferência órfã, retorno local, vida útil e não restauração de contexto antigo; teste de navegação ampliado. Passaram 656 testes da shell, 121 de Arquivos, oito contratos LPK, 20 cenários novos e 88 de regressão, além de encerramento instalado por timeout/SIGTERM. Integração CI verifica cinco tipos de janela, ausência de transporte JS, perfil atual com espelho antigo e rejeição de cores injetadas. Capturas inspecionadas; quatro Axia idênticas às anteriores. Controles Adwaita passam a usar a paleta resolvida: comparação pixel a pixel limita diferenças à barra e botões, sem alterar listagem/PDF. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,450 poll/s e 104,754 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-files-appearance. Widgets JS dos seletores/transferências permanecem na Fase 3; Senhas, cenas, subpainéis e montagem do tema continuam pendentes. Nenhuma caixa da fase inteira concluída; medições físicas no encerramento. |
| 2026-11-22 | Fase 2: aparência direta em sete modelos de apps | Commit desta linha | Calculadora, Monitor, Sobre o Axia, Loja, Encerrar Forçadamente, Sobre o App e fallback de Sandbox Probe retêm Rc do plano, sem theme/scale nos fatos da sessão. Monitor empresta cores/fatos separadamente e invalida o cache apenas para referência diferente; Monitor/Loja mantêm paletas próprias e host isolado preserva inputs locais. Três testes novos cobrem expressão/formato decimal, cache/amostras/seleção e catálogo/navegação. Passaram 656 testes da shell, 72 dos apps, oito contratos LPK, 28 cenários novos e 108 de regressão, além do encerramento instalado por timeout/SIGTERM. Integração CI exige manifesto, troca sem novos fatos, espelho antigo, rejeição de aparência antiga e pixels do texto ou da paleta própria. Driver compartilhado com os treze apps anteriores; Sobre o App recebe alvo Calculadora e fixture funcional de Encerrar Forçadamente explicita preferências nativas. Capturas mínimas inspecionadas; oito capturas de Arquivos idênticas às anteriores. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12,600 poll/s e 104,414 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-core-app-appearance. Probe mantém verificações isoladas; Senhas conserva adaptador de cofre/FIDO/descritores. Cenas, subpainéis, montagem de tema e outros adaptadores continuam pendentes. Nenhuma caixa da fase inteira concluída; medições físicas no encerramento. |
| 2026-11-22 | Fase 2: aparência direta na barra de menus e no launcher | Commit desta linha | Host vincula a variante de shell da fonte por capacidade Rust, independente do estilo Adwaita dos apps. Registro fraco por perfil/variante compartilha Rc; launcher passa referência ao modelo sem JSON de paleta. SDK deixa de consultar provider/enviar theme e scale nessas cenas. Trocas preservam menus, seleção, busca e viewport medido. Quatro testes novos; passaram 660 testes da shell, oito contratos LPK, dez cenários gráficos ampliados e 24 de regressão, além de encerramento instalado por timeout/SIGTERM. Integrações existentes no CI agora exigem ausência de transporte, troca com espelho congelado, rejeição de fatos antigos, estado preservado e pixels atuais. Capturas mínimas inspecionadas; oito de Arquivos idênticas às anteriores. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12.700 poll/s e 104.621 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-shell-scene-appearance. Etapa concluída e trabalho pausado a pedido do usuário. Próxima retomada permanece na Fase 2: aparência dos cabeçalhos por janela, demais cenas/subpainéis e montagem do tema. Callbacks e efeitos JS continuam no escopo das fases seguintes; nenhuma caixa da fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: aparência direta dos cabeçalhos por janela | Commit desta linha | TitleBar retém Rc da paleta nativa e deriva plano/botões em Rust; SDK e Window deixam de enviar tokens/chrome/controls. frame_layout não inclui uma cópia da paleta e frame preserva o contrato JSON para molduras existentes. Hover, foco, título, geometria e efeitos preservados; controladores sem fonte mantêm fatos locais. Dois testes novos cobrem cores/fatos antigos, estilos, referência repetida, estado de hover, atualizações sem fatos e isolamento por perfil; contrato de layout ampliado. Passaram 662 testes da shell, 17 de axia-native, oito contratos LPK, oito cenários gráficos ampliados de cabeçalho e 54 de regressão, além do encerramento instalado por timeout/SIGTERM. Integração existente no CI exige ausência de transporte de aparência, troca com espelho congelado, rejeição de plano antigo, ações e pixels do título atual. Capturas mínimas dos quatro modos inspecionadas; oito capturas de Arquivos idênticas às anteriores. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12.650 poll/s e 104.457 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-titlebar-appearance. Contorno/sombra/corpo externos, callbacks, demais cenas, subpainéis e montagem do tema continuam no escopo das etapas seguintes; nenhuma caixa da fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: aparência direta em banners, alternador e indicador de desktops | Commit desta linha | Três cenas retêm Rc da paleta da shell, independente de Adwaita nos apps; adaptadores deixam de consultar provider/enviar theme/scale. Alternador deriva material de vidro, borda, blur e raio em Rust; surface/radius saem dos fatos. Fonte local dos controladores sem ligação preservada. Quatro testes novos cobrem material transparente/opaco, seleção/origem, identidade/ação/prazo da notificação e não reabertura/extensão do indicador. Passaram 666 testes da shell, oito contratos LPK, 16 cenários gráficos ampliados e 34 de regressão, além de encerramento instalado por timeout/SIGTERM. Integrações existentes no CI exigem ausência de transporte, mudança com espelho congelado, rejeição de cores/plano antigos, estado preservado e pixels de cores/material atuais. Contrato compartilhado do alternador ampliado e teste offline com bundle pré-compilado passou na instalação privada. Capturas mínimas inspecionadas; oito de Arquivos idênticas às anteriores. Compositor/bundles gerados. Três amostras de ociosidade passaram com limites impostos: 12.550 poll/s e 105.152 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-shell-overlays-appearance. Posição/montagem/callbacks JS, indicador do relógio, demais cenas/subpainéis e montagem do tema continuam pendentes; nenhuma caixa da fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: aparência direta e fase da contagem do indicador do relógio | Commit desta linha | Indicador de alarmes/temporizador retém Rc da paleta da shell e lê menuText para marca/legenda, independente do estilo dos apps. SDK envia apenas altura, sem color/theme/scale; versão isolada conserva apresentação local. Próximo tick do indicador é alinhado à mudança do texto pelo tempo restante, impedindo que syncs entre segundos adiem a contagem. Teste novo cobre fase em 250/750 ms, estado do engine, identidade da paleta, pausa, ocultação e abertura. Passaram 667 testes da shell, oito contratos LPK, quatro cenários gráficos ampliados e 28 de regressão, além do encerramento instalado por timeout/SIGTERM. CI existente exige ausência de transporte, mudança com espelho congelado, rejeição de cor antiga, temporizador pausado preservado, ações/agendamento e pixels atuais; verificação de traços de 1 px considera cobertura quase completa de antialias. Capturas mínimas claro/escuro inspecionadas; oito de Arquivos idênticas às anteriores. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12.400 poll/s e 104.574 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-clock-status-appearance. Auditoria do item de notificações/relógio confirmou importação de metadados, callbacks e consumidores dos stores de compatibilidade ainda em sdk/nativecatalog.js, notify.js e alarms.js; item permanece aberto. Demais cenas/subpainéis e montagem do tema pendentes; medições físicas no encerramento. |
| 2026-11-22 | Fase 2: tempo e consultas implícitas do relógio pertencem ao Rust | Commit desta linha | clockCommand usa horário Rust para comandos/snapshots e ignora now antigo/injetado; SDK deixa de calcular/enviar timestamp nesses pedidos. nextFire/timerLeft/swElapsed preservam referência explícita em cálculos puros; sem estado explícito as duas últimas leem o engine, sem stores JS. Contrato local do host isolado preservado. Dois testes novos cobrem início/pausa/retomada/cronômetro/expiração com timestamps extremos, snapshots atuais e consultas sem invalidações. Passaram 669 testes da shell, oito contratos LPK ampliados, oito cenários gráficos ampliados de relógio/notificações e 24 de regressão, além de encerramento instalado por timeout/SIGTERM. CI existente exige ausência de timestamp/estado implícito nos pedidos, tempo nativo mesmo com epoch zero/futuro, consultas corretas com mirrors falsos e referências explícitas sem mutação. Teste de notificações passa a esperar quatro vencimentos reais em vez de forjar horário antigo; helper de captura aceita prazo explícito de 24 s por sessão. Corrigida documentação desatualizada sobre observador shell:clock, cor da barra e proprietários dos prazos. Capturas mínimas inspecionadas; oito de Arquivos idênticas às anteriores. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12.350 poll/s e 104.941 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-clock-command-time. Catálogo importado, callbacks/espelhos e demais consumidores seguem pendentes; item completo de notificações/relógio permanece aberto. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: restauração empresta catálogo e aparência nativos | Commit desta linha | Serviço vinculado lê o catálogo por Ref do Reader original, libera cópia local e ignora metadados antigos da view; controlador deixa de clonar o catálogo por comando. Identidade, snapshot, nomes e flags de abertura usam a fonte atual; decisão de abertura extrai só booleanos, sem clonar a linha. View retém Rc da paleta da shell e SDK remove registry/catalog/theme/scale dos fatos, preservando geometria. Dois testes novos cobrem identidade do empréstimo, ausência de cópia, atualização só de catálogo, rejeição de fatos antigos, app ocultado antes de aceitar, pergunta/prazos e Escape; teste de revalidação reforçado também passou isoladamente. Passaram 671 testes da shell, oito contratos LPK, quatro cenários gráficos ampliados e 24 de regressão, além de encerramento instalado por timeout/SIGTERM. CI existente exige nomes vindos de revisão nativa sem novos fatos JS, cores/espelho antigo, rejeição de dados injetados, teclado modal e ciclos de aceitação/recusa/remontagem/claims/salvamento. Capturas mínimas claro/escuro inspecionadas; oito de Arquivos idênticas às anteriores. Compositor/bundles e instalação privada gerados. Três amostras de ociosidade passaram com limites impostos: 12.450 poll/s e 104.672 MiB de RSS, abaixo de 15 poll/s e 120 MiB. Evidências em build/validation/native-restore-inputs. Modelos sem vínculo preservam catálogo/paleta locais. Importação do catálogo, fatos de geometria, execução de efeitos e demais consumidores continuam pendentes; nenhuma caixa da fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: consulta de posição empresta catálogo e opções | Commit desta linha | memoryFrame deixa de clonar o catálogo por consulta de abertura, inclusive sem posição salva. Deslocamento explícito empresta opções e dispensa varredura de instâncias; cascata automática, monitor e tamanho fixo preservados. Passaram 671 testes da shell, oito contratos LPK, quatro cenários de memória ampliados e 12 de restauração/cabeçalhos; encerramento instalado passou por timeout/SIGTERM. Bundles e servidor GPU=1 gerados; build completa também passou após a atualização da frente paralela C/Rust. Três amostras privadas com limites impostos passaram: 12,350 poll/s e 104,668 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-memory-frame-borrow. Áreas úteis/opções do tema e efeitos continuam nos adaptadores; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: indicador de desktops lê monitores nativos | Commit desta linha | Fonte física preserva main e invalida revisões do principal. DesktopHud empresta Reader nativo na sessão, sem geometria nos fatos ou assinatura React de tela; mantém contrato local no host isolado. Troca de principal, desconexão, reconexão e geometria falsa não reiniciam o prazo nem reabrem indicador oculto. Passaram 672 testes da shell, oito contratos LPK, quatro cenários gráficos ampliados e oito de memória/restauração; quatro capturas idênticas byte a byte às anteriores. Build completa GPU=1, bundles e encerramento instalado por timeout/SIGTERM passaram. Três amostras de ociosidade com limites impostos: 12.500 poll/s e 103.914 MiB de RSS. Evidências em build/validation/native-desktop-hud-displays. Montagem, geometria dos demais consumidores e efeitos continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: posição dos banners decidida pela view Rust | Commit desta linha | Retiradas assinaturas JS de placement/locale; State nativo escolhe topo/base, locale do host escolhe lado e Reader de telas limita a base. Área útil ainda vem do tema. Teste novo cobre fallback, área fora da tela, revisão física e preservação de ID/prazo. Passaram 673 testes da shell, oito contratos LPK, quatro cenários de notificações com espelhos topo/LTR parados e resultado base/RTL, além de oito de relógio/desktops. Hit test real e passagem de cliques ao fundo verificados. Quatro capturas diferem das anteriores só no horário dinâmico. Build completa GPU=1, bundles e encerramento instalado por timeout/SIGTERM passaram. Três amostras de ociosidade com limites impostos: 12.600 poll/s e 104.664 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-banner-placement. Contratos LPK revalidados em sequência após limite de processos do ambiente; tentativa anterior preservada. Áreas úteis, montagem, callbacks e consumidores legados continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: política nativa de entrada dos desktops | Commit desta linha | Gesto e setas consultam o locale atual no serviço Rust e recebem apenas direção de entrada, sem RTL/lista/desktop ativo do SDK. ctrlArrowsOn/flowGrabs consultam desktopArrows no perfil nativo. Contratos locais LPK e comando explícito anterior preservados. Passaram 674 testes da shell, oito contratos LPK, quatro cenários de desktops com locale/preferências nativos e espelhos JS parados, além de oito de memória/restauração. Quatro capturas idênticas byte a byte às anteriores. Build completa GPU=1, bundles e encerramento instalado por timeout/SIGTERM passaram. Três amostras de ociosidade com limites impostos: 12,600 poll/s e 104,391 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-desktop-input-policy. Registro/roteamento de atalhos, montagem e demais consumidores JS continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: movimento/criação de desktop numa transação Rust | Commit desta linha | Serviço move/moveNew revalida janela, destino e capacidade no proprietário atual; criação e movimento publicam uma revisão, preservam ativo/frame e não criam desktop órfão para janela fechada. Criação verifica esgotamento do ID sem overflow. Barra e callbacks legados deixam de enviar fatos de apps/monitores ou decidir a sequência em JS; LPK mantém caminho local. Passaram 675 testes da shell, oito contratos LPK ampliados, quatro cenários do menu com comandos JS antigos interceptados e 12 de desktops/cabeçalhos. Quatro capturas idênticas byte a byte às anteriores. Build completa GPU=1, bundles e encerramento instalado por timeout/SIGTERM passaram. Três amostras de ociosidade com limites impostos: 12.300 poll/s e 104.320 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-desktop-menu-moves. Construção das linhas legadas, espelhos, efeitos e montagem seguem pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: menu de contexto CSD/ownFrame lê o proprietário Rust | Commit desta linha | Novo WindowContext recebe só ID e monta linhas/posição/marcação/desktops por Reader nativo, sem árvore ou callbacks por item JS. Retirada a construção desse menu do tema; menu genérico/contrato LPK preservados. Revisões são preparadas antes de entrada para não perder primeiro hover; comandos revalidam janela/menu/ID. Passaram 677 testes da shell, oito contratos LPK, quatro cenários novos com Window real e espelho antigo, além de 12 de cabeçalhos/menu Janela. Pixels exigem submenu realmente pintado; ponteiro, teclado, movimento, minimizar, fechar e evento antigo verificados. CI GPU=1 exige integração e publica quatro PNGs. Build completa GPU=1, bundles e encerramento instalado por timeout/SIGTERM passaram. Três amostras de ociosidade com limites impostos: 12,450 poll/s e 104,816 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-window-context. Montagem condicional, foco e efeitos ainda usam adaptadores; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: execução nativa dos comandos do menu CSD/ownFrame | Commit desta linha | WindowMenuAction encerra o menu junto de minimizar, alternar maximização ou mover/criar numa transação Rust. View retém Session compartilhado e publica só snapshot de compatibilidade, sem wrappers JS nem requisição desktopSession para mover. Fechar mantém a guarda no adaptador, após o menu encerrar no Rust; o tema ainda calcula o frame maximizado pela área útil. Passaram 678 testes da shell, oito contratos LPK, quatro cenários ampliados com wrappers antigos interceptados, layout real do zoom, guarda recusando fechar e persistência de novo desktop, além de 16 de desktops/cabeçalhos/menu Janela. Quatro capturas idênticas byte a byte às anteriores. Build completa GPU=1, bundles e encerramento instalado por timeout/SIGTERM passaram. Três amostras de ociosidade com limites impostos: 12.550 poll/s e 104.430 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-window-context-commands. Montagem, foco, área útil e guardas continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: barra executa comandos de janela no Session nativo | Commit desta linha | Menu Janela retém Session validado e executa minimizar, alternar maximização, foco e mover/criar por WindowAction. Não chama wrappers wm nem desktopSession para esses comandos; snapshot mantém consumidores legados. Foco usa a regra nativa de desktop, reabertura e ordem; o menu CSD compartilha o tipo com guarda de pedido e limpeza. Mount por Reader conserva efeitos explícitos. Passaram 679 testes da shell, oito contratos LPK, quatro cenários da barra com wrappers interceptados e 16 de contexto/cabeçalhos/menus genéricos. Quatro capturas idênticas byte a byte às anteriores. Build completa GPU=1, bundles e encerramento instalado por timeout/SIGTERM passaram. Três amostras de ociosidade com limites impostos: 12.500 poll/s e 104.391 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-window-bar-commands. Geometria, outros menus, guardas, montagem e espelhos continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: cabeçalhos executam minimizar/maximizar no Session nativo | Commit desta linha | TitleBar retém o Session validado e usa WindowAction para minimizar/maximizar pelos controles e maximizar por duplo clique, sem wrappers wm. Resposta mantém somente o espelho de compatibilidade; montagens por Reader/controladores locais conservam efeitos anteriores. Novo teste verifica revisão única, alternância, minimizar, guarda de fechamento no adaptador e janela removida. Passaram 680 testes da shell (sete ignorados), oito contratos LPK, oito cenários gráficos ampliados e oito de regressão dos menus Janela/CSD, além do encerramento instalado por timeout/SIGTERM. Integração bloqueia wrappers JS durante os cliques; oito capturas idênticas byte a byte às anteriores, com modos mínimos inspecionados. Build completa GPU=1, bundles e instalação privada passaram. Três amostras de ociosidade com limites impostos: 12,550 poll/s e 104,105 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-titlebar-commands. Arraste, área útil, guardas, molduras e espelhos continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: menu Janela empresta monitores físicos | Commit desta linha | WindowMenu retém Reader/assinatura da fonte física na sessão, sem displays nos fatos do tema. Conexão/desconexão atualiza linhas do menu aberto sem novos fatos JS; menu fechado permanece ocioso. Fonte vazia não usa geometria antiga, e comando enfileirado para monitor desconectado é descartado. Montagens por Reader conservam displays locais; área útil e execução do movimento continuam no adaptador. Dois testes novos verificam conexão/reconexão, janela em outro monitor, fatos falsos, fonte vazia, ação atrasada e atualização no host real. Passaram 682 testes da shell (sete ignorados), oito contratos LPK, quatro cenários gráficos ampliados e 12 de regressão de cabeçalhos/contexto CSD, além do encerramento instalado por timeout/SIGTERM. Integração exige ausência de transporte e rejeição de monitores falsos; quatro capturas idênticas byte a byte às anteriores, com claro/escuro mínimos inspecionados. Build completa GPU=1, bundles e instalação privada passaram. Três amostras de ociosidade com limites impostos: 12,600 poll/s e 104,293 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-window-menu-displays. Catálogo, áreas úteis, efeitos, montagem e espelhos seguem pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: menu Janela empresta catálogo do Session | Commit desta linha | Catálogo importado passa a pertencer ao Session; controlador compartilha o Store, preservando dados/identidade ao recriar. WindowMenu assina e empresta Reader, sem registry/catalog nos fatos da barra nem assinatura do store JS por essa view. catalogSource nativo inicializa a importação compartilhada antes do mount. Revisões atualizam nomes e builtin com fatos JS antigos; fonte vazia não usa fallback da view e contextos permanecem isolados. Dois testes novos cobrem identidade do empréstimo, importação inválida, recriação, revisões e host real. Passaram 683 testes da shell (sete ignorados), 14 de Force Quit, oito contratos LPK, quatro cenários ampliados do menu e 16 de regressão de notificações/restauração/comandos/memória, além do encerramento instalado por timeout/SIGTERM. Integração exige ausência de transporte, revisão nativa sem fatos novos e rejeição de metadados falsos. Quatro capturas idênticas byte a byte às anteriores, com claro/escuro mínimos inspecionados. Build completa GPU=1, bundles e instalação privada passaram. Três amostras de ociosidade com limites impostos: 12,600 poll/s e 104,066 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-window-menu-catalog. Descoberta/importação inicial no SDK, demais consumidores, efeitos, montagem e espelhos continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: Forçar encerramento empresta catálogo do Session | Commit desta linha | Painel vinculado compartilha Store/assinatura nativos, sem registry/catalog nos fatos nem assinatura JS desses metadados. Nomes, classificação e ícones são emprestados; fatos antigos e fonte vazia não usam fallback da view. Revisões preservam seleção válida/erro e removem seleção se o catálogo exclui o grupo antes da entrada; contratos locais/isolados conservam fatos explícitos. Dois testes novos cobrem revisão, renomeação, seleção, erro, fonte vazia e cancelamento de quit no host real sem quadro intermediário. Passaram 684 testes da shell (sete ignorados), 15 do app, oito contratos LPK, quatro cenários gráficos ampliados e 36 de regressão de aparência/menus/comandos, além do encerramento instalado por timeout/SIGTERM. Integração exige capacidade nativa, ausência de transporte, catálogo revisado sem fatos novos e rejeição de metadados falsos; pixels de texto verificados. Quatro capturas idênticas byte a byte às anteriores, com claro/escuro mínimos inspecionados. Build completa GPU=1, bundles e instalação privada passaram. Três amostras de ociosidade com limites impostos: 12,450 poll/s e 104,004 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-forcequit-catalog. Descoberta/importação inicial no SDK, demais consumidores, efeitos, montagem e espelhos seguem pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: alternador empresta catálogo do Session | Commit desta linha | Switcher vinculado compartilha o catálogo nativo do agrupador, sem registry/catalog nos fatos ou assinatura JS desses metadados. Renomear preserva seleção/origem; remover grupo antes de confirmar revalida o alvo, e esvaziar grupos encerra uma única vez. Alternador encerrado não agenda trabalho por revisões posteriores. Montagens locais por Reader conservam fatos explícitos. Dois testes novos cobrem revisões, fatos antigos, seleção, remoção antes da entrada, fechamento único e ausência de atividade após encerrar. Passaram 686 testes da shell (sete ignorados), oito contratos LPK, oito cenários gráficos ampliados e oito de regressão de Forçar encerramento/menu Janela, além do encerramento instalado por timeout/SIGTERM. Contrato compartilhado com RPM exige ausência de transporte, revisão nativa sem fatos novos e rejeição de metadados falsos; switcher-check passou com bundle pré-compilado na instalação privada. Oito capturas idênticas byte a byte às anteriores, com claro/escuro mínimos inspecionados e pixels de material/destaque verificados. Build completa GPU=1 e bundles passaram. Três amostras de ociosidade com limites impostos: 12,550 poll/s e 104,078 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-switcher-catalog. Descoberta/importação inicial no SDK, foco final, montagem, demais consumidores e espelhos continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: alternador executa foco no Session nativo | Commit desta linha | Switcher vinculado executa confirmação e restauração da origem montada via WindowAction(Focus), liberando empréstimo antes da mutação. Desktop, reabertura e ordem mudam numa revisão; efeito traz somente snapshot/encerramento, sem wrapper JS de foco. Geração por Session revoga views anteriores, é consumida ao concluir e liberada no descarte somente pela própria view; nonce continua protegendo aplicação do snapshot. Controladores por Reader mantêm efeito explícito. Dois testes novos cobrem revisão única, desktop, origem minimizada, repetição, view antiga e descarte sem invalidar a atual; testes de catálogo atualizados para exigir foco real. Passaram 688 testes da shell (sete ignorados), oito contratos LPK, oito cenários gráficos ampliados e oito de regressão de foco/menu Janela, além do encerramento instalado por timeout/SIGTERM. Contrato compartilhado com RPM bloqueia wrapper JS durante conclusões e rejeita snapshot de nonce antigo; switcher-check passou com bundle pré-compilado na instalação privada. Oito capturas idênticas byte a byte às anteriores, com claro/escuro mínimos inspecionados e pixels de material/destaque verificados. Build completa GPU=1 e bundles passaram. Três amostras de ociosidade com limites impostos: 12,550 poll/s e 104,672 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-switcher-focus. Ciclo de abertura, minimização inicial de tela cheia, restauração antes do mount, descoberta/importação do catálogo, demais consumidores e espelhos continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: alternador lê geometria dos monitores físicos | Commit desta linha | Switcher empresta Reader/assinatura de telas, usa principal ou primeiro monitor e calcula posição, tamanho e colunas no Rust. SDK retira mainDisplay e monta âncora neutra de tamanho zero, sem geometria JS. Revisões de principal/posição/tamanho e desconexão/reconexão preservam seleção/origem/geração; fonte vazia oculta cena sem usar contexto antigo. Alternador encerrado permanece ocioso; controladores locais por Reader conservam geometria explícita. Dois testes novos cobrem principal, coordenadas negativas, 320/640/1000 px, fonte vazia, reconexão e atualização do host sem fatos novos, com confirmação do mesmo alvo. Passaram 690 testes da shell (sete ignorados), oito contratos LPK, oito cenários gráficos ampliados e oito de regressão de indicador de desktops/menu Janela, além do encerramento instalado por timeout/SIGTERM. Contrato compartilhado com RPM exige mount neutro e posicionamento/cliques reais com espelho de telas falso; switcher-check passou com bundle pré-compilado na instalação privada. Oito capturas idênticas byte a byte às anteriores, com claro/escuro mínimos inspecionados e pixels de material/destaque verificados. Build completa GPU=1 e bundles passaram. Três amostras de ociosidade com limites impostos: 12,450 poll/s e 104,785 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-switcher-displays. Ciclo de abertura, minimização inicial/restauração antes do mount, descoberta/importação do catálogo, demais consumidores e espelhos continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: preparação e cancelamento inicial do alternador em Rust | Commit desta linha | switcherPrepare resolve a origem pela superfície atual do modelo, valida janela Linux viva/visível/não minimizada e minimiza numa transação; não constrói origem nem executa wrapper wm no JS. Origem inválida recusa abertura; modo normal não altera janelas. switcherCancel revalida e restaura foco/desktop/minimização antes do mount. Novo teste cobre handle alterado com ID estável, origem inválida/minimizada/fechada, revisão única e pedidos inválidos. Passaram 691 testes da shell (sete ignorados), oito contratos LPK, oito cenários gráficos ampliados e oito de regressão de comandos/menu Janela, além do encerramento instalado por timeout/SIGTERM. Contrato compartilhado com RPM bloqueia wrappers durante preparação/cancelamento, altera a superfície preservando o ID e recusa origem inexistente; switcher-check passou na instalação privada. Oito capturas idênticas byte a byte às anteriores, com claro/escuro mínimos inspecionados. Compositor GPU=1 passou na árvore principal. Bundles/integrações/instalação validados em worktree isolada de 1ee73160 com somente o patch da entrega para preservar a frente paralela DevTools; sete arquivos de código comparados byte a byte entre árvores. Três amostras de ociosidade com limites impostos: 12,450 poll/s e 104,609 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-switcher-prepare. Leitura da indicação de tela cheia do compositor, nonce, montagem, descoberta/importação do catálogo, demais consumidores e espelhos continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: preparação do alternador consulta diretamente o compositor | Commit desta linha | switcherPrepare lê wl_fullscreen_active/wl_fullscreen_window na thread nativa e ignora fullscreen/surface antigos; SDK envia apenas intenção. Novo teste e contrato anterior ampliado cobrem fonte nativa com fatos discordantes. Fixture usa cliente Wayland Rust real com registry/xdg-shell, shm por memfd/SCM_RIGHTS, tela cheia e fechamento, em runtime privado; getters JS ficam bloqueados e pedidos não transportam fatos de tela cheia. O mesmo cliente é iniciado pelo runner e switcher-check, sem compilação extra no RPM. Passaram 692 testes da shell (sete ignorados), oito contratos LPK, oito cenários gráficos ampliados e quatro de regressão de foco, além do encerramento instalado por timeout/SIGTERM. Contrato offline passou com cliente real e bundle pré-compilado na instalação privada. Oito capturas idênticas byte a byte às anteriores, com claro/escuro mínimos inspecionados e pixels de material/destaque verificados. Build GPU=1 e bundles passaram na árvore principal. Três amostras de ociosidade com limites impostos: 12,700 poll/s e 104,313 MiB de RSS; sem prova de ganho causal. Evidências em build/validation/native-switcher-compositor. Getters C/JS de compatibilidade preservados; nonce, montagem, descoberta/importação do catálogo, demais consumidores e espelhos continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-22 | Fase 2: abertura do alternador pertence ao Session | Commit desta linha | Store tipado do Session guarda nonce, modificadores mantidos, direção inicial e origem; o nonce é gerado nativamente e respeita o inteiro seguro de JS. `switcherPrepare` recebe só a intenção (hold/back) e devolve identidade e hold; `switcherCancel` recebe o nonce e restaura exclusivamente a origem registrada, então um cancelamento antigo não fecha a abertura atual. A view assina o Reader nativo, ignora origem/direção locais e só adquire a geração após validar a identidade; recriar o controlador não perde a abertura e cancelar por outra entrada acorda o host montado. O SDK deixou de gerar nonce e de transportar origem/direção. Passaram 694 testes da shell (sete ignorados), o contrato LPK e os cenários gráficos do alternador e de foco. Montagem, atalhos e espelho mínimo JS continuam pendentes; nenhuma caixa inteira concluída. Capturas, ociosidade e medições físicas não foram refeitas nesta etapa. |
| 2026-11-23 | Fase 2: interpretação das teclas do alternador no Session Rust | `89be1316` | `switcherKey` valida a identidade da abertura e usa os modificadores mantidos no proprietário nativo para decidir avanço, retorno, confirmação e cancelamento. O SDK espelha somente o nonce; hold saiu da resposta de preparação e da decisão JS. A fila anterior ao mount permanece, com rejeição de teclas de aberturas canceladas. Passaram 696 testes da shell (sete ignorados), oito contratos LPK, oito cenários gráficos ampliados e oito de regressão de foco/comandos de janela. Compositor GPU=1, bundles, instalação privada e `switcher-check` instalado aprovados; quatro capturas mínimas inspecionadas, oito com pixels de material/destaque verificados. Ociosidade variou: rodada inicial 17,600 poll/s; JS original no mesmo binário 16,700; confirmação nova 12,500 poll/s e 105,203 MiB; referência completa de ec3ef46c recompilada 13,950 poll/s e 105,090 MiB. Três amostras por rodada, limites de 15 poll/s e 120 MiB mantidos; todos os relatórios preservados. Sem prova de ganho causal. Evidências em build/validation/native-switcher-keys e árvore Fedora /var/tmp/axia-shell-key-20261123. Montagem, fila, despacho geral de atalhos e espelho mínimo JS continuam pendentes; nenhuma caixa inteira concluída. Medições físicas no encerramento. |
| 2026-11-23 | Fase 2: montagem e fila do alternador pertencem ao Session Rust | `89be1316` | Serviço residente cria e descarta o host na camada compartilhada da cena; o runtime registra somente a identidade da raiz. Tema e drivers não montam AppSwitcher; removidos store, nonce, handle, fila e nativeswitcher.js do adaptador. O export AppSwitcher fica vazio por compatibilidade. A view usa proprietário fraco; gerações protegem nós reciclados, a troca da raiz cancela a abertura e os portais irmãos permanecem. Captura de teclado combina a abertura nativa com as camadas existentes; o drain Rust descarta snapshots de aberturas substituídas. Passaram 700 testes da shell (sete ignorados), oito contratos LPK, oito cenários gráficos do alternador e doze de regressão de foco/comandos/menu Janela. Compositor GPU=1, bundles, instalação privada e switcher-check instalado aprovados. Oito capturas idênticas byte a byte às da entrega de atalhos, com pixels verificados. Três amostras ociosas com limites impostos: 14,600 poll/s e 105,465 MiB; sem prova de ganho causal. Evidências em build/validation/native-switcher-mount e árvore Fedora /var/tmp/axia-shell-key-20261123. Raiz geral, portais, despacho geral de atalhos, descoberta/importação do catálogo e demais consumidores seguem no escopo; nenhuma caixa de fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-23 | Fase 2: entrada física e política de teclado do alternador em Rust | `89be1316` | axia_session_key abre por Meta/Alt+Tab e trata a abertura antes do Wayland, IME e __lordKey, sem pedidos JSON por tecla. Reader de preferências decide perfil e cancelamento; Rust mantém repetições e solturas tardias, e o grab_hold C foi retirado. A tabela JS conserva apenas os rótulos; ponteiros usam getter nativo de modificadores. Snapshots precedem a invalidação de teclado. O cliente Wayland real revelou e comprovou a correção do cache mods_sent no retorno do foco: Super deixa de ficar preso após cancelar. Passaram 702 testes da shell (sete ignorados), oito contratos LPK, oito cenários gráficos com input evdev pelo caminho físico e teclado Wayland real, doze cenários de foco/comandos/menu Janela e dezoito de Dock/Arquivos/Launcher. Zero pedidos JSON de abrir/tecla/cancelar durante a prova física; callbacks JS apenas para os modificadores iniciais. Perfil Linux funciona com espelho macOS congelado e cancelar não depende de publicação JS. Cliente não recebe Tab/Escape/Enter/setas e confirma modificadores zerados. Build GPU=1, bundles, plataforma/ABI, instalação privada e switcher-check instalado passaram. Oito capturas idênticas às de native-switcher-mount; pixels verificados. Três amostras ociosas com limites impostos: 13,400 poll/s e 104,873 MiB; sem prova de ganho causal. Evidências em build/validation/native-switcher-input. Raiz, portais, demais atalhos e consumidores, importação do catálogo e espelho de janelas continuam no escopo; nenhuma fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-23 | Fase 2: cinco comandos físicos de janela em Rust | `2bb3538b` | Ciclar janelas do app, minimizar, ocultar app/outros e mostrar área de trabalho passam pelo serviço nativo antes do Wayland, IME e dispatcher JS. Perfil e layout nativos; comandos explícitos e físicos compartilham a seleção pelo modelo atual, sem listas JS. Entradas JS conservam metadados; repetições e solturas tardias ficam no Rust. Corrigida a abertura explícita após trocar perfil: a revisão anterior é sincronizada antes do nonce novo, com falha reproduzida antes da correção. Passaram 707 testes da shell (sete ignorados), oito contratos LPK, oito cenários gráficos do alternador e doze de foco/comandos/menu Janela. Prova física verifica zero pedidos JSON de comando, ausência das teclas consumidas no JS, nenhum Super tap, espelho legado atualizado e perfil Linux com espelho macOS congelado. Build GPU=1, bundles, plataforma/ABI, instalação privada e switcher-check instalado passaram. Oito capturas idênticas às de native-switcher-input; capturas dos comandos claro/escuro mínimos inspecionadas com montagem exigida. Três amostras ociosas com limites impostos: 12,150 poll/s e 105,441 MiB de RSS; sem prova de ganho causal. Fontes comparadas byte a byte com a árvore validada. Evidências em build/validation/native-window-input. Fechamento com guardas, encaixe com geometria, demais atalhos, raiz/portais, importação do catálogo e espelhos continuam no escopo; nenhuma fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-23 | Fase 2: indicador e entrada física dos desktops no Session Rust | `c40694e6` | Serviço da cena cria o indicador na camada compartilhada 80, sem componente/handle/show JS na sessão; export mantém somente host isolado. Raiz/geração/proprietário fraco preservam portais e nós reciclados; remontar ou retirar o componente React não reinicia o prazo. Ctrl+setas macOS respeita desktopArrows, Meta+Ctrl+setas funciona nos dois perfis e Linux cria/fecha por Meta+Ctrl+D/F4 antes do Wayland/IME/JS. Perfil, RTL, repetição, soltura tardia e limites são nativos; pedidos explícitos e gestos mostram limites no Rust. Passaram 711 testes da shell (sete ignorados), oito contratos LPK, quatro cenários do indicador, oito do alternador e dezesseis de animação/foco/comandos/menu Janela. Prova física com espelhos parados exige zero pedidos JSON de desktop e nenhum Super tap. Build GPU=1, bundles, plataforma/ABI, instalação privada e switcher-check instalado passaram. Oito capturas do alternador idênticas às de native-window-input; indicadores mínimos inspecionados e pixels verificados. A regressão de animação amostra y=240 para testar posição/opacidade/transformação fora da sombra do indicador que agora aparece no fixture. Ociosidade, três amostras por rodada e limites mantidos: inicial 15,100 poll/s e 104,949 MiB (poll excedido); referência anterior 13,450 poll/s e 105,430 MiB; confirmação nova 12,550 poll/s e 104,922 MiB aprovada. Relatórios preservados; sem prova de ganho causal. Fontes comparadas byte a byte. Evidências em build/validation/native-desktop-keys. Overview, outros gestos/atalhos, raiz/portais, espelhos e demais consumidores continuam no escopo; nenhuma fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-23 | Fase 2: reconhecimento e execução dos swipes de sistema no Session Rust | `e2b7840f` | Rota real de touch preserva reserva sistema/app; js_gesture entrega o swipe reservado ao Rust antes de __lordGesture. Session acumula updates, aplica limiar de 60 px/eixo dominante, cancela e conclui uma vez, sem polling. Horizontais executam com modelo/locale atuais e mostram o limite no indicador; verticais publicam somente direção reconhecida para as telas JS restantes. Raiz/geração descartam conclusões antigas; alternador aberto tem prioridade. Retirados a acumulação JS da sessão e os callbacks horizontais do tema; host isolado conserva compatibilidade. Passaram 715 testes da shell (sete ignorados), oito contratos LPK e 32 cenários gráficos/funcionais: quatro swipes novos, quatro indicador, oito alternador e dezesseis animação/foco/comandos/menu Janela. Prova pelo roteamento real confirma zero eventos JS brutos de sistema, zero pedidos JSON de comando, fluxo de apps preservado, RTL durante o gesto, threeDrag e espelhos parados. Teste exigido no CI GPU=1 com capturas. Build GPU=1, bundles, plataforma/ABI, instalação privada e switcher-check instalado passaram. Oito capturas do alternador idênticas às de native-desktop-keys; mínimos claro/escuro do novo fluxo inspecionados, com pixels nativos exigidos. Três amostras ociosas e limites impostos: 13,400 poll/s e 105,102 MiB; sem prova de ganho causal. Evidências em build/validation/native-system-swipes. Configuração do driver, vigilância de dispositivos, ações verticais, demais consumidores e interfaces JS continuam no escopo; nenhuma fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-23 | Fase 2: atalhos físicos de Arquivos, Configurações e Monitor em Rust | Commit desta linha | Perfil Linux e layout nativos reconhecem Meta+E, Meta+I e Ctrl+Shift+Escape antes de Wayland/IME/JS. Repetições e solturas pertencem ao Rust; alternador tem prioridade. shellLaunch publica app e geração, com descarte na drenagem para raiz antiga. SDK mantém rótulos e a abertura por wm.open; catálogo, carregamento e montagem geral continuam pendentes. Passaram 719 testes da shell (sete ignorados), oito contratos LPK e 28 cenários gráficos/funcionais, incluindo quatro novos com perfil JS macOS congelado e uma abertura por tecla. Consultas shellKeyboard de compatibilidade permanecem; nenhum evento de tecla ou pedido de seleção de comando pelo JS. Build GPU=1, bundles, plataforma/ABI, instalação privada e switcher-check instalado passaram. Doze fontes comparadas byte a byte; oito PNGs do alternador idênticos aos da correção do vidro. Três amostras ociosas: medianas 14,500 poll/s e 105,027 MiB, dentro dos limites impostos; poll variou de 12,200 a 16,850 nas amostras, com relatório integral preservado e sem prova de ganho causal. Evidências em build/validation/native-launch-input. Nenhuma fase inteira concluída; medições físicas no encerramento. |
| 2026-11-23 | Fase 5: Informações do Sistema no host Rust | Commit desta linha | Seis abas, ícone, comandos, consultas privadas, controle dos testes, exportação e prévia de compartilhamento nativos; JSX e manifesto JSON apagados. Host protege capturas antes da árvore privada; ocultar/fechar descarta respostas antigas e respeita nós reciclados. Ferramentas puras em tools/hwreport, adaptadores históricos somente nos testes. Passaram 15 testes do app, 17 do suporte, 720 da shell (sete ignorados), oito contratos LPK e 16 cenários gráficos (oito Sysinfo, oito alternador); seis referências do construtor anterior conferem o compartilhamento. JSON/Markdown salvos iguais à prévia, exportação do resultado recente e proteção por pixels verificados. CI publica capturas; inspeção em 760/960 px, claro/escuro, Axia/Adwaita. Build GPU=1, plataforma/ABI e instalação privada passaram; oito PNGs do alternador idênticos. Três amostras ociosas finais: 12,400 poll/s e 104,102 MiB, dentro dos limites; rodada inicial preservada, sem prova de ganho causal. Fontes validadas byte a byte. Evidências em build/validation/native-sysinfo e detalhes em RUST-SYSINFO.md. Restam oito apps da fase; coletores, efeitos e montagem da sessão ainda usam transportes JS. Medições físicas no encerramento. |
| 2026-11-23 | Fase 5: Discos no host Rust | Commit desta linha | Lista, seleção, ícone, políticas, diálogos, progresso e SMART nativos; JSX e manifesto JSON apagados. Modelo SMART compartilhado em axia-hw. Snapshot fresco e identidade/layout congelados impedem operar em dispositivo substituído; confirmação digitada pelo input real. Gerações descartam progresso/SMART antigos; só autoteste ativo consulta a cada 15 s. Passaram 14 testes do app, oito de hardware, 716 da shell (sete ignorados), 92 verificações SMART, transportes/lifecycle, oito contratos LPK e 24 cenários gráficos (oito Discos, oito Sysinfo, oito alternador). Build GPU=1, plataforma/ABI, instalação privada e switcher instalado passaram. Capturas inspecionadas; oito PNGs do alternador idênticos. 22 fontes comparadas byte a byte. Três amostras ociosas: medianas 12,350 poll/s e 104,344 MiB, dentro dos limites; sem prova de ganho causal. Evidências em build/validation/native-disks e RUST-DISK.md. Testes usam dispositivos e ações administrativas simulados; helper privilegiado ausente continua pendente. Restam sete apps da fase; transportes JS e medições físicas no encerramento permanecem no escopo. |
| 2026-11-23 | Fase 5: geometria de Capturas de Tela em Rust | Commit desta linha | Novo axia-app-screenshots controla retângulo por arraste, janela superior elegível, mapeamento de ponteiro para imagem e âncora de texto com letterbox. JSX chama o modelo compilado sem fallback geométrico. Quatro testes Rust, 105 comparações com os cálculos anteriores e 716 testes da shell passaram (sete ignorados). Duas provas gráficas claro/escuro acionam recorte, seta e campo de texto pela interface real; capturas inspecionadas. Build GPU=1, plataforma/ABI, oito contratos LPK e oito cenários do alternador aprovados; oito PNGs idênticos aos de Discos. Doze fontes conferidas byte a byte. Evidências em build/validation/screenshots-geometry e RUST-SCREENSHOTS.md. Fase parcial: interface, estado, serviços de captura/gravação e prazos ainda em migração; não reduz a contagem de sete apps pendentes. Nenhuma alegação de ganho de desempenho. Medições físicas no encerramento. |
| 2026-11-23 | Fase 5: estado das marcações de Capturas de Tela em Rust | Commit desta linha | Ferramenta, cor, operações, traço provisório, texto e desfazer pertencem a um modelo nativo por editor. Espelho JSX só apresenta e transporta recursos; revisão de desenho evita recalcular a imagem ao mudar controles ou mover o ponteiro ocioso. Passaram nove testes do app, 105 referências geométricas, 716 testes da shell (sete ignorados), plataforma/ABI, oito contratos LPK e oito cenários do alternador. Duas provas gráficas claro/escuro usam input real para recorte, seta, caixa, desfoque, linha, cor, texto e Ctrl+Z; capturas inspecionadas. Build GPU=1 aprovado; oito PNGs do alternador idênticos. Seis fontes conferidas byte a byte. Evidências em build/validation/screenshots-markup. Registrados os requisitos do usuário: PrintScreen deve abrir seleção visual de área/janela/monitor/tela inteira, e a miniatura no canto direito deve permanecer. Isso ainda será concluído com a interface nativa; continuam sete apps pendentes. Medições físicas no encerramento. |
| 2026-11-25 | Terminal: janela nativa de Preferências (4b) | Commit desta linha | Sobreposição por janela com perfis (novo, duplicar, remover, padrão) e sete seções; controles de alternância, segmentos, passos, deslizadores com captura do ponteiro, listas internas, cores `#rrggbb` e campos. Toda alteração passa por setters validados (campo desconhecido, bloqueado ou de tipo errado é recusado), atualiza as configurações na hora, emite um só efeito `settings` e reconfigura todas as sessões de todas as janelas uma vez por pedido. Com a janela aberta nenhuma tecla chega ao shell: captura combinações para atalhos e teclas globais ou do perfil, uma combinação passa à ação que a captura. Painel de importação lê só dentro da pasta do usuário (até 8 MiB, texto ou `bplist00`) e usa `iterm.rs`. Corrigido `keys.rs`: sobrescritas de atalhos agora aceitas como objeto (antes a janela nativa as ignorava). Passaram 81 testes do crate (17 novos). Gatilhos (motor) e arranjos ficam para 4c; registro, tmux e remoção do JSX seguem pendentes; nenhuma caixa inteira concluída. |
| 2026-11-25 | Terminal: gatilhos, regras de perfil e eventos da sessão (4c) | Commit desta linha | Novo `triggers.rs` puro: gatilhos de perfil (uma linha dispara uma vez enquanto fica na tela; notify, bell, attention, send, capture, highlight, mark, title, stop; `\1` é um grupo) e regras de troca automática (caminho, `usuário@host`, host, `usuário@`, `*` e `**`; vence a mais específica e o perfil anterior volta quando nenhuma serve). A janela passou a tratar sino visual (clarão sobre o painel, mudo em perfil silencioso), notify, attention, profile, copy, host, insígnia do programa, "avisar ao terminar o comando" e a seção de saída capturada do toolbelt; a tela só é lida quando o perfil tem gatilho ativo, uma leitura por vez. Expressões regulares são as do Rust (sem look-around: a expressão que não compila nunca casa). Transporte novo: `term.screenText` e `term.highlight`. Passaram 100 testes do crate (19 novos). Arranjos e layout vivo ficam para a etapa 6; tmux, registro e remoção do JSX seguem pendentes; nenhuma caixa inteira concluída. |
| 2026-11-25 | Terminal: cliente tmux em modo de controle (etapa 5) | Commit desta linha | `tmux.rs` puro (protocolo `%begin`/`%end` pareado com os comandos na ordem de envio, notificações, layouts do tmux convertidos em árvore binária de painéis, tamanho da janela) e `tmux_window.rs` (a sessão com `tmux -CC` vira porta que só aceita Esc para soltar o tmux; cada janela do tmux vira aba de uma janela própria aberta com `windows.open` e `tmuxGateway`; cada painel tem sessão feita pelo servidor, preenchida com `capture-pane` e posição do cursor, e o layout espera as sessões; ações da janela viram comandos do tmux; clique seleciona o painel; redimensionar avisa `refresh-client -C` uma vez; fechar a janela solta o tmux; `%exit` fecha as sessões com aviso; sessões em modo de controle após reinício do servidor são retomadas). Transporte novo: `term.tmuxPane` e os efeitos `tmuxCommand`, `feed` e `tmuxReady`. Uma janela que perde a última sessão por evento lido por outra passa a ser fechada. Passaram 121 testes do crate (21 novos). Falta a etapa 6 (registro, serviços de transporte, remoção do JSX/JS, arranjos e layout vivo, teste com shell real); nenhuma caixa inteira concluída. |
| 2026-11-25 | Terminal: registro e remoção do JSX/JS (etapa 6) | Commit desta linha | Terminal registrado como app compilado (`manifest.rs`, `rust/native_apps.rs`, registro das views nativas) com menu do Dock (Nova janela, Nova aba). `apps/terminal` ficou só com Rust: removidos `index.jsx`, `Chrome.jsx`, `Panes.jsx`, `Preferences.jsx`, `state.js`, `tmux.js`, `iterm.js`, `profiles.js`, `keys.js` e `manifest.json`. `runtime/native_terminal_services.js` é só transporte: chamadas `term.*`, efeitos de entrada nas sessões, eventos guardados enquanto nenhuma janela está montada, guarda de fechar, janela suspensa (F12) e o fechamento das sessões quando a janela sai do gerenciador (as sessões não seguem o lease: minimizar não as mata). Passaram 121 testes do crate, os testes do registro e o novo teste Node do transporte. Falta o teste GPU com shell real, arranjos e layout vivo; nenhuma caixa inteira concluída. Não validado em interface gráfica nesta máquina. |
| 2026-11-25 | Terminal: arranjos, layout vivo e tamanho da janela nova | Commit desta linha | Novo `restore.rs`: salvar/restaurar arranjos (moldura, abas, árvores, pastas e perfis), layout vivo salvo só quando muda e que devolve os shells sobreviventes ao lugar pela chave do guardião (os não citados ganham uma aba), e moldura da janela nova pelas colunas e linhas do perfil padrão. Transporte novo: `windows.frames`, `term.list`, `term.ackRestored`. Passaram 129 testes do crate (8 novos) e o teste Node do transporte. Falta o teste GPU com shell real; nenhuma caixa inteira concluída. |

| 2026-12-12 | Fase 2: filas e roteamento do correio em Rust | Commit desta linha | Estado das filas da sessão e dos apps isolados, proprietários, rotas, IDs e pedidos pendentes migrados; fechamento sincronizado com entrega e limpeza de imagens. Seis testes Rust da fila, 110 testes existentes de codecs, 69 verificações do cliente, 47 do broker e três cenários headless com helper real passaram. Compositor GPU=1 e ferramenta independente compilados. Modelos e transporte JSON permanecem pendentes. |

| 2026-12-12 | Fase 2: eventos de correio validados em Rust | Commit desta linha | O cliente envia tipo e dados do helper diretamente à fila Rust, que valida JSON com o leitor estrito, aplica o filtro PIM e compartilha eventos entre destinatários; a serialização ocorre apenas ao drenar. Nove testes Rust da fila, 764 testes da shell (sete ignorados), 69 verificações do cliente, 47 do broker e três cenários headless com helper real passaram. Compositor GPU=1, helper e ferramenta independente compilados. Modelos e outros transportes permanecem pendentes. |

| 2026-12-12 | Fase 2: política de conexão de correio em Rust | Commit desta linha | Política de servidores das contas, concessões temporárias de imagens e classificação de endereços IPv4/IPv6 migradas; teste C de 69 verificações substituído por testes Rust de política e ABI, incorporados ao make test. Comparação prévia passou 69/69; passaram 122 testes de codecs e teste de ABI, 47 verificações do broker e três cenários headless com helper real. Compositor GPU=1, helper e ferramenta independente compilados. Cenários headless são offline; conexões externas físicas não foram testadas. Modelos e transportes seguem pendentes. |

| 2026-12-12 | Fase 2: agendamento de alarmes PIM em Rust | Commit desta linha | Motor Rust mantém lista de alarmes, consultas em voo, adiamentos, tolerância a atraso, deduplicação e prazos; o adaptador conserva consulta assíncrona, persistência de confirmações, timer e notificações. Passaram 770 testes da shell (sete ignorados), integração headless com helper real para disparo, persistência, atualização sem repetição e adiamento, e três cenários de prontidão de Mail/PIM. Compositor GPU=1 e bundles compilados; cenário novo exigido no CI. Serviços, transporte e timer JS ainda pendentes. |

| 2026-12-12 | Fase 2: prazo nativo dos alarmes PIM | Commit desta linha | Timerfd Rust de disparo único no poll do compositor usa CLOCK_BOOTTIME e rearma sem timer JS no caminho normal; falha de criação/armamento conserva fallback. Reinício do serviço invalida consulta abandonada e força atualização. Passaram 772 testes da shell (sete ignorados), teste headless com evento futuro pelo descritor, cenário de fallback e três de prontidão de Mail/PIM. Compositor GPU=1 e bundles compilados; cenário de suspensão física não executado. Consulta, persistência e notificações ainda atravessam o adaptador JS. |
| 2026-11-29 | Fase 2: fontes nativas e refinamento da tela Reiniciar/Desligar | Commit desta linha | View empresta Readers/assinaturas de janelas, catálogo e monitores físicos, sem apps/display nos fatos JS. Inclui apps internos/minimizados/outros desktops, pacotes, .desktop e fallback de app_id; não usa títulos. Revisões atualizam o host sem reiniciar prazo ou repetir pedido; fonte de telas vazia oculta a cena e view fechada fica ociosa. SDK envia apenas ação e monta âncora neutra. A pedido do usuário, painel, hierarquia textual e botões foram redesenhados em Rust, com textos em pt/en/es e escurecimento progressivo de 280 ms por Instant/smoothstep, sem timer JS e sem quadros residuais após envio/fechamento. Quatro testes Rust novos cobrem fontes, host e animação. Passaram 750 testes da shell (sete ignorados), oito contratos LPK, 16 cenários gráficos de Reiniciar/Desligar em pt/en, claro/escuro e 640/1000 px, além do encerramento instalado por timeout/SIGTERM. Integração exige ausência de transporte, revisão sem fatos novos e rejeição de fatos falsos; capturas das duas ações inspecionadas. Build GPU=1, bundles e instalação privada passaram. Três amostras ociosas com limites impostos: 12,600 poll/s e 107,629 MiB; sem prova de ganho causal. Evidências em build/validation/native-power-sources. Montagem, efeitos, importação do catálogo e driver JS de transição continuam pendentes; nenhuma fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-29 | Fase 2: montagem e ciclo de Reiniciar/Desligar no Rust | Commit desta linha | Cena residente monta/descarta o host na camada modal compartilhada, preserva irmãos e protege nós reciclados por geração. Modelo único compartilhado por referência, identidade nativa limitada ao inteiro seguro JS, dono fraco e descarte sem ciclo de Session. Retirados componente React ativo, store, contador, handle e setTimeout do adaptador; PowerDialog fica vazio e powerAsk.get consulta o Rust. Teclas físicas têm prioridade antes do mount e sobre Wayland/IME/atalhos; repetições/solturas tardias e gestos ficam no controlador. Confirmação precisa ser consumida uma vez no Rust antes de salvar/enviar; pedidos antigos/duplicados são descartados e recusa correlacionada retoma a sessão uma vez. Trocar raiz cancela pedido não consumido; solicitação entregue ao transporte pode remontar sem reenvio/reinício de prazo/animação. Quatro testes Rust novos cobrem ciclo, entradas, raiz, correlação, camada e descarte. Passaram 754 testes da shell (sete ignorados), oito contratos LPK, 16 cenários gráficos residentes, oito do alternador, quatro de foco e encerramento instalado por timeout/SIGTERM. Build GPU=1, bundles, instalação privada e switcher-check offline passaram. As 16 capturas são idênticas byte a byte às anteriores; claro/escuro mínimos em português inspecionados. Três amostras ociosas com limites impostos: 12,550 poll/s e 107,348 MiB; sem prova de ganho causal. Evidências em build/validation/native-power-mount. Transporte do host, salvamento/retomada, importação do catálogo e drivers JS de transição continuam pendentes; nenhuma fase inteira concluída. Medições físicas no encerramento. |
| 2026-11-30 | Fase 2: salvamento/retomada de energia diretamente no Rust | Commit desta linha | Consumir confirmação válida chama o serviço de restauração antes de devolver a ação ao transporte: snapshot nativo, marcador limpo durável e autosave congelado. Recusa correlacionada retoma uma vez somente o congelamento adquirido por essa confirmação; logout/troca de tema anteriores são preservados. Preferências atuais do perfil são autoritativas; restauração desativada ou nunca iniciada não é ativada pelo diálogo. Removidas chamadas flush/resume e fatos de janelas do caminho JS de energia. Três testes Rust novos cobrem persistência, argumentos permitidos, geometria, fechamento após envio, sucesso/recusa, respostas antigas, propriedade do congelamento e política nativa. Passaram 757 testes da shell (sete ignorados), oito contratos LPK, 16 cenários gráficos de energia, quatro de restauração e encerramento instalado por timeout/SIGTERM. Integração bloqueia flush/resume JS e exige gravação limpa antes do host e retomada nas recusas síncrona/assíncrona. Build GPU=1, bundles, instalação privada e switcher-check offline passaram. As 16 capturas de energia são idênticas às anteriores; mínimo escuro em português inspecionado. Três amostras ociosas com limites impostos: 12,500 poll/s e 107,781 MiB; sem prova de ganho causal. Evidências em build/validation/native-power-checkpoint. Transporte do host, importação do catálogo, ativação da restauração e drivers JS de transição continuam pendentes; nenhuma fase inteira concluída. Medições físicas no encerramento. |

| 2026-11-30 | Coletor de CPU de mídia em Rust | Commit desta linha | O coletor Python foi substituído por `cargo xtask media-cpu SECONDS [UID]`; UID 1000 continua padrão. Mede CPU por processo com relógio monotônico e detecta saída ou reutilização de PID. Este avanço não conclui uma fase nem substitui as medições físicas pendentes. |

| 2026-11-30 | Teste de extração: preparação de arquivos em Rust | Commit desta linha | O gerador Python foi substituído por `cargo xtask doc-evil-fixtures` e o teste usa a preparação Rust. Caminhos inseguros, links, duplicatas, formatos comprimidos e arquivos especiais permanecem cobertos; ZIP deflate e TAR/XZ são fixtures fixos. Passaram dois testes unitários Rust e 25 verificações do extrator e confinamento reais no Fedora/WSL. O teste de integração ainda usa o driver shell existente; nenhuma fase inteira foi concluída. |

| 2026-11-30 | Teste de extração: driver em Rust | Commit desta linha | `cargo xtask doc-evil-check` substitui o driver shell, executa o helper real, valida respostas JSON e estado do sistema e limpa a pasta temporária. Integração na suíte existente; três testes unitários e 36 verificações de extração/confinamento passaram no Fedora/WSL. Os cinco formatos opcionais e o PDF foram pulados por falta de ferramentas/amostra. O cliente de protocolo `doc-test` ainda é C e permanece pendente de migração. |
| 2026-11-30 | Fase 2: testes de Luz Noturna em Rust | Árvore de trabalho | Os casos de temperatura, curva de gama, nascer/pôr do sol, janela noturna e coordenadas foram transferidos do teste C de Settings para testes Rust, incluindo chamadas à ABI usada pelo compositor. `test-night` integra `make test` e `test-platform`, inclusive com `SKIP_RUST_TESTS=1`. Passaram quatro testes Rust e 156 verificações restantes do teste integrado de hardware, compilado em ambiente Fedora isolado. A lógica de agendamento e o diálogo de confirmação de telas ainda usam JavaScript; esta entrega não conclui a migração de hardware. |
| 2026-11-30 | Fase 2: transação de modo de tela residente | Árvore de trabalho | Serviço Rust valida os parâmetros, captura modos anteriores no compositor, aplica pedidos e mantém prazo monotônico de 15 s. Alterações repetidas preservam o primeiro modo de cada saída; confirmar salva o conjunto e cancelar/expirar solicita a reversão de todas. Pedidos para saída inativa são recusados, pois não há operação capaz de restaurar seu estado inativo; sessões sem agendador residente não podem iniciar transações. Um despertar imediato após a reversão garante outra passagem pelo processamento de modos do compositor. Settings usa capacidade Rust direta; o diálogo JSX só observa snapshots e envia ações, sem `setTimeout` de confirmação. Sete testes Rust cobrem prazo sem host, fontes desatualizadas, múltiplas saídas, falhas e ciclo de serviço. Passaram 22 testes de Settings, nove contratos LPK, build do compositor CPU e quatro cenários headless que verificam o caminho direto e a recusa sem hardware; não provam troca real de modo DRM. A view, a captura de estado via ABI C, o ciclo de vida da transação no encerramento da sessão, o restante de hardware e validação física permanecem pendentes. |
| 2026-11-30 | Fase 3: diálogo de confirmação de tela na cena Rust | Árvore de trabalho | A sessão monta a confirmação na tela principal, lê aparência e idioma nativos, captura teclado e gestos e remonta a view após troca da raiz sem alterar o prazo; Enter mantém e Escape reverte, com liberações tardias consumidas. O JSX da confirmação saiu de `LocaleRoot`; o store do SDK permanece como adaptador de compatibilidade. Teste Rust cobre montagem, troca de raiz, entrada e ações. Um compositor separado, compilado com `display-confirm-test` para substituir hardware por um fake, testa quatro cenários headless: pixels claros/escuros, contagem sem timer JS, clique real em Reverter e liberação de teclado; o CI compila explicitamente essa variante apenas na etapa de teste e publica capturas. Passaram 769 testes da shell (sete ignorados), nove contratos LPK e quatro cenários de identificação como regressão; capturas claro/escuro inspecionadas. A ABI C, a reversão no encerramento da sessão e os testes em DRM físico permanecem pendentes. |
| 2026-11-30 | Fase 2: vida útil e encerramento da transação de tela | Árvore de trabalho | O agendador mantém a sessão viva até a transação terminar e a passagem após reversão ser processada; uma sessão substituta não pode iniciar outra alteração enquanto a anterior ainda é dona do hardware. No encerramento, o serviço bloqueia novos pedidos e solicita reversão antes de liberar DRM. A política de espera de até 500 ms por flips pendentes é Rust; C empresta callbacks para consultar, despachar e aplicar o plano. Se o pedido falhar ou os flips não terminarem, há diagnóstico e não se força um modeset inseguro. Testes Rust cobrem destruição do controlador, serialização, confirmação/reversão ainda não processadas, encerramento idempotente, interrupção, erro, prazo e `poll` real em pipe. O compositor headless com hardware simulado passou por timeout e SIGTERM com o modo anterior solicitado exatamente uma vez; a variante normal também passou pela regressão de encerramento. A troca de modo e os flips de DRM físico ainda exigem validação em hardware. |
| 2026-11-30 | Fase 2: agendamento de Luz Noturna residente | Árvore de trabalho | Um serviço global Rust observa o perfil, calcula transições locais e solares com `axia-codecs`, aplica a temperatura pelo backend do compositor e agenda as próximas mudanças sem timer JS. Override manual persiste no modelo nativo; Settings usa capacidade Rust para ações, e o SDK mantém adaptadores para compatibilidade. Revisões de outras preferências não reiniciam a fase. Prévia é coalescida, aplicada após o retorno do host e revertida ao agendamento após dois segundos; chamadas de hardware não retêm empréstimo do serviço ao publicar eventos síncronos. Sete testes Rust cobrem meia-noite, fade, solar, override, expiração, troca de perfil, prévia e reentrada. Passaram 784 testes da shell (sete ignorados), 23 de Settings, nove contratos LPK, integração headless com dispositivo simulado e outra com backend real e observadores reentrantes, além de quatro cenários de identificação de tela. O CI separa a build simulada em outro target e restaura o executável normal. A ABI C de temperatura, demais modelos de hardware, medição física de gama e o restante da migração continuam pendentes. |
| 2026-11-30 | Fase 2: consulta solar em Rust | Árvore de trabalho | A leitura de `zone1970.tab`/`zone.tab` e a consulta solar saíram de `display.c` e são compartilhadas pelo agendador e pela ABI existente em `axia-codecs`. Testes Rust cobrem fallback, limite de leitura, terminador NUL, zonas ausentes e condições polares. Passaram seis testes solares, 784 da shell (sete ignorados), 23 de Settings, nove contratos LPK e build Fedora CPU. O teste headless com backend real verificou horário de Londres, zona e data inválidas pela interface da sessão. A ponte JS e a aplicação de temperatura permanecem pendentes de migração. |
| 2026-11-30 | Fase 2: política de alertas térmicos de discos | Árvore de trabalho | Limites por sensor, histerese, intervalo de repetição e estado por disco saíram de `diskwatch.js` para o modelo Rust da sessão. O adaptador continua responsável pela coleta periódica e entrega das notificações; SMART e o agendamento completo ainda precisam migrar. Passaram 786 testes da shell (sete ignorados), build Fedora CPU e integração headless que cobre aviso, repetição, resfriamento, alerta crítico e desativação. O teste da sessão foi adicionado ao CI. |
| 2026-11-30 | Fase 2: coleta térmica residente | Árvore de trabalho | A sessão Rust assina o worker do Monitor e agenda as amostras de temperatura a cada 30 segundos; ao desativar alertas, libera sua assinatura sem interferir nas demais. O intervalo JS e as chamadas periódicas de leitura foram removidos. A política e o scheduler têm testes Rust com amostras simuladas; um teste headless verifica o adaptador de notificações com efeitos simulados e a ausência do intervalo JS. Passaram 787 testes da shell, 36 do Monitor, nove contratos LPK e build Fedora CPU. A apresentação dos avisos e a vigilância SMART ainda usam JS; sensores físicos e economia de despertares não foram medidos. |
| 2026-11-30 | Fase 2: avisos térmicos nativos | Árvore de trabalho | O serviço Rust de notificações localiza e entrega os avisos térmicos diretamente, preservando preferências, histórico, gravidade e a identidade do disco na ação. Foi removido o adaptador JS específico; a abertura da janela ainda passa pelo executor de efeitos da shell. Testes Rust cobrem preferências e ações no histórico. A integração headless injeta sensores apenas numa build de teste separada, verifica avisos e abertura do Monitor, e confirma que a build normal não expõe a injeção. SMART, sensores físicos e medição de despertares permanecem pendentes. |
| 2026-11-30 | Fase 2: política e agenda de saúde SMART | Árvore de trabalho | A sessão Rust agenda verificações após três minutos e a cada seis horas, interrompe a espera quando os alertas estão desativados e retoma ao ativá-los. O histórico por modelo e série, a comparação de saúde e as notificações de piora passaram para Rust; respostas tardias são ignoradas quando os alertas estão desativados. Passaram 792 testes da shell, nove contratos LPK, build Fedora CPU e integração headless com leitura simulada, que cobre persistência, repetição, falha e ação de abrir Discos. A leitura SMART continua no adaptador JS e depende do backend de administração existente; não foi validada em discos físicos. |
| 2026-11-30 | Fase 2: testes SMART em Rust | Árvore de trabalho | Os testes C dos parsers ATA/NVMe e dos auxiliares smartctl foram migrados para Rust, incluindo chamadas à ABI, e os alvos de teste foram atualizados. A coleta SMART ainda depende do adaptador JS e do backend administrativo; sua migração permanece pendente. |
| 2026-11-30 | Fase 2: seleção SMART na sessão | Árvore de trabalho | A sessão Rust seleciona discos inteiros pela mesma lista nativa e consulta a atividade no worker do Monitor, encaminhando ao leitor existente o estado de repouso conservador. Passaram 793 testes da shell, build Fedora CPU e duas integrações headless com resultados simulados; a leitura SMART ainda usa o adaptador JS e o backend administrativo. |
| 2026-11-30 | Fase 2: assinatura ociosa de discos | Árvore de trabalho | Removida a assinatura de hotplug usada apenas pela oferta de formatos, já desativada na política Fedora; as assinaturas dos aplicativos continuam independentes. A ponte temporária SMART segue carregada. Passaram duas integrações headless e nove contratos LPK. |
| 2026-11-30 | Fase 2: política de atualização SMART | Árvore de trabalho | A política de cache, seleção do leitor, repouso e preservação de resultados e erros passou ao modelo Rust; o SDK ainda executa as leituras e mantém seu armazenamento. O Makefile agora acompanha mudanças em axia-hw ao reconstruir a shell. Passaram 11 testes de hardware, 793 da shell, nove contratos LPK e três integrações headless com leituras simuladas. A coleta física e o transporte administrativo seguem pendentes. |
| 2026-11-30 | Fase 2: leitura SMART residente via UDisks | Árvore de trabalho | Quando o backend administrativo retorna `admin.unavailable`, um worker Rust consulta o UDisks sem autenticação interativa; ATA usa `nowakeup` e dados essenciais ausentes não viram saúde positiva. O resultado é descartado se a identidade registrada do disco mudar, os alertas forem desativados ou houver leitura mais recente. O NVMe físico foi lido com sucesso também pelo serviço residente; ATA e repouso físico ainda não foram testados. Passaram 797 testes da shell (nove ignorados), nove contratos LPK, build Fedora CPU e três integrações headless. A tela SMART completa e o transporte JS/administrativo continuam pendentes. |
| 2026-11-30 | Fase 2: vigilância SMART diretamente em Rust | Árvore de trabalho | O agendamento residente agora envia discos diretamente ao worker UDisks, removendo `diskwatch.js` e os comandos/efeitos de leitura pelo JavaScript. Uma ponte de compatibilidade ainda publica resumos ao SDK; dados ausentes são reportados como saúde desconhecida. Passaram 797 testes da shell (nove ignorados), nove contratos LPK, build Fedora CPU, três cenários headless normais e dois simulados. A leitura do NVMe físico pela fila nativa passou; ATA e repouso físico continuam sem teste. |
| 2026-12-13 | Fase 2: modelo da rede do Monitor em Rust | Commit desta linha | Busca, CIDR, filtros, agrupamento e normalização da lista de rede em Rust, pela ponte `lord.networkModel` na sessão e nos apps isolados; suíte Node substituída por casos Rust. `lpk_api` (9), testes do Monitor (48), `network_model_runtime` no compositor e `make check` GPU=1 passaram em contêiner Fedora 44. Sem medição física; o item de rede, discos e hardware continua aberto. |
| 2026-12-13 | Correção do despertar contínuo por ícones | Commit desta linha | Um host em modo ícone com o app invalidado pedia tick imediato que `tick()` nunca consumia: a sessão ociosa em contêiner fez cerca de 2.600 poll/s. `deadline()` passou a ignorar ícones; teste de regressão na shell e `idle-check` em 3,5 poll/s. |
| 2026-12-13 | Correção da escolha de emoji em apps nativos | Commit desta linha | O seletor nativo entregava a escolha antes de devolver o teclado, e o emoji ia para a área de transferência. O adaptador digita quando a sessão anuncia o painel fechado; `overlay_text_runtime` atualizado e exercitado nos modos claro e escuro. |
| 2026-12-19 | Fase 2: transporte de energia em Rust | Commit desta linha | O transporte assíncrono para `Reboot` e `PowerOff` foi migrado de `server/src/platform/power.c` para Rust, mantendo o barramento existente, a autenticação interativa, a verificação de sessão local e a exclusão de pedidos simultâneos. Testes Rust simulam fila, respostas, desconexão e falha de envio; a integração da ABI também foi executada com o barramento simulado. O cliente D-Bus, a ponte JS e o teste de ABI em C permanecem e esta etapa não conclui a fase 2. Nenhuma ação de energia real foi solicitada. |
| 2026-12-19 | Fase 2: teste da ABI de energia em Rust | Commit desta linha | O teste C foi substituído por um executável Rust ligado à biblioteca de produção e com barramento simulado. O teste cobre disponibilidade local, mensagem D-Bus, exclusão mútua, recusas, desconexão, falha de fila e sucesso; continua executado por `test-platform`, inclusive com `SKIP_RUST_TESTS=1`. O cliente D-Bus e a ponte JS permanecem pendentes; não houve ação de energia real. |
| 2026-12-19 | Fase 2: ciclo da bateria em Rust | Commit desta linha | O estado, leitura periódica, atualização por uevent e deduplicação da bateria saíram de `hw.c`; o C encaminha os eventos de hardware. A ABI empresta um snapshot estável na thread da interface e publica eventos sem manter empréstimos ativos. O teste Rust usa sysfs temporário e a biblioteca de produção, cobrindo intervalos, atualização imediata, deduplicação e leitura reentrante no callback. O dispatch de hardware e o adaptador JS continuam pendentes; esta entrega não conclui a fase 2. |
| 2026-12-19 | Fase 2: poll e despacho de hardware em Rust | Commit desta linha | O registro dos descritores, despacho dos uevents, notificações, barramento e restrições PipeWire e a passagem de flush saíram de `hw.c`. Testes Rust cobrem capacidade, prioridade, eventos combinados, erros de poll e flush; a ABI de produção também foi ligada a backends simulados e à bateria em sysfs temporário. Inicialização, timedated, backends e adaptadores restantes continuam pendentes; nenhuma fase foi concluída. |
| 2026-12-19 | Fase 2: inicialização de hardware e timedated em Rust | Commit desta linha | A inicialização dos serviços, encaminhamento dos eventos e consulta assíncrona de data e hora saíram de `hw.c`, que foi removido da compilação e da árvore. Um teste Rust liga a ABI de produção a serviços simulados e ao codificador/leitor D-Bus existente, cobrindo propriedades, dados desconhecidos, desconexão e sinais. O cliente D-Bus C e os backends de hardware continuam pendentes; não houve validação em hardware físico nem conclusão de fase. |
| 2026-12-19 | Fase 2: leitura de timedated em Rust | Commit desta linha | O leitor D-Bus limitado do seletor de arquivos passou a ser compartilhado com timedated, removendo as chamadas ao leitor C desse serviço. Testes Rust cobrem ambas as ordens de bytes, propriedades desconhecidas e truncamentos; os testes existentes do seletor e a integração com mensagens produzidas pelo codificador C verificam a compatibilidade. O transporte e a validação das mensagens ainda pertencem ao cliente C; esta etapa não conclui a migração D-Bus. |
| 2026-12-19 | Fase 2: coordenador do barramento de hardware em Rust | Commit desta linha | `sysbus.c` foi removido; registro de callbacks, respostas por serial, nomes monitorados, sinais, chamadas recebidas e perda de conexão passaram ao Rust, mantendo o codec e socket C existentes. Testes Rust cobrem reentrada, limite de 64 pedidos e desconexão, além de uma integração com `dbus-daemon` privado; as 32 verificações existentes do Bluetooth passaram com a nova ABI. O codec D-Bus e o teste legado de Bluetooth permanecem em C; não houve teste em dispositivos físicos nem conclusão da fase. |
| 2026-12-19 | Fase 2: perfis de energia em Rust | Commit desta linha | O serviço de perfis passou de C para Rust, incluindo a leitura de propriedades, seleção do daemon e descarte de respostas antigas. Um teste Rust exercita a ABI de produção com serviços simulados e o codificador D-Bus existente. O transporte e a validação D-Bus continuam em C; não houve alteração de perfil em hardware físico nem conclusão da fase. |
| 2026-12-19 | Fase 2: modelo Bluetooth, primeira parte | Commit desta linha | A validação de caminhos BlueZ e a remoção de adaptadores, dispositivos e baterias passaram para Rust, mantendo a ABI do transporte existente. Testes Rust cobrem caminhos inválidos, remoções e caminhos que apontam para o próprio modelo; a integração existente verifica a ABI com mensagens D-Bus simuladas. A leitura das propriedades, o agente e as ações Bluetooth continuam em C; não houve teste em dispositivos físicos nem conclusão da fase. |
| 2026-12-19 | Fase 2: estado Bluetooth em Rust | Commit desta linha | A serialização do estado, filtragem pelo primeiro adaptador, nomes e solicitação de pareamento passaram ao Rust; o transporte C empresta o modelo e libera o resultado. Testes Rust cobrem nomes escapados, sinal, bateria e pareamento, e as 32 verificações existentes passaram com a biblioteca otimizada no Fedora. A leitura das propriedades, o agente e as ações Bluetooth continuam em C; não houve validação em dispositivo físico nem conclusão da fase. |
| 2026-12-19 | Fase 2: cadastro Bluetooth em Rust | Commit desta linha | A criação e busca de adaptadores e dispositivos passaram ao Rust, preservando os limites e o armazenamento fixo da ABI C. Testes Rust cobrem deduplicação, capacidade, caminhos internos e valor inicial da bateria; as 32 verificações de integração passaram com a biblioteca release no Fedora. A leitura D-Bus, o agente e as ações continuam em C; dispositivos físicos não foram testados. |
| 2026-12-19 | Fase 2: propriedades Bluetooth em Rust | Commit desta linha | A leitura de dicionários BlueZ e a aplicação das propriedades passaram ao leitor D-Bus compartilhado em Rust, com o estado do leitor C emprestado pela ABI. Testes Rust cobrem ambas as ordens de bytes, tipos desconhecidos, truncamentos e propriedades; a integração existente usa mensagens D-Bus simuladas. A validação e o transporte D-Bus, o agente e as ações continuam em C; não houve teste com dispositivos físicos. |
| 2026-12-19 | Fase 2: objetos Bluetooth em Rust | Commit desta linha | A leitura da lista inicial de objetos e das interfaces adicionadas passou ao leitor D-Bus Rust, mantendo a ABI usada pelo cliente BlueZ. Testes Rust cobrem as duas ordens de bytes, mensagens truncadas e ambos os caminhos; a integração existente utiliza mensagens simuladas. O transporte D-Bus, os sinais restantes, o agente e as ações continuam em C; sem teste em dispositivos físicos. |
| 2026-12-19 | Fase 2: sinais Bluetooth em Rust | Commit desta linha | O tratamento de sinais BlueZ de interfaces e propriedades passou ao Rust, preservando a verificação do emissor e a proteção contra recriação de adaptador ausente. Testes Rust cobrem remetentes divergentes, inclusões, remoções e alterações nas duas ordens de bytes; as 32 verificações existentes e a compilação do compositor passaram com a biblioteca otimizada no Fedora. O registro no barramento, agente de pareamento e ações continuam em C; não houve teste com dispositivo físico nem conclusão da fase. |
| 2026-12-21 | Fase 2: interpretação das chamadas do agente Bluetooth | Commit desta linha | A validação do emissor, do caminho e da assinatura e a interpretação das chamadas do agente BlueZ passaram ao Rust, inclusive autorização de serviços de dispositivos pareados. Os 11 testes Rust do modelo Bluetooth passaram no Fedora, incluindo os três novos testes do agente; o adaptador C passou na verificação de sintaxe. O C ainda mantém a solicitação pendente, envia as respostas, registra o agente e executa as ações; a migração do agente e da fase continua incompleta. A verificação física do pareamento permanece pendente. |
| 2026-12-21 | Fase 2: estado e respostas do agente Bluetooth em Rust | Commit desta linha | O Rust passou a manter a chamada de pareamento pendente, transferir e liberar sua mensagem, responder PIN e passkey e tratar substituição, cancelamento, rejeição e solicitações informativas. Quatro testes Rust exercitam os ciclos de vida e as respostas simuladas; no Fedora a biblioteca em perfil de depuração foi ligada ao teste Bluetooth existente, que passou 32 verificações. O registro no barramento, a publicação de eventos e as ações Bluetooth ainda têm partes em C; não houve teste com dispositivo físico nem conclusão da fase. |
| 2026-12-21 | Fase 2: ações Bluetooth em Rust | Commit desta linha | As ações de energia, descoberta, pareamento, conexão, desconexão e remoção e seus callbacks D-Bus passaram para Rust; após parear, a sequência de confiar e conectar mantém os eventos e o estado ocupado. No Fedora passaram 18 testes Rust do Bluetooth e as 32 verificações da integração existente, ligada com os símbolos das ações; a biblioteca foi compilada em perfil de depuração. O registro no barramento e a publicação dos eventos ainda usam C, o teste antigo também continua em C, e a validação com dispositivo físico permanece pendente. |
| 2026-12-21 | Fase 2: serviço Bluetooth em Rust | Commit desta linha | Registro no barramento, observação do BlueZ, atualização do modelo e publicação dos eventos passaram ao Rust; `server/src/hw/bt.c` saiu do build. A biblioteca de depuração compilou no Fedora, passaram 21 testes Rust do Bluetooth e a regra de integração existente passou 32 verificações sem aquele arquivo C; a ligação também incluiu os símbolos públicos do agente e das ações. O teste de integração legado ainda é C, o transporte D-Bus continua compartilhado com C e a validação com Bluetooth físico está pendente; a fase não está concluída. |
| 2026-12-21 | Fase 2: integração Bluetooth em Rust | Commit desta linha | `server/tests/bt_test.c` foi substituído por testes Rust que constroem mensagens D-Bus completas com o codec existente, exercitam o modelo pela ABI, rejeitam entradas truncadas e verificam remoção, caminhos, bateria e JSON. A regra `build/bt-test` compilou e executou os dois casos no Fedora com a biblioteca de depuração. O codec D-Bus ainda é compartilhado com C, a build de release e o teste com dispositivo físico não foram executados nesta etapa; a fase continua aberta. |
| 2026-12-21 | Fase 2: interpretação das notificações D-Bus em Rust | Commit desta linha | O leitor D-Bus limitado foi compartilhado em `axia-codecs`; decodificação de `Notify`, redução de markup, limites de ações e montagem do JSON saíram do servidor C. Passaram três testes Rust do codec nas duas ordens de bytes e o teste de barramento simulado com 12 verificações, inclusive com a biblioteca da shell; passaram 21 testes Rust de Bluetooth, 10 do seletor e a integração Bluetooth. A identificação e restrição do remetente, os IDs, o transporte e os testes legados do servidor permanecem em C; não houve validação gráfica ou em release e a fase continua aberta. |
| 2026-12-21 | Fase 2: autenticação de notificações em Rust | Commit desta linha | A fila limitada de remetentes pendentes, verificação de resposta do barramento, consulta de restrições, expiração e posse das mensagens passaram ao Rust, com armazenamento fixo para 32 chamadas. Seis testes Rust cobrem também resposta forjada, falhas de identificação, limite, prazo e liberação; a integração com barramento simulado passou 12 verificações com as bibliotecas de codecs e da shell em depuração. Conexão e despacho D-Bus, IDs e testes legados ainda usam C; não houve teste gráfico ou de release e a fase continua aberta. |
| 2026-12-21 | Fase 2: serviço de notificações em Rust | Commit desta linha | Conexão, aquisição do nome, despacho de métodos, IDs e sinais das notificações passaram ao Rust e `server/src/hw/notifyd.c` foi removido. Oito testes Rust cobrem roteamento, IDs, fila e interpretação; a integração com barramento simulado passou 12 verificações com as bibliotecas de codecs e da shell em depuração. Em um `dbus-daemon` privado, `notify-send` entregou uma notificação e `gdbus` consultou as capacidades/informações e solicitou o encerramento. A biblioteca axia-codecs também compilou em release e passou nas 12 verificações de integração. O codec/transporte D-Bus e os testes de integração legados ainda usam C; não houve teste gráfico nem build completa do desktop em release e a fase continua aberta. |
| 2026-12-23 | Fase 2: ferramenta de teste de notificações em Rust | Commit desta linha | A ferramenta `notifyd-cli`, usada pelo teste de firewall em barramento privado, passou de C para Rust e agora também processa os prazos das solicitações pendentes. Um teste Rust inicia um barramento isolado e verifica a publicação e o fechamento de uma notificação; passou no Fedora 44 com a biblioteca de produção otimizada. As 12 verificações da integração legada também passaram. O transporte D-Bus, partes do firewall e o teste de barramento simulado continuam em C; a fase permanece aberta. |
| 2026-12-23 | Fase 2: integração de notificações em Rust | Commit desta linha | O teste do servidor de notificações contra um barramento simulado passou de C para Rust, mantendo os casos permitido, restrito, resposta forjada, erro, PID desconhecido e prazo expirado. A verificação de remetente forjado também exige que nenhuma resposta seja emitida antes da resposta do barramento. O teste passou no Fedora 44 com a biblioteca de produção otimizada; o transporte D-Bus e partes do firewall continuam em C, e a fase permanece aberta. |
| 2026-12-23 | Fase 2: configuração persistida de monitores em Rust | Commit desta linha | A interpretação e a geração do JSON das configurações de monitores passaram ao Rust, mantendo a leitura/escrita e a troca atômica do arquivo no C. Testes Rust cobrem formatos antigos, limites, nomes escapados, entradas inválidas e ABI; uma comparação com a implementação anterior verificou estado e saída JSON em casos representativos. A biblioteca otimizada e o teste de ABI passaram no Fedora 44. O controle de telas, a interface e a persistência em disco ainda não foram migrados; não houve alteração ou validação das configurações físicas. |
| 2026-12-23 | Fase 2: persistência de monitores em Rust | Commit desta linha | A leitura e a gravação do arquivo de configurações passaram ao Rust, com arquivo temporário exclusivo, sincronização e troca atômica no mesmo diretório; a leitura continua recusando links simbólicos. Testes Rust usam diretórios temporários para verificar permissões, colisões, links simbólicos, falhas e preservação do arquivo anterior; a ABI otimizada e a comparação com a implementação anterior passaram no Fedora 44. O controle de telas e sua interface continuam pendentes; as configurações físicas não foram alteradas nem validadas. |
| 2026-12-23 | Fase 2: cadastro de monitores em Rust | Commit desta linha | A busca e criação de configurações por identidade passaram ao Rust, preservando a capacidade de 16 entradas e o descarte da mais antiga. Testes cobrem repetição, truncamento e nomes apontando para o próprio cadastro; a ABI otimizada e uma comparação de 40 operações com o código anterior passaram no Fedora 44. O planejamento, controle das saídas e interface continuam pendentes; não houve validação em monitores físicos. |
| 2026-12-23 | Fase 2: confirmação de configurações de monitores em Rust | Commit desta linha | A consolidação dos monitores ativos nas configurações salvas e em uso passou ao Rust, preservando escala automática, posições, espelhamento e entradas desconectadas. Testes Rust cobrem capacidade e falhas sem mutação; uma comparação com a implementação anterior verificou configurações normais, vazias e listas cheias. O teste de ABI passou no Fedora 44 com a biblioteca otimizada; a aplicação dos modos, o planejamento e a interface continuam pendentes e não houve teste em monitores físicos. |
| 2026-12-23 | Fase 2: alterações de modo e espelhamento em Rust | Commit desta linha | O registro das alterações de resolução, escala, rotação e espelhamento, junto ao estado anterior para desfazer, passou ao Rust. Testes cobrem entradas inválidas sem mutação, capacidade e identificadores internos; a ABI otimizada e uma comparação com o código anterior passaram no Fedora 44. A escolha e aplicação de modos, o planejamento e a interface continuam pendentes; não houve alteração ou teste em monitores físicos. |
| 2026-12-23 | Fase 2: registro da disposição dos monitores em Rust | Commit desta linha | O registro das posições relativas à tela principal e do estado anterior para desfazer passou ao Rust, com validação das coordenadas e dos limites antes da alteração. Testes Rust cobrem coordenadas negativas, falhas sem mutação e ABI; uma comparação com o código anterior passou para diversas configurações e capacidades no Fedora 44. O cálculo do encaixe, a escolha da tela principal e a aplicação de modos continuam pendentes; não houve teste em monitores físicos. |
| 2026-12-23 | Fase 2: escolha da tela principal em Rust | Commit desta linha | A atualização da tela principal, das posições relativas e do estado anterior para desfazer passou ao Rust, com validação antes de publicar mudanças. Testes Rust cobrem tela ausente, coordenadas inválidas e ABI; a comparação com o código anterior e a ABI otimizada passaram no Fedora 44. O cálculo do encaixe e a aplicação dos modos continuam pendentes; não houve alteração ou teste em monitores físicos. |
| 2026-12-23 | Fase 2: testes de geometria de monitores em Rust | Commit desta linha | O teste de escala, conversão de coordenadas, dano, espelhamento, encaixe e ponteiro passou de C para Rust, exercitando a implementação existente pela ABI. Os quatro grupos passaram no Fedora 44 nas configurações GPU=0 e GPU=1. A matemática de saídas permanece em C e não houve teste em monitores físicos. |
| 2026-12-23 | Fase 2: geometria de monitores em Rust | Commit desta linha | A matemática de escala, projeção, espelhamento, áreas de dano, disposição, encaixe e ponteiro passou de `server/src/outputs.c` para Rust, mantendo a ABI existente. A suíte Rust cobre inclusive limites, ponteiros para a própria disposição e 5 mil posições; uma comparação com a versão anterior verificou 20 mil cenários e os limites de arredondamento. Os testes de cursor e atualização da interface passaram no Fedora 44 com e sem GPU; a ligação do servidor e do motor foi verificada em build otimizada. A aplicação dos modos e a comunicação com o hardware continuam pendentes; não houve teste em monitores físicos. |
| 2026-12-23 | Fase 2: disposição final do plano de monitores em Rust | Commit desta linha | A montagem das posições, o ajuste da disposição, a normalização e a construção das telas espelhadas saíram do planejador C e passaram ao Rust. Os testes Rust verificam a ABI, extensão, espelhamento e entradas inválidas; uma comparação com o algoritmo anterior passou em 10 mil disposições no Fedora 44. Identificação de conectores, seleção dos modos e aplicação ao hardware continuam pendentes; não houve teste em monitores físicos. |
| 2026-12-23 | Fase 2: seleção dos monitores em Rust | Commit desta linha | A seleção da tela principal salva e da ordem das saídas conectadas passou ao Rust, preservando o limite de quatro telas e o fallback para a primeira disponível. Testes Rust cobrem desconexão, limites e falhas sem mutação; uma comparação com a ordem anterior passou em 5.110 combinações no Fedora 44. A identificação dos conectores e seleção dos modos continuam na camada C; não houve teste em monitores físicos. |
| 2026-12-23 | Fase 2: estado de inatividade das telas em Rust | Commit desta linha | Os prazos, estágios e estado de desligamento e despertar saíram de `display.c`; o host ainda executa DPMS, redesenho e publicação dos eventos. Testes Rust cobrem prazos, rearme, falha, desconexão e chamadas reentrantes; a mesma integração passou com a implementação anterior e com a biblioteca otimizada, no Fedora 44 com e sem GPU. O hardware físico não foi acionado. |
| 2026-12-23 | Fase 2: rotação de telas em Rust | Commit desta linha | A rotação de retângulos, a cópia parcial de pixels e a conversão de coordenadas do ponteiro saíram de `display.c` para Rust, com verificação de dimensões e deslocamentos antes da cópia. Testes Rust cobrem quatro rotações, buffers com padding, regiões parciais e entradas inválidas; 10 mil casos foram comparados pixel a pixel com o código anterior. Um ensaio sintético de 120 quadros por rotação não indicou regressão evidente, e os testes de ABI passaram no Fedora 44 e com a shell otimizada. Não houve teste visual em monitores físicos. |
| 2026-12-23 | Fase 2: coloração de telas por software em Rust | Commit desta linha | A aplicação da tabela de cores da Luz Noturna aos pixels saiu de `display.c`, com validação de limites e cópia da tabela para tolerar memória compartilhada. Testes Rust cobrem recortes, transparência, padding, buffers inválidos e sobreposição; 10 mil imagens foram comparadas com o código anterior. Em um ensaio sintético de 60 quadros 1920×1080 no Fedora 44, o C levou 260 ms e o Rust 190 ms; isso não substitui medições na sessão real. O acionamento do hardware e a validação visual permanecem pendentes. |
| 2026-12-23 | Fase 2: aplicação e recuperação de telas em Rust | Commit desta linha | O estado das alterações pendentes, a primeira tentativa de restauração e o salvamento adiado passaram a Rust; o host continua aplicando os modos e publicando eventos. Testes Rust cobrem falhas consecutivas, invalidação, salvamento e a ponte do host; 200 mil transições foram comparadas com o estado anterior no Fedora 44. A aplicação ao hardware continua em C e não houve teste em monitores físicos. |
| 2026-12-23 | Fase 2: seleção de gama da Luz Noturna em Rust | Commit desta linha | A escolha entre gama de hardware e coloração por software, a construção das curvas e a recuperação de falhas saíram de `display.c`. Se uma saída falha após outra aceitar a curva, o código tenta neutralizar todas antes de ativar o software; uma falha na neutralização é registrada. Testes Rust usam backends simulados, sem alterar monitores físicos. A interface KMS e a validação visual ainda dependem do host. |
| 2026-12-23 | Fase 2: testes de EDID e modos em Rust | Commit desta linha | As verificações da identificação de monitores, integridade do EDID, escolha de modos, resoluções e frequências foram transferidas do teste C de hardware para Rust e continuam ligadas à ABI usada pelo compositor. O alvo também integra `test-platform` com `SKIP_RUST_TESTS=1`; o restante do teste de hardware ainda usa C. Os testes usam dados simulados, sem acessar monitores físicos. |
| 2026-12-23 | Fase 2: leitura de brilho de telas em Rust | Commit desta linha | A enumeração de `/sys/class/backlight`, leitura dos atributos e geração do JSON saíram de `display.c`; a escrita de brilho não foi alterada. Testes Rust usam sysfs temporário, incluindo links simbólicos, nomes fora de UTF-8, arquivos ausentes e truncamentos. A comparação com o C anterior verificou 300 árvores simuladas e diretório ausente no Fedora 44; a validação com dispositivo físico ainda está pendente. |
| 2026-12-23 | Fase 2: lista de monitores em Rust | Commit desta linha | A serialização da lista de telas, dos modos disponíveis e do estado da sessão passou para Rust. O backend C fornece um snapshot enquanto mantém os modos KMS vivos; `jbuf.c` e seu cabeçalho foram removidos. Testes Rust com backend simulado verificam monitor ausente, saída inativa, saída ativa, configurações salvas e entradas inválidas; quatro respostas completas, incluindo uma saída sem modos, coincidiram com as da versão anterior. Identificação de conectores e acesso KMS continuam no host C; sem teste visual em monitores físicos. |
| 2026-12-23 | Fase 2: identidade das saídas em Rust | Commit desta linha | A escolha da identidade por EDID ou conector e o sufixo de monitores repetidos saíram de `display.c`, mantendo os nomes de conectores fornecidos pelo backend. Testes Rust cobrem duplicatas, desconexão, EDID inválido e limites dos buffers; 50 mil combinações foram comparadas com a versão anterior e a lista completa foi verificada com saídas simuladas. A comunicação KMS continua em C; não houve teste em monitores físicos. |
| 2026-12-23 | Fase 2: montagem do plano de monitores em Rust | Commit desta linha | A coordenação da seleção dos monitores, modos, rotação, escala, posições e espelhamento saiu de `display.c`, reutilizando os componentes Rust existentes. Testes Rust exercitam a ABI, tela principal, rotação, espelhamento, limite de saídas e entradas inválidas; 20 mil planos simulados coincidiram com a implementação anterior. O backend KMS e a aplicação física dos modos continuam em C; não houve alteração de monitores reais. |
| 2026-12-23 | Fase 2: dados da lista de monitores em Rust | Commit desta linha | A coleta do estado ativo, EDID, modos e configurações salvas para a lista de telas passou a Rust, eliminando a estrutura intermediária e a montagem desses dados em C. O host obtém e libera o snapshot KMS após a chamada síncrona. Testes Rust cobrem múltiplas saídas, monitor principal, espelhamento, configurações salvas, brilho simulado e entradas inválidas; cinco respostas completas coincidiram com a versão anterior. O acesso KMS continua em C e não houve teste em monitores físicos. |
| 2026-12-23 | Fase 2: ações de disposição de monitores em Rust | Commit desta linha | Prévia e aplicação do encaixe, troca da tela principal e preparação do salvamento saíram de `display.c`, reutilizando geometria e configuração Rust. Testes Rust exercitam chamadas do host simulado, prévia, aplicação, desfazer, salvamento e falhas; 20 mil sequências simuladas tiveram estados e resultados iguais aos da versão anterior. O host ainda acessa o KMS e aciona a gravação da configuração em Rust; não houve alteração de monitores físicos. |
| 2026-12-23 | Fase 2: solicitações de modo em Rust | Commit desta linha | A validação de rotação e escala, identificação do conector, seleção do modo e confirmação do estado para desfazer passaram a Rust, assim como a seleção inicial do KMS e a ação de espelhamento. O host ainda enumera e libera as saídas KMS. Testes Rust cobrem frequência, resolução ausente, escala, conectores desconectados, escolha inicial e desfazer; 20 mil sequências simuladas coincidiram com o comportamento anterior. Não houve alteração em monitores físicos. |
| 2026-12-23 | Fase 2: coordenação de inatividade em Rust | Commit desta linha | O disparo dos estágios de inatividade, o despertar e a agregação das chamadas DPMS passaram a Rust; o host mantém as chamadas ao backend e a publicação de eventos. Testes Rust cobrem callbacks reentrantes, ausência de monitores, falha total e parcial e o fallback para uma saída. A comparação com a versão anterior passou em 20 mil sequências simuladas. O hardware físico não foi acionado. |
| 2026-12-23 | Fase 2: estado residente de monitores em Rust | Commit desta linha | O estado global de monitores e o contador de hotplug passaram a pertencer ao Rust. A ponte C valida tamanho e offsets antes do primeiro uso, inclusive antes da inicialização, e mantém um ponteiro para os acessos posteriores. Testes Rust exercitam o layout, inicialização, ações e reentrada, comparando também o host anterior. Em três microensaios de 20 milhões de pares de leituras de temperatura e LUT, o host anterior levou 84–88 ms e a ponte 91–96 ms; isso não mede o desempenho da sessão. O backend de telas permanece parcialmente em C; sem teste em monitores físicos. |
| 2026-12-23 | Fase 2: interface residente de monitores em Rust | Commit desta linha | Planejamento, seleção inicial, sincronização, consultas de estado, disposição, espelhamento e captura passaram a ser expostos diretamente pelo Rust. O callback do host é copiado antes da chamada, permitindo reentrada sem empréstimo ativo. Testes Rust cobrem persistência em diretório temporário, reentrada, seleção e estado; cinco respostas completas coincidiram com o host anterior. Em três microensaios de 20 milhões de pares de leituras, a ponte anterior levou 89–92 ms e as funções Rust 83–89 ms; isso não mede FPS. A ligação do servidor e os testes de inicialização e despacho de hardware passaram com backends simulados. O restante do host e KMS continua em C. |
| 2026-12-23 | Fase 2: interface de inatividade em Rust | Commit desta linha | Os pontos de entrada de configuração, atividade, timeout, desligamento e despertar saíram de `display.c`. Rust consulta as saídas e invoca o backend DPMS sem manter empréstimos durante callbacks reentrantes; o KMS ainda é C. Testes Rust cobrem falhas parciais, fallback, chamadas recursivas durante DPMS e eventos; 30 mil sequências simuladas coincidiram com a interface anterior. Não houve acionamento de monitores físicos. |
| 2026-12-23 | Fase 2: interface da Luz Noturna em Rust | Commit desta linha | A coordenação da temperatura, da gama e da coloração de pixels saiu de `display.c`, preservando chamadas reentrantes de redesenho e usando o backend KMS para gama. Testes Rust com monitores simulados cobrem hardware, software, falha parcial, limites e reentrada; a integração também passou com o host anterior e com a biblioteca otimizada. O teste integra `test-platform` com `SKIP_RUST_TESTS=1`; não houve teste em monitores físicos. |
| 2026-12-24 | Migração do compositor: regiões de entrada Wayland | Commit desta linha | A geometria, cópia, consulta e subtração das regiões de entrada saíram de `wl.c` para Rust, preservando a região pendente até o commit e o comportamento de falha de alocação. Testes Rust comparam 5 mil operações com uma referência por pixel; passaram 602 verificações de integração Wayland e a compilação completa GPU=1 no Fedora 44. A ligação Wayland e parte dos testes de integração continuam em C; a migração de `wl.c` permanece em andamento. O nome exibido pelo compositor foi atualizado para Axia; identificadores de compatibilidade foram mantidos. |
| 2026-12-24 | Migração do compositor: protocolo de regiões Wayland | Commit desta linha | A criação, os pedidos e a destruição de `wl_region` passaram a Rust, e o host C mantém apenas um ponteiro opaco para a região. O teste de integração foi reescrito em Rust: envia pedidos pelo socket Wayland e verifica cópias pendentes, destruição e seleção entre superfície e subsuperfície. A ponte do teste para a superfície ainda em C é temporária. Passaram o teste com GPU=0/1, a compilação do servidor GPU=1 e as regressões de ativação, tela cheia e prévia no Fedora 44; não houve teste na sessão física. |
| 2026-12-24 | Migração do compositor: estado de entrada das superfícies | Commit desta linha | O estado atual e pendente das regiões, sua confirmação, consulta e liberação passaram a Rust; a superfície ainda em C mantém uma estrutura de ABI inicializada com zeros. Os testes Rust cobrem substituição, cópia independente, confirmação repetida, limpeza e falha de cópia por limite de tamanho. Passaram integração por socket Wayland com GPU=0/1, compilação do servidor GPU=1 e regressões de ativação, tela cheia e prévia no Fedora 44; sem alteração da sessão física. |
| 2026-12-24 | Migração do compositor: protocolo de subsuperfícies | Commit desta linha | Registro e despacho de `wl_subcompositor` e `wl_subsurface` passaram a Rust, com acesso transitório à árvore C das superfícies. A destruição de uma superfície invalida o recurso de subsuperfície antes de liberar a memória; papéis duplicados, pai igual ou descendente são recusados, assim como a capacidade esgotada. Testes Rust exercitam socket Wayland real, ambas as ordens de destruição e os erros de protocolo, com GPU=0/1; compilação do servidor GPU=1 e regressões de região, ativação, tela cheia e prévia passaram no Fedora 44. Ordenação e modos de sincronização mantêm o comportamento anterior e continuam pendentes. Não houve teste na sessão física. |
| 2026-12-24 | Migração do compositor: controle de apresentação Wayland | Commit desta linha | O protocolo `wp_tearing_control_v1`, sua descrição e o estado pendente/aplicado da preferência de apresentação passaram a Rust; o código C gerado para esse protocolo saiu do build. A ponte para a superfície C é temporária. Teste Rust por socket Wayland cobre commit, retorno ao modo sincronizado, controle duplicado e destruição do recurso e da superfície; passou com GPU=0/1. A descrição Rust foi comparada à saída do `wayland-scanner`; passaram cinco testes da política de jogo no Fedora 45; a compilação GPU=1 e regressões de região, subsuperfície, ativação, tela cheia e prévia passaram no Fedora 44. Não houve medição de latência ou teste em jogo físico. |
| 2026-12-24 | Migração do compositor: recorte e escala Wayland | Commit desta linha | O protocolo `wp_viewporter`, sua descrição e os estados pendente e aplicado de recorte e escala passaram a Rust; o servidor não compila mais o código C gerado desse protocolo, e a ponte da superfície C é temporária. A destruição do controle preserva o recorte aplicado até o próximo commit, a recuperação da GPU não confirma alterações pendentes e o comando de remoção exige os quatro valores previstos no protocolo. Testes Rust por socket cobrem recorte, escala, confirmações, destruição e erros com GPU=0/1; descrição comparada ao `wayland-scanner`, servidor e testbench compilados, e regressões de região, subsuperfície, apresentação, ativação, tela cheia e prévia passaram no Fedora 44. As validações de tamanho fracionário sem destino e recorte fora do buffer continuam pendentes; sem teste visual físico. |
| 2026-12-24 | Migração do compositor: validação de recorte no commit | Commit desta linha | A validação Rust rejeita origem fracionária sem destino e recorte fora do buffer antes de aplicar qualquer estado pendente. Os valores 24.8 são preservados exatamente; limites consideram escala, transformação e o buffer atual ou pendente, incluindo anexo nulo. Testes Rust exercitam o commit real, erros de protocolo, DMA-BUF simulado, memória compartilhada Wayland real e as oito transformações; passaram com GPU=0/1, junto da compilação GPU=1 e regressões de região, subsuperfície, apresentação, ativação, tela cheia e prévia no Fedora 44. O desenho transformado de buffers continua pendente; sem teste visual físico. |
| 2026-12-24 | Migração do compositor: movimento relativo do ponteiro | Commit desta linha | O protocolo e o envio de movimento relativo passaram a Rust, sem alocação por evento no código Rust; o servidor deixou de compilar o código C gerado desse protocolo. Testes Rust com dois clientes Wayland verificam foco, arredondamento, ordem, quadros, versões e destruição dos recursos; passaram em builds GPU=0/1. A descrição coincidiu com `wayland-scanner`, servidor com GPU=0/1 e testbench compilaram, e regressões de recorte, apresentação, subsuperfície, região, ativação, tela cheia e prévia passaram no Fedora 44. Em três pares de microensaios fixados à mesma CPU, cada mediana de mil envios por socket foi 0,432–0,450 ms no C anterior e 0,424–0,425 ms em Rust; não mede latência real de jogo nem frequência do monitor. Sem teste físico em jogo. |
| 2026-12-24 | Migração do compositor: política de captura do ponteiro | Commit desta linha | As transições de bloqueio e liberação passaram a Rust; o atalho e o tempo limite do testbench também passaram a Rust, e o teste C foi substituído por testes Rust. Foram comparadas 7.080 combinações com o código anterior. Uma compilação limpa detectou que a etapa anterior havia removido o descritor cliente de movimento relativo necessário ao testbench; a dependência foi restaurada. Servidor, testbench e clientes de teste compilaram com GPU=0/1; os testes de captura e regressões Wayland passaram no Fedora 44. Em microensaio de 20 milhões de chamadas, o C inline levou 3,1–4,3 ms e a ponte Rust 62,9–67,3 ms; o laço C pode ser otimizado e o resultado não mede latência em jogo. O protocolo de restrição e a árvore de superfícies continuam parcialmente em C; sem teste físico em jogo. |
| 2026-12-24 | Migração do compositor: limites do ponteiro confinado | Commit desta linha | O cálculo dos limites escalados e o ajuste das coordenadas passaram de `wl.c` para Rust, preservando o arredondamento e a ordem das escritas. Coordenadas nulas, limites vazios e geometria não finita ou fora do intervalo inteiro são ignorados. Os testes Rust verificam 2.880 combinações, escalas, limites fracionários e ponteiros aliased; passaram sete testes de captura e regressões Wayland de movimento relativo, região, subsuperfície, apresentação e recorte. O servidor compilou com GPU=0/1 no Fedora 44; sem teste em jogo físico. A geometria da superfície e o protocolo de restrição continuam parcialmente em C. |
| 2026-12-24 | Migração do compositor: restrições do ponteiro Wayland | Commit desta linha | O registro e as descrições do protocolo, a criação e destruição dos recursos, os eventos e o estado de bloqueio/confinamento saíram de `wl.c` para Rust; o servidor deixou de compilar o código C gerado desse protocolo. A árvore de superfícies continua em C, consultada por uma ponte para foco e geometria. Testes Rust por socket Wayland cobrem bloqueio, confinamento, foco, liberação de emergência, objetos substituídos, destruição, pedido duplicado e descritores; passaram com GPU=0/1. O servidor compilou com GPU=0/1, testbench e cliente DMA-BUF foram recompilados, e a suíte `test-platform` passou com `SKIP_RUST_TESTS=1` no Fedora 44. Como antes, os pedidos de região e dica de posição ainda não são aplicados, e somente uma restrição é acompanhada; sem teste físico em jogo. |
| 2026-12-24 | Migração do compositor: inibição de ociosidade Wayland | Commit desta linha | O protocolo, os inibidores e a consulta de inibição passaram de `wl.c` para Rust, e o servidor deixou de compilar o código C gerado do protocolo. Cada inibidor acompanha a destruição da superfície por um listener Wayland, evitando que um endereço antigo reutilizado por outra superfície mantenha a tela ligada. A consulta de mapeamento ainda usa uma ponte para a árvore de superfícies em C. Testes Rust por socket cobrem múltiplos inibidores, mapeamento, destruição em ambas as ordens, fechamento da conexão e descritores; passaram com GPU=0/1. Servidor compilado com GPU=0/1, clientes recompilados e `test-platform` executado com `SKIP_RUST_TESTS=1` no Fedora 44; sem teste visual na sessão física. |
| 2026-12-24 | Migração do compositor: formatos de cursor Wayland | Commit desta linha | O protocolo `wp_cursor_shape_v1`, seus descritores, os recursos e a validação das formas passaram de `wl.c` para Rust; o servidor deixou de compilar o código C gerado desse protocolo. Rust verifica o cliente com foco, e uma ponte atualiza o estado gráfico ainda em C. Testes Rust por sockets Wayland cobrem dois clientes, foco, dispositivos de ponteiro e tablet, ciclo de vida, valores inválidos e descritores; passaram com GPU=0/1. O servidor compilou com GPU=0/1, clientes foram recompilados e `test-platform` passou com `SKIP_RUST_TESTS=1` no Fedora 44. Mantido o comportamento anterior: versão 1 anunciada, aceitação das formas 35–36 de versão 2 e ausência de validação do serial; sem teste visual na sessão física. |
| 2026-12-24 | Migração do compositor: escala fracionária Wayland | Commit desta linha | O protocolo `wp_fractional_scale_v1`, seus descritores, o objeto e a escala preferida da superfície passaram para Rust; o servidor deixou de compilar o código C gerado desse protocolo. O armazenamento da superfície e o evento de escala inteira continuam em C, com ponte temporária também na fixture do teste. Testes Rust por socket verificam escala inicial e alterações, arredondamento, ausência de eventos repetidos, clientes `wl_surface` v1 e v6, recriação, destruição e pedido duplicado; passaram com GPU=0/1. O servidor compilou com GPU=0/1, clientes foram recompilados e `test-platform` passou com `SKIP_RUST_TESTS=1` no Fedora 44; sem teste visual na sessão física. |
| 2026-12-24 | Migração do compositor: apresentação de quadros Wayland | Commit desta linha | O protocolo `wp_presentation`, os descritores e as filas de feedback pendente, confirmado e enviado passaram para Rust; o servidor deixou de compilar o código C gerado do protocolo. A seleção das saídas permanece ligada à árvore de superfícies em C. Testes Rust por socket verificam relógio, ordem dos commits e descartes, apresentação com timestamp de 64 bits, saídas de clientes distintos e destruição; outro teste exercita o commit real de `wl_surface`. As fixtures de superfície e saídas continuam temporariamente em C. Servidor compilado e testes passaram com GPU=0/1; clientes recompilados e `test-platform` aprovado com `SKIP_RUST_TESTS=1` no Fedora 44. Sem medição física de quadros ou teste em jogo. |
| 2026-12-24 | Migração do compositor: callbacks de quadros de superfície | Commit desta linha | A criação de `wl_surface.frame`, as filas pendente e confirmada, a entrega de `wl_callback.done` e sua limpeza passaram de `wl.c` para Rust. Teste Rust por socket usa pedidos e commits reais de `wl_surface` e verifica múltiplos commits, ordem, timestamps, remoção antecipada e destruição silenciosa da superfície; a fixture que acessa a superfície ainda é C. Testes de apresentação e recorte e a build do servidor passaram com GPU=0/1; `test-platform` passou com `SKIP_RUST_TESTS=1` no Fedora 44. A estrutura da superfície e os laços de renderização permanecem em C; sem teste visual ou medição física de fluidez. |
| 2026-12-24 | Migração do compositor: decorações xdg e KDE | Commit desta linha | Os protocolos de decoração xdg e KDE, descritores, modos e estado compartilhado passaram de `wl.c` para Rust; o aplicativo isolado usa os mesmos descritores Rust. Cada objeto acompanha a destruição da superfície por listener Wayland, inclusive objetos antigos substituídos; o toplevel ativo também deixa de apontar para a superfície liberada. A atualização visual e o configure xdg ainda usam pontes para a superfície em C. Teste Rust por socket cobre prioridade entre protocolos, trocas ao vivo, configure, múltiplos objetos e destruição; passou com GPU=0/1. Servidor compilou sem os cabeçalhos gerados de decoração, clientes os regeneraram, o teste do aplicativo isolado passou e `test-platform` passou com `SKIP_RUST_TESTS=1` no Fedora 44. Mantidos os comportamentos anteriores para modos inválidos e decorações duplicadas; sem teste visual na sessão física. |
| 2026-12-24 | Migração do compositor: posicionamento de menus xdg | Commit desta linha | Os pedidos de `xdg_positioner`, seu estado e a geometria de âncora, gravidade, inversão e ajuste aos limites passaram de `wl.c` para Rust. A consulta da posição da superfície e da área do monitor permanece em C, assim como a descrição gerada do protocolo xdg-shell e a fixture temporária. Teste Rust por socket cobre posição, offsets, inversão, ajuste, múltiplos monitores e ciclo de vida; 100 mil combinações de dimensões positivas foram comparadas ao cálculo C anterior. Servidor e teste passaram com GPU=0/1, e `test-platform` passou com `SKIP_RUST_TESTS=1` no Fedora 44. Mantidos os comportamentos anteriores: ajuste às bordas independente das flags, pedidos reativos sem efeito e validação incompleta dos parâmetros; sem teste visual na sessão física. |
| 2026-12-26 | Overview: montagem residente da prévia minimizada | Commit desta linha | O quadro da janela monta e remove em Rust a prévia de superfícies minimizadas elegíveis, acompanhando a projeção da sessão e preservando a ordem das camadas. Temas, ícones e escalas incompatíveis mantêm o componente anterior; hosts antigos conservam a montagem anterior. Testes cobrem elegibilidade, mudança de plano e limpeza sem afetar elementos vizinhos. Passaram 1.069 testes da shell (11 ignorados), a integração da prévia em claro e escuro, Overview, inicialização e gestos; as capturas nativas coincidem byte a byte com as anteriores. Servidor compilado com GPU=1. Evidências em `build/validation/overview-resident-placeholder`. Falta teste físico; nenhuma alegação de ganho de desempenho. |
| 2026-12-26 | Moldura: visibilidade de janelas na sessão Rust | Commit desta linha | O quadro nativo decide se o nó externo aparece, diretamente pelo desktop, minimização e posição no Overview; o tema informa quando a animação de saída ainda está ativa. Hosts antigos e temas sem quadro nativo mantêm o cálculo anterior. Um teste Rust cobre as transições e outro verifica pixels da animação, troca de desktop e ausência de alterações de `display` pelo JS, inclusive o caminho antigo. Passaram 1.070 testes da shell (11 ignorados), nove contratos LPK, as integrações de visibilidade, prévia, Overview, comandos, moldura e redimensionamento e as animações de desktop nos caminhos nativo e antigo. A primeira execução da animação com movimento reduzido falhou numa captura e passou ao repetir; falta teste físico. Servidor compilado com GPU=1; sem medição de ganho de desempenho. |
| 2026-12-26 | Moldura: áreas de redimensionamento na cena Rust | Commit desta linha | A sessão cria, posiciona e remove os oito nós de redimensionamento, validando o alvo antes de encaminhar a pressão. O início do arraste, os limites e as janelas ligadas continuam no adaptador JS; hosts antigos e temas sem quadro nativo preservam as áreas React. O teste Rust cobre maximização, Overview, desativação e pressão atrasada; a integração em claro/escuro verifica as oito bordas, propagação dos eventos, foco antes dos ouvintes globais e os dois caminhos. Passaram 1.071 testes da shell (11 ignorados), nove contratos LPK e as integrações de redimensionamento, Overview, prévia, barra de título, moldura, visibilidade e animação de desktop. Servidor compilado com GPU=1. Falta teste físico do arraste; sem medição de ganho de desempenho. |
| 2026-12-26 | Moldura: foco nativo ao redimensionar | Commit desta linha | A pressão na área nativa valida e foca a janela na sessão Rust, publicando a atualização ao espelho antes de pedir ao adaptador que inicie o arraste. A janela já focada não recebe revisão redundante e eventos atrasados continuam recusados. Testes Rust e a integração com duas janelas confirmam a ordem e a ausência de chamada ao wrapper JS de foco; o caminho antigo mantém seu comportamento. Passaram 1.071 testes da shell (11 ignorados), nove contratos LPK e as integrações de redimensionamento, Overview, atalhos, barra de título e visibilidade. Servidor compilado com GPU=1. Limites, janelas ligadas e início do arraste continuam no adaptador JS; falta teste físico. |
| 2026-12-26 | Moldura: limites de redimensionamento na sessão Rust | Commit desta linha | A sessão prepara limites por monitor, tamanhos mínimos e janelas encaixadas ligadas; o adaptador valida os vínculos, inicia e conclui o arraste e mantém a reserva para dados ou vínculos indisponíveis. O teste de integração compara os planos nativo e antigo em claro e escuro, atualiza os tamanhos mínimos e conclui um arraste vinculado simulado. Passaram 1.072 testes da shell (11 ignorados), nove contratos LPK e as integrações de redimensionamento, visibilidade, Overview, prévia, comandos e animação de desktop. Servidor compilado com GPU=1. Falta teste físico do arraste; não houve medição de desempenho. |
| 2026-12-27 | Moldura: invalidação de planos de redimensionamento | Commit desta linha | A sessão associa ao plano as revisões das janelas, o desktop, o estado do Overview e a revisão dos dados sincronizados do tema. O adaptador descarta planos que ficaram antigos durante a publicação do foco; temas antigos mantêm a reserva. A integração altera o tamanho mínimo ou minimiza uma janela ligada em um assinante reentrante e verifica que o arraste usa os dados novos, em claro e escuro. Os testes de bordas e planos entram no CI GPU=1. Passaram 1.072 testes da shell (11 ignorados), nove contratos LPK e as integrações de redimensionamento, visibilidade e Overview. Servidor compilado com GPU=1; falta teste físico. |
| 2026-12-27 | Moldura: início do redimensionamento no controlador Rust | Commit desta linha | A sessão inicia o arraste no controlador Rust usando seus limites e vínculos atuais; ela consome cada plano uma vez e o recusa se mudou desde a pressão. Uma ponte de capacidade expõe a operação ao host; hosts anteriores mantêm `lord.wm.grab`. Testes Rust verificam invalidação do plano, limites, restrições, botão pressionado e arraste no controlador; a integração compara planos e fluxo com início simulado nos caminhos nativo, host anterior e legado. Passaram 1.073 testes da shell (11 ignorados), nove contratos LPK e as integrações de bordas, visibilidade, comandos e Overview. Servidor compilado com GPU=1. O encerramento ainda passa pelo adaptador JS; falta teste físico. |
| 2026-12-27 | Moldura: conclusão nativa do redimensionamento | Commit desta linha | O controlador entrega a soltura à sessão dona do arraste, que aplica a geometria e identifica as janelas ligadas em Rust; o adaptador recebe apenas a confirmação e a atualização do modelo. Arrastes legados e ausência de dados do tema continuam no caminho anterior. Testes Rust cobrem o ciclo de arraste, janelas ligadas, cancelamento, sessão destruída e entrega única; a integração cobre os três caminhos e evita aplicação dupla. Passaram 1.074 testes da shell (11 ignorados), nove contratos LPK e integrações de bordas, planos e visibilidade. Servidor compilado com GPU=1; falta teste físico. |
| 2026-12-27 | Moldura: entrada do ponteiro no Overview | Commit desta linha | A sessão define a passagem do ponteiro pelo nó externo conforme as posições do Overview, inclusive após troca ou desvinculação do nó pai. Hosts anteriores conservam o estilo React. A integração compara os dois caminhos, verifica que a área vazia deixa o fundo receber o ponteiro, que o conteúdo transformado permanece alcançável e que o JS não altera o estilo no caminho nativo; o teste entra no CI GPU=1. Passaram 1.075 testes da shell (11 ignorados), nove contratos LPK e as integrações do Overview, prévia, bordas e visibilidade. Servidor compilado com GPU=1; sem medição física. |
| 2026-12-27 | Moldura: geometria das janelas na sessão Rust | Commit desta linha | A sessão calcula e aplica a posição, o tamanho e as margens com base no modelo e nas áreas úteis de cada monitor; a geometria reage a maximização, Overview e atualização da área útil. O tema opta pelo caminho nativo ao sincronizar os fatos; hosts antigos, dados inválidos e estilos com posições internas próprias mantêm o cálculo anterior. Testes Rust cobrem dois monitores e janelas sem redimensionamento; a integração compara aparência e hit test em claro e escuro, mudanças de área útil e troca entre proprietários, inclusive após dados inválidos. Passaram 1.076 testes da shell (11 ignorados), nove contratos LPK e as integrações de Overview, redimensionamento, visibilidade, prévia e animação de desktop. Servidor compilado com GPU=1; falta teste físico e medição de desempenho. |
| 2026-12-27 | Moldura: limites de movimento na sessão Rust | Commit desta linha | A sessão prepara as áreas úteis, os limites e o tamanho de restauração para arrastar pela barra de título; o adaptador verifica o nó, a geometria e as revisões antes de iniciar o arraste, preservando a reserva para hosts e dados incompatíveis. A integração compara os planos nativo e anterior em claro e escuro, com janelas normais, encaixadas e maximizadas, além de dados e revisões antigos. Passaram 1.076 testes da shell (11 ignorados), integrações de barra de título, geometria, bordas e redimensionamento e nove contratos LPK. Servidor compilado com GPU=1. O início e a conclusão do movimento ainda usam o adaptador JS; falta teste físico. |
| 2026-12-27 | Moldura: início do movimento no controlador Rust | Commit desta linha | O controlador inicia o arraste com limites da sessão e a mesma conversão de áreas, encaixe e restauração da ponte anterior. A sessão consome cada plano uma vez e recusa alterações de janela, vínculo ou fatos; hosts anteriores conservam o início pelo adaptador. Testes Rust cobrem limites, botão pressionado, movimento e invalidação; a integração compara os três caminhos em claro e escuro, simula o início e verifica a recusa sem botão. Passaram 1.077 testes da shell (11 ignorados), nove contratos LPK e as integrações de movimento, barra de título e redimensionamento. Servidor compilado com GPU=1. A conclusão do movimento continua no adaptador JS; falta teste físico. |
| 2026-12-27 | Moldura: conclusão do movimento na sessão Rust | Commit desta linha | A sessão proprietária conclui o arraste, aplica posição e restauração e escolhe o monitor pela posição do ponteiro. O Snap Assist nativo abre após a publicação da janela; temas com assistente legado recebem uma oferta com o monitor escolhido. A reserva anterior continua para arrastes não pertencentes à sessão ou fatos indisponíveis. Testes Rust comparam os resultados antigo e nativo para movimento, encaixe e janelas desencaixadas em dois monitores, verificam o início e a conclusão no controlador e a ordem de abertura do assistente. A integração simula o encaminhamento ao tema legado e a prevenção de conclusão dupla. Passaram 1.079 testes da shell (11 ignorados), nove contratos LPK e as integrações de movimento, barra de título, redimensionamento e Overview. Servidor compilado com GPU=1; falta teste físico do arraste. |
| 2026-12-27 | Moldura: validação e início atômicos do movimento | Commit desta linha | A sessão valida o vínculo, as revisões e a geometria e inicia o controlador na mesma chamada, sem transmitir o plano completo de limites ao JS. A operação descarta qualquer plano pendente do protocolo anterior; dados incompatíveis retornam à reserva e ausência de botão não inicia outro arraste. Hosts antigos mantêm o protocolo anterior. Testes Rust cobrem campos inválidos, revisão e início/conclusão pelo controlador e ABI; a integração cobre modo claro/escuro, rejeição de dados antigos, alteração reentrante, ausência de botão e os caminhos de reserva e conclusão. Passaram 1.079 testes da shell (11 ignorados), nove contratos LPK e as integrações da barra, movimento e redimensionamento. Servidor compilado com GPU=1; falta teste físico. |
| 2026-12-27 | Moldura: validação e início atômicos do redimensionamento | Commit desta linha | A sessão retém os limites e as janelas ligadas após a pressão, publica o foco e valida os vínculos e revisões recebidos do espelho antes de iniciar o controlador. O efeito nativo não transporta mais o plano completo; hosts anteriores mantêm o protocolo antigo e dados alterados durante a publicação usam a reserva. Testes Rust cobrem a invalidação, os vínculos e a chamada com o controlador; a integração em claro e escuro cobre ausência de botão, janelas ligadas, prevenção de conclusão dupla e alterações reentrantes. Passaram 1.079 testes da shell (11 ignorados), nove contratos LPK e as integrações de bordas, barra de título, movimento e redimensionamento. Servidor compilado com GPU=1; falta teste físico. |
| 2026-12-27 | Moldura: prévia de encaixe na cena Rust | Commit desta linha | A sessão calcula a área com os mesmos tamanhos mínimos e vizinhos e desenha a prévia imediatamente abaixo da janela, atualizando a aparência e removendo o nó ao sair da zona, cancelar ou fechar. O tema padrão opta pelo desenho nativo; hosts, temas ou vínculos incompatíveis mantêm a prévia React. Um recurso exclusivo de teste simula a zona no compositor: capturas nativas e anteriores coincidiram pixel a pixel em claro e escuro e o hit test passou através da prévia. Passaram 1.080 testes da shell (11 ignorados), nove contratos LPK, as integrações de Overview, geometria, movimento, redimensionamento e superfícies, e o encerramento instalado. Para o último, uma sobra ignorada do tema classic sem manifesto foi isolada e o manifesto gerado foi refeito temporariamente; ambos foram restaurados. Servidor normal compilado com GPU=1; capturas em `build/validation/native-snap-preview`. A prévia ainda usa o estado e a montagem de janela existentes; falta teste físico e medição de desempenho. |
| 2026-12-27 | Moldura: reserva de arraste na barra nativa | Commit desta linha | Quando o controlador principal não inicia e há geometria sincronizada, a barra captura o ponteiro e move a janela pela sessão Rust. Se os fatos desaparecerem, transfere os deslocamentos ao caminho antigo sem salto; hosts anteriores e vínculos incompatíveis usam esse caminho desde o início. O tema não mantém mais ouvintes globais de movimento e soltura por janela em repouso: instala-os apenas para a reserva antiga e remove-os na soltura ou desmontagem. Testes Rust cobrem movimento, troca de proprietário e perda dos fatos; a integração em claro e escuro cobre a reserva nativa, a antiga, o host anterior, a passagem entre caminhos e a soltura. Passaram 1.081 testes da shell (11 ignorados), nove contratos LPK e as integrações de barra de título, bordas, movimento, Overview e superfícies. Servidor compilado com GPU=1; falta teste físico e medição de desempenho. |
| 2026-12-27 | Dock: seleção das prévias na sessão Rust | Commit desta linha | A seleção das janelas por identidade da Dock, ordem e limite de 128 saiu do filtro JS e passou a usar o modelo e o catálogo da sessão; janelas PiP ficam de fora. O adaptador mantém a seleção anterior para hosts ou catálogos incompatíveis. Testes Rust cobrem aplicativos nativos, pacotes, Linux, identidades desconhecidas, ordem, PiP e limite; a integração compara o caminho nativo com o host anterior em claro e escuro, inclusive após fechar uma janela. Passaram 1.082 testes da shell (11 ignorados), as integrações da Dock e nove contratos LPK. Servidor compilado com GPU=1; a interface e a captura da prévia ainda dependem de JS, sem medição física de desempenho. |
| 2026-12-27 | Dock: rodízio das capturas em Rust | Commit desta linha | O Rust registra os destinos das miniaturas e escolhe qual janela capturar, mantendo o rodízio e o orçamento agregado; o compositor pinta o alvo validado. Hosts anteriores preservam o laço JS. Testes Rust cobrem rodízio, janela protegida, destino removido e fechamento; a integração compara as cores de duas prévias e sua atualização em claro e escuro com o caminho anterior. Passaram 1.083 testes da shell (11 ignorados), as integrações da Dock e nove contratos LPK. Servidor compilado com GPU=1; a montagem da interface e os timers seguem em JS, sem medição física de desempenho nem captura Wayland real nessa integração. |
| 2026-12-27 | Dock: cartões de prévia no host Rust | Commit desta linha | Os cartões, botões, paginação e imagens agora são nós nativos; o host associa destinos por geração e rejeita IDs reciclados. Ícones de aplicativos Rust ou com descrição nativa usam essa view; ícones React personalizados e hosts antigos conservam a apresentação anterior. A integração cobre conteúdo alterado, proteção, restauração, fechamento, foco, paginação e entrada/saída do ponteiro nos dois caminhos. Em capturas de 1000 × 700 houve 72 pixels diferentes no modo claro e nenhum no escuro; os centros das miniaturas coincidiram. Passaram 1.084 testes da shell (11 ignorados), integrações da Dock e nove contratos LPK; servidor compilado com GPU=1. Dados, timers e ações de janela ainda passam por JS; sem teste físico de desempenho ou captura Wayland real. |
| 2026-12-27 | Dock: foco e paginação de prévias em Rust | Commit desta linha | O controlador nativo verifica a página apresentada, as revisões das janelas e do catálogo e a identidade antes de focar ou virar a página. A sessão publica o modelo atualizado; views antigas ou desatualizadas recorrem ao adaptador. O fechamento continua consultando guardas JS. Testes Rust cobrem páginas antigas, alterações de contagem, cartão inválido e foco de janela minimizada em outro desktop; a integração verifica os caminhos nativo e antigo, a recusa de fechamento e a atualização do modelo. Passaram 1.086 testes da shell (11 ignorados), integrações da Dock e nove contratos LPK; servidor compilado com GPU=1. Dados, timers e guardas continuam em JS; sem teste físico nem janela Wayland real nessa integração. |
| 2026-12-27 | Dock: agendamento nativo das capturas | `2cd0e106` | O host nativo agenda as capturas, o prazo de saída, a verificação de tela cheia e o ajuste das dimensões das fontes, sem o ciclo JS de 20 Hz. Fontes antigas pedem atualização ao adaptador e ícones React ou hosts anteriores preservam a reserva. Passaram 21 testes unitários relacionados e a integração com capturas em claro/escuro; sem teste físico ou janela Wayland real. A abertura e um polling de compatibilidade permaneciam em JS. |
| 2026-12-28 | Dock: atualização por eventos durante a prévia nativa | Commit desta linha | A view com agendamento nativo elimina também o polling JS periódico enquanto está aberta. Mudanças nos vínculos de nós das janelas são agrupadas e notificam a prévia após o commit; o adaptador anterior volta a agendar capturas ao desmontar a view nativa. A integração em claro/escuro verifica ausência de polling com ponteiro na Dock e no painel, alteração de tamanho, remoção e chegada tardia do nó, proteção, troca para a reserva, captura, foco, paginação e fechamento. O teste falhou ao desativar a notificação e ao restaurar o polling anterior. Passaram a integração da Dock, a seleção de janelas e nove contratos LPK. A abertura, os dados do tema e guardas de fechamento ainda atravessam JS; sem medição física de desempenho ou captura Wayland real nesta entrega. |
| 2026-12-28 | Dock: abertura de prévias no agendador Rust | Commit desta linha | O prazo inicial de 140 ms passa ao agendador nativo, que desperta o adaptador apenas para consultar novamente o ponteiro e as janelas atuais. Saída, troca ou desmontagem cancelam o prazo; hosts anteriores mantêm o timer JS. Passaram 22 testes Rust ligados às prévias, a integração em claro e escuro com cancelamento e caminho anterior, e nove contratos LPK. As capturas mantiveram 72 pixels diferentes no claro e nenhum no escuro entre os renderizadores. Servidor compilado com GPU=1; sem medição física de desempenho ou captura Wayland real. |
| 2026-12-28 | Testes: cliente XWayland da área de transferência em Rust | Commit desta linha | A fixture Xlib usada pelo `clipboard-x11-check` foi reescrita em Rust e é compilada apenas para o teste; o arquivo e o alvo C foram removidos. Ela preserva INCR de 1 MiB nas duas direções, posse consecutiva, liberação antecipada, retenção, UTF-8/Latin-1 e PRIMARY. Passaram a execução normal, cinco sessões de estresse com 100 transferências e quatro testes do organizador; com o compositor anterior à correção da corrida, a fixture Rust detectou a falha. Sem teste na sessão física. |
| 2026-12-28 | Dock: ponteiro sobre as prévias nativas | Commit desta linha | A entrada e a saída do ponteiro passam ao controlador Rust enquanto o host nativo agenda a prévia, sem efeito JS de hover. Ao voltar ao painel anterior, o adaptador recupera o estado atual; hosts antigos conservam seus eventos. O host também observa o primeiro movimento após remontar, evitando que a prévia fique presa aberta. Passaram 24 testes Rust relacionados, o teste de eventos do host, nove contratos LPK e integrações da prévia em claro/escuro, seleção da Dock, Dock e bordas de janela. A integração cobre montagem anterior e nova, troca com o ponteiro dentro e ausência de polling no evento; capturas diferiram em 72 pixels no claro e nenhum no escuro. Servidor compilado com GPU=1; falta validação física e medição de desempenho. |
| 2026-12-28 | Dock: fechamento por clique externo em Rust | Commit desta linha | O controlador da prévia nativa verifica a área exibida e descarta o painel ao receber um clique externo. O encaminhamento ocorre após a checagem de `keepFocus`; a montagem anterior mantém o listener de compatibilidade. Testes Rust verificam limites, dados inválidos e ciclo de vida; a integração cobre clique interno, externo, `keepFocus` e hosts anteriores em claro/escuro, sem pedido JS de fechamento no caminho nativo. Passaram 25 testes Rust relacionados, nove contratos LPK e as integrações da Dock, bordas e menu de janela. Servidor compilado com GPU=1; sem teste físico ou medição de desempenho. |
| 2026-12-29 | Dock: fechamento da prévia nativa com Escape | Commit desta linha | O controlador Rust fecha a prévia após o filtro de teclado e a view nativa recusarem o evento, sem impedir sua entrega aos demais listeners. Hosts anteriores mantêm o fechamento de compatibilidade. Passaram 26 testes Rust relacionados e a integração em claro e escuro, cobrindo filtro, soltura da tecla, listener adicional e hosts anteriores. Servidor compilado com GPU=1; sem validação física ou medição de desempenho. |
| 2026-12-29 | Testes do modelo do teclado virtual em Rust | Commit desta linha | A suíte de layouts, símbolos, teclas mortas e posicionamento saiu de Node para testes Rust do modelo de produção; o transporte Node e o executável auxiliar foram removidos. Um teste de integração no compositor verifica o contrato do adaptador SDK, inclusive formato dos objetos, posicionamento e erros, e foi adicionado ao CI. Passaram sete testes do modelo e a integração headless. A interface, o estado e o adaptador do teclado continuam em JS; sem teste físico. |
| 2026-12-29 | Teclado virtual: Shift e posicionamento do login em Rust | Commit desta linha | A política de Shift simples, Caps Lock por duplo toque, liberação após digitação e troca de páginas, além do cálculo do ajuste da coluna de login, passam pelo modelo Rust. O adaptador conserva o armazenamento e o envio das teclas. Passaram oito testes Rust do modelo, integração headless do SDK com envio de teclas e login, regressão de atalhos e nove contratos LPK; servidor compilado com GPU=1. A interface, timers de repetição e estado observável continuam em JS; sem teste físico. |
| 2026-12-29 | Testes de dispositivos e fila do teclado virtual em Rust | Commit desta linha | O teste C de detecção de teclado, teclas permitidas, limites e ciclo da fila e rótulos XKB passou para a suíte Rust, que chama as mesmas funções expostas ao servidor. A cobertura inclui layouts US, latino-americano e árabe reais; o alvo C deixou de ser compilado em `make test`, que já executa `test-rust`. Um executável Rust separado verifica a ligação da ABI na biblioteca de produção. Passaram os três testes relacionados, esse teste de ligação e 1.098 testes da shell (11 ignorados); sem teste de hardware físico. |
| 2026-12-29 | Teclado virtual: teclas em view nativa | Commit desta linha | As linhas e os botões passam a ser nós Rust protegidos contra captura, montados pela moldura existente com `keepFocus`. O modelo XKB prepara as letras, símbolos e pontuação; o adaptador executa as ações e mantém os timers de repetição. Hosts antigos conservam o painel e as transições de compatibilidade. A integração headless em claro e escuro verifica captura preta, foco preservado, digitação real, Shift/Caps, páginas, Tab, repetição, cancelamento e fechamento sem clique no fundo; também exercita o host anterior. Passaram 1.099 testes da shell (11 ignorados), testes do SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. Falta teste físico, incluindo toque, e migração da moldura, do armazenamento e dos timers. |
| 2026-12-29 | Teclado virtual: repetição no agendador nativo | Commit desta linha | O prazo inicial e a repetição de Espaço e Backspace passam ao agendador da view Rust, que cancela ao soltar, sair da tecla ou desmontar e não acumula repetições atrasadas. A árvore visual não é reconstruída a cada repetição; o adaptador ainda envia cada toque e agenda o ajuste de posição. Hosts anteriores conservam os timers JS. Testes Rust cobrem prazos e cancelamento; integração headless verifica repetição, soltura, saída, desmontagem, ausência dos timers de 420/70 ms e compatibilidade, com proteção de captura. Passaram 1.100 testes da shell (11 ignorados), testes do SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. Sem medição de desempenho ou teste físico. |
| 2026-12-29 | Teclado virtual: envio nativo de teclas | Commit desta linha | A view Rust insere as teclas e repetições diretamente na fila do servidor; o adaptador ainda atualiza Shift e agenda o ajuste do campo. A regra que recusa AltGr quando o layout só oferece Alt comum passou para uma função Rust compartilhada com `lord.input.tap`, preservando também o envio separado de Espaço após tecla morta. Hosts anteriores mantêm o caminho SDK. A integração headless digitou num campo real sem chamar a ponte JS, testou cancelamento, repetição, Shift, layouts US/latino-americano e a rejeição/aceitação de AltGr. Passaram 1.101 testes da shell (11 ignorados), nove contratos LPK, regressão de atalhos e o teste de ligação da ABI; servidor compilado com GPU=1. Sem teste físico de toque. |
| 2026-12-29 | Teclado virtual: prazo do ajuste de posição em Rust | Commit desta linha | A view nativa agenda a verificação do campo após cada toque, agrupando prazos sem perder a primeira verificação nem a verificação após o último toque. Ao remontar com uma verificação pendente, o adaptador preserva o ajuste; hosts anteriores mantêm o timer JS. A integração headless confirma que o teclado sobe e desce conforme o campo, inclusive após toques rápidos, e cobre remontagem, compatibilidade e ausência do timer JS de 60 ms no caminho nativo. Passaram 1.102 testes da shell (11 ignorados), os testes do SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. O cálculo e a aplicação do ajuste ainda atravessam o adaptador JS; sem validação física. |
| 2026-12-29 | Teclado virtual: moldura em view nativa | Commit desta linha | Fundo, borda, sombra, padding e raios do painel passam à view Rust; o adaptador mantém o nó de montagem protegido e `keepFocus`. A view anterior continua disponível em hosts sem essa capacidade. A integração headless compara as posições e dimensões das teclas nas posições superior e inferior, em claro e escuro, com tolerância de um pixel; capturas de ambas as posições permanecem pretas. Passaram 1.103 testes da shell (11 ignorados), as integrações do teclado e do SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. A captura protegida não permite comparar cores por imagem, e falta validação visual e de toque no hardware físico. |
| 2026-12-29 | Teclado virtual: geometria do painel em Rust | Commit desta linha | A posição no monitor, as dimensões das teclas e os tamanhos de raio e texto passam ao modelo Rust, incluindo coordenadas negativas e a margem em telas menores. Hosts anteriores mantêm o cálculo de compatibilidade. Testes Rust cobrem dimensões, arredondamento e monitores deslocados; a integração compara o painel anterior nas larguras de 640 e 1000 px, em claro e escuro e nas duas posições, com capturas protegidas. Passaram 1.104 testes da shell (11 ignorados), os testes do SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. A montagem e o ajuste de posição ainda atravessam JS; sem validação física. |
| 2026-12-29 | Teclado virtual: prazo de replanejamento em Rust | Commit desta linha | A view nativa agrupa as verificações de posição provocadas por mudanças de foco e da interface, mantendo o primeiro prazo e transferindo o tempo restante quando é remontada. Tokens descartam eventos atrasados; hosts anteriores conservam o timer JS. A integração headless cobre agrupamento, reposicionamento, remontagem e compatibilidade. Passaram 1.105 testes da shell (11 ignorados), integrações do teclado e SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. O cálculo e a aplicação do ajuste ainda passam pelo adaptador JS; sem validação física. |
| 2026-12-29 | Teclado virtual: decisão de posicionamento em Rust | Commit desta linha | O modelo reúne as decisões de posição do cursor, tamanho do painel, janelas Linux sem campo informado e recusa de redimensionamento numa chamada nativa; o adaptador ainda coleta os fatos e aplica a geometria. Hosts antigos mantêm o caminho anterior. Testes Rust cobrem foco, posição remota desatualizada e limites; a integração compara os dois caminhos e verifica o uso de uma chamada nativa. Passaram 1.106 testes da shell (11 ignorados), integrações do teclado e SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. Sem validação física ou medição de desempenho. |
| 2026-12-29 | Teclado virtual: verificações de abertura e redimensionamento em Rust | Commit desta linha | Os prazos independentes de 40 e 400 ms passam ao agendador da view, preservando ordem e tempo restante ao remontar; tokens impedem que uma view substituída dispare verificações duplicadas. Antes da montagem e em hosts anteriores, o adaptador preserva o timer de compatibilidade. Testes Rust cobrem prazos simultâneos e integração headless verifica abertura, redimensionamento, remontagem, eventos antigos e reabertura nos dois caminhos. Passaram 1.107 testes da shell (11 ignorados), integrações do teclado e SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. Aplicação da geometria continua em JS; sem validação física ou medição de desempenho. |
| 2026-12-29 | Teclado virtual: ações de Shift e páginas na view Rust | Commit desta linha | A view trata cliques armados de Shift/Caps e páginas e libera Shift simples após toques nativos, usando o modelo Rust sem chamadas ao modelo pelo SDK; o espelho observável e o último toque de Shift continuam disponíveis ao adaptador, que os repassa à view ao remontá-la. Hosts anteriores conservam as ações do SDK. Testes Rust verificam transições, toques e cliques cancelados; integração headless cobre Shift, Caps, páginas, digitação, AltGr e repetição, e exige ausência das chamadas JS de transição no caminho nativo e presença no host anterior. Passaram 1.108 testes da shell (11 ignorados), integrações do teclado e SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. Sem validação física ou medição de desempenho. |
| 2026-12-29 | Teclado virtual: dicas de campos remotos na sessão Rust | Commit desta linha | As dicas Wayland e de apps isolados pertencem ao contexto Rust da sessão, com prioridade Wayland, recusa de aplicativo não focado, coordenadas restritas a números, detecção de movimento e limpeza ao trocar a janela. O SDK ainda coleta e envia foco, identidade e geometria e preserva o armazenamento antigo em hosts sem o serviço. Testes Rust cobrem prioridade, recusa, mudança de foco, compartilhamento entre referências da mesma sessão e isolamento entre sessões; integração headless compara os dois caminhos. Passaram 1.110 testes da shell (11 ignorados), integrações do teclado e SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. Sem validação física ou medição de desempenho. |
| 2026-12-29 | Teclado virtual: foco e identidade de campos na sessão | Commit desta linha | O serviço de dicas consulta a janela focada, a identidade do app e a geometria no modelo Rust; para janelas maximizadas usa a área útil do monitor fornecida pelo tema. Um espelho JS atrasado não autoriza outra janela; hosts com o serviço anterior ou sem ele mantêm seus caminhos. Testes Rust cobrem foco adulterado, identidade e área maximizada; integração headless exercita os três caminhos e o espelho atrasado. Passaram 1.111 testes da shell (11 ignorados), integrações do teclado e SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. O tema ainda fornece áreas úteis e a aplicação da geometria passa por JS; sem validação física ou medição de desempenho. |
| 2026-12-29 | Teclado virtual: aplicação e restauração da janela em Rust | Commit desta linha | A sessão mantém a janela deslocada e a altura solicitada, valida foco e geometria antes de aplicar o plano e restaura a janela ao fechar ou trocar de foco. Um movimento manual continua preservado; planos antigos são recusados e replanejados. Hosts anteriores mantêm a aplicação pelo SDK. Testes Rust cobrem foco, geometria e largura antigas, restauração e movimento manual; a integração headless exercita ambos os caminhos com janelas do modelo real. Passaram 1.112 testes da shell (11 ignorados), integrações do teclado e SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. A coleta de fatos e o espelho observável ainda usam JS; sem validação física ou medição de desempenho. |
| 2026-12-29 | Teclado virtual: posicionamento completo na sessão Rust | Commit desta linha | A sessão combina foco, dicas remotas, cursor local, área útil e moldura para decidir e aplicar o ajuste, sem consultar o espelho JS nem chamar o modelo pelo SDK. Ao restaurar uma janela e mover outra no mesmo ciclo, publica ambas as alterações; a atualização da caixa também acompanha mudanças de resolução no mesmo monitor. Hosts anteriores mantêm os caminhos anteriores. Testes Rust cobrem duas janelas, cursor remoto, menus, decoração própria, foco da shell e monitor em coordenadas negativas; integração headless compara os três caminhos e um espelho de foco antigo. Passaram 1.114 testes da shell (11 ignorados), além do teste adicional de monitor, integrações do teclado e SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. Áreas úteis e cursor de campos locais ainda vêm do adaptador; sem validação física ou medição de desempenho. |
| 2026-12-29 | Teclado virtual: áreas de monitores residentes | Commit desta linha | O posicionamento reutiliza as áreas úteis mantidas pela sessão quando a topologia física coincide; se houver mudança ou dados ausentes, solicita novamente os fatos ao adaptador. Hosts anteriores continuam enviando esses dados. Testes Rust cobrem mudanças de topologia e dados inválidos; a integração headless cobre reaproveitamento, reserva e compatibilidade. Passaram 1.116 testes da shell (11 ignorados), integrações do teclado e SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. Sem validação física ou medição de desempenho. |
| 2026-12-29 | Teclado virtual: áreas úteis nas dicas de campos | Commit desta linha | A sessão resolve as dimensões de campos remotos de janelas maximizadas usando as áreas úteis residentes enquanto a topologia física coincide; se faltarem dados atuais, pede ao adaptador antes de alterar a dica. Janelas comuns dispensam a coleta de monitores e hosts anteriores mantêm o envio original. Testes Rust cobrem mudanças de topologia, reserva sem mutação e atualização; a integração headless exercita os quatro caminhos de compatibilidade e a repetição com dados explícitos. Passaram 1.117 testes da shell (11 ignorados), integrações do teclado e SDK, atalhos e nove contratos LPK; servidor compilado com GPU=1. Sem validação física ou medição de desempenho. |
| 2026-12-29 | Impressão: modelo de opções em Rust | Commit desta linha | Papel padrão por região, seleção e validação de páginas, recursos de cor e frente e verso e opções de envio passam pelo modelo Rust; o adaptador preserva o comportamento anterior em hosts sem essa operação. Seleções de prévia acima de um milhão de páginas são recusadas. Testes Rust cobrem intervalos, limites, capacidades e opções; integração headless compara os dois hosts e abre o diálogo com impressora e documento simulados. Passaram 1.120 testes da shell (11 ignorados), a integração do modelo e nove contratos LPK; servidor compilado com GPU=1. A interface, a prévia e os efeitos de impressão continuam pendentes em Rust; sem teste com impressora física. |
| 2026-12-29 | Impressão: opções em view nativa | Commit desta linha | A lista de destinos, cópias, intervalo editável, cor, frente e verso, papel e botões passam a ser nós e entrada da view Rust; o adaptador ainda mantém estado, prévia e efeitos. Hosts anteriores conservam o formulário React. Integração headless em claro e escuro exercita PDF, impressora simulada, digitação de intervalo, cópias, cor, frente e verso e opções de envio nos caminhos atual e anteriores; capturas comparadas. Passaram 1.121 testes da shell (11 ignorados), integração do diálogo e nove contratos LPK; servidor compilado com GPU=1. Sem teste com impressora física; moldura, prévia, estado e efeitos ainda precisam migrar. |
| 2026-12-29 | Impressão: escolhas mantidas na view Rust | Commit desta linha | A view mantém e valida destino, cópias, intervalo, cor, frente e verso e papel, e envia um espelho ao adaptador. Atualizações antigas dos fatos não revertem escolhas recentes; ao confirmar, o envio usa a própria captura da view. Hosts com a view anterior ou sem ela mantêm seus caminhos. Testes Rust cobrem dados antigos, inicialização e validação; integração headless em claro e escuro exercita os quatro caminhos e confirma a escolha após fatos atrasados. Passaram 1.122 testes da shell (11 ignorados), integração do diálogo e nove contratos LPK; servidor compilado com GPU=1. Moldura, prévia, ciclo de vida e efeitos ainda precisam migrar; sem teste com impressora física. |
| 2026-12-29 | Impressão: prévia e navegação em view Rust | Commit desta linha | A moldura da página, a imagem do documento, o indicador e a navegação passam à view nativa; a seleção de páginas e a mudança de documento reiniciam a navegação. O adaptador ainda prepara o PDF e libera imagens e documentos. Teste headless usa axia-doc real e verifica pixels de duas páginas e liberação na troca e no fechamento; outro exercita seleção, navegação e cinco versões de host em claro e escuro. Capturas comparadas. Passaram 1.123 testes da shell (11 ignorados), integrações de impressão e nove contratos LPK; servidor compilado com GPU=1. A moldura externa, preparação do documento, ciclo de vida e efeitos ainda precisam migrar; sem teste com impressora física. |
| 2026-12-30 | Impressão: renderização da prévia em Rust | Commit desta linha | A view solicita páginas na sessão de PDF já aberta pelo SDK e gerencia as imagens retornadas; a fila separa respostas nativas das demais e trata cancelamento e pedidos abandonados. A preparação e o fechamento do documento, a moldura e os efeitos continuam no adaptador. Passaram 1.124 testes da shell (11 ignorados), as integrações de documentos e impressão e nove contratos LPK. A integração usa PDF real, verifica pixels e liberação, pedidos simultâneos do SDK e fechamento durante a renderização, em claro e escuro e nos caminhos nativo e anterior. Uma primeira execução do teste de opções falhou sob carga concorrente e passou isolada. Servidor compilado com GPU=1; sem teste com impressora física ou medição de desempenho. |
| 2026-12-30 | Impressão: navegação residente da prévia | Commit desta linha | A view Rust troca páginas e dimensiona a prévia sem transmitir o índice ao React; a negociação de recursos preserva adaptadores e hosts anteriores. Passaram dois testes Rust da prévia, as integrações do diálogo e de PDF real em claro e escuro, e nove contratos LPK. A integração verifica mudança entre páginas de alturas diferentes, pixels, liberação de recursos e ausência de renderização ou eventos de navegação no JS, além de dois caminhos anteriores. Servidor compilado com GPU=1; sem teste físico ou medição de desempenho. |
| 2026-12-30 | Impressão: consulta nativa de impressoras | Commit desta linha | A view consulta o worker Rust de impressão e mantém a lista e o destino padrão, espelhando a resposta ao adaptador; hosts anteriores mantêm a consulta JS. A fila isola respostas do SDK e da view e descarta consultas abandonadas. Passaram 40 testes de `axia-print`, três testes Rust da view, as integrações de impressão e nove contratos LPK. Um CUPS simulado cobre concorrência, resposta e abandono durante consulta bloqueada; outra integração exercita a view e o SDK simultaneamente em claro e escuro. A primeira execução do teste de opções falhou ao localizar um controle e passou ao repetir; o diagnóstico foi ampliado. Servidor compilado com GPU=1; sem teste com impressora física ou medição de desempenho. |
| 2026-12-30 | CI: prazos dos testes de transferência | Commit desta linha | No Actions `52740684837`, três testes de transferência do Arquivos excederam os limites de 3 ou 5 segundos enquanto o build e outros testes rodavam. Os testes de conclusão e falha passam a esperar até 30 segundos e mostram o estado do trabalho se ainda houver timeout; as verificações de conclusão e fechamento permanecem. Passaram 145 testes da biblioteca do Arquivos (quatro ignorados), incluindo os três que falharam no CI. A falha ocorreu no job desktop com GPU=1, antes das etapas RPM e Copr. |
| 2026-12-30 | Impressão: envio nativo de trabalhos | Commit desta linha | A view valida as escolhas e o PDF, duplica o descritor do documento e envia o trabalho pelo worker Rust; uma operação em andamento não aceita novo envio. O adaptador recebe o resultado e apresenta o erro, enquanto salvar em PDF e preparar o documento permanecem nele. Testes Rust cobrem validação de caminhos, intervalos e envio duplicado; o CUPS simulado verifica o recebimento do PDF e do resultado. A integração headless cobre PDF em arquivo e PDF gerado de texto, falha da impressora, liberação do blob e ausência de chamada JS de envio, em claro e escuro; também passaram regressões do diálogo, da prévia e nove contratos LPK. Servidor compilado com GPU=1; sem teste com impressora física. |
| 2026-12-30 | Impressão: salvar PDF em Rust | Commit desta linha | A view usa o worker Rust para salvar arquivos e blobs, reservar nomes sem sobrescrever e informar sucesso somente após cópia e sincronização; arquivos incompletos são removidos em caso de falha. Testes Rust cobrem caminhos, cópia incompleta, colisões e gravações simultâneas. Integrações em claro e escuro verificam conteúdo, nomes, liberação do blob, ausência de cópia JS e o caminho de compatibilidade, tanto para arquivo quanto texto convertido. Passaram 40 testes de impressão, as regressões do diálogo e prévia e nove contratos LPK; servidor compilado com GPU=1. A preparação e o fechamento do documento permanecem no adaptador; sem medição de desempenho. |
| 2026-12-30 | Impressão: sessão nativa de PDF por caminho | Commit desta linha | A view abre o arquivo permitido no helper confinado, solicita suas informações e encerra a sessão ao desmontar; a prévia e o SDK podem usar a mesma sessão sem disputar respostas. Uma troca de caminho invalida o documento anterior até a sessão correta chegar ao adaptador. Testes Rust cobrem permissões, arquivo regular e identificador antigo; integração com PDF real cobre duas páginas, consulta concorrente do SDK, salvamento, arquivo inválido e fechamento durante a abertura, em claro e escuro e no host anterior. Passaram 14 testes Rust de impressão, testes da fila de documentos, regressões de impressão e nove contratos LPK; servidor compilado com GPU=1. Texto, imagem e documentos já abertos ainda usam preparação JS; sem medição de desempenho. |
| 2026-12-30 | Impressão: sessão nativa para PDFs preparados | Commit desta linha | A view abre e fecha sessões de PDFs recebidos como blob, com identificação dos pedidos e proteção contra documentos substituídos; o adaptador mantém a geração de PDFs de texto e imagem e a exportação de documentos já abertos. Integração headless cobre as três origens em claro e escuro nos caminhos nativo e anterior, alteração de papel, anotação preservada, salvamento e liberação dos recursos; identificadores inválidos não liberam outros documentos. Erros de consulta de impressoras deixam de apagar erros anteriores de preparação. Passaram 15 testes Rust de impressão, regressões de documentos e impressão e nove contratos LPK; servidor compilado com GPU=1. Uma captura inicial coincidiu com a transição de páginas e passou após ser feita em estado estável. Sem teste com impressora física ou medição de desempenho. |
| 2026-12-30 | Impressão: preparação nativa de texto e imagem | Commit desta linha | A view solicita a conversão ao helper confinado, administra pedidos e blobs e abre a sessão de prévia; a leitura de imagens aplica a mesma política de caminhos do SDK. Integrações em claro e escuro cobrem prévia, troca de papel, salvamento, envio a uma impressora simulada, liberação, caminhos inválidos, cancelamento e recuperação, além do caminho de compatibilidade. Passaram 16 testes Rust de impressão; servidor compilado com GPU=1. A conversão em si continua no helper existente; a exportação de documentos já abertos e a moldura permanecem no adaptador. Sem teste com impressora física ou medição de desempenho. |
| 2026-12-30 | Impressão: cópia nativa de documentos abertos | Commit desta linha | A view solicita ao helper um PDF com as alterações da sessão existente, abre sua própria sessão de prévia e libera a cópia sem fechar o documento original. O SDK antigo continua disponível por negociação de recurso. Testes com PDF real em claro e escuro verificam anotações na prévia e no arquivo salvo, ausência de chamada ao método JS de exportação, fechamento e solicitações simultâneas ao documento original; também cobrem sessão fechada e cancelamentos repetidos. Passaram 17 testes Rust de impressão e build GPU=1; a moldura continua no adaptador. Sem teste com impressora física ou medição de desempenho. |
| 2026-12-30 | Impressão: moldura em view nativa | Commit desta linha | A moldura e o fundo modal compõem as views Rust de opções e prévia num único host, preservando entrada, resultados e compatibilidade com hosts anteriores. Testes em claro e escuro usam texto, imagem e PDF anotado, cliques na seleção de papel, salvamento, envio a impressora simulada e navegação entre páginas reais de tamanhos diferentes; as capturas da moldura nova são comparadas às anteriores. Uma primeira regressão falhou porque o adaptador do teste não preservava o receptor da chamada nativa; ele foi corrigido. Passaram 18 testes Rust de impressão e build GPU=1. O adaptador ainda encaminha estado e resultados; sem teste com impressora física ou medição de desempenho. |
| 2026-12-30 | Impressão: documento e seleção residentes | Commit desta linha | A view composta mantém a sessão, o blob e a seleção de páginas sem enviar transições de sucesso ao React; os fatos antigos do adaptador não habilitam outro documento. Integrações em claro e escuro cobrem caminho, texto, imagem e PDF anotado, intervalo digitado, troca de papel, salvamento, envio simulado, cancelamento e erros; verificam ausência de espelho da sessão e de cálculo de plano pelo JS. A primeira execução do teste de intervalo digitou antes do foco e passou após aguardar a interface. Passaram 19 testes Rust de impressão e build GPU=1. O adaptador ainda recebe outras escolhas, impressoras e resultados; sem teste com impressora física ou medição de desempenho. |
| 2026-12-30 | Impressão: escolhas e impressoras residentes | Commit desta linha | A view mantém as opções e os resultados da consulta nativa sem enviá-los ao React; a preparação de texto e imagem usa o papel selecionado na própria view, mesmo diante de fatos antigos. A mensagem de CUPS indisponível continua visível e não substitui erro do documento. Testes Rust e integrações em claro e escuro verificam seleção de intervalo, troca de papel, ausência de espelhamento, salvamento e envio simulado; um host anterior mantém o caminho de compatibilidade. Passaram 20 testes Rust de impressão e build GPU=1. O adaptador ainda recebe resultados finais e erros de documento; sem teste com impressora física ou medição de desempenho. |
| 2026-12-30 | Impressão: erros e estado de envio residentes | Commit desta linha | A view mantém o estado ocupado e apresenta erros de preparação, envio e salvamento sem encaminhá-los ao React; resultados bem-sucedidos continuam chegando ao chamador. Hosts anteriores conservam o tratamento de compatibilidade. Testes Rust e integrações headless em claro e escuro cobrem falhas, cancelamento, liberação de recursos e o caminho anterior. Passaram 21 testes Rust de impressão e build GPU=1; sem teste com impressora física ou medição de desempenho. |
| 2026-12-30 | Impressão: aparência nativa da view composta | Commit desta linha | Moldura, opções e prévia recebem a paleta da fonte Rust compartilhada, sem fatos de tema pelo adaptador no host atual; hosts anteriores continuam recebendo a paleta JS. Testes Rust e headless verificam troca de cor com o espelho JS congelado, rejeição de fatos antigos, preservação das escolhas e compatibilidade; capturas em claro e escuro são comparadas ao diálogo anterior. Servidor compilado com GPU=1; o adaptador ainda usa o tema nos caminhos de compatibilidade e não houve medição de desempenho ou teste físico. |
| 2026-12-30 | Impressão: rótulos nativos e troca de idioma | Commit desta linha | Título, opções, estados das impressoras e prévia usam descrições traduzidas pelo host Rust, sem envio de rótulos pelo adaptador; o nome padrão usado para salvar o PDF ainda é fornecido pelo SDK. Hosts anteriores conservam seus textos. A primeira integração revelou que uma árvore idêntica impedia atualização de idioma; a view passou a respeitar a revisão de renderização do host. Sete testes Rust e integrações em claro e escuro verificam idioma com espelho JS congelado, rejeição de rótulos antigos, escolhas e compatibilidade; build GPU=1 e regressões de impressão aprovadas. Sem medição de desempenho ou teste físico. |
| 2026-12-30 | Impressão: opções iniciais e região na view Rust | Commit desta linha | O papel inicial é decidido com a região da sessão e a view inicializa cópias, intervalo, cor e frente e verso sem receber esses valores do adaptador; escolhas posteriores permanecem residentes. Hosts anteriores mantêm sua inicialização. Oito testes Rust e integração com PDFs reais verificam Letter em `en_US`, A4 em `pt_BR`, espelho JS desatualizado, preparação do documento e compatibilidade. Uma regressão falhou quando o contêiner esgotou processos por acúmulo de filhos zumbis; após reiniciá-lo, o cenário afetado passou. Servidor compilado com GPU=1; sem medição de desempenho ou teste físico. |
| 2026-12-30 | Impressão: nome padrão nativo e assinatura de tema | Commit desta linha | O host fornece ao diálogo a tradução atual do nome de PDF sem título como dado nativo; uma troca de idioma antes do salvamento muda o nome mesmo com o espelho JS congelado. A composição nativa deixa de assinar o tema React; hosts anteriores mantêm ambas as reservas. Integração em claro e escuro verifica PDFs reais, nomes em português, fatos antigos injetados e compatibilidade. Passaram 1.144 testes da shell (11 ignorados), nove testes específicos e build GPU=1; sem teste físico ou medição de desempenho. |
| 2026-12-30 | Impressão: conclusão residente | Commit desta linha | A view constrói o resultado de salvamento, envio ou cancelamento e ignora conclusões nativas duplicadas ou tardias; o adaptador ainda resolve a promessa do chamador e trata Escape. Hosts anteriores mantêm os eventos originais. Dez testes Rust verificam a view e a integração em claro e escuro usa `print.open` para cancelar e salvar um PDF real, incluindo cancelamento repetido e compatibilidade. Servidor compilado com GPU=1; o mapeamento de envio bem-sucedido foi verificado com evento simulado, sem impressora física ou medição de desempenho. |
| 2026-12-30 | Impressão: montagem do modal pela sessão | Commit desta linha | `print.open` encaminha texto, imagem, caminho ou sessão PDF à cena Rust, que monta e desmonta a view, bloqueia solicitações simultâneas, acompanha o monitor principal, administra Escape e entrega o resultado ao SDK. A promessa e a reserva para hosts ou fontes incompatíveis continuam no JS. Testes Rust cobrem teclado, troca de monitor, cancelamento e destruição da raiz; integração headless em claro e escuro cobre as quatro origens, PDF anotado, salvamento, Escape, abertura concorrente e troca da raiz, sem montagem React do diálogo. Durante a implementação, um teste detectou que o encaminhamento automático do host retirava a conclusão antes da cena; a propriedade da fila foi corrigida e o teste passou. Servidor compilado com GPU=1; sem teste com impressora física ou medição de desempenho. |
| 2026-12-30 | Impressão: aplicativos nativos abrem a cena diretamente | Commit desta linha | Editor, Notas, Fotos, Scanner e a página de teste de impressora dos Ajustes entregam a origem diretamente à cena Rust; hosts anteriores mantêm a fila de compatibilidade. A cena preserva o bloqueio de solicitações simultâneas e só encaminha resultados ao SDK quando há um chamador SDK. Passaram os testes dos cinco aplicativos, 1.146 testes da shell (11 ignorados) e 30 regressões de integração de impressão; integração headless em claro e escuro abre, cancela e salva PDFs reais a partir do Editor, Notas e Fotos, verificando a ausência de transporte JS de impressão. O teste de rotação de Fotos falhou no diretório temporário do contêiner e passou no diretório temporário do projeto. Servidor compilado com GPU=1; sem teste com impressora física ou medição de desempenho. |

# Roadmap: Arquivos (explorador do Axia)

Criado em 2026-11-30. Objetivo: deixar o Arquivos **moderno e completamente
funcional**, evoluindo a base que já existe. A interface continua em Rust
(`apps/files/`) sobre o backend atual. A arquitetura e o comportamento de hoje
estão em [`FILES.md`](FILES.md).

Marque as caixas no mesmo commit que concluir o item.

## Referência e limites

O [Arke](https://github.com/Koimsurai/Arke) é a referência de **ideias de
interface e comportamento**. Ele é um explorador para Windows, feito em Rust com
GPUI, sob **AGPL-3.0-only**; o Axia é **MIT**.

- Não copiar, portar nem traduzir código, e não usar ícones, imagens ou marca do
  Arke. Implementar a partir do comportamento descrito e observado.
- Não se aplicam ao Linux: índice pela tabela de arquivos do NTFS, a lixeira
  rápida do Windows e a integração com o Explorer.

As comparações abaixo vieram do código e da documentação. Um item marcado como
“não encontrado” deve ser conferido no uso antes de ser implementado.

## Onde estamos

Já existia: abas; visões em ícones, lista, colunas e galeria; busca no filtro e
em subpastas; pré-visualização de texto, imagem, PDF, fonte, áudio e vídeo;
copiar e mover com progresso e cancelamento; lixeira; informações, comentários e
etiquetas; compactar e extrair; discos e pastas de rede; janelas de abrir,
salvar e escolher pasta.

Primeira etapa da modernização (`a29c5980`):

- [x] Cores próprias do Arquivos em claro e escuro, com seleção suave na cor de
      destaque (`skin.rs`).
- [x] Conteúdo em um painel arredondado sobre o fundo da janela.
- [x] Barra lateral com Início e atalhos XDG em grade; ícones próprios
      (`art.rs`).
- [x] Caminho clicável no topo; a barra de caminho inferior saiu.
- [x] Painel de detalhes à direita (`details.rs`), com Alt+P, escolha lembrada e
      recolhimento em janelas estreitas.
- [x] Lista com títulos Nome, Modificado, Tipo e Tamanho, ordenáveis por clique.
- [x] Prévia de imagem de até 1024 × 1024, dimensões originais e limites maiores
      para fotos grandes.
- [x] Correção das datas, que liam milissegundos como segundos.

Validação automática em 2026-11-30: 130 testes do crate (3 ignorados) e
`files_runtime` (Axia/Adwaita, claro/escuro, 640/1000 px). O pacote do commit
`a29c5980` foi instalado na máquina do usuário.

## 1. Fechar a primeira etapa no uso real

Anotar aqui o que aparecer no teste, antes de começar coisa nova.

- [ ] Aparência em claro e escuro, inclusive com outras cores de destaque.
- [ ] Barra de título: ela usa as cores do sistema e pode destoar do fundo novo.
      Mudar isso envolve `rust/axia-shell` (cabeçalho nativo), fora de
      `apps/files/`.
- [ ] Painel de detalhes com fotos grandes, PDF, vídeo, pasta e vários itens.
- [ ] Janelas de abrir, salvar e escolher pasta, a partir de apps do Axia e de
      apps Linux. Depois de `a29c5980`, a moldura do seletor mudou na migração do
      shell; esse trecho não está no pacote instalado em 2026-11-30.
- [ ] Copiar, mover, renomear e arrastar numa pasta de teste.
- [ ] Atualizar as capturas antigas `docs/files-*.png`, que não correspondem à
      interface atual.

## 2. Acabamento visual

- [ ] Miniaturas de imagens, PDF e vídeo também na visão em lista (hoje a imagem
      aparece com o ícone genérico).
- [ ] Ícones de arquivo por tipo (hoje quase todos usam o mesmo documento).
- [ ] Nome longo em ícones sem quebrar no meio da palavra quando houver ponto
      melhor.
- [ ] Atalhos da lateral sem cortar rótulos como “Área de Trabalho”.
- [ ] Botões e menus de contexto combinando com as cores do Arquivos (hoje usam
      o estilo compartilhado do sistema).
- [ ] Menu de contexto com Recortar, Copiar, Renomear e Excluir numa fileira.
      Deve exigir um tipo de linha novo no menu do compositor.
- [ ] Diálogos de informações e de visualização rápida no estilo novo.
- [ ] Largura das colunas e do painel de detalhes ajustável e lembrada.
- [ ] Recolher a barra lateral (Ctrl+B), com botão no topo.
- [ ] Mostrar o espaço usado de cada disco na lateral.
- [ ] Decidir, depois do teste, se as cores novas vão para o sistema todo.

## 3. Prévias e informações

- [ ] TIFF, SVG e AVIF: já são classificados como imagem, mas as miniaturas não
      os cobrem. Avaliar decodificador, dependência e limite de memória de cada
      um.
- [ ] HEIC, ICO e RAW: ainda nem são classificados como imagem.
- [ ] Imagens acima dos limites atuais (64 MiB no arquivo, 192 MiB
      decodificados): mostrar o motivo em vez de só o ícone.
- [ ] PDF maior no painel (hoje usa a miniatura pequena da primeira página).
- [ ] Prévia de texto e código no painel; depois, realce de sintaxe e Markdown.
- [ ] Prévia de documentos de escritório.
- [ ] Duração de áudio e vídeo; dados EXIF das fotos; data de criação quando o
      sistema de arquivos informar.
- [ ] Propriedades de pasta com uso de espaço, e SHA-256 de arquivos.

## 4. Operações com arquivos

Prioridade mais alta para o explorador ficar completo.

- [ ] **Desfazer e refazer** (não encontrado). Começar por renomear e mover;
      depois lixeira e cópias.
- [ ] **Conflito de nomes**: um destino existente nunca é sobrescrito por cópia
      ou movimentação. Falta oferecer substituir, manter os dois ou pular, sem
      perder essa proteção.
- [ ] **Pausar** cópias e criar **fila** por disco (hoje há progresso e
      cancelamento).
- [ ] **Renomear em lote** (não encontrado).
- [ ] Verificação opcional da cópia.

Base: `rust/axia-fs/src/operations.rs`, `policy.rs` e `trash.rs`. Manter a
publicação atômica sem substituição, o não seguimento de links e as ações
fora da thread da interface.

## 5. Navegação e interações

- [ ] Selecionar digitando o começo do nome (não encontrado).
- [ ] Clique do meio ou Ctrl+clique em pasta da lateral e do caminho para abrir
      em nova aba (não encontrado).
- [ ] Soltar arquivos num trecho do caminho do topo e numa aba.
- [ ] Pasta que abre ao arrastar e manter sobre ela (não encontrado).
- [ ] Abas verticais na barra lateral.
- [ ] Restaurar as abas ao reabrir e fixar abas.
- [ ] Agrupar itens por tipo ou data (não encontrado).
- [ ] Paleta de comandos.
- [ ] **Dois painéis** com comparação de pastas. Deixar por último: deve exigir
      mudar como o modelo representa abas, seleção e dimensões.

## 6. Busca

- [ ] Filtros por tipo, tamanho e data.
- [ ] Busca aproximada.
- [ ] Busca no conteúdo, inclusive PDF e documentos.
- [ ] Priorizar o que é aberto com frequência.

## Ordem sugerida

1. Seção 1, com os ajustes que surgirem do teste.
2. Miniaturas na lista, ícones por tipo e demais acabamentos (seção 2).
3. Desfazer e conflito de nomes (seção 4).
4. Prévias que fizerem mais falta (seção 3).
5. Interações do dia a dia (seção 5), depois busca (seção 6).
6. Dois painéis.

## Regras para cada entrega

- Código, comentários e commits em inglês; textos da interface em
  `assets/locales/{en,es,pt}/files.json`.
- Renderizar não acessa o sistema de arquivos; trabalho pesado fica em workers
  limitados.
- Pastas grandes continuam virtualizadas.
- Abrir, salvar e escolher pasta usam a mesma view: mantê-los compactos.
- Conferir em 640 e 1000 px, em claro e escuro.
- A geometria é compartilhada por desenho, teclado, rolagem e miniaturas. Ao
  mudar o layout, revisar `entry_width`, `entry_height`, `entry_area`,
  `header_height` (`ui.rs`) e `panel_width`, `details_width`, `FRAME_X`,
  `FRAME_Y` (`details.rs`).
- Atualizar `FILES.md` e este roadmap.

## Mapa do código

| Arquivo | Responsabilidade |
| --- | --- |
| `apps/files/model.rs` | abas, navegação, seleção, ações e diálogos |
| `apps/files/ui.rs` | barra lateral, topo, listagem, menus e diálogos |
| `apps/files/details.rs` | painel de detalhes |
| `apps/files/skin.rs`, `art.rs` | cores e ícones |
| `apps/files/native.rs`, `native_app.rs` | ponte com a view nativa |
| `apps/files/thumbnails.rs` | miniaturas e prévias de imagem |
| `rust/axia-fs/src/` | operações, política de acesso e lixeira |
| `apps/files/tests.rs` | testes do app |
| `rust/xtask/tests/files_runtime.rs` | integração no compositor real |

## Como testar

Testes rápidos, sem sessão gráfica:

```sh
cargo test --manifest-path rust/Cargo.toml --locked --offline -p axia-app-files
```

Compositor e integração. Na máquina do usuário, os cabeçalhos de
desenvolvimento ficam em `build/devtools/` (pasta local, fora do Git):

```sh
. build/devtools/env.sh
cargo xtask build-theme
make -C server GPU=1 build/axia-server
AXIA_FILES_AXIA_OUTPUT=build/validation/native-files/axia \
AXIA_FILES_ADWAITA_OUTPUT=build/validation/native-files/adwaita \
cargo test --manifest-path rust/Cargo.toml -p xtask --locked --offline \
  --test files_runtime -- --ignored --nocapture
```

A integração também precisa de `server/build/axia-media` e `axia-doc`. Em
2026-11-30 o `axia-media` não compilou nesse ambiente local; foram usadas, numa
cópia isolada, as versões instaladas em `/usr/libexec/axia/bin/`.

Se outra pessoa ou agente estiver editando a mesma pasta, compilar numa cópia
separada (`git worktree add --detach build/validation/<nome>/source HEAD`).

### Pacote para testar na sessão real

O Axia não abre dentro de uma janela. O teste real é um RPM local, gerado num
container sem privilégios a partir de um **commit** (o que não tem commit não
entra). Na raiz do repositório, trocando `COMMIT`:

```sh
mkdir -p build/validation/local-rpm
podman run --rm --security-opt label=disable \
  -v "$PWD":/src:ro -v "$PWD/build/validation/local-rpm":/out \
  -e COMMIT=$(git rev-parse HEAD) registry.fedoraproject.org/fedora:45 bash -euc '
    dnf -y -q install rpm-build git-core cargo rust nodejs npm dnf5-plugins
    git config --global --add safe.directory "*"
    git clone -q /src /work && cd /work && git checkout -q --detach "$COMMIT"
    cargo xtask srpm --outdir /work/srpm
    dnf -y -q builddep /work/srpm/*.src.rpm
    rpmbuild --rebuild --nocheck --define "_topdir /work/rpmbuild" /work/srpm/*.src.rpm
    cp /work/rpmbuild/RPMS/*/*.rpm /out/'
```

É a forma em linha do script usado em 2026-11-30; pula os testes do pacote
(`--nocheck`). Antes de instalar, anote a
versão atual com `rpm -q axia-de`. Instale o arquivo `axia-de-<versão>.rpm` (não
os de depuração) com `sudo dnf install ./<arquivo>`, saia da sessão e entre de
novo. Para voltar: `sudo dnf downgrade <nome-e-versão-anotados>`, enquanto essa
versão continuar no repositório.

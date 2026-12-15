# Axia Libs

Fundamentos visuais compartilhados para aplicativos nativos. A biblioteca descreve
estilos; o host continua responsável pela renderização e pelas ações da janela.

- `surfaces::palette(theme)` fornece as cores de conteúdo nos modos claro e escuro.
- `surfaces::glass_sidebar(theme, &palette)` fornece a lateral com glass da Dock,
  cantos direitos arredondados e cores sólidas quando os efeitos estão desativados.
  O aplicativo acrescenta largura, espaçamento e conteúdo conforme necessário.
- `style::files_theme`, `style::frame_layout` e `style::frame` fornecem o tema e a
  descrição da moldura de janela, incluindo os controles à direita. A integração e
  o estado de foco permanecem com o shell.

Adicione `axia-libs = { path = "../axia-libs" }` ao aplicativo ou acesse os mesmos
módulos via `axia_native::axia_libs`. A API existente `axia_native::style` continua
disponível. Os estilos atuais são uma base reutilizável; aplicativos existentes só
adotam essas superfícies quando são migrados para elas.

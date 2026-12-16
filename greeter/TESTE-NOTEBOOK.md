# Teste temporário do Axia Greeter no Fedora

Este teste usa um serviço temporário: não troca o gerenciador de login padrão,
não altera a configuração do PAM e não habilita o greetd na inicialização. O
greeter é experimental. A transição contínua para o desktop e a escolha
automática do papel de parede ainda não foram implementadas.

1. No GitHub Actions, aguarde a conclusão dos jobs e baixe o artefato
   `axia-de-fedora-44`. O pacote `axia-de-greeter` estará junto do `axia-de`.
   Instale o pacote opcional com o `axia-de` da mesma versão e arquitetura;
   o DNF também deve instalar as dependências `greetd` e `cage`. Por exemplo,
   em uma máquina x86_64, dentro da pasta dos RPMs binários:

   ```sh
   sudo dnf install ./axia-de-[0-9]*.x86_64.rpm ./axia-de-greeter-*.x86_64.rpm
   ```

   Se usar um repositório Copr com a mesma build, `sudo dnf install
   axia-de-greeter` também pode ser usado. Não instale o RPM de código-fonte.

2. Confirme que consegue entrar em outro terminal virtual com `Ctrl+Alt+F3` e
   executar `sudo`. Mantenha essa rota de recuperação disponível. Não inicie
   este teste se outra instância do greetd estiver ativa: duas instâncias podem
   disputar o mesmo assento gráfico. Confira com `systemctl is-active greetd`.

3. Em um terminal, inicie a instância temporária. O exemplo pede ao greetd um
   terminal virtual livre, e o arquivo de configuração instalado é apenas uma
   amostra; confira o usuário `greetd` e os caminhos antes de executar:

   ```sh
   cat /usr/share/doc/axia-greeter/greetd.example.toml
   getent passwd greetd
   sudo systemd-run --unit=axia-greeter-test --collect \
     /usr/bin/greetd -c /usr/share/doc/axia-greeter/greetd.example.toml \
     -s /run/axia-greeter-test.sock
   ```

   Teste uma senha incorreta, uma tentativa cancelada e uma entrada correta.
   O fundo será o gradiente padrão, a menos que uma imagem acessível ao usuário
   `greetd` seja escolhida explicitamente na configuração. Imagens acessíveis
   ao greeter ficam visíveis antes da autenticação.

4. Para encerrar o teste, volte a um terminal com `Ctrl+Alt+F3` e execute:

   ```sh
   sudo systemctl stop axia-greeter-test.service
   sudo journalctl -b -u axia-greeter-test.service --no-pager
   ```

   Se a tela não aparecer ou a sessão não iniciar, use o mesmo terminal para
   parar o serviço e ver os registros. Não compartilhe senhas ou informações
   privadas ao enviar os registros para análise. Se o terminal virtual não
   responder, reinicie o notebook: o serviço temporário não está habilitado para
   iniciar novamente no boot. Encerre ou salve o trabalho da sessão de teste
   antes de parar o serviço: ela também será encerrada.

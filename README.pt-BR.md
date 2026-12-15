<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Controle seu PC Windows pelo Gemini, Claude, ChatGPT ou qualquer cliente MCP — web, celular ou local.</b><br>
  O Computer Use oficial do Gemini só existe para Mac. O DeskUse leva Computer Use no Windows para o Gemini (web e celular), claude.ai, ChatGPT, Claude Code, Cursor e Codex em um único <code>.exe</code> nativo em Rust — sem Python nem Node.js.
</p>

<p align="center">
  <b>Status:</b> fluxos centrais de stdio e HTTP/OAuth verificados de ponta a ponta no Windows 11 (2026-12-07); os exemplos de cada cliente seguem a documentação dos fornecedores. Os binários ainda não têm assinatura de código.<br>
  Um projeto independente de código aberto, não afiliado ao Google.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078D4">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-orange">
  <img alt="Zero Python / Node" src="https://img.shields.io/badge/runtime-Zero%20Python%20%2F%20Node-10b981">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <b>Português (Brasil)</b> · <a href="README.de.md">Deutsch</a>
</p>

<p align="center">
  <sub>A interface do app e o site de documentação estão disponíveis apenas em inglês, chinês simplificado e japonês (em um Windows em português, a interface aparece em inglês). Este README é uma tradução; se houver divergência, vale o README em inglês.</sub>
</p>

<p align="center">
  <img src="assets/readme/demo.gif" width="830" alt="Gravação real no Windows 11 do DeskUse: pareamento OAuth 2.1 PKCE, observação UIA Set-of-Mark, digitação e salvamento sem mover o cursor, diálogo nativo do Windows bloqueando Delete File e parada de emergência.">
  <br><sub><b>Gravação real no Windows 11:</b> pareamento OAuth 2.1 PKCE &rarr; <code>observe</code> UIA + Set-of-Mark &rarr; digitação e <code>click</code> UIA &rarr; diálogo nativo bloqueando <code>Delete File</code> &rarr; parada de emergência.</sub>
</p>

<p align="center">
  <a href="#início-rápido">Início rápido</a> ·
  <a href="#conecte-seu-cliente-de-ia">Clientes</a> ·
  <a href="#segurança">Segurança</a> ·
  <a href="#como-funciona">Como funciona</a> ·
  <a href="#comparação">Comparação</a> ·
  <a href="#perguntas-frequentes">FAQ</a> ·
  <a href="https://huuufu.github.io/deskuse/">Documentação</a>
</p>

## O que é?

O DeskUse é um **servidor MCP de código aberto para Windows, feito para computer use** (deixar uma IA operar o computador). Por meio do MCP, o protocolo que os apps de IA usam para chamar ferramentas, um cliente de IA vê a sua tela como uma captura com um número em cada botão e campo, clica e digita, executa comandos de shell, trabalha com arquivos e lê documentos Excel, Word e PDF. É um programa nativo, sem Python nem Node.js para instalar.

Agentes de programação no mesmo PC, como Claude Code, Cursor e Codex, o iniciam via stdio: sem conta, sem túnel, sem porta aberta. Apps hospedados, como o app Gemini e o claude.ai, acessam o servidor via HTTPS com OAuth 2.1. O Console, a bandeja, as caixas de diálogo e a [documentação][docs] estão disponíveis em inglês, chinês simplificado e japonês, e a extensão do Chrome nos oito idiomas deste README; o que o modelo lê é apenas em inglês.

## Início rápido

> [!IMPORTANT]
> As solicitações de aprovação vêm **desativadas por padrão**: a IA age no seu PC real sem perguntar, com as permissões da sua conta do Windows. Leia [Segurança](#segurança) primeiro e use um PC ou uma VM em que você possa fazer experimentos sem prejuízo.

Para o Claude Code no mesmo PC: sem túnel, sem conta. Desenvolvido no Windows 11; o Windows 10 não foi testado.

**1. Baixe e descompacte.** Baixe o zip para Windows na [página de Releases][releases], [confira o checksum][docs-verify] e descompacte em uma pasta como `C:\Tools\deskuse`. Se a página de Releases estiver vazia, a primeira release ainda não saiu: nesse caso, [compile a partir do código-fonte](#compilar-a-partir-do-código-fonte).

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> Os binários ainda não têm assinatura de código, então o Windows SmartScreen exibe um aviso na primeira execução: [o que esperar][docs-smartscreen].

**2. Verifique o seu PC.** O `doctor` exibe um relatório em JSON e não altera nada; `winrt_ocr_available` deve ser `true`.

```powershell
cd C:\Tools\deskuse
.\deskuse.exe doctor
```

**3. Adicione ao Claude Code.** No Prompt de Comando (`cmd`), cole as quatro linhas exatamente como estão, trocando no caminho a pasta pela sua, se você usou outra:

```cmd
claude mcp add --transport stdio ^
 --scope user deskuse -- ^
 "C:\Tools\deskuse\deskuse.exe" ^
 serve --stdio
```

Por que o Prompt de Comando: só nele o `^` continua uma linha e o `--` é repassado sem alteração; tudo o que vem depois de `--` é o que o Claude Code executa.

**4. Confira.** `claude mcp get deskuse` precisa mostrar os argumentos `serve --stdio`, e o `/mcp` no Claude Code deve listar `deskuse` como conectado (é o esperado segundo a documentação do Claude Code; ninguém registrou essa execução ainda).

**5. Comece com uma tarefa segura.** Peça `List my open windows and describe the screen. Do not click anything.` Depois, algo pequeno: `Open Notepad and type "Hello from my AI client".`

**Ctrl+Alt+F12** interrompe tudo. Iniciado desta forma (stdio), o servidor não abre nenhuma porta de rede, não inicia túnel e não tem Console: não há solicitações de aprovação e, depois de uma parada, você o reinicia pelo seu cliente. [Limites do modo stdio][docs-stdio-limits] · [passo a passo completo][docs-quickstart]

**Se preferir usar um app hospedado** (o app Gemini, o claude.ai, o ChatGPT para desktop): o servidor é iniciado de forma independente, o programa auxiliar incluído no pacote dá ao seu PC um endereço público `*.ts.net` (requer conta do Tailscale), e um código de pareamento de 6 dígitos, exibido apenas no seu PC, aprova cada novo cliente. Leia antes [acesso remoto][docs-remote] e, no caso do app Gemini, [quem pode usar isso hoje][docs-gemini-who].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="Captura de tela da página de consentimento, com o título: Let this client control this PC? À esquerda: quem está pedindo, com o nome do cliente marcado como não verificado e o endereço para onde ele volta; o que você permite (ver a tela, usar o mouse e o teclado, executar comandos de shell e alterar arquivos); e um aviso de que as solicitações de aprovação ficam desativadas, a menos que este PC esteja no modo de aprovações estritas. À direita: o campo do código de pareamento, um aviso para só continuar se foi você quem iniciou esta conexão, e os botões Allow connection e Deny.">
  </picture>
  <br><sub>A página de consentimento que um cliente remoto abre no seu navegador. Página real, dados de demonstração: o nome do cliente e o endereço dele são fictícios.</sub>
</p>

## Conecte seu cliente de IA

Todas as linhas são **derivadas e não testadas**: montadas a partir da documentação do fornecedor (consultada em 2026-12-03) e do código-fonte do servidor, sem nenhuma execução de ponta a ponta registrada. [Informe a sua][docs-report].

| Cliente e guia | Local (stdio) | Remoto (HTTPS + OAuth) |
|---|---|---|
| [Claude Code][docs-claude-code] | Sim | Sim |
| [Claude Desktop e claude.ai][docs-claude-desktop] | Sim (Claude Desktop) | Sim (conector personalizado) |
| [Cursor][docs-cursor] | Sim | Sim |
| [VS Code com GitHub Copilot][docs-vscode] | Sim | Sim (login não verificado) |
| [Codex CLI e ChatGPT para desktop][docs-codex] | Sim | Sim |
| [Gemini CLI][docs-gemini-cli] | Sim | Sim |
| [Antigravity][docs-antigravity] | Sim | Sim |
| [Cline][docs-cline] | Sim | Sim (login não verificado) |
| [App Gemini][docs-gemini-app] | Não | Sim, apenas para [contas elegíveis][docs-gemini-who] |
| [Devin Desktop (antigo Windsurf)][docs-devin] | Ainda sem snippet | Ainda sem snippet |
| [Qualquer outro cliente MCP][docs-other] | Comando genérico | Endpoint genérico |

A maioria dos clientes locais aceita este bloco no arquivo de configuração MCP; [exceções e regras de caminhos do Windows][docs-clients].

```json
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

## O que ele pode fazer

| Área | O que a IA pode pedir | Bom saber |
|---|---|---|
| **Ver** | Uma captura de tela com os elementos numerados; a lista de janelas | O UI Automation (a API de acessibilidade do Windows) lê a janela em primeiro plano ou a janela de destino, até 120 elementos. Quando um app expõe poucos, o OCR do Windows acrescenta linhas de texto, offline, nos idiomas instalados. A área de trabalho precisa estar desbloqueada. |
| **Agir** | Clicar, digitar, atalhos de teclado, rolar, arrastar, janelas, área de transferência, abrir apps | Tenta primeiro o UI Automation, então muitas ações não movem o seu ponteiro. |
| **Shell** | Sessões de PowerShell, `pwsh` e `cmd` | Com as permissões da sua conta do Windows. |
| **Arquivos** | Listar, ler, gravar, editar, pesquisar | As ferramentas de arquivo recusam gravações em `C:\Windows`, `C:\Program Files` e outras quatro pastas do sistema; essa regra não vale para comandos de shell. |
| **Documentos** | Ler Excel, Word, texto de PDF e CSV; gravar `.xlsx` e `.docx` | Não precisa do Office. A gravação substitui sem perguntar um arquivo existente com o mesmo nome; não edita arquivos existentes nem lê PDFs digitalizados. |
| **Navegador** | Listar abas, abrir um endereço, ler o texto de páginas no Chrome | Só em um Chrome que você inicia com uma porta de depuração, que o Chrome 136 e posteriores só abrem para um perfil separado: não é o seu Chrome do dia a dia (para isso, veja a próxima linha). Não testado. [Guia][docs-chrome]. |
| **Seu Chrome** | Abrir, ler, clicar, digitar, preencher formulários e fazer capturas de tela no seu Chrome do dia a dia, já com login feito, em segundo plano | Exige a extensão do DeskUse (2.1.0 ou posterior): fica desativada até você executar `deskuse.exe chrome-install` e carregar a extensão no Chrome (Modo do desenvolvedor, "Carregar sem compactação"). Só funciona em abas do grupo de abas "DeskUse"; sites de bancos, pagamentos e corretoras de criptomoedas e campos de senha são recusados; a execução de JavaScript fica desativada, a menos que você a ative. Testado em um PC com o Chrome 158. [Guia][docs-chrome-ext]. |

Por padrão, o cliente vê uma única ferramenta, `deskuse`, então permiti-la uma vez permite todas as ações, inclusive comandos de shell. Com `--full-tools`, o servidor lista 35 ferramentas: `deskuse` mais 34 ferramentas específicas ([referência][docs-tools]). Um `batch` de passos termina, por padrão, com uma captura de tela e o título da janela em primeiro plano, mesmo quando nenhum passo mexe na tela.

## Segurança

Uma ferramenta que move o seu mouse precisa dizer com exatidão o que vai fazer sem pedir permissão. Este é o comportamento padrão ([tabela completa][docs-defaults]).

| O que a IA faz | Por padrão | Com `--strict-approvals` |
|---|---|---|
| Olhar a tela, ler arquivos, clicar e digitar em janelas comuns | Executa | Executa |
| Criar, sobrescrever ou editar arquivos com as ferramentas de arquivo; executar um comando de shell que não corresponde a nenhum padrão de alto risco (rodar um script, `Copy-Item`, `Invoke-WebRequest`, `git push`) | Executa | **Executa: nunca pergunta** |
| Clicar em "Pay", "Delete" ou "Send", digitar em um terminal, fechar uma janela, executar `Remove-Item` ou `taskkill`, iniciar um app que não está na lista de permissões | **Executa sem perguntar** | Pergunta a você antes. Bloqueado após 60 segundos sem resposta. |
| Agir sobre uma janela de gerenciador de senhas ou uma janela de login do Windows; clicar em um campo de senha, ou digitar em um que a chamada indica como alvo ou que tem o foco do teclado; executar texto que corresponde a um padrão destrutivo (formatar uma unidade, `diskpart`, excluir cópias de sombra); gravar em `C:\Windows` com as ferramentas de arquivo; ler os segredos do próprio servidor | Bloqueado | Bloqueado |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.png">
    <img src="assets/readme/console-approval-light.png" width="830" alt="Captura de tela do Console enquanto uma ação aguarda aprovação. Control status: AI in control, com os botões Pause AI e Emergency stop. Abaixo, um cartão com o título Waiting for your approval: a ação (fechar uma janela), a ferramenta, o programa, a regra e a janela, o motivo dado pelo modelo, uma contagem regressiva até a ação ser bloqueada e os botões Allow once, Allow similar for 10 min e Deny. Em seguida, três cartões de status: Reachable from, AI client e Approval prompts: On.">
  </picture>
  <br><sub>Uma ação de alto risco aguardando no Console, o que só acontece com <code>--strict-approvals</code>. Página real, dados de demonstração: a solicitação, o cliente e a janela são fictícios.</sub>
</p>

**Conheça estes limites antes de instalar**

- **As solicitações de aprovação vêm desativadas por padrão.** Para ativá-las, é preciso usar `--strict-approvals` e iniciar o servidor de forma independente: via stdio, nada consegue exibir a pergunta, então as ações de alto risco são recusadas após 60 segundos.
- **As aprovações estritas nunca cobrem gravações de arquivos nem comandos de shell comuns.** Escrever um script e depois executá-lo nunca gera uma pergunta sobre o conteúdo dele.
- **"Bloqueado" é um filtro de padrões, não uma sandbox.** Os caminhos são lidos exatamente como foram escritos: `Remove-Item C:\projects\build -Recurse -Force` é bloqueado, mas o mesmo comando com `.\build` não é. A regra das pastas do sistema vale apenas para as ferramentas de arquivo, e algumas regras não olham dentro de `cmd /c …` ou `powershell -Command …`.
- **Campos de senha:** atalhos de teclado e colar em um campo de senha com foco não são verificados.
- **O modo de túnel padrão é `auto`.** Quando é iniciado de forma independente, e não via stdio, mesmo com um clique duplo, o programa pode colocar na internet um endpoint do seu PC protegido por OAuth; `--tunnel none` o mantém local.
- **Só três idiomas.** As palavras-chave de risco e os títulos de janelas sensíveis existem em inglês, japonês e chinês simplificado, e o mascaramento de documentos de identidade nacionais cobre dois formatos (o My Number japonês e o documento de identidade de residente da China continental). Em um Windows em outro idioma, a maioria dos botões com rótulo nesse idioma não corresponde a nenhuma palavra-chave de risco, então as aprovações estritas não perguntam antes de eles serem clicados.
- **Tudo o que está visível na sua tela é enviado ao cliente de IA como imagem.** As janelas de gerenciadores de senhas são cobertas de preto; nada analisa a imagem em busca de dados pessoais.
- **A extensão do Chrome age como você.** Depois de instalada, todo cliente de IA conectado, inclusive os remotos, pode usar os sites em que o seu perfil do Chrome está logado, nas abas do DeskUse. Por padrão, um clique em "Pagar" ou "Enviar" ali é executado sem perguntar, como na área de trabalho. [O que ela recusa][docs-chrome-ext].
- **Injeção de prompt.** Textos na tela, em páginas web e em arquivos podem tentar dar instruções ao modelo. O servidor marca o texto da tela e da web, mas não o conteúdo de arquivos nem a saída do shell, como conteúdo não confiável para o cliente: é uma mitigação, não uma garantia.

**Para parar:** pressione **Ctrl+Alt+F12** ou use Emergency stop (parada de emergência) no Console ou na bandeja. Tudo fica parado até você retomar por lá (via stdio, reinicie o servidor pelo seu cliente). Se outro programa já estiver usando o atalho, só os botões funcionam. **Para assumir o controle:** use o mouse ou o teclado enquanto a IA envia entradas, e ela pausa até você retomar.

Leia antes de confiar nele: [modelo de segurança][docs-security] · [limitações conhecidas][docs-limits] · [SECURITY.md](SECURITY.md) · [modelo de ameaças][docs-threat] · [como manter o controle][docs-control] · [o que sai do seu PC][docs-privacy] · [aprovações estritas][docs-strict]

## Como funciona

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="Diagrama. Um cliente de IA se conecta ao DeskUse via stdio ou via HTTPS com OAuth. Lá dentro, uma chamada de ferramenta passa pelas verificações de segurança e pela política e depois vai para a área de trabalho (observar e agir) ou para shell, arquivos, documentos e navegador. Os resultados voltam para o cliente. O Console, a bandeja e o atalho de parada ficam com a pessoa.">
  </picture>
</p>

1. **O seu cliente de IA chama `deskuse`,** via stdio ou via HTTPS com um token OAuth.
2. **O servidor verifica antes:** parada de emergência, se você usou o mouse ou o teclado há pouco, a janela de destino, o elemento, a política.
3. **Para ver,** ele captura a tela, cobre de preto as janelas sensíveis, lê a árvore do UI Automation, acrescenta texto de OCR se necessário e numera cada elemento.
4. **Para agir,** ele tenta uma ação do UI Automation, depois uma mensagem ao controle e, por último, entrada real de mouse e teclado.
5. **Ele devolve** o resultado com uma captura de tela nova. Mais: [como funciona][docs-how].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.png">
    <img src="assets/readme/console-light.png" width="830" alt="Captura de tela do Console. Control status: Ready, com os botões Pause AI e Emergency stop e o atalho Ctrl+Alt+F12. Três cartões de status: Reachable from: The internet; AI client: Active; Approval prompts: Off, com a observação de que ações de alto risco rodam sem perguntar. Abaixo: Connect an AI client, com um endereço MCP fictício, um código de pareamento e as abas Remote app, Gemini app e Agent on this PC; Latest observation, mostrando uma imagem de exemplo; e Activity, uma lista de chamadas de ferramentas com os resultados.">
  </picture>
  <br><sub>O Console em <code>http://127.0.0.1:18765/ui</code>, exibido quando o servidor é iniciado de forma independente, e não via stdio. Página real, dados de demonstração: o endereço, o código de pareamento, a imagem da observação e todas as entradas de log e durações são fictícios, não medições.</sub>
</p>

## Comparação

Última verificação em 2026-12-03: a nossa coluna vem do código-fonte; a outra, do README do próprio projeto. "Não encontrado" significa que não vimos o recurso ali, não que ele não exista. [Todas as linhas, mais projetos e as fontes][docs-compare].

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| Runtime a instalar | Nenhum: um `.exe` nativo; o túnel embutido usa um segundo `.exe` incluído no pacote | Python 3.14+ e `uv` |
| Endereço HTTPS público embutido | Sim, por meio de um sidecar do Tailscale Funnel incluído no pacote; requer conta do Tailscale | Não encontrado |
| Pergunta antes de ações arriscadas | **Desativado por padrão**; `--strict-approvals` ativa solicitações para uma lista de ações de alto risco (só no modo HTTP) | Uma contagem regressiva de consentimento antes de cada período de controle pela IA; se ninguém responder, o controle começa |
| Telemetria | Nenhuma própria encontrada no código-fonte (2026-12-03); o programa auxiliar do Tailscale incluído no pacote, sempre que roda, envia os logs do cliente Tailscale | Dados de uso anônimos, ativados por padrão, com opção de desativar |
| Histórico | Projeto novo, sem histórico de releases | 21 releases desde 2025-06; listado no diretório de conectores do Claude |

Onde os outros são mais fortes: o Windows-MCP é o servidor para Windows já consolidado, com uma base de usuários muito maior; se você quer a opção comprovada e tem Python, comece por ele. O [Desktop Commander][c-dc] edita arquivos Excel e Word existentes. O [clawdcursor][c-clawdcursor] e o [agent-desktop][c-agent-desktop] também rodam em macOS e Linux. Esses quatro projetos são todos instalados por um gerenciador de pacotes, um registro ou um diretório; o DeskUse é baixado manualmente, como um binário sem assinatura. O computer use [embutido no Claude Desktop e no app do ChatGPT para desktop][docs-builtin] é do próprio fornecedor e não exige configuração.

## Perguntas frequentes

**O Gemini pode controlar meu PC com Windows?**
É para isso que o modo remoto foi feito, com duas condições. O Google só permite que algumas contas adicionem apps personalizados no app Gemini: usuários com 18 anos ou mais nos EUA, com uma Conta do Google pessoal, o histórico ativado e o Gemini em inglês. Além disso, o fluxo ainda não foi testado de ponta a ponta. O "computer use" do próprio Google no app Gemini é só para Mac.

**Ele envia telemetria? O que sai do meu PC?**
O DeskUse não tem telemetria, relatórios de falhas nem verificação de atualizações próprios (auditoria do código-fonte, 2026-12-03). O programa auxiliar do Tailscale incluído no pacote, que qualquer inicialização sem `--stdio` nem `--tunnel none` pode abrir, conecta-se ao Tailscale e envia os logs do próprio cliente Tailscale. Tudo o que a IA observa vai para o cliente de IA que você conectou. [O que sai do seu PC][docs-privacy].

**Este é um produto do Google?**
Não. O DeskUse é um projeto independente de código aberto e não é afiliado ao Google.

Mais: [FAQ][docs-faq] · [solução de problemas][docs-troubleshooting]

## Compilar a partir do código-fonte

Windows 11, Rust 1.89 ou posterior (stable, target MSVC) e as Microsoft C++ Build Tools; Go apenas para o programa auxiliar do Tailscale.

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

O resultado é `target\release\deskuse.exe`; no [início rápido](#início-rápido), use o caminho completo dessa pasta `target\release` onde aparecer `C:\Tools\deskuse`. `scripts\build-release.ps1` empacota um zip igual ao da release, mas sem os arquivos de licença, que só o workflow de release adiciona. Detalhes: [compilar a partir do código-fonte][docs-build] e [CONTRIBUTING.md](CONTRIBUTING.md).

## Limitações conhecidas

A lista completa está em [limitações conhecidas][docs-limits] e no [SECURITY.md](SECURITY.md#known-limitations). As lacunas que mais importam:

- **O que ainda falta:** um instalador, presença no winget, no Scoop ou no MCP Registry ([arquivos preparados](packaging/README.md), nada enviado), uma listagem da extensão na Chrome Web Store, uma versão mínima conhecida do Windows e qualquer medição de desempenho.
- **Acesso remoto:** os escopos do OAuth não são aplicados, então um cliente pareado pode usar todas as ações; os tokens ficam gravados sem criptografia; não existe uma tela para listar ou revogar clientes pareados.
- **Isolamento:** só o modo `host` está completo, e as ações de shell e de arquivo sempre rodam no host. Para ter um isolamento de verdade, [rode-o em uma VM][docs-vm] ou em uma conta separada do Windows.

Mudanças: [CHANGELOG.md](CHANGELOG.md).

## Contribuição, segurança e suporte

- **Contribuir:** [CONTRIBUTING.md](CONTRIBUTING.md) e o [Código de Conduta](CODE_OF_CONDUCT.md). Relatos de compatibilidade com clientes e traduções da interface são o que mais ajuda.
- **Relatar uma vulnerabilidade:** de forma privada, como descrito no [SECURITY.md](SECURITY.md), e não em uma issue pública.
- **Obter ajuda:** [SUPPORT.md](SUPPORT.md), a [documentação][docs] e as [Discussions][discussions].

## Licença e avisos

Distribuído sob a [Licença MIT](LICENSE). Os componentes de terceiros estão listados em [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md); o programa auxiliar incluído no pacote incorpora a biblioteca `tsnet` do Tailscale. As marcas numeradas seguem a técnica de prompting Set-of-Mark.

**O DeskUse é um projeto independente de código aberto. Não é afiliado ao Google, nem endossado ou patrocinado por ele.** Gemini é uma marca comercial da Google LLC. Windows é uma marca comercial da Microsoft. Todos os outros nomes de produtos são marcas comerciais de seus respectivos proprietários e são usados aqui apenas para indicar compatibilidade.

[releases]: https://github.com/huuufu/deskuse/releases
[discussions]: https://github.com/huuufu/deskuse/discussions
[docs]: https://huuufu.github.io/deskuse/
[docs-quickstart]: https://huuufu.github.io/deskuse/start/quickstart/
[docs-verify]: https://huuufu.github.io/deskuse/start/install/#verify-the-download
[docs-smartscreen]: https://huuufu.github.io/deskuse/help/smartscreen/
[docs-remote]: https://huuufu.github.io/deskuse/guides/remote-access/
[docs-strict]: https://huuufu.github.io/deskuse/guides/strict-approvals/
[docs-chrome]: https://huuufu.github.io/deskuse/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/clients/
[docs-stdio-limits]: https://huuufu.github.io/deskuse/clients/#limits-of-stdio-mode
[docs-report]: https://huuufu.github.io/deskuse/clients/#report-your-result
[docs-claude-code]: https://huuufu.github.io/deskuse/clients/claude-code/
[docs-claude-desktop]: https://huuufu.github.io/deskuse/clients/claude-desktop/
[docs-cursor]: https://huuufu.github.io/deskuse/clients/cursor/
[docs-vscode]: https://huuufu.github.io/deskuse/clients/vscode-copilot/
[docs-codex]: https://huuufu.github.io/deskuse/clients/codex/
[docs-gemini-cli]: https://huuufu.github.io/deskuse/clients/gemini-cli/
[docs-antigravity]: https://huuufu.github.io/deskuse/clients/antigravity/
[docs-cline]: https://huuufu.github.io/deskuse/clients/cline/
[docs-devin]: https://huuufu.github.io/deskuse/clients/devin-desktop/
[docs-other]: https://huuufu.github.io/deskuse/clients/other-clients/
[docs-gemini-app]: https://huuufu.github.io/deskuse/clients/gemini-app/
[docs-gemini-who]: https://huuufu.github.io/deskuse/clients/gemini-app/#who-can-use-this-today
[docs-tools]: https://huuufu.github.io/deskuse/reference/tools/
[docs-defaults]: https://huuufu.github.io/deskuse/concepts/security-model/#what-runs-without-asking
[docs-security]: https://huuufu.github.io/deskuse/concepts/security-model/
[docs-threat]: https://huuufu.github.io/deskuse/concepts/threat-model/
[docs-control]: https://huuufu.github.io/deskuse/concepts/human-control/
[docs-privacy]: https://huuufu.github.io/deskuse/concepts/privacy/
[docs-how]: https://huuufu.github.io/deskuse/concepts/how-it-works/
[docs-compare]: https://huuufu.github.io/deskuse/compare/
[docs-builtin]: https://huuufu.github.io/deskuse/compare/built-in-computer-use/
[docs-faq]: https://huuufu.github.io/deskuse/help/faq/
[docs-troubleshooting]: https://huuufu.github.io/deskuse/help/troubleshooting/
[docs-limits]: https://huuufu.github.io/deskuse/help/known-limitations/
[c-windows-mcp]: https://github.com/CursorTouch/Windows-MCP
[c-clawdcursor]: https://github.com/AmrDab/clawdcursor
[c-dc]: https://github.com/wonderwhy-er/DesktopCommanderMCP
[c-agent-desktop]: https://github.com/vercel-labs/agent-desktop

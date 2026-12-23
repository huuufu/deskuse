<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Controle seu PC Windows pelo Gemini, Claude, ChatGPT ou qualquer cliente MCP e veja na sua tela o que ele faz.</b><br>
  O Computer Use oficial do Gemini só existe para Mac. O DeskUse leva Computer Use no Windows para o app Gemini (web e celular), claude.ai, ChatGPT, Claude Code, Cursor e Codex. Um único <code>.exe</code> nativo em Rust, sem Python nem Node.js.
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
  <img src="assets/readme/demo.webp" width="830" alt="Animação. Um ponteiro com uma luz âmbar voa até um campo de busca e digita, exporta as duas faturas encontradas, solta o controle quando a pessoa move o mouse, continua depois de Resume e aponta para uma das faturas.">
  <br><sub><b>O que você vê enquanto a IA trabalha.</b> Ela encontra o campo, digita, exporta o resultado, solta o controle assim que você toca no mouse e continua quando você clica em <b>Resume</b> ou dez segundos depois da sua última ação. Desenhado pelo código da sobreposição do DeskUse; o aplicativo é um exemplo.</sub>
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

O DeskUse é um **servidor MCP de Computer Use para Windows**, de código aberto: para apps de IA hospedados (**app Gemini**, **claude.ai**, **ChatGPT**) via HTTPS e para agentes de programação locais (**Claude Code**, **Cursor**, **Codex**, **VS Code**) via stdio.

- **Ele nomeia o controle em vez de procurá-lo em uma captura de tela.** A IA diz `click` com `find: "Save"`. Quando vários controles se encaixam igualmente bem, ela recebe uma lista, não um palpite.
- **A imagem chega quando a tela está parada.** Uma ação devolve uma captura depois que a tela para de mudar e informa o que foi atingido e o que mudou.
- **Você vê o que a IA faz.** Ela tem um ponteiro próprio, com uma luz suave e as palavras "Controlling the pointer". Uma moldura marca o alvo, e um indicador de status diz o que está acontecendo.
- **Você assume o controle ao tocar no mouse.** A sua entrada pausa a IA enquanto ela clica ou digita na janela em primeiro plano, e o indicador passa a mostrar Resume (retomar) e Stop (parar).
- **Preenche a lacuna no Windows (dez. 2026):** o computer use embutido nos apps de desktop do Claude e do ChatGPT toma o cursor em primeiro plano; a CLI do Claude Code não tem computer use com interface gráfica; o Windows-MCP exige Python 3.14+ e `uv`.
- **Um único `.exe` nativo em Rust:** sem Python nem Node.js. O `deskuse-tsfunnel.exe` incluído no pacote acrescenta um endereço HTTPS `*.ts.net` com OAuth 2.1 e um código de pareamento de 6 dígitos.
- **Interface em vários idiomas:** inglês, chinês simplificado e japonês; a extensão do Chrome, em oito idiomas. O que o modelo lê é apenas em inglês.

## Início rápido

> [!IMPORTANT]
> As solicitações de aprovação vêm **desativadas por padrão**: a IA age no seu PC real sem perguntar, com as permissões da sua conta do Windows. Leia [Segurança](#segurança) primeiro e use um PC ou uma VM em que você possa fazer experimentos sem prejuízo.

Para um cliente de IA no mesmo PC, como Claude Code, Cursor ou Codex: sem túnel, sem conta. Desenvolvido no Windows 11; o Windows 10 não foi testado.

**1. Baixe e descompacte.** Baixe o zip para Windows na [página de Releases][releases], [confira o checksum][docs-verify] e descompacte em uma pasta como `C:\Tools\deskuse`, ou [compile a partir do código-fonte](#compilar-a-partir-do-código-fonte).

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> Por isso, o Windows SmartScreen exibe um aviso na primeira execução: [o que esperar][docs-smartscreen].

**2. Adicione ao seu cliente.** No PowerShell, `connect` lista os clientes de IA que encontra neste PC; com um nome, ele adiciona o DeskUse a esse cliente. Depois, reinicie o cliente.

```powershell
cd C:\Tools\deskuse
.\deskuse.exe connect
.\deskuse.exe connect claude-code
```

Ele acrescenta uma única entrada à configuração do próprio cliente e deixa o resto como está: [como funciona][docs-connect]. Se ele não conhecer o seu cliente, [adicione a entrada à mão](#conecte-seu-cliente-de-ia).

**3. Comece com uma tarefa segura.** `List my open windows and describe the screen. Do not click anything.` Depois, algo pequeno: `Open Notepad and type "Hello from my AI client".`

Se algo não funcionar, `.\deskuse.exe doctor` exibe um relatório sobre o seu PC e não altera nada. Mais informações: [solução de problemas][docs-troubleshooting].

**Ctrl+Alt+F12** interrompe tudo; Resume no indicador de status deixa a IA continuar. Iniciado desta forma (stdio), o servidor não abre nenhuma porta de rede e não tem Console nem ícone na bandeja. [Limites do modo stdio][docs-stdio-limits] · [passo a passo completo][docs-quickstart]

**Se preferir usar um app hospedado** (o app Gemini, o claude.ai, o ChatGPT para desktop): o servidor é iniciado de forma independente, o programa auxiliar incluído no pacote dá ao seu PC um endereço público `*.ts.net` (requer conta do Tailscale), e um código de pareamento de 6 dígitos, exibido apenas no seu PC, aprova cada novo cliente. Leia antes [acesso remoto][docs-remote] e, no caso do app Gemini, [quem pode usar isso hoje][docs-gemini-who].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="Captura de tela da página de consentimento, com o título: Let this client control this PC? À esquerda: quem está pedindo, o que você permite e um aviso de que as solicitações de aprovação ficam desativadas, a menos que este PC esteja no modo de aprovações estritas. À direita: o campo do código de pareamento e os botões Allow connection e Deny.">
  </picture>
  <br><sub>A página de consentimento que um cliente remoto abre no seu navegador. Página real, dados de demonstração: o nome do cliente e o endereço dele são fictícios.</sub>
</p>

## Conecte seu cliente de IA

O servidor em si (stdio, HTTP com OAuth e pareamento, `observe`, `type`, `click`, `--strict-approvals`, parada de emergência) foi **verificado de ponta a ponta no Windows 11 Build 26200 (2026-12-07)**. As entradas de cada cliente, gravadas pelo `connect` ou adicionadas à mão, **vêm da documentação dos fornecedores** (consultada em 2026-12-07) e aguardam relatos de execução. [Informe o seu][docs-report].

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

O `deskuse.exe connect` configura a conexão local dos clientes desta tabela que vão do Claude Code ao Cline. Quando o DeskUse é iniciado de forma independente, o Console faz o mesmo com um botão, em **Connect**. Se você mover o programa para outra pasta, conecte de novo.

Para qualquer outro cliente local, ou à mão: a maioria aceita este bloco no arquivo de configuração MCP; [exceções e regras de caminhos do Windows][docs-clients].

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
| **Ver** | Uma captura de tela com os elementos numerados (`observe`), um controle pelo que está escrito nele (`find`), o texto de uma janela (`read`), uma pequena parte ampliada (`zoom`), a lista de janelas | Uma captura numera até 120 elementos da janela em primeiro plano ou da janela de destino; `find` procura além deles. O OCR do Windows ajuda quando um app expõe poucos controles, offline, nos idiomas instalados. A área de trabalho precisa estar desbloqueada. |
| **Agir** | Clicar, digitar, rolar, arrastar ou pousar o ponteiro em um controle indicado pelo que está escrito nele, pelo número ou pela posição; escolher um item de menu em uma única chamada (`menu: "File > Export as PDF"`); com `type`, escolher um item de uma lista suspensa, preencher uma data ou ajustar um controle deslizante; atalhos de teclado, janelas, área de transferência (texto e arquivos), abrir apps | `role`, `near` ("Delete" perto de "Invoice 42") e `nth` distinguem controles parecidos. O UI Automation é tentado primeiro, então muitas ações não movem o seu ponteiro. Os itens de menu também podem ser escolhidos em segundo plano, inclusive em programas clássicos. |
| **Trabalhar em segundo plano** | Usar uma janela que está atrás da sua (`background: true`) enquanto você trabalha em outra e mantém o mouse, o teclado e o foco | Diga no prompt o nome da janela e "em segundo plano", ou torne isso o padrão nas configurações. Ali, a sua entrada não pausa a IA; o atalho de parada continua funcionando. Arrastar e clicar com o botão direito exigem a janela em primeiro plano, e um navegador totalmente coberto por outras janelas para de desenhar. [Guia][docs-background]. |
| **Esperar e repetir** | Esperar um controle, uma janela, um download concluído ou uma tela parada; executar até 50 passos em um `batch`; guardá-los como receita | O que não acontece a tempo termina com `TIMEOUT`. Uma receita não aceita números de elementos, coordenadas de captura nem passos em uma página do Chrome, nem texto que pareça um segredo. Na visualização **Recipes** do Console, você mesmo pode ler, executar e excluir receitas, sem uma IA. |
| **Mostrar e pedir a você** | Apontar algo (`point`), mostrar uma linha no indicador de status (`notify`), passar o controle a você para uma senha ou um CAPTCHA (`request_human`) | `point` não clica em nada. Depois de `request_human`, a IA só continua quando você devolve o controle. |
| **Shell** | Sessões de PowerShell, `pwsh` e `cmd` | Com as permissões da sua conta do Windows. |
| **Arquivos** | Listar, ler, gravar, editar, pesquisar | As ferramentas de arquivo recusam gravações em `C:\Windows`, `C:\Program Files` e outras quatro pastas do sistema; essa regra não vale para comandos de shell. |
| **Documentos** | Ler Excel, Word, texto de PDF e CSV; gravar `.xlsx` e `.docx` | Não precisa do Office. A gravação substitui sem perguntar um arquivo existente com o mesmo nome; não edita arquivos existentes nem lê PDFs digitalizados. |
| **Navegador** | Listar abas, abrir um endereço, ler o texto de páginas no Chrome | Só em um Chrome que você inicia com uma porta de depuração, que o Chrome 136 e posteriores só abrem para um perfil separado: não é o seu Chrome do dia a dia (para isso, veja a próxima linha). Não testado. [Guia][docs-chrome]. |
| **Seu Chrome** | Abrir, ler, clicar, digitar, preencher formulários e fazer capturas de tela no seu Chrome do dia a dia, já com login feito, em segundo plano | Exige a extensão do DeskUse (2.1.0 ou posterior): fica desativada até você executar `deskuse.exe chrome-install` e carregar a extensão no Chrome (Modo do desenvolvedor, "Carregar sem compactação"). Só funciona em abas do grupo de abas "DeskUse"; sites de bancos, pagamentos e corretoras de criptomoedas e campos de senha são recusados; a execução de JavaScript fica desativada, a menos que você a ative. Testado em um PC com o Chrome 158. [Guia][docs-chrome-ext]. |

Por padrão, o cliente vê uma única ferramenta, `deskuse`, então permiti-la uma vez permite todas as ações, inclusive comandos de shell. Com `--full-tools`, o servidor lista 41 ferramentas: `deskuse` mais 40 ferramentas específicas ([referência][docs-tools]). Um `batch` de passos termina, por padrão, com uma captura do resultado do último passo; se houver só arquivos e comandos, não há captura.

## Segurança

Este é o comportamento padrão ([tabela completa][docs-defaults]).

| O que a IA faz | Por padrão | Com `--strict-approvals` |
|---|---|---|
| Olhar a tela, ler arquivos, clicar e digitar em janelas comuns | Executa | Executa |
| Criar, sobrescrever ou editar arquivos com as ferramentas de arquivo; executar um comando de shell que não corresponde a nenhum padrão de alto risco (rodar um script, `Copy-Item`, `Invoke-WebRequest`, `git push`) | Executa | **Executa: nunca pergunta** |
| Clicar em "Pay", "Delete" ou "Send", digitar em um terminal, fechar uma janela, executar `Remove-Item` ou `taskkill`, iniciar um app que não está na lista de permissões | **Executa sem perguntar** | Pergunta a você antes. Bloqueado após 60 segundos sem resposta. |
| Agir sobre uma janela de gerenciador de senhas ou uma janela de login do Windows; clicar em um campo de senha, ou digitar em um que a chamada indica como alvo ou que tem o foco do teclado; executar texto que corresponde a um padrão destrutivo (formatar uma unidade, `diskpart`, excluir cópias de sombra); gravar em `C:\Windows` com as ferramentas de arquivo; ler os segredos do próprio servidor | Bloqueado | Bloqueado |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.webp">
    <img src="assets/readme/console-approval-light.webp" width="830" alt="Captura de tela do Console. A IA pede aprovação para executar um comando do PowerShell em uma pasta. O cartão mostra o comando, o programa, o motivo dado pelo modelo, por que o DeskUse pergunta, uma contagem regressiva até a solicitação ser negada e os botões Allow once, Deny e Allow similar for 10 min.">
  </picture>
  <br><sub>Um comando de alto risco aguardando no Console, o que só acontece com <code>--strict-approvals</code>. Página real, dados de demonstração: o comando, a pasta e o motivo são fictícios.</sub>
</p>

**Conheça estes limites antes de instalar**

- **As solicitações de aprovação vêm desativadas por padrão.** Com `--strict-approvals`, uma caixa de diálogo do Windows pergunta antes de ações de alto risco, e o Console também pergunta quando o servidor é iniciado de forma independente.
- **As aprovações estritas não cobrem gravações de arquivos nem comandos de shell comuns.** Escrever um script e depois executá-lo nunca gera uma pergunta sobre o conteúdo dele. A exceção são os arquivos que dizem a um cliente de IA quais programas iniciar.
- **"Bloqueado" é um filtro de padrões, não uma sandbox.** Os caminhos são lidos exatamente como foram escritos: `Remove-Item C:\projects\build -Recurse -Force` é bloqueado, mas o mesmo comando com `.\build` não é. A regra das pastas do sistema vale apenas para as ferramentas de arquivo, e algumas regras não olham dentro de `cmd /c …` ou `powershell -Command …`.
- **Campos de senha:** atalhos de teclado e colar em um campo de senha com foco não são verificados.
- **O modo de túnel padrão é `auto`.** Quando é iniciado de forma independente, e não via stdio, mesmo com um clique duplo, o programa pode colocar na internet um endpoint do seu PC protegido por OAuth; `--tunnel none` o mantém local.
- **Software de controle remoto:** a entrada que ele envia não pausa a IA, a menos que você ative `control_guard.count_remote_input`.
- **Só três idiomas.** As palavras-chave de risco e os títulos de janelas sensíveis existem em inglês, japonês e chinês simplificado; documentos de identidade nacionais são mascarados em dois formatos (o My Number japonês e o documento de identidade de residente da China continental). Em um Windows em outro idioma, a maioria dos botões não corresponde a nenhuma palavra-chave de risco, então as aprovações estritas não perguntam antes de eles serem clicados.
- **Tudo o que está visível na sua tela é enviado ao cliente de IA como imagem.** As janelas de gerenciadores de senhas são cobertas de preto; nada analisa a imagem em busca de dados pessoais.
- **A extensão do Chrome age como você.** Depois de instalada, todo cliente de IA conectado, inclusive os remotos, pode usar os sites em que o seu perfil do Chrome está logado, nas abas do DeskUse. Por padrão, um clique em "Pagar" ou "Enviar" ali é executado sem perguntar, como na área de trabalho. [O que ela recusa][docs-chrome-ext].
- **Injeção de prompt.** Textos na tela, em páginas web e em arquivos podem tentar dar instruções ao modelo. O servidor marca o texto da tela e da web, mas não o conteúdo de arquivos nem a saída do shell, como conteúdo não confiável para o cliente: é uma mitigação, não uma garantia.

**O que você vê:** enquanto a IA trabalha na área de trabalho, o DeskUse desenha o ponteiro dela, uma moldura em volta do alvo, uma luz nas bordas da tela e o indicador de status; quando ela trabalha em segundo plano, só o indicador. Só os botões do indicador recebem cliques. As capturas da IA não contêm essa sobreposição. Ações de shell, arquivos, documentos e navegador não são mostradas.

**Para assumir o controle:** use o mouse ou o teclado enquanto a IA clica, digita, rola ou arrasta, e ela pausa. Depois de dez segundos sem entrada sua, contados regressivamente no indicador, o controle volta para ela (`control_guard.resume_after_idle_sec` no `config.json`; 0 desativa). Se você a interromper de novo nos 30 segundos seguintes, ela espera até você pressionar Resume. O que ela faz em segundo plano não é pausado: nesse caso, pare a IA.

**Para parar:** pressione **Ctrl+Alt+F12** ou use Stop no Console ou Emergency stop (parada de emergência) na bandeja. A IA para em todos os apps que usam o DeskUse nesta área de trabalho, até você pressionar Resume no Console, na bandeja ou no indicador de status, que reaparece quando a IA tenta continuar. Se outro programa já estiver usando o atalho, ele só funciona enquanto a IA está trabalhando e durante um minuto depois.

**Só olhar:** ative "Look, but do not touch" no menu da bandeja ou no Console (`control_guard.look_only` no `config.json`), e a IA vê a tela e lê arquivos, documentos e páginas web, mas não altera nada: não usa o mouse nem o teclado, não mexe em janelas nem em arquivos, não abre programas, não executa comandos e não age no navegador.

Leia antes de confiar nele: [modelo de segurança][docs-security] · [limitações conhecidas][docs-limits] · [SECURITY.md](SECURITY.md) · [modelo de ameaças][docs-threat] · [como manter o controle][docs-control] · [o que sai do seu PC][docs-privacy] · [aprovações estritas][docs-strict]

## Como funciona

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="Diagrama. Um cliente de IA chega ao DeskUse via stdio ou via HTTPS com OAuth. Uma chamada de ferramenta passa pelas verificações de segurança e pela política e vai para a área de trabalho ou para shell, arquivos, documentos e navegador. O resultado volta para o cliente. O Console, a bandeja e o atalho de parada ficam com a pessoa.">
  </picture>
</p>

1. **O seu cliente de IA chama `deskuse`,** via stdio ou via HTTPS com um token OAuth.
2. **O servidor verifica antes:** parada de emergência, se você usou o mouse ou o teclado há pouco, a janela de destino, o elemento, a política.
3. **Para encontrar um controle,** ele pergunta ao UI Automation pelas palavras e depois as procura nos pixels com o OCR do Windows. **Para ver,** ele captura a tela, cobre de preto as janelas sensíveis, lê os controles, acrescenta texto de OCR se necessário e numera cada elemento.
4. **Para clicar,** ele tenta uma ação do UI Automation, depois uma mensagem ao controle e, por último, o mouse real. **Para digitar,** ele clica no campo e envia um caractere após o outro, como em um teclado. Em segundo plano, ele não usa nem o seu mouse nem o seu teclado.
5. **Ele responde** quando a tela está parada: o resultado, o que foi atingido, o que mudou e uma captura de tela nova. Mais: [como funciona][docs-how].

No PC em que foi medido, observar uma janela pequena leva de 50 a 55 ms (de 460 a 485 na 2.1.1), e uma página no Chrome, cerca de 100 ms (de 285 a 320 na 2.1.1). Quando a tela já está parada, a imagem depois de uma ação leva de 28 a 45 ms (de 93 a 102 na 2.1.1).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.webp">
    <img src="assets/readme/console-light.webp" width="830" alt="Captura de tela do Console enquanto uma IA trabalha. Uma imagem da área de trabalho mostra o ponteiro da IA, sua luz âmbar e uma moldura em volta do item de menu em que ela clica. Ao lado há uma linha do tempo das últimas ações com o tempo que cada uma levou. Uma barra no topo diz o que está acontecendo e tem os botões Pause e Stop.">
  </picture>
  <br><sub>O Console em <code>http://127.0.0.1:18765/ui</code>, exibido quando o servidor é iniciado de forma independente, e não via stdio. Página real, dados de demonstração: o aplicativo, as entradas de log e as durações são fictícios, não medições.</sub>
</p>

## Comparação

Última verificação em 2026-12-03: a nossa coluna vem do código-fonte; a outra, do README do próprio projeto. "Não encontrado" significa que não vimos o recurso ali, não que ele não exista. [Todas as linhas, mais projetos e as fontes][docs-compare].

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| Runtime a instalar | Nenhum: um `.exe` nativo; o túnel embutido usa um segundo `.exe` incluído no pacote | Python 3.14+ e `uv` |
| Endereço HTTPS público embutido | Sim, por meio de um sidecar do Tailscale Funnel incluído no pacote; requer conta do Tailscale | Não encontrado |
| Pergunta antes de ações arriscadas | **Desativado por padrão**; `--strict-approvals` ativa solicitações para uma lista de ações de alto risco | Uma contagem regressiva de consentimento antes de cada período de controle pela IA; se ninguém responder, o controle começa |
| Telemetria | Nenhuma própria encontrada no código-fonte (2026-12-03); o programa auxiliar do Tailscale incluído no pacote envia os logs do cliente Tailscale | Dados de uso anônimos, ativados por padrão, com opção de desativar |
| Histórico | Projeto novo, primeira release em 2026-12-07 | 21 releases desde 2025-06; listado no diretório de conectores do Claude |

Onde os outros são mais fortes: o Windows-MCP é o servidor para Windows já consolidado, com uma base de usuários muito maior; se você quer a opção comprovada e tem Python, comece por ele. O [Desktop Commander][c-dc] edita arquivos Excel e Word existentes. O [clawdcursor][c-clawdcursor] e o [agent-desktop][c-agent-desktop] também rodam em macOS e Linux. Os quatro são instalados por um gerenciador de pacotes, um registro ou um diretório. O computer use [embutido no Claude Desktop e no app do ChatGPT para desktop][docs-builtin] é do próprio fornecedor e não exige configuração.

## Perguntas frequentes

**O Gemini pode controlar meu PC com Windows?**
Sim, pelo modo remoto: o seu PC ganha um endereço `*.ts.net/mcp`, protegido por OAuth 2.1 e um código de pareamento, e você o adiciona em **Settings → Connectors → + Custom** no Gemini web (depois dá para usar na web e no celular). A página de ajuda do Google lista EUA / 18+ / conta pessoal / histórico ativado / inglês; em dez. 2026, algumas contas pessoais fora dos EUA também veem a interface de conectores personalizados, então confira o menu de configurações do seu Gemini. O fluxo com o próprio app Gemini ainda não foi testado de ponta a ponta.

**Posso ver o que a IA faz e usar o PC enquanto isso?**
Sim. O ponteiro dela e o indicador de status mostram o que ela faz na área de trabalho. Peça que ela trabalhe [em segundo plano][docs-background], e ela usa uma janela atrás da sua, enquanto o mouse e o teclado continuam com você. Caso contrário, vocês os dividem: a sua entrada a pausa enquanto ela age e, entre duas ações, a próxima espera até você ficar 1,5 segundo sem tocar em nada, ou falha depois de cerca de quatro. [Como manter o controle][docs-control].

**A IA precisa de uma captura de tela antes de cada clique?**
Não. Ela pode nomear o controle e recebe uma captura nova. Um ícone sem nome ainda precisa de uma antes.

**Ele envia telemetria? O que sai do meu PC?**
Não há telemetria, relatório de falhas nem verificação de atualizações próprios (auditoria do código-fonte, 2026-12-03). O programa auxiliar do Tailscale incluído no pacote, que qualquer inicialização sem `--stdio` nem `--tunnel none` pode abrir, envia os logs do próprio cliente Tailscale. Tudo o que a IA observa vai para o cliente de IA que você conectou. [O que sai do seu PC][docs-privacy].

Mais: [FAQ][docs-faq] · [solução de problemas][docs-troubleshooting]

## Compilar a partir do código-fonte

Windows 11, Rust 1.89 ou posterior (stable, target MSVC) e as Microsoft C++ Build Tools; Go apenas para o programa auxiliar do Tailscale.

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

O resultado é `target\release\deskuse.exe`; continue nessa pasta a partir do passo 2 do [início rápido](#início-rápido). `scripts\build-release.ps1` empacota um zip igual ao da release, mas sem os arquivos de licença, que só o workflow de release adiciona. Detalhes: [compilar a partir do código-fonte][docs-build] e [CONTRIBUTING.md](CONTRIBUTING.md).

## Limitações conhecidas

A lista completa está em [limitações conhecidas][docs-limits] e no [SECURITY.md](SECURITY.md#known-limitations). As lacunas que mais importam:

- **O que ainda falta:** um instalador, presença no winget, no Scoop ou no MCP Registry ([arquivos preparados](packaging/README.md), nada enviado), uma listagem da extensão na Chrome Web Store, uma versão mínima conhecida do Windows e números de desempenho de mais de um PC.
- **Acesso remoto:** os escopos do OAuth não são aplicados, então um cliente pareado pode usar todas as ações; os tokens ficam gravados sem criptografia; não existe uma tela para listar ou revogar clientes pareados.
- **Isolamento:** só o modo `host` está completo, e as ações de shell e de arquivo sempre rodam no host. Para ter um isolamento de verdade, [rode-o em uma VM][docs-vm] ou em uma conta separada do Windows.

Mudanças: [CHANGELOG.md](CHANGELOG.md).

## Contribuição, segurança e suporte

- **Contribuir:** [CONTRIBUTING.md](CONTRIBUTING.md) e o [Código de Conduta](CODE_OF_CONDUCT.md). Relatos de compatibilidade com clientes e traduções da interface são o que mais ajuda.
- **Relatar uma vulnerabilidade:** de forma privada, como descrito no [SECURITY.md](SECURITY.md), e não em uma issue pública.
- **Obter ajuda:** [SUPPORT.md](SUPPORT.md), a [documentação][docs] e as [Discussions][discussions].

## Comunidade

<a href="https://linux.do"><img src="https://linux.do/logo-128.svg" alt="LINUX DO" height="24" align="absmiddle"></a> Este projeto reconhece e apoia a comunidade [LINUX DO](https://linux.do).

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
[docs-background]: https://huuufu.github.io/deskuse/guides/work-in-background/
[docs-chrome]: https://huuufu.github.io/deskuse/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/clients/
[docs-connect]: https://huuufu.github.io/deskuse/clients/#with-one-command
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

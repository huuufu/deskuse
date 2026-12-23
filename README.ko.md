<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Gemini, Claude, ChatGPT 또는 모든 MCP 클라이언트로 Windows PC를 제어하고, AI가 무엇을 하는지 화면에서 확인하세요.</b><br>
  Google 공식 Gemini Computer Use는 Mac 전용입니다. DeskUse는 Windows의 Computer Use(AI가 PC를 조작하는 것)를 Gemini 앱(웹·모바일), claude.ai, ChatGPT, Claude Code, Cursor, Codex에 제공합니다. 네이티브 Rust <code>.exe</code> 하나이며 Python이나 Node.js가 필요 없습니다.
</p>

<p align="center">
  <b>상태:</b> 핵심 stdio 및 HTTP/OAuth 흐름은 2026-12-07 Windows 11에서 실기 검증되었습니다. 클라이언트별 설정 예시는 벤더 문서를 기반으로 하며, 바이너리는 아직 코드 서명이 없습니다.<br>
  독립 오픈 소스 프로젝트이며, Google과 제휴 관계가 없습니다.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078D4">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-orange">
  <img alt="Zero Python / Node" src="https://img.shields.io/badge/runtime-Zero%20Python%20%2F%20Node-10b981">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <b>한국어</b> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.de.md">Deutsch</a>
</p>

<p align="center">
  앱 인터페이스와 문서 사이트는 영어, 중국어 간체, 일본어로만 제공되며, 한국어 Windows에서는 인터페이스가 영어로 표시됩니다.<br>
  이 README는 번역본이며, 영어 README와 내용이 다를 때는 영어 README를 기준으로 합니다.
</p>

<p align="center">
  <img src="assets/readme/demo.webp" width="830" alt="애니메이션: 호박색 빛을 두른 포인터가 검색란으로 날아가 입력하고, 찾은 송장 두 건을 내보냅니다. 사람이 마우스를 움직이면 손을 떼고, Resume을 누르면 이어서 하며, 송장 하나를 가리킵니다.">
  <br><sub><b>AI가 일하는 동안 보이는 화면.</b> 입력란을 찾아 입력하고 결과를 내보냅니다. 마우스에 손을 대는 순간 손을 떼고, <b>Resume</b>을 누르거나 마지막 입력 후 10초가 지나면 이어서 합니다. DeskUse의 오버레이 코드로 그린 것이며, 앱은 예시입니다.</sub>
</p>

<p align="center">
  <a href="#빠른-시작">빠른 시작</a> ·
  <a href="#ai-클라이언트-연결">클라이언트</a> ·
  <a href="#안전">안전</a> ·
  <a href="#동작-방식">동작 방식</a> ·
  <a href="#다른-프로젝트와-비교">비교</a> ·
  <a href="#자주-묻는-질문">FAQ</a> ·
  <a href="https://huuufu.github.io/deskuse/">문서</a>
</p>

## 소개

DeskUse는 오픈 소스 **Windows Computer Use MCP 서버**입니다. 호스팅형 AI 앱(**Gemini 앱**, **claude.ai**, **ChatGPT**)은 HTTPS로, 로컬 코딩 에이전트(**Claude Code**, **Cursor**, **Codex**, **VS Code**)는 stdio로 연결합니다.

- **스크린샷에서 찾는 대신 컨트롤을 이름으로 지정합니다.** AI는 `find: "Save"`를 붙여 `click`하면 됩니다. 똑같이 잘 맞는 컨트롤이 여러 개면 추측하지 않고 목록을 받습니다.
- **화면이 멈춘 뒤에 이미지가 옵니다.** 작업은 화면 변화가 멈춘 다음 스크린샷을 돌려주며, 무엇을 눌렀고 무엇이 바뀌었는지 함께 알려 줍니다.
- **AI가 하는 일이 보입니다.** AI는 부드러운 빛과 "Controlling the pointer"라는 글자가 붙은 자체 포인터를 가집니다. 대상은 테두리로 표시되고, 상태 표시가 지금 무슨 일이 일어나는지 알려 줍니다.
- **마우스를 만지면 직접 제어할 수 있습니다.** AI가 맨 앞 창에서 클릭하거나 입력하는 동안 사용자가 입력하면 AI가 일시 중지되고, 상태 표시에 Resume(재개)과 Stop(정지) 버튼이 나타납니다.
- **Windows의 빈자리를 채웁니다(2026-12):** Claude/ChatGPT 데스크톱 앱에 내장된 Computer Use는 전면 커서를 차지하고, Claude Code CLI에는 GUI Computer Use가 없으며, Windows-MCP는 Python 3.14+와 `uv`가 필요합니다.
- **네이티브 Rust `.exe` 하나:** Python도 Node.js도 필요 없습니다. 함께 들어 있는 `deskuse-tsfunnel.exe`가 OAuth 2.1과 6자리 페어링 코드를 갖춘 `*.ts.net` HTTPS 주소를 추가합니다.
- **다국어 UI:** 영어, 중국어 간체, 일본어이며, Chrome 확장 프로그램은 여덟 개 언어입니다. 모델이 읽는 내용은 영어뿐입니다.

## 빠른 시작

> [!IMPORTANT]
> 승인 프롬프트는 **기본적으로 꺼져 있습니다**. AI는 묻지 않고 사용자의 Windows 계정 권한으로 실제 PC에서 동작합니다. 먼저 [안전](#안전)을 읽고, 실험해도 괜찮은 PC나 VM에서 사용하세요.

아래는 Claude Code, Cursor, Codex처럼 같은 PC에서 실행되는 AI 클라이언트를 위한 절차입니다. 터널도 계정도 필요 없습니다. Windows 11에서 개발했으며, Windows 10에서는 테스트하지 않았습니다.

**1. 내려받아 압축을 풉니다.** [Releases 페이지][releases]에서 Windows용 zip을 내려받아 [체크섬을 확인][docs-verify]한 뒤 `C:\Tools\deskuse` 같은 폴더에 압축을 풉니다. [소스에서 빌드](#소스에서-빌드)해도 됩니다.

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> 따라서 처음 실행할 때 Windows SmartScreen이 경고를 표시합니다. [어떤 화면이 나오는지][docs-smartscreen] 확인하세요.

**2. 클라이언트에 추가합니다.** PowerShell에서 `connect`를 실행하면 이 PC에서 찾은 AI 클라이언트 목록이 나오고, 뒤에 이름을 붙여 실행하면 그 클라이언트에 DeskUse가 추가됩니다. 그런 다음 클라이언트를 다시 시작하세요.

```powershell
cd C:\Tools\deskuse
.\deskuse.exe connect
.\deskuse.exe connect claude-code
```

클라이언트 자체 설정에 항목 하나만 추가하고 나머지는 그대로 둡니다. [작동 방식][docs-connect]을 참고하세요. `connect`가 지원하지 않는 클라이언트에는 [항목을 직접 추가](#ai-클라이언트-연결)하세요.

**3. 안전한 첫 작업을 맡겨 봅니다.** `List my open windows and describe the screen. Do not click anything.` 그다음 간단한 작업을 시켜 봅니다: `Open Notepad and type "Hello from my AI client".`

제대로 동작하지 않으면 `.\deskuse.exe doctor`를 실행하세요. 아무것도 바꾸지 않고 PC 상태를 보고합니다. 자세한 내용은 [문제 해결][docs-troubleshooting]을 참고하세요.

**Ctrl+Alt+F12**를 누르면 모든 동작이 멈추고, 상태 표시의 Resume을 누르면 AI가 계속합니다. 이렇게(stdio로) 시작하면 서버는 네트워크 포트를 열지 않으며, 콘솔과 트레이 아이콘이 없습니다. [stdio 모드의 제한][docs-stdio-limits] · [전체 과정][docs-quickstart]

**호스팅형 앱에서 연결하려면**(Gemini 앱, claude.ai, ChatGPT 데스크톱 앱) 서버를 단독으로 실행합니다. 함께 들어 있는 헬퍼가 PC에 공개 `*.ts.net` 주소를 부여하고(Tailscale 계정 필요), 새 클라이언트는 PC에만 표시되는 6자리 페어링 코드로 하나씩 승인합니다. 먼저 [원격 접속][docs-remote] 문서를 읽고, Gemini 앱이라면 [현재 사용할 수 있는 사용자][docs-gemini-who]도 확인하세요.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="동의 페이지 스크린샷. 제목은 Let this client control this PC?입니다. 왼쪽에는 요청한 쪽, 허용하는 내용, 그리고 이 PC가 엄격 승인 모드로 실행 중이 아니면 승인 프롬프트가 꺼져 있다는 경고가 있습니다. 오른쪽에는 페어링 코드 입력란과 Allow connection, Deny 버튼이 있습니다.">
  </picture>
  <br><sub>원격 클라이언트가 사용자의 브라우저에 여는 동의 페이지입니다. 실제 페이지, 시연용 데이터: 클라이언트 이름과 주소는 예시 값입니다.</sub>
</p>

## AI 클라이언트 연결

서버 자체(stdio, OAuth와 페어링을 사용하는 HTTP, `observe`, `type`, `click`, `--strict-approvals`, 긴급 정지)는 **2026-12-07 Windows 11 Build 26200에서 처음부터 끝까지 실기 검증**되었습니다. 클라이언트별 설정 항목은 `connect`가 쓰는 것이든 직접 추가하는 것이든 **벤더 문서를 근거로 한 것**(2026-12-07 확인)이며, 실행 결과 보고를 기다리고 있습니다. [결과를 알려 주세요][docs-report].

| 클라이언트와 안내 | 로컬 (stdio) | 원격 (HTTPS + OAuth) |
|---|---|---|
| [Claude Code][docs-claude-code] | 예 | 예 |
| [Claude Desktop, claude.ai][docs-claude-desktop] | 예 (Claude Desktop) | 예 (커스텀 커넥터) |
| [Cursor][docs-cursor] | 예 | 예 |
| [VS Code + GitHub Copilot][docs-vscode] | 예 | 예 (로그인 미확인) |
| [Codex CLI, ChatGPT 데스크톱 앱][docs-codex] | 예 | 예 |
| [Gemini CLI][docs-gemini-cli] | 예 | 예 |
| [Antigravity][docs-antigravity] | 예 | 예 |
| [Cline][docs-cline] | 예 | 예 (로그인 미확인) |
| [Gemini 앱][docs-gemini-app] | 아니요 | 예, [대상 계정][docs-gemini-who]만 |
| [Devin Desktop (구 Windsurf)][docs-devin] | 설정 예시 아직 없음 | 설정 예시 아직 없음 |
| [기타 MCP 클라이언트][docs-other] | 범용 명령 | 범용 엔드포인트 |

이 표에서 Claude Code부터 Cline까지의 클라이언트는 `deskuse.exe connect`로 로컬 연결을 설정할 수 있습니다. DeskUse를 단독으로 실행 중이라면 콘솔의 **Connect** 화면에서 버튼으로도 할 수 있습니다. 프로그램을 다른 위치로 옮겼다면 다시 연결하세요.

그 밖의 로컬 클라이언트를 쓰거나 직접 설정할 때는 대부분 MCP 설정 파일에 아래 블록을 넣으면 됩니다. [예외와 Windows 경로 작성 규칙][docs-clients]을 참고하세요.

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

## 할 수 있는 일

| 영역 | AI가 요청할 수 있는 작업 | 알아 둘 점 |
|---|---|---|
| **보기** | 요소마다 번호가 붙은 스크린샷(`observe`), 표시된 글자로 컨트롤 찾기(`find`), 창의 텍스트(`read`), 작은 영역 확대(`zoom`), 창 목록 | 스크린샷은 맨 앞 창 또는 대상 창의 요소를 최대 120개까지 번호를 매기며, `find`는 그 너머까지 찾습니다. 앱이 컨트롤을 적게 노출하면 Windows OCR이 오프라인으로 보완하며, 인식 언어는 설치된 언어입니다. 데스크톱이 잠금 해제되어 있어야 합니다. |
| **조작** | 표시된 글자, 번호 또는 좌표로 지정한 컨트롤에 클릭, 입력, 스크롤, 드래그, 포인터 올려 두기. 호출 한 번으로 메뉴 항목 선택(`menu: "File > Export as PDF"`). `type`으로 드롭다운 목록의 항목 선택, 날짜 입력, 슬라이더 설정. 단축키, 창, 클립보드(텍스트와 파일), 앱 실행 | `role`, `near`("Invoice 42" 옆의 "Delete"), `nth`로 비슷한 컨트롤을 구분합니다. 먼저 UI Automation을 시도하므로 많은 작업이 마우스 포인터를 움직이지 않습니다. 메뉴 항목은 백그라운드에서도 선택할 수 있으며, 클래식 Windows 프로그램에서도 마찬가지입니다. |
| **백그라운드에서 작업** | 사용자의 창 뒤에 있는 창을 사용하기(`background: true`). 사용자는 다른 창에서 계속 작업하며 마우스, 키보드, 포커스를 그대로 유지 | 프롬프트에 창 이름과 "백그라운드에서"를 적거나, 설정에서 기본값으로 지정하세요. 이때는 사용자가 입력해도 AI가 일시 중지되지 않으며, 정지 단축키로 멈출 수 있습니다. 드래그와 오른쪽 클릭은 창이 맨 앞에 있어야 하고, 다른 창에 완전히 가려진 브라우저는 화면을 새로 그리지 않습니다. [안내][docs-background]. |
| **대기와 반복** | 컨트롤, 창, 다운로드 완료, 화면이 멈추기를 기다림. 한 번의 `batch`로 최대 50단계 실행, 그 단계를 레시피(recipe)로 저장 | 시간 안에 일어나지 않으면 `TIMEOUT`으로 끝납니다. 레시피에는 요소 번호, 스크린샷 좌표, Chrome 페이지에서 하는 단계, 비밀 정보처럼 보이는 텍스트를 저장할 수 없습니다. 콘솔의 **Recipes** 화면에서는 AI 없이 직접 레시피를 확인하고 실행하고 삭제할 수 있습니다. |
| **보여 주고 요청하기** | 화면의 위치를 가리키기(`point`), 상태 표시에 한 줄 보여 주기(`notify`), 비밀번호나 CAPTCHA를 위해 사용자에게 넘기기(`request_human`) | `point`는 아무것도 클릭하지 않습니다. `request_human` 뒤에는 사용자가 제어권을 돌려줘야 AI가 계속합니다. |
| **셸** | PowerShell, `pwsh`, `cmd` 세션 | 사용자의 Windows 계정 권한으로 실행됩니다. |
| **파일** | 목록 보기, 읽기, 쓰기, 편집, 검색 | 파일 도구는 `C:\Windows`, `C:\Program Files`와 그 밖의 시스템 폴더 네 곳 아래에 쓰는 것을 거부합니다. 셸 명령에는 이 규칙이 적용되지 않습니다. |
| **문서** | Excel, Word, PDF 텍스트, CSV 읽기, `.xlsx`, `.docx` 쓰기 | Office가 없어도 됩니다. 쓰기는 같은 이름의 기존 파일을 묻지 않고 덮어씁니다. 기존 파일을 열어 고치는 편집은 하지 않으며, 스캔한 PDF도 읽지 않습니다. |
| **브라우저** | Chrome에서 탭 목록 보기, 주소 열기, 페이지 텍스트 읽기 | 디버깅 포트를 지정해 직접 시작한 Chrome에서만 동작합니다. Chrome 136 이상은 별도 프로필에서만 이 포트를 열므로, 평소 쓰는 Chrome에서는 쓸 수 없습니다(그 용도는 다음 행 참고). 테스트하지 않았습니다. [안내][docs-chrome]. |
| **내 Chrome** | 평소 쓰는, 로그인된 Chrome에서 백그라운드로 열기, 읽기, 클릭, 입력, 양식 작성, 스크린샷 | DeskUse 확장 프로그램(2.1.0 이상)이 필요합니다. 기본적으로 꺼져 있으며, `deskuse.exe chrome-install`을 실행한 뒤 Chrome에서 확장 프로그램을 로드해야 켜집니다(개발자 모드 → "압축해제된 확장 프로그램을 로드합니다"). "DeskUse" 탭 그룹의 탭에서만 동작하며, 은행·결제·암호화폐 거래소 사이트와 비밀번호 입력란은 거부하고, JavaScript 실행은 직접 켜기 전까지 꺼져 있습니다. Chrome 158이 설치된 PC 한 대에서 테스트했습니다. [안내][docs-chrome-ext]. |

기본적으로 클라이언트에는 도구 하나, `deskuse`만 보이므로, 한 번 허용하면 셸 명령을 포함한 모든 작업이 허용됩니다. `--full-tools`를 지정하면 서버는 도구 41개, 즉 `deskuse`와 세분화된 도구 40개를 노출합니다([레퍼런스][docs-tools]). 여러 단계를 묶은 `batch`는 기본적으로 마지막 단계의 결과를 보여 주는 스크린샷을 돌려줍니다. 파일과 명령만 있으면 스크린샷을 돌려주지 않습니다.

## 안전

기본 동작은 다음과 같습니다([전체 표][docs-defaults]).

| AI가 하는 일 | 기본값 | `--strict-approvals` 사용 시 |
|---|---|---|
| 화면 보기, 파일 읽기, 일반 창에서 클릭과 입력 | 실행 | 실행 |
| 파일 도구로 파일 만들기, 덮어쓰기, 편집. 고위험 패턴에 해당하지 않는 셸 명령 실행(스크립트 실행, `Copy-Item`, `Invoke-WebRequest`, `git push`) | 실행 | **실행: 묻지 않음** |
| "Pay", "Delete", "Send" 클릭, 터미널에 입력, 창 닫기, `Remove-Item`이나 `taskkill` 실행, 허용 목록에 없는 앱 시작 | **묻지 않고 실행** | 먼저 확인 요청. 60초 안에 응답이 없으면 거부 |
| 비밀번호 관리자 창이나 Windows 로그인 프롬프트에 대한 조작. 비밀번호 입력란 클릭, 또는 호출이 대상으로 지정했거나 키보드 포커스를 가진 비밀번호 입력란에 입력. 파괴적 패턴에 해당하는 텍스트 실행(드라이브 포맷, `diskpart`, 섀도 복사본 삭제). 파일 도구로 `C:\Windows` 아래에 쓰기. 서버 자체의 비밀 정보 읽기 | 거부 | 거부 |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.webp">
    <img src="assets/readme/console-approval-light.webp" width="830" alt="콘솔 스크린샷. AI가 한 폴더에서 PowerShell 명령을 실행하는 승인을 요청하고 있습니다. 카드에는 명령, 프로그램, 모델이 제시한 이유, DeskUse가 묻는 이유, 요청이 거부될 때까지의 카운트다운, 그리고 Allow once, Deny, Allow similar for 10 min 버튼이 표시되어 있습니다.">
  </picture>
  <br><sub>콘솔에서 승인을 기다리는 고위험 명령입니다. 이 화면은 <code>--strict-approvals</code>를 지정했을 때만 나타납니다. 실제 페이지, 시연용 데이터: 명령, 폴더, 이유는 예시 값입니다.</sub>
</p>

**설치하기 전에 알아 둘 한계**

- **승인 프롬프트는 기본적으로 꺼져 있습니다.** `--strict-approvals`를 지정하면 고위험 작업 전에 Windows 대화 상자로 묻고, 서버를 단독으로 실행할 때는 콘솔에서도 묻습니다.
- **엄격 승인 모드는 파일 쓰기와 일반 셸 명령에는 적용되지 않습니다.** 스크립트를 작성한 뒤 실행해도 그 내용에 대해서는 묻지 않습니다. 예외는 AI 클라이언트가 어떤 프로그램을 시작할지 정하는 파일입니다.
- **"거부"는 패턴 필터이지 샌드박스가 아닙니다.** 경로는 적힌 그대로 읽습니다. `Remove-Item C:\projects\build -Recurse -Force`는 거부되지만, 같은 명령을 `.\build`로 쓰면 거부되지 않습니다. 시스템 폴더 규칙은 파일 도구에만 적용되며, 일부 규칙은 `cmd /c …`나 `powershell -Command …`의 안쪽을 보지 않습니다.
- **비밀번호 입력란:** 포커스가 있는 입력란으로 보내는 단축키와 붙여 넣기는 검사하지 않습니다.
- **터널 기본값은 `auto`입니다.** stdio가 아니라 단독으로 실행하면(더블클릭으로 실행해도 마찬가지입니다) 프로그램이 OAuth로 보호되는 이 PC의 엔드포인트를 인터넷에 공개할 수 있습니다. `--tunnel none`을 지정하면 로컬에만 머뭅니다.
- **원격 제어 소프트웨어:** `control_guard.count_remote_input`을 켜지 않으면, 이런 소프트웨어가 보내는 입력은 AI를 일시 중지하지 않습니다.
- **세 가지 언어만 지원합니다.** 위험 키워드와 민감한 창 제목은 영어, 일본어, 중국어 간체로만 들어 있고, 국가 신분증 번호는 두 가지 형식(일본 마이넘버, 중국 본토 주민 신분증 번호)만 치환합니다. 다른 언어의 Windows에서는 대부분의 버튼이 어떤 위험 키워드에도 해당하지 않으므로, 엄격 승인 모드에서도 클릭하기 전에 묻지 않습니다.
- **화면에 보이는 모든 것은 이미지로 AI 클라이언트에 전송됩니다.** 비밀번호 관리자 창은 검게 가려지지만, 이미지에서 개인 정보를 찾아내는 기능은 없습니다.
- **Chrome 확장 프로그램은 사용자의 권한으로 동작합니다.** 설치하면 원격 클라이언트를 포함해 연결된 모든 AI 클라이언트가 DeskUse 탭에서 Chrome 프로필이 로그인된 사이트를 사용할 수 있습니다. 기본적으로 그곳에서 "Pay"나 "Send"를 클릭해도 데스크톱과 마찬가지로 묻지 않고 실행됩니다. [거부하는 항목][docs-chrome-ext].
- **프롬프트 인젝션.** 화면, 웹 페이지, 파일에 있는 텍스트가 모델에 지시를 내리려 할 수 있습니다. 서버는 화면과 웹의 텍스트를 클라이언트에 신뢰할 수 없는 콘텐츠로 표시하지만, 파일 내용과 셸 출력은 표시하지 않습니다. 이는 완화책일 뿐 보장이 아닙니다.

**화면에 보이는 것:** AI가 데스크톱에서 작업하는 동안 DeskUse는 AI의 포인터, 대상 테두리, 화면 가장자리의 빛, 상태 표시를 그립니다. 백그라운드에서 작업할 때는 상태 표시만 나타납니다. 클릭을 받는 것은 상태 표시의 버튼뿐입니다. AI의 스크린샷에는 이 오버레이가 들어가지 않습니다. 셸, 파일, 문서, 브라우저 작업은 표시되지 않습니다.

**직접 제어:** AI가 클릭, 입력, 스크롤, 드래그하는 동안 마우스나 키보드를 사용하면 AI가 일시 중지됩니다. 사용자의 입력이 10초 동안 없으면(상태 표시에서 카운트다운) 제어권이 AI에게 돌아갑니다(`config.json`의 `control_guard.resume_after_idle_sec`, 0이면 꺼짐). 그 뒤 30초 안에 다시 끼어들면, AI는 사용자가 Resume을 누를 때까지 기다립니다. 백그라운드에서 하는 작업은 일시 중지되지 않으므로, 멈추려면 정지하세요.

**정지:** **Ctrl+Alt+F12**를 누르거나, 콘솔의 Stop 또는 트레이의 Emergency stop을 사용하세요. 이 데스크톱에서 DeskUse를 사용하는 모든 앱의 AI가 멈추며, 콘솔, 트레이 또는 상태 표시에서 Resume을 누를 때까지 멈춰 있습니다. AI가 계속하려 하면 상태 표시가 다시 나타납니다. 다른 프로그램이 이 단축키를 차지하고 있으면 AI가 작업하는 동안과 그 후 1분 동안에만 단축키가 동작합니다.

**보기 전용:** 트레이 메뉴나 콘솔에서 "Look, but do not touch"를 켜면(`config.json`의 `control_guard.look_only`) AI는 화면을 보고 파일, 문서, 웹 페이지를 읽을 수 있지만 아무것도 바꾸지 않습니다. 입력, 창 변경, 프로그램 실행, 명령 실행, 파일 쓰기, 브라우저 조작은 모두 거부됩니다.

이 도구에 의존하기 전에 읽어 보세요: [보안 모델][docs-security] · [알려진 제한 사항][docs-limits] · [SECURITY.md](SECURITY.md) · [위협 모델][docs-threat] · [제어권 유지][docs-control] · [PC 밖으로 나가는 데이터][docs-privacy] · [엄격 승인 모드][docs-strict]

## 동작 방식

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="다이어그램. AI 클라이언트가 stdio 또는 OAuth를 사용하는 HTTPS로 DeskUse에 연결합니다. 도구 호출은 안전 검사와 정책을 거친 뒤 데스크톱 또는 셸, 파일, 문서, 브라우저로 전달됩니다. 결과는 클라이언트로 돌아갑니다. 콘솔, 트레이, 정지 단축키는 사람 쪽에 있습니다.">
  </picture>
</p>

1. **AI 클라이언트가 `deskuse`를 호출합니다.** stdio로, 또는 OAuth 토큰을 사용해 HTTPS로 호출합니다.
2. **서버는 먼저 확인합니다.** 긴급 정지, 사용자의 최근 입력, 대상 창, 요소, 정책을 확인합니다.
3. **컨트롤을 찾을 때는** 먼저 UI Automation에 그 글자를 묻고, 다음으로 Windows OCR로 화면 픽셀에서 찾습니다. **화면을 볼 때는** 화면을 캡처하고, 민감한 창을 검게 가리고, 컨트롤을 읽고, 필요하면 OCR 텍스트를 추가한 뒤 각 요소에 번호를 붙입니다.
4. **클릭할 때는** UI Automation 동작을 시도하고, 다음으로 컨트롤에 메시지를 보내고, 마지막으로 실제 마우스를 사용합니다. **입력할 때는** 필드를 클릭하고 키보드로 치듯 한 글자씩 보냅니다. 백그라운드에서는 마우스도 키보드도 쓰지 않습니다.
5. **화면이 멈추면 보고합니다.** 결과, 무엇을 눌렀는지, 무엇이 바뀌었는지, 그리고 새 스크린샷을 돌려줍니다. 더 보기: [동작 방식][docs-how].

측정에 사용한 PC에서 작은 창을 관측하는 데는 50~55 ms(2.1.1에서는 460~485 ms), Chrome의 페이지를 관측하는 데는 약 100 ms(2.1.1에서는 285~320 ms)가 걸렸습니다. 작업 후의 이미지는 화면이 멈춘 상태에서 28~45 ms(2.1.1에서는 93~102 ms)가 걸렸습니다.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.webp">
    <img src="assets/readme/console-light.webp" width="830" alt="AI가 작업하는 동안의 콘솔 스크린샷. 데스크톱 화면에 AI의 포인터와 호박색 빛, 클릭하고 있는 메뉴 항목을 둘러싼 테두리가 보입니다. 그 옆에는 최근 작업의 타임라인과 각 작업에 걸린 시간이 있습니다. 위쪽 표시줄은 지금 무엇을 하는지 알려 주고 Pause와 Stop 버튼이 있습니다.">
  </picture>
  <br><sub><code>http://127.0.0.1:18765/ui</code>의 콘솔입니다. 서버를 stdio가 아니라 단독으로 실행할 때 표시됩니다. 실제 페이지, 시연용 데이터: 앱, 로그 항목, 소요 시간은 예시 값이며 측정값이 아닙니다.</sub>
</p>

## 다른 프로젝트와 비교

마지막 확인: 2026-12-03. DeskUse 열은 소스 코드를, 다른 열은 해당 프로젝트의 README를 근거로 합니다. "찾지 못함"은 README에서 그 기능을 보지 못했다는 뜻이지, 기능이 없다는 뜻은 아닙니다. [모든 항목과 더 많은 프로젝트, 출처 보기][docs-compare].

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| 설치할 런타임 | 없음: 네이티브 `.exe`. 내장 터널은 함께 들어 있는 두 번째 `.exe` 사용 | Python 3.14+, `uv` |
| 내장 공개 HTTPS 주소 | 예, 함께 들어 있는 Tailscale Funnel 사이드카를 통해 제공. Tailscale 계정 필요 | 찾지 못함 |
| 위험한 작업 전 확인 | **기본값은 꺼짐**. `--strict-approvals`로 고위험 작업 목록에 대한 프롬프트를 켬 | AI가 제어하는 구간마다 시작 전 동의 카운트다운. 응답하지 않으면 제어 시작 |
| 텔레메트리 | 소스에서 자체 텔레메트리를 찾지 못함(2026-12-03). 함께 들어 있는 Tailscale 헬퍼는 Tailscale 클라이언트 로그를 업로드 | 익명 사용 데이터, 기본 켜짐, 옵트아웃 |
| 이력 | 신규 프로젝트, 첫 릴리스는 2026-12-07 | 2025-06 이후 릴리스 21회. Claude의 커넥터 디렉터리에 등록됨 |

다른 프로젝트가 더 나은 점도 있습니다. Windows-MCP는 사용자층이 훨씬 넓은, 자리를 잡은 Windows 서버이므로 검증된 선택지를 원하고 Python을 쓸 수 있다면 여기서 시작하세요. [Desktop Commander][c-dc]는 기존 Excel, Word 파일을 편집할 수 있습니다. [clawdcursor][c-clawdcursor]와 [agent-desktop][c-agent-desktop]은 macOS와 Linux에서도 동작합니다. 이 네 프로젝트는 모두 패키지 관리자, 레지스트리, 디렉터리 중 하나를 통해 설치합니다. [Claude Desktop과 ChatGPT 데스크톱 앱에 내장된][docs-builtin] Computer Use는 제조사가 직접 제공하며 설정이 필요 없습니다.

## 자주 묻는 질문

**Gemini가 내 Windows PC를 제어할 수 있습니까?**
네, 원격 모드를 사용합니다. PC에 OAuth 2.1과 페어링 코드로 보호되는 `*.ts.net/mcp` 주소가 생기며, 이를 Gemini 웹의 **Settings → Connectors → + Custom**에 추가합니다(이후 웹과 모바일에서 모두 사용 가능). Google 도움말에는 미국 / 만 18세 이상 / 개인 계정 / History 켜짐 / 영어로 안내되어 있지만, 2026년 12월 기준으로 미국 밖의 일부 개인 계정에도 커스텀 커넥터 화면이 보이므로 본인의 Gemini 설정 메뉴를 확인하세요. Gemini 앱 자체를 거치는 전체 흐름은 아직 처음부터 끝까지 테스트하지 않았습니다.

**AI가 하는 일을 지켜보면서 그동안 PC를 쓸 수 있습니까?**
네. AI의 포인터와 상태 표시가 데스크톱에서 하는 일을 보여 줍니다. [백그라운드에서][docs-background] 작업하도록 요청하면 AI는 사용자의 창 뒤에 있는 창을 사용하고, 마우스와 키보드는 그대로 사용자가 씁니다. 그렇지 않으면 마우스와 키보드를 AI와 함께 씁니다. AI가 작업하는 동안 입력하면 AI가 일시 중지되고, 두 작업 사이에 입력하면 다음 작업은 1.5초 동안 입력이 없을 때까지 기다리며 약 4초가 지나면 실패합니다. [제어권 유지][docs-control].

**AI는 클릭할 때마다 먼저 스크린샷이 필요합니까?**
아니요. 컨트롤 이름을 지정할 수 있으며, 작업 후 새 스크린샷을 받습니다. 이름이 없는 아이콘은 여전히 스크린샷이 먼저 필요합니다.

**텔레메트리를 보냅니까? PC 밖으로 무엇이 나갑니까?**
DeskUse에는 자체 텔레메트리, 크래시 보고, 업데이트 확인 기능이 없습니다(소스 감사, 2026-12-03). 함께 들어 있는 Tailscale 헬퍼는 `--stdio`나 `--tunnel none` 없이 시작하면 실행될 수 있으며, Tailscale 자체의 클라이언트 로그를 업로드합니다. AI가 관측하는 모든 내용은 연결한 AI 클라이언트로 전송됩니다. [PC 밖으로 나가는 데이터][docs-privacy].

더 보기: [FAQ][docs-faq] · [문제 해결][docs-troubleshooting]

## 소스에서 빌드

Windows 11, Rust 1.89 이상(stable, MSVC 타깃), Microsoft C++ Build Tools가 필요합니다. Go는 Tailscale 헬퍼를 빌드할 때만 필요합니다.

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

빌드 결과물은 `target\release\deskuse.exe`이며, 이 파일이 있는 폴더에서 [빠른 시작](#빠른-시작)의 2단계부터 계속하세요. `scripts\build-release.ps1`은 릴리스와 같은 형태의 zip을 만들지만, 라이선스 파일은 릴리스 워크플로에서만 추가되므로 들어 있지 않습니다. 자세한 내용은 [소스에서 빌드][docs-build]와 [CONTRIBUTING.md](CONTRIBUTING.md)를 참고하세요.

## 알려진 한계

전체 목록은 [알려진 제한 사항][docs-limits]과 [SECURITY.md](SECURITY.md#known-limitations)에 있습니다. 가장 중요한 한계는 다음과 같습니다.

- **아직 없는 것:** 설치 프로그램, winget·Scoop·MCP Registry 등록([파일은 준비됨](packaging/README.md), 제출한 것은 없음), Chrome 웹 스토어의 확장 프로그램 등록, 확인된 최소 지원 Windows 버전, 두 대 이상의 PC에서 측정한 성능 수치.
- **원격 접속:** OAuth 스코프를 적용하지 않으므로 페어링된 클라이언트는 모든 작업을 사용할 수 있습니다. 토큰은 암호화되지 않은 채 저장되며, 페어링된 클라이언트를 나열하거나 해제하는 화면이 없습니다.
- **격리:** 완성된 모드는 `host`뿐이며, 셸과 파일 작업은 항상 호스트에서 실행됩니다. 실제 경계가 필요하다면 [VM에서 실행하거나][docs-vm] 별도의 Windows 계정을 사용하세요.

변경 이력은 [CHANGELOG.md](CHANGELOG.md)에 있습니다.

## 기여, 보안, 지원

- **기여하기:** [CONTRIBUTING.md](CONTRIBUTING.md)와 [행동 강령](CODE_OF_CONDUCT.md)을 읽어 주세요. 클라이언트 호환성 보고와 UI 번역이 가장 도움이 됩니다.
- **취약점 신고:** 공개 이슈가 아니라 [SECURITY.md](SECURITY.md)에 설명된 방법으로 비공개로 신고해 주세요.
- **도움 받기:** [SUPPORT.md](SUPPORT.md), [문서][docs], [Discussions][discussions]를 이용하세요.

## 커뮤니티

<a href="https://linux.do"><img src="https://linux.do/logo-128.svg" alt="LINUX DO" height="24" align="absmiddle"></a> 이 프로젝트는 [LINUX DO](https://linux.do) 커뮤니티를 인정하고 지지합니다.

## 라이선스 및 고지

[MIT 라이선스](LICENSE)로 배포됩니다. 서드파티 구성 요소는 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)에 나와 있으며, 함께 들어 있는 헬퍼에는 Tailscale의 `tsnet` 라이브러리가 포함되어 있습니다. 번호 표시는 Set-of-Mark 프롬프팅 기법을 따릅니다.

**DeskUse는 독립 오픈 소스 프로젝트입니다. Google과 제휴 관계가 없으며 Google의 보증이나 후원을 받지 않습니다.** Gemini는 Google LLC의 상표입니다. Windows는 Microsoft의 상표입니다. 그 밖의 모든 제품명은 각 소유자의 상표이며, 여기서는 호환성을 설명하기 위해서만 사용합니다.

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

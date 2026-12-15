<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Gemini, Claude, ChatGPT 또는 모든 MCP 클라이언트로 Windows PC 제어 — 웹, 모바일, 로컬 지원.</b><br>
  Google 공식 Gemini Computer Use는 Mac 전용입니다. DeskUse는 Python이나 Node.js가 필요 없는 네이티브 Rust <code>.exe</code> 하나로 Gemini(웹·모바일), claude.ai, ChatGPT, Claude Code, Cursor, Codex에서 Windows를 안전하게 제어합니다.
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
  <img src="assets/readme/demo.gif" width="830" alt="Windows 11 실제 녹화: DeskUse의 OAuth 2.1 PKCE 페어링, UIA Set-of-Mark 관찰, 텍스트 입력 및 커서리스 저장, 고위험 Delete File 클릭을 차단하는 Windows 기본 승인 대화상자, 비상 정지.">
  <br><sub><b>Windows 11 실제 녹화:</b> OAuth 2.1 PKCE 페어링 &rarr; UIA + Set-of-Mark <code>observe</code> &rarr; 입력 및 커서리스 UIA <code>click</code> 저장 &rarr; 네이티브 승인 대화상자로 <code>Delete File</code> 차단 &rarr; 비상 정지.</sub>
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

DeskUse는 **Computer Use(AI가 PC를 직접 조작하는 것)를 위한 오픈 소스 Windows MCP 서버**입니다. AI 클라이언트는 MCP(AI 앱이 도구를 호출할 때 쓰는 프로토콜)를 통해 모든 버튼과 입력란에 번호가 표시된 스크린샷으로 화면을 보고, 클릭하고 텍스트를 입력하고, 셸 명령을 실행하고, 파일을 다루고, Excel, Word, PDF 문서를 읽습니다. Python이나 Node.js를 설치할 필요가 없는 네이티브 프로그램입니다.

같은 PC에서 실행되는 코딩 에이전트(Claude Code, Cursor, Codex 등)는 stdio로 서버를 시작합니다. 계정도, 터널도, 열린 포트도 필요 없습니다. 호스팅형 앱(Gemini 앱, claude.ai 등)은 OAuth 2.1을 사용하는 HTTPS로 서버에 접속합니다. 콘솔(Console), 트레이, 대화 상자와 [문서][docs]는 영어, 중국어 간체, 일본어로, Chrome 확장 프로그램은 이 README의 여덟 개 언어로 제공되며, 모델이 읽는 내용은 영어로만 제공됩니다.

## 빠른 시작

> [!IMPORTANT]
> 승인 프롬프트는 **기본적으로 꺼져 있습니다**. AI는 묻지 않고 사용자의 Windows 계정 권한으로 실제 PC에서 동작합니다. 먼저 [안전](#안전)을 읽고, 실험해도 괜찮은 PC나 VM에서 사용하세요.

아래는 같은 PC의 Claude Code를 기준으로 한 절차입니다. 터널도 계정도 필요 없습니다. Windows 11에서 개발했으며, Windows 10에서는 테스트하지 않았습니다.

**1. 내려받아 압축을 풉니다.** [Releases 페이지][releases]에서 Windows용 zip을 내려받아 [체크섬을 확인][docs-verify]한 뒤, `C:\Tools\deskuse` 같은 폴더에 압축을 풉니다. Releases 페이지가 비어 있다면 첫 릴리스가 아직 나오지 않은 것이니, 대신 [소스에서 빌드](#소스에서-빌드)하세요.

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> 바이너리는 아직 코드 서명되지 않았으므로, 처음 실행할 때 Windows SmartScreen이 경고를 표시합니다. [어떤 화면이 나오는지][docs-smartscreen] 확인하세요.

**2. PC를 점검합니다.** `doctor`는 JSON 보고서를 출력할 뿐 아무것도 바꾸지 않습니다. `winrt_ocr_available`이 `true`여야 합니다.

```powershell
cd C:\Tools\deskuse
.\deskuse.exe doctor
```

**3. Claude Code에 추가합니다.** 명령 프롬프트(`cmd`)에 아래 네 줄을 모두 그대로 붙여 넣습니다. 다른 폴더를 사용했다면 경로를 그 폴더로 바꾸세요.

```cmd
claude mcp add --transport stdio ^
 --scope user deskuse -- ^
 "C:\Tools\deskuse\deskuse.exe" ^
 serve --stdio
```

명령 프롬프트를 쓰는 이유는 `^`로 줄을 이을 수 있는 곳이 명령 프롬프트뿐이고, `--`가 바뀌지 않고 그대로 전달되기 때문입니다. `--` 뒤의 모든 내용이 Claude Code가 실행하는 명령입니다.

**4. 확인합니다.** `claude mcp get deskuse`에 인수 `serve --stdio`가 표시되어야 하며, Claude Code에서 `/mcp`를 실행하면 `deskuse`가 연결된 상태로 나와야 합니다(Claude Code 문서를 근거로 한 예상이며, 아직 이 실행을 기록한 사람은 없습니다).

**5. 안전한 첫 작업을 맡겨 봅니다.** `List my open windows and describe the screen. Do not click anything.`라고 요청합니다. 그다음 간단한 작업을 시켜 봅니다: `Open Notepad and type "Hello from my AI client".`

**Ctrl+Alt+F12**를 누르면 모든 동작이 멈춥니다. 이렇게(stdio로) 시작하면 서버는 네트워크 포트를 열지 않고 터널도 시작하지 않으며, 콘솔도 없습니다. 따라서 승인 프롬프트가 없고, 정지한 뒤에는 클라이언트에서 서버를 다시 시작해야 합니다. [stdio 모드의 제한][docs-stdio-limits] · [전체 과정][docs-quickstart]

**호스팅형 앱에서 연결하려면**(Gemini 앱, claude.ai, ChatGPT 데스크톱 앱) 서버를 단독으로 실행합니다. 함께 들어 있는 헬퍼가 PC에 공개 `*.ts.net` 주소를 부여하고(Tailscale 계정 필요), 새 클라이언트는 PC에만 표시되는 6자리 페어링 코드로 하나씩 승인합니다. 먼저 [원격 접속][docs-remote] 문서를 읽고, Gemini 앱이라면 [현재 사용할 수 있는 사용자][docs-gemini-who]도 확인하세요.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="동의 페이지 스크린샷. 제목은 Let this client control this PC?입니다. 왼쪽에는 요청한 쪽(클라이언트 이름에 미확인 표시가 붙어 있음)과 클라이언트가 돌아갈 주소, 허용하는 내용(화면 보기, 마우스와 키보드 사용, 셸 명령 실행과 파일 변경), 그리고 이 PC가 엄격 승인 모드로 실행 중이 아니면 승인 프롬프트가 꺼져 있다는 경고가 있습니다. 오른쪽에는 페어링 코드 입력란, 이 연결을 직접 시작한 경우에만 계속하라는 경고, Allow connection 버튼과 Deny 버튼이 있습니다.">
  </picture>
  <br><sub>원격 클라이언트가 사용자의 브라우저에 여는 동의 페이지입니다. 실제 페이지, 시연용 데이터: 클라이언트 이름과 주소는 예시 값입니다.</sub>
</p>

## AI 클라이언트 연결

모든 행은 **문서와 코드에서 도출한 내용이며, 테스트하지 않았습니다**. 벤더 문서(2026-12-03 확인)와 서버 소스 코드를 바탕으로 작성했으며, 처음부터 끝까지 실행한 기록은 없습니다. [직접 해 본 결과를 알려 주세요][docs-report].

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

로컬 클라이언트는 대부분 MCP 설정 파일에 아래 블록을 넣으면 됩니다. [예외와 Windows 경로 작성 규칙][docs-clients]을 참고하세요.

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
| **보기** | 요소마다 번호가 붙은 스크린샷, 창 목록 | UI Automation(Windows 접근성 API)이 맨 앞 창 또는 대상 창을 읽으며, 요소는 최대 120개입니다. 앱이 노출하는 요소가 적으면 Windows OCR이 오프라인으로 텍스트 줄을 추가하며, 인식 언어는 설치된 언어입니다. 데스크톱이 잠금 해제되어 있어야 합니다. |
| **조작** | 클릭, 입력, 단축키, 스크롤, 드래그, 창 제어, 클립보드, 앱 실행 | 먼저 UI Automation을 시도하므로 많은 작업이 마우스 포인터를 움직이지 않습니다. |
| **셸** | PowerShell, `pwsh`, `cmd` 세션 | 사용자의 Windows 계정 권한으로 실행됩니다. |
| **파일** | 목록 보기, 읽기, 쓰기, 편집, 검색 | 파일 도구는 `C:\Windows`, `C:\Program Files`와 그 밖의 시스템 폴더 네 곳 아래에 쓰는 것을 거부합니다. 셸 명령에는 이 규칙이 적용되지 않습니다. |
| **문서** | Excel, Word, PDF 텍스트, CSV 읽기, `.xlsx`, `.docx` 쓰기 | Office가 없어도 됩니다. 쓰기는 같은 이름의 기존 파일을 묻지 않고 덮어씁니다. 기존 파일을 열어 고치는 편집은 하지 않으며, 스캔한 PDF도 읽지 않습니다. |
| **브라우저** | Chrome에서 탭 목록 보기, 주소 열기, 페이지 텍스트 읽기 | 디버깅 포트를 지정해 직접 시작한 Chrome에서만 동작합니다. Chrome 136 이상은 별도 프로필에서만 이 포트를 열므로, 평소 쓰는 Chrome에서는 쓸 수 없습니다(그 용도는 다음 행 참고). 테스트하지 않았습니다. [안내][docs-chrome]. |
| **내 Chrome** | 평소 쓰는, 로그인된 Chrome에서 백그라운드로 열기, 읽기, 클릭, 입력, 양식 작성, 스크린샷 | DeskUse 확장 프로그램(2.1.0 이상)이 필요합니다. 기본적으로 꺼져 있으며, `deskuse.exe chrome-install`을 실행한 뒤 Chrome에서 확장 프로그램을 로드해야 켜집니다(개발자 모드 → "압축해제된 확장 프로그램을 로드합니다"). "DeskUse" 탭 그룹의 탭에서만 동작하며, 은행·결제·암호화폐 거래소 사이트와 비밀번호 입력란은 거부하고, JavaScript 실행은 직접 켜기 전까지 꺼져 있습니다. Chrome 158이 설치된 PC 한 대에서 테스트했습니다. [안내][docs-chrome-ext]. |

기본적으로 클라이언트에는 도구 하나, `deskuse`만 보이므로, 한 번 허용하면 셸 명령을 포함한 모든 작업이 허용됩니다. `--full-tools`를 지정하면 서버는 도구 35개, 즉 `deskuse`와 세분화된 도구 34개를 노출합니다([레퍼런스][docs-tools]). 여러 단계를 묶은 `batch`는 기본적으로 마지막에 스크린샷과 맨 앞 창의 제목을 돌려줍니다. 화면을 건드리는 단계가 하나도 없어도 마찬가지입니다.

## 안전

마우스를 움직이는 도구라면 스스로 하는 일을 정확히 밝혀야 합니다. 기본 동작은 다음과 같습니다([전체 표][docs-defaults]).

| AI가 하는 일 | 기본값 | `--strict-approvals` 사용 시 |
|---|---|---|
| 화면 보기, 파일 읽기, 일반 창에서 클릭과 입력 | 실행 | 실행 |
| 파일 도구로 파일 만들기, 덮어쓰기, 편집. 고위험 패턴에 해당하지 않는 셸 명령 실행(스크립트 실행, `Copy-Item`, `Invoke-WebRequest`, `git push`) | 실행 | **실행: 묻지 않음** |
| "Pay", "Delete", "Send" 클릭, 터미널에 입력, 창 닫기, `Remove-Item`이나 `taskkill` 실행, 허용 목록에 없는 앱 시작 | **묻지 않고 실행** | 먼저 확인 요청. 60초 안에 응답이 없으면 거부 |
| 비밀번호 관리자 창이나 Windows 로그인 프롬프트에 대한 조작. 비밀번호 입력란 클릭, 또는 호출이 대상으로 지정했거나 키보드 포커스를 가진 비밀번호 입력란에 입력. 파괴적 패턴에 해당하는 텍스트 실행(드라이브 포맷, `diskpart`, 섀도 복사본 삭제). 파일 도구로 `C:\Windows` 아래에 쓰기. 서버 자체의 비밀 정보 읽기 | 거부 | 거부 |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.png">
    <img src="assets/readme/console-approval-light.png" width="830" alt="작업이 승인을 기다리는 동안의 콘솔 스크린샷. 제어 상태는 Control status: AI in control이며 Pause AI 버튼과 Emergency stop 버튼이 있습니다. 그 아래 Waiting for your approval 카드에는 작업(창 닫기), 도구, 프로그램, 규칙, 창, 모델이 제시한 이유, 작업이 거부될 때까지의 카운트다운, 그리고 Allow once, Allow similar for 10 min, Deny 버튼이 있습니다. 이어서 상태 카드 세 개 Reachable from, AI client, Approval prompts: On이 있습니다.">
  </picture>
  <br><sub>콘솔에서 승인을 기다리는 고위험 작업입니다. 이 화면은 <code>--strict-approvals</code>를 지정했을 때만 나타납니다. 실제 페이지, 시연용 데이터: 요청, 클라이언트, 창은 예시 값입니다.</sub>
</p>

**설치하기 전에 알아 둘 한계**

- **승인 프롬프트는 기본적으로 꺼져 있습니다.** 켜려면 `--strict-approvals`를 지정하고 서버를 단독으로 실행해야 합니다. stdio에서는 질문을 표시할 곳이 없으므로 고위험 작업은 60초 뒤 거부됩니다.
- **엄격 승인 모드는 파일 쓰기와 일반 셸 명령에는 적용되지 않습니다.** 스크립트를 작성한 뒤 실행해도 그 내용에 대해서는 묻지 않습니다.
- **"거부"는 패턴 필터이지 샌드박스가 아닙니다.** 경로는 적힌 그대로 읽습니다. `Remove-Item C:\projects\build -Recurse -Force`는 거부되지만, 같은 명령을 `.\build`로 쓰면 거부되지 않습니다. 시스템 폴더 규칙은 파일 도구에만 적용되며, 일부 규칙은 `cmd /c …`나 `powershell -Command …`의 안쪽을 보지 않습니다.
- **비밀번호 입력란:** 포커스가 있는 입력란으로 보내는 단축키와 붙여 넣기는 검사하지 않습니다.
- **터널 기본값은 `auto`입니다.** stdio가 아니라 단독으로 실행하면(더블클릭으로 실행해도 마찬가지입니다) 프로그램이 OAuth로 보호되는 이 PC의 엔드포인트를 인터넷에 공개할 수 있습니다. `--tunnel none`을 지정하면 로컬에만 머뭅니다.
- **세 가지 언어만 지원합니다.** 위험 키워드와 민감한 창 제목은 영어, 일본어, 중국어 간체로만 들어 있고, 국가 신분증 번호 치환은 두 가지 형식(일본 마이넘버, 중국 본토 주민 신분증 번호)만 다룹니다. 다른 언어의 Windows에서는 그 언어로 된 버튼 레이블 대부분이 어떤 위험 키워드에도 해당하지 않으므로, 엄격 승인 모드에서도 그런 버튼을 클릭하기 전에 묻지 않습니다.
- **화면에 보이는 모든 것은 이미지로 AI 클라이언트에 전송됩니다.** 비밀번호 관리자 창은 검게 가려지지만, 이미지에서 개인 정보를 찾아내는 기능은 없습니다.
- **Chrome 확장 프로그램은 사용자의 권한으로 동작합니다.** 설치하면 원격 클라이언트를 포함해 연결된 모든 AI 클라이언트가 DeskUse 탭에서 Chrome 프로필이 로그인된 사이트를 사용할 수 있습니다. 기본적으로 그곳에서 "Pay"나 "Send"를 클릭해도 데스크톱과 마찬가지로 묻지 않고 실행됩니다. [거부하는 항목][docs-chrome-ext].
- **프롬프트 인젝션.** 화면, 웹 페이지, 파일에 있는 텍스트가 모델에 지시를 내리려 할 수 있습니다. 서버는 화면과 웹의 텍스트를 클라이언트에 신뢰할 수 없는 콘텐츠로 표시하지만, 파일 내용과 셸 출력은 표시하지 않습니다. 이는 완화책일 뿐 보장이 아닙니다.

**정지:** **Ctrl+Alt+F12**를 누르거나 콘솔 또는 트레이에서 Emergency stop을 사용하세요. 그곳에서 재개할 때까지 모든 동작이 멈춥니다(stdio에서는 클라이언트에서 서버를 다시 시작합니다). 다른 프로그램이 이 단축키를 차지하고 있으면 버튼만 동작합니다. **직접 제어:** AI가 입력을 보내는 동안 마우스나 키보드를 사용하면 재개할 때까지 AI가 일시 중지됩니다.

이 도구에 의존하기 전에 읽어 보세요: [보안 모델][docs-security] · [알려진 제한 사항][docs-limits] · [SECURITY.md](SECURITY.md) · [위협 모델][docs-threat] · [제어권 유지][docs-control] · [PC 밖으로 나가는 데이터][docs-privacy] · [엄격 승인 모드][docs-strict]

## 동작 방식

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="다이어그램. AI 클라이언트가 stdio 또는 OAuth를 사용하는 HTTPS로 DeskUse에 연결합니다. 내부에서 도구 호출은 안전 검사와 정책을 거친 뒤 데스크톱(관측과 조작) 또는 셸, 파일, 문서, 브라우저로 전달됩니다. 결과는 클라이언트로 돌아갑니다. 콘솔, 트레이, 정지 단축키는 사람 쪽에 있습니다.">
  </picture>
</p>

1. **AI 클라이언트가 `deskuse`를 호출합니다.** stdio로, 또는 OAuth 토큰을 사용해 HTTPS로 호출합니다.
2. **서버는 먼저 확인합니다.** 긴급 정지, 사용자의 최근 입력, 대상 창, 요소, 정책을 확인합니다.
3. **화면을 볼 때는** 화면을 캡처하고, 민감한 창을 검게 가리고, UI Automation 트리를 읽고, 필요하면 OCR 텍스트를 추가한 뒤 각 요소에 번호를 붙입니다.
4. **조작할 때는** UI Automation 동작을 시도하고, 다음으로 컨트롤에 메시지를 보내고, 마지막으로 실제 마우스와 키보드 입력을 사용합니다.
5. **결과를 보고합니다.** 새 스크린샷과 함께 결과를 돌려줍니다. 더 보기: [동작 방식][docs-how].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.png">
    <img src="assets/readme/console-light.png" width="830" alt="콘솔 스크린샷. 제어 상태는 Control status: Ready이며 Pause AI 버튼, Emergency stop 버튼과 단축키 Ctrl+Alt+F12가 표시됩니다. 상태 카드 세 개: Reachable from: The internet, AI client: Active, 그리고 고위험 작업이 묻지 않고 실행된다는 안내가 붙은 Approval prompts: Off. 그 아래에는 예시 MCP 주소, 페어링 코드와 Remote app, Gemini app, Agent on this PC 탭이 있는 Connect an AI client, 시연용 예시 이미지를 보여 주는 Latest observation, 도구 호출과 그 결과를 나열한 Activity가 있습니다.">
  </picture>
  <br><sub><code>http://127.0.0.1:18765/ui</code>의 콘솔입니다. 서버를 stdio가 아니라 단독으로 실행할 때 표시됩니다. 실제 페이지, 시연용 데이터: 주소, 페어링 코드, 관측 이미지, 모든 로그 항목과 소요 시간은 예시 값이며 측정값이 아닙니다.</sub>
</p>

## 다른 프로젝트와 비교

마지막 확인: 2026-12-03. DeskUse 열은 소스 코드를, 다른 열은 해당 프로젝트의 README를 근거로 합니다. "찾지 못함"은 README에서 그 기능을 보지 못했다는 뜻이지, 기능이 없다는 뜻은 아닙니다. [모든 항목과 더 많은 프로젝트, 출처 보기][docs-compare].

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| 설치할 런타임 | 없음: 네이티브 `.exe`. 내장 터널은 함께 들어 있는 두 번째 `.exe` 사용 | Python 3.14+, `uv` |
| 내장 공개 HTTPS 주소 | 예, 함께 들어 있는 Tailscale Funnel 사이드카를 통해 제공. Tailscale 계정 필요 | 찾지 못함 |
| 위험한 작업 전 확인 | **기본값은 꺼짐**. `--strict-approvals`로 고위험 작업 목록에 대한 프롬프트를 켬(HTTP 모드 전용) | AI가 제어하는 구간마다 시작 전 동의 카운트다운. 응답하지 않으면 제어 시작 |
| 텔레메트리 | 소스에서 자체 텔레메트리를 찾지 못함(2026-12-03). 함께 들어 있는 Tailscale 헬퍼는 실행될 때마다 Tailscale 클라이언트 로그를 업로드 | 익명 사용 데이터, 기본 켜짐, 옵트아웃 |
| 이력 | 신규 프로젝트, 릴리스 이력 없음 | 2025-06 이후 릴리스 21회. Claude의 커넥터 디렉터리에 등록됨 |

다른 프로젝트가 더 나은 점도 있습니다. Windows-MCP는 사용자층이 훨씬 넓은, 자리를 잡은 Windows 서버이므로 검증된 선택지를 원하고 Python을 쓸 수 있다면 여기서 시작하세요. [Desktop Commander][c-dc]는 기존 Excel, Word 파일을 편집할 수 있습니다. [clawdcursor][c-clawdcursor]와 [agent-desktop][c-agent-desktop]은 macOS와 Linux에서도 동작합니다. 이 네 프로젝트는 모두 패키지 관리자, 레지스트리, 디렉터리 중 하나를 통해 설치하지만, DeskUse는 서명되지 않은 바이너리를 직접 내려받아야 합니다. [Claude Desktop과 ChatGPT 데스크톱 앱에 내장된][docs-builtin] Computer Use는 제조사가 직접 제공하며 설정이 필요 없습니다.

## 자주 묻는 질문

**Gemini가 내 Windows PC를 제어할 수 있습니까?**
원격 모드가 바로 그 용도로 만들어졌지만, 두 가지 조건이 있습니다. 먼저 Google은 일부 계정에만 Gemini 앱에서 커스텀 앱을 추가하도록 허용합니다. 대상은 미국의 만 18세 이상 사용자로, 개인 Google 계정을 쓰고, 기록(History)이 켜져 있고, Gemini를 영어로 사용해야 합니다. 그리고 이 흐름은 아직 처음부터 끝까지 테스트하지 않았습니다. Gemini 앱에 있는 Google 자체의 "Computer Use"는 Mac 전용입니다.

**텔레메트리를 보냅니까? PC 밖으로 무엇이 나갑니까?**
DeskUse에는 자체 텔레메트리, 크래시 보고, 업데이트 확인 기능이 없습니다(소스 감사, 2026-12-03). 함께 들어 있는 Tailscale 헬퍼는 `--stdio`나 `--tunnel none` 없이 시작하면 언제든 실행될 수 있으며, Tailscale에 연결해 Tailscale 자체의 클라이언트 로그를 업로드합니다. AI가 관측하는 모든 내용은 연결한 AI 클라이언트로 전송됩니다. [PC 밖으로 나가는 데이터][docs-privacy].

**Google 제품입니까?**
아니요. DeskUse는 독립 오픈 소스 프로젝트이며 Google과 제휴 관계가 없습니다.

더 보기: [FAQ][docs-faq] · [문제 해결][docs-troubleshooting]

## 소스에서 빌드

Windows 11, Rust 1.89 이상(stable, MSVC 타깃), Microsoft C++ Build Tools가 필요합니다. Go는 Tailscale 헬퍼를 빌드할 때만 필요합니다.

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

빌드 결과물은 `target\release\deskuse.exe`이며, [빠른 시작](#빠른-시작)에서 `C:\Tools\deskuse`가 나오는 곳마다 그 `target\release` 폴더의 전체 경로를 사용하세요. `scripts\build-release.ps1`은 릴리스와 같은 형태의 zip을 만들지만, 라이선스 파일은 릴리스 워크플로에서만 추가되므로 들어 있지 않습니다. 자세한 내용은 [소스에서 빌드][docs-build]와 [CONTRIBUTING.md](CONTRIBUTING.md)를 참고하세요.

## 알려진 한계

전체 목록은 [알려진 제한 사항][docs-limits]과 [SECURITY.md](SECURITY.md#known-limitations)에 있습니다. 가장 중요한 한계는 다음과 같습니다.

- **아직 없는 것:** 설치 프로그램, winget·Scoop·MCP Registry 등록([파일은 준비됨](packaging/README.md), 제출한 것은 없음), Chrome 웹 스토어의 확장 프로그램 등록, 확인된 최소 지원 Windows 버전, 성능 측정 결과.
- **원격 접속:** OAuth 스코프를 적용하지 않으므로 페어링된 클라이언트는 모든 작업을 사용할 수 있습니다. 토큰은 암호화되지 않은 채 저장되며, 페어링된 클라이언트를 나열하거나 해제하는 화면이 없습니다.
- **격리:** 완성된 모드는 `host`뿐이며, 셸과 파일 작업은 항상 호스트에서 실행됩니다. 실제 경계가 필요하다면 [VM에서 실행하거나][docs-vm] 별도의 Windows 계정을 사용하세요.

변경 이력은 [CHANGELOG.md](CHANGELOG.md)에 있습니다.

## 기여, 보안, 지원

- **기여하기:** [CONTRIBUTING.md](CONTRIBUTING.md)와 [행동 강령](CODE_OF_CONDUCT.md)을 읽어 주세요. 클라이언트 호환성 보고와 UI 번역이 가장 도움이 됩니다.
- **취약점 신고:** 공개 이슈가 아니라 [SECURITY.md](SECURITY.md)에 설명된 방법으로 비공개로 신고해 주세요.
- **도움 받기:** [SUPPORT.md](SUPPORT.md), [문서][docs], [Discussions][discussions]를 이용하세요.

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

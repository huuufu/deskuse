<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Lass Gemini, Claude, ChatGPT oder jeden MCP-Client deinen Windows-PC bedienen – Web, Mobil &amp; Lokal.</b><br>
  Googles offizielles Gemini Computer Use gibt es nur für Mac. DeskUse bringt Windows Computer Use als einzelne native Rust-<code>.exe</code> (ohne Python oder Node.js) zu Gemini (Web &amp; Mobil), claude.ai, ChatGPT, Claude Code, Cursor und Codex.
</p>

<p align="center">
  <b>Status:</b> Kern-Flows für stdio und HTTP/OAuth am 2026-12-07 unter Windows 11 End-to-End verifiziert; Client-Snippets basieren auf Herstellerdoku. Binärdateien sind noch nicht codesigniert.<br>
  Ein unabhängiges Open-Source-Projekt, das in keiner Verbindung zu Google steht.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078D4">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-orange">
  <img alt="Zero Python / Node" src="https://img.shields.io/badge/runtime-Zero%20Python%20%2F%20Node-10b981">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <b>Deutsch</b>
</p>

<p align="center">
  <sub>Die Oberfläche der App und die Dokumentationswebsite gibt es nur auf Englisch, vereinfachtem Chinesisch und Japanisch; unter einem deutschen Windows erscheint die Oberfläche auf Englisch. Dieses README ist eine Übersetzung – wenn es vom <a href="README.md">englischen README</a> abweicht, gilt das englische.</sub>
</p>

<p align="center">
  <img src="assets/readme/demo.gif" width="830" alt="Echte Windows-11-Aufzeichnung von DeskUse: OAuth 2.1 PKCE-Kopplung, UIA Set-of-Mark-Beobachtung, Eingabe und Speichern ohne Mausübernahme, nativer Windows-Freigabedialog blockiert Delete File, und Not-Aus.">
  <br><sub><b>Echte Windows-11-Aufzeichnung:</b> OAuth 2.1 PKCE-Kopplung &rarr; UIA + Set-of-Mark <code>observe</code> &rarr; Eingabe &amp; UIA-<code>click</code> &rarr; nativer Freigabedialog blockiert <code>Delete File</code> &rarr; Not-Aus.</sub>
</p>

<p align="center">
  <a href="#schnellstart">Schnellstart</a> ·
  <a href="#ki-client-verbinden">Clients</a> ·
  <a href="#sicherheit">Sicherheit</a> ·
  <a href="#funktionsweise">Funktionsweise</a> ·
  <a href="#vergleich">Vergleich</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="https://huuufu.github.io/deskuse/">Dokumentation</a>
</p>

## Was ist das?

DeskUse ist ein Open-Source-**MCP-Server für Computer Use unter Windows**. Über MCP – das Protokoll, mit dem KI-Apps Tools aufrufen – sieht ein KI-Client deinen Bildschirm als Screenshot mit einer Nummer auf jeder Schaltfläche und jedem Feld, klickt und tippt, führt Shell-Befehle aus, arbeitet mit Dateien und liest Excel-, Word- und PDF-Dokumente. Der Server ist ein natives Programm; Python oder Node.js musst du nicht installieren.

Coding-Agenten auf demselben PC, etwa Claude Code, Cursor und Codex, starten ihn über stdio: kein Konto, kein Tunnel, kein offener Port. Gehostete Apps wie die Gemini-App und claude.ai erreichen ihn über HTTPS mit OAuth 2.1. Die Konsole (in der Oberfläche „Console“), das Tray-Symbol, die Dialoge und die [Dokumentation][docs] gibt es auf Englisch, vereinfachtem Chinesisch und Japanisch, die Chrome-Erweiterung in den acht Sprachen dieses READMEs; was das Modell liest, ist nur Englisch.

## Schnellstart

> [!IMPORTANT]
> Freigabeabfragen sind **standardmäßig aus**: Die KI handelt auf deinem echten PC ohne Rückfrage, mit den Rechten deines Windows-Kontos. Lies zuerst [Sicherheit](#sicherheit) und nutze einen PC oder eine VM, bei denen du dir Experimente leisten kannst.

Für Claude Code auf demselben PC: kein Tunnel, kein Konto. Entwickelt unter Windows 11; Windows 10 ist ungetestet.

**1. Herunterladen und entpacken.** Lade die Windows-ZIP-Datei von der [Releases-Seite][releases] herunter, [überprüfe ihre Prüfsumme][docs-verify] und entpacke sie in einen Ordner wie `C:\Tools\deskuse`. Ist die Releases-Seite leer, ist das erste Release noch nicht erschienen; [baue das Programm dann aus dem Quellcode](#aus-dem-quellcode-bauen).

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> Die Binärdateien sind noch nicht codesigniert, daher warnt Windows SmartScreen beim ersten Start: [was dich erwartet][docs-smartscreen].

**2. PC prüfen.** `doctor` gibt einen JSON-Bericht aus und ändert nichts; `winrt_ocr_available` sollte `true` sein.

```powershell
cd C:\Tools\deskuse
.\deskuse.exe doctor
```

**3. In Claude Code eintragen.** Füge in der Eingabeaufforderung (`cmd`) alle vier Zeilen so ein, wie sie sind – mit deinem eigenen Ordner im Pfad, falls du einen anderen verwendet hast:

```cmd
claude mcp add --transport stdio ^
 --scope user deskuse -- ^
 "C:\Tools\deskuse\deskuse.exe" ^
 serve --stdio
```

Warum die Eingabeaufforderung: Nur dort setzt `^` eine Zeile fort, und `--` wird unverändert weitergereicht; alles nach `--` führt Claude Code aus.

**4. Prüfen.** `claude mcp get deskuse` muss die Argumente `serve --stdio` anzeigen, und `/mcp` in Claude Code sollte `deskuse` als verbunden auflisten (erwartet laut der Dokumentation von Claude Code; diesen Durchlauf hat noch niemand protokolliert).

**5. Eine harmlose erste Aufgabe ausprobieren.** Gib ein: `List my open windows and describe the screen. Do not click anything.` Danach etwas Kleines: `Open Notepad and type "Hello from my AI client".`

**Strg+Alt+F12** stoppt alles. So gestartet (stdio) öffnet der Server keinen Netzwerkport, startet keinen Tunnel und hat keine Konsole: keine Freigabeabfragen, und nach einem Stopp startest du ihn aus deinem Client neu. [Grenzen des stdio-Modus][docs-stdio-limits] · [ausführliche Anleitung][docs-quickstart]

**Stattdessen aus einer gehosteten App** (die Gemini-App, claude.ai, ChatGPT Desktop): Der Server läuft eigenständig, der mitgelieferte Helfer gibt deinem PC eine öffentliche `*.ts.net`-Adresse (Tailscale-Konto nötig), und ein 6-stelliger Kopplungscode, der nur auf deinem PC angezeigt wird, bestätigt jeden neuen Client. Lies vorher [Fernzugriff][docs-remote] und, für die Gemini-App, [wer das derzeit nutzen kann][docs-gemini-who].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="Screenshot der Zustimmungsseite mit der Überschrift „Let this client control this PC?“. Links: wer anfragt, mit dem als nicht verifiziert gekennzeichneten Namen des Clients und der Adresse, zu der er zurückkehrt; was du erlaubst (den Bildschirm sehen, Maus und Tastatur benutzen, Shell-Befehle ausführen und Dateien ändern); und ein Hinweis, dass Freigabeabfragen ausgeschaltet sind, sofern dieser PC nicht im Modus mit strikten Freigaben läuft. Rechts: das Feld für den Kopplungscode, eine Warnung, nur fortzufahren, wenn du diese Verbindung selbst gestartet hast, und die Schaltflächen „Allow connection“ und „Deny“.">
  </picture>
  <br><sub>Die Zustimmungsseite, die ein Remote-Client in deinem Browser öffnet. Echte Seite, gestellte Daten: Der Name des Clients und seine Adresse sind Platzhalter.</sub>
</p>

## KI-Client verbinden

Jede Zeile ist **abgeleitet und ungetestet**: erstellt aus der Dokumentation des Herstellers (Stand 2026-12-03) und dem Quellcode des Servers, ohne protokollierten End-to-End-Durchlauf. [Melde dein Ergebnis][docs-report].

| Client und Anleitung | Lokal (stdio) | Remote (HTTPS + OAuth) |
|---|---|---|
| [Claude Code][docs-claude-code] | Ja | Ja |
| [Claude Desktop und claude.ai][docs-claude-desktop] | Ja (Claude Desktop) | Ja (Custom Connector) |
| [Cursor][docs-cursor] | Ja | Ja |
| [VS Code mit GitHub Copilot][docs-vscode] | Ja | Ja (Anmeldung nicht verifiziert) |
| [Codex CLI und ChatGPT Desktop][docs-codex] | Ja | Ja |
| [Gemini CLI][docs-gemini-cli] | Ja | Ja |
| [Antigravity][docs-antigravity] | Ja | Ja |
| [Cline][docs-cline] | Ja | Ja (Anmeldung nicht verifiziert) |
| [Gemini-App][docs-gemini-app] | Nein | Ja, nur für [berechtigte Konten][docs-gemini-who] |
| [Devin Desktop (ehemals Windsurf)][docs-devin] | Noch kein Snippet | Noch kein Snippet |
| [Jeder andere MCP-Client][docs-other] | Generischer Befehl | Generischer Endpunkt |

Bei den meisten lokalen Clients gehört dieser Block in die MCP-Konfigurationsdatei; [Ausnahmen und Regeln für Windows-Pfade][docs-clients].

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

## Funktionsumfang

| Bereich | Was die KI anfordern kann | Gut zu wissen |
|---|---|---|
| **Sehen** | Einen Screenshot mit nummerierten Elementen; die Liste der Fenster | UI Automation liest das Fenster im Vordergrund oder das Zielfenster, bis zu 120 Elemente. Stellt eine App nur wenige bereit, ergänzt die Windows-OCR Textzeilen – offline, in deinen installierten Sprachen. Setzt einen entsperrten Desktop voraus. |
| **Handeln** | Klicken, Tippen, Tastenkombinationen, Scrollen, Ziehen, Fenster, Zwischenablage, Apps starten | Versucht es zuerst über UI Automation, daher bewegen viele Aktionen deinen Mauszeiger nicht. |
| **Shell** | Sitzungen in PowerShell, `pwsh` und `cmd` | Mit den Rechten deines Windows-Kontos. |
| **Dateien** | Auflisten, Lesen, Schreiben, Bearbeiten, Suchen | Die Datei-Tools verweigern Schreibzugriffe unter `C:\Windows`, `C:\Program Files` und vier weiteren Systemordnern; Shell-Befehle fallen nicht unter diese Regel. |
| **Dokumente** | Excel, Word, PDF-Text und CSV lesen; `.xlsx` und `.docx` schreiben | Kein Office nötig. Beim Schreiben wird eine vorhandene Datei gleichen Namens ohne Rückfrage ersetzt; keine Bearbeitung vorhandener Dateien, keine gescannten PDFs. |
| **Browser** | In Chrome Tabs auflisten, eine Adresse öffnen, Seitentext lesen | Nur ein Chrome, das du mit einem Debugging-Port startest; Chrome 136 und neuer öffnen diesen Port nur für ein separates Profil – also nicht dein alltägliches Chrome (dafür siehe die nächste Zeile). Ungetestet. [Anleitung][docs-chrome]. |
| **Dein Chrome** | In deinem alltäglichen, angemeldeten Chrome im Hintergrund öffnen, lesen, klicken, tippen, Formulare ausfüllen und Screenshots machen | Braucht die DeskUse-Erweiterung (ab 2.1.0): aus, bis du `deskuse.exe chrome-install` ausführst und die Erweiterung in Chrome lädst (Entwicklermodus, „Entpackte Erweiterung laden“). Funktioniert nur in Tabs der Tabgruppe „DeskUse“; Banking-, Zahlungs- und Krypto-Börsen-Seiten sowie Passwortfelder werden abgelehnt; JavaScript ausführen bleibt aus, bis du es einschaltest. Auf einem PC mit Chrome 158 getestet. [Anleitung][docs-chrome-ext]. |

Standardmäßig sieht der Client ein einziges Tool, `deskuse`; es einmal zuzulassen heißt also, jede Aktion zuzulassen, Shell-Befehle eingeschlossen. Mit `--full-tools` listet der Server 35 Tools auf: `deskuse` plus 34 feingranulare ([Referenz][docs-tools]). Ein `batch` aus mehreren Schritten endet standardmäßig mit einem Screenshot und dem Titel des Fensters im Vordergrund, auch wenn kein Schritt den Bildschirm betrifft.

## Sicherheit

Ein Tool, das deine Maus bewegt, sollte genau sagen, was es selbstständig tut. Das sind die Standardeinstellungen ([vollständige Tabelle][docs-defaults]).

| Was die KI tut | Standardmäßig | Mit `--strict-approvals` |
|---|---|---|
| Den Bildschirm ansehen, Dateien lesen, in gewöhnlichen Fenstern klicken und tippen | Wird ausgeführt | Wird ausgeführt |
| Mit den Datei-Tools Dateien erstellen, überschreiben oder bearbeiten; einen Shell-Befehl ausführen, der auf kein Hochrisikomuster passt (ein Skript ausführen, `Copy-Item`, `Invoke-WebRequest`, `git push`) | Wird ausgeführt | **Wird ausgeführt: fragt nie** |
| „Pay“, „Delete“ oder „Send“ anklicken, in ein Terminal tippen, ein Fenster schließen, `Remove-Item` oder `taskkill` ausführen, eine App starten, die nicht auf der Allowlist steht | **Wird ohne Rückfrage ausgeführt** | Fragt dich vorher. Ohne Antwort nach 60 Sekunden abgelehnt. |
| Ein Fenster eines Passwortmanagers oder eine Windows-Anmeldeabfrage bedienen; ein Passwortfeld anklicken oder in eines tippen, auf das der Aufruf zielt oder das den Tastaturfokus hat; Text ausführen, der auf ein destruktives Muster passt (ein Laufwerk formatieren, `diskpart`, Schattenkopien löschen); mit den Datei-Tools unter `C:\Windows` schreiben; die eigenen Secrets des Servers lesen | Abgelehnt | Abgelehnt |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.png">
    <img src="assets/readme/console-approval-light.png" width="830" alt="Screenshot der Konsole, während eine Aktion auf Freigabe wartet. Steuerungsstatus („Control status“): „AI in control“, mit den Schaltflächen „Pause AI“ und „Emergency stop“. Darunter eine Karte mit dem Titel „Waiting for your approval“: die Aktion (ein Fenster schließen), Tool, Programm, Regel und Fenster, die vom Modell angegebene Begründung, ein Countdown, bis die Aktion abgelehnt wird, und die Schaltflächen „Allow once“, „Allow similar for 10 min“ und „Deny“. Darauf folgen drei Statuskarten: „Reachable from“, „AI client“ und „Approval prompts: On“.">
  </picture>
  <br><sub>Eine Hochrisikoaktion wartet in der Konsole; das kommt nur mit <code>--strict-approvals</code> vor. Echte Seite, gestellte Daten: Anfrage, Client und Fenster sind Platzhalter.</sub>
</p>

**Diese Grenzen solltest du vor der Installation kennen**

- **Freigabeabfragen sind standardmäßig aus.** Zum Einschalten braucht es `--strict-approvals` und einen eigenständig laufenden Server: Über stdio kann nichts die Frage anzeigen, daher werden Hochrisikoaktionen nach 60 Sekunden abgelehnt.
- **Strikte Freigaben decken Dateischreibvorgänge und gewöhnliche Shell-Befehle nie ab.** Ein Skript zu schreiben und dann auszuführen, löst nie eine Abfrage zu seinem Inhalt aus.
- **„Abgelehnt“ ist ein Musterfilter, keine Sandbox.** Pfade werden so gelesen, wie sie geschrieben sind: `Remove-Item C:\projects\build -Recurse -Force` wird abgelehnt, derselbe Befehl mit `.\build` nicht. Die Systemordner-Regel gilt nur für die Datei-Tools, und manche Regeln schauen nicht in `cmd /c …` oder `powershell -Command …` hinein.
- **Passwortfelder:** Tastenkombinationen und Einfügen in ein fokussiertes Passwortfeld werden nicht geprüft.
- **Der Standard-Tunnelmodus ist `auto`.** Wird das Programm eigenständig statt über stdio gestartet, auch per Doppelklick, kann es einen OAuth-geschützten Endpunkt für deinen PC ins Internet stellen; mit `--tunnel none` bleibt es lokal.
- **Nur drei Sprachen.** Risiko-Schlüsselwörter und Titel sensibler Fenster gibt es auf Englisch, Japanisch und vereinfachtem Chinesisch, und die Ersetzung nationaler ID-Nummern deckt zwei Formate ab (japanische My Number, festlandchinesische Personalausweisnummer). Unter einem Windows in einer anderen Sprache passen die meisten Schaltflächen, die in dieser Sprache beschriftet sind, auf kein Risiko-Schlüsselwort; strikte Freigaben fragen also nicht nach, bevor sie angeklickt werden.
- **Alles, was auf deinem Bildschirm sichtbar ist, geht als Bild an den KI-Client.** Fenster von Passwortmanagern werden geschwärzt; nichts durchsucht das Bild nach personenbezogenen Daten.
- **Die Chrome-Erweiterung handelt als du.** Nach der Installation kann jeder verbundene KI-Client, auch Remote-Clients, in den DeskUse-Tabs die Websites nutzen, bei denen dein Chrome-Profil angemeldet ist. Standardmäßig läuft dort ein Klick auf „Pay“ oder „Send“ ohne Rückfrage, wie auf dem Desktop. [Was abgelehnt wird][docs-chrome-ext].
- **Prompt Injection.** Text auf dem Bildschirm, auf Webseiten und in Dateien kann versuchen, dem Modell Anweisungen zu geben. Der Server kennzeichnet Bildschirm- und Webtext für den Client als nicht vertrauenswürdigen Inhalt, Dateiinhalte und Shell-Ausgaben dagegen nicht: eine Risikominderung, keine Garantie.

**Stoppen:** Drücke **Strg+Alt+F12** oder nutze „Emergency stop“ (Not-Stopp) in der Konsole oder im Tray-Menü. Alles hält an, bis du dort fortsetzt (über stdio startest du den Server aus deinem Client neu). Belegt ein anderes Programm die Tastenkombination, funktionieren nur die Schaltflächen. **Übernehmen:** Benutzt du Maus oder Tastatur, während die KI Eingaben sendet, pausiert sie, bis du fortsetzt.

Lies das, bevor du dich darauf verlässt: [Sicherheitsmodell][docs-security] · [bekannte Einschränkungen][docs-limits] · [SECURITY.md](SECURITY.md) · [Bedrohungsmodell][docs-threat] · [die Kontrolle behalten][docs-control] · [was deinen PC verlässt][docs-privacy] · [strikte Freigaben][docs-strict]

## Funktionsweise

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="Diagramm. Ein KI-Client verbindet sich über stdio oder über HTTPS mit OAuth mit DeskUse. Darin durchläuft ein Tool-Aufruf Sicherheitsprüfungen und die Richtlinie und geht dann entweder an den Desktop (beobachten und handeln) oder an Shell, Dateien, Dokumente und Browser. Die Ergebnisse gehen an den Client zurück. Konsole, Tray-Symbol und Stopp-Tastenkombination bleiben beim Menschen.">
  </picture>
</p>

1. **Dein KI-Client ruft `deskuse` auf**, über stdio oder über HTTPS mit einem OAuth-Token.
2. **Der Server prüft zuerst:** Not-Stopp, deine letzten Eingaben, das Zielfenster, das Element, die Richtlinie.
3. **Zum Sehen** nimmt er den Bildschirm auf, schwärzt sensible Fenster, liest den UI-Automation-Baum, ergänzt bei Bedarf OCR-Text und nummeriert jedes Element.
4. **Zum Handeln** versucht er eine UI-Automation-Aktion, dann eine Nachricht an das Steuerelement, dann echte Maus- und Tastatureingaben.
5. **Er meldet** das Ergebnis mit einem neuen Screenshot zurück. Mehr: [Funktionsweise][docs-how].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.png">
    <img src="assets/readme/console-light.png" width="830" alt="Screenshot der Konsole. Steuerungsstatus („Control status“): „Ready“, mit den Schaltflächen „Pause AI“ und „Emergency stop“ und der Tastenkombination „Ctrl+Alt+F12“. Drei Statuskarten: „Reachable from“: „The internet“; „AI client“: „Active“; „Approval prompts“: „Off“, mit dem Hinweis, dass Hochrisikoaktionen ohne Rückfrage ausgeführt werden. Darunter: „Connect an AI client“ mit einer Platzhalter-MCP-Adresse, einem Kopplungscode und den Tabs „Remote app“, „Gemini app“ und „Agent on this PC“; „Latest observation“ mit einem gestellten Beispielbild; und „Activity“, eine Liste von Tool-Aufrufen mit ihren Ergebnissen.">
  </picture>
  <br><sub>Die Konsole unter <code>http://127.0.0.1:18765/ui</code>, angezeigt, wenn der Server eigenständig läuft, nicht über stdio. Echte Seite, gestellte Daten: Adresse, Kopplungscode, Beobachtungsbild sowie alle Protokolleinträge und Dauern sind Platzhalter, keine Messwerte.</sub>
</p>

## Vergleich

Zuletzt geprüft am 2026-12-03: unsere Spalte aus dem Quellcode, die andere aus dem README des Projekts selbst. „Nicht gefunden“ heißt, dass wir die Funktion dort nicht gesehen haben, nicht, dass sie fehlt. [Alle Zeilen, weitere Projekte und die Quellen][docs-compare].

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| Zu installierende Laufzeitumgebung | Keine: eine native `.exe`; der integrierte Tunnel nutzt eine zweite mitgelieferte `.exe` | Python 3.14+ und `uv` |
| Öffentliche HTTPS-Adresse integriert | Ja, über einen mitgelieferten Tailscale-Funnel-Sidecar; ein Tailscale-Konto ist nötig | Nicht gefunden |
| Rückfrage vor riskanten Aktionen | **Standardmäßig aus**; `--strict-approvals` schaltet Abfragen für eine Liste von Hochrisikoaktionen ein (nur im HTTP-Modus) | Ein Zustimmungs-Countdown vor jeder Phase mit KI-Steuerung; ein unbeantworteter Countdown startet die Steuerung |
| Telemetrie | Im Quellcode keine eigene gefunden (2026-12-03); der mitgelieferte Tailscale-Helfer lädt, wann immer er läuft, die Client-Logs von Tailscale hoch | Anonyme Nutzungsdaten, standardmäßig an, Opt-out |
| Historie | Neues Projekt, keine Release-Historie | 21 Releases seit 2025-06; im Connector-Verzeichnis von Claude gelistet |

Wo die anderen stärker sind: Windows-MCP ist der etablierte Windows-Server mit einer viel größeren Nutzerbasis; wenn du die bewährte Wahl willst und Python hast, fang dort an. [Desktop Commander][c-dc] bearbeitet bestehende Excel- und Word-Dateien. [clawdcursor][c-clawdcursor] und [agent-desktop][c-agent-desktop] laufen auch unter macOS und Linux. Diese vier Projekte werden alle über einen Paketmanager, eine Registry oder ein Verzeichnis installiert; DeskUse wird von Hand als nicht signierte Binärdatei heruntergeladen. Das in [Claude Desktop und die ChatGPT-Desktop-App integrierte Computer Use][docs-builtin] stammt vom Hersteller selbst und braucht keine Einrichtung.

## FAQ

**Kann Gemini meinen Windows-PC steuern?**
Genau dafür ist der Remote-Modus gebaut, allerdings unter zwei Bedingungen. Google erlaubt nur einigen Konten, in der Gemini-App benutzerdefinierte Apps hinzuzufügen: Nutzern ab 18 Jahren in den USA mit einem privaten Google-Konto, eingeschaltetem Verlauf („History“) und Gemini auf Englisch. Und der Ablauf wurde noch nicht End-to-End getestet. Googles eigenes „Computer Use“ in der Gemini-App gibt es nur für den Mac.

**Sendet es Telemetrie? Was verlässt meinen PC?**
DeskUse hat keine eigene Telemetrie, keine eigenen Absturzberichte und keine eigene Update-Prüfung (Quellcode-Audit, 2026-12-03). Der mitgelieferte Tailscale-Helfer, der bei jedem Start ohne `--stdio` oder `--tunnel none` gestartet werden kann, verbindet sich mit Tailscale und lädt die eigenen Client-Logs von Tailscale hoch. Alles, was die KI beobachtet, geht an den KI-Client, den du verbunden hast. [Was deinen PC verlässt][docs-privacy].

**Ist das ein Google-Produkt?**
Nein. DeskUse ist ein unabhängiges Open-Source-Projekt und steht in keiner Verbindung zu Google.

Mehr: [FAQ][docs-faq] · [Fehlerbehebung][docs-troubleshooting]

## Aus dem Quellcode bauen

Windows 11, Rust 1.89 oder neuer (Stable, MSVC-Target) und die Microsoft C++ Build Tools; Go nur für den Tailscale-Helfer.

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

Das Ergebnis ist `target\release\deskuse.exe`; verwende im [Schnellstart](#schnellstart) überall dort, wo `C:\Tools\deskuse` steht, den vollständigen Pfad dieses `target\release`-Ordners. `scripts\build-release.ps1` packt eine ZIP-Datei wie die des Releases, aber ohne die Lizenzdateien, die nur der Release-Workflow hinzufügt. Details: [Aus dem Quellcode bauen][docs-build] und [CONTRIBUTING.md](CONTRIBUTING.md).

## Bekannte Lücken

Die vollständige Liste steht unter [Bekannte Einschränkungen][docs-limits] und in [SECURITY.md](SECURITY.md#known-limitations). Die wichtigsten Lücken:

- **Noch nicht vorhanden:** ein Installer, ein Eintrag in winget, Scoop oder der MCP Registry ([Dateien vorbereitet](packaging/README.md), nichts eingereicht), ein Eintrag der Erweiterung im Chrome Web Store, eine bekannte Mindestversion von Windows und jegliche Performance-Messung.
- **Fernzugriff:** OAuth-Scopes werden nicht durchgesetzt, ein gekoppelter Client kann also jede Aktion nutzen; Tokens werden unverschlüsselt gespeichert; keine Ansicht listet gekoppelte Clients auf oder widerruft sie.
- **Isolation:** Nur der Modus `host` ist vollständig, und Shell- und Dateiaktionen laufen immer auf dem Host. Für eine echte Grenze [betreibe es in einer VM][docs-vm] oder unter einem separaten Windows-Konto.

Änderungen: [CHANGELOG.md](CHANGELOG.md).

## Mitwirken, Sicherheit und Support

- **Mitwirken:** [CONTRIBUTING.md](CONTRIBUTING.md) und der [Verhaltenskodex](CODE_OF_CONDUCT.md). Berichte zur Client-Kompatibilität und Übersetzungen der Oberfläche helfen am meisten.
- **Sicherheitslücke melden:** vertraulich, wie in [SECURITY.md](SECURITY.md) beschrieben, nicht in einem öffentlichen Issue.
- **Hilfe bekommen:** [SUPPORT.md](SUPPORT.md), die [Dokumentation][docs] und [Discussions][discussions].

## Lizenz und Hinweise

Veröffentlicht unter der [MIT-Lizenz](LICENSE). Komponenten von Drittanbietern sind in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) aufgeführt; der mitgelieferte Helfer bettet die `tsnet`-Bibliothek von Tailscale ein. Die nummerierten Markierungen folgen der Prompting-Technik Set-of-Mark.

**DeskUse ist ein unabhängiges Open-Source-Projekt. Es steht in keiner Verbindung zu Google und wird von Google weder befürwortet noch gesponsert.** Gemini ist eine Marke der Google LLC. Windows ist eine Marke von Microsoft. Alle anderen Produktnamen sind Marken ihrer jeweiligen Inhaber und werden hier nur verwendet, um die Kompatibilität zu beschreiben.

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

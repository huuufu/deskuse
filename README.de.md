<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Lass Gemini, Claude, ChatGPT oder jeden MCP-Client deinen Windows-PC bedienen und sieh auf deinem Bildschirm, was er tut.</b><br>
  Googles offizielles Gemini Computer Use gibt es nur für Mac. DeskUse bringt Windows Computer Use zur Gemini-App (Web &amp; Mobil), zu claude.ai, ChatGPT, Claude Code, Cursor und Codex. Eine einzelne native Rust-<code>.exe</code>, ohne Python oder Node.js.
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
  <img src="assets/readme/demo.webp" width="830" alt="Animation. Ein Zeiger mit bernsteinfarbenem Licht fliegt zu einem Suchfeld und tippt, exportiert die zwei gefundenen Rechnungen, lässt los, als die Person die Maus bewegt, macht nach Resume weiter und zeigt auf eine der Rechnungen.">
  <br><sub><b>Was du siehst, während die KI arbeitet.</b> Sie findet das Feld, tippt, exportiert das Ergebnis, lässt los, sobald du die Maus berührst, und macht weiter, wenn du auf <b>Resume</b> klickst oder zehn Sekunden lang nichts mehr tust. Gezeichnet vom Overlay-Code von DeskUse; die Anwendung ist ein Beispiel.</sub>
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

DeskUse ist ein Open-Source-**MCP-Server für Computer Use unter Windows**: für gehostete KI-Apps (**Gemini-App**, **claude.ai**, **ChatGPT**) über HTTPS und für lokale Coding-Agenten (**Claude Code**, **Cursor**, **Codex**, **VS Code**) über stdio.

- **Die KI benennt ein Steuerelement, statt es in einem Screenshot zu suchen.** Sie sendet `click` mit `find: "Save"`. Passen mehrere Steuerelemente gleich gut, bekommt sie eine Liste und rät nicht.
- **Das Bild kommt, wenn der Bildschirm ruht.** Eine Aktion liefert einen Screenshot, sobald sich der Bildschirm nicht mehr ändert, mit der Angabe, was getroffen wurde und was sich geändert hat.
- **Du siehst, was die KI tut.** Sie hat einen eigenen Zeiger mit sanftem Licht und den Worten „Controlling the pointer“. Ein Rahmen markiert ihr Ziel, und eine Statusanzeige sagt, was gerade passiert.
- **Du übernimmst, indem du die Maus anfasst.** Deine Eingabe pausiert die KI, während sie im Fenster im Vordergrund klickt oder tippt, und die Statusanzeige bietet dann „Resume“ (fortsetzen) und „Stop“ an.
- **Schließt die Windows-Lücke (Dez. 2026):** Das in die Desktop-Apps von Claude und ChatGPT eingebaute Computer Use übernimmt den Mauszeiger im Vordergrund; die CLI von Claude Code hat kein GUI-Computer-Use; Windows-MCP verlangt Python 3.14+ und `uv`.
- **Eine einzelne native Rust-`.exe`:** ohne Python oder Node.js. Die mitgelieferte `deskuse-tsfunnel.exe` fügt eine `*.ts.net`-HTTPS-Adresse mit OAuth 2.1 und 6-stelligem Kopplungscode hinzu.
- **Mehrsprachige Oberfläche:** Englisch, vereinfachtes Chinesisch und Japanisch, die Chrome-Erweiterung in acht Sprachen. Was das Modell liest, ist nur Englisch.

## Schnellstart

> [!IMPORTANT]
> Freigabeabfragen sind **standardmäßig aus**: Die KI handelt auf deinem echten PC ohne Rückfrage, mit den Rechten deines Windows-Kontos. Lies zuerst [Sicherheit](#sicherheit) und nutze einen PC oder eine VM, bei denen du dir Experimente leisten kannst.

Für einen KI-Client auf demselben PC, etwa Claude Code, Cursor oder Codex: kein Tunnel, kein Konto. Entwickelt unter Windows 11; Windows 10 ist ungetestet.

**1. Herunterladen und entpacken.** Lade die Windows-ZIP-Datei von der [Releases-Seite][releases] herunter, [überprüfe ihre Prüfsumme][docs-verify] und entpacke sie in einen Ordner wie `C:\Tools\deskuse`, oder [baue das Programm aus dem Quellcode](#aus-dem-quellcode-bauen).

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> Deshalb warnt Windows SmartScreen beim ersten Start: [was dich erwartet][docs-smartscreen].

**2. In deinen Client eintragen.** In PowerShell listet `connect` die KI-Clients auf, die es auf diesem PC findet; mit einem Namen dahinter trägt es DeskUse in diesen Client ein. Starte den Client danach neu.

```powershell
cd C:\Tools\deskuse
.\deskuse.exe connect
.\deskuse.exe connect claude-code
```

Der Befehl fügt der Konfiguration des Clients einen einzigen Eintrag hinzu und lässt den Rest, wie er ist: [so funktioniert es][docs-connect]. Bei einem Client, den er nicht kennt, [füge den Eintrag von Hand hinzu](#ki-client-verbinden).

**3. Eine harmlose erste Aufgabe ausprobieren.** `List my open windows and describe the screen. Do not click anything.` Danach etwas Kleines: `Open Notepad and type "Hello from my AI client".`

Wenn etwas nicht klappt, gibt `.\deskuse.exe doctor` einen Bericht über deinen PC aus und ändert nichts. Mehr dazu: [Fehlerbehebung][docs-troubleshooting].

**Strg+Alt+F12** stoppt alles; „Resume“ in der Statusanzeige lässt die KI weitermachen. So gestartet (stdio) öffnet der Server keinen Netzwerkport und hat keine Konsole und kein Tray-Symbol. [Grenzen des stdio-Modus][docs-stdio-limits] · [ausführliche Anleitung][docs-quickstart]

**Stattdessen aus einer gehosteten App** (die Gemini-App, claude.ai, ChatGPT Desktop): Der Server läuft eigenständig, der mitgelieferte Helfer gibt deinem PC eine öffentliche `*.ts.net`-Adresse (Tailscale-Konto nötig), und ein 6-stelliger Kopplungscode, der nur auf deinem PC angezeigt wird, bestätigt jeden neuen Client. Lies vorher [Fernzugriff][docs-remote] und, für die Gemini-App, [wer das derzeit nutzen kann][docs-gemini-who].

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="Screenshot der Zustimmungsseite mit der Überschrift „Let this client control this PC?“. Links: wer anfragt, was du erlaubst und ein Hinweis, dass Freigabeabfragen ausgeschaltet sind, sofern dieser PC nicht im Modus mit strikten Freigaben läuft. Rechts: das Feld für den Kopplungscode und die Schaltflächen „Allow connection“ und „Deny“.">
  </picture>
  <br><sub>Die Zustimmungsseite, die ein Remote-Client in deinem Browser öffnet. Echte Seite, gestellte Daten: Der Name des Clients und seine Adresse sind Platzhalter.</sub>
</p>

## KI-Client verbinden

Der Server selbst (stdio, HTTP mit OAuth und Kopplung, `observe`, `type`, `click`, `--strict-approvals`, Not-Stopp) wurde **unter Windows 11 Build 26200 End-to-End verifiziert (2026-12-07)**. Die Einträge für die Clients, ob von `connect` geschrieben oder von Hand hinzugefügt, sind **aus der Dokumentation der Hersteller abgeleitet** (Stand 2026-12-07) und warten auf Berichte aus echten Durchläufen. [Melde dein Ergebnis][docs-report].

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

`deskuse.exe connect` richtet die lokale Verbindung für die Clients von Claude Code bis Cline in dieser Tabelle ein. Läuft DeskUse eigenständig, geht das auch per Schaltfläche in der Konsole, unter **Connect**. Wenn du das Programm verschoben hast, verbinde es erneut.

Für jeden anderen lokalen Client oder von Hand: Bei den meisten gehört dieser Block in die MCP-Konfigurationsdatei; [Ausnahmen und Regeln für Windows-Pfade][docs-clients].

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
| **Sehen** | Einen Screenshot mit nummerierten Elementen (`observe`), ein Steuerelement anhand seiner Beschriftung (`find`), den Text eines Fensters (`read`), einen kleinen Ausschnitt vergrößert (`zoom`), die Liste der Fenster | Ein Screenshot nummeriert bis zu 120 Elemente des Fensters im Vordergrund oder des Zielfensters; `find` sucht darüber hinaus. Die Windows-OCR hilft, wenn eine App wenige Steuerelemente bereitstellt, offline, in deinen installierten Sprachen. Setzt einen entsperrten Desktop voraus. |
| **Handeln** | Klicken, Tippen, Scrollen, Ziehen oder den Zeiger ruhen lassen, auf einem Steuerelement, das per Beschriftung, Nummer oder Position angegeben ist; einen Menüeintrag mit einem einzigen Aufruf wählen (`menu: "File > Export as PDF"`); mit `type` einen Eintrag einer Auswahlliste wählen, ein Datum eintragen oder einen Schieberegler einstellen; Tastenkombinationen, Fenster, Zwischenablage (Text und Dateien), Apps starten | `role`, `near` („Delete“ neben „Invoice 42“) und `nth` unterscheiden ähnliche Steuerelemente. UI Automation wird zuerst versucht, daher bewegen viele Aktionen deinen Mauszeiger nicht. Menüeinträge lassen sich auch im Hintergrund wählen, auch in klassischen Programmen. |
| **Im Hintergrund arbeiten** | Ein Fenster hinter deinem benutzen (`background: true`), während du in einem anderen arbeitest und Maus, Tastatur und Fokus behältst | Nenne im Prompt das Fenster und schreibe „im Hintergrund“ dazu, oder mach es in den Einstellungen zum Standard. Deine Eingabe pausiert die KI dort nicht, die Tastenkombination zum Stoppen funktioniert weiterhin. Ziehen und Rechtsklicks brauchen das Fenster im Vordergrund, und ein Browser, den andere Fenster ganz verdecken, aktualisiert sein Bild nicht mehr. [Anleitung][docs-background]. |
| **Warten und wiederholen** | Auf ein Steuerelement, ein Fenster, einen fertigen Download oder einen ruhenden Bildschirm warten; bis zu 50 Schritte in einem `batch` ausführen; sie als Rezept behalten | Was nicht rechtzeitig eintritt, endet mit `TIMEOUT`. Ein Rezept nimmt keine Elementnummern, Screenshot-Koordinaten oder Schritte in einer Chrome-Seite an und keinen Text, der wie ein Geheimnis aussieht. In der Ansicht **Recipes** der Konsole kannst du Rezepte selbst lesen, ausführen und löschen, ganz ohne KI. |
| **Dir zeigen und dich fragen** | Auf etwas zeigen (`point`), eine Zeile in der Statusanzeige einblenden (`notify`), für ein Passwort oder ein CAPTCHA an dich übergeben (`request_human`) | `point` klickt nichts an. Nach `request_human` macht die KI erst weiter, wenn du die Kontrolle zurückgibst. |
| **Shell** | Sitzungen in PowerShell, `pwsh` und `cmd` | Mit den Rechten deines Windows-Kontos. |
| **Dateien** | Auflisten, Lesen, Schreiben, Bearbeiten, Suchen | Die Datei-Tools verweigern Schreibzugriffe unter `C:\Windows`, `C:\Program Files` und vier weiteren Systemordnern; Shell-Befehle fallen nicht unter diese Regel. |
| **Dokumente** | Excel, Word, PDF-Text und CSV lesen; `.xlsx` und `.docx` schreiben | Kein Office nötig. Beim Schreiben wird eine vorhandene Datei gleichen Namens ohne Rückfrage ersetzt; keine Bearbeitung vorhandener Dateien, keine gescannten PDFs. |
| **Browser** | In Chrome Tabs auflisten, eine Adresse öffnen, Seitentext lesen | Nur ein Chrome, das du mit einem Debugging-Port startest; Chrome 136 und neuer öffnen diesen Port nur für ein separates Profil – also nicht dein alltägliches Chrome (dafür siehe die nächste Zeile). Ungetestet. [Anleitung][docs-chrome]. |
| **Dein Chrome** | In deinem alltäglichen, angemeldeten Chrome im Hintergrund öffnen, lesen, klicken, tippen, Formulare ausfüllen und Screenshots machen | Braucht die DeskUse-Erweiterung (ab 2.1.0): aus, bis du `deskuse.exe chrome-install` ausführst und die Erweiterung in Chrome lädst (Entwicklermodus, „Entpackte Erweiterung laden“). Funktioniert nur in Tabs der Tabgruppe „DeskUse“; Banking-, Zahlungs- und Krypto-Börsen-Seiten sowie Passwortfelder werden abgelehnt; JavaScript ausführen bleibt aus, bis du es einschaltest. Auf einem PC mit Chrome 158 getestet. [Anleitung][docs-chrome-ext]. |

Standardmäßig sieht der Client ein einziges Tool, `deskuse`; es einmal zuzulassen heißt also, jede Aktion zuzulassen, Shell-Befehle eingeschlossen. Mit `--full-tools` listet der Server 41 Tools auf: `deskuse` plus 40 feingranulare ([Referenz][docs-tools]). Ein `batch` aus mehreren Schritten endet standardmäßig mit einem Bild davon, wozu der letzte Schritt geführt hat; geht es nur um Dateien und Befehle, gibt es kein Bild.

## Sicherheit

Das sind die Standardeinstellungen ([vollständige Tabelle][docs-defaults]).

| Was die KI tut | Standardmäßig | Mit `--strict-approvals` |
|---|---|---|
| Den Bildschirm ansehen, Dateien lesen, in gewöhnlichen Fenstern klicken und tippen | Wird ausgeführt | Wird ausgeführt |
| Mit den Datei-Tools Dateien erstellen, überschreiben oder bearbeiten; einen Shell-Befehl ausführen, der auf kein Hochrisikomuster passt (ein Skript ausführen, `Copy-Item`, `Invoke-WebRequest`, `git push`) | Wird ausgeführt | **Wird ausgeführt: fragt nie** |
| „Pay“, „Delete“ oder „Send“ anklicken, in ein Terminal tippen, ein Fenster schließen, `Remove-Item` oder `taskkill` ausführen, eine App starten, die nicht auf der Allowlist steht | **Wird ohne Rückfrage ausgeführt** | Fragt dich vorher. Ohne Antwort nach 60 Sekunden abgelehnt. |
| Ein Fenster eines Passwortmanagers oder eine Windows-Anmeldeabfrage bedienen; ein Passwortfeld anklicken oder in eines tippen, auf das der Aufruf zielt oder das den Tastaturfokus hat; Text ausführen, der auf ein destruktives Muster passt (ein Laufwerk formatieren, `diskpart`, Schattenkopien löschen); mit den Datei-Tools unter `C:\Windows` schreiben; die eigenen Secrets des Servers lesen | Abgelehnt | Abgelehnt |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.webp">
    <img src="assets/readme/console-approval-light.webp" width="830" alt="Screenshot der Konsole. Die KI bittet um die Freigabe, einen PowerShell-Befehl in einem Ordner auszuführen. Die Karte zeigt den Befehl, das Programm, die vom Modell angegebene Begründung, warum DeskUse fragt, einen Countdown, bis die Anfrage abgelehnt wird, und die Schaltflächen „Allow once“, „Deny“ und „Allow similar for 10 min“.">
  </picture>
  <br><sub>Ein Hochrisikobefehl wartet in der Konsole; das kommt nur mit <code>--strict-approvals</code> vor. Echte Seite, gestellte Daten: Befehl, Ordner und Begründung sind Platzhalter.</sub>
</p>

**Diese Grenzen solltest du vor der Installation kennen**

- **Freigabeabfragen sind standardmäßig aus.** Mit `--strict-approvals` fragt vor Hochrisikoaktionen ein Windows-Dialog nach und, wenn der Server eigenständig läuft, auch die Konsole.
- **Strikte Freigaben decken Dateischreibvorgänge und gewöhnliche Shell-Befehle nicht ab.** Ein Skript zu schreiben und dann auszuführen, löst nie eine Abfrage zu seinem Inhalt aus. Ausgenommen sind die Dateien, die einem KI-Client sagen, welche Programme er startet.
- **„Abgelehnt“ ist ein Musterfilter, keine Sandbox.** Pfade werden so gelesen, wie sie geschrieben sind: `Remove-Item C:\projects\build -Recurse -Force` wird abgelehnt, derselbe Befehl mit `.\build` nicht. Die Systemordner-Regel gilt nur für die Datei-Tools, und manche Regeln schauen nicht in `cmd /c …` oder `powershell -Command …` hinein.
- **Passwortfelder:** Tastenkombinationen und Einfügen in ein fokussiertes Passwortfeld werden nicht geprüft.
- **Der Standard-Tunnelmodus ist `auto`.** Wird das Programm eigenständig statt über stdio gestartet, auch per Doppelklick, kann es einen OAuth-geschützten Endpunkt für deinen PC ins Internet stellen; mit `--tunnel none` bleibt es lokal.
- **Fernsteuerungssoftware:** Die Eingaben, die sie sendet, pausieren die KI nicht, außer du schaltest `control_guard.count_remote_input` ein.
- **Nur drei Sprachen.** Risiko-Schlüsselwörter und Titel sensibler Fenster gibt es auf Englisch, Japanisch und vereinfachtem Chinesisch; nationale ID-Nummern werden in zwei Formaten ersetzt (japanische My Number, festlandchinesische Personalausweisnummer). Unter einem Windows in einer anderen Sprache passen die meisten Schaltflächen auf kein Risiko-Schlüsselwort; strikte Freigaben fragen also nicht nach, bevor sie angeklickt werden.
- **Alles, was auf deinem Bildschirm sichtbar ist, geht als Bild an den KI-Client.** Fenster von Passwortmanagern werden geschwärzt; nichts durchsucht das Bild nach personenbezogenen Daten.
- **Die Chrome-Erweiterung handelt als du.** Nach der Installation kann jeder verbundene KI-Client, auch Remote-Clients, in den DeskUse-Tabs die Websites nutzen, bei denen dein Chrome-Profil angemeldet ist. Standardmäßig läuft dort ein Klick auf „Pay“ oder „Send“ ohne Rückfrage, wie auf dem Desktop. [Was abgelehnt wird][docs-chrome-ext].
- **Prompt Injection.** Text auf dem Bildschirm, auf Webseiten und in Dateien kann versuchen, dem Modell Anweisungen zu geben. Der Server kennzeichnet Bildschirm- und Webtext für den Client als nicht vertrauenswürdigen Inhalt, Dateiinhalte und Shell-Ausgaben dagegen nicht: eine Risikominderung, keine Garantie.

**Was du siehst:** Während die KI auf dem Desktop arbeitet, zeichnet DeskUse ihren Zeiger, einen Rahmen um ihr Ziel, ein Leuchten an den Bildschirmrändern und die Statusanzeige; arbeitet sie im Hintergrund, nur die Statusanzeige. Nur die Schaltflächen der Statusanzeige nehmen Klicks an. Die Screenshots der KI enthalten diese Einblendung nicht. Shell-, Datei-, Dokument- und Browser-Aktionen werden nicht angezeigt.

**Übernehmen:** Benutzt du Maus oder Tastatur, während die KI klickt, tippt, scrollt oder zieht, pausiert sie. Nach zehn Sekunden ohne deine Eingabe, die die Statusanzeige herunterzählt, geht die Kontrolle an sie zurück (`control_guard.resume_after_idle_sec` in `config.json`; 0 schaltet das ab). Unterbrichst du sie innerhalb der nächsten 30 Sekunden erneut, wartet sie, bis du „Resume“ drückst. Was sie im Hintergrund tut, wird nicht pausiert: Stoppe sie stattdessen.

**Stoppen:** Drücke **Strg+Alt+F12** oder nutze „Stop“ in der Konsole oder „Emergency stop“ (Not-Stopp) im Tray-Menü. Die KI hält in jeder App an, die DeskUse auf diesem Desktop nutzt, bis du in der Konsole, im Tray-Menü oder in der Statusanzeige „Resume“ drückst; die Statusanzeige erscheint wieder, wenn die KI weitermachen will. Belegt ein anderes Programm die Tastenkombination, funktioniert sie nur, während die KI arbeitet, und eine Minute danach.

**Nur ansehen:** Schalte „Look, but do not touch“ im Tray-Menü oder in der Konsole ein (`control_guard.look_only` in `config.json`): Die KI sieht dann den Bildschirm und liest Dateien, Dokumente und Webseiten, ändert aber nichts. Eingaben, Fensteränderungen, Programmstarts, Befehle, Schreibzugriffe auf Dateien und Aktionen im Browser werden abgelehnt.

Lies das, bevor du dich darauf verlässt: [Sicherheitsmodell][docs-security] · [bekannte Einschränkungen][docs-limits] · [SECURITY.md](SECURITY.md) · [Bedrohungsmodell][docs-threat] · [die Kontrolle behalten][docs-control] · [was deinen PC verlässt][docs-privacy] · [strikte Freigaben][docs-strict]

## Funktionsweise

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="Diagramm. Ein KI-Client erreicht DeskUse über stdio oder HTTPS mit OAuth. Ein Tool-Aufruf durchläuft Sicherheitsprüfungen und die Richtlinie und geht dann an den Desktop oder an Shell, Dateien, Dokumente und Browser. Das Ergebnis geht an den Client zurück. Konsole, Tray-Symbol und Stopp-Tastenkombination bleiben beim Menschen.">
  </picture>
</p>

1. **Dein KI-Client ruft `deskuse` auf**, über stdio oder über HTTPS mit einem OAuth-Token.
2. **Der Server prüft zuerst:** Not-Stopp, deine letzten Eingaben, das Zielfenster, das Element, die Richtlinie.
3. **Um ein Steuerelement zu finden,** fragt er UI Automation nach den Wörtern und sucht sie dann mit der Windows-OCR in den Pixeln. **Zum Sehen** nimmt er den Bildschirm auf, schwärzt sensible Fenster, liest die Steuerelemente, ergänzt bei Bedarf OCR-Text und nummeriert jedes Element.
4. **Zum Klicken** versucht er eine UI-Automation-Aktion, dann eine Nachricht an das Steuerelement, dann die echte Maus. **Zum Tippen** klickt er das Feld an und sendet ein Zeichen nach dem anderen, wie von einer Tastatur. Im Hintergrund benutzt er weder deine Maus noch deine Tastatur.
5. **Er meldet sich zurück,** wenn der Bildschirm ruht: mit dem Ergebnis, was getroffen wurde, was sich geändert hat und einem neuen Screenshot. Mehr: [Funktionsweise][docs-how].

Auf dem PC, auf dem gemessen wurde, dauert die Beobachtung eines kleinen Fensters 50 bis 55 ms (460 bis 485 in 2.1.1) und die einer Seite in Chrome etwa 100 ms (285 bis 320 in 2.1.1). Sobald der Bildschirm ruht, dauert das Bild nach einer Aktion 28 bis 45 ms (93 bis 102 in 2.1.1).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.webp">
    <img src="assets/readme/console-light.webp" width="830" alt="Screenshot der Konsole, während eine KI arbeitet. Ein Bild des Desktops zeigt den Zeiger der KI, sein bernsteinfarbenes Licht und einen Rahmen um den Menüeintrag, auf den sie klickt. Daneben steht eine Zeitleiste der letzten Aktionen mit der Dauer jeder einzelnen. Eine Leiste oben sagt, was gerade geschieht, und hat die Schaltflächen „Pause“ und „Stop“.">
  </picture>
  <br><sub>Die Konsole unter <code>http://127.0.0.1:18765/ui</code>, angezeigt, wenn der Server eigenständig läuft, nicht über stdio. Echte Seite, gestellte Daten: Anwendung, Protokolleinträge und Dauern sind Platzhalter, keine Messwerte.</sub>
</p>

## Vergleich

Zuletzt geprüft am 2026-12-03: unsere Spalte aus dem Quellcode, die andere aus dem README des Projekts selbst. „Nicht gefunden“ heißt, dass wir die Funktion dort nicht gesehen haben, nicht, dass sie fehlt. [Alle Zeilen, weitere Projekte und die Quellen][docs-compare].

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| Zu installierende Laufzeitumgebung | Keine: eine native `.exe`; der integrierte Tunnel nutzt eine zweite mitgelieferte `.exe` | Python 3.14+ und `uv` |
| Öffentliche HTTPS-Adresse integriert | Ja, über einen mitgelieferten Tailscale-Funnel-Sidecar; ein Tailscale-Konto ist nötig | Nicht gefunden |
| Rückfrage vor riskanten Aktionen | **Standardmäßig aus**; `--strict-approvals` schaltet Abfragen für eine Liste von Hochrisikoaktionen ein | Ein Zustimmungs-Countdown vor jeder Phase mit KI-Steuerung; ein unbeantworteter Countdown startet die Steuerung |
| Telemetrie | Im Quellcode keine eigene gefunden (2026-12-03); der mitgelieferte Tailscale-Helfer lädt die Client-Logs von Tailscale hoch | Anonyme Nutzungsdaten, standardmäßig an, Opt-out |
| Historie | Neues Projekt, erstes Release am 2026-12-07 | 21 Releases seit 2025-06; im Connector-Verzeichnis von Claude gelistet |

Wo die anderen stärker sind: Windows-MCP ist der etablierte Windows-Server mit einer viel größeren Nutzerbasis; wenn du die bewährte Wahl willst und Python hast, fang dort an. [Desktop Commander][c-dc] bearbeitet bestehende Excel- und Word-Dateien. [clawdcursor][c-clawdcursor] und [agent-desktop][c-agent-desktop] laufen auch unter macOS und Linux. Alle vier werden über einen Paketmanager, eine Registry oder ein Verzeichnis installiert. Das in [Claude Desktop und die ChatGPT-Desktop-App integrierte Computer Use][docs-builtin] stammt vom Hersteller selbst und braucht keine Einrichtung.

## FAQ

**Kann Gemini meinen Windows-PC steuern?**
Ja, über den Remote-Modus: Dein PC bekommt eine `*.ts.net/mcp`-Adresse, geschützt durch OAuth 2.1 und einen Kopplungscode, und du fügst sie in Gemini im Web unter **Settings → Connectors → + Custom** hinzu (danach im Web und mobil nutzbar). Googles Hilfeseite nennt USA / ab 18 / privates Konto / Verlauf („History“) eingeschaltet / Englisch; Stand Dez. 2026 sehen auch einige private Konten außerhalb der USA die Oberfläche für benutzerdefinierte Connectors, prüfe also dein eigenes Gemini-Einstellungsmenü. Der Weg über die Gemini-App selbst wurde noch nicht End-to-End getestet.

**Kann ich zusehen, was die KI tut, und meinen PC währenddessen benutzen?**
Ja. Ihr Zeiger und die Statusanzeige zeigen, was sie auf dem Desktop tut. Lass sie [im Hintergrund][docs-background] arbeiten, dann benutzt sie ein Fenster hinter deinem, und Maus und Tastatur bleiben bei dir. Sonst teilt ihr sie euch: Deine Eingabe pausiert sie, während sie handelt, und zwischen zwei Aktionen wartet die nächste, bis du 1,5 Sekunden lang nichts angefasst hast, oder schlägt nach etwa vier Sekunden fehl. [Die Kontrolle behalten][docs-control].

**Braucht die KI vor jedem Klick einen Screenshot?**
Nein. Sie kann das Steuerelement benennen und bekommt einen neuen Screenshot zurück. Ein Symbol ohne Namen braucht weiterhin erst einen.

**Sendet es Telemetrie? Was verlässt meinen PC?**
Keine eigene Telemetrie, keine Absturzberichte und keine Update-Prüfung (Quellcode-Audit, 2026-12-03). Der mitgelieferte Tailscale-Helfer, der bei jedem Start ohne `--stdio` oder `--tunnel none` gestartet werden kann, lädt die eigenen Client-Logs von Tailscale hoch. Alles, was die KI beobachtet, geht an den KI-Client, den du verbunden hast. [Was deinen PC verlässt][docs-privacy].

Mehr: [FAQ][docs-faq] · [Fehlerbehebung][docs-troubleshooting]

## Aus dem Quellcode bauen

Windows 11, Rust 1.89 oder neuer (Stable, MSVC-Target) und die Microsoft C++ Build Tools; Go nur für den Tailscale-Helfer.

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

Das Ergebnis ist `target\release\deskuse.exe`; mach in diesem Ordner mit Schritt 2 des [Schnellstarts](#schnellstart) weiter. `scripts\build-release.ps1` packt eine ZIP-Datei wie die des Releases, aber ohne die Lizenzdateien, die nur der Release-Workflow hinzufügt. Details: [Aus dem Quellcode bauen][docs-build] und [CONTRIBUTING.md](CONTRIBUTING.md).

## Bekannte Lücken

Die vollständige Liste steht unter [Bekannte Einschränkungen][docs-limits] und in [SECURITY.md](SECURITY.md#known-limitations). Die wichtigsten Lücken:

- **Noch nicht vorhanden:** ein Installer, ein Eintrag in winget, Scoop oder der MCP Registry ([Dateien vorbereitet](packaging/README.md), nichts eingereicht), ein Eintrag der Erweiterung im Chrome Web Store, eine bekannte Mindestversion von Windows und Performance-Werte von mehr als einem PC.
- **Fernzugriff:** OAuth-Scopes werden nicht durchgesetzt, ein gekoppelter Client kann also jede Aktion nutzen; Tokens werden unverschlüsselt gespeichert; keine Ansicht listet gekoppelte Clients auf oder widerruft sie.
- **Isolation:** Nur der Modus `host` ist vollständig, und Shell- und Dateiaktionen laufen immer auf dem Host. Für eine echte Grenze [betreibe es in einer VM][docs-vm] oder unter einem separaten Windows-Konto.

Änderungen: [CHANGELOG.md](CHANGELOG.md).

## Mitwirken, Sicherheit und Support

- **Mitwirken:** [CONTRIBUTING.md](CONTRIBUTING.md) und der [Verhaltenskodex](CODE_OF_CONDUCT.md). Berichte zur Client-Kompatibilität und Übersetzungen der Oberfläche helfen am meisten.
- **Sicherheitslücke melden:** vertraulich, wie in [SECURITY.md](SECURITY.md) beschrieben, nicht in einem öffentlichen Issue.
- **Hilfe bekommen:** [SUPPORT.md](SUPPORT.md), die [Dokumentation][docs] und [Discussions][discussions].

## Community

<a href="https://linux.do"><img src="https://linux.do/logo-128.svg" alt="LINUX DO" height="24" align="absmiddle"></a> Dieses Projekt erkennt die Community [LINUX DO](https://linux.do) an und unterstützt sie.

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

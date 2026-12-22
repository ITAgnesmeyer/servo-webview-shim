# P13 — Mini-DevTools im Control (eigene Inspect-Seite) ✅

> Übersicht und Legende: [plans.md](../plans.md)

Motivation: Servo hat keine DevTools-Oberflaeche und kein CDP
(`components/devtools` ist nur der Server des alten Firefox-Protokolls,
fuer den es kein gepflegtes Frontend mehr gibt). Also: eine eigene
Inspect-Seite, gebaut auf P11/P12 - **ohne neuen Shim-ABI**.

- **Machbarkeit (Quellenpruefung Dez 2026):**
  - Alle Bausteine bestehen: Konsole/Befehle = P12-Nachrichtenkanal
    (`WebMessageReceived`/`PostWebMessageAsJson`), Auswertung = P11
    (`EvaluateJavaScriptAsync`), Panel-Ansicht = zweites Control
    (Multi-View getestet, P8), Taste = `OnKeyDown`-Muster der Zoom-Shortcuts.
  - Die Inspect-Seite laeuft in einem eigenen `ServoWebViewControl` und hat
    damit wie jede Seite die Bridge-Fassade schon bei `create` - die Seite
    spricht das P12-Protokoll direkt, der Host muss nichts extra einhaengen.
  - Seiten-Auslieferung: HTML als **EmbeddedResource** in der Bibliothek,
    geladen als `data:text/html;base64,...` (erster Rauchtest der Umsetzung
    prueft genau das; Fallback, falls data: haengt: `about:blank` +
    einmaliges `document.write` per Eval).

- **Design:**
  - Control: `public event Action? DevToolsRequested;` — ausgeloesst von
    **F12** und **Strg+Umschalt+I**; wie bei den Zoom-Tasten erhaelt die
    Seite dann weder KeyDown noch KeyUp. Ohne Abonnent laufen die Tasten
    normal an die Seite durch (Seiten koennen sie selbst belegen) - gleiche
    Regel wie bei `NewWindowRequested`. Das Control oeffnet selbst kein Fenster.
  - Bibliothek-Klasse `ServoDevTools`: `Open(ServoWebViewControl target)` /
    `Toggle(target)` / `Close()`; ein Panel pro Ziel (Woerterbuch target->Panel,
    Doppel-Attach verhindert). Beim Anhaengen: `AddUserScript(CONSOLE_HOOK)`
    (wirkt ab naechster Navigation) **plus** dieselbe Injection einmal per
    `EvaluateJavaScriptAsync` ins offene Dokument (Idempotenz-Flag macht das
    doppelt gefahrlos).
  - Konsole-Hook (JS-Konstante, idempotent ueber Flag `__servoDevtools`):
    umhuellt `console.log/info/warn/error/debug`, `window.onerror` und
    `unhandledrejection`; Argumente mit `String()`, Objekte mit
    `JSON.stringify` (Tiefen-/Laengenlimit), DOM-Knoten als
    Tagname-Platzhalter; Senden als `{devtools:"log",level,args,url}` ueber
    `chrome.webview.postMessage`. In iframes: Weiterleitungsversuch an
    `window.top` (gelingt prozessintern); sonst bleibt der Eintrag in der
    Frame-Queue liegen (Grenze).
  - Panel-Fenster (internes `Form` + dockendes Control): der Host leitet jede
    Ziel-Nachricht mit `devtools`-Eigenschaft als `{ev:...}` an die Seite;
    Befehle der Seite: `{cmd:"ready"}` -> `{ev:"hello",url,title}`,
    `{cmd:"eval",id,expr}` -> P11-Payload unveraendert als
    `{ev:"eval",id,result}`, `{cmd:"reload"}` -> Eval `location.reload()`.
    Stoeszt das Ziel zu (close/crash), zeigt das Panel einen Hinweis und die
    Eingabe liefert nur noch Fehler.
  - Inspect-Seite (eine HTML-Datei, dark, keine externen Assets): Konsole
    (Farben je Level, Zeit, Frame-URL), Eingabezeile (Enter = auswerten;
    Fehler zeigen `kind`/`message`/`stack`), Werkzeugleiste (URL, Neuladen,
    Leeren).

- **Schritte (je ein Commit):**
  1. Control: Event `DevToolsRequested` + Tastenverdrahtung (Down/Up-
     Unterdrueckung bei Abonnent); Build.
  2. Bibliothek: `ServoDevTools` + Hook-Skript + Inspect-Seite
     (EmbeddedResource-Eintrag in der csproj); Beispiel: Event auf `Toggle`
     verdrahtet. Rauchtest: panel geoffnet, `console.log` im Ziel erzeugt
     einen `devtools:"log"`-Umschlag (temporaerer Titel-Haken), F12 per
     SendKeys oeffnet ein zweites Fenster mit dem Seitentitel.
  3. Doku: `docs/embedding.md` (Abschnitt + Control-API-Zeile), README
     (Features/Grenzen), hier Status ✅ mit Commit-Verweisen.

- Umsetzung: Control-Event (Commit `9790938`); `ServoDevTools` +
  Inspect-Seite + Beispiel-Verdrahtung (Commit `dc75a1e`; Rauchtest: F12 per
  `SendMessage(WM_KEYDOWN)` an das Control-HWND — SendKeys braucht echten
  Vordergrund-Fokus und scheitert in Kopf-umgebungen —, Panel-Titel zeigte
  nach ready-Handshake die Ziel-URL, Toggle an/aus/an stabil; ein
  `console.log` im Ziel ergab den `devtools:"log"`-Umschlag beim Host;
  data:-Auslieferung funktionierte, der about:blank-Fallback war nicht
  noetig).

- **Grenzen (mit der Umsetzung zu dokumentieren):**
  - Konsole erst ab Anhaengen (keine Historie vorher), kein Netzwerk-/CSS-
    Panel, DOM nur als String-Snapshot (kein Knotenbaum-Inspect); DOM-Knoten/
    Funktionen in Eval-Ergebnissen bleiben P11-Platzhalter.
  - Eintraege aus prozessfremden Frames koennen verloren gehen; Latenz
    ~ zwei Pump-Ticks (Ziel-Queue -> Host -> Panel-Dokument).
  - Das Panel ist eine normale Seite: eigenes View, teilt Servo-Instanz und
    Pump-Prinzip mit dem Ziel (P8); Panel-Zu wirkt sich nicht auf das Ziel aus.

- **Nachsteuerung P31 Schritt 1 (Dez 2026):** Der Konsole-Hook (UserScript +
  Injection) ist ersatzlos durch den nativen Kanal des Kerns ersetzt
  (`show_console_message` → `servo_webview_set_console_callback` →
  .NET-Event `ConsoleMessage`): Der Kern meldet dort schon alle
  `console.*`-Ausgaben, uncaught exceptions und unhandled rejections
  vorformatiert — Duplikatfilter und eine Beschraenkung des Hooks auf
  `window.onerror` waren damit nicht noetig. Panel-Protokoll
  (`{devtools:"log",level,args,url}`) und Inspect-Seite bleiben unveraendert;
  der Umschlag entsteht jetzt auf dem Host (Ziel-Event → Panel → `{ev:...}`).
  Grenze wie vorher: Die Konsole beginnt erst mit dem Anhaengen — der native
  Kanal laeuft pro View zwar dauernd, aber vor dem Oeffnen verstreicht die
  Historie ungefiltert.

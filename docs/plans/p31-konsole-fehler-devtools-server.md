# P31 — Konsole nativ, Kernel-Fehler, DevTools-Server-Anbindung ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** P13 hat das Mini-DevTools als UserScript-Hook auf
  `console.*` gebaut, weil die Shim-Oberfläche (Baurevision `5ea3cfe82a7`)
  bei der Aufnahme keine nativen Konsolen-/Fehlerkanäle zeigte. Das Audit hat
  zwei übersehene Kanäle gefunden:
  1. `WebViewDelegate::show_console_message(level, message)`
     (`external/servo/components/servo/webview_delegate.rs:1087`) — Servo meldet
     jede Konsolennachricht der Seite nativ (Log-Level-Typ `ConsoleLogLevel`).
  2. `ServoDelegate::notify_error(ServoError)` — Kernel-Fehler (z. B.
     Verbindungsverlust zum Backend), im Shim nirgends behandelt.
  Dazu kommt: libservo hat einen eingebauten DevTools-Server
  (`default_tooling`-Feature, servo.rs). `ServoDelegate::
  notify_devtools_server_started(port, token)` (:26) und
  `request_devtools_connection(AllowOrDenyRequest)` (:29) melden ihn dem Host —
  bisher ungenutzt; externe DevTools-Verbindungen verpuffen damit, weil niemand
  die Anfrage beantwortet.
- **Umsetzung:**
  1. `FrameDelegate::show_console_message` override → neue
     `servo_webview_set_console_callback(level, message)` (Level: 0 Log,
     1 Debug, 2 Info, 3 Warn, 4 Error, 5 Trace, 6 Dir, 7 Table nach der
     echten Reihenfolge von `ConsoleLogLevel`, embedder/lib.rs:455); die
     .NET-Seite speist sie in das P13-Protokollfenster ein. Der
     UserScript-Hook wurde **ersatzlos entfernt** — der native Kanal deckt
     `console.*`, uncaught exceptions und unhandled rejections schon
     vorformatiert ab, damit sind Duplikatfilter und eine Beschränkung des
     Hooks auf `window.onerror` hinfällig (Nachtrag im P13-Dokument).
  2. `ServoDelegate::notify_error` → `servo_webview_set_error_callback(code,
     message)` (prozessweit, ein Slot; Code 0 = Backend-Verbindungsverlust,
     1 = DevTools-Server-Start fehlgeschlagen, 2 = Antwort nicht zustellbar —
     ServoError-Varianten als ganzzahliger Code). .NET-Seite: statisches Event
     `ServoWebViewControl.KernelError(code, message)`, gehüpft per
     `BeginInvoke` in den UI-Thread des zuletzt erzeugten Controls (firet auf
     dem Melde-Thread, wenn keines live ist).
  3. DevTools-Server: `request_devtools_connection` beantworten — Export
     `servo_webview_set_devtools_connections_allowed(0|1)` (Default **0** =
     Verbindungen abweisen, Sicherheit) + `servo_webview_devtools_port()`
     (0 = Server nicht gestartet; aus `notify_devtools_server_started` gemerkt).
     .NET-Seite: `DevToolsConnectionsAllowed` + `DevToolsPort`. Der Server
     lauscht nur mit Pref `devtools_server_enabled` vor der ersten View (Port
     dann der Default 7000). Dokumentation: Externes Firefox-DevTools kann bei
     erlaubten Verbindungen auf `localhost:PORT` zugreifen — Ergänzung zu P13
     („richtige“ DevTools als Alternative).
- **Betroffene Dateien:** `rust/src/lib.rs`, `dotnet/ServoWebView/ServoWebViewControl.cs`,
  `dotnet/ServoWebView/ServoDevTools.cs`, README (Features/Grenzen),
  `docs/embedding/01-grundlagen-und-lebenszyklus.md` (Export-Tabelle),
  `docs/embedding/04-seitenereignisse-und-fenster.md` (Konsole),
  `docs/embedding/05-javascript-und-inspektion.md`,
  `docs/plans/p13-mini-devtools.md` (Nachsteuerungs-Abschnitt).
- **Test:** UI-Test (Schritt 1): Seite mit `console.log/warn/error` und einem
  uncaught error → Panel zeigt jeden Eintrag genau einmal, `ConsoleMessage`-
  Events zählen mit. Harness (Schritte 2+3): Pref `devtools_server_enabled`
  gesetzt, `DevToolsPort` = 7000 != 0, `DevToolsConnectionsAllowed` schaltbar;
  `KernelError` meldet über den prozessweiten Haken (ohne künstlichen
  Backend-Ausfall nicht auslösbar — Registerpfad getestet).
- **Stand:** ✅ fertig. Schritt 1 (Konsole nativ: Rust-Export + .NET-Event +
  Panel-Umstellung, UserScript-Hook entfernt) UI-getestet; Schritt 2
  (`KernelError`-Event mit UI-Thread-Hop) und Schritt 3
  (`DevToolsConnectionsAllowed`/`DevToolsPort`) gebaut und harness-getestet.
  Grenze: Kernel-Fehler ohne View-Bezug (vor dem ersten View,
  Backend-Verlust) erreichen kein Control-Event; dafür meldet der
  prozessweite Callback.

## Nachtrag — Firefox-DevTools live verifiziert (23.12.2026)

Die Einordnung „verwaistes Protokoll ohne Client“ nach P31 war zu pessimistisch:
das Servo-Buch (book.servo.org/contributing/devtools.html, Log-Beispiel von
11/2025) beschreibt den offiziellen Weg über `about:debugging`, und ein
Live-Test mit Firefox 162 gegen die Beispiel-App hat ihn bestätigt.

- **Kanal-Vorarbeit (Node-Einmalharness, nicht im Repo):** Der RDP-Transport
  ist ein `ByteLänge:JSON`-Strom ohne HTTP über TCP — deshalb zeigt
  `http://localhost:7000` im Browser nur „MALFORMED_STATUS LINE“-artige Fehler,
  was die Irritation erklärte. Handshake verifiziert: `root` form →
  `connect(forwardedTypes)` → `listTabs` → `getWatcher` →
  `watchResources(['console-message','error-message'])` → `getTarget` →
  `evaluateJS` an `frame.consoleActor`; Meldungen kommen als
  `resources-available-array` zurück (`array` = Paare Typ→Ressourcen,
  `GetWatcherReply` ist serde-flatten, also `{actor,traits}` oben).
- **Beispiel-Schalter:** `SERVO_DEVTOOLS=1` in der Beispiel-App setzt die Pref
  `devtools_server_enabled` vor der ersten View und
  `DevToolsConnectionsAllowed = true`; gelauschte Port erscheint als
  Titel-Marke `D:<port>` (Hauptfenster-Titel, neben `M:`/`V:`/`L:`).
- **Firefox-Weg (getestet, UIAutomation):** `about:debugging#/setup` →
  Netzwerk-Adresse `localhost:7000` → Hinzufügen → Verbinden (Gerät erscheint
  als „Servo (0.9.0)“) → bei einem Tab „Untersuchen“. Funktionierten:
  DOM-Baum + Style-Regeln + Boxmodell im Inspektor; Console mit
  JS-Auswertung im Seitenkontext (`document.title`, `location.href`-Navigation
  erreichte die Shim-View tatsächlich) und `console.log`-Roundtrip;
  Remote-Navigation/Reload über die Werkzeugleiste.
- **Grenzen (beobachtet):** Visuelle Style-Änderungen aus dem Inspektor
  heraus (z. B. Hintergrundfarbe) erreichten die gerenderte Seite nicht;
  Debugger/Netzwerk/Anwendung waren nach Servo-Buch-Stand unvollständig
  (nur Inspektor+Console führen als stabil); das Toolbo­x-Fenster kann nach
  Trennen+sofortigem Neuerbinden in ein „Web Extension Fallback Document“
  rutschen — Fenster schließen, Geräteaktualisierung, erneut untersuchen hilft.
- **Stabilität:** sauberes „Trennen“ und harter Kill des
  Firefox-Prozesses bei offener Verbindung überlebte der Shim jeweils
  (Port bleibt lauschen, kein Absturz, keine KernelError-Meldung).
- **Bestätigte Port-Realität:** Bind hart auf `127.0.0.1:7000`
  (`components/devtools/lib.rs:186`), änderbar nur über die Servo-Pref
  `devtools_server_listen_address` (Host:Port oder Port); zwei Shims
  gleichzeitig ⇒ der zweite meldet KernelError-Code 1 (Bind schlägt fehl).

## Nachtrag 2 — Komfortschalter in der Bibliothek (23.12.2026)

`ServoWebViewControl.DevToolsServerEnabled` (statisch, vor der ersten
Control-Erzeugung setzen): fasst den Firefox-Weg auf eine Zeile pro Host-App
zusammen — intern `SetPreference("devtools_server_enabled", …)` plus
`DevToolsConnectionsAllowed`. Die Zeitgrenze ist upstreudgegeben: Servo
startet den Server beim Kernel-Start, ein späteres Anschalten wirkt auf den
Start nicht mehr (Ist-Zustand: `DevToolsPort` > 0). Wer einen abweisenden
Server will, setzt nach dem Anschalten noch `DevToolsConnectionsAllowed =
false` (zuletzt gesetzt gewinnt). Die Beispiel-App mappt `SERVO_DEVTOOLS=1`
jetzt auf diesen Schalter statt die zwei Einzelschritte selbst zu machen.
Kein neuer ABI-Export (wiederverwendet `servo_webview_set_pref` und die
P31-Schalter), damit bleibt die Export-Tabelle in
`docs/embedding/01-grundlagen-und-lebenszyklus.md` unverändert. Smoke-Test:
Server-Bind über den Schalterpfad in der Beispiel-App bestätigt
(„Binding devtools to 127.0.0.1:7000“).

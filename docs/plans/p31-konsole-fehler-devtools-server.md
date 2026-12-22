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

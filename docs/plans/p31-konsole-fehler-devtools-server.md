# P31 — Konsole nativ, Kernel-Fehler, DevTools-Server-Anbindung 🟨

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
  2. `ServoDelegate::notify_error` override → eigene Impl (bisher gar keiner?)
     + `servo_webview_set_error_callback(code, message)`; Rechen:
     ServoError-Varianten als ganzzahliger Code.
  3. DevTools-Server: `request_devtools_connection` beantworten — neuer Export
     `servo_webview_set_devtools_connections_allowed(0|1)` (Default **0** =
     Verbindungen abweisen, Sicherheit) + `servo_webview_devtools_port()`
     (0 = Server nicht gestartet; aus `notify_devtools_server_started` gemerkt).
     Dokumentation: Externes Firefox-DevTools kann bei erlaubten Verbindungen
     auf `localhost:PORT` zugreifen — Ergänzung zu P13 („richtige“ DevTools als
     Alternative).
- **Betroffene Dateien:** `rust/src/lib.rs`, `dotnet/ServoWebView/ServoWebViewControl.cs`,
  `dotnet/ServoWebView/ServoDevTools.cs`, README (Features/Grenzen),
  `docs/embedding/01-grundlagen-und-lebenszyklus.md` (Export-Tabelle),
  `docs/embedding/04-seitenereignisse-und-fenster.md` (Konsole),
  `docs/embedding/05-javascript-und-inspektion.md`,
  `docs/plans/p13-mini-devtools.md` (Nachsteuerungs-Abschnitt).
- **Test:** UI-Test: Seite mit `console.log/warn/error` und einem uncaught
  error → Panel zeigt jeden Eintrag genau einmal, `ConsoleMessage`-Events
  zählen mit; DevTools-Port-Export != 0 (Schritt 3, mit Pref).
- **Stand:** 🟨 Schritt 1 fertig (Konsole nativ: Rust-Export + .NET-Event +
  Panel-Umstellung, UserScript-Hook entfernt; UI-Test bestanden). Die Rust-Seite
  von Schritt 2 und 3 liegt schon mit im Baum (`KernelDelegate` mit
  `notify_error` → prozessweiter Error-Callback, gemerkter DevTools-Port,
  Verbindungs-Schalter mit Default abweisen) — es fehlt jeweils nur die
  .NET-Komfortseite. Grenze: Kernel-Fehler ohne View-Bezug (vor dem ersten
  View, Backend-Verlust) erreichen kein Control-Event; dafür ist der
  prozessweite Callback da.
